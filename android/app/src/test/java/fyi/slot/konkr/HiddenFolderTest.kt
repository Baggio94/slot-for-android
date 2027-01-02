package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The slot. folder Android says is empty, while its files are there. */
class HiddenFolderTest {
    /** Android's storage: a name already taken gets a number. */
    private class Storage(vararg names: String) {
        val held = names.toMutableList()
        fun make(asked: String): String {
            var name = asked
            var n = 0
            while (held.any { it.equals(name, ignoreCase = true) }) name = "$asked (${++n})"
            held += name
            return name
        }
    }

    @Test
    fun theSlotFolderIsNotCopiedAgainBesideItselfWhenAndroidHidesIt() {
        val full = Storage("Saves", "States", "Labels")
        assertTrue(hidesItsFiles(full::make) { full.held -= it })
        assertEquals("nothing is left behind", listOf("Saves", "States", "Labels"), full.held)
        // Copies an older version left are no reason to make one more.
        val copied = Storage("Saves", "Saves (1)", "Saves (2)")
        assertTrue(hidesItsFiles(copied::make) { copied.held -= it })
        assertEquals(3, copied.held.size)
        val small = Storage("saves")
        assertTrue("a folder in small letters", hidesItsFiles(small::make) { small.held -= it })
    }

    @Test
    fun aFolderReallyEmptiedIsFilledAgain() {
        val empty = Storage()
        assertFalse(hidesItsFiles(empty::make) { empty.held -= it })
        assertTrue(empty.held.isEmpty())
    }

    @Test
    fun onlyANumberAndroidAddedIsACopy() {
        assertTrue(numberedCopy("Beetle PCE", "Beetle PCE (12)"))
        assertFalse(numberedCopy("Beetle PCE", "Beetle PCE"))
        assertFalse(numberedCopy("Beetle PCE", "Beetle PCE Fast"))
        assertFalse(numberedCopy("Golden Sun", "Golden Sun (USA)"))
    }
}
