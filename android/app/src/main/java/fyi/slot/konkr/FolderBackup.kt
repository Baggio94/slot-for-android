package fyi.slot.konkr

import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Complete dated snapshots before an existing folder can replace private
 * files. Reuse an identical file only from an immutable earlier snapshot,
 * never link a live save, label or state into its backup. No metadata-only
 * shortcuts. A failed backup leaves the original data untouched. */
internal object FolderBackup {
    data class Result(val folder: File, val copied: Int, val reused: Int)

    fun snapshot(source: File, backups: File, paths: Collection<String>): Result {
        if (!backups.isDirectory && !backups.mkdirs()) throw IOException("Couldn't make backup folder")
        val previous = backups.listFiles()?.filter { it.isDirectory && !it.name.startsWith(".") }
            ?.maxByOrNull { it.name }
        val pending = Files.createTempDirectory(backups.toPath(), ".preparing-").toFile()
        val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT).format(Date())
        val finished = File(backups, "$stamp-${pending.name.removePrefix(".preparing-")}")
        var copied = 0
        var reused = 0
        try {
            for (path in paths) {
                val live = File(source, path)
                val target = File(pending, path)
                val prior = previous?.let { File(it, path) }
                if (!target.parentFile.isDirectory && !target.parentFile.mkdirs())
                    throw IOException("Couldn't make backup directory: $path")
                val linked = if (prior != null && sameBytes(live, prior)) {
                    try {
                        Files.createLink(target.toPath(), prior.toPath())
                        true
                    } catch (_: Exception) { false }
                } else false
                if (linked) reused++ else {
                    val size = live.length()
                    live.copyTo(target)
                    if (target.length() != size || live.length() != size)
                        throw IOException("Backup changed or came out short: $path")
                    copied++
                }
            }
            try {
                Files.move(pending.toPath(), finished.toPath(), StandardCopyOption.ATOMIC_MOVE)
            } catch (_: java.nio.file.AtomicMoveNotSupportedException) {
                Files.move(pending.toPath(), finished.toPath())
            }
            return Result(finished, copied, reused)
        } catch (error: Exception) {
            // Only our incomplete snapshot. Earlier backups are immutable.
            pending.deleteRecursively()
            throw error
        }
    }

    private fun sameBytes(a: File, b: File): Boolean {
        if (!a.isFile || !b.isFile || a.length() != b.length()) return false
        val size = a.length()
        val modified = a.lastModified()
        return try {
            val left = ByteArray(64 * 1024)
            val right = ByteArray(left.size)
            a.inputStream().buffered().use { x ->
                DataInputStream(b.inputStream().buffered()).use { y ->
                    while (true) {
                        val n = x.read(left)
                        if (n < 0) break
                        y.readFully(right, 0, n)
                        if (n == left.size) {
                            if (!left.contentEquals(right)) return false
                        } else {
                            for (i in 0 until n) if (left[i] != right[i]) return false
                        }
                    }
                    y.read() == -1 && a.length() == size && a.lastModified() == modified
                }
            }
        } catch (_: IOException) { false }
    }
}
