package fyi.slot.konkr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A game waits for the BIOS folder only when its system reads one (the N64: 0.1 s, 2026-12-31). */
class BiosWaitTest {
    @Test fun onlyASystemWithABiosWaitsForTheBiosFolder() {
        for (ext in listOf("z64", "n64", "v64", "nes", "sfc", "ngp", "ws", "pce"))
            assertFalse(ext, BiosLibrary.mayRead(ext))
        for (ext in listOf("gba", "gb", "gbc", "md", "sms", "gg", "lnx", "min", "neo", "zip", "p8", "ndd"))
            assertTrue(ext, BiosLibrary.mayRead(ext))
    }
}
