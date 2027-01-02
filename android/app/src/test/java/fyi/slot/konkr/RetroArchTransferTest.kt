package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a newly chosen folder is given: saves, RTCs, the auto-state and the
 *  manual slots that mirror the Polaroids, each with its picture. */
class RetroArchTransferTest {
    @Test fun savesAreTheSramAndTheClock() {
        assertTrue(RetroArchStorage.transferKind("Pokemon - Crystal Version (USA).srm", false))
        assertTrue(RetroArchStorage.transferKind("Pokemon - Crystal Version (USA).rtc", false))
        assertFalse(RetroArchStorage.transferKind("Game.srm.before-slot", false))
        assertFalse(RetroArchStorage.transferKind("Game.state.auto", false))
    }

    @Test fun statesAreTheAutoStateAndEveryPolaroidSlot() {
        for (name in listOf("Super Mario Bros. 3 (USA).state.auto", "Game.state", "Game.state1",
                "Game.state9", "Game.state.png", "Game.state4.png", "Game.state.auto.png")) {
            assertTrue(name, RetroArchStorage.transferKind(name, true))
        }
        for (name in listOf("Game.srm", "Game.state10", "Game.state.auto.before-slot",
                "Game.state1.before-transfer-20261107-230000", ".state", "Game.state.slot-20261107-230000")) {
            assertFalse(name, RetroArchStorage.transferKind(name, true))
        }
    }

    /** Another Save State Folder chosen got the states from before the
     *  first one, and the games went back to them. */
    @Test fun anotherFolderGetsWhereThePlayerIsNotWhereHeWas() {
        val dir = java.nio.file.Files.createTempDirectory("slot-transfer").toFile()
        val own = java.io.File(dir, "Pokemon.state.auto").apply { writeText("chapter 1"); setLastModified(1_000_000L) }
        assertEquals("no folder yet", null, RetroArchStorage.lastExportedTo(own))
        // The game closed since, with a folder chosen: its state went there.
        val mark = java.io.File(dir, ".Pokemon.state.auto.slot-folder-export")
        mark.writeText("content://first\ndigest\nstamp"); mark.setLastModified(2_000_000L)
        assertEquals("content://first", RetroArchStorage.lastExportedTo(own))
        // Closed again without a folder: slot.'s own is the last.
        own.setLastModified(3_000_000L)
        assertEquals(null, RetroArchStorage.lastExportedTo(own))
        dir.deleteRecursively()
    }
}
