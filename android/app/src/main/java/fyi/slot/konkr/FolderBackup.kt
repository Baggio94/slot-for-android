package fyi.slot.konkr

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.SimpleFileVisitor
import java.nio.file.FileVisitResult
import java.nio.file.attribute.BasicFileAttributes
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID

/** Slot Folder migration backups only. Never touches live files, game
 * deletion backups, RetroArch backups or anything outside this directory.
 *
 * A migration journals only the old bytes of files it is about to replace
 * or remove. The new journal is published only on successful migration.
 * An interrupted migration's journal is kept: it may be the only copy of
 * data already replaced. A no-op migration keeps the last backup as is.
 */
internal object FolderBackup {
    private val dated = Regex("""[0-9]{8}-[0-9]{6}(?:-[0-9]+|-delta-[0-9a-f-]+)?""")
    private val published = Regex("""[0-9]{8}-[0-9]{6}(?:-[0-9]+|-delta-[0-9a-f-]+)""")
    private val oldStaging = Regex("""[.]preparing-[0-9]+""")
    private val journalName = Regex("""[.]migration-[0-9a-f-]+""")

    class Failure(val path: String, cause: Exception) :
        IOException("Couldn't back up $path: ${cause.message}", cause)

    data class Cleanup(val removed: Int, val reclaimedBytes: Long, val kept: String?,
                       val interrupted: Int, val failures: Int)

    private fun directories(root: File): List<File> =
        root.listFiles()?.filter { it.isDirectory && !Files.isSymbolicLink(it.toPath()) }.orEmpty()

    private fun hasFiles(dir: File): Boolean = dir.walkTopDown().any { it.isFile }

    // Do not follow symbolic links even inside an old snapshot.
    private fun removeTree(file: File): Boolean = try {
        Files.walkFileTree(file.toPath(), object : SimpleFileVisitor<Path>() {
            override fun visitFile(path: Path, attrs: BasicFileAttributes): FileVisitResult {
                Files.delete(path)
                return FileVisitResult.CONTINUE
            }
            override fun postVisitDirectory(dir: Path, error: IOException?): FileVisitResult {
                if (error != null) throw error
                Files.delete(dir)
                return FileVisitResult.CONTINUE
            }
        })
        true
    } catch (_: Exception) { false }

    /** Legacy beta 10 published its full snapshots atomically with a numeric
     * suffix. Older date-only snapshots may be partial, so prefer a known
     * published one; otherwise keep the newest nonempty legacy snapshot.
     * Old .preparing-* folders were never used to replace live data.
     * Interrupted differential journals are NOT safe to discard. */
    fun cleanup(root: File, keep: File? = null): Cleanup {
        if (!root.isDirectory || Files.isSymbolicLink(root.toPath()))
            return Cleanup(0, 0, null, 0, 0)
        val before = root.usableSpace
        val dirs = directories(root)
        val candidates = dirs.filter { dated.matches(it.name) }
        val latest = keep?.takeIf { it in candidates && hasFiles(it) }
            ?: candidates.filter { published.matches(it.name) && hasFiles(it) }.maxByOrNull { it.name }
            ?: candidates.filter(::hasFiles).maxByOrNull { it.name }
        var removed = 0
        var failures = 0
        for (dir in dirs) {
            if (oldStaging.matches(dir.name) ||
                (latest != null && dir != latest && dated.matches(dir.name))) {
                if (removeTree(dir)) removed++ else failures++
            }
        }
        val interrupted = dirs.count { journalName.matches(it.name) }
        return Cleanup(removed, (root.usableSpace - before).coerceAtLeast(0L),
            latest?.name, interrupted, failures)
    }

    class Differential(private val source: File, private val backups: File) {
        private var pending: File? = null
        private val saved = LinkedHashSet<String>()
        var bytes = 0L
            private set
        val count: Int get() = saved.size

        /** Call immediately before the private side writes or deletes a file.
         * New files and equal incoming bytes don't need a backup. A second
         * write to one path retains its original, pre-migration version. */
        fun protect(path: String, incoming: ByteArray? = null) {
            if (path in saved) return
            try {
                val live = File(source, path)
                if (!live.canonicalFile.toPath().startsWith(source.canonicalFile.toPath()))
                    throw IOException("Unsafe backup path")
                if (!live.exists()) return
                if (!live.isFile) throw IOException("Not a regular file")
                val original = live.readBytes()
                if (incoming != null && original.contentEquals(incoming)) return
                val dir = pending ?: run {
                    if (!backups.isDirectory && !backups.mkdirs())
                        throw IOException("Couldn't create backup directory")
                    if (Files.isSymbolicLink(backups.toPath()))
                        throw IOException("Unsafe backup directory")
                    File(backups, ".migration-${UUID.randomUUID()}").also {
                        if (!it.mkdir()) throw IOException("Couldn't create migration journal")
                        pending = it
                    }
                }
                val target = File(dir, path)
                if (!target.canonicalFile.toPath().startsWith(dir.canonicalFile.toPath()))
                    throw IOException("Unsafe backup target")
                val parent = target.parentFile ?: throw IOException("Missing backup parent")
                if (!parent.isDirectory && !parent.mkdirs()) throw IOException("Couldn't create backup subfolder")
                val temp = File.createTempFile(".slot-backup-", ".tmp", parent)
                try {
                    FileOutputStream(temp).use {
                        it.write(original)
                        it.fd.sync()
                    }
                    if (temp.length() != original.size.toLong() || !temp.renameTo(target))
                        throw IOException("Couldn't finish backup file")
                    saved.add(path)
                    bytes += original.size.toLong()
                } finally {
                    temp.delete()
                }
            } catch (error: Exception) {
                throw Failure(path, error)
            }
        }

        /** Only after the migration and its metadata have succeeded. */
        fun complete(): Cleanup? {
            val dir = pending ?: return null
            check(saved.isNotEmpty())
            val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT).format(Date())
            val target = File(backups, "$stamp-delta-${UUID.randomUUID()}")
            if (!dir.renameTo(target)) throw IOException("Couldn't publish migration backup")
            pending = null
            return cleanup(backups, keep = target)
        }

        /** On failure/crash, a nonempty journal must not be pruned.
         * Remove only staging for which no old file was saved. */
        fun close() {
            if (saved.isEmpty()) pending?.let { removeTree(it) }
        }
    }
}
