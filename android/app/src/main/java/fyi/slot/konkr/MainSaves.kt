package fyi.slot.konkr

import android.content.Context
import android.os.SystemClock
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.PREFS
import fyi.slot.konkr.MainActivity.Companion.SHARE_GBA_SAVES
import fyi.slot.konkr.MainActivity.Companion.TAG
import fyi.slot.konkr.MainActivity.CoreStateChoice
import fyi.slot.konkr.MainActivity.SharedGbaChoice
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONObject

/* Saves and states: their exports to the folders and the questions asked when two copies disagree. */

internal fun MainActivity.exportKey(target: RetroArchStorage.Target) = target.stem.lowercase(java.util.Locale.ROOT)

internal fun MainActivity.exportQueued(key: String) = synchronized(exportsLock) {
    exportsPending.merge(key, 1, Int::plus)
}

internal fun MainActivity.exportDone(key: String) = synchronized(exportsLock) {
    exportsPending.computeIfPresent(key) { _, n -> if (n <= 1) null else n - 1 }
    exportsLock.notifyAll()
}

/** Waits until [key]'s exports (or every game's, with null) are done:
 *  its save is in the folders before the launch reads them. */
internal fun MainActivity.awaitExports(key: String?): Long {
    val started = SystemClock.elapsedRealtime()
    synchronized(exportsLock) {
        while (if (key == null) exportsPending.isNotEmpty() else exportsPending.containsKey(key)) {
            exportsLock.wait(1_000L)
        }
    }
    return SystemClock.elapsedRealtime() - started
}

// Runs on the main thread, queueing real storage I/O on saveExports.
// Called at the 100ms foreground pulse AND after the final suspend save,
// so stopping the UI timer cannot strand an export until next resume.
internal fun MainActivity.drainPendingSaveFlush() {
    // Flush requests before accepting a new ROM launch to preserve
    // save-before-load ordering: the launch waits for its own game's
    // exports registered here (awaitExports).
    var completed = nativePollSaveFlush()
    while (completed != null) {
        try {
            val payload = JSONObject(completed)
            val uri = payload.getString("uri")
            val core = Systems.folderForKey(payload.getString("core"))
            val target = activeTargets[uri]
            if (target != null && target.core == core) {
                val exportQueuedAt = SystemClock.elapsedRealtime()
                val key = exportKey(target)
                exportQueued(key)
                // Counted until rommLater has it: no moment between the two.
                val toRomm = payload.optString("manual_stamp", "").isEmpty() &&
                    payload.optString("deleted_stamp", "").isEmpty() && savesGoToRomm()
                if (toRomm) SleepWork.begin(SleepWork.Kind.SAVE)
                try { saveExports.execute {
                    try {
                    val exportAt = SystemClock.elapsedRealtime()
                    val stamp = payload.optString("manual_stamp", "")
                    val deleted = payload.optString("deleted_stamp", "")
                    val failures = if (stamp.isNotEmpty()) {
                        RetroArchStorage.exportManualState(this@drainPendingSaveFlush, target, stamp)
                    } else if (deleted.isNotEmpty()) {
                        RetroArchStorage.deleteManualState(this@drainPendingSaveFlush, target, deleted)
                    } else {
                        // A big state (PICO-8's 33 MB) is compressed and
                        // copied once the next game's first seconds are
                        // over, or back on the shelf (3.4.0-beta8: a Neo Geo
                        // game after PICO-8 stuttered and its sound broke up).
                        if (RetroArchCompression.fullSize(
                                RetroArchStorage.activeExport(this@drainPendingSaveFlush, target)) >= BIG_EXPORT) {
                            val heldAt = SystemClock.elapsedRealtime()
                            while (gameHoldsCopies() && SystemClock.elapsedRealtime() - heldAt < COPY_HOLD_MS) {
                                Thread.sleep(200L)
                            }
                            val held = SystemClock.elapsedRealtime() - heldAt
                            if (held >= 200L) SlotLog.i(TAG, "Save export held while a game played: ${held}ms")
                        }
                        runOnUiThread {
                            // The slot. folder catches up shortly after.
                            uiHandler.removeCallbacks(slotFolderPush)
                            uiHandler.postDelayed(slotFolderPush, 5_000L)
                        }
                        RetroArchStorage.exportAfterSave(this@drainPendingSaveFlush, target).also {
                            // Then to RomM, when Sync Saves with RomM is on:
                            // on its own queue, the next launch doesn't wait.
                            // The resume state follows its save (Sync States, 3.0).
                            if (RommSaves.enabled(this@drainPendingSaveFlush)) rommLater(target, upload = true) {
                                RommUnsent.send(this@drainPendingSaveFlush, target)
                            }
                        }
                    }
                    SlotLog.i(TAG, "Save export: ${SystemClock.elapsedRealtime() - exportAt}ms for " +
                        "${target.core}/${target.stem} (waited ${exportAt - exportQueuedAt}ms to start)")
                    handleExportFailures(failures)
                    } finally {
                        exportDone(key)
                        if (toRomm) SleepWork.end(SleepWork.Kind.SAVE)
                    }
                } } catch (error: java.util.concurrent.RejectedExecutionException) {
                    exportDone(key)
                    if (toRomm) SleepWork.end(SleepWork.Kind.SAVE)
                }
            }
        } catch (error: Exception) {
            SlotLog.e(TAG, "Invalid save sync notification", error)
        }
        completed = nativePollSaveFlush()
    }
}

