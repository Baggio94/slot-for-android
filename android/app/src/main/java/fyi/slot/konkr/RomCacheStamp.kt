package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import java.io.File

/**
 * What a cached ROM was copied from: its file's size and date, in
 * `<digest>.<the file's extension>.src` beside the copy. A new version of a
 * hack put in the folder under the same name has the old one's place in the
 * cache, which kept playing the old one (issue #186): its copy is made again.
 */
internal object RomCacheStamp {
    data class Source(val size: Long, val modified: Long)

    /** A copy from before the stamps is made again once, unless it is bigger
     *  than this and as long as its file: copying it takes too long to be
     *  done for nothing. */
    private const val QUICK_COPY = 32L shl 20
    private val STAMP = Regex("([a-f0-9]{64})\\.[a-z0-9]+\\.src")

    /** The file behind [uri] now; null where its provider doesn't say (its
     *  copy is then trusted). */
    fun of(context: Context, uri: Uri): Source? {
        // slot.'s copy of a frontend's file (FrontendFile).
        if (uri.scheme == "file") return uri.path?.let(::File)?.takeIf { it.isFile }
            ?.let { Source(it.length(), it.lastModified()) }
        if (uri.scheme != "content") return null
        return try {
            context.contentResolver.query(uri, arrayOf(
                DocumentsContract.Document.COLUMN_SIZE,
                DocumentsContract.Document.COLUMN_LAST_MODIFIED), null, null, null)?.use { row ->
                if (!row.moveToFirst() || row.isNull(0)) null
                else Source(row.getLong(0), if (row.isNull(1)) 0L else row.getLong(1))
            }
        } catch (_: Exception) { null }
    }

    private fun file(dir: File, digest: String, ext: String) = File(dir, "$digest.$ext.src")
    private fun text(source: Source) = "${source.size}:${source.modified}"

    /** Lets go of the copies of [digest] made from another version of its
     *  file, whose extension is [ext]. True when some were. Only the ROM
     *  copies and the type noted for a ZIP: a Transfer Pak's save waits in
     *  the same folder. */
    fun dropStale(dir: File, digest: String, ext: String, now: Source?): Boolean {
        if (now == null) return false
        val stamp = file(dir, digest, ext)
        val noted = try { stamp.takeIf { it.isFile }?.readText()?.trim() } catch (_: java.io.IOException) { null }
        if (noted == text(now)) return false
        val zipped = RomSource.isContainer("rom.$ext")
        val copies = dir.listFiles().orEmpty().filter {
            it.isFile && it.name.startsWith("$digest.") && RomWarmCache.isCopy(it.name) &&
                (zipped || it.name == "$digest.$ext")
        }
        if (copies.isEmpty()) return false
        if (noted == null && now.size > QUICK_COPY && (zipped || copies.all { it.length() == now.size })) {
            write(dir, digest, ext, now)
            return false
        }
        copies.forEach { it.delete() }
        if (zipped) File(dir, "$digest.type").delete()
        stamp.delete()
        return true
    }

    /** Written just before its copy takes its place. */
    fun write(dir: File, digest: String, ext: String, source: Source?) {
        val stamp = file(dir, digest, ext)
        if (source == null) { stamp.delete(); return }
        try { stamp.writeText(text(source)) } catch (_: java.io.IOException) { stamp.delete() }
    }

    /** The stamps whose copy left the cache, and those of 3.2.2's betas. */
    fun trim(dir: File) {
        val all = dir.listFiles().orEmpty()
        val copies = all.filter { RomWarmCache.isCopy(it.name) }.mapTo(HashSet()) { it.name.substringBefore('.') }
        for (stamp in all) {
            if (!stamp.name.endsWith(".src") && !stamp.name.endsWith(".src.tmp")) continue
            val digest = STAMP.matchEntire(stamp.name)?.groupValues?.get(1)
            if (digest == null || digest !in copies) stamp.delete()
        }
    }
}
