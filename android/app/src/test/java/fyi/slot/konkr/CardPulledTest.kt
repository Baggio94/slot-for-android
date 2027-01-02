package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Test

/** 3.5.0: the SD card taken out during a Nintendo 64 game with its HD texture
 *  pack on it closed slot.: Android ends an app that keeps a file open there. */
class CardPulledTest {
    private val pack = "/storage/6B81-0916/slot/Textures/N64/SUPER MARIO 64_HIRESTEXTURES.hts"
    private val track = "/storage/6B81-0916/ROMs/snes/Zelda-12.pcm"

    @Test fun takingTheCardOutLetsGoOfThePackAndTheSoundtrackTheGameReads() {
        val open = mapOf(70 to pack, 76 to pack, 80 to track, 81 to "/storage/6B81-0916/ROMs/snes/Zelda.msu")
        assertEquals(listOf(70, 76, 80, 81), CardPulled.heldByGame(open, "6b81-0916"))
    }

    @Test fun aPackRemovedWhileItsGameRunsIsLetGoToo() {
        assertEquals(listOf(106), CardPulled.heldByGame(mapOf(106 to "$pack (deleted)"), "6B81-0916"))
    }

    @Test fun aPackOnTheHandheldAndTheAppsOwnFilesAreLeftAlone() {
        val open = mapOf(
            3 to "/dev/null", 9 to "socket:[1234]",
            10 to "/storage/emulated/0/slot/Textures/N64/SUPER MARIO 64_HIRESTEXTURES.hts",
            11 to "/storage/1111-2222/slot/Textures/N64/SUPER MARIO 64_HIRESTEXTURES.hts",
            // being copied to the card: it must fail, not write into nothing
            12 to "/storage/6B81-0916/slot/States/Snes9x/Zelda.state")
        assertEquals(emptyList<Int>(), CardPulled.heldByGame(open, "6B81-0916"))
    }
}
