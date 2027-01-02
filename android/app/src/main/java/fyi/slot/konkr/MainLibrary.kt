package fyi.slot.konkr

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.os.SystemClock
import android.provider.DocumentsContract
import android.util.AtomicFile
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.BIOS_REQUEST
import fyi.slot.konkr.MainActivity.Companion.BIOS_ROOT
import fyi.slot.konkr.MainActivity.Companion.FOLDER_REQUEST
import fyi.slot.konkr.MainActivity.Companion.PREFS
import fyi.slot.konkr.MainActivity.Companion.ROM_CACHE_MAX_BYTES
import fyi.slot.konkr.MainActivity.Companion.ROM_CACHE_NAME
import fyi.slot.konkr.MainActivity.Companion.ROM_CACHE_SCHEMA
import fyi.slot.konkr.MainActivity.Companion.ROM_ROOT
import fyi.slot.konkr.MainActivity.Companion.SAVE_REQUEST
import fyi.slot.konkr.MainActivity.Companion.SAVE_ROOT
import fyi.slot.konkr.MainActivity.Companion.SILENT_PUBLISH_MS
import fyi.slot.konkr.MainActivity.Companion.STATE_REQUEST
import fyi.slot.konkr.MainActivity.Companion.STATE_ROOT
import fyi.slot.konkr.MainActivity.Companion.TAG
import fyi.slot.konkr.MainActivity.PendingLibraryIndex
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONArray
import org.json.JSONObject

/* The ROM library and the folders: scanning, the cached library, the folder pickers, transfers and deletions. */

/** Whether a ROM folder was ever chosen (writable or not). */
internal fun MainActivity.hasRomFolder(): Boolean =
    getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null) != null

/** Folders slot. already uses for something else (scenario A7). */
internal fun MainActivity.otherFolders(): Set<String> {
    val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    return listOf(ROM_ROOT, BIOS_ROOT, SAVE_ROOT, STATE_ROOT)
        .mapNotNull { prefs.getString(it, null) }.toSet()
}

/** The ROM folder is on an SD card that isn't in this handheld now
 *  (taken out, or in another one): the shelf greys its carts. Only the
 *  mounted volumes are looked at, so this is cheap enough to poll. */
internal fun MainActivity.romCardMissing(): Boolean = try {
    val root = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)?.let(Uri::parse)
    val volume = root?.takeIf { it.authority == "com.android.externalstorage.documents" }
        ?.let { android.provider.DocumentsContract.getTreeDocumentId(it).substringBefore(':', "") }
    if (volume == null || volume.isEmpty() || volume == "primary") false
    else getSystemService(android.os.storage.StorageManager::class.java).storageVolumes.none {
        it.uuid.equals(volume, ignoreCase = true) && it.state == android.os.Environment.MEDIA_MOUNTED
    }
} catch (_: Exception) { false }

/** The ROM folder's place on its storage (`Roms`), kept in slot.json. */
internal fun MainActivity.romFolderPath(): String? = try {
    getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)?.let {
        android.provider.DocumentsContract.getTreeDocumentId(Uri.parse(it)).substringAfter(':', "")
            .takeIf { path -> path.isNotEmpty() }
    }
} catch (_: Exception) { null }

/** The BIOS folder's path on its storage, for slot.json (3.0.1-beta12). */
internal fun MainActivity.biosFolderPath(): String? = try {
    getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(BIOS_ROOT, null)?.let {
        android.provider.DocumentsContract.getTreeDocumentId(Uri.parse(it)).substringAfter(':', "")
            .takeIf { path -> path.isNotEmpty() }
    }
} catch (_: Exception) { null }

/** Scenario D1: a slot folder from another handheld names its ROM
 *  folder; with none chosen here, the picker opens right on it, then on
 *  its BIOS folder when it names one too (3.0.1-beta12). */
internal fun MainActivity.suggestRomFolder(path: String?, bios: String?) {
    val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    val volume = slotFolder.volume() ?: return
    biosAfterRoms = bios?.takeIf { !prefs.contains(BIOS_ROOT) }
    if (path == null || prefs.getString(ROM_ROOT, null) != null) {
        suggestBiosFolder()
        return
    }
    SlotToast.makeText(this, "Now choose your ROM folder.", Toast.LENGTH_LONG).show()
    openRomFolderPicker(android.provider.DocumentsContract.buildDocumentUri(
        "com.android.externalstorage.documents", "$volume:$path"))
}

/** The slot folder's BIOS folder, the picker opened right on it. A new
 *  installation is never asked: BIOS are added in Library when wanted
 *  (Siham 2026-11-25). */