/** A game's saves are sent to the player's RomM server. */
internal fun MainActivity.savesGoToRomm() = RommSaves.enabled(this) && Romm.signedIn(this)

internal fun MainActivity.handleExportFailures(failures: List<String>) {
    if (failures.isEmpty()) return
    runOnUiThread {
        if (!isDestroyed) {
            SlotLog.w(TAG, "Save export warnings: " + failures.joinToString(" | "))
            val onlyMirrors = failures.all {
                it.startsWith("Shared GBA save sync deferred")
            }
            val notice = if (onlyMirrors)
                "Game saved. The copy for the other core will be made later."
            else exportNotice(failures)
            SlotToast.makeText(this@handleExportFailures, notice, Toast.LENGTH_LONG).show()
        }
    }
}

/** What a failed copy to the save folders says: which copy (Daniel
 *  Byon, 2026-11-15). The full reasons go to logcat. */
internal fun MainActivity.exportNotice(failures: List<String>): String {
    val kinds = failures.filterNot { it.startsWith("Shared GBA save sync deferred") }
    val saves = kinds.any { it.startsWith("Save sync") || it.startsWith("RTC sync") }
    val states = kinds.any { it.startsWith("State sync") || it.startsWith("Manual state") }
    return when {
        saves && states -> "Game saved in slot., but it couldn't be copied to your save folders."
        saves -> "Game saved in slot., but the save couldn't be copied to your save folder."
        states -> "Game saved in slot., but the save state couldn't be copied to your state folder."
        else -> "Game saved, but some copies to your save folders failed."
    }
}

/** Three-way conflict arbitration. Nothing is written to either
 * cartridge while the dialog is open; Cancel must abort ROM launch.
 */
internal fun MainActivity.askSharedGbaConflict(): SharedGbaChoice {
    val ready = CountDownLatch(1)
    val askedAt = SystemClock.elapsedRealtime()
    val selected = java.util.concurrent.atomic.AtomicReference(SharedGbaChoice.CANCEL)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "SAVE CONFLICT",
                "mGBA and gpSP have different saves for this game. Choose which one to keep. " +
                    "Both are backed up.",
                onDismiss = { ready.countDown() })
            // Default to the safe action: accidental A never changes SRAM.
            dialog.addButton("CANCEL") { dialog.dismiss() }
            dialog.addButton("KEEP mGBA SAVE") {
                selected.set(SharedGbaChoice.MGBA)
                dialog.dismiss()
            }
            dialog.addButton("KEEP gpSP SAVE") {
                selected.set(SharedGbaChoice.GPSP)
                dialog.dismiss()
            }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open shared-save choice", error)
            ready.countDown()
        }
    }
    val answer = if (ready.await(120L, TimeUnit.SECONDS)) selected.get()
        else SharedGbaChoice.CANCEL
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    if (answer != SharedGbaChoice.CANCEL) nativeLaunchAnswered()
    return answer
}

