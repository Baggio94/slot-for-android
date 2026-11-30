package fyi.slot.konkr

import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.nio.file.Files

class FolderBackupTest {
    private fun put(root: File, path: String, text: String): File =
        File(root, path).apply { parentFile.mkdirs(); writeText(text) }

    @Test fun startupKeepsNewestPublishedBackupAndOnlyPrunesKnownOldSnapshots() {
        val root = Files.createTempDirectory("slot-backup-cleanup").toFile()
        try {
            val backups = File(root, "Backups")
            val old = put(backups, "20261129-010000/Saves/Test.srm", "old").parentFile.parentFile
            val latest = put(backups, "20261130-010000-123/Saves/Test.srm", "last").parentFile.parentFile
            val staging = put(backups, ".preparing-456/partial", "partial")
            val interrupted = put(backups, ".migration-123abc/Saves/Test.srm", "recover")
            val unknown = put(backups, "manual-backup/Saves/Test.srm", "manual")
            val live = put(root, "Saves/Test.srm", "live")
            val result = FolderBackup.cleanup(backups)
            assertEquals(2, result.removed)
            assertEquals(0, result.failures)
            assertEquals(1, result.interrupted)
            assertEquals(latest.name, result.kept)
            assertFalse(old.exists())
            assertFalse(staging.exists())
            assertEquals("last", File(latest, "Saves/Test.srm").readText())
            assertEquals("recover", interrupted.readText())
            assertEquals("manual", unknown.readText())
            assertEquals("live", live.readText())
        } finally { root.deleteRecursively() }
    }

    @Test fun noOpDoesNotCreateBackupAndSuccessfulDeltaReplacesPreviousSnapshot() {
        val root = Files.createTempDirectory("slot-backup-delta").toFile()
        try {
            val live = File(root, "live").apply { mkdirs() }
            val backups = File(root, "backups")
            val path = "Saves/mGBA/Test.srm"
            val old = put(backups, "20261130-010000-123/$path", "older")
            val save = put(live, path, "one")
            val unchanged = put(live, "Labels/test.png", "same")
            val noOp = FolderBackup.Differential(live, backups)
            noOp.protect(path, "one".toByteArray())
            noOp.protect("Labels/test.png", "same".toByteArray())
            noOp.protect("Saves/new.srm", "new".toByteArray())
            assertEquals(0, noOp.count)
            assertNull(noOp.complete())
            noOp.close()
            assertTrue(old.isFile)
            val delta = FolderBackup.Differential(live, backups)
            delta.protect(path, "two".toByteArray())
            save.writeText("two")
            delta.protect(path, "three".toByteArray())
            save.writeText("three")
            delta.protect("Labels/test.png", "same".toByteArray())
            assertEquals(1, delta.count)
            assertEquals(3L, delta.bytes)
            val result = delta.complete()!!
            delta.close()
            assertEquals(1, result.removed)
            assertFalse(old.exists())
            assertEquals(1, backups.listFiles()!!.size)
            val kept = backups.listFiles()!!.single()
            assertEquals("one", File(kept, path).readText())
            assertFalse(File(kept, "Labels/test.png").exists())
            assertEquals("three", save.readText())
            assertEquals("same", unchanged.readText())
        } finally { root.deleteRecursively() }
    }

    @Test fun interruptedMigrationRetainsBothPreviousBackupAndProtectedOriginal() {
        val root = Files.createTempDirectory("slot-backup-interrupted").toFile()
        try {
            val live = File(root, "live").apply { mkdirs() }
            val backups = File(root, "backups")
            val old = put(backups, "20261130-010000-123/Saves/Test.srm", "older")
            val save = put(live, "Saves/Test.srm", "one")
            val delta = FolderBackup.Differential(live, backups)
            delta.protect("Saves/Test.srm")
            save.delete()
            delta.close()
            val result = FolderBackup.cleanup(backups)
            assertEquals(0, result.removed)
            assertEquals(1, result.interrupted)
            assertEquals("older", old.readText())
            val journal = backups.listFiles()!!.single { it.name.startsWith(".migration-") }
            assertEquals("one", File(journal, "Saves/Test.srm").readText())
        } finally { root.deleteRecursively() }
    }

    @Test fun unavailableBackupStorageFailsBeforeLiveBytesCanBeReplaced() {
        val root = Files.createTempDirectory("slot-backup-fail").toFile()
        try {
            val live = File(root, "live").apply { mkdirs() }
            val save = put(live, "Saves/Test.srm", "original")
            val blocked = put(root, "backups", "not a directory")
            val delta = FolderBackup.Differential(live, blocked)
            try {
                delta.protect("Saves/Test.srm", "new".toByteArray())
                fail("A failed backup must prevent replacement")
            } catch (_: FolderBackup.Failure) { }
            delta.close()
            assertEquals(0, delta.count)
            assertEquals("original", save.readText())
            assertEquals("not a directory", blocked.readText())
        } finally { root.deleteRecursively() }
    }
}