internal fun MainActivity.suggestBiosFolder() {
    val path = biosAfterRoms ?: return
    biosAfterRoms = null
    if (getSharedPreferences(PREFS, Context.MODE_PRIVATE).contains(BIOS_ROOT) || isDestroyed || nativeIsPlaying()) return
    val volume = slotFolder.volume() ?: return
    SlotToast.makeText(this, "Now choose your BIOS folder.", Toast.LENGTH_LONG).show()
    nativeExternalBegin()
    openBiosFolderPicker(android.provider.DocumentsContract.buildDocumentUri(
        "com.android.externalstorage.documents", "$volume:$path"))
}

internal fun MainActivity.refreshLibrary() {
    val saved = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)
    if (saved == null) {
        SlotToast.makeText(this, "Choose your ROM folder first.", Toast.LENGTH_SHORT).show()
        openRomFolderPicker()
        return
    }
    val uri = Uri.parse(saved)
    if (contentResolver.persistedUriPermissions.none { it.uri == uri && it.isReadPermission }) {
        SlotToast.makeText(this, "ROM folder access lost. Choose it again.", Toast.LENGTH_SHORT).show()
        openRomFolderPicker()
        return
    }
    manualRefreshSerial.incrementAndGet()
    manualBiosFailed.set(false)
    manualCatalogueFailed.set(false)
    manualScanPartial.set(false)
    manualOfflineNotice.set(false)
    getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(BIOS_ROOT, null)?.let { savedBios ->
        val bios = Uri.parse(savedBios)
        if (contentResolver.persistedUriPermissions.any { it.uri == bios && it.isReadPermission }) {
            importBiosFolder(bios, persistSelection = false, quietRetries = 0, manualRefresh = true)
        } else {
            manualBiosFailed.set(true)
            SlotLog.w(TAG, "BIOS folder access expired; previous BIOS kept")
        }
    }
    scanFolder(uri, refreshArtwork = true)
    syncPico8Favourites()
    // The player's overlays and shaders dropped in the slot. folder:
    // brought in and listed now, not at the next return to slot.
    slotFolder.syncLooks { nativeLooksArrived() }
}

internal fun MainActivity.openSharedFolderPicker(requestCode: Int) {
    check(requestCode == SAVE_REQUEST || requestCode == STATE_REQUEST)
    SlotBuildBehavior.externalFolderRestrictionMessage(packageName)?.let { restriction ->
        nativeExternalReturn()
        SlotToast.makeText(this, restriction, Toast.LENGTH_LONG).show()
        return
    }
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
            Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
    }
    try {
        @Suppress("DEPRECATION")
        startActivityForResult(intent, requestCode)
    } catch (error: ActivityNotFoundException) {
        nativeExternalReturn()
        SlotToast.makeText(this, "Couldn't open the folder picker.", Toast.LENGTH_LONG).show()
    }
}

internal fun MainActivity.openBiosFolderPicker(initial: Uri? = null) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
        addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or
            Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
        )
        // Opens on Internal storage > BIOS when there is one (3.5.0-beta22).
        putExtra(android.provider.DocumentsContract.EXTRA_INITIAL_URI,
            initial ?: internalFolderStart("BIOS"))
    }
    try {
        @Suppress("DEPRECATION")
        startActivityForResult(intent, BIOS_REQUEST)
    } catch (error: ActivityNotFoundException) {
        nativeExternalReturn()
        SlotToast.makeText(this, "Couldn't open the folder picker.", Toast.LENGTH_LONG).show()
    }
}

/** The BIOS asked for until now are in slot., for a game whose system has some. */
internal fun MainActivity.awaitBios(ext: String) {
    if (!BiosLibrary.mayRead(ext)) return
    importBiosToCome()
    biosLoader.submit {}.get()
}

/** The BIOS folder's reading put off as slot. started for a game that reads
 *  none: both read the same storage, which gave the game's saves later. */
internal fun MainActivity.importBiosToCome() {
    biosToCome.getAndSet(null)?.let { importBiosFolder(it, persistSelection = false) }
}

