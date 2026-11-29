package fyi.slot.konkr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 3.2.1: a RetroArch folder's .state.auto that slot. wrote itself, from an
 *  engine state still as it was, is not decoded again at the next launch. */
class FolderStateExportTest {
    private val tree = "content://tree/states"
    private val written = ByteArray(4096) { 7 }
    private val own = "33466424:1764365656000"
    private val mark = "$tree\n${RetroArchStorage.digestOf(written)}\n$own"

    @Test fun slotsOwnUnchangedStateIsNotDecodedAgain() {
        assertTrue(RetroArchStorage.ownFolderExportUnchanged(mark, tree, written, own))
    }

    @Test fun aStateChangedInTheFolderIsDecoded() {
        // RetroArch played on, Syncthing brought another, or RomM's came.
        val other = ByteArray(4096) { 8 }
        assertFalse(RetroArchStorage.ownFolderExportUnchanged(mark, tree, other, own))
    }

    @Test fun anEngineStateChangedSinceIsNotTrusted() {
        // The slot. folder brought a newer engine state from another handheld.
        assertFalse(RetroArchStorage.ownFolderExportUnchanged(mark, tree, written, "33466424:1764365999000"))
    }

    @Test fun noEngineStateOrNoMarkMeansDecode() {
        assertFalse(RetroArchStorage.ownFolderExportUnchanged(mark, tree, written, null))
        assertFalse(RetroArchStorage.ownFolderExportUnchanged(null, tree, written, own))
    }

    @Test fun anotherFolderIsNotTheSame() {
        assertFalse(RetroArchStorage.ownFolderExportUnchanged(mark, "content://tree/other", written, own))
    }

    @Test fun anOldTwoLineMarkIsIgnored() {
        assertFalse(RetroArchStorage.ownFolderExportUnchanged(
            "$tree\n${RetroArchStorage.digestOf(written)}", tree, written, own))
    }
}
