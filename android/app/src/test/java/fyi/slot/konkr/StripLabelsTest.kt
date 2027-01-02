package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class StripLabelsTest {
    @get:Rule val folder = TemporaryFolder()

    @Test
    fun onlyRumbleCartsHaveAStrip() {
        for (mapper in 0x1c..0x1e) assertTrue(StripLabels.rumble(mapper))
        for (mapper in listOf(-1, 0x00, 0x1b, 0x22, 0xfc)) assertFalse(StripLabels.rumble(mapper))
    }

    @Test
    fun aLabelChosenSinceNeverWearsTheAutomaticLabelsStrip() {
        val label = File(folder.newFolder("Labels"), "00ff.png").apply { writeBytes(ByteArray(40)) }
        StripLabels.save(folder.root, "00ff", 40, byteArrayOf(1, 2, 3))
        assertTrue(StripLabels.file(folder.root, label).isFile)
        label.writeBytes(ByteArray(52))
        assertFalse(StripLabels.file(folder.root, label).isFile)
        // The next one takes its place.
        StripLabels.save(folder.root, "00ff", 52, byteArrayOf(4))
        assertEquals(listOf("00ff-52.png"), File(folder.root, "Strips").list()!!.toList())
    }

    @Test
    fun theSameLabelSavedByAnotherHandheldIsStillTheAutomaticOne() {
        val label = IntArray(256) { (0xff shl 24) or (it * 0x010101) }
        val again = IntArray(256) { (0xff shl 24) or (minOf(it + 5, 255) * 0x010101) }
        val other = IntArray(256) { (0xff shl 24) or ((255 - it) * 0x010101) }
        assertTrue(StripLabels.close(label, again))
        assertFalse(StripLabels.close(label, other))
    }
}
