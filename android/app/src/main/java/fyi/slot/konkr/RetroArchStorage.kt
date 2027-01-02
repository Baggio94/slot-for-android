package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.os.SystemClock
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.util.Log
import java.io.File
import java.io.FileNotFoundException
import java.util.Locale

/**
 * RetroArch shared saves for "Sort Saves/States Into Folders By Core Name".
 * Operates only on user-approved READ+WRITE SAF tree roots, on a worker thread.
 * No direct /storage/emulated/0 or /Android/data paths are assumed.
 *
 * Layout: <chosen saves root>/mGBA/Game Name.srm, /gpSP/ or /Gambatte/
 *         <chosen states root>/mGBA/Game Name.state.auto (or gpSP).
 *
 * Never silently overwrite an external compressed state. Before replacing
 * existing saves, retain a separate untouched copy in SlotBackup/ as rollback.
 */
internal object RetroArchStorage {
    internal const val TAG = "Slot"
    internal const val MAX_SAVE = 2 * 1024 * 1024
    /** The real PICO-8 core's folder name (fake-08 is RetroArch's). */
    internal const val REAL_PICO8 = "PICO-8"
    class SaveConflict(message: String) : IllegalStateException(message)
    internal const val MAX_STATE = 65 * 1024 * 1024
    private val STATE_FILE = Regex(""".*\.state(\d{0,3}|\.auto)(\.png)?(\.before-slot)?""")
    /** The biggest file slot. reads back in RetroArch's folders. A manual
     *  state is a state too: a Nintendo 64 one passes the saves' 2 MB. */
    internal fun limitOf(name: String) = if (STATE_FILE.matches(name)) MAX_STATE else MAX_SAVE

    /** A save as the game wrote it. RetroArch's SaveRAM Compression packs a
     *  .srm or .rtc without changing its name: given to the core as it is,
     *  the game found no save and started a new one over it (issue #116).
     *  Throws on one that cannot be opened: it is then neither played nor
     *  written over. */
    internal fun unpackedSave(stored: ByteArray, limit: Int = MAX_SAVE): ByteArray {
        if (!RetroArchCompression.isRzip(stored)) return stored
        return RetroArchCompression.decode(stored).also {
            require(it.size <= limit) { "Compressed save exceeds safety limit" }
        }
    }

    /** The same for one of slot.'s own files, where a compressed save came
     *  with the slot. folder: unpacked in place, with its date (the newest
     *  save of two cores is the one carried over). The core would write over
     *  one that cannot be opened: it is kept beside. What it did, if any. */
    internal fun unpackOwn(file: File): String? {
        if (!RetroArchCompression.isRzip(file)) return null
        val stored = file.readBytes()
        return try {
            val at = file.lastModified()
            stage(file, unpackedSave(stored))
            file.setLastModified(at)
            "RetroArch's compressed save unpacked: ${file.parentFile?.name}/${file.name}"
        } catch (error: Exception) {
            RommSaves.setAside(File(file.path + ".before-slot"), stored)
            "Compressed save unreadable (${error.message}), kept beside: ${file.parentFile?.name}/${file.name}"
        }
    }

    /** What a write meets in the folder under its own name: a save out of
     *  its compression, a state as it is. One that cannot be opened stays
     *  there: the write stops. */
    internal fun heldInFolder(name: String, old: ByteArray, isState: Boolean): ByteArray = try {
        if (isState || STATE_FILE.matches(name)) old else unpackedSave(old)
    } catch (error: Exception) {
        throw java.io.IOException("$name in the folder is compressed and cannot be opened: left as it is", error)
    }
    /** RetroArch's per-core folder names: mGBA and gpSP for GBA, mGBA and
     *  Gambatte for GB/GBC, then the NES, SNES and Mega Drive pairs. */
    internal val CORES = Systems.CORE_FOLDERS
    /** Slot's private file prefix for a core: its libretro key (mgba, gpsp,
     *  gambatte, genesis_plus_gx...), as the native side writes it. */
    internal fun coreLower(core: String) = Systems.keyForFolder(core)

    data class Target(
        val romUri: String,
        val stem: String,
        val core: String,
        val saveLocal: File,
        val rtcLocal: File,
        val stateDefaultLocal: File,
        val manualExportPrefix: File,
        val stateImportLocal: File,
        val stateExportLocal: File,
        val savesTree: Uri?,
        val statesTree: Uri?,
        val isGba: Boolean,
        val romIdentity: String,
        val shareGbaSaves: Boolean = false,
        /** The folder of the in-game save: the core's own, except PokeDaisy,
         *  whose save is mGBA's (the same emulator). States stay the core's. */
        val saveCore: String = Systems.saveFolder(core)
    ) {
        /** The in-game save's name: <rom>.srm, .eeprom (Handy) or .eep (PokeMini). */
        val saveName: String get() = "$stem.${Systems.saveExtension(saveCore)}"
        /** The files the core keeps beside the save (Neo Geo), by name. */
        val companions: List<Pair<String, File>> get() = Systems.saveCompanions(saveCore).map { ext ->
            "$stem.$ext" to File(saveLocal.parentFile, "$stem.$ext")
        }
    }

    fun target(context: Context, rawUri: String, core: String, savesTree: Uri?, statesTree: Uri?,
               scannedFileName: String? = null,
               shareGbaSaves: Boolean = false): Target {
        require(core in CORES)
        // ROM discovery (or restored shelf cache) already queried the SAF
        // display name. Reuse only that exact URI's name; older caches and
        // direct launches still query ContentResolver as a safe fallback.
        val name = scannedFileName?.takeIf { candidate ->
            candidate.substringAfterLast('.', "").lowercase(Locale.ROOT) in Systems.ROM_EXTENSIONS
        } ?: queryRomName(context, Uri.parse(rawUri))
        // A PICO-8 NAME.p8.png is the game NAME, as on the shelf.
        val stem = Systems.titleOf(name)
            .trim().take(200)
        require(stem.isNotEmpty() && stem !in setOf(".", "..") &&
            stem.none { it == '/' || it == '\\' || it.code < 32 })
        return target(context, rawUri, core, savesTree, statesTree, stem,
            name.endsWith(".gba", ignoreCase = true), shareGbaSaves)
    }

    /** The same, its name already known: no ROM looked at. */
    fun target(context: Context, rawUri: String, core: String, savesTree: Uri?, statesTree: Uri?,
               stem: String, isGba: Boolean, shareGbaSaves: Boolean): Target {
        val digest = GameKeys.digest(rawUri)
        val prefix = File(context.filesDir, "Saves").apply { mkdirs() }
        // The save's folder: the core's, or the one its save is shared from.
        val saveCore = Systems.saveFolder(core, shareGbaSaves)
        val coreFolder = File(prefix, saveCore).apply { mkdirs() }
        val defaultStates = File(File(context.filesDir, "States"), core).apply { mkdirs() }
        val coreLower = coreLower(core)
        // RetroArch has no core for the real PICO-8: nothing to share with
        // its folders, and its 33 MB state took 3 s to copy at each eject,
        // which a quick relaunch waited for (Siham, 3.2.1-beta5).
        val retroArch = core != REAL_PICO8
        return Target(rawUri, stem, core,
            File(coreFolder, "$stem.${Systems.saveExtension(saveCore)}"),
            File(coreFolder, "$stem.rtc"),
            File(defaultStates, "$stem.state.auto"),
            File(File(prefix, "ManualExports").apply { mkdirs() }, "$digest.$coreLower"),
            File(prefix, "$digest.$coreLower.retroarch-import.state.auto"),
            File(prefix, "$digest.$coreLower.retroarch-export.state.auto"),
            savesTree.takeIf { retroArch }, statesTree.takeIf { retroArch },
            isGba, digest, shareGbaSaves, saveCore)
    }

    /** The choice only exists on an actual mGBA<->gpSP switch with
     * Share Saves enabled and an existing auto-state for the destination
     * core. A same-core launch must never show this dialog.
     */
    internal fun shouldOfferCoreResume(
        sharing: Boolean, previousCore: String?, incomingCore: String,
        hasDestinationState: Boolean
    ): Boolean = sharing && hasDestinationState &&
        previousCore in setOf("mGBA", "gpSP") && previousCore != incomingCore &&
        incomingCore in setOf("mGBA", "gpSP")

