package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class N64TexturesTest {
    private fun header(name: String): ByteArray = ByteArray(0x40).also { bytes ->
        bytes[0] = 0x80.toByte(); bytes[1] = 0x37; bytes[2] = 0x12; bytes[3] = 0x40
        bytes.fill(' '.code.toByte(), 0x20, 0x34)
        name.toByteArray(Charsets.US_ASCII).copyInto(bytes, 0x20)
    }

    private fun swapped(bytes: ByteArray, size: Int) = ByteArray(bytes.size) { i ->
        bytes[i - i % size + size - 1 - i % size]
    }

    @Test fun aGameIsNamedAsGlideN64NamesItsPack() {
        val zelda = header("THE LEGEND OF ZELDA")
        // Whatever the dump's byte order, trailing spaces off.
        for (bytes in listOf(zelda, swapped(zelda, 2), swapped(zelda, 4))) {
            assertEquals("THE LEGEND OF ZELDA", N64Textures.ident(bytes))
        }
        // ':' becomes '-', as GLideN64 does.
        assertEquals("STAR WARS- ROGUE", N64Textures.ident(header("STAR WARS: ROGUE")))
        assertNull(N64Textures.ident(header("")))
        assertNull(N64Textures.ident(ByteArray(16)))
    }

    @Test fun theStreamedPackComesFirstInAnyCase() {
        val names = listOf("README.txt", "the legend of zelda_HIRESTEXTURES.htc",
            "THE LEGEND OF ZELDA_HIRESTEXTURES.hts", "SUPER MARIO 64_HIRESTEXTURES.htc")
        assertEquals("THE LEGEND OF ZELDA_HIRESTEXTURES.hts", N64Textures.packName(names, "THE LEGEND OF ZELDA"))
        assertEquals("SUPER MARIO 64_HIRESTEXTURES.htc", N64Textures.packName(names, "SUPER MARIO 64"))
        assertNull(N64Textures.packName(names, "MARIOKART64"))
        // The link carries GLideN64's own spelling.
        assertEquals("THE LEGEND OF ZELDA_HIRESTEXTURES.htc",
            N64Textures.linkName("THE LEGEND OF ZELDA", "the legend of zelda_HIRESTEXTURES.HTC"))
        assertTrue(N64Textures.isPackName("X_HIRESTEXTURES.hts"))
        assertFalse(N64Textures.isPackName("mupen64plus.ini"))
    }
}
