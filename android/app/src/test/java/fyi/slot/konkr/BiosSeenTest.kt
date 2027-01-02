package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.nio.file.Files

/** All the BIOS were read again at each start, 0.3 s of a game's launch from a frontend (2026-12-31). */
class BiosSeenTest {
    @Test fun aBiosIsReadAgainOnlyWhenItOrSlotsCopyChanged() {
        val copy = Files.createTempFile("neogeo", ".zip").toFile()
        try {
            copy.writeText("copy")
            copy.setLastModified(1_000_000_000_000)
            fun now(document: String = "primary:BIOS/neogeo.zip", size: Long = 9, modified: Long = 5) =
                BiosLibrary.seen(document, size, modified, copy)
            val before = now()
            assertEquals(before, now())
            assertNotEquals("another file", before, now(document = "primary:Other/neogeo.zip"))
            assertNotEquals("replaced", before, now(size = 10))
            assertNotEquals("replaced by one as long", before, now(modified = 6))
            copy.setLastModified(1_000_000_005_000)
            assertNotEquals("RomM's took its place", before, now())
            assertNull("its provider doesn't say", now(modified = 0))
            copy.delete()
            assertNull("no copy", now())
        } finally { copy.delete() }
    }
}