    /** Only auto-states count; manual Polaroids do not implicitly resume. */
    fun hasCoreAutoState(context: Context, target: Target): Boolean {
        val lower = coreLower(target.core)
        val local = File(context.filesDir,
            "Saves/${target.romIdentity}.$lower.state")
        if ((local.isFile && local.length() > 0) ||
            (target.stateImportLocal.isFile && target.stateImportLocal.length() > 0) ||
            (target.stateDefaultLocal.isFile && target.stateDefaultLocal.length() > 0)) {
            return true
        }
        val index = File(context.filesDir,
            "Saves/${target.romIdentity}.$lower.state-generation.active")
        if (index.isFile) {
            val key = index.readText()
            if (key.startsWith("${target.romIdentity}.$lower.gen-") &&
                key.matches(Regex("[a-zA-Z0-9.-]{1,180}")) &&
                File(context.filesDir, "Saves/$key.state").isFile) return true
        }
        return target.statesTree?.let { root ->
            readNamed(context, root, target.core,
                target.stem + ".state.auto", MAX_STATE) != null
        } ?: false
    }

    /** User explicitly selected the destination core's existing auto-state.
     * Re-stage it from RetroArch, even when the normal automatic importer was
     * deferred to protect that old state while offering the choice.
     * Never delete the source or another emulator core's state.
     */
    fun importExplicitExistingState(context: Context, target: Target) {
        val bytes = if (target.statesTree != null) {
            readNamed(context, target.statesTree, target.core,
                target.stem + ".state.auto", MAX_STATE)
        } else {
            target.stateDefaultLocal.takeIf { it.isFile }?.readBytes()
        }
        if (bytes != null) {
            require(bytes.isNotEmpty() && bytes.size <= MAX_STATE) { "Existing state is invalid" }
            stage(target.stateImportLocal, RetroArchCompression.decode(bytes))
        }
    }

    /** Where a game whose save the folder kept is noted until it next
     *  starts: its core's folder name and save name, under the app's files. */
    internal fun folderSaveMark(files: File, core: String, stem: String): File =
        File(files, "FolderSaves/$core/$stem.once")

    internal fun markFolderSave(files: File, core: String, stem: String) {
        val mark = folderSaveMark(files, core, stem)
        mark.parentFile?.mkdirs()
        mark.writeBytes(byteArrayOf(1))
    }

    /** A game whose save the folder kept starts from that save, not from
     *  slot.'s older save state: the same one-shot guard as a session that
     *  saved in-game but ejected without a state (game.rs). True if so. */
    internal fun applyFolderSaveMark(files: File, core: String, stem: String,
                                     romIdentity: String, stateCore: String = core): Boolean {
        val mark = folderSaveMark(files, core, stem)
        if (!mark.isFile) return false
        stage(File(files, "Saves/$romIdentity.${coreLower(stateCore)}.state-stale.once"),
            byteArrayOf(1))
        mark.delete()
        return true
    }

    /** The kept folder save came with RetroArch's own auto-state, played to
     *  the same point: that state resumes, and only slot.'s older states stay
     *  aside (WonderSwan, 2026-11-28: a cold start otherwise, then each app
     *  copied the other's fresh state). True if the guard was lifted. */
    internal fun keepFolderState(files: File, romIdentity: String, stateCore: String): Boolean =
        File(files, "Saves/$romIdentity.${coreLower(stateCore)}.state-stale.once").delete()

    /** The folder's save was changed outside slot. while slot. has its own
     *  place to resume from: the player chooses (issue #116). */
    class FolderSaveChanged : IllegalStateException("The save folder has a different save")

    enum class FolderSaveChoice { USE_FOLDER, RESUME }

    internal enum class FolderSaveAction { NONE, ASK, KEEP_SLOT_SAVE }

    /** What slot. last read from or wrote to the folder for one file, in
     *  that folder: a file that differs was changed outside slot. */
    /** What slot. last left in the folder, by where it is there: a save
     *  that moved to RetroArch's subfolder (FinalBurn Neo, 3.2) starts
     *  without a print, never as one the player deleted. */
    internal fun syncPrint(files: File, core: String, name: String): File =
        File(files, "FolderSync/$core/" + (saveSubfolder(core, name)?.let { "$it/" } ?: "") + "$name.seen")

    internal fun digestOf(bytes: ByteArray): String = ManualStateLinks.hash(bytes)

    /** [taken]: slot. wrote these bytes there, or plays on from them. */
    internal fun rememberSynced(files: File, tree: String, core: String, name: String,
                                bytes: ByteArray, digest: String? = null, taken: Boolean = false) {
        try {
            val print = digest ?: digestOf(bytes)
            // Seen again as slot. left it: still slot.'s.
            val still = taken || isTaken(files, tree, core, name, print)
            stage(syncPrint(files, core, name), "$tree\n$print${if (still) "\n$TAKEN" else ""}".toByteArray())
        } catch (error: Exception) {
            SlotLog.w(TAG, "Folder sync print not kept for $core/$name", error)
        }
    }

    internal fun lastSynced(files: File, tree: String, core: String, name: String): String? = try {
        val lines = syncPrint(files, core, name).takeIf { it.isFile }?.readLines()
        if (lines != null && lines.size >= 2 && lines[0] == tree) lines[1].trim() else null
    } catch (_: Exception) {
        null
    }

    private const val TAKEN = "taken"

    private fun isTaken(files: File, tree: String, core: String, name: String, digest: String): Boolean = try {
        syncPrint(files, core, name).takeIf { it.isFile }?.readLines() == listOf(tree, digest, TAKEN)
    } catch (_: Exception) {
        false
    }

    /** Whether what a write is about to replace in the folder is kept beside
     *  it as .before-slot: only what slot. never had. Its own files and the
     *  saves it plays on from left a useless copy each (#187). A save state
     *  from elsewhere is one it never had: the core may refuse it. */
    internal fun keepsBeforeSlot(files: File, tree: String, core: String, name: String, old: ByteArray): Boolean =
        !isTaken(files, tree, core, name, digestOf(old))

    /** The folder's save is the one the game starts with: a shared GBA save
     *  may come from the other core, or be set aside for its size. */
    internal fun playsOnFrom(local: File, folderSave: ByteArray): Boolean =
        local.isFile && local.readBytes().contentEquals(folderSave)

    /** Did the folder's .state.auto change outside slot.? Without a print
     *  (before 2.4.2), slot.'s own export says whether it is slot.'s. */
    internal fun stateChangedOutside(folderState: ByteArray?, last: String?,
                                     matchesSlotExport: Boolean?, digest: String? = null): Boolean = when {
        folderState == null -> false
        last != null -> (digest ?: digestOf(folderState)) != last
        else -> matchesSlotExport != true
    }

    /** Issue #116: a save put in the folder (pasted, or played in RetroArch
     *  without its auto-state) while slot. would resume its own state.
     *  NONE: as before. ASK: the player chooses. KEEP_SLOT_SAVE: the folder
     *  still has what slot. last synced, so slot.'s own save is the newer one
     *  (an export that failed, after a Link trade for example). */
    internal fun folderSaveAction(
        folder: ByteArray?, own: ByteArray?, last: String?, resumable: Boolean,
        stateOutside: Boolean, shared: Boolean = false, journal: ByteArray? = null,
        digest: String? = null
    ): FolderSaveAction {
        if (folder == null) return FolderSaveAction.NONE
        if (last != null) {
            if ((digest ?: digestOf(folder)) == last) {
                // Share Core Saves mirrors leave a core's private copy behind
                // on purpose: never prefer it there.
                return if (!shared && own != null && !own.contentEquals(folder))
                    FolderSaveAction.KEEP_SLOT_SAVE else FolderSaveAction.NONE
            }
        } else if (own != null && (own.contentEquals(folder) || (shared && sameGbaRam(own, folder)))) {
            return FolderSaveAction.NONE
        } else if (shared && journal != null && sameGbaRam(folder, journal)) {
            return FolderSaveAction.NONE
        }
        return if (resumable && !stateOutside) FolderSaveAction.ASK else FolderSaveAction.NONE
    }

