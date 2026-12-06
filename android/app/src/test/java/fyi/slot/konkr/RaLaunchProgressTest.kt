package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class RaLaunchProgressTest {
    @Test
    fun readsTheLaunchNoticesCount() {
        assertEquals(1 to 16, launchProgress("You have 1 of 16 achievements unlocked"))
        assertEquals(0 to 42, launchProgress("You have 0 of 42 achievements unlocked."))
    }

    @Test
    fun noBarWithoutACount() {
        assertNull(launchProgress("This game has no achievements"))
        assertNull(launchProgress("You have 0 of 0 achievements unlocked"))
        assertNull(launchProgress("You have 5 of 3 achievements unlocked"))
    }
}