/** One at a time, never on the UI/GL thread; launches wait for it (awaitBios). */
internal fun MainActivity.importBiosFolder(uri: Uri, persistSelection: Boolean, quietRetries: Int = 3, manualRefresh: Boolean = false) {
    // The BIOS folder's card is out (beta41): the staged copy is used,
    // nothing is read, no retries filling the log.
    if (!persistSelection && !SlotFolder.volumeMounted(this, SlotFolder.volumeOf(uri))) {
        SlotLog.i(TAG, "BIOS folder's card is out: the copy already in slot. is used")
        if (manualRefresh) manualBiosFailed.set(true)
        return
    }
    biosLoader.execute {
        val notes = mutableListOf<BiosLibrary.Note>()
        try {
            val imported = BiosLibrary.importFrom(this, uri, allowEmpty = !persistSelection, notes,
                again = persistSelection || manualRefresh)
            SlotLog.i(TAG, "BIOS imported (${imported.size}): ${imported.joinToString()}")
            val said = biosNote(notes, always = persistSelection || manualRefresh)
            // PICO-8 staged: its shelf and Splore show now, not at the
            // next start (Siham 2026-11-28). The same carts: nothing moves.
            if ("PICO-8" in imported) nativeTouchLibrary()
            // Restoring the already selected BIOS at startup stays silent.
            val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            if (persistSelection) {
                prefs.edit().putString(BIOS_ROOT, uri.toString()).apply()
            }
            if (persistSelection) runOnUiThread {
                if (!isDestroyed) {
                    TaskPill.confirm("BIOS READY")
                    SlotToast.makeText(this, said ?: "BIOS ready. Used from your next game.",
                        Toast.LENGTH_LONG).show()
                }
            } else if (said != null) runOnUiThread {
                if (!isDestroyed) SlotToast.makeText(this, said, Toast.LENGTH_LONG).show()
            }
        } catch (error: Exception) {
            SlotLog.e(TAG, "BIOS folder import failed", error)
            if (manualRefresh) manualBiosFailed.set(true)
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                if (manualRefresh) {
                    SlotToast.makeText(this, "BIOS folder unavailable. BIOS kept.", Toast.LENGTH_LONG).show()
                } else if (!persistSelection) {
                    // Silent startup restore: right after a reboot (slot.
                    // as home app) the storage provider may not be ready
                    // yet. The previously staged BIOS copy is kept, so
                    // retry quietly instead of showing an error.
                    if (quietRetries > 0) {
                        uiHandler.postDelayed({
                            if (!isDestroyed) importBiosFolder(uri, false, quietRetries - 1)
                        }, 5_000L)
                    }
                } else {
                    SlotToast.makeText(this,
                        BiosLibrary.sentence(notes) ?: "Couldn't import BIOS. Check the folder.",
                        Toast.LENGTH_LONG).show()
                }
            }
        }
    }
}

/** What to say of the BIOS folder's bad files: each time the player asked
 *  for it to be read, else once for each file. */
private fun MainActivity.biosNote(notes: List<BiosLibrary.Note>, always: Boolean): String? {
    for (note in notes) SlotLog.w(TAG, "BIOS ${note.name}: " +
        if (note.used) "used, but no known dump" else "not a BIOS, not used")
    val prefs = getSharedPreferences("bios-notes", Context.MODE_PRIVATE)
    val told = prefs.getStringSet("told", emptySet()).orEmpty()
    val marks = notes.map { "${it.name}:${it.mark}" }.toSet()
    if (marks != told) prefs.edit().putStringSet("told", marks).apply()
    return BiosLibrary.sentence(if (always) notes else notes.filter { "${it.name}:${it.mark}" !in told })
}

/** Where the folder picker starts: the first of [names] found at the top of
 *  the internal storage, else the top itself, so the player only creates
 *  the folder there or picks it. */
internal fun internalFolderStart(vararg names: String): Uri {
    val found = topFolder(Environment.getExternalStorageDirectory(), *names)
    return DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:${found.orEmpty()}")
}

/** The folder at the top of [top] named one of [names], whatever its
 *  letters' case (roms, ROMS, Slot...), by its own name; null when there is
 *  none (3.5.0-rc4, Siham 2026-12-12). */
internal fun topFolder(top: File, vararg names: String): String? {
    val listed = try { top.listFiles()?.filter { it.isDirectory }?.map { it.name } } catch (_: Exception) { null }
    for (name in names) {
        listed?.firstOrNull { it.equals(name, ignoreCase = true) }?.let { return it }
    }
    // Without a listing, the names as written (the storage itself mostly
    // ignores their case).
    return names.firstOrNull { name -> try { File(top, name).isDirectory } catch (_: Exception) { false } }
}

internal fun MainActivity.openRomFolderPicker(initial: Uri? = null) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
        // Writable since 2.3: RomM saves the games it downloads there.
        addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
            Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
        )
        // Opens on the folder chosen before, to choose it again; the first
        // time on Internal storage > ROMs, as ES-DE does (3.5.0-beta22).
        val chosen = if (initial != null) initial
        else getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)?.let { saved ->
            try {
                val tree = Uri.parse(saved)
                android.provider.DocumentsContract.buildDocumentUriUsingTree(tree,
                    android.provider.DocumentsContract.getTreeDocumentId(tree))
            } catch (_: Exception) { null }
        }
        putExtra(android.provider.DocumentsContract.EXTRA_INITIAL_URI,
            chosen ?: internalFolderStart("ROMs"))
    }
    try {
        @Suppress("DEPRECATION")
        startActivityForResult(intent, FOLDER_REQUEST)
    } catch (error: ActivityNotFoundException) {
        nativeExternalReturn()
        nativeSetShelfStatus(shelfPickerError)
        SlotLog.w(TAG, "Android folder picker unavailable", error)
    }
}