/** Both RomM and this handheld have a newer save for the game: the
 *  player picks one, the other is kept beside it. Keeping this handheld's
 *  is the default, so an accidental A never replaces a save. */
internal fun MainActivity.askRommConflict(): RommSaves.Choice {
    val askedAt = SystemClock.elapsedRealtime()
    val ready = CountDownLatch(1)
    val selected = java.util.concurrent.atomic.AtomicReference(RommSaves.Choice.KEEP_HANDHELD)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "ROMM SAVE",
                "RomM and this handheld both have a newer save for this game. " +
                    "Which one do you want to play? The other one is kept.",
                onDismiss = { ready.countDown() })
            dialog.addButton("KEEP THIS ONE") { dialog.dismiss() }
            dialog.addButton("USE ROMM'S") {
                selected.set(RommSaves.Choice.USE_SERVER)
                dialog.dismiss()
            }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the RomM save choice", error)
            ready.countDown()
        }
    }
    val answer = if (ready.await(120L, TimeUnit.SECONDS)) selected.get()
        else RommSaves.Choice.KEEP_HANDHELD
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    nativeLaunchAnswered()
    return answer
}

/**
 * A save or save state deleted outside slot. (in the RetroArch folders,
 * or by hand in the slot. folder), asked before the game starts (Siham
 * 2026-11-18): PUT IT BACK as before, or DELETE IT everywhere. False:
 * cancelled (B), the game doesn't start.
 */
internal fun MainActivity.settleDeletedOutside(target: RetroArchStorage.Target): Boolean {
    val retroArch = RetroArchStorage.goneFromRetroArch(this, target)
    val inFolder = SaveDeletes.forGame(slotFolder.gonePaths(), target.core, target.stem,
        target.romIdentity, target.isGba && target.shareGbaSaves, target.saveCore)
    val kinds = retroArch + inFolder.values
    if (kinds.isEmpty()) return true
    val where = buildSet {
        if (retroArch.isNotEmpty()) add(SaveDeletes.Where.RETROARCH)
        if (inFolder.isNotEmpty()) add(SaveDeletes.Where.SLOT_FOLDER)
    }
    val gone = SaveDeletes.Gone(kinds, where, inFolder.keys)
    SlotLog.i(TAG, "Deleted outside slot.: ${target.core}/${target.stem} $kinds from $where")
    // A save alone: its game's save state holds it too, and would bring
    // it back at the next launch (Siham 2026-11-18).
    val withState = SaveDeletes.Kind.SAVE in kinds && SaveDeletes.Kind.STATE !in kinds &&
        RetroArchStorage.hasOwnState(this, target)
    when (askDeleted(SaveDeletes.message(target.stem, gone, withState))) {
        null -> return false
        SaveDeletes.Choice.PUT_BACK -> {
            if (retroArch.isNotEmpty()) RetroArchStorage.putBackInRetroArch(this, target, retroArch)
            slotFolder.putBack(inFolder.keys)
        }
        SaveDeletes.Choice.DELETE -> {
            val all = if (withState) kinds + SaveDeletes.Kind.STATE else kinds
            RetroArchStorage.deleteEverywhere(this, target, all)
            if (SaveDeletes.Kind.SAVE in kinds) rommLater(target, upload = false) {
                RommSaves.deleted(this, target)
                null
            }
            if (SaveDeletes.Kind.STATE in all) rommLater(target, upload = false) {
                RommStates.deleted(this, target)
                null
            }
            slotFolder.deleted(inFolder.keys)
        }
    }
    return true
}

/** Which of a game's two saves to play (beta39): true for this
 *  handheld's, false for the folder's; null when cancelled (B). */
internal fun MainActivity.askTwoSaves(title: String, two: SlotFolder.TwoSavesFound): Boolean? {
    val askedAt = SystemClock.elapsedRealtime()
    val ready = CountDownLatch(1)
    val selected = java.util.concurrent.atomic.AtomicReference<Boolean?>(null)
    val day = java.text.SimpleDateFormat("d MMM HH:mm", java.util.Locale.ENGLISH)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "TWO SAVES",
                "Two saves for $title: one from this handheld (${day.format(java.util.Date(two.handheldModified))}), " +
                    "one from your slot. folder (${day.format(java.util.Date(two.folderModified))}). " +
                    "Which one should slot. use? The other one is kept.",
                onDismiss = { ready.countDown() })
            dialog.addButton("THIS HANDHELD'S") {
                selected.set(true)
                dialog.dismiss()
            }
            dialog.addButton("THE FOLDER'S") {
                selected.set(false)
                dialog.dismiss()
            }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the two saves choice", error)
            ready.countDown()
        }
    }
    val answer = if (ready.await(120L, TimeUnit.SECONDS)) selected.get() else null
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    if (answer != null) nativeLaunchAnswered()
    return answer
}

