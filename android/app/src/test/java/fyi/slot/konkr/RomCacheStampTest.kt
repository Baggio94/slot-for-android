package fyi.slot.konkr

import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/** Issue #186: a ROM replaced under the same name. */
class RomCacheStampTest {
    private val dir = Files.createTempDirectory("slot-rom-cache").toFile()
    private val game = "ab".repeat(32)
    private val old = RomCacheStamp.Source(2048, 1_000)

    @After fun clean() { dir.deleteRecursively() }

    private fun copy(ext: String, size: Int = 2048) = File(dir, "$game.$ext").also { it.writeBytes(ByteArray(size)) }

    @Test fun aNewVersionOfAHackUnderTheSameNameIsTheOnePlayed() {
        val rom = copy("gbc")
        RomCacheStamp.write(dir, game, "gbc", old)
        assertFalse(RomCacheStamp.dropStale(dir, game, "gbc", old))
        assertTrue("the same file isn't copied again", rom.isFile)
        // As long as the old one, as hacks are: its date tells.
        assertTrue(RomCacheStamp.dropStale(dir, game, "gbc", old.copy(modified = 2_000)))
        assertFalse(rom.exists())
    }

    @Test fun aNewZipIsOpenedAgainToKnowWhatIsInIt() {
        val rom = copy("gb")
        val type = File(dir, "$game.type").also { it.writeText("gb") }
        RomCacheStamp.write(dir, game, "zip", old)
        assertFalse(RomCacheStamp.dropStale(dir, game, "zip", old))
        assertTrue(RomCacheStamp.dropStale(dir, game, "zip", old.copy(size = 999)))
        assertFalse(rom.exists() || type.exists())
    }

    @Test fun aCopyFromBeforeIsMadeAgainOnceUnlessItIsBig() {
        val small = copy("gbc")
        assertTrue(RomCacheStamp.dropStale(dir, game, "gbc", old))
        assertFalse(small.exists())
        val length = 33L shl 20
        val big = File(dir, "$game.z64")
        java.io.RandomAccessFile(big, "rw").use { it.setLength(length) }
        assertFalse(RomCacheStamp.dropStale(dir, game, "z64", RomCacheStamp.Source(length, 5)))
        assertTrue(big.isFile)
        // Known from now on.
        assertTrue(RomCacheStamp.dropStale(dir, game, "z64", RomCacheStamp.Source(length, 6)))
        assertFalse(big.exists())
    }

    @Test fun aFileThatSaysNothingKeepsItsCopy() {
        val rom = copy("gbc")
        assertFalse(RomCacheStamp.dropStale(dir, game, "gbc", null))
        assertTrue(rom.isFile)
    }

    @Test fun aSaveWaitingInTheTransferPakStays() {
        copy("z64")
        val pak = listOf("gb", "sav", "tpak").map { File(dir, "$game.z64.$it").apply { writeText("pak") } }
        RomCacheStamp.write(dir, game, "z64", old)
        assertTrue(RomCacheStamp.dropStale(dir, game, "z64", old.copy(modified = 2_000)))
        assertTrue(pak.all { it.isFile })
    }

    @Test fun aStampGoesWithItsCopy() {
        copy("gbc")
        RomCacheStamp.write(dir, game, "gbc", old)
        RomCacheStamp.write(dir, "cd".repeat(32), "gba", old)
        File(dir, "$game.src").writeText("3.2.2-beta3's")
        RomCacheStamp.trim(dir)
        assertEquals(setOf("$game.gbc", "$game.gbc.src"), dir.list()!!.toSet())
    }
}