/** A newly chosen save or state folder gets everything slot. keeps of
 *  that kind (RetroArchStorage.planTransfer / applyTransfer), on the game
 *  loader so no launch imports from or exports to the folder meanwhile.
 *  Where the folder already holds a different copy, the player chooses. */
internal fun MainActivity.transferToFolder(root: Uri, states: Boolean) {
    val noun = if (states) "state" else "save"
    gameLoader.execute {
        // Every game's copy to the folders first: the transfer sees
        // the saves as they are (3.2 perf, saveExports).
        awaitExports(null)
        val result = try {
            val plan = RetroArchStorage.planTransfer(applicationContext, root, states)
            val keepSlot = plan.different.isEmpty() ||
                askTransferConflict(states, plan.different.map {
                    if (states) it.name.substringBefore(".state") else it.name.substringBeforeLast('.')
                }.distinct().size)
            RetroArchStorage.applyTransfer(applicationContext, plan, keepSlot)
        } catch (error: Exception) {
            SlotLog.e(TAG, "Folder transfer failed", error)
            null
        }
        val text = when {
            result == null -> "Couldn't copy ${noun}s. They're safe."
            result.copied + result.replaced + result.kept == 0 && result.failed == 0 ->
                if (result.same > 0) "Your ${noun}s were already in the folder." else "No ${noun}s to copy yet."
            else -> buildString {
                val moved = result.copied + result.replaced
                append("Copied $moved file${if (moved == 1) "" else "s"} to the folder.")
                if (result.replaced > 0) append(" The folder's old copies were kept as .before-transfer files.")
                if (result.kept > 0) append(" The folder's ${noun}s were kept; slot.'s are beside them as .slot files.")
                if (result.failed > 0) append(" ${result.failed} couldn't be copied and stay in slot.")
            }
        }
        uiHandler.post { SlotToast.makeText(this, text, Toast.LENGTH_LONG).show() }
    }
}

/** Which copy a folder keeps for games it already holds differently:
 *  true for slot.'s. The other is always kept beside it. Called from the
 *  game loader, which waits while the UI thread shows the choice. */
internal fun MainActivity.askTransferConflict(states: Boolean, games: Int): Boolean {
    val ready = CountDownLatch(1)
    val keepSlot = java.util.concurrent.atomic.AtomicBoolean(false)
    val noun = if (states) "states" else "saves"
    runOnUiThread {
        if (isDestroyed || isFinishing) { ready.countDown(); return@runOnUiThread }
        try {
            val dialog = SlotModalDialog(this, "${noun.uppercase()} ALREADY IN THIS FOLDER",
                "$games game${if (games == 1) " has" else "s have"} different $noun in this folder " +
                    "than in slot. Which should the folder keep? The other copy is kept beside it.",
                onDismiss = { ready.countDown() })
            dialog.addButton("KEEP SLOT. ${noun.uppercase()}") {
                keepSlot.set(true)
                dialog.dismiss()
            }
            dialog.addButton("KEEP FOLDER ${noun.uppercase()}") { dialog.dismiss() }
            dialog.show()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Cannot open the folder transfer choice", error)
            ready.countDown()
        }
    }
    // No answer keeps the folder's: nothing is lost either way.
    return ready.await(300L, TimeUnit.SECONDS) && keepSlot.get()
}

/** Read only a cache that belongs to this persisted SAF tree. */
internal fun MainActivity.cachedLibraryGames(root: Uri): String? {
    val file = File(filesDir, ROM_CACHE_NAME)
    if (!file.isFile || file.length() !in 1L..ROM_CACHE_MAX_BYTES.toLong()) return null
    return try {
        val metadata = JSONObject(file.readText(Charsets.UTF_8))
        if (metadata.optInt("schema") != ROM_CACHE_SCHEMA ||
            metadata.optString("root") != root.toString()) null
        else metadata.optJSONArray("games")?.toString()
    } catch (error: Exception) {
        SlotLog.w(TAG, "Invalid ROM cache; scanning without replacing it first", error)
        null
    }
}

/** Reuse cached labels immediately without rescanning on the UI thread. */
internal fun MainActivity.restoreCachedLibrary(root: Uri): Boolean {
    val games = cachedLibraryGames(root) ?: return false
    return try {
        val count = setStudioOverrides(games)
        if (count < 0) return false
        nativeSetShelfStatus(if (count == 0) shelfEmpty else shelfNone)
        SlotLog.i(TAG, "Restored $count cached ROMs without SAF rescan")
        true
    } catch (error: Exception) {
        SlotLog.w(TAG, "Cached library unavailable; scanning", error)
        false
    }
}