/** A save another handheld deleted, seen through RomM (beta39): true
 *  to delete it here too; B or no answer keeps it. */
/** Sync States with RomM (3.0): both the server's resume state and this
 *  handheld's changed since they last met. */
internal fun MainActivity.askRommStateConflict(): RommStates.Choice {
    val askedAt = SystemClock.elapsedRealtime()
    val ready = CountDownLatch(1)
    val selected = java.util.concurrent.atomic.AtomicReference(RommStates.Choice.KEEP_HANDHELD)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "ROMM STATE",
                "This game was also played from a state on another handheld. " +
                    "Which one do you want to resume? The other one is kept.",
                onDismiss = { ready.countDown() })
            dialog.addButton("KEEP THIS ONE") { dialog.dismiss() }
            dialog.addButton("USE ROMM'S") {
                selected.set(RommStates.Choice.USE_SERVER)
                dialog.dismiss()
            }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the RomM state choice", error)
            ready.countDown()
        }
    }
    val answer = if (ready.await(120L, TimeUnit.SECONDS)) selected.get()
        else RommStates.Choice.KEEP_HANDHELD
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    nativeLaunchAnswered()
    return answer
}

/** Sync States with RomM (3.0): the game's resume state is gone from
 *  the server. True to delete it here too. */
internal fun MainActivity.askStateDeletedElsewhere(title: String): Boolean {
    val askedAt = SystemClock.elapsedRealtime()
    val ready = CountDownLatch(1)
    val delete = java.util.concurrent.atomic.AtomicBoolean(false)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "DELETED",
                "The save state of $title was deleted from RomM. Delete it here too, " +
                    "or keep this handheld's?",
                onDismiss = { ready.countDown() })
            dialog.addButton("DELETE IT") {
                delete.set(true)
                dialog.dismiss()
            }
            dialog.addButton("KEEP IT") { dialog.dismiss() }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the state deleted elsewhere choice", error)
            ready.countDown()
        }
    }
    val answer = ready.await(120L, TimeUnit.SECONDS) && delete.get()
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    nativeLaunchAnswered()
    return answer
}

internal fun MainActivity.askDeletedElsewhere(title: String): Boolean {
    val askedAt = SystemClock.elapsedRealtime()
    val ready = CountDownLatch(1)
    val delete = java.util.concurrent.atomic.AtomicBoolean(false)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "DELETED",
                "The save of $title was deleted from RomM. Delete it here too, " +
                    "or keep this handheld's?",
                onDismiss = { ready.countDown() })
            dialog.addButton("DELETE IT") {
                delete.set(true)
                dialog.dismiss()
            }
            dialog.addButton("KEEP IT") { dialog.dismiss() }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the deleted elsewhere choice", error)
            ready.countDown()
        }
    }
    val answer = ready.await(120L, TimeUnit.SECONDS) && delete.get()
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    nativeLaunchAnswered()
    return answer
}

/** The window of [settleDeletedOutside]. Null: cancelled (B). */
internal fun MainActivity.askDeleted(message: String): SaveDeletes.Choice? {
    val askedAt = SystemClock.elapsedRealtime()
    val ready = CountDownLatch(1)
    val selected = java.util.concurrent.atomic.AtomicReference<SaveDeletes.Choice?>(null)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "DELETED", message, onDismiss = { ready.countDown() })
            dialog.addButton("PUT IT BACK") {
                selected.set(SaveDeletes.Choice.PUT_BACK)
                dialog.dismiss()
            }
            dialog.addButton("DELETE IT") {
                selected.set(SaveDeletes.Choice.DELETE)
                dialog.dismiss()
            }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the deleted save choice", error)
            ready.countDown()
        }
    }
    val answer = if (ready.await(120L, TimeUnit.SECONDS)) selected.get() else null
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    if (answer != null) nativeLaunchAnswered()
    return answer
}

