package fyi.slot.konkr

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import java.io.File
import java.nio.file.Files

class RommSetAsideTest {
    @Test fun theLastThreeSavesSetAsideAreKept() {
        val dir = Files.createTempDirectory("romm-aside").toFile()
        val file = File(dir, "Game.srm.romm")
        for (n in 1..4) RommSaves.setAside(file, byteArrayOf(n.toByte()))
        assertArrayEquals(byteArrayOf(4), file.readBytes())
        assertArrayEquals(byteArrayOf(3), File(dir, "Game.srm.romm.1").readBytes())
        assertArrayEquals(byteArrayOf(2), File(dir, "Game.srm.romm.2").readBytes())
        assertFalse(File(dir, "Game.srm.romm.3").exists())
        // The same bytes again: nothing moves.
        RommSaves.setAside(file, byteArrayOf(4))
        assertArrayEquals(byteArrayOf(3), File(dir, "Game.srm.romm.1").readBytes())
        dir.deleteRecursively()
    }
}