/** AtomicFile retains the previous library if the write fails. */
internal fun MainActivity.storeCachedLibrary(root: Uri, json: String) {
    val payload = JSONObject()
        .put("schema", ROM_CACHE_SCHEMA)
        .put("root", root.toString())
        .put("games", JSONArray(json))
        .toString().toByteArray(Charsets.UTF_8)
    if (payload.size > ROM_CACHE_MAX_BYTES) {
        SlotLog.w(TAG, "ROM library cache exceeds safe limit")
        return
    }
    val atomic = AtomicFile(File(filesDir, ROM_CACHE_NAME))
    val stream = atomic.startWrite()
    try {
        stream.write(payload)
        atomic.finishWrite(stream)
    } catch (error: Exception) {
        atomic.failWrite(stream)
        throw error
    }
}

/** The scanner never publishes directly. This method runs on the UI
 * thread only. Rust also rechecks the idle state at the exact GL swap,
 * guarding against a cartridge inserted between the two callbacks.
 */
internal fun MainActivity.publishPendingLibraryIfIdle() {
    val next = pendingLibraryIndex ?: return
    if (scanSerial.get() != next.serial) {
        pendingLibraryIndex = null
        libraryRefreshIndicator.hide()
        return
    }
    if (!resumed || !nativeCanRefreshLibrary()) return
    if (next.silent && (next.json.length to next.json.hashCode()) == lastPublishedIndex) {
        pendingLibraryIndex = null
        SlotLog.i(TAG, "RomM: shelf already shows these games")
        return
    }
    // RomM's games while more are coming: a group every 2.5 s at most.
    if (next.silent && romm.downloading() &&
        SystemClock.uptimeMillis() - lastSilentPublishAt < SILENT_PUBLISH_MS) {
        if (!silentHeldLogged) { silentHeldLogged = true; SlotLog.i(TAG, "RomM: games held for the next group") }
        return
    }
    if (next.silent) {
        silentHeldLogged = false
        SlotLog.i(TAG, "RomM: group to the shelf (more coming: ${romm.downloading()})")
    }
    val saved = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)
    if (saved != next.root.toString()) {
        pendingLibraryIndex = null
        libraryRefreshIndicator.hide()
        return
    }
    pendingLibraryIndex = null
    if (!next.silent) libraryRefreshIndicator.show()
    else lastSilentPublishAt = SystemClock.uptimeMillis()
    lastPublishedIndex = next.json.length to next.json.hashCode()
    val count = try { nativeSetLibrary(next.prepared) } catch (error: Exception) {
        SlotLog.e(TAG, "Changed ROM library could not be applied", error)
        -1
    }
    if (count < 0) {
        libraryRefreshIndicator.hide()
        nativeSetShelfStatus(shelfImportError)
        return
    }
    shelfCarts = count
    nativeSetShelfStatus(if (count == 0) shelfEmpty else shelfNone)
    // Index persistence and RA diagnostics remain on background workers.
    scanner.execute {
        if (scanSerial.get() != next.serial) return@execute
        try {
            storeCachedLibrary(next.root, next.json)
            // RomM's games still coming: one search once they're all in.
            if (!(next.silent && romm.downloading())) {
                startRaSmartCache()
                if (next.refreshArtwork) requestArtworkRefresh() else startAutoCartLabels()
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "ROM cache write failed; displayed shelf is intact", error)
        }
    }
    // No "0 cartridges ready.": an empty shelf already says so.
    if (next.partial && !next.silent) {
        // Even after a quiet scan: the player should know why some
        // games are missing (issue #122).
        SlotToast.makeText(this,
            "Too many games: $count ready, rest skipped.",
            Toast.LENGTH_LONG).show()
    } else if (!next.quiet && !next.refreshArtwork && count > 0) {
        TaskPill.confirm(if (count == 1) "1 CARTRIDGE READY" else "$count CARTRIDGES READY")
    }
    // Brief subtle spinner only for a changed library; never for
    // unchanged boot scans and never while a game is active.
    uiHandler.postDelayed({
        if (hasLibraryRefreshIndicator && !isDestroyed &&
            pendingLibraryIndex == null) libraryRefreshIndicator.hide()
    }, 700L)
}

/** `quiet`: no toast at the end. `shown`: its progress shows (top right
 *  over carts, centred on an empty shelf); only the scan behind the
 *  boot's cached shelf is hidden (RomM's show: Siham 2026-11-16). */
