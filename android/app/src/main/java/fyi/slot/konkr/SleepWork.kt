package fyi.slot.konkr

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Binder
import android.os.Bundle
import android.os.PowerManager

/**
 * What slot. still does on the network, for SleepManager: it turns the Wi-Fi
 * off once the screen is, and a save on its way to RomM stopped there. It
 * asks first, and waits a while when slot. is busy (docs/sleepmanager-status-api.md).
 * Read-only: neither app controls the other.
 */
internal object SleepWork {
    /** [internet]: a server on the internet; a RomM at home needs none. */
    enum class Kind(val word: String, val internet: Boolean) {
        SAVE("save", false),
        ACHIEVEMENTS("achievements", true),
        CACHE("cache", true),
        DOWNLOAD("download", false),
    }
    enum class Net { NONE, LOCAL, INTERNET }

    /** The work in progress, each kind counted: two saves are one "save"
     *  until the second is sent. */
    class Board(private val net: () -> Net, private val changed: () -> Unit) {
        private val counts = IntArray(Kind.entries.size)
        private var told = emptyList<Kind>()

        fun begin(kind: Kind) = change { counts[kind.ordinal]++ }
        fun end(kind: Kind) = change { counts[kind.ordinal] = (counts[kind.ordinal] - 1).coerceAtLeast(0) }
        fun set(kinds: Map<Kind, Boolean>) {
            // The pulse calls this ten times a second: nothing to look at.
            val same = synchronized(this) { kinds.all { (kind, on) -> (counts[kind.ordinal] > 0) == on } }
            if (!same) change { for ((kind, on) in kinds) counts[kind.ordinal] = if (on) 1 else 0 }
        }
        /** The network came or went. */
        fun networkChanged() = change {}

        private fun change(what: () -> Unit) {
            val now = synchronized(this) {
                what()
                current().takeIf { it != told }?.also { told = it }
            }
            // The new state is there to read before anyone is told.
            if (now != null) changed()
        }

        /** Only what can go on: without a network nothing is worth a wait. */
        private fun current(): List<Kind> {
            val kinds = Kind.entries.filter { counts[it.ordinal] > 0 }
            if (kinds.isEmpty()) return kinds
            return when (net()) {
                Net.NONE -> emptyList()
                Net.LOCAL -> kinds.filterNot { it.internet }
                Net.INTERNET -> kinds
            }
        }

        /** What was last told, or is about to be. */
        fun told(): List<Kind> = synchronized(this) { told }

        fun status(): String {
            val kinds = synchronized(this) { current() }
            return """{"apiVersion":$API_VERSION,"busy":${kinds.isNotEmpty()},"work":[""" +
                kinds.joinToString(",") { "\"${it.word}\"" } + "]}"
        }
    }

    private const val API_VERSION = 1
    /** The handheld stays up this long after a change, for SleepManager to ask. */
    private const val TOLD_MS = 2_000L
    private const val LONGEST_DOWNLOAD_MS = 6 * 60 * 60 * 1000L

    @Volatile private var app: Context? = null
    private val board = Board(::net, ::tell)
    /** The same one while slot. runs: Android tells SleepManager when it goes. */
    private val alive = Binder()
    private var awake: PowerManager.WakeLock? = null

    fun begin(kind: Kind) = board.begin(kind)
    fun end(kind: Kind) = board.end(kind)
    fun networkChanged() = board.networkChanged()
    /** [work]: MainActivity.nativeAchievementsWork, 1 unlocks, 2 cache. */
    fun achievements(work: Int) =
        board.set(mapOf(Kind.ACHIEVEMENTS to (work and 1 != 0), Kind.CACHE to (work and 2 != 0)))

    private fun net(): Net {
        val manager = app?.getSystemService(ConnectivityManager::class.java) ?: return Net.NONE
        val network = manager.getNetworkCapabilities(manager.activeNetwork) ?: return Net.NONE
        return if (network.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)) Net.INTERNET else Net.LOCAL
    }

    /** Two changes at once end here in any order: the state is read again. */
    @Synchronized
    private fun tell() {
        val context = app ?: return
        val kinds = board.told()
        SlotLog.i("Slot", "Work for SleepManager: ${kinds.joinToString { it.word }.ifEmpty { "none" }}")
        val lock = awake ?: context.getSystemService(PowerManager::class.java)
            ?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "slot:work")
            ?.apply { setReferenceCounted(false) }?.also { awake = it }
        // Replaces what was left of the one before: a download over lets go.
        lock?.acquire(if (Kind.DOWNLOAD in kinds) LONGEST_DOWNLOAD_MS else TOLD_MS)
        context.contentResolver.notifyChange(Uri.parse("content://${context.packageName}.sleep"), null)
    }

    /** `content://<package>.sleep`, its one method `status`. Android may start
     *  slot. for it: nothing else starts then, and the answer is "not busy". */
    class Provider : ContentProvider() {
        override fun onCreate(): Boolean {
            app = context?.applicationContext ?: context
            return true
        }
        override fun call(method: String, arg: String?, extras: Bundle?): Bundle? {
            if (method != "status") return null
            return Bundle().apply {
                putString("status", board.status())
                putBinder("alive", alive)
            }
        }
        override fun query(uri: Uri, projection: Array<String>?, selection: String?,
                           args: Array<String>?, order: String?): Cursor? = null
        override fun getType(uri: Uri): String? = null
        override fun insert(uri: Uri, values: ContentValues?): Uri? = null
        override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<String>?): Int = 0
        override fun delete(uri: Uri, selection: String?, args: Array<String>?): Int = 0
    }
}

/** Out of sight, MainActivity's pulse is stopped: the unlocks still to be sent
 *  and the cache under way are followed until nothing more goes. */
internal fun MainActivity.followAchievementsAsleep() {
    SleepWork.achievements(nativeAchievementsWork())
    kotlin.concurrent.thread(isDaemon = true, name = "slot-achievements-asleep") {
        // The game's last frames are looked at a moment after them.
        var idle = 0
        while (!resumed && idle < 4) {
            Thread.sleep(500L)
            if (resumed) break
            val work = nativeAchievementsWork()
            SleepWork.achievements(work)
            idle = if (work == 0) idle + 1 else 0
        }
    }
}
