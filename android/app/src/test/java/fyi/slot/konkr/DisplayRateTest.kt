package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Test

class DisplayRateTest {
    @Test fun aScreenWithOneRateIsNeverAsked() {
        assertEquals(0, wantedDisplayRate(listOf(60f), 59_727))
        assertEquals(0, wantedDisplayRate(listOf(60f, 59.94f), 0))
        assertEquals(0, wantedDisplayRate(emptyList(), 0))
    }

    @Test fun aGameAsksForItsOwnRateAndTheMenusForTheFastest() {
        val rates = listOf(60f, 90f, 120.00001f)
        assertEquals(50_007, wantedDisplayRate(rates, 50_007))
        assertEquals(120_000, wantedDisplayRate(rates, 0))
    }
}
