package fyi.slot.konkr

import android.content.Context
import org.json.JSONObject
import java.io.File

/**
 * Saves on their way to RomM that didn't get there: the server was away, the
 * Wi-Fi went, slot. was closed in the middle. They go again when slot. comes
 * back or the network does, without playing the game again: another handheld
 * would have started from the older save.
 *
 * A mark is written before each sending and leaves once the server has all of
 * it. What goes is the game's save and state as they are then, and only over
 * what slot. last saw on the server: a newer one there is asked about at the
 * next launch, as always.
 */
internal object RommUnsent {
    /** What a game's files are found with, without its ROM. */
    internal data class Mark(val uri: String, val core: String, val stem: String, val isGba: Boolean,
                             val shareGbaSaves: Boolean)

    internal fun directory(context: Context) = File(context.filesDir, "RommSync")

    internal fun mark(target: RetroArchStorage.Target) =
        Mark(target.romUri, target.core, target.stem, target.isGba, target.shareGbaSaves)

    private fun file(dir: File, mark: Mark) =
        File(dir, GameKeys.digest(mark.uri) + "." + RetroArchStorage.coreLower(mark.core) + ".unsent")

    fun add(dir: File, mark: Mark) = try {
        dir.mkdirs()
        val text = JSONObject().put("uri", mark.uri).put("core", mark.core).put("stem", mark.stem)
            .put("gba", mark.isGba).put("share", mark.shareGbaSaves).toString()
        val file = file(dir, mark)
        val temp = File(dir, file.name + ".tmp")
        temp.writeText(text, Charsets.UTF_8)
        if (!temp.renameTo(file)) temp.delete()
        Unit
    } catch (error: Exception) { SlotLog.w("SlotRomm", "RomM: unsent save not noted", error) }

    fun remove(dir: File, mark: Mark) { file(dir, mark).delete() }

    /** The oldest first. */
    fun list(dir: File): List<Mark> = dir.listFiles { f -> f.name.endsWith(".unsent") }.orEmpty()
        .sortedBy { it.lastModified() }.mapNotNull { f ->
            try {
                val json = JSONObject(f.readText(Charsets.UTF_8))
                Mark(json.getString("uri"), json.getString("core"), json.getString("stem"),
                    json.getBoolean("gba"), json.getBoolean("share"))
            } catch (_: Exception) { f.delete(); null }
        }

    /** The bytes last sent whose arrival the server never confirmed, beside
     *  their [record]: found there later, they are ours, not another
     *  handheld's. */
    fun unconfirmed(record: File) = File(record.path + ".sending")

    fun sending(record: File, sha1: String) = try {
        record.parentFile?.mkdirs()
        unconfirmed(record).writeText(sha1, Charsets.UTF_8)
    } catch (_: Exception) {}

    fun arrived(record: File) { unconfirmed(record).delete() }

    fun isOurs(record: File, serverSha1: String): Boolean = try {
        unconfirmed(record).takeIf { it.isFile }?.readText(Charsets.UTF_8) == serverSha1
    } catch (_: Exception) { false }

    /** What to do with a file whose game's launch couldn't look at the
     *  server, or that goes again. */
    enum class Over {
        /** Nothing newer there: it goes. */
        SEND,
        /** Ours is there already, only the answer was lost. */
        THERE,
        /** Another handheld's is there: the next launch asks. */
        ASK,
    }

    /** [changed]: the server's isn't the one slot. last saw. [there]: its
     *  fingerprint, downloaded only then. */
    fun over(changed: Boolean, localSha1: String?, isOurs: (String) -> Boolean, there: () -> String): Over {
        if (!changed) return Over.SEND
        val sha1 = there()
        return when {
            sha1 == localSha1 -> Over.THERE
            isOurs(sha1) -> Over.SEND
            else -> Over.ASK
        }
    }

    /** The server or the network is away, rather than this file refused. */
    fun away(error: Exception): Boolean = error is java.net.SocketException || error is java.net.SocketTimeoutException ||
        error is java.net.UnknownHostException || error is java.io.EOFException || error.cause is java.io.EOFException

    /**
     * Sends a game's save, then its state. [again]: not after a save in slot.
     * but for one that didn't get there; quiet when it fails once more.
     * [onAway]: the server can't be reached, the others can wait too.
     */
    fun send(context: Context, target: RetroArchStorage.Target, again: Boolean = false,
             onAway: () -> Unit = {}): String? {
        val dir = directory(context)
        val mark = mark(target)
        add(dir, mark)
        var left = false
        var saveUploaded = false
        var stateUploaded = false
        val failed = { error: Exception -> left = true; if (away(error)) onAway() }
        val note = saveThenState(
            { asked -> RommSaves.afterSave(context, target, again, failed, asked) { saveUploaded = true } },
            { RommStates.afterSave(context, target, again, failed) { stateUploaded = true } })
        if (!left) remove(dir, mark)
        // Both transfers use this one worker. Report them only after
        // both finished; an unchanged or deferred file never counts.
        TaskPill.rommSyncWords(saveUploaded, stateUploaded)?.let { TaskPill.confirm(it) }
        return note
    }

    /** A save the next launch asks about keeps its state here too: on the
     *  server alone, the other handheld would resume from it. */
    fun saveThenState(save: (asked: () -> Unit) -> String?, state: () -> String?): String? {
        var asked = false
        val note = save { asked = true }
        val stateNote = if (asked) null else state()
        return note ?: stateNote
    }
}

/** What didn't reach RomM goes again: slot. is back, or the network is. */
internal fun MainActivity.resendToRomm() {
    if (isDestroyed) return
    try {
        rommSync.execute {
            if (!savesGoToRomm()) return@execute
            val marks = RommUnsent.list(RommUnsent.directory(this))
            if (marks.isEmpty()) return@execute
            SlotLog.i("SlotRomm", "RomM: ${marks.size} unsent save(s) go again")
            var away = false
            SleepWork.begin(SleepWork.Kind.SAVE)
            try {
                for (mark in marks) {
                    if (away) break
                    val target = RetroArchStorage.target(this, mark.uri, mark.core, null, null,
                        mark.stem, mark.isGba, mark.shareGbaSaves)
                    val key = rommKey(target)
                    rommResending.add(key)
                    rommBusy.merge(key, 1) { a, b -> a + b }
                    try {
                        RommUnsent.send(this, target, again = true) { away = true }
                    } catch (error: Exception) {
                        SlotLog.w("SlotRomm", "RomM: ${mark.stem} not sent again", error)
                    } finally {
                        rommBusy.computeIfPresent(key) { _, n -> if (n > 1) n - 1 else null }
                        rommResending.remove(key)
                    }
                }
            } finally { SleepWork.end(SleepWork.Kind.SAVE) }
        }
    } catch (error: java.util.concurrent.RejectedExecutionException) {
        SlotLog.w(MainActivity.TAG, "RomM: unsent saves wait", error)
    }
}

/** A launch checks the server only once this game's resend is over, within
 *  the time it gives the server anyway. */
internal fun MainActivity.awaitResend(key: String) {
    val until = android.os.SystemClock.elapsedRealtime() + RommSaves.LAUNCH_BUDGET_MS
    while (key in rommResending && android.os.SystemClock.elapsedRealtime() < until) {
        Thread.sleep(50L)
    }
}
