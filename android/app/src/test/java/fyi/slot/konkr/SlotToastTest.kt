package fyi.slot.konkr

import fyi.slot.konkr.SlotToast.Place
import org.junit.Assert.assertEquals
import org.junit.Test

class SlotToastTest {
    private fun place(resumed: Boolean = true, returning: Boolean = false, playing: Boolean = false,
                      focused: Boolean = true, tries: Int = 1) =
        SlotToast.place(resumed, returning, playing, focused, tries)

    /** Android answers for the picker before slot. is back in front. */
    @Test
    fun aMessageAfterChoosingAFolderTakesTheButtonsPlace() {
        assertEquals(Place.WAIT, place(resumed = false, returning = true, focused = false))
        assertEquals(Place.WAIT, place(focused = false, tries = 5))
        assertEquals(Place.SLOT, place(tries = 8))
    }

    /** On the KPA (Android 12) the choice comes while slot. is stopped: the
     *  message was still Android's, over the buttons (3.5.0-fixes12). */
    @Test
    fun aFolderChosenBeforeSlotStartsAgainWaitsForIt() {
        val returning = SlotToast.returning(resumed = false, started = false, answered = true)
        assertEquals(Place.WAIT, place(resumed = false, returning = returning, focused = false))
        // Behind another app, with no answer: Android's toast.
        assertEquals(false, SlotToast.returning(resumed = false, started = false, answered = false))
        assertEquals(false, SlotToast.returning(resumed = true, started = true, answered = false))
    }

    @Test
    fun aMessageUnderAnotherWindowIsNeverLost() {
        // The picker opened over slot.: Android's toast is above it.
        assertEquals(Place.ANDROID, place(resumed = false, focused = false))
        // A window that stays open, or slot. not coming back after all.
        assertEquals(Place.ANDROID, place(focused = false, tries = 30))
        assertEquals(Place.ANDROID, place(resumed = false, returning = true, focused = false, tries = 30))
        assertEquals(Place.ANDROID, place(playing = true))
    }

    /** "HD textures on" stayed over ES-DE once the game was left: slot. is
     *  paused before its next look at the game (Odin 3, 2027-01-01). */
    @Test
    fun aGamesMessageDoesNotFollowThePlayerBackToTheFrontend() {
        val leave = java.io.File("src/main/java/fyi/slot/konkr/MainFrontend.kt").readText()
            .substringAfter("fun MainActivity.pollFrontendLeave()").substringBefore("\n}")
        val closed = leave.indexOf("SlotToast.closeGameMessage()")
        assertEquals(true, closed in 0 until leave.indexOf("bringFrontendBack()"))
    }
}
