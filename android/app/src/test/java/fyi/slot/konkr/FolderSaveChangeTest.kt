package fyi.slot.konkr

import fyi.slot.konkr.RetroArchStorage.FolderSaveAction
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

/** Issue #116: a save put in the save folder outside slot. is not silently
 *  covered by slot.'s own state any more. */
class FolderSaveChangeTest {
    private val slotSave = ByteArray(8192) { 1 }
    private val pasted = ByteArray(8192) { 2 }
    private val print = { bytes: ByteArray -> RetroArchStorage.digestOf(bytes) }

    @Test fun aPastedSaveAsksWhenSlotWouldResumeItsOwnState() {
        assertEquals(FolderSaveAction.ASK, RetroArchStorage.folderSaveAction(
            pasted, slotSave, print(slotSave), resumable = true, stateOutside = false))
    }

    @Test fun aGameNeverPlayedInSlotJustUsesTheFolderSave() {
        assertEquals(FolderSaveAction.NONE, RetroArchStorage.folderSaveAction(
            pasted, null, null, resumable = false, stateOutside = false))
    }

    @Test fun anOlderSaveIsSeenToo() {
        // Contents, never dates: an older save pasted back still asks.
        val older = ByteArray(8192) { 0 }
        assertEquals(FolderSaveAction.ASK, RetroArchStorage.folderSaveAction(
            older, slotSave, print(slotSave), resumable = true, stateOutside = false))
    }

    @Test fun retroArchWithItsOwnAutoStateResumesItWithoutAsking() {
        assertEquals(FolderSaveAction.NONE, RetroArchStorage.folderSaveAction(
            pasted, slotSave, print(slotSave), resumable = true, stateOutside = true))
    }

    @Test fun whatSlotWroteItselfNeverAsks() {
        assertEquals(FolderSaveAction.NONE, RetroArchStorage.folderSaveAction(
            slotSave, slotSave, print(slotSave), resumable = true, stateOutside = false))
    }

    @Test fun aTradeWhoseExportFailedIsNotLostAtTheNextStart() {
        val beforeTrade = slotSave
        val afterTrade = ByteArray(8192) { 3 }
        // The folder still holds what slot. last synced; slot.'s copy has the trade.
        assertEquals(FolderSaveAction.KEEP_SLOT_SAVE, RetroArchStorage.folderSaveAction(
            beforeTrade, afterTrade, print(beforeTrade), resumable = true, stateOutside = false))
    }

    @Test fun shareCoreSavesMirrorsNeverAskNorKeepTheOlderPrivateCopy() {
        // gpSP played; slot. wrote the mGBA mirror; mGBA's private copy is older.
        val mirror = pasted
        assertEquals(FolderSaveAction.NONE, RetroArchStorage.folderSaveAction(
            mirror, slotSave, print(mirror), resumable = true, stateOutside = false,
            shared = true))
        // Before 2.4.2 (no print), the shared journal says it is slot.'s.
        val journal = ByteArray(131072) { 0xff.toByte() }.also { mirror.copyInto(it) }
        assertEquals(FolderSaveAction.NONE, RetroArchStorage.folderSaveAction(
            mirror, slotSave, null, resumable = true, stateOutside = false,
            shared = true, journal = journal))
    }

    @Test fun beforeAnyPrintTheFolderIsComparedWithSlotsCopy() {
        assertEquals(FolderSaveAction.NONE, RetroArchStorage.folderSaveAction(
            slotSave, slotSave.copyOf(), null, resumable = true, stateOutside = false))
        assertEquals(FolderSaveAction.ASK, RetroArchStorage.folderSaveAction(
            pasted, slotSave, null, resumable = true, stateOutside = false))
    }

    @Test fun aStatePutInTheFolderIsSeenWhateverItsDate() {
        val state = ByteArray(64) { 4 }
        val other = ByteArray(64) { 5 }
        assertFalse(RetroArchStorage.stateChangedOutside(null, print(state), null))
        assertFalse(RetroArchStorage.stateChangedOutside(state, print(state), null))
        assertTrue(RetroArchStorage.stateChangedOutside(other, print(state), null))
        // No print yet: slot.'s own export decides.
        assertFalse(RetroArchStorage.stateChangedOutside(state, null, matchesSlotExport = true))
        assertTrue(RetroArchStorage.stateChangedOutside(state, null, matchesSlotExport = false))
        assertTrue(RetroArchStorage.stateChangedOutside(state, null, matchesSlotExport = null))
    }

