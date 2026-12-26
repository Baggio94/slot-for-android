package fyi.slot.konkr

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTimestamp
import android.media.AudioTrack
import android.media.PlaybackParams
import android.opengl.GLSurfaceView
import android.os.SystemClock
import fyi.slot.konkr.MainActivity.Companion.TAG
import java.util.concurrent.TimeUnit

/* Sound: the AudioTrack worker that plays what the core made. */

/** The whole low-latency track, as before 3.2.3 (adb testing switch). */
internal fun MainActivity.legacyAudioBuffer(): Boolean =
    getSharedPreferences("slot-audio", Context.MODE_PRIVATE).getBoolean("legacy_buffer", false)

internal fun MainActivity.startAudio() {
    if (SystemClock.elapsedRealtime() < audioRetryNotBeforeMs.get()) return
    if (!audioRunning.compareAndSet(false, true)) return
    val myGeneration = audioWorkerGeneration.incrementAndGet()
    audioFrameSignal.drainPermits()
    audioThread = Thread({
        // Android's streaming AudioTrack is fed from this app-owned
        // worker. Prefer the platform's documented audio scheduling
        // priority so transient GL/Wi-Fi activity cannot preempt the
        // PCM writer unnecessarily. Do NOT change the playback buffer
        // or add latency to hide actual missing linked game frames.
        try {
            android.os.Process.setThreadPriority(
                android.os.Process.THREAD_PRIORITY_AUDIO)
            SlotLog.i(TAG, "Audio worker: THREAD_PRIORITY_AUDIO enabled")
        } catch (error: Exception) {
            SlotLog.w(TAG, "Audio priority unavailable; using default worker priority", error)
        }
        var player: AudioTrack? = null
        // F9: the worker owns one reusable PCM buffer (8192 bytes). A
        // JNI read supplies the valid sample count; only that prefix is
        // submitted to AudioTrack, including on a short final read.
        val samples = ShortArray(4096)
        // Do not start the PCM output clock while no libretro samples
        // exist. On the first chunk, preload into AudioTrack then play.
        var awaitingFirstPcm = false
        var rate = 0
        var requestedSpeed = 0
        var observedUnderruns = 0
        var audioProbeAt = 0L
        var emptyAudioReads = 0
        var playedShorts = 0L
        var audioBufferBytes = 0
        // Android's fast mixer (low-latency output) cannot time-stretch,
        // so Fast Forward runs on an ordinary track instead.
        var playerLowLatency = false
        var playerHomeNetplay = false
        // The reserve the track was made for (nativeAudioReserveMs).
        var playerReserveMs = 0
        var preloadTargetFrames = 0
        // slot.'s own volume (#157) on this track: -1 = not set yet.
        var trackVolume = -1
        // 3.2.3: the part of a low-latency track used, grown on underruns.
        var bufferTuner: AudioBufferTuner? = null
        // The Fast Forward speed the track's buffer was sized for.
        var playerSpeedRoom = 1000
        // Diagnostic only: how fast AudioTrack's own playback-head clock
        // advances relative to submitted PCM. No buffer or DSP changes.
        var playbackHeadAtProbe = 0L
        // Read-only beta8 AudioTrack output headroom probe. Capacity is
        // not occupancy; use cumulative submitted frames - playback head.
        var submittedFramesSinceTrackCreate = 0L
        var minimumOutputFrames = Long.MAX_VALUE
        var maximumOutputFrames = 0L
        var outputDepthSamples = 0
        // Native PCM FIFO loss, sampled on this SAME 5s window.
        // These observations never alter the AudioTrack write path.
        var nativeClockBaseline = LongArray(0)
        // Beta9: AudioTrack's hardware timestamp describes its playback
        // clock independently of the emulation and GLSurfaceView clocks.
        val hardwareTimestamp = AudioTimestamp()
        var priorHardwareFrame = -1L
        var priorHardwareTimeNs = -1L
        try {
            while (audioRunning.get() &&
                audioWorkerGeneration.get() == myGeneration) {
                val wanted = nativeAudioSampleRate()
                if (wanted <= 0) {
                    player?.pause()
                    SystemClock.sleep(35)
                    continue
                }
                val speedNow = nativeAudioSpeedPermille().coerceIn(1000, 6000)
                val lowLatency = speedNow <= 1000
                val homeNetplay = lowLatency && nativeHomeNetplayActive()
                val reserveMs = if (lowLatency) trialReserve(nativeAudioReserveMs()).coerceIn(0, 200) else 0
                if (player == null || rate != wanted || lowLatency != playerLowLatency ||
                    reserveMs != playerReserveMs ||
                    homeNetplay != playerHomeNetplay ||
                    (!lowLatency && speedNow > playerSpeedRoom)) {
                    player?.release()
                    trackVolume = -1
                    val minBytes = AudioTrack.getMinBufferSize(
                        wanted, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT
                    )
                    if (minBytes <= 0) {
                        SystemClock.sleep(100)
                        continue
                    }
                    // Preserve the validated low-latency legacy AudioTrack buffer.
                    // Fast Forward: Android time-stretches only with a buffer
                    // of at least its minimum times the speed (3.2.1-beta4: at
                    // 3x and more the 16 KiB one was refused, FF silent).
                    val bufferBytes = if (lowLatency) maxOf(16384, minBytes * 2, wanted * reserveMs / 1000 * 4)
                        else maxOf(16384, minBytes * 2,
                            ((minBytes.toLong() * speedNow * 5 / 4000 + 3) / 4 * 4).toInt())
                    playerSpeedRoom = if (lowLatency) 1000 else speedNow
                    audioBufferBytes = bufferBytes
                    nativeSetAudioOutputDepth(0, bufferBytes / 4)
                    SlotLog.i(TAG, "Audio diagnostic: rate=$wanted Hz, " +
                        "minBuffer=$minBytes bytes, allocated=$bufferBytes bytes")
                    player = AudioTrack.Builder()
                        .setAudioAttributes(AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_GAME)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                        .setAudioFormat(AudioFormat.Builder()
                            .setSampleRate(wanted)
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build())
                        .setBufferSizeInBytes(bufferBytes)
                        .setTransferMode(AudioTrack.MODE_STREAM)
                        .apply {
                            // Like RetroArch's audio at the panel rate: skip
                            // the normal mixer's extra buffering.
                            if (lowLatency) setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                        }
                        .build()
                    playerLowLatency = lowLatency
                    playerReserveMs = reserveMs
                    // Rate control must target the buffer Android really gave us.
                    val capacityFrames = player.bufferCapacityInFrames
                    if (capacityFrames > 0 && capacityFrames != bufferBytes / 4) {
                        audioBufferBytes = capacityFrames * 4
                        nativeSetAudioOutputDepth(0, capacityFrames)
                    }
                    // Solo play at 1x: use only RetroArch's 32 ms of the
                    // track, more if Android reports underruns. Home
                    // netplay keeps its whole track (its own preload).
                    bufferTuner = null
                    if (lowLatency && !homeNetplay && capacityFrames > 0 && !legacyAudioBuffer() &&
                        !nativeLinkActive()) {
                        val tuner = AudioBufferTuner(wanted, minBytes / 4, capacityFrames,
                            maxOf(reserveMs, AudioBufferTuner.START_MS))
                        val got = player.setBufferSizeInFrames(tuner.frames)
                        if (got > 0) {
                            bufferTuner = tuner
                            audioBufferBytes = got * 4
                            nativeSetAudioOutputDepth(0, got)
                            SlotLog.i(TAG, "Audio buffer: using $got of $capacityFrames frames")
                        }
                    }
                    playerHomeNetplay = homeNetplay
                    val writableFrames = player.bufferSizeInFrames.takeIf { it > 0 }
                        ?: (audioBufferBytes / 4)
                    preloadTargetFrames = if (homeNetplay) AudioWritePolicy.homePreloadFrames(
                        wanted, minOf(writableFrames, audioBufferBytes / 4)) else 0
                    SlotLog.i(TAG, "Audio output: low_latency_requested=$lowLatency " +
                        "performance_mode=${player.performanceMode} " +
                        "capacity_frames=$capacityFrames home_netplay=$homeNetplay " +
                        "preload_target_frames=$preloadTargetFrames")
                    rate = wanted
                    requestedSpeed = 0
                    observedUnderruns = 0
                    diagnosticAudioUnderruns = 0
                    emptyAudioReads = 0
                    playedShorts = 0L
                    audioProbeAt = SystemClock.elapsedRealtime()
                    awaitingFirstPcm = true
                    playbackHeadAtProbe = 0L
                    submittedFramesSinceTrackCreate = 0L
                    minimumOutputFrames = Long.MAX_VALUE
                    maximumOutputFrames = 0L
                    outputDepthSamples = 0
                    nativeClockBaseline = nativeAudioClockCounters()
                    priorHardwareFrame = -1L
                    priorHardwareTimeNs = -1L
                } else if (!awaitingFirstPcm &&
                    player.playState != AudioTrack.PLAYSTATE_PLAYING) {
                    // A paused legacy buffer is reused when the next game has
                    // the same sample rate; it still must be resumed.
                    player.play()
                }
                val speed = nativeAudioSpeedPermille().coerceIn(1000, 6000)
                // A low-latency track always plays at 1x and may refuse
                // playback parameters; Fast Forward recreates the track.
                if (speed != requestedSpeed && !playerLowLatency) {
                    requestedSpeed = speed
                    try {
                        // Android time-stretches at the selected speed while preserving
                        // the ORIGINAL sample pitch (not chipmunk audio).
                        // If the Audio HAL cannot stretch, mute rather
                        // than silently playing an incorrect-pitch stream.
                        val params = PlaybackParams()
                            .setSpeed(speed / 1000f)
                            .setPitch(1.0f)
                            .setAudioFallbackMode(PlaybackParams.AUDIO_FALLBACK_MODE_MUTE)
                        player.playbackParams = params
                        nativeFastAudioSupported(true)
                        SlotLog.i(TAG, "FF audio: speed=${speed / 1000f}x, pitch=1.0x")
                    } catch (error: Exception) {
                        SlotLog.w(TAG, "Pitch-preserving FF unsupported; silent fallback", error)
                        nativeFastAudioSupported(false)
                        try {
                            player.playbackParams = PlaybackParams()
                                .setSpeed(1.0f).setPitch(1.0f)
                        } catch (_: Exception) { }
                    }
                }
                val sampleCount = nativeReadAudioInto(samples)
                if (sampleCount < 0 || sampleCount > samples.size) {
                    throw IllegalStateException("Invalid native PCM read count: $sampleCount")
                }
                EmulationDiagnostics.audio(samples, sampleCount)
                if (sampleCount == 0) {
                    emptyAudioReads++
                    // Event-driven wakeup instead of sleeping blindly for 8ms:
                    // GLSurfaceView signals after each libretro callback.
                    // The 30ms timeout is a safety fallback for paused frames.
                    try {
                        audioFrameSignal.tryAcquire(30, TimeUnit.MILLISECONDS)
                    } catch (_: InterruptedException) {
                        Thread.currentThread().interrupt()
                        break
                    }
                    audioFrameSignal.drainPermits()
                    continue
                }
                audioFrameSignal.drainPermits()
                // Immutable reference for the inlined PCM writer. Avoid
                // capturing a mutable nullable AudioTrack in hot-path lambdas.
                val track = player ?: continue
                // Volume - / Volume + (#157): a gain on the track, never
                // on the samples or Android's own volume.
                val volume = nativeVolumePercent().coerceIn(0, 100)
                if (volume != trackVolume) {
                    track.setVolume(volume / 100f)
                    trackVolume = volume
                }
                // A link (mGBA's Cable) began on a solo track: the whole
                // track again, as before 3.2.3. A frame waited for the
                // other console must not empty a 43 ms buffer.
                if (bufferTuner != null && nativeLinkActive()) {
                    bufferTuner = null
                    val got = track.setBufferSizeInFrames(track.bufferCapacityInFrames)
                    if (got > 0) {
                        audioBufferBytes = got * 4
                        SlotLog.i(TAG, "Audio buffer: linked, the whole track ($got frames)")
                    }
                }
                // Observe output depth BEFORE writing: post-write depth
                // alone hides a playback starvation just before a fresh
                // libretro chunk arrives. This is a read-only sample.
                if (!awaitingFirstPcm) {
                    val headBefore = track.playbackHeadPosition.toLong() and 0xffffffffL
                    val depthBefore = (submittedFramesSinceTrackCreate - headBefore)
                        .coerceIn(0L, audioBufferBytes.toLong() / 4L)
                    minimumOutputFrames = minOf(minimumOutputFrames, depthBefore)
                    maximumOutputFrames = maxOf(maximumOutputFrames, depthBefore)
                    outputDepthSamples++
                    // RETROARCH dynamic rate control reads this fill level.
                    nativeSetAudioOutputDepth(depthBefore.toInt(), audioBufferBytes / 4)
                }
                // WRITE_BLOCKING can still return a positive *partial*
                // count (e.g. on a route change). Never silently discard
                // that PCM suffix, as it would insert an audible gap.
                // The helper inlines the lambda: no new hot-path objects.
                // A WRITE_BLOCKING write before play() must never be
                // larger than the dormant track can hold: an oversized
                // first burst could deadlock waiting for a playback clock
                // we have intentionally not started yet. At most 2048
                // interleaved shorts (~15.6ms at 65,536Hz stereo) are
                // preloaded; remaining samples are drained AFTER play().
                val firstLength = if (awaitingFirstPcm) {
                    if (preloadTargetFrames > 0) AudioWritePolicy.homePreloadShorts(
                        sampleCount, submittedFramesSinceTrackCreate, preloadTargetFrames)
                    else minOf(sampleCount, 2048)
                } else sampleCount
                val firstWritten = AudioWritePolicy.writeComplete(
                    samples, start = 0, length = firstLength
                ) { offset, remaining ->
                    track.write(samples, offset, remaining, AudioTrack.WRITE_BLOCKING)
                        .also { if (it < 0) throw IllegalStateException("AudioTrack write failed: $it") }
                }
                if (awaitingFirstPcm && firstWritten > 0 &&
                    (preloadTargetFrames == 0 ||
                        submittedFramesSinceTrackCreate + firstWritten / 2L >= preloadTargetFrames)) {
                    track.play()
                    awaitingFirstPcm = false
                    if (preloadTargetFrames > 0) SlotLog.i(TAG,
                        "Home netplay audio preloaded: ${submittedFramesSinceTrackCreate + firstWritten / 2L} frames")
                    audioProbeAt = SystemClock.elapsedRealtime()
                    playbackHeadAtProbe =
                        track.playbackHeadPosition.toLong() and 0xffffffffL
                }
                val written = if (!awaitingFirstPcm && firstWritten == firstLength &&
                    sampleCount > firstLength && audioRunning.get()) {
                    firstWritten + AudioWritePolicy.writeComplete(
                        samples, start = firstLength,
                        length = sampleCount - firstLength
                    ) { offset, remaining ->
                        track.write(samples, offset, remaining, AudioTrack.WRITE_BLOCKING)
                            .also { if (it < 0) throw IllegalStateException("AudioTrack write failed: $it") }
                    }
                } else firstWritten
                if (written < sampleCount && audioRunning.get()) {
                    SlotLog.w(TAG, "AudioTrack incomplete PCM write: " +
                        "$written/${sampleCount} shorts")
                }
                playedShorts += written.toLong()
                submittedFramesSinceTrackCreate += written.toLong() / 2L
                // Sampling after each successful PCM submission is
                // diagnostic only. No changed writes, latency or clock.
                val outputHead = track.playbackHeadPosition.toLong() and 0xffffffffL
                val outputDepth = (submittedFramesSinceTrackCreate - outputHead)
                    .coerceIn(0L, audioBufferBytes.toLong() / 4L)
                minimumOutputFrames = minOf(minimumOutputFrames, outputDepth)
                maximumOutputFrames = maxOf(maximumOutputFrames, outputDepth)
                outputDepthSamples++
                // Diagnostic only; do not modify audio queue, buffer size or
                // event-driven wakeup. A rise here distinguishes Android
                // playback underruns from mGBA mixer discontinuities.
                val probeNow = SystemClock.elapsedRealtime()
                if (probeNow - audioProbeAt >= 5_000L) {
                    val underflows = player.underrunCount
                    diagnosticAudioUnderruns = underflows
                    if (underflows > observedUnderruns) {
                        SlotLog.i(TAG, "AudioTrack underruns: +${underflows - observedUnderruns}" +
                            " over 5s (total=$underflows, rate=$wanted Hz)")
                    }
                    bufferTuner?.afterUnderruns(underflows - observedUnderruns)?.let { frames ->
                        val got = player.setBufferSizeInFrames(frames)
                        if (got > 0) {
                            audioBufferBytes = got * 4
                            SlotLog.i(TAG, "Audio buffer: underruns, now $got frames")
                        }
                    }
                    if (underflows > observedUnderruns) {
                        SlotLog.i(TAG, "Audio diagnostic: rate=$wanted, " +
                            "bufferBytes=$audioBufferBytes, " +
                            "writtenShorts=$playedShorts over 5s, " +
                            "emptyReads=$emptyAudioReads, " +
                            "underrunDelta=${underflows - observedUnderruns}")
                    }
                    val spanMs = (probeNow - audioProbeAt).coerceAtLeast(1L)
                    val expected = wanted.toLong() * 2L * spanMs / 1000L
                    val nativeClockNow = nativeAudioClockCounters()
                    val nativeWindow = AudioClockWindow.between(
                        nativeClockBaseline, nativeClockNow)
                    nativeClockBaseline = nativeClockNow
                    // Report the exact source of FIFO sample loss. This
                    // is one 5s log line, never a per-audio-read probe.
                    if (nativeWindow != null) {
                        SlotLog.i(TAG, "Audio FIFO loss: " +
                            "overflow_events=${nativeWindow.fifoOverflowEvents} " +
                            "dropped_shorts=${nativeWindow.fifoDroppedShorts} " +
                            "queued_now_shorts=${nativeAudioQueuedShorts()}")
                    }
                    val playbackHead = player.playbackHeadPosition.toLong() and 0xffffffffL
                    // Playback position is 32-bit and can wrap. Count actual
                    // advanced frames, not wall-clock guesses. On certain HALs
                    // this freezes during underrun, which is useful evidence.
                    val playbackFrames = (playbackHead - playbackHeadAtProbe) and 0xffffffffL
                    playbackHeadAtProbe = playbackHead
                    // Report even when there are no underruns, to isolate
                    // PCM producer starvation from AudioTrack HAL behaviour.
                    var hardwareRatePpm = Double.NaN
                    var hardwareSpanMs = 0L
                    if (track.getTimestamp(hardwareTimestamp)) {
                        if (priorHardwareFrame >= 0L &&
                            hardwareTimestamp.framePosition > priorHardwareFrame &&
                            hardwareTimestamp.nanoTime > priorHardwareTimeNs) {
                            val hardwareFrames = hardwareTimestamp.framePosition - priorHardwareFrame
                            val hardwareNs = hardwareTimestamp.nanoTime - priorHardwareTimeNs
                            hardwareSpanMs = hardwareNs / 1_000_000L
                            hardwareRatePpm = (
                                hardwareFrames.toDouble() * 1_000_000_000.0 /
                                hardwareNs.toDouble() / wanted.toDouble() - 1.0
                            ) * 1_000_000.0
                        }
                        priorHardwareFrame = hardwareTimestamp.framePosition
                        priorHardwareTimeNs = hardwareTimestamp.nanoTime
                    }
                    SlotLog.i(TAG, "AudioTrack hardware clock: " +
                        "rate_delta_ppm=${if (hardwareRatePpm.isFinite()) hardwareRatePpm else -1.0} " +
                        "hardware_span_ms=$hardwareSpanMs")
                    SlotLog.i(TAG, "AudioTrack queue depth: " +
                        "sample_count=$outputDepthSamples " +
                        "minimum_ms=${if (minimumOutputFrames == Long.MAX_VALUE) -1.0 else minimumOutputFrames * 1000.0 / wanted} " +
                        "maximum_ms=${maximumOutputFrames * 1000.0 / wanted} " +
                        "buffer_capacity_ms=${audioBufferBytes * 250.0 / wanted}")
                    SlotLog.i(TAG, "A12 PCM pacing: rate=$wanted span_ms=$spanMs " +
                        "written_shorts=$playedShorts expected_shorts=$expected " +
                        "playback_frames=$playbackFrames submitted_frames=${playedShorts / 2L} " +
                        "speed_permille=$requestedSpeed " +
                        "empty_reads=$emptyAudioReads queued_shorts=${nativeAudioQueuedShorts()} " +
                        "underruns=${underflows - observedUnderruns}")
                    observedUnderruns = underflows
                    playedShorts = 0L
                    minimumOutputFrames = Long.MAX_VALUE
                    maximumOutputFrames = 0L
                    outputDepthSamples = 0
                    emptyAudioReads = 0
                    audioProbeAt = probeNow
                }
            }
        } catch (error: Exception) {
            if (audioRunning.get() && audioWorkerGeneration.get() == myGeneration) {
                // A fatal negative write, route loss or stream exception
                // gets a bounded 1s recovery delay. No UI-thread join or
                // expanded PCM buffers; the existing heartbeat restarts it.
                audioRetryNotBeforeMs.set(SystemClock.elapsedRealtime() + 1_000L)
                SlotLog.e(TAG, "Android AudioTrack error; worker will recover", error)
            }
        } finally {
            runCatching { player?.stop() }.onFailure {
                SlotLog.w(TAG, "AudioTrack stop cleanup failed", it)
            }
            runCatching { player?.release() }.onFailure {
                SlotLog.w(TAG, "AudioTrack release cleanup failed", it)
            }
            if (audioWorkerGeneration.get() == myGeneration) {
                audioRunning.set(false)
                audioThread = null
            }
        }
    }, "Slot-Audio").apply { isDaemon = true; start() }
}

internal fun MainActivity.stopAudio() {
    audioWorkerGeneration.incrementAndGet() // revoke previous thread ownership
    audioRunning.set(false)
    // Unblock the audio worker if it is waiting on a video frame.
    audioFrameSignal.release()
    audioThread?.interrupt()
    audioThread = null
}

/** Trial: `setprop debug.slot.sound 51|85|128` for an N64 game, read at the start and every 20 s. */
private var trialAt = 0L
private var trialMs = -1
private fun trialReserve(wanted: Int): Int {
    if (wanted == 0) return 0
    val now = SystemClock.elapsedRealtime()
    if (trialAt == 0L || now - trialAt > 20_000L) {
        trialAt = now
        trialMs = try {
            Runtime.getRuntime().exec(arrayOf("getprop", "debug.slot.sound")).inputStream
                .bufferedReader().readText().trim().toIntOrNull() ?: -1
        } catch (_: Exception) { -1 }
    }
    return when (trialMs) { -1 -> wanted; 51 -> 0; else -> trialMs }
}
