package fyi.slot.konkr

import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.nio.file.Files

class CartLabelTwinsTest {
    @Test fun twinsAreTheSameTitleOfTheSameSystemInOtherForms() {
        val twins = CartLabelTwins.twins("megadrive/aladdin (usa).md")
        assertTrue("megadrive/aladdin (usa).zip" in twins)
        assertTrue("megadrive/aladdin (usa).bin" in twins)
        assertFalse("megadrive/aladdin (usa).md" in twins)
        assertTrue(twins.all { it.startsWith("megadrive/aladdin (usa).") })
        assertEquals(emptyList<String>(), CartLabelTwins.twins("snes/readme.txt"))
        assertEquals(emptyList<String>(), CartLabelTwins.twins("snes/noextension"))
    }

    @Test fun aLabelIsCopiedBetweenFormsInBothDirectionsAndNeverMoved() {
        val files = Files.createTempDirectory("slot-twins").toFile()
        val carried = mutableListOf<String>()
        CartLabelPaths.carried = { carried.add(it) }
        try {
            // Unit tests have no native library: a cart's portable name is its address.
            val zip = "content://roms/megadrive/Aladdin (USA).zip"
            val md = "content://roms/megadrive/Aladdin (USA).md"
            val labels = File(files, "Labels").apply { mkdirs() }
            File(labels, GameKeys.fnv(zip) + ".png").writeBytes(byteArrayOf(1, 2, 3))
            // The unzipped game takes its .zip's label; the .zip keeps its own.
            assertArrayEquals(byteArrayOf(1, 2, 3), CartLabelPaths.file(files, md).readBytes())
            assertEquals(listOf(md), carried)
            assertTrue(File(labels, GameKeys.fnv(zip) + ".png").isFile)
            // And the other way: a .sfc's label for its .zip.
            val sfc = "content://roms/snes/F-Zero (USA).sfc"
            val sfcZip = "content://roms/snes/F-Zero (USA).zip"
            File(labels, GameKeys.fnv(sfc) + ".png").writeBytes(byteArrayOf(7))
            assertArrayEquals(byteArrayOf(7), CartLabelPaths.file(files, sfcZip).readBytes())
            // A label it has is never overwritten, nor carried again.
            CartLabelPaths.file(files, md).writeBytes(byteArrayOf(9))
            carried.clear()
            assertArrayEquals(byteArrayOf(9), CartLabelPaths.file(files, md).readBytes())
            assertEquals(emptyList<String>(), carried)
            // Another game has nothing to take.
            assertFalse(CartLabelPaths.file(files, "content://roms/megadrive/Sonic (USA).md").exists())
            // A Cart Studio shell follows the same way.
            val studio = File(files, "Studio").apply { mkdirs() }
            File(studio, GameKeys.fnv(zip) + ".shell").writeText("md_ea")
            val shell = File(studio, GameKeys.fnv(md) + ".shell")
            assertTrue(GameKeys.copyFromTwin(studio, md, ".shell", shell))
            assertEquals("md_ea", shell.readText())
        } finally {
            CartLabelPaths.carried = null
            files.deleteRecursively()
        }
    }
}
