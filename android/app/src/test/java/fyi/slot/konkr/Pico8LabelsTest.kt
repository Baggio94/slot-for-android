package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** A .p8 text cart's own label (Reddit 2026-12-07). */
class Pico8LabelsTest {
    private fun cart(label: List<String>?): ByteArray = buildString {
        append("pico-8 cartridge // http://www.pico-8.com\nversion 41\n__lua__\nprint('hi')\n")
        if (label != null) {
            append("__label__\n")
            label.forEach { append(it).append("\r\n") }
        }
        append("__gff__\n0000\n")
    }.toByteArray()

    @Test
    fun theLabelSectionIsDrawnInPico8Colours() {
        val rows = List(128) { y -> if (y == 0) "08g" + "0".repeat(125) else "7".repeat(128) }
        val pixels = Pico8Labels.textLabelPixels(cart(rows))!!
        assertEquals(128 * 128, pixels.size)
        assertEquals(0xff000000.toInt(), pixels[0])
        // Red 8 (#ff004d) and extra colour g (#291814), low two bits cleared as in a .p8.png.
        assertEquals(0xfffc004c.toInt(), pixels[1])
        assertEquals(0xff281814.toInt(), pixels[2])
        assertEquals(0xfffcf0e8.toInt(), pixels[128 * 127 + 127])
    }

    @Test
    fun aCartWithoutALabelHasNone() {
        assertNull(Pico8Labels.textLabelPixels(cart(null)))
        assertNull(Pico8Labels.textLabelPixels(cart(List(128) { "0".repeat(128) })))
    }

    @Test
    fun aShortSectionStopsAtTheNextOne() {
        val pixels = Pico8Labels.textLabelPixels(cart(listOf("c".repeat(128))))!!
        assertEquals(0xff28acfc.toInt(), pixels[0])
        assertEquals(0xff000000.toInt(), pixels[128])
    }
}
