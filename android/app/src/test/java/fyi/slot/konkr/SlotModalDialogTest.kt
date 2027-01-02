package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SlotModalDialogTest {
    /** Lines of [letters] in a 500 wide window, each as tall as the letters
     *  and half again. */
    private fun height(letters: Int, sp: Float): Int =
        Math.ceil(letters * sp / 500.0).toInt() * (sp * 1.5f).toInt()

    @Test fun aLongSentenceIsShownWholeOnASquareScreen() {
        // It fits: the usual letters.
        assertEquals(15f, SlotModalDialog.messageSize(140) { height(180, it) }, 0f)
        // One line too many: smaller letters, no cut sentence.
        val size = SlotModalDialog.messageSize(120) { height(190, it) }
        assertEquals(13f, size, 0f)
        assertTrue(height(190, size) <= 120)
        // Never too small to be read.
        assertEquals(11f, SlotModalDialog.messageSize(10) { height(900, it) }, 0f)
    }
}
