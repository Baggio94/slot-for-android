package fyi.slot.konkr

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/** Issue #116: a save RetroArch compressed (SaveRAM Compression) was given to
 *  the game as it was; the game found none, and its new one took its place. */
class CompressedSaveTest {
    private val save = ByteArray(32 * 1024) { (it * 7 / 3).toByte() }
    private val compressed = RetroArchCompression.encode(save)
    /** Cut short by a copy that stopped. */
    private val damaged = compressed.copyOf(compressed.size - 5)

    private fun inFolder(test: (File) -> Unit) {
        val dir = Files.createTempDirectory("slot-compressed").toFile()
        try { test(dir) } finally { dir.deleteRecursively() }
    }

    @Test fun aGamePlaysOnFromASaveRetroArchCompressed() {
        assertTrue(RetroArchCompression.isRzip(compressed))
        assertArrayEquals(save, RetroArchStorage.unpackedSave(compressed))
        assertSame("any other save stays as it is", save, RetroArchStorage.unpackedSave(save))
    }

    @Test fun aCompressedSaveThatCannotBeOpenedIsNeverWrittenOver() {
        // What the folder's write meets first: it stops there.
        assertThrows(java.io.IOException::class.java) {
            RetroArchStorage.heldInFolder("Game.srm", damaged, isState = false)
        }
        assertThrows("too big for a save", IllegalArgumentException::class.java) {
            RetroArchStorage.unpackedSave(compressed, limit = 1024)
        }
    }

    @Test fun theSameSaveCompressedIsNotAnotherSave() {
        // RetroArch compressed what slot. wrote: nothing to ask, nothing to
        // write, no .before-slot beside it (#187).
        assertArrayEquals(save, RetroArchStorage.heldInFolder("Game.srm", compressed, isState = false))
        inFolder { files ->
            RetroArchStorage.rememberSynced(files, "tree", "mGBA", "Game.srm", save, taken = true)
            assertFalse(RetroArchStorage.keepsBeforeSlot(files, "tree", "mGBA", "Game.srm",
                RetroArchStorage.heldInFolder("Game.srm", compressed, isState = false)))
        }
        // A state keeps its own rules, compressed or not.
        assertSame(compressed, RetroArchStorage.heldInFolder("Game.state.auto", compressed, isState = true))
    }

    @Test fun aCompressedSaveFromTheSlotFolderIsUnpackedWithItsDate() = inFolder { dir ->
        val file = File(dir, "Game.srm").apply { writeBytes(compressed); setLastModified(1_700_000_000_000) }
        RetroArchStorage.unpackOwn(file)
        assertArrayEquals(save, file.readBytes())
        assertEquals("not the newest of two cores' saves for that", 1_700_000_000_000, file.lastModified())
        assertEquals(listOf("Game.srm"), dir.list()!!.toList())
    }

    @Test fun anUnreadableSaveFromTheSlotFolderIsKeptBeside() = inFolder { dir ->
        val file = File(dir, "Game.srm").apply { writeBytes(damaged) }
        repeat(2) { RetroArchStorage.unpackOwn(file) }
        assertArrayEquals(damaged, File(dir, "Game.srm.before-slot").readBytes())
        assertEquals("once", 2, dir.list()!!.size)
    }

    @Test fun anOrdinarySaveIsNotTouched() = inFolder { dir ->
        val file = File(dir, "Game.srm").apply { writeBytes(save); setLastModified(1_700_000_000_000) }
        RetroArchStorage.unpackOwn(file)
        assertNull(RetroArchStorage.unpackOwn(File(dir, "Never played.srm")))
        assertArrayEquals(save, file.readBytes())
        assertEquals(1_700_000_000_000, file.lastModified())
        assertEquals(1, dir.list()!!.size)
    }
}
