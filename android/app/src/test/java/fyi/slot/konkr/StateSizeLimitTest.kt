package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Test

/** 3.5.0: a Nintendo 64 save state of 3 MB was written in the states folder,
 *  then refused as it was read back: "couldn't be copied to your state folder". */
class StateSizeLimitTest {
    @Test fun aNintendo64SaveStateOverTwoMegabytesIsCopiedToTheStatesFolder() {
        for (slot in ManualStateLinks.SUFFIXES + ".state.auto") for (end in listOf("", ".png")) {
            val name = "Perfect Dark (USA) (Rev 1)$slot$end"
            assertEquals(name, RetroArchStorage.MAX_STATE, RetroArchStorage.limitOf(name))
        }
    }

    @Test fun aCartridgesOwnSaveKeepsItsSmallerLimit() {
        for (name in listOf("Perfect Dark (USA) (Rev 1).srm", "Perfect Dark (USA) (Rev 1).rtc",
            "My.state of mind.srm", "Game.srm.before-slot", "Game.sav")) {
            assertEquals(name, RetroArchStorage.MAX_SAVE, RetroArchStorage.limitOf(name))
        }
    }
}
