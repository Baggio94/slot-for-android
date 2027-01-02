package fyi.slot.konkr

import android.content.pm.ActivityInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Issue #167: slot. upside down on a phone whose controller has the USB port
 *  on the other side. */
class ScreenSideTest {
    @Test fun aPhoneTurnsSlotToTheSideItIsHeld() {
        for ((maker, model) in listOf("Xiaomi" to "2312DRA50G", "samsung" to "SM-S928B", "Google" to "Pixel 9")) {
            assertTrue(model, ScreenSide.isPhone(telephony = true, ownGamepad = false, maker, maker, model))
        }
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE,
            ScreenSide.orientation(square = false, phone = true, tilting = false))
    }

    @Test fun aHandheldNeverTurnsOver() {
        // Even one whose Android says it makes calls.
        for ((maker, model) in listOf("Moorechip" to "Retroid Pocket Classic", "Moorechip" to "Retroid Pocket Nova",
                "ARBOR" to "GT78-VN", "AYN" to "Odin3", "QUALCOMM" to "Odin2", "Anbernic" to "RG Rotate",
                "Anbernic" to "RG405M", "AYANEO" to "Pocket DMG", "KONKR" to "Pocket Block", "GPD" to "GPD XP Plus")) {
            assertFalse(model, ScreenSide.isPhone(telephony = true, ownGamepad = false, maker, maker, model))
        }
        assertFalse("one slot. doesn't know, with its own gamepad",
            ScreenSide.isPhone(telephony = true, ownGamepad = true, "Acme", "Acme", "Play 1"))
        assertFalse("one that makes no calls",
            ScreenSide.isPhone(telephony = false, ownGamepad = false, "Acme", "Acme", "Play 1"))
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE,
            ScreenSide.orientation(square = false, phone = false, tilting = false))
    }

    @Test fun theRgRotatesSquareScreenIsLeftAsItWas() {
        for (tilting in listOf(false, true)) assertEquals(ActivityInfo.SCREEN_ORIENTATION_NOSENSOR,
            ScreenSide.orientation(square = true, phone = false, tilting = tilting))
    }

    @Test fun aGamePlayedByTiltingKeepsTheScreenStill() {
        assertEquals(ActivityInfo.SCREEN_ORIENTATION_LOCKED,
            ScreenSide.orientation(square = false, phone = true, tilting = true))
    }
}
