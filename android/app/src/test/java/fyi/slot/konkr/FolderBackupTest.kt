package fyi.slot.konkr

import org.junit.Assert.*
import org.junit.Test
import java.io.File
import java.nio.file.Files

class FolderBackupTest {
    @Test fun identicalSnapshotsReuseBackupBytesButNeverLiveFiles() {
        val root = Files.createTempDirectory("slot-backup-test").toFile()
        try {
            val source = File(root, "live").apply { mkdirs() }
            val backups = File(root, "backups")
            val path = "Saves/mGBA/Test.srm"
            val live = File(source, path)
            live.parentFile.mkdirs()
            live.writeText("one")
            val first = FolderBackup.snapshot(source, backups, listOf(path))
            assertEquals(1, first.copied)
            val second = FolderBackup.snapshot(source, backups, listOf(path))
            assertEquals(1, second.reused)
            assertFalse(Files.isSameFile(live.toPath(), File(second.folder, path).toPath()))
            live.writeText("two") // same length, changed bytes
            val third = FolderBackup.snapshot(source, backups, listOf(path))
            assertEquals(1, third.copied)
            assertEquals("one", File(first.folder, path).readText())
            assertEquals("one", File(second.folder, path).readText())
            assertEquals("two", File(third.folder, path).readText())
            first.folder.deleteRecursively()
            assertEquals("one", File(second.folder, path).readText())
        } finally { root.deleteRecursively() }
    }

    @Test fun missingSourceDoesNotReplaceAnyEarlierBackup() {
        val root = Files.createTempDirectory("slot-backup-fail").toFile()
        try {
            val source = File(root, "live").apply { mkdirs() }
            val backups = File(root, "backups")
            File(source, "settings.json").writeText("original")
            val first = FolderBackup.snapshot(source, backups, listOf("settings.json"))
            try {
                FolderBackup.snapshot(source, backups, listOf("settings.json", "missing"))
                fail("A partial backup must not count as complete")
            } catch (_: java.io.IOException) { }
            assertEquals("original", File(source, "settings.json").readText())
            assertEquals("original", File(first.folder, "settings.json").readText())
            assertEquals(listOf(first.folder), backups.listFiles()?.toList())
        } finally { root.deleteRecursively() }
    }
}
