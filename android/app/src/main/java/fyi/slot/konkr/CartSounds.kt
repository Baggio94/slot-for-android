package fyi.slot.konkr

import android.content.Context
import android.media.AudioAttributes
import android.media.SoundPool
import android.os.Handler
import android.os.HandlerThread
import android.os.Process
import java.io.File
import java.io.FileOutputStream

/** Cartridge and Arcade sounds, 48-kHz mono 16-bit LE. */
internal class CartSounds(context: Context) {
    companion object {
        const val INSERT = 1
        const val EJECT = 2
        private val NAMES = arrayOf("", "insert", "eject", "arcade_token_1", "arcade_token_2")
        private const val RATE = 48_000
        // Slight increase over the previous 0.85 without changing game audio.
        private const val CART_SFX_VOLUME = 0.98f
    }
    private val soundPool = SoundPool.Builder().setMaxStreams(2)
        .setAudioAttributes(AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_GAME)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
        .build()
    // SoundPool.play is a binder call that can block for tens of ms when the
    // audio output wakes up (right after a game's AudioTrack stops). Keep it
    // off the GL thread, which drains the clicks after each frame.
    private val player = HandlerThread("slot-cart-sfx", Process.THREAD_PRIORITY_AUDIO)
        .apply { start() }
    private val playerHandler = Handler(player.looper)
    private val samples = IntArray(NAMES.size)
    /** Half a second of silence: wakes Android's audio output ahead of a
     *  click (wakeOutput). */
    private var silence = 0
    private val loaded = HashSet<Int>()
    @Volatile private var closed = false

    init {
        soundPool.setOnLoadCompleteListener { _, id, result ->
            if (result == 0) synchronized(loaded) { loaded.add(id) }
            else SlotLog.w("Slot", "SoundPool loading failed: " + id + " (" + result + ")")
        }
        for (kind in INSERT until NAMES.size) {
            val name = NAMES[kind]
            try {
                val pcm = context.assets.open(name + ".pcm").use { it.readBytes() }
                samples[kind] = soundPool.load(makeWav(context, name, pcm).absolutePath, 1)
            } catch (error: Exception) {
                SlotLog.w("Slot", "Failed to load sound: " + name, error)
            }
        }
        try {
            silence = soundPool.load(makeWav(context, "silence", ByteArray(RATE)).absolutePath, 1)
        } catch (error: Exception) {
            SlotLog.w("Slot", "Silence for the audio output not made", error)
        }
    }

    /** Android's audio output, off after a few silent seconds, wakes for
     *  the next sound: its amplifier starts up through the first part of
     *  it. The eject after an Android game the RG Rotate's lid had shut
     *  came through muffled that way (Siham's log, 2026-12-11: a cold
     *  output start then, a warm one after an ordinary game). Silence
     *  first wakes it, so the click is whole. */
    fun wakeOutput() {
        if (closed) return
        val id = silence
        if (id == 0 || !synchronized(loaded) { loaded.contains(id) }) return
        playerHandler.post { if (!closed) soundPool.play(id, 0f, 0f, 0, 0, 1f) }
    }

    /** `gain`: slot.'s own volume (#157), 0..1. */
    fun play(kind: Int, gain: Float = 1f) {
        if (closed || kind !in INSERT until samples.size) return
        val id = samples[kind]
        if (id == 0 || !synchronized(loaded) { loaded.contains(id) }) {
            SlotLog.w("Slot", "Cart sound $kind not ready: no click this time")
            return
        }
        val queued = android.os.SystemClock.uptimeMillis()
        playerHandler.post {
            if (closed) return@post
            val started = android.os.SystemClock.uptimeMillis()
            val volume = CART_SFX_VOLUME * gain.coerceIn(0f, 1f)
            soundPool.play(id, volume, volume, 1, 0, 1f)
            // How late the click went out (beta37): its wait, then Android's.
            SlotLog.i("Slot", "Cart sound ${NAMES[kind]}: " +
                "${started - queued}ms waiting, ${android.os.SystemClock.uptimeMillis() - started}ms to play")
        }
    }

    fun pause() { if (!closed) soundPool.autoPause() }
    fun resume() { if (!closed) soundPool.autoResume() }

    fun release() {
        closed = true
        // Release on the player thread, after any click already queued.
        playerHandler.post { soundPool.release() }
        player.quitSafely()
        synchronized(loaded) { loaded.clear() }
    }

    private fun makeWav(context: Context, name: String, pcm: ByteArray): File {
        require(pcm.isNotEmpty() && pcm.size % 2 == 0) { "Invalid Slot PCM asset" }
        val output = File(context.cacheDir, "original-slot-" + name + "-" + pcm.size + ".wav")
        if (output.isFile && output.length() == pcm.size.toLong() + 44L) return output
        val temporary = File(context.cacheDir, "original-slot-" + name + ".tmp")
        try {
            FileOutputStream(temporary).use { out ->
                out.write("RIFF".toByteArray(Charsets.US_ASCII))
                out.u32(pcm.size + 36)
                out.write("WAVEfmt ".toByteArray(Charsets.US_ASCII))
                out.u32(16)
                out.u16(1) // signed PCM
                out.u16(1) // mono
                out.u32(RATE)
                out.u32(RATE * 2)
                out.u16(2)
                out.u16(16)
                out.write("data".toByteArray(Charsets.US_ASCII))
                out.u32(pcm.size)
                out.write(pcm)
            }
            check(temporary.renameTo(output)) { "Could not prepare WAV" }
        } finally {
            temporary.delete()
        }
        return output
    }

    private fun FileOutputStream.u16(value: Int) {
        write(value and 255)
        write((value ushr 8) and 255)
    }
    private fun FileOutputStream.u32(value: Int) {
        u16(value and 65535)
        u16(value ushr 16)
    }
}