    @Test fun whatStadiumSavedIsNotReplacedByTheFolderUnasked() {
        val files = Files.createTempDirectory("slot-files").toFile()
        try {
            val stale = java.io.File(files, "beef01.mgba.state-stale.once")
            assertFalse(RetroArchStorage.savedByTransferPak(stale))
            // Ejected without a state: the folder's save is taken as before.
            stale.writeBytes(byteArrayOf(1))
            assertFalse(RetroArchStorage.savedByTransferPak(stale))
            // The words transfer_pak.rs writes.
            stale.writeText("transfer-pak")
            assertTrue(RetroArchStorage.savedByTransferPak(stale))
            assertEquals(FolderSaveAction.ASK, RetroArchStorage.folderSaveAction(
                pasted, slotSave, null, resumable = true, stateOutside = false))
        } finally {
            files.deleteRecursively()
        }
    }

    @Test fun printsBelongToOneFolder() {
        val files = Files.createTempDirectory("slot-files").toFile()
        try {
            RetroArchStorage.rememberSynced(files, "tree-a", "mGBA", "Game.srm", slotSave)
            assertEquals(print(slotSave),
                RetroArchStorage.lastSynced(files, "tree-a", "mGBA", "Game.srm"))
            assertNull(RetroArchStorage.lastSynced(files, "tree-b", "mGBA", "Game.srm"))
            assertNull(RetroArchStorage.lastSynced(files, "tree-a", "gpSP", "Game.srm"))
        } finally {
            files.deleteRecursively()
        }
    }

    private fun kept(files: java.io.File, name: String, old: ByteArray, tree: String = "tree") =
        RetroArchStorage.keepsBeforeSlot(files, tree, "Gambatte", name, old)

    private fun inFiles(test: (java.io.File) -> Unit) {
        val files = Files.createTempDirectory("slot-files").toFile()
        try { test(files) } finally { files.deleteRecursively() }
    }

    @Test fun aSaveSlotWroteOrPlaysOnFromLeavesNoCopyBesideIt() = inFiles { files ->
        // Issue #187: a .before-slot beside every save, slot.'s own included.
        for (name in listOf("Game.srm", "Game.rtc", "Game.state.auto")) {
            RetroArchStorage.rememberSynced(files, "tree", "Gambatte", name, slotSave, taken = true)
            assertFalse(name, kept(files, name, slotSave))
            // The next launch sees it there unchanged.
            RetroArchStorage.rememberSynced(files, "tree", "Gambatte", name, slotSave)
            assertFalse(name, kept(files, name, slotSave))
            assertEquals(print(slotSave), RetroArchStorage.lastSynced(files, "tree", "Gambatte", name))
        }
    }

    @Test fun aSaveSlotNeverHadStaysBesideTheNewOne() = inFiles { files ->
        assertTrue("nothing known of it", kept(files, "Game.srm", pasted))
        RetroArchStorage.rememberSynced(files, "tree", "Gambatte", "Game.srm", slotSave, taken = true)
        assertTrue("another handheld's, arrived during the game", kept(files, "Game.srm", pasted))
        assertTrue("another folder's", kept(files, "Game.srm", slotSave, tree = "tree-b"))
    }

    @Test fun aFolderSaveSetAsideAtLaunchStaysBesideTheNewOne() = inFiles { files ->
        // Shared GBA saves: the game may start with the other core's.
        val local = java.io.File(files, "Game.srm")
        assertFalse(RetroArchStorage.playsOnFrom(local, pasted))
        local.writeBytes(slotSave)
        assertFalse(RetroArchStorage.playsOnFrom(local, pasted))
        RetroArchStorage.rememberSynced(files, "tree", "Gambatte", "Game.srm", pasted,
            taken = RetroArchStorage.playsOnFrom(local, pasted))
        assertTrue(kept(files, "Game.srm", pasted))
        local.writeBytes(pasted)
        assertTrue(RetroArchStorage.playsOnFrom(local, pasted))
    }

    @Test fun aSaveStateFromElsewhereStaysBesideTheNewOne() = inFiles { files ->
        RetroArchStorage.rememberSynced(files, "tree", "Gambatte", "Game.state.auto", slotSave, taken = true)
        // Read at launch: the core may still refuse it.
        RetroArchStorage.rememberSynced(files, "tree", "Gambatte", "Game.state.auto", pasted)
        assertTrue(kept(files, "Game.state.auto", pasted))
        // As slot. 3.4.0 noted it, without telling whose it was.
        RetroArchStorage.stage(RetroArchStorage.syncPrint(files, "Gambatte", "Old.srm"),
            "tree\n${print(slotSave)}".toByteArray())
        assertEquals(print(slotSave), RetroArchStorage.lastSynced(files, "tree", "Gambatte", "Old.srm"))
        assertTrue(kept(files, "Old.srm", slotSave))
    }
}
