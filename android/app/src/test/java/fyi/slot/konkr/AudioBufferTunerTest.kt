package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AudioBufferTunerTest {
    @Test fun startsAtRetroArchsThirtyTwoMilliseconds() {
        assertEquals(1536, AudioBufferTuner(48000, 480, 4104).frames)
    }

    @Test fun oneStepAboveAndroidsMinimumNeverAboveTheTrack() {
        // The KONKR: minimum 2052 frames (43 ms), so 2436 (51 ms).
        assertEquals(2436, AudioBufferTuner(48000, 2052, 4104).frames)
        assertEquals(2384, AudioBufferTuner(48000, 2000, 4104).frames)
        assertEquals(1000, AudioBufferTuner(48000, 480, 1000).frames)
    }

    @Test fun theOdin3sSoundIsNotAnEighthOfASecondLate() {
        // Its minimum: 5766 frames (120 ms), in a track of 11532.
        val tuner = AudioBufferTuner(48000, 5766, 11532)
        assertEquals(3072, tuner.frames)
        assertEquals(3456, tuner.afterUnderruns(1))
        assertEquals(4080, AudioBufferTuner(48000, 5766, 11532, 85).frames)
    }

    @Test fun aNintendo64GameStartsWithTheWholeReserve() {
        // The KONKR: 85 ms at once, instead of 51 ms growing by 8.
        assertEquals(4080, AudioBufferTuner(48000, 2052, 4104, 85).frames)
        assertEquals(4000, AudioBufferTuner(48000, 2052, 4000, 85).frames)
    }

    @Test fun growsByEightMillisecondsOnUnderrunsUpToTheWholeTrack() {
        val tuner = AudioBufferTuner(48000, 480, 2000)
        assertNull(tuner.afterUnderruns(0))
        assertEquals(1920, tuner.afterUnderruns(3))
        assertEquals(2000, tuner.afterUnderruns(1))
        assertNull(tuner.afterUnderruns(5))
        assertEquals(2000, tuner.frames)
    }
}
