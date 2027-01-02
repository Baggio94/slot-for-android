package fyi.slot.konkr

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/** A frontend's game opened while the slot. folder is still being read. */
class AheadGameTest {
    private fun inFiles(test: (File) -> Unit) {
        val files = Files.createTempDirectory("slot-files").toFile()
        try { test(files) } finally { files.deleteRecursively() }
    }

    private fun target(files: File, core: String = "mGBA", shared: Boolean = false, gba: Boolean = true): RetroArchStorage.Target {
        val lower = RetroArchStorage.coreLower(core)
        val saveCore = Systems.saveFolder(core)
        val saves = File(files, "Saves")
        File(saves, saveCore).mkdirs()
        return RetroArchStorage.Target("content://game", "Game", core,
            File(saves, "$saveCore/Game.${Systems.saveExtension(saveCore)}"), File(saves, "$saveCore/Game.rtc"),
            File(files, "States/$core/Game.state.auto"), File(saves, "ManualExports/abc.$lower"),
            File(saves, "abc.$lower.retroarch-import.state.auto"), File(saves, "abc.$lower.retroarch-export.state.auto"),
            null, null, gba, "abc", shared, saveCore)
    }

    private fun File.holds(text: String, at: Long) { parentFile!!.mkdirs(); writeText(text); setLastModified(at) }

    @Test fun aSaveFromTheFolderIsNeverUnderTheGameOpenedAhead() = inFiles { files ->
        val save = File(files, "Game.srm").apply { holds("before", 1_000_000_000_000) }
        val card = File(files, "Game.memcard")
        val steps = mutableListOf<String>()
        val ahead = AheadGame({ _, _ -> steps += "open"; true }, {
            steps += "closed"
            // The core's own save as it closes.
            save.writeText("closing"); card.writeText("closing")
            true
        })
        assertTrue(ahead.ask("content://game", "/rom", listOf(save, card)))
        ahead.letGo()
        assertEquals(listOf("open", "closed"), steps)
        assertEquals("before", save.readText())
        assertEquals(1_000_000_000_000, save.lastModified())
        assertFalse("it had none", card.exists())
        ahead.letGo()
        assertEquals("closed once", 2, steps.size)
        assertFalse("opened again from what came in", ahead.settle())
    }

    @Test fun onceOnScreenTheGameIsNeverClosedByTheFolder() {
        val ahead = AheadGame({ _, _ -> true }, { throw AssertionError("closed") })
        assertTrue(ahead.ask("content://game", "/rom", emptyList()))
        assertTrue(ahead.settle())
        ahead.letGo()
    }

    @Test fun aGameThatDoesNotCloseKeepsTheFolderAway() {
        val ahead = AheadGame({ _, _ -> true }, { false })
        ahead.ask("content://game", "/rom", emptyList())
        try { ahead.letGo(); throw AssertionError("written under it") } catch (_: java.io.IOException) { }
    }

    @Test fun aGameWithNothingToAskOrBringOpensAhead() = inFiles { files ->
        for (core in listOf("mGBA", "Mupen64Plus-Next", "FinalBurn Neo", "PokeDaisy")) {
            val game = target(files, core, gba = false)
            assertTrue("$core, never played", RetroArchStorage.opensAsItIs(files, game, false))
            game.saveLocal.holds("save", 2_000_000_000_000)
            assertTrue(core, RetroArchStorage.opensAsItIs(files, game, false))
            game.saveLocal.delete()
        }
    }

    @Test fun aGameWhoseLaunchChangesItsFilesWaitsForTheFolder() = inFiles { files ->
        val game = target(files, gba = false)
        fun waits(why: String, file: File, text: String = "x", at: Long = 1_000_000_000_000) {
            file.holds(text, at)
            assertFalse(why, RetroArchStorage.opensAsItIs(files, game, false))
            file.delete()
            assertTrue("$why: gone", RetroArchStorage.opensAsItIs(files, game, false))
        }
        game.saveLocal.holds("save", 900_000_000_000)
        game.saveLocal.writeBytes(RetroArchCompression.encode(ByteArray(8192)))
        assertFalse("RetroArch compressed it", RetroArchStorage.opensAsItIs(files, game, false))
        game.saveLocal.holds("save", 900_000_000_000)
        waits("the folder's save was chosen", RetroArchStorage.folderSaveMark(files, "mGBA", "Game"))
        for (mark in listOf("skip-resume.once", "state-stale.once", "state-export-protected"))
            waits(mark, File(files, "Saves/abc.mgba.$mark"))
        waits("RetroArch's state", game.stateImportLocal)
        waits("a state put there", game.stateDefaultLocal)
        waits("PokeDaisy played it last", File(game.saveLocal.path + ".holder"), "pokedaisy 12\n")
        waits("Gambatte's save is newer", File(files, "Saves/Gambatte/Game.srm"))
        File(game.saveLocal.path + ".holder").writeText("mgba 12\n")
        game.stateDefaultLocal.holds("own", 1)
        assertTrue("slot.'s own state", RetroArchStorage.opensAsItIs(files, game, true))
    }

    @Test fun twoDifferentSharedSavesAreAskedAboutFirst() = inFiles { files ->
        val game = target(files, shared = true)
        game.saveLocal.holds("one", 2_000)
        File(files, "Saves/gpSP/Game.srm").holds("two", 1_000)
        assertFalse(RetroArchStorage.opensAsItIs(files, game, false))
        File(files, "Saves/gpSP/Game.srm").holds("one", 3_000)
        assertTrue(RetroArchStorage.opensAsItIs(files, game, false))
        assertArrayEquals("one".toByteArray(), game.saveLocal.readBytes())
    }
}