    /** This game's own saves, and the other cores' it may start from. */
    private fun unpackOwnSaves(files: File, target: Target) {
        val others = Systems.CORE_FOLDERS.map {
            File(files, "Saves/$it/${target.stem}.${Systems.saveExtension(it)}")
        }
        for (file in listOf(target.saveLocal, target.rtcLocal) + target.companions.map { it.second } + others) {
            unpackOwn(file)?.let { SlotLog.i(TAG, it) }
        }
    }

    /** An N64 game's Transfer Pak changed slot.'s save since this game was
     *  played (transfer_pak.rs): no state to resume, but a save of slot.'s
     *  the folder's must not replace unasked. */
    internal fun savedByTransferPak(stale: File): Boolean = try {
        stale.isFile && stale.readText() == "transfer-pak"
    } catch (_: java.io.IOException) { false }

    /** A state slot. would resume at this launch. */
    /** slot. would resume this game from its own state: a save deleted
     *  alone would come back from it (beta38). */
    internal fun hasOwnState(context: Context, target: Target): Boolean =
        hasResumePoint(context, target) { null }

    internal fun hasResumePoint(context: Context, target: Target, folderState: () -> ByteArray?): Boolean {
        val saves = File(context.filesDir, "Saves")
        val lower = coreLower(target.core)
        val id = target.romIdentity
        if (File(saves, "$id.$lower.skip-resume.once").isFile ||
            File(saves, "$id.$lower.state-stale.once").isFile) return false
        if (target.statesTree == null && target.stateDefaultLocal.isFile) return true
        val generation = File(saves, "$id.$lower.state-generation.active")
            .takeIf(File::isFile)?.readText()?.trim()
            ?.takeIf { it.startsWith("$id.$lower.gen-") && it.matches(Regex("[a-zA-Z0-9.-]{1,180}")) }
        return File(saves, "$id.$lower.state").isFile ||
            (generation != null && File(saves, "$generation.state").isFile) ||
            (target.core == "mGBA" && File(saves, "$id.state").isFile) ||
            folderState() != null
    }

    // -----------------------------------------------------------------
    // Saves and states deleted outside slot. (SaveDeletes, 2.5)

