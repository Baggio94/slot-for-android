package fyi.slot.konkr

/**
 * Handles Android AudioTrack's documented short-write outcomes without
 * discarding the unwritten tail of an interleaved PCM16 stereo chunk.
 * The writer is inlined to avoid a hot-path lambda allocation.
 *
 * Never alters the samples, their rate, the queue or the playback buffer.
 * A bounded attempt count prevents pathological drivers from looping forever.
 */
internal object AudioWritePolicy {
    /** Home console netplay: up to 45ms (the reserve ra_sync.rs keeps,
     * HOME_NETPLAY_RESERVE_MS), never more than half the actual writable
     * track. The core and input clocks are untouched. */
    fun homePreloadFrames(rate: Int, bufferFrames: Int): Int =
        minOf((rate.coerceAtLeast(0).toLong() * 45 / 1000).toInt(),
            bufferFrames.coerceAtLeast(0) / 2)

    fun homePreloadShorts(count: Int, submittedFrames: Long, targetFrames: Int): Int =
        minOf(count, (targetFrames.toLong() - submittedFrames).coerceAtLeast(0L)
            .times(2).coerceAtMost(Int.MAX_VALUE.toLong()).toInt())

    inline fun writeComplete(
        samples: ShortArray,
        start: Int = 0,
        length: Int = samples.size - start,
        writer: (offset: Int, remaining: Int) -> Int,
    ): Int {
        require(start >= 0 && length >= 0 && length <= samples.size - start)
        var offset = start
        val end = start + length
        var attempts = 0
        while (offset < end && attempts < 64) {
            val left = end - offset
            val count = writer(offset, left)
            if (count <= 0 || count > left) break
            offset += count
            attempts++
        }
        return offset - start
    }
}
