package fyi.slot.konkr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class OwnControlsTest {
    /** Android calls some handhelds' own controls external: they are still
     *  the handheld's, not a controller beside it. */
    @Test
    fun aHandheldsOwnControlsAreItsOwn() {
        assertTrue(handheldsOwn(false, 0, 0, "gpio-keys"))
        assertTrue(handheldsOwn(true, 0x045e, 0x028e, "Microsoft X-Box 360 pad"))
        assertTrue(handheldsOwn(true, 0x2022, 0x3002, "Retroid Pocket Controller"))
        assertTrue(handheldsOwn(true, 0, 0, "Retrogame_Joypad"))
        assertTrue("the Odin 3's", handheldsOwn(true, 0x2020, 0x0111, "Odin Controller"))
        assertFalse(handheldsOwn(true, 0x2dc8, 0x6001, "8BitDo SN30 Pro"))
    }
}
