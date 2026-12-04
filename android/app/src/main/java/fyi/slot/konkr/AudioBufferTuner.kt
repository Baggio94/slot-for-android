package fyi.slot.konkr

/**
 * How much of a low-latency AudioTrack slot. lets fill (3.2.3).
 *
 * The track is still allocated at its old size (16 KiB or more), but only a
 * part of it is used, as RetroArch does on the KONKR Pocket Advance (1536
 * frames at 48 kHz, 32 ms): the sound comes 15 to 25 ms sooner. When Android
 * reports underruns, the part grows by 8 ms, up to the whole track, so a
 * handheld that cannot keep up ends where slot. was before.
 */
internal class AudioBufferTuner(rate: Int, private val minimumFrames: Int, private val capacityFrames: Int) {
    private val step = (rate.coerceAtLeast(8000).toLong() * STEP_MS / 1000).toInt()

    /** The frames used now. */
    var frames: Int = startFrames(rate, minimumFrames, capacityFrames)
        private set

    /** Underruns seen since the last call: the new size if it grew, else null. */
    fun afterUnderruns(newUnderruns: Int): Int? {
        if (newUnderruns <= 0 || frames >= capacityFrames) return null
        frames = minOf(capacityFrames, frames + step)
        return frames
    }

    companion object {
        const val START_MS = 32
        const val STEP_MS = 8

        fun startFrames(rate: Int, minimumFrames: Int, capacityFrames: Int): Int {
            val wanted = (rate.coerceAtLeast(8000).toLong() * START_MS / 1000).toInt()
            return wanted.coerceAtLeast(minimumFrames.coerceAtLeast(1)).coerceAtMost(capacityFrames.coerceAtLeast(1))
        }
    }
}