internal fun MainActivity.scanFolder(uri: Uri, quiet: Boolean = false, shown: Boolean = !quiet, refreshArtwork: Boolean = false) {
    val serial = scanSerial.incrementAndGet()
    pendingLibraryIndex = null
    if (hasLibraryRefreshIndicator) libraryRefreshIndicator.hide()
    if (shown) nativeSetShelfStatus(shelfScanning)
    // Refresh Library over a shelf of carts: the scan shows top right in
    // the task rail; on an empty shelf the renderer draws it centred.
    val inRail = shown && shelfCarts > 0
    if (inRail && hasLibraryRefreshIndicator) libraryRefreshIndicator.showScan(0, 0)
    var lastReport = 0L
    val progress: ((Int, Int) -> Unit)? = if (!shown) null else { done, total ->
        val now = SystemClock.uptimeMillis()
        if (now - lastReport >= 100L || (total > 0 && done >= total)) {
            lastReport = now
            runOnUiThread {
                if (!isDestroyed && scanSerial.get() == serial) {
                    nativeSetScanProgress(done, total)
                    if (inRail) libraryRefreshIndicator.showScan(done, total)
                }
            }
        }
    }
    scansRunning.incrementAndGet()
    scanner.execute {
        try {
            val previous = cachedLibraryGames(uri)
            val result = RomLibrary.scan(this, uri, previous, progress,
                shouldContinue = { FrontendLaunch.makeWay(); !isDestroyed && scanSerial.get() == serial })
            if (scanSerial.get() != serial) return@execute
            // A bounded/incomplete SAF scan is not evidence that a ROM
            // was removed: RomLibrary kept every earlier cart. What it
            // found is added (issue #122: a fresh install with a folder
            // over the bounds kept its empty shelf); with nothing new,
            // the shelf stays as it is.
            val partial = result.truncated
            if (refreshArtwork && partial) manualScanPartial.set(true)
            if (partial && (result.count == 0 ||
                    (previous != null && RomLibrary.sameIndex(previous, result.json)))) {
                SlotLog.w(TAG, "Incomplete SAF ROM listing: retaining existing index")
                val gone = romFolderGone(uri)
                runOnUiThread {
                    if (isDestroyed || scanSerial.get() != serial) return@runOnUiThread
                    if (gone) { showRomFolderGone(uri); return@runOnUiThread }
                    if (shown) {
                        libraryRefreshIndicator.hide()
                        nativeSetShelfStatus(shelfNone)
                    }
                    if (!quiet) SlotToast.makeText(this,
                        "ROM folder too big: some games skipped.",
                        Toast.LENGTH_LONG).show()
                }
                return@execute
            }
            // RomM's labels for games this scan found (bug: lost when the
            // games came by a scan rather than an add).
            giveRommLabels(result.json)
            if (previous != null && RomLibrary.sameIndex(previous, result.json)) {
                // Persist metadata-only migrations even without a shelf rebuild.
                if (previous != result.json) storeCachedLibrary(uri, result.json)
                SlotLog.i(TAG, "ROM library unchanged: " + result.count +
                    " carts; no renderer rebuild")
                if (refreshArtwork) requestArtworkRefresh()
                runOnUiThread {
                    if (!isDestroyed && scanSerial.get() == serial && shown) {
                        libraryRefreshIndicator.hide()
                        nativeSetShelfStatus(if (result.count == 0) shelfEmpty else shelfNone)
                        if (!quiet && !refreshArtwork) TaskPill.confirm("LIBRARY UP TO DATE")
                    }
                }
                return@execute
            }
            // Process artwork metadata before handing a changed index
            // to the UI. No game/ROM bytes or state files are touched.
            val prepared = result.json
            runOnUiThread {
                if (isDestroyed || scanSerial.get() != serial) return@runOnUiThread
                pendingLibraryIndex = PendingLibraryIndex(
                    uri, result.json, prepared, serial, quiet, partial = partial, refreshArtwork = refreshArtwork)
                publishPendingLibraryIfIdle()
            }
        } catch (_: java.util.concurrent.CancellationException) {
            SlotLog.i(TAG, "ROM scan superseded")
        } catch (error: OutOfMemoryError) {
            // Last resort (issue #122's bigger bound): the scan's copies
            // are dropped with its frames; the shelf stays as it was
            // rather than slot. closing (RomM did, 2026-11-19).
            SlotLog.e(TAG, "ROM scan ran out of memory; previous shelf retained", error)
            runOnUiThread {
                if (isDestroyed || scanSerial.get() != serial) return@runOnUiThread
                if (shown) {
                    libraryRefreshIndicator.hide()
                    nativeSetShelfStatus(if (shelfCarts == 0) shelfReadError else shelfNone)
                }
                SlotToast.makeText(this, "ROM folder too big to read.",
                    Toast.LENGTH_LONG).show()
            }
        } catch (error: Exception) {
            SlotLog.e(TAG, "SAF ROM scan failed; previous cache retained", error)
            val gone = romFolderGone(uri)
            runOnUiThread {
                if (isDestroyed || scanSerial.get() != serial) return@runOnUiThread
                if (gone) showRomFolderGone(uri)
                else if (shown) {
                    libraryRefreshIndicator.hide()
                    nativeSetShelfStatus(shelfReadError)
                }
            }
        } finally {
            // After the result above reached the UI thread.
            runOnUiThread {
                if (scansRunning.decrementAndGet() == 0 && !isDestroyed) {
                    addAfterScan?.let { addAfterScan = null; addDownloadedGames(it) }
                    frontendLooked()
                }
            }
        }
    }
}

