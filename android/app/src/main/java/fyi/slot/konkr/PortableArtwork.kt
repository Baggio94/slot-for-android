package fyi.slot.konkr

import android.content.Context
import android.util.AtomicFile
import java.io.File
import java.util.concurrent.atomic.AtomicLong

/** Each game has an independent record: no URI-keyed databases or
 *  whole-library last-writer-wins merges between handhelds. */
internal object PortableArtwork {
    private val change = AtomicLong()
    private val record = Regex("ArtworkHistory/(home-cut|home-miss|gb-miss|gb-miss-v2)/[0-9a-f]{16}\\.txt")
    private val studio = Regex("home-real-labels/[0-9A-F]{8}\\.png")
    fun travels(path: String): Boolean = record.matches(path) || studio.matches(path)
    fun revision(): Long = change.get()
    fun noteChange() { change.incrementAndGet() }

    private fun file(context: Context, kind: String, uri: String): File? {
        val name = GameKeys.name(uri)
        if (name == uri || name.isBlank() || name.startsWith("content://")) return null
        val path = "ArtworkHistory/$kind/${GameKeys.fnv(name)}.txt"
        if (!travels(path)) return null
        return File(context.filesDir, path)
    }
    fun read(context: Context, kind: String, uri: String): String? = try {
        file(context, kind, uri)?.takeIf { it.isFile && it.length() in 1..256 }?.readText()
    } catch (_: Exception) { null }
    fun write(context: Context, kind: String, uri: String, value: String) {
        val file = file(context, kind, uri) ?: return
        if (value.length !in 1..256 || read(context, kind, uri) == value) return
        try {
            file.parentFile?.mkdirs()
            val atomic = AtomicFile(file)
            val stream = atomic.startWrite()
            try {
                stream.write(value.toByteArray(Charsets.UTF_8))
                atomic.finishWrite(stream)
                change.incrementAndGet()
            } catch (error: Exception) {
                atomic.failWrite(stream)
                throw error
            }
        } catch (error: Exception) {
            SlotLog.w("PortableArtwork", "Could not keep artwork history", error)
        }
    }
    fun needsLookup(labelExists: Boolean, cut: String?, shell: String): Boolean =
        !labelExists || (cut != null && cut != shell)
    const val MISS_TTL_MS = 7L * 24 * 60 * 60 * 1000
    private const val REFRESH_PREFS = "artwork-refresh"
    /** The label search's own version: raise it when a release finds labels
     *  an older search missed (names, regions, sources). Misses recorded
     *  before the version changed are asked again once (3.3.1's loose names
     *  and dump regions, Siham 2026-12-07); merely installing a new build
     *  no longer asks them all again (Siham 2026-12-10). 2: Game Boy games on
     *  the Game Boy Color shelf read loosely in both lists (Siham 2026-12-11).
     *  3: slot. original's Game Boy family labels joined the set (Siham
     *  2026-12-14). */
    const val SEARCH_REVISION = 3
    @Volatile private var searchSinceCache = -1L
    /** When misses must have been recorded to still count, given the search
     *  version and time last stored: the same version keeps its time, a new
     *  one starts at [now]. */
    fun searchSince(storedRevision: Int, storedAt: Long, now: Long): Long =
        if (storedRevision == SEARCH_REVISION) storedAt else now
    private fun searchSince(context: Context): Long {
        if (searchSinceCache >= 0) return searchSinceCache
        val prefs = context.getSharedPreferences(REFRESH_PREFS, Context.MODE_PRIVATE)
        val stored = prefs.getInt("search_revision", 0)
        val at = searchSince(stored, prefs.getLong("search_at", 0L), System.currentTimeMillis())
        if (stored != SEARCH_REVISION) prefs.edit()
            .putInt("search_revision", SEARCH_REVISION).putLong("search_at", at).commit()
        searchSinceCache = at
        return at
    }
    fun refreshEpoch(context: Context): Long = maxOf(searchSince(context),
        context.getSharedPreferences(REFRESH_PREFS, Context.MODE_PRIVATE).getLong("at", 0L))
    fun beginRefresh(context: Context) {
        // Older portable negatives may be pulled again from the slot folder.
        context.getSharedPreferences(REFRESH_PREFS, Context.MODE_PRIVATE).edit()
            .putLong("at", System.currentTimeMillis()).apply()
    }
    fun homeMiss(size: Long, modified: Long, shell: String, at: Long): String =
        "$size\t$modified\t$shell\t$at"
    fun validHomeMiss(value: String?, size: Long, modified: Long, shell: String,
                      now: Long, since: Long = 0L): Boolean {
        val fields = value?.split('\t') ?: return false
        if (fields.size != 4 || fields[0].toLongOrNull() != size ||
            fields[1].toLongOrNull() != modified || fields[2] != shell) return false
        return validMissTime(fields[3].toLongOrNull() ?: return false, now, MISS_TTL_MS, since)
    }
    private fun validMissTime(at: Long, now: Long, ttl: Long, since: Long): Boolean =
        at > 0 && at >= since && at <= now && now - at < ttl
    fun gbMiss(size: Long, modified: Long, at: Long): String = "$size\t$modified\t$at"
    fun validGbMiss(value: String?, size: Long, modified: Long, now: Long, ttl: Long, since: Long = 0L): Boolean {
        val fields = value?.split('\t') ?: return false
        if (fields.size != 3 || fields[0].toLongOrNull() != size || fields[1].toLongOrNull() != modified) return false
        val at = fields[2].toLongOrNull() ?: return false
        return validMissTime(at, now, ttl, since)
    }
}
