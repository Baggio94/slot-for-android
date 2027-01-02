package fyi.slot.konkr

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

class RommUnsentTest {
    private val dir = Files.createTempDirectory("romm-unsent").toFile()
    private val emerald = RommUnsent.Mark("content://roms/gba/Emerald.gba", "mGBA", "Emerald", true, true)
    private val sonic = RommUnsent.Mark("content://roms/md/Sonic é.md", "Genesis Plus GX", "Sonic é", false, false)

    @After fun clean() { dir.deleteRecursively() }

    @Test fun aSaveTheServerDidNotGetGoesAgainWithoutPlayingTheGame() {
        RommUnsent.add(dir, sonic)
        File(dir, dir.list()!!.single()).setLastModified(1_000L)
        RommUnsent.add(dir, emerald)
        RommUnsent.add(dir, emerald)
        // Once each, the oldest first, with all that finds their files.
        assertEquals(listOf(sonic, emerald), RommUnsent.list(dir))
        RommUnsent.remove(dir, sonic)
        assertEquals(listOf(emerald), RommUnsent.list(dir))
        RommUnsent.remove(dir, emerald)
        assertEquals(emptyList<RommUnsent.Mark>(), RommUnsent.list(dir))
    }

    @Test fun anUnreadableMarkNeverStopsTheOthers() {
        File(dir, "x.mgba.unsent").writeText("{")
        RommUnsent.add(dir, emerald)
        assertEquals(listOf(emerald), RommUnsent.list(dir))
        assertEquals(emptyList<RommUnsent.Mark>(), RommUnsent.list(File(dir, "absent")))
    }

    @Test fun aNewerSaveFromAnotherHandheldIsNeverOverwritten() {
        val record = File(dir, "game.mgba.json")
        RommUnsent.sending(record, "sent")
        val ours = { sha: String -> RommUnsent.isOurs(record, sha) }
        assertEquals(RommUnsent.Over.SEND, RommUnsent.over(false, "here", ours) { error("not downloaded") })
        assertEquals(RommUnsent.Over.ASK, RommUnsent.over(true, "here", ours) { "other" })
    }

    @Test fun aSaveThatArrivedWhenTheWifiWentIsNotTakenForAnotherHandhelds() {
        val record = File(dir, "game.mgba.json")
        val ours = { sha: String -> RommUnsent.isOurs(record, sha) }
        RommUnsent.sending(record, "sent")
        // Unchanged here since: nothing to send. Played on since: it goes.
        assertEquals(RommUnsent.Over.THERE, RommUnsent.over(true, "sent", ours) { "sent" })
        assertEquals(RommUnsent.Over.SEND, RommUnsent.over(true, "here", ours) { "sent" })
        RommUnsent.arrived(record)
        assertFalse(ours("sent"))
    }

    @Test fun aSaveWaitingForThePlayersAnswerKeepsItsStateHereToo() {
        val sent = mutableListOf<String>()
        RommUnsent.saveThenState({ asked -> asked(); null }, { sent += "state"; null })
        assertEquals(emptyList<String>(), sent)
        RommUnsent.saveThenState({ sent += "save"; null }, { sent += "state"; null })
        assertEquals(listOf("save", "state"), sent)
    }

    @Test fun onlyAServerOutOfReachMakesTheOthersWait() {
        assertTrue(RommUnsent.away(java.net.ConnectException()))
        assertTrue(RommUnsent.away(java.net.SocketTimeoutException()))
        assertTrue(RommUnsent.away(java.net.SocketException("Software caused connection abort")))
        assertTrue(RommUnsent.away(java.io.IOException("unexpected end of stream", java.io.EOFException())))
        assertFalse(RommUnsent.away(java.io.IOException("RomM save upload HTTP 413")))
    }
}
