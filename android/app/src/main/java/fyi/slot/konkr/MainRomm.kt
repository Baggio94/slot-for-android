package fyi.slot.konkr

import android.util.AtomicFile
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.TAG

/* Library > RomM on the Android side: requests, labels and the ROM folder it downloads to. */

internal fun MainActivity.rommKey(target: RetroArchStorage.Target) = target.romIdentity + "." + target.core

internal fun MainActivity.rommLater(target: RetroArchStorage.Target, upload: Boolean, work: () -> String?) {
    val key = rommKey(target)
    if (upload && !rommQueued.add(key)) return
    rommBusy.merge(key, 1) { a, b -> a + b }
    SleepWork.begin(SleepWork.Kind.SAVE)
    try {
        rommSync.execute {
            if (upload) rommQueued.remove(key)
            try {
                work()?.let { note ->
                    runOnUiThread {
                        if (!isDestroyed) SlotToast.makeText(this@rommLater, note, Toast.LENGTH_SHORT).show()
                    }
                }
            } catch (error: Exception) {
                SlotLog.w(TAG, "RomM save work skipped", error)
            } finally {
                rommBusy.computeIfPresent(key) { _, n -> if (n > 1) n - 1 else null }
                SleepWork.end(SleepWork.Kind.SAVE)
            }
        }
    } catch (error: Exception) {
        if (upload) rommQueued.remove(key)
        rommBusy.computeIfPresent(key) { _, n -> if (n > 1) n - 1 else null }
        SleepWork.end(SleepWork.Kind.SAVE)
        SlotLog.w(TAG, "RomM save work not queued", error)
    }
}

/** A downloaded cart wears the label RomM's page showed for it at once,
 *  rather than waiting for the label search: the same art set, cut as
 *  the shelf's. Only when it has no label yet and its system is the one
 *  the label was cut for. On the scanner thread, before the shelf; a
 *  cart already drawn gets its new face too. */
internal fun MainActivity.giveRommLabels(json: String) {
    if (rommLabels.isEmpty()) return
    val platforms = try {
        RomLibrary.indexEntries(json).associate { it.uri to it.platform }
    } catch (_: Exception) { return }
    for ((uri, given) in rommLabels.entries.toList()) {
        // Not in this index yet: kept for the next one.
        val platform = platforms[uri] ?: continue
        rommLabels.remove(uri)
        val (label, labelPlatform) = given
        try {
            if (platform != labelPlatform) continue
            val target = CartLabelPaths.file(filesDir, uri)
            if (target.exists() || !label.isFile) continue
            target.parentFile?.mkdirs()
            val atomic = AtomicFile(target)
            val out = atomic.startWrite()
            try {
                label.inputStream().use { it.copyTo(out) }
                atomic.finishWrite(out)
            } catch (error: Exception) {
                atomic.failWrite(out)
                throw error
            }
            autoLabelUpdates.add(uri)
        } catch (error: Exception) {
            SlotLog.w(TAG, "RomM label not given to its cart; the label search will", error)
        }
    }
}

/** RomM needs the ROM folder writable: the picker, on the folder chosen
 *  before when Android allows it. */
internal fun MainActivity.chooseRomFolderForRomm() {
    // The page stays behind Android's picker, as Library's rows do
    // (it closed, and the games came with no page to follow them).
    nativeExternalBegin()
    openRomFolderPicker()
}