/** The ROM folder was deleted: its storage is here (not a card taken
 *  out, nor Android's access taken back) but the folder isn't. Off the
 *  UI thread. Unsure answers are false: the carts stay. */
internal fun MainActivity.romFolderGone(tree: Uri): Boolean = try {
    if (tree.authority != "com.android.externalstorage.documents") false
    else {
        val doc = android.provider.DocumentsContract.getTreeDocumentId(tree)
        val volume = doc.substringBefore(':', "")
        val mounted = volume == "primary" ||
            getSystemService(android.os.storage.StorageManager::class.java).storageVolumes.any {
                it.uuid.equals(volume, ignoreCase = true) && it.state == android.os.Environment.MEDIA_MOUNTED
            }
        mounted && try {
            contentResolver.query(android.provider.DocumentsContract.buildDocumentUriUsingTree(tree, doc),
                arrayOf(android.provider.DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)
                ?.use { !it.moveToFirst() } ?: false
        } catch (_: java.io.FileNotFoundException) { true
        } catch (error: IllegalArgumentException) {
            // ExternalStorageProvider: "Missing file for primary:Roms".
            (error.message ?: "").contains("Missing", ignoreCase = true) ||
                error.cause is java.io.FileNotFoundException
        }
    }
} catch (_: SecurityException) { false } catch (_: Exception) { false }

/** The deleted ROM folder's carts go; saves, states, labels, favourites
 *  and settings stay for when the games come back (Siham 2026-11-16). */
internal fun MainActivity.showRomFolderGone(tree: Uri) {
    SlotLog.w(TAG, "ROM folder no longer exists: the shelf empties")
    libraryRefreshIndicator.hide()
    if (!resumed || !nativeCanRefreshLibrary()) {
        // At boot or with a game on: once the shelf is free, while the
        // same folder is still the chosen one.
        uiHandler.postDelayed({
            val saved = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)
            if (!isDestroyed && saved == tree.toString()) showRomFolderGone(tree)
        }, 1_000L)
        return
    }
    if (nativeSetLibrary("[]") >= 0) shelfCarts = 0
    nativeSetShelfStatus(shelfFolderGone)
    scanner.execute { try { storeCachedLibrary(tree, "[]") } catch (_: Exception) {} }
}

/** Carts took the region of their dump: a quiet scan (headers reused)
 *  hands the shelf their new home_region. */
internal fun MainActivity.rescanForRegions() {
    val saved = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null) ?: return
    val uri = Uri.parse(saved)
    if (contentResolver.persistedUriPermissions.any { it.uri == uri && it.isReadPermission }) {
        scanFolder(uri, quiet = true, shown = false)
    }
}

/** Games came from RomM: the shelf learns them once the page is left,
 *  quietly (no scan bar, no toast: RomM said how many it saved). */
internal fun MainActivity.refreshLibraryAfterDownloads() {
    val saved = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null) ?: return
    val uri = Uri.parse(saved)
    if (contentResolver.persistedUriPermissions.any { it.uri == uri && it.isReadPermission }) {
        scanFolder(uri, quiet = true, shown = true)
    }
}

/** Whether the library has a game of this system and file name. */
internal fun MainActivity.hasGame(platform: String, file: String): Boolean {
    val root = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)?.let(Uri::parse) ?: return false
    val index = pendingLibraryIndex?.takeIf { it.root == root }?.json ?: cachedLibraryGames(root) ?: return false
    return RomLibrary.indexEntries(index).any { it.platform == platform && it.filename.equals(file, ignoreCase = true) }
}

/** Games RomM saved: only they are read and added to their shelves,
 *  the rest of the index stays as it is (no folder rescan). A scan on
 *  its way knows more than the saved index: then the folder is read
 *  again, as before, and so it is whenever the files can't be read. */