    fun importBeforeLaunch(context: Context, target: Target,
                           folderChoice: FolderSaveChoice? = null) {
        val started = SystemClock.elapsedRealtime()
        val files = context.filesDir
        unpackOwnSaves(files, target)
        applyPendingDeletes(context, target)
        val folderKept = applyFolderSaveMark(files, target.saveCore, target.stem, target.romIdentity,
            target.core)
        if (folderKept) {
            SlotLog.i(TAG, "Folder save kept for ${target.core}/${target.stem}: starting from it")
        }
        val coreLower = coreLower(target.core)
        val guardRoot = File(files, "Saves")
        val saveName = target.saveName
        val stateName = target.stem + ".state.auto"
        val saveTree = target.savesTree?.toString()
        val stateTree = target.statesTree?.toString()
        // The folder's auto-state, read at most once and only when needed:
        // to decide the save below, and to import it at the end. Never when
        // slot. sets it aside anyway.
        val stateRead = lazy {
            target.statesTree?.let { root -> readNamed(context, root, target.core, stateName, MAX_STATE) }
        }
        val stateDigest = lazy { stateRead.value?.let(::digestOf) }
        val statePrint = stateTree?.let { lastSynced(files, it, target.core, stateName) }
        val stateOutside = lazy {
            val folderState = stateRead.value
            stateChangedOutside(folderState, statePrint,
                matchesSlotExport = if (folderState == null || statePrint != null) null else try {
                    activeExport(context, target).takeIf(File::isFile)?.readBytes()
                        ?.let(RetroArchCompression::decode)?.contentEquals(RetroArchCompression.decode(folderState))
                } catch (_: Exception) {
                    false
                }, digest = if (statePrint != null) stateDigest.value else null)
        }
        if (folderKept && stateTree != null && stateOutside.value &&
            keepFolderState(files, target.romIdentity, target.core)) {
            SlotLog.i(TAG, "Folder state for ${target.core}/${target.stem} is RetroArch's: resuming it with its save")
        }
        // The original implementation enumerated the entire save/state
        // directory SIX times per game launch. Large ROM collections with
        // Syncthing conflict files make SAF queries very expensive.
        // For Android's own ExternalStorageProvider, document IDs are
        // hierarchical. Use the user-granted tree to open the exact document
        // directly, without listing its siblings. Other providers retain the
        // existing safe directory-enumeration fallback.
        val shared = target.isGba && target.shareGbaSaves
        val folderSave = target.savesTree?.let { root ->
            readNamed(context, root, target.saveCore, saveName, MAX_SAVE)
        }
        val saveDigest = lazy { folderSave?.let(::digestOf) }
        val ownPrivate = target.saveLocal.takeIf { it.isFile }?.readBytes()
        // One line per launch: what the RetroArch folders gave (beta37).
        // Nothing is read for it: only what the launch read anyway.
        fun folderNote(state: String) = SlotLog.i(TAG, "RetroArch folders for ${target.core}/${target.stem}: " +
            "save " + (if (saveTree == null) "no folder" else folderSave?.let { "${it.size} bytes" } ?: "absent") +
            "; state " + (if (stateTree == null) "no folder" else state))
        fun stateSeen() = if (!stateRead.isInitialized()) "not needed" else
            stateRead.value?.let { "${it.size} bytes" } ?: "absent"
        val action = if (folderKept || saveTree == null) FolderSaveAction.NONE else {
            val savePrint = lastSynced(files, saveTree, target.saveCore, saveName)
            val journal = if (shared) sharedFiles(context, target).first.takeIf { it.isFile }?.readBytes()
                else null
            // Whether the folder's save changed outside slot. needs no state:
            // the state is read only when it did.
            val changed = folderSaveAction(folderSave, ownPrivate, savePrint,
                resumable = true, stateOutside = false, shared = shared, journal = journal,
                digest = if (savePrint != null) saveDigest.value else null)
            if (changed != FolderSaveAction.ASK) changed else folderSaveAction(
                folderSave, ownPrivate, savePrint,
                hasResumePoint(context, target) { stateRead.value } ||
                    savedByTransferPak(File(guardRoot, "${target.romIdentity}.$coreLower.state-stale.once")),
                stateOutside.value,
                shared, journal, digest = if (savePrint != null) saveDigest.value else null)
        }
        var keepSlotSave = false
        when (action) {
            FolderSaveAction.ASK -> when (folderChoice) {
                null -> throw FolderSaveChanged()
                FolderSaveChoice.USE_FOLDER -> {
                    // slot.'s place to resume from is kept, not resumed: a new
                    // state generation starts from the folder's save, and its
                    // older states stay where they are (game.rs).
                    ownPrivate?.let {
                        val stamp = System.currentTimeMillis()
                        stage(File(guardRoot, "FolderBackups/${target.saveCore}/${target.stem}.$stamp.${Systems.saveExtension(target.saveCore)}"), it)
                    }
                    stage(File(guardRoot, "${target.romIdentity}.$coreLower.state-stale.once"),
                        byteArrayOf(1))
                    SlotLog.i(TAG, "Folder save chosen for ${target.core}/${target.stem}; slot.'s resume point set aside")
                }
                FolderSaveChoice.RESUME -> {
                    // The folder's save stays beside slot.'s, under a dated name.
                    val stamp = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT)
                        .format(java.util.Date())
                    writeSaf(context, target.savesTree!!, target.saveCore, "$saveName.folder-$stamp",
                        folderSave!!, isState = false, createOnly = true, backup = false)
                    rememberSynced(files, saveTree!!, target.saveCore, saveName, folderSave, saveDigest.value,
                        taken = true)
                    keepSlotSave = true
                    SlotLog.i(TAG, "Resuming slot.'s ${target.core}/${target.stem}; folder save kept as .folder-$stamp")
                }
            }
            FolderSaveAction.KEEP_SLOT_SAVE -> {
                keepSlotSave = true
                SlotLog.i(TAG, "Folder unchanged since slot.'s last sync; its newer save goes back to it: " +
                    "${target.core}/${target.stem}")
                try {
                    writeSaf(context, target.savesTree!!, target.saveCore, saveName, ownPrivate!!,
                        isState = false)
                } catch (error: Exception) {
                    SlotLog.w(TAG, "slot.'s save not sent back to the folder yet", error)
                }
            }
            FolderSaveAction.NONE -> {}
        }
        if (shared) {
            importSharedGba(context, target, ownFolder = if (keepSlotSave) null else folderSave)
        } else if (!keepSlotSave) {
            folderSave?.let { stage(target.saveLocal, it) }
        }
        if (folderSave != null && saveTree != null && action != FolderSaveAction.KEEP_SLOT_SAVE) {
            rememberSynced(files, saveTree, target.saveCore, saveName, folderSave, saveDigest.value,
                taken = playsOnFrom(target.saveLocal, folderSave))
        }
        target.savesTree?.let { root ->
            fun taken(name: String, bytes: ByteArray) =
                rememberSynced(files, root.toString(), target.saveCore, name, bytes, taken = true)
            readNamed(context, root, target.saveCore, target.stem + ".rtc", 4096)
                ?.let { bytes ->
                    require(bytes.isNotEmpty()) { "Empty RetroArch RTC" }
                    stage(target.rtcLocal, bytes)
                    taken(target.stem + ".rtc", bytes)
                }
            // The Neo Geo's other saves, as RetroArch left them.
            for ((name, local) in target.companions) {
                readNamed(context, root, target.saveCore, name, MAX_SAVE)
                    ?.takeIf { it.isNotEmpty() }?.let { stage(local, it); taken(name, it) }
            }
        }
        // RetroArch's manual slots, whatever happens to its auto-state: read
        // beside the launch, not before it (beta17.1: four 33 MB PICO-8
        // states held Splore back 4 s), then made Polaroids natively.
        val manualAt = SystemClock.elapsedRealtime()
        Thread({
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_LOWEST)
            try {
                synchronized(manualLock) { importManualStates(context, target) }
                (context as? MainActivity)?.nativeAdoptManualStates()
            } catch (error: Exception) {
                SlotLog.w(TAG, "RetroArch manual states not brought into the Polaroids", error)
            }
            SlotLog.i(TAG, "RetroArch manual states (beside the launch): " +
                "${SystemClock.elapsedRealtime() - manualAt}ms")
        }, "slot-ra-manual").start()
        SlotLog.i(TAG, "RetroArch saves/RTC: ${manualAt - started}ms")
        // When Share Saves chooses cartridge SRAM over an older same-core
        // Save State, preserve the original imported RetroArch state byte for
        // byte. Rust will resume/write only a fresh generation and the export
        // guard will keep the original external auto-state unchanged.
        // Do not even restage an existing private import during this launch.
        val skipped = File(guardRoot,
            "${target.romIdentity}.$coreLower.skip-resume.once").isFile ||
            // Saved in-game, then ejected without a state: the auto-state is older.
            File(guardRoot, "${target.romIdentity}.$coreLower.state-stale.once").isFile
        val stateProtected = File(guardRoot,
            "${target.romIdentity}.$coreLower.state-export-protected").isFile
        // A state put in the folder since slot. last saw it, whatever its date
        // (a copy keeps the original's): RetroArch played on, or the player
        // pasted one (issue #116). Dates only before slot. kept a print.
        val folderStateNewer = !skipped && stateProtected &&
            (if (statePrint != null) stateOutside.value else retroArchAutoIsNewer(context, target))
        if (skipped || (stateProtected && !folderStateNewer)) {
            // What slot. saw of the folder's state stays what it saw.
            stateRead.takeIf { it.isInitialized() }?.value?.let { seen ->
                if (stateTree != null) rememberSynced(files, stateTree, target.core, stateName, seen, stateDigest.value)
            }
            SlotLog.i(TAG, "Deferred stale RetroArch state import; SRAM / existing states preserved")
            folderNote(stateSeen() + ", set aside")
            return
        }
        if (stateProtected) {
            // RetroArch played this game after slot.'s protected state: its
            // auto-state is the newest progress, so resume and sync it again.
            // slot.'s own state stays in its private generation.
            check(File(guardRoot, "${target.romIdentity}.$coreLower.state-export-protected").delete()) {
                "Cannot lift the RetroArch auto-state guard"
            }
            SlotLog.i(TAG, "RetroArch auto-state is newer than the protected one; syncing it again")
        }
        val savesAt = SystemClock.elapsedRealtime()
        // The folder's state is still the one slot. wrote there itself, from
        // the engine's own state: resuming that one needs no decode (a real
        // PICO-8's is 33 MB, about a second to decompress, 3.2.1).
        var ownUnchanged = false
        val incoming = if (target.statesTree != null) {
            stateRead.value?.also { seen ->
                rememberSynced(files, stateTree!!, target.core, stateName, seen, stateDigest.value)
            }?.takeUnless { seen ->
                ownFolderExportUnchanged(readFolderExportMark(target), stateTree!!, seen,
                    ownState(context, target)?.let(::stamp), stateDigest.value).also { ownUnchanged = it }
            }
        } else if (target.stateDefaultLocal.isFile && !ownExportUnchanged(context, target)) {
            target.stateDefaultLocal.readBytes()
        } else null
        val readAt = SystemClock.elapsedRealtime()
        if (incoming != null) {
            try {
                // Rust validates RASTATE before passing the memory to libretro.
                stage(target.stateImportLocal, RetroArchCompression.decode(incoming))
            } catch (error: Exception) {
                SlotLog.w(TAG, "RetroArch state not importable; private fallback preserved", error)
                target.stateImportLocal.delete()
            }
            folderNote(if (target.statesTree == null) "slot.'s own" else stateSeen() +
                (if (target.stateImportLocal.isFile) ", ready" else ", unreadable"))
        } else {
            target.stateImportLocal.delete()
            folderNote(stateSeen() + if (ownUnchanged) ", slot.'s own unchanged" else "")
        }
        val doneAt = SystemClock.elapsedRealtime()
        SlotLog.i(TAG, "RetroArch SAF import breakdown: saves=${savesAt - started}ms, " +
            "state read=${readAt - savesAt}ms, state decode/stage=${doneAt - readAt}ms, " +
            "total=${doneAt - started}ms")
    }

    /** Returns human-readable export errors; no silent data loss. */
    fun exportAfterSave(context: Context, target: Target): List<String> {
        val failures = mutableListOf<String>()
        if (target.isGba && target.shareGbaSaves) {
            try {
                exportSharedGba(context, target)
            } catch (e: Exception) {
                SlotLog.e(TAG, "Shared GBA SRAM sync deferred; originals preserved", e)
                failures.add("Shared GBA save sync deferred: " + (e.message ?: "check existing saves"))
            }
        } else if (target.savesTree != null && target.saveLocal.isFile) {
            try {
                val data = target.saveLocal.readBytes()
                if (data.isNotEmpty() && data.size <= MAX_SAVE) {
                    writeSaf(context, target.savesTree, target.saveCore,
                        target.saveName, data, isState = false)
                }
            } catch (e: Exception) {
                SlotLog.e(TAG, "RetroArch SRAM export failed for ${target.core}/${target.stem}", e)
                failures.add("Save sync failed (${target.core}): " + (e.message ?: "access denied"))
            }
        }
        if (target.savesTree != null && target.rtcLocal.isFile) {
            try {
                val data = target.rtcLocal.readBytes()
                require(data.size in 1..4096) { "Invalid RTC size" }
                writeSaf(context, target.savesTree, target.saveCore,
                    target.stem + ".rtc", data, isState = false)
            } catch (e: Exception) {
                SlotLog.e(TAG, "RetroArch RTC export failed for ${target.core}/${target.stem}", e)
                failures.add("RTC sync failed (${target.core}): " + (e.message ?: "access denied"))
            }
        }
        if (target.savesTree != null) for ((name, local) in target.companions) {
            if (!local.isFile) continue
            try {
                val data = local.readBytes()
                if (data.isNotEmpty() && data.size <= MAX_SAVE) {
                    writeSaf(context, target.savesTree, target.saveCore, name, data, isState = false)
                }
            } catch (e: Exception) {
                SlotLog.e(TAG, "RetroArch $name export failed for ${target.core}", e)
                failures.add("Save sync failed (${target.core}): " + (e.message ?: "access denied"))
            }
        }
        // A core switch that chose shared SRAM intentionally did NOT
        // consume the previous core-specific auto-state. Its successor is
        // written to a separate private generation by Rust. Before that
        // successor first replaces RetroArch's .state.auto, the old one is
        // kept in Saves/RetroArchBackups (F-Zero regression); from then on the
        // two sync as usual, like RetroArch itself.
        val lower = coreLower(target.core)
        val guard = File(context.filesDir,
            "Saves/${target.romIdentity}.$lower.state-export-protected")
        val guarded = guard.isFile
        val export = activeExport(context, target)
        if (export.isFile) {
            try {
                if (guarded) backUpAutoState(context, target)
                val stored = export.readBytes()
                val bytes = RetroArchCompression.decode(stored)
                require(bytes.size in 16..MAX_STATE && bytes.startsWithRASTATE()) {
                    "Invalid RASTATE export"
                }
                // Keep the exact #RZIPv1# format used by this KONKR RetroArch.
                val compressed = RetroArchCompression.forRetroArch(stored)
                if (target.statesTree != null) {
                    folderExportMark(target).delete()
                    writeSaf(context, target.statesTree, target.core,
                        target.stem + ".state.auto", compressed, isState = true)
                    markFolderExport(context, target, target.statesTree.toString(), compressed)
                } else {
                    // Private defaults use the same per-core RZIP layout as RetroArch.
                    stage(target.stateDefaultLocal, compressed)
                    check(target.stateDefaultLocal.readBytes().contentEquals(compressed)) {
                        "Default state verification failed"
                    }
                    markOwnExport(target)
                }
                if (guarded && !guard.delete()) SlotLog.w(TAG, "RetroArch auto-state guard not lifted yet")
            } catch (e: Exception) {
                SlotLog.e(TAG, "RetroArch state export failed for ${target.core}/${target.stem}", e)
                failures.add("State sync skipped (${target.core}): " + (e.message ?: "unsupported format"))
            }
        }
        return failures
    }

    // Sync States with RomM (3.0): the game's resume state, as RetroArch
    // keeps it (RASTATE, compressed in its #RZIPv1# chunks on disk).

    /** The resume state this launch would use, uncompressed: the one the
     *  launch staged from the folder or slot.'s own copy, else slot.'s
     *  latest export. Null when the game has none. */
    internal fun currentAutoState(context: Context, target: Target): ByteArray? =
        listOf(target.stateImportLocal, activeExport(context, target))
            .firstOrNull { it.isFile && it.length() > 0 }?.readBytes()?.let { stored ->
                try { RetroArchCompression.decode(stored) } catch (error: Exception) {
                    SlotLog.w(TAG, "Resume state of ${target.core}/${target.stem} unreadable", error)
                    null
                }
            }

    /** slot.'s latest export of the resume state (RASTATE), and the picture
     *  of the game the engine keeps beside it (<export>.png). */
    internal fun autoStateExport(context: Context, target: Target): File = activeExport(context, target)

    /** A core switch set the game's older states aside: an incoming state
     *  would be ignored at this launch. */
    internal fun autoStateProtected(context: Context, target: Target): Boolean =
        File(context.filesDir, "Saves/${target.romIdentity}.${coreLower(target.core)}.state-export-protected").isFile

    /** The one-shot mark that the save is newer than the resume state. */
    internal fun staleStateMark(context: Context, target: Target): File =
        File(context.filesDir, "Saves/${target.romIdentity}.${coreLower(target.core)}.state-stale.once")

    /** A resume state from RomM becomes the game's: where the launch reads
     *  it now, and where the next launch will (the RetroArch folder, with
     *  what slot. synced there, else slot.'s own copy), so a crash before
     *  the next state never brings the older one back. */
    internal fun adoptAutoState(context: Context, target: Target, raw: ByteArray) {
        require(raw.size in 16..MAX_STATE && raw.startsWithRASTATE()) { "Invalid RomM state" }
        val compressed = RetroArchCompression.encode(raw)
        val name = target.stem + ".state.auto"
        if (target.statesTree != null) {
            writeSaf(context, target.statesTree, target.core, name, compressed, isState = true)
            rememberSynced(context.filesDir, target.statesTree.toString(), target.core, name, compressed)
        } else {
            stage(target.stateDefaultLocal, compressed)
            ownExportMark(target).delete()
        }
        stage(target.stateImportLocal, raw)
    }

    /** Beside slot.'s own copy of the resume state, what it was when slot.
     *  wrote it from the engine's state (a dot file: never in the slot.
     *  folder). Unchanged since, the next launch needn't decode it: the
     *  engine resumes its own identical state. */
    internal fun ownExportMark(target: Target): File =
        File(target.stateDefaultLocal.parentFile, "." + target.stateDefaultLocal.name + ".slot-export")

    internal fun stamp(file: File): String = "${file.length()}:${file.lastModified()}"

    internal fun markOwnExport(target: Target) {
        try { ownExportMark(target).writeText(stamp(target.stateDefaultLocal)) }
        catch (error: Exception) { SlotLog.w(TAG, "Own export mark not written", error) }
    }

    /** slot.'s own copy is still the one slot. wrote, and the engine's own
     *  state it came from is there to resume. */
    internal fun ownExportUnchanged(context: Context, target: Target): Boolean {
        val mark = ownExportMark(target)
        if (!mark.isFile || !target.stateDefaultLocal.isFile) return false
        if (mark.readText() != stamp(target.stateDefaultLocal)) return false
        return ownState(context, target) != null
    }

    /** What slot. last wrote as the game's .state.auto in the RetroArch
     *  folder: that folder, the file's digest and the engine's own state it
     *  came from (size and date), beside slot.'s own copy (a dot file:
     *  never in the slot. folder). */
    internal fun folderExportMark(target: Target): File =
        folderExportMark(target.stateDefaultLocal)

    private fun folderExportMark(own: File): File = File(own.parentFile, "." + own.name + ".slot-folder-export")

    /** The folder that got this auto-state after slot.'s [own] copy was
     *  written, which is older then; null when slot.'s own is the last. */
    internal fun lastExportedTo(own: File): String? = try {
        folderExportMark(own).takeIf { it.isFile && it.lastModified() > own.lastModified() }
            ?.readLines()?.firstOrNull()?.takeIf(String::isNotBlank)
    } catch (_: Exception) {
        null
    }

    internal fun markFolderExport(context: Context, target: Target, tree: String, written: ByteArray) {
        val own = ownState(context, target) ?: return
        try { stage(folderExportMark(target), "$tree\n${digestOf(written)}\n${stamp(own)}".toByteArray()) }
        catch (error: Exception) { SlotLog.w(TAG, "Folder export mark not written", error) }
    }

    internal fun readFolderExportMark(target: Target): String? = try {
        folderExportMark(target).takeIf(File::isFile)?.readText()
    } catch (_: Exception) {
        null
    }

    /** The folder's state is the one slot. wrote there (same folder, same
     *  bytes) and the engine's own state it came from is still there, as it
     *  was (`ownStamp`: its size and date now, null when there is none). */
    internal fun ownFolderExportUnchanged(mark: String?, tree: String, folderState: ByteArray,
                                          ownStamp: String?, digest: String? = null): Boolean {
        if (ownStamp == null || mark == null) return false
        val lines = mark.lines()
        return lines.size >= 3 && lines[0] == tree && lines[1].trim() == (digest ?: digestOf(folderState)) &&
            lines[2].trim() == ownStamp
    }

    /** The engine's own state for this game and core (its active generation). */
    internal fun ownState(context: Context, target: Target): File? {
        val lower = coreLower(target.core)
        val index = File(context.filesDir, "Saves/${target.romIdentity}.$lower.state-generation.active")
        val key = index.takeIf { it.isFile }?.readText()?.trim()
            ?.takeIf { it.startsWith("${target.romIdentity}.$lower.gen-") && it.matches(Regex("[a-zA-Z0-9.-]{1,180}")) }
        val own = File(context.filesDir, "Saves/${key ?: "${target.romIdentity}.$lower"}.state")
        return own.takeIf { it.isFile && it.length() > 0 }
    }

    /** The state slot. last wrote for RetroArch: its protected generation's
     *  export after a core switch, else the plain one. */
    internal fun activeExport(context: Context, target: Target): File {
        val lower = coreLower(target.core)
        val saves = File(context.filesDir, "Saves")
        val key = File(saves, "${target.romIdentity}.$lower.state-generation.active")
            .takeIf(File::isFile)?.readText()
            ?.takeIf { it.startsWith("${target.romIdentity}.$lower.gen-") &&
                it.matches(Regex("[a-zA-Z0-9.-]{1,180}")) }
        return key?.let { File(saves, "$it.retroarch-export.state.auto") } ?: target.stateExportLocal
    }

    /** Keep RetroArch's current .state.auto in Saves/RetroArchBackups before
     *  slot. writes over the auto-state a core switch set aside. */
    internal fun backUpAutoState(context: Context, target: Target) {
        val name = target.stem + ".state.auto"
        val old = stateDir(context, target).read(name) ?: return
        val lower = coreLower(target.core)
        stage(File(context.filesDir, "Saves/RetroArchBackups/" +
            "${target.romIdentity}.$lower.${System.currentTimeMillis()}.state.auto"), old)
    }

    /** True when RetroArch saved this game's .state.auto after slot.'s
     *  protected state, i.e. the player went on in RetroArch since. */
    internal fun retroArchAutoIsNewer(context: Context, target: Target): Boolean = try {
        val lower = coreLower(target.core)
        val saves = File(context.filesDir, "Saves")
        val auto = target.stem + ".state.auto"
        val retroArch = stateDir(context, target).seen(listOf(auto))[auto]
        val export = activeExport(context, target)
        val own = File(saves, export.name.removeSuffix(".retroarch-export.state.auto") + ".state")
        retroArch != null && retroArch.modified > 0 &&
            (export == target.stateExportLocal || !own.isFile || retroArch.modified > own.lastModified())
    } catch (error: Exception) {
        SlotLog.w(TAG, "Cannot compare RetroArch and slot. auto-states", error)
        false
    }

    internal enum class SharedGbaSource { NONE, OWN, OTHER, CONFLICT }

    /** One core's RetroArch states folder: the user's SAF tree, or slot.'s
     *  private default when no RetroArch folder was chosen. */
    internal interface StateDir {
        /** The slot files present, by name, with their time and size. */
        fun list(): Map<String, ManualStateLinks.Seen>
        /** Only these files, by name: no listing of the whole folder where
         *  the provider lets slot. open them directly. */
        fun seen(names: Collection<String>): Map<String, ManualStateLinks.Seen> =
            list().filterKeys { it in names }
        fun read(name: String): ByteArray?
        fun write(name: String, bytes: ByteArray)
        fun delete(name: String)
    }

    // Cache only the cost of a provider listing, never the presence, absence,
    // timestamp, or content of a state. Every launch checks RetroArch again.
    internal val slowManualLists = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
    internal const val MANUAL_LIST_BUDGET_MS = 100L

    internal class SafStateDir(val context: Context, val root: Uri, val core: String) : StateDir {
        internal var found: Map<String, Uri> = emptyMap()
        override fun list(): Map<String, ManualStateLinks.Seen> {
            val folder = coreFolder(context, root, core, create = false) ?: return emptyMap()
            return listFolder(folder)
        }
        internal fun listFolder(folder: Uri): Map<String, ManualStateLinks.Seen> {
            val uri = DocumentsContract.buildChildDocumentsUriUsingTree(root,
                DocumentsContract.getDocumentId(folder))
            val columns = arrayOf(
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_LAST_MODIFIED,
                DocumentsContract.Document.COLUMN_SIZE
            )
            val seen = mutableMapOf<String, ManualStateLinks.Seen>()
            val uris = mutableMapOf<String, Uri>()
            context.contentResolver.query(uri, columns, null, null, null)?.use { c ->
                while (c.moveToNext()) {
                    val id = c.getString(0) ?: continue
                    val name = c.getString(1) ?: continue
                    seen[name] = ManualStateLinks.Seen(
                        if (c.isNull(2)) 0L else c.getLong(2),
                        if (c.isNull(3)) -1L else c.getLong(3))
                    uris[name] = DocumentsContract.buildDocumentUriUsingTree(root, id)
                }
            } ?: error("Cannot enumerate selected RetroArch folder")
            found = uris
            return seen
        }
        override fun seen(names: Collection<String>): Map<String, ManualStateLinks.Seen> {
            // A core's RetroArch states folder holds every game's states:
            // listing it on each launch made games slow to start once it
            // grew. ExternalStorageProvider opens each slot directly.
            val direct = names.map { it to directDocument(root, core, it) }
            if (direct.any { it.second == null }) return list().filterKeys { it in names }
            if (direct.isEmpty()) return emptyMap()
            val key = "${root}|${core}"
            // One fresh child query can replace ten absent-file queries, and
            // also gives us the PNG document IDs for new manual Polaroids.
            // Large or slow folders retain the beta8 direct-probe path.
            if (names.size >= 4 && key !in slowManualLists) {
                val started = SystemClock.elapsedRealtime()
                try {
                    val child = requireNotNull(direct.first().second)
                    val parent = DocumentsContract.getDocumentId(child).substringBeforeLast('/')
                    val all = listFolder(DocumentsContract.buildDocumentUriUsingTree(root, parent))
                    val elapsed = SystemClock.elapsedRealtime() - started
                    if (elapsed > MANUAL_LIST_BUDGET_MS) slowManualLists.add(key)
                    // A case-folding storage volume may resolve a differently
                    // cased document ID. Let the original exact provider path
                    // decide rather than treating that state as absent.
                    val ambiguousCase = names.any { name ->
                        name !in all && all.keys.any { it.equals(name, ignoreCase = true) }
                    }
                    if (!ambiguousCase) {
                        SlotLog.i(TAG, "RetroArch manual probe: grouped ${all.size} entries in ${elapsed}ms")
                        return all.filterKeys { it in names }
                    }
                } catch (error: Exception) {
                    // A provider which cannot list this parent reliably still
                    // gets all ten original probes. No absent-state cache.
                    slowManualLists.add(key)
                    SlotLog.i(TAG, "RetroArch manual probe: direct fallback (${error.javaClass.simpleName})")
                }
                found = emptyMap()
            }
            val directAt = SystemClock.elapsedRealtime()
            val columns = arrayOf(
                DocumentsContract.Document.COLUMN_LAST_MODIFIED,
                DocumentsContract.Document.COLUMN_SIZE
            )
            val seen = mutableMapOf<String, ManualStateLinks.Seen>()
            val uris = found.toMutableMap()
            for ((name, uri) in direct) {
                val doc = uri ?: continue
                try {
                    context.contentResolver.query(doc, columns, null, null, null)?.use { c ->
                        if (c.moveToFirst()) {
                            seen[name] = ManualStateLinks.Seen(
                                if (c.isNull(0)) 0L else c.getLong(0),
                                if (c.isNull(1)) -1L else c.getLong(1))
                            uris[name] = doc
                        }
                    }
                } catch (error: IllegalArgumentException) {
                    if (!isMissingDirectDocument(error, DocumentsContract.getDocumentId(doc))) {
                        return list().filterKeys { it in names }
                    }
                } catch (_: FileNotFoundException) {
                    // An empty manual slot.
                }
            }
            found = uris
            SlotLog.i(TAG, "RetroArch manual probe: direct ${names.size} names in ${SystemClock.elapsedRealtime() - directAt}ms")
            return seen
        }
        override fun read(name: String): ByteArray? = found[name]
            ?.let { RetroArchStorage.read(context, it, MAX_STATE) }
            ?: readNamed(context, root, core, name, MAX_STATE)
        override fun write(name: String, bytes: ByteArray) =
            RetroArchStorage.writeSaf(context, root, core, name, bytes, isState = false, backup = false)
        override fun delete(name: String) {
            val uri = found[name] ?: find(context, root, core, name) ?: return
            check(DocumentsContract.deleteDocument(context.contentResolver, uri)) {
                "Cannot delete RetroArch $name"
            }
        }
    }

    internal class LocalStateDir(val dir: File) : StateDir {
        override fun list(): Map<String, ManualStateLinks.Seen> =
            (dir.listFiles() ?: emptyArray()).filter(File::isFile)
                .associate { it.name to ManualStateLinks.Seen(it.lastModified(), it.length()) }
        override fun read(name: String): ByteArray? =
            File(dir, name).takeIf(File::isFile)?.readBytes()
        override fun write(name: String, bytes: ByteArray) = stage(File(dir, name), bytes)
        override fun delete(name: String) {
            val file = File(dir, name)
            check(!file.exists() || file.delete()) { "Cannot delete $file" }
        }
    }

    /** Bring every manual state RetroArch wrote since the last sync into the
     *  Polaroids. A state RetroArch deleted leaves its Polaroid alone. */
    /** One manual-state import at a time (a quick relaunch). */
    internal val manualLock = Any()

    internal fun queryRomName(context: Context, uri: Uri): String {
        copiedName(uri.toString())?.let { return it }
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME),
            null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val n = cursor.getString(0)
                if (!n.isNullOrBlank()) return n
            }
        }
        error("Cannot read ROM filename from Android document provider")
    }

    /** The name of a file slot. copied for a frontend (FrontendFile): no
     *  provider to ask, its address ends with it. Null for any other game. */
    internal fun copiedName(address: String): String? =
        address.takeIf { it.startsWith("file:///") }?.substringAfterLast('/')
            ?.let { java.net.URLDecoder.decode(it.replace("+", "%2B"), "UTF-8") }?.takeIf { it.isNotBlank() }

    internal fun ByteArray.startsWithRASTATE(): Boolean =
        size >= 8 && copyOfRange(0, 7).contentEquals("RASTATE".toByteArray()) && this[7] == 1.toByte()

    internal fun children(context: Context, root: Uri, parent: String): List<Pair<String, Uri>> {
        val uri = DocumentsContract.buildChildDocumentsUriUsingTree(root, parent)
        val names = mutableListOf<Pair<String, Uri>>()
        val columns = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME
        )
        context.contentResolver.query(uri, columns, null, null, null)?.use { c ->
            val idCol = c.getColumnIndexOrThrow(columns[0])
            val nameCol = c.getColumnIndexOrThrow(columns[1])
            while (c.moveToNext()) {
                val id = c.getString(idCol) ?: continue
                val name = c.getString(nameCol) ?: continue
                names.add(name to DocumentsContract.buildDocumentUriUsingTree(root, id))
            }
        } ?: error("Cannot enumerate selected RetroArch folder")
        return names
    }

    internal fun coreFolder(context: Context, root: Uri, core: String, create: Boolean,
                           name: String? = null): Uri? {
        val folder = coreFolder(context, root, core, create) ?: return null
        val sub = name?.let { saveSubfolder(core, it) } ?: return folder
        val id = DocumentsContract.getDocumentId(folder)
        children(context, root, id).firstOrNull { it.first == sub }?.second?.let { return it }
        if (!create) return null
        return DocumentsContract.createDocument(context.contentResolver, folder,
            DocumentsContract.Document.MIME_TYPE_DIR, sub)
            ?: error("Cannot create RetroArch folder: $core/$sub")
    }

    internal fun coreFolder(context: Context, root: Uri, core: String, create: Boolean): Uri? {
        val rootId = DocumentsContract.getTreeDocumentId(root)
        val existing = children(context, root, rootId).firstOrNull { it.first == core }?.second
        if (existing != null) return existing
        if (!create) return null
        // ACTION_OPEN_DOCUMENT_TREE returns a tree URI without a /document/
        // segment. createDocument() requires a document URI, even when that
        // document is the selected tree root. Supplying `root` directly causes
        // ExternalStorageProvider to reject creation with "Invalid URI".
        val rootDocument = DocumentsContract.buildDocumentUriUsingTree(root, rootId)
        return DocumentsContract.createDocument(context.contentResolver, rootDocument,
            DocumentsContract.Document.MIME_TYPE_DIR, core)
            ?: error("Cannot create RetroArch core folder: $core")
    }

    /**
     * The AOSP external-storage document provider uses stable hierarchical IDs
     * such as "primary:RetroArch/states/mGBA/Game.state.auto". A tree grant
     * covers its descendants; we do not infer a file-system path or bypass SAF.
     * Never use this optimisation for downloads/cloud/third-party providers,
     * whose document identifiers need not be hierarchical.
     */
    internal fun directDocumentId(treeId: String, core: String, name: String): String? {
        if (core !in CORES) return null
        if (name.isEmpty() || name == "." || name == ".." ||
            name.any { it == '/' || it == '\\' || it.code < 32 }) return null
        val volume = treeId.substringBefore(':', "")
        if (volume != "primary" && !volume.matches(Regex("[0-9a-fA-F]{4}-[0-9a-fA-F]{4}"))) {
            return null
        }
        if (treeId.any { it == '\\' || it.code < 32 } ||
            treeId.split('/').any { it == "." || it == ".." }) return null
        return "$treeId/$core/" + (saveSubfolder(core, name)?.let { "$it/" } ?: "") + name
    }

    /** The folder below the core's that holds `name` in RetroArch's saves
     *  (FinalBurn Neo's fbneo/); never a state's. */
    internal fun saveSubfolder(core: String, name: String): String? =
        Systems.saveSubfolder(core)?.takeIf { !name.contains(".state") }

    /** Whether a directly addressed document exists; null when the
     *  provider does not say, and the caller lists the folder instead. */
    internal fun directExists(context: Context, uri: Uri): Boolean? = try {
        context.contentResolver.query(uri,
            arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)
            ?.use { if (it.moveToFirst()) true else null }
    } catch (error: IllegalArgumentException) {
        if (isMissingDirectDocument(error, DocumentsContract.getDocumentId(uri))) false else null
    } catch (_: FileNotFoundException) {
        false
    }

    internal fun directDocument(root: Uri, core: String, name: String): Uri? {
        if (root.authority != "com.android.externalstorage.documents") return null
        val treeId = try {
            DocumentsContract.getTreeDocumentId(root)
        } catch (_: IllegalArgumentException) {
            return null
        }
        val childId = directDocumentId(treeId, core, name) ?: return null
        // Only the selected SAF tree, not a raw filesystem path, is accessed.
        return DocumentsContract.buildDocumentUriUsingTree(root, childId)
    }

    /**
     * ExternalStorageProvider can wrap a *missing* child file in an
     * IllegalArgumentException during its tree ancestry check, rather than
     * throwing FileNotFoundException from openInputStream().
     *
     * Only tolerate the precise "Missing file for <requested document ID>"
     * condition. Permission errors, malformed URIs, provider failures, and
     * missing *other* paths must still surface to the caller.
     */
    internal fun isMissingDirectDocument(error: IllegalArgumentException, requestedId: String): Boolean {
        var current: Throwable? = error
        repeat(8) {
            val issue = current ?: return false
            if (issue is FileNotFoundException) {
                return issue.message?.contains("Missing file for $requestedId") == true
            }
            val message = issue.message.orEmpty()
            if (message.startsWith("Failed to determine if ") &&
                message.contains("java.io.FileNotFoundException: Missing file for $requestedId")) {
                return true
            }
            current = issue.cause
        }
        return false
    }

    /** A file of the folder; a save comes out of RetroArch's compression. */
    internal fun readNamed(context: Context, root: Uri, core: String,
                          name: String, limit: Int): ByteArray? =
        readStored(context, root, core, name, limit)?.let {
            if (STATE_FILE.matches(name)) it else unpackedSave(it, limit)
        }

    private fun readStored(context: Context, root: Uri, core: String,
                           name: String, limit: Int): ByteArray? {
        val direct = directDocument(root, core, name)
        if (direct != null) {
            return try {
                read(context, direct, limit)
            } catch (_: FileNotFoundException) {
                // An absent SRAM, RTC or auto-state is optional.
                null
            } catch (error: IllegalArgumentException) {
                val requestedId = DocumentsContract.getDocumentId(direct)
                if (!isMissingDirectDocument(error, requestedId)) throw error
                // Android's ExternalStorageProvider rejected the missing child
                // during its isChildDocument() check. Continue importing the
                // *other* files, without an expensive fallback directory scan.
                Log.d(TAG, "Optional RetroArch file absent: $core/$name")
                null
            }
        }
        return find(context, root, core, name)?.let { read(context, it, limit) }
    }

    internal fun find(context: Context, root: Uri, core: String, name: String): Uri? {
        val dir = coreFolder(context, root, core, create = false, name = name) ?: return null
        val id = DocumentsContract.getDocumentId(dir)
        return children(context, root, id).firstOrNull { it.first == name }?.second
    }

    internal fun read(context: Context, uri: Uri, limit: Int): ByteArray =
        context.contentResolver.openInputStream(uri)?.use { input ->
            val out = java.io.ByteArrayOutputStream()
            val buffer = ByteArray(65536)
            while (true) {
                val len = input.read(buffer)
                if (len < 0) break
                out.write(buffer, 0, len)
                require(out.size() <= limit) { "RetroArch file exceeds safety limit" }
            }
            out.toByteArray()
        } ?: error("Cannot read RetroArch file")

    internal fun stage(local: File, bytes: ByteArray) {
        // Opening the same game must not rewrite and fsync an unchanged SRAM
        // or automatic state every time. Read+compare is cheap for these
        // bounded files and preserves the exact externally supplied bytes.
        if (local.isFile && local.length() == bytes.size.toLong()) {
            try {
                if (local.readBytes().contentEquals(bytes)) return
            } catch (_: java.io.IOException) {
                // Existing file cannot be read; replace it atomically below.
            }
        }
        // An untouched installation may have only the currently used core's
        // Saves directory. Create the other core's path before the SRAM mirror.
        val parent = requireNotNull(local.parentFile) { "Save has no parent directory" }
        check(parent.isDirectory || parent.mkdirs()) { "Cannot create save directory: $parent" }
        check(parent.isDirectory) { "Save path is not a directory: $parent" }
        val pending = File(local.parentFile, local.name + ".partial")
        try {
            pending.outputStream().use { it.write(bytes); it.fd.sync() }
            check(pending.renameTo(local)) { "Cannot import RetroArch file" }
        } finally {
            pending.delete()
        }
    }

    /** What a folder transfer did, file by file. */
    data class Transfer(val copied: Int, val same: Int, val replaced: Int, val kept: Int, val failed: Int)

    /** One file slot. keeps that a newly chosen folder is to get. */
    class TransferItem(val core: String, val file: File, val state: Boolean, private val from: Uri? = null) {
        val name: String get() = file.name
        /** From the folder used until now when slot.'s copy is older. */
        fun bytes(context: Context): ByteArray = if (from == null) file.readBytes()
            else readNamed(context, from, core, name, MAX_STATE) ?: throw java.io.IOException("$name is gone")
    }

    /** What a transfer would do: files the folder lacks, has the same, or
     *  holds a different copy of (the player chooses which one it keeps). */
    class TransferPlan(val root: Uri, val states: Boolean,
                       val missing: List<TransferItem>, val same: Int,
                       val different: List<TransferItem>)

    internal fun writeSaf(context: Context, root: Uri, core: String,
                         name: String, bytes: ByteArray, isState: Boolean,
                         createOnly: Boolean = false, backup: Boolean = true,
                         backupAs: String? = null) {
        val limit = if (isState) MAX_STATE else limitOf(name)
        val resolver = context.contentResolver
        // ExternalStorageProvider: open the core folder and the files
        // directly instead of listing folders that hold every game's saves
        // (each listing grew with the collection and held up the next launch
        // behind the eject's export). Other providers list as before.
        val directFile = directDocument(root, core, name)
        val directFolder = directFile?.let {
            DocumentsContract.buildDocumentUriUsingTree(root,
                DocumentsContract.getDocumentId(it).substringBeforeLast('/'))
        }
        val folderDirect = directFolder != null && directExists(context, directFolder) == true
        val folder = (if (folderDirect) directFolder else coreFolder(context, root, core, create = true, name = name))
            ?: error("Cannot access RetroArch core folder")
        val dirId = DocumentsContract.getDocumentId(folder)
        fun lookup(child: String): Uri? {
            if (folderDirect) {
                val uri = directDocument(root, core, child)
                if (uri != null) when (directExists(context, uri)) {
                    true -> return uri
                    false -> return null
                    null -> {}
                }
            }
            return children(context, root, dirId).firstOrNull { it.first == child }?.second
        }
        val existing = lookup(name)
        require(!createOnly || existing == null) {
            "Manual RetroArch slot was occupied during sync; preserved"
        }
        // What slot. leaves in the folder is what it saw last (issue #116).
        val printed = !createOnly && (Systems.isSaveName(name) || name.endsWith(".rtc") ||
            name.endsWith(".state.auto"))
        fun left() = rememberSynced(context.filesDir, root.toString(), core, name, bytes, taken = true)
        if (existing != null) {
            val old = read(context, existing, limit)
            val held = heldInFolder(name, old, isState)
            if (held.contentEquals(bytes)) {
                if (printed) left()
                return
            }
            if (isState) {
                // Never overwrite unsupported or damaged RetroArch states,
                // including legacy raw files we cannot validate.
                RetroArchCompression.requireSupportedContainer(old)
            }
            // Never destroy a save slot. never had: it stays beside the new one.
            val backupName = backupAs ?: (name + ".before-slot")
            val kept = backup && (backupAs != null ||
                keepsBeforeSlot(context.filesDir, root.toString(), core, name, held))
            if (kept && lookup(backupName) == null) {
                val backup = DocumentsContract.createDocument(resolver, folder,
                    "application/octet-stream", backupName)
                    ?: error("Cannot back up existing RetroArch file")
                resolver.openOutputStream(backup, "wt")?.use { it.write(old) }
                    ?: error("Cannot write RetroArch backup")
                check(read(context, backup, limit)
                    .contentEquals(old)) {
                    "RetroArch backup verification failed; external state preserved"
                }
            }
            // Best-effort conflict guard: abort if a sync service or RetroArch
            // modified the source while we were preparing the replacement.
            check(read(context, existing, limit)
                .contentEquals(old)) {
                "RetroArch file changed during sync; refusing to overwrite"
            }
        }
        val target = existing ?: DocumentsContract.createDocument(resolver, folder,
            "application/octet-stream", name)
            ?: error("Cannot create RetroArch save")
        if (createOnly) {
            // Some SAF providers silently rename a duplicate filename. Never
            // misreport that as an available RetroArch slot.
            val actual = resolver.query(target, arrayOf(OpenableColumns.DISPLAY_NAME),
                null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) cursor.getString(0) else null
            }
            if (actual != name) {
                DocumentsContract.deleteDocument(resolver, target)
                error("Manual state slot name collision; external file preserved")
            }
        }
        // Android SAF generally has no cross-provider atomic rename guarantee.
        // Write with truncate, and verify contents. If a provider fails
        // mid-write, slot. still has these bytes, and .before-slot the ones
        // it never had.
        resolver.openOutputStream(target, "wt")?.use { it.write(bytes); it.flush() }
            ?: error("Cannot write RetroArch save")
        check(read(context, target, limit).contentEquals(bytes)) {
            "RetroArch sync verification failed; slot.'s own copy is preserved"
        }
        if (printed) left()
    }
}
