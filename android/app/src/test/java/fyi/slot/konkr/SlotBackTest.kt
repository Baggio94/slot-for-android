package fyi.slot.konkr

import android.view.KeyEvent
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SlotBackTest {
    /** Odin 3, Siham 2027-01-02: one press of Back ejected the cartridge,
     *  where the Retroid Pocket Nova's opened the game menu. */
    @Test fun back_is_the_slot_button_on_every_handheld() {
        assertTrue(isSlotBack(KeyEvent.KEYCODE_BACK, KeyEvent.FLAG_FROM_SYSTEM, virtual = false))
        assertFalse(isSlotBack(KeyEvent.KEYCODE_BUTTON_B, 0, virtual = false))
    }

    /** The gesture has no hold: the engine opens the menu (back_gesture). */
    @Test fun a_swipe_from_the_edge_is_not_a_button() {
        assertFalse(isSlotBack(KeyEvent.KEYCODE_BACK, 0, virtual = true))
        assertFalse(isSlotBack(KeyEvent.KEYCODE_BACK, KeyEvent.FLAG_VIRTUAL_HARD_KEY, virtual = false))
        assertFalse("Android's own, made from B", isSlotBack(KeyEvent.KEYCODE_BACK, KeyEvent.FLAG_FALLBACK, virtual = false))
    }
}