internal fun MainActivity.addDownloadedGames(files: List<RomLibrary.SavedFile>) {
    val saved = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null) ?: return
    val root = Uri.parse(saved)
    if (contentResolver.persistedUriPermissions.none { it.uri == root && it.isReadPermission }) return
    for (file in files) {
        val label = file.label ?: continue
        try { rommLabels[RomLibrary.indexUri(root, file.uri).toString()] = label to file.labelPlatform }
        catch (_: Exception) { /* The label search finds it instead. */ }
    }
    if (scansRunning.get() > 0) {
        // The list names every game of the batch: the latest is enough.
        addAfterScan = files
        return
    }
    // Games arrive one by one (RommPage): the shelf not shown yet is the
    // base of the next, rather than a scan of the whole folder each time.
    val waiting = pendingLibraryIndex?.takeIf { it.root == root }?.json
    // An add never cancels the one before it (only a folder scan does):
    // with games arriving faster than an add took, each cancelled the
    // last and none reached the shelf before the end (2.4.1-beta8 log).
    val serial = scanSerial.get()
    scanner.execute {
        if (scanSerial.get() != serial) return@execute
        val previous = waiting ?: cachedLibraryGames(root)
        val json = try {
            previous?.let { RomLibrary.withSavedFiles(this, root, it, files) }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Downloaded games not read; scanning the folder", error)
            null
        }
        if (previous == null || json == null) {
            runOnUiThread {
                if (!isDestroyed && scanSerial.get() == serial) scanFolder(root, quiet = true, shown = true)
            }
            return@execute
        }
        // The shelf waiting to be shown is replaced by this one: shown even unchanged.
        if (waiting == null && RomLibrary.sameIndex(previous, json)) return@execute
        giveRommLabels(json)
        val prepared = json
        SlotLog.i(TAG, "RomM: ${files.size} game(s) added without a folder scan")
        runOnUiThread {
            if (isDestroyed || scanSerial.get() != serial) return@runOnUiThread
            pendingLibraryIndex = PendingLibraryIndex(root, json, prepared, serial, quiet = true, silent = true)
            publishPendingLibraryIfIdle()
        }
    }
}

/** L2 + R2 held on a cart (Siham 2026-11-10): its ROM file goes, its
 *  saves and save states stay. The shelf already took it off. */
internal fun MainActivity.deleteRequestedGames() {
    while (true) {
        val uri = nativePollDeleteRequest() ?: return
        scanner.execute { deleteGame(uri) }
    }
}

internal fun MainActivity.deleteGame(uri: String) {
    val ok = try {
        DocumentsContract.deleteDocument(contentResolver, Uri.parse(uri))
    } catch (error: Exception) {
        SlotLog.w(TAG, "Couldn't delete a ROM", error)
        false
    }
    if (ok) {
        // The cached index forgets it too: no rescan.
        val root = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)?.let(Uri::parse)
        if (root != null) try {
            val games = cachedLibraryGames(root)?.let { JSONArray(it) }
            if (games != null) {
                val kept = JSONArray()
                for (i in 0 until games.length()) {
                    val game = games.optJSONObject(i) ?: continue
                    if (game.optString("uri") != uri) kept.put(game)
                }
                storeCachedLibrary(root, kept.toString())
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "ROM cache not updated after a delete", error)
        }
    }
    runOnUiThread {
        if (isDestroyed) return@runOnUiThread
        nativeGameDeleted(uri, ok)
        if (ok) {
            shelfCarts = (shelfCarts - 1).coerceAtLeast(0)
            SlotToast.makeText(this, "Game deleted. Saves kept.", Toast.LENGTH_SHORT).show()
        } else {
            // Read-only folder (chosen before 2.3) or the file is gone:
            // the shelf is read again, the cart comes back if it's there.
            SlotToast.makeText(this, "Can't delete. Choose ROM folder again.",
                Toast.LENGTH_LONG).show()
            refreshLibraryAfterDownloads()
        }
    }
}

/** Splore's favourites not yet in the ROM folder are saved there, then
 *  put on the shelf without a folder scan (as RomM's downloads are). */
internal fun MainActivity.syncPico8Favourites() {
    pico8Worker.execute {
        val saved = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ROM_ROOT, null)
            ?: return@execute
        val root = Uri.parse(saved)
        val grant = contentResolver.persistedUriPermissions.firstOrNull { it.uri == root }
        val readable = grant?.isReadPermission == true
        val writable = grant?.isWritePermission == true
        SlotLog.i(TAG, "PICO-8 favourites: ROM folder read=$readable write=$writable")
        val files = try {
            if (!readable || !writable) {
                val pending = Pico8Favourites.pendingCount(this)
                if (pending > 0) {
                    SlotLog.w(TAG, "PICO-8 favourites: $pending pending; ROM folder lacks write access")
                    if (pico8ReadOnlyWarned != saved) {
                        pico8ReadOnlyWarned = saved
                        runOnUiThread {
                            if (!isDestroyed) SlotToast.makeText(this,
                                "ROM folder is read-only. Choose ROM Folder again to import Splore favourites.",
                                Toast.LENGTH_LONG).show()
                        }
                    }
                }
                return@execute
            }
            pico8ReadOnlyWarned = null
            // Splore's carts play on the player's own PICO-8.
            Pico8Favourites.sync(this, root) { name -> nativePlayOnPico8(name) }
        } catch (error: Exception) {
            SlotLog.w(TAG, "PICO-8 favourites not saved", error)
            emptyList()
        }
        if (files.isNotEmpty()) runOnUiThread {
            if (!isDestroyed && getSharedPreferences(PREFS, Context.MODE_PRIVATE)
                    .getString(ROM_ROOT, null) == saved) addDownloadedGames(files)
        }
    }
}
