package fyi.slot.konkr

import android.content.Context
import android.util.AtomicFile
import fyi.slot.konkr.TexturePacks.Pack
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * The HD texture packs published since this slot. was: the list of
 * slot-n64-textures, read once a day at most, for libraries with a Nintendo 64
 * game. What it said stays on the handheld, and a launch only reads that: a
 * new pack is offered without an update, and no game waits for a server.
 */
internal object TextureCatalog {
    private const val TAG = "SlotTextures"
    private const val LIST = "https://raw.githubusercontent.com/Baggio94/slot-n64-textures/main/catalog.json"
    private const val PACKS = "https://github.com/Baggio94/"
    private const val FILE = "n64-texture-packs.json"
    private const val PREFS = "slot-texture-list"
    private const val READ_AT = "read_at"
    private const val READ_BY = "read_by"
    private const val ASKED_BY = "asked_by"
    private const val DAY_MS = 24L * 60 * 60 * 1000
    private const val MAX_BYTES = 512 * 1024
    /** After slot. comes to the front: the game it may be starting is on. */
    const val QUIET_MS = 20_000L

    /** Once a day, and at once after an update, which leaves the list read
     *  before it behind ([brought]). A clock set back doesn't put it off for
     *  months. */
    fun due(now: Long, readAt: Long, updated: Boolean = false): Boolean =
        updated || now - readAt !in 0 until DAY_MS

    /** [own], the app's, as [brought] now has them; one it doesn't have stays. */
    fun join(own: List<Pack>, brought: List<Pack>): List<Pack> {
        val known = own.map { it.ident }.toSet()
        val newer = brought.associateBy { it.ident }
        return own.map { newer[it.ident] ?: it } + newer.values.filter { it.ident !in known }
    }

    /** What the list may send slot. to: its own releases only. */
    fun sound(json: String): List<Pack> = TexturePacks.parse(json).filter { pack ->
        (pack.parts.map { it.second } + pack.url).all { it.startsWith(PACKS) && ".." !in it }
    }

    private fun installed(context: Context): Long =
        context.packageManager.getPackageInfo(context.packageName, 0).longVersionCode

    /** The last list read; none from before an update, whose own is newer. */
    fun brought(context: Context): List<Pack> = try {
        val file = File(context.filesDir, FILE)
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        if (!file.isFile || prefs.getLong(READ_BY, 0) != installed(context)) emptyList()
        else sound(AtomicFile(file).readFully().toString(Charsets.UTF_8))
    } catch (error: Exception) {
        SlotLog.w(TAG, "The list of HD textures isn't readable", error)
        emptyList()
    }

    /** Off the main thread. [wanted]: a Nintendo 64 game, and a network. */
    fun refresh(context: Context, now: Long, wanted: () -> Boolean) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val app = installed(context)
        if (!due(now, prefs.getLong(READ_AT, 0), prefs.getLong(ASKED_BY, 0) != app) || !wanted()) return
        // Counted even if it fails: once a day, whatever happens.
        prefs.edit().putLong(READ_AT, now).putLong(ASKED_BY, app).apply()
        try {
            val json = read()
            if (sound(json).isEmpty()) return
            val file = AtomicFile(File(context.filesDir, FILE))
            val out = file.startWrite()
            try {
                out.write(json.toByteArray())
                file.finishWrite(out)
            } catch (error: IOException) {
                file.failWrite(out)
                throw error
            }
            prefs.edit().putLong(READ_BY, app).apply()
            TexturePacks.listAgain()
            SlotLog.i(TAG, "The list of HD textures is read: ${sound(json).size} packs")
        } catch (error: Exception) {
            SlotLog.w(TAG, "The list of HD textures isn't read", error)
        }
    }

    private fun read(): String {
        val connection = (URL(LIST).openConnection() as HttpURLConnection).apply {
            connectTimeout = 8_000
            readTimeout = 12_000
            instanceFollowRedirects = false
        }
        try {
            if (connection.responseCode != 200) throw IOException("HTTP ${connection.responseCode}")
            val out = ByteArrayOutputStream()
            connection.inputStream.use { input ->
                val buffer = ByteArray(16 * 1024)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    if (out.size() + read > MAX_BYTES) throw IOException("Too long")
                    out.write(buffer, 0, read)
                }
            }
            return out.toString("UTF-8")
        } finally { connection.disconnect() }
    }
}