/** Issue #116. Null: cancelled (B), the game doesn't start. */
internal fun MainActivity.askFolderSave(): RetroArchStorage.FolderSaveChoice? {
    val askedAt = SystemClock.elapsedRealtime()
    val ready = CountDownLatch(1)
    val selected = java.util.concurrent.atomic.AtomicReference<RetroArchStorage.FolderSaveChoice?>(null)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "SAVE FOLDER",
                "Your save folder has a different game save from where you left off in slot.",
                onDismiss = { ready.countDown() })
            dialog.addButton("USE THE FOLDER'S SAVE") {
                selected.set(RetroArchStorage.FolderSaveChoice.USE_FOLDER)
                dialog.dismiss()
            }
            dialog.addButton("RESUME WHERE YOU LEFT OFF") {
                selected.set(RetroArchStorage.FolderSaveChoice.RESUME)
                dialog.dismiss()
            }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the save folder choice", error)
            ready.countDown()
        }
    }
    val answer = if (ready.await(120L, TimeUnit.SECONDS)) selected.get() else null
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    if (answer != null) nativeLaunchAnswered()
    return answer
}

/** This dialog is deliberately rare: only Share Saves ON, actual core
 *  change, and an existing destination-core auto-state. The ROM loader
 *  worker waits while the UI thread remains free to handle the answer.
 */
internal fun MainActivity.askCoreSwitchResume(core: String): CoreStateChoice {
    val ready = CountDownLatch(1)
    val askedAt = SystemClock.elapsedRealtime()
    val selected = java.util.concurrent.atomic.AtomicReference(CoreStateChoice.CANCEL)
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "SAVE STATE",
                "The $core save state may be older than your in-game save. " +
                    "Choose which one to load.",
                onDismiss = { ready.countDown() })
            dialog.addButton("CANCEL") { dialog.dismiss() }
            dialog.addButton("IN-GAME SAVE") {
                selected.set(CoreStateChoice.SHARED)
                dialog.dismiss()
            }
            dialog.addButton("$core SAVE STATE") {
                selected.set(CoreStateChoice.EXISTING)
                dialog.dismiss()
            }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open core-state choice", error)
            ready.countDown()
        }
    }
    val answer = if (ready.await(120L, TimeUnit.SECONDS)) selected.get()
        else CoreStateChoice.CANCEL
    nativeLaunchAsked(SystemClock.elapsedRealtime() - askedAt)
    if (answer != CoreStateChoice.CANCEL) nativeLaunchAnswered()
    return answer
}

/** OFF is the safe default, including upgrades from pre-option builds.
 *  Never merge mGBA/gpSP state files; enabling opt-in affects only the
 *  next ROM launch and refuses genuine two-core SRAM conflicts.
 */
internal fun MainActivity.toggleShareGbaSaves() {
    if (nativeIsPlaying()) {
        SlotToast.makeText(this, "Eject the cartridge first.",
            Toast.LENGTH_LONG).show()
        return
    }
    val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    val enabled = !prefs.getBoolean(SHARE_GBA_SAVES, false)
    if (!prefs.edit().putBoolean(SHARE_GBA_SAVES, enabled).commit()) {
        SlotToast.makeText(this, "Couldn't save this setting.",
            Toast.LENGTH_LONG).show()
        return
    }
    nativeSetShareSaves(enabled)
    SlotToast.makeText(this,
        if (enabled) "Compatible cores share saves."
        else "Each core keeps its own saves.",
        Toast.LENGTH_LONG).show()
}

/** A state from this size up waits while a game plays (PICO-8's 33 MB). */
internal const val BIG_EXPORT = 4L shl 20
/** How long a big copy waits for the game at most: past its first seconds. */
internal const val COPY_HOLD_MS = 30_000L

/** A game plays, or one is about to start, in the foreground: big copies wait. */
internal fun MainActivity.gameHoldsCopies(): Boolean =
    resumed && !isDestroyed && (nativeIsPlaying() || nativeLaunchWaiting())
