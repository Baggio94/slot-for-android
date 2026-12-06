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
    private const val TAG = "SlotKonkr"
    private const val MAX_SAVE = 2 * 1024 * 1024
    /** The real PICO-8 core's folder name (fake-08 is RetroArch's). */
    internal const val REAL_PICO8 = "PICO-8"
    class SaveConflict(message: String) : IllegalStateException(message)
    private const val MAX_STATE = 65 * 1024 * 1024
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
            name.endsWith(".gba", ignoreCase = true), digest, shareGbaSaves, saveCore)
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

    internal fun rememberSynced(files: File, tree: String, core: String, name: String,
                                bytes: ByteArray, digest: String? = null) {
        try {
            stage(syncPrint(files, core, name), "$tree\n${digest ?: digestOf(bytes)}".toByteArray())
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

    /** A state slot. would resume at this launch. */
    /** slot. would resume this game from its own state: a save deleted
     *  alone would come back from it (beta38). */
    internal fun hasOwnState(context: Context, target: Target): Boolean =
        hasResumePoint(context, target) { null }

    private fun hasResumePoint(context: Context, target: Target, folderState: () -> ByteArray?): Boolean {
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

    /** The RetroArch folder answers (not a card that is out). */
    private fun reachable(context: Context, root: Uri): Boolean = try {
        children(context, root, DocumentsContract.getTreeDocumentId(root))
        true
    } catch (_: Exception) {
        false
    }

    private fun existsNamed(context: Context, root: Uri, core: String, name: String): Boolean {
        directDocument(root, core, name)?.let { uri -> directExists(context, uri)?.let { return it } }
        return find(context, root, core, name) != null
    }

    private fun deleteNamed(context: Context, root: Uri, core: String, name: String) {
        val uri = directDocument(root, core, name)?.takeIf { directExists(context, it) == true }
            ?: find(context, root, core, name) ?: return
        check(DocumentsContract.deleteDocument(context.contentResolver, uri)) { "Cannot delete RetroArch $name" }
    }

    /**
     * What slot. synced with the RetroArch folders and is no longer there,
     * while slot. still has its own: the player deleted it there. Only a
     * folder that answers, and a file slot. left there itself (its print).
     */
    internal fun goneFromRetroArch(context: Context, target: Target): Set<SaveDeletes.Kind> {
        val files = context.filesDir
        val out = HashSet<SaveDeletes.Kind>()
        try {
            target.savesTree?.let { root ->
                val name = target.saveName
                val own = target.saveLocal.isFile ||
                    (target.isGba && target.shareGbaSaves && sharedFiles(context, target).first.isFile)
                if (own && lastSynced(files, root.toString(), target.saveCore, name) != null &&
                    reachable(context, root) && !existsNamed(context, root, target.saveCore, name)) {
                    out += SaveDeletes.Kind.SAVE
                }
            }
            target.statesTree?.let { root ->
                val name = target.stem + ".state.auto"
                if (lastSynced(files, root.toString(), target.core, name) != null &&
                    hasResumePoint(context, target) { null } &&
                    reachable(context, root) && !existsNamed(context, root, target.core, name)) {
                    out += SaveDeletes.Kind.STATE
                }
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "RetroArch folders not checked for deletions", error)
            return emptySet()
        }
        return out
    }

    /** A RetroArch file to delete once its folder answers again. */
    private fun pendingMark(files: File, core: String, name: String) = File(files, "SaveDeletes/$core/$name")

    /**
     * DELETE IT: this game's save or auto-state goes from slot.'s own files
     * (each kept in Saves/FolderBackups, on this handheld only) and from
     * the RetroArch folders; a folder that doesn't answer has it deleted
     * at a later launch. The slot. folder follows at its next copy, RomM
     * through RommSaves.deleted.
     */
    internal fun deleteEverywhere(context: Context, target: Target, kinds: Set<SaveDeletes.Kind>,
                                  now: Long = System.currentTimeMillis()) {
        val files = context.filesDir
        val saves = File(files, "Saves")
        val lower = coreLower(target.core)
        val id = target.romIdentity
        fun retire(file: File, core: String = target.core) {
            if (Systems.isSaveName(file.name) || file.name.endsWith(".rtc") ||
                file.name.endsWith(".state") || file.name.endsWith(".state.auto")) {
                SaveDeletes.retire(files, file, core, now)
            } else {
                file.delete()
            }
        }
        val folders = mutableListOf<Triple<Uri?, String, String>>()
        if (SaveDeletes.Kind.SAVE in kinds) {
            retire(target.saveLocal, target.saveCore); retire(target.rtcLocal, target.saveCore)
            val cores = mutableListOf(target.saveCore)
            if (target.isGba && target.shareGbaSaves) {
                val other = otherCore(target.saveCore)
                cores += other
                retire(otherPrivate(context, target), other)
                retire(File(saves, "$other/${target.stem}.rtc"), other)
                val (journal, loaded) = sharedFiles(context, target)
                journal.delete(); loaded.delete(); File(journal.path + ".core").delete()
            }
            folderSaveMark(files, target.saveCore, target.stem).delete()
            File(target.saveLocal.parentFile, target.saveLocal.name + ".romm").delete()
            for (core in cores) {
                folders += Triple(target.savesTree, core, target.stem + "." + Systems.saveExtension(core))
                folders += Triple(target.savesTree, core, target.stem + ".rtc")
            }
            for ((name, local) in target.companions) {
                retire(local, target.saveCore)
                folders += Triple(target.savesTree, target.saveCore, name)
            }
        }
        if (SaveDeletes.Kind.STATE in kinds) {
            val record = File(saves, "$id.$lower.state-generation.active")
            val generation = record.takeIf(File::isFile)?.readText()?.trim()
                ?.takeIf { it.startsWith("$id.$lower.gen-") && it.matches(Regex("[a-zA-Z0-9.-]{1,180}")) }
            generation?.let {
                retire(File(saves, "$it.state"))
                File(saves, "$it.retroarch-export.state.auto").delete()
                File(saves, "$it.retroarch-export.state.auto.png").delete()
            }
            File(target.stateExportLocal.path + ".png").delete()
            retire(File(saves, "$id.$lower.state"))
            if (target.core == "mGBA") retire(File(saves, "$id.state"))
            retire(target.stateDefaultLocal)
            for (file in listOf(target.stateExportLocal, target.stateImportLocal, record,
                    File(saves, "$id.$lower.state-export-protected"),
                    File(saves, "$id.$lower.skip-resume.once"),
                    File(saves, "$id.$lower.state-stale.once"))) file.delete()
            folders += Triple(target.statesTree, target.core, target.stem + ".state.auto")
        }
        for ((root, core, name) in folders) {
            syncPrint(files, core, name).delete()
            if (root == null) continue
            try {
                if (!reachable(context, root)) error("RetroArch folder unavailable")
                deleteNamed(context, root, core, name)
            } catch (error: Exception) {
                SlotLog.w(TAG, "RetroArch $core/$name deleted later", error)
                stage(pendingMark(files, core, name), byteArrayOf(1))
            }
        }
        SlotLog.i(TAG, "Deleted everywhere: ${target.core}/${target.stem} $kinds")
    }

    /**
     * Deletions this handheld still owes its RetroArch folders: one that
     * didn't answer then, or one another handheld made through the slot.
     * folder (SaveDeletes marks). The folder's file goes only if it is still
     * what slot. last left there; a newer one (RetroArch played on) stays.
     */
    private fun applyPendingDeletes(context: Context, target: Target) {
        val files = context.filesDir
        val lower = coreLower(target.core)
        val byId = File(files, "SaveDeletes/id/${target.romIdentity}.$lower")
        if (byId.isFile) {
            stage(pendingMark(files, target.core, target.stem + ".state.auto"), byteArrayOf(1))
            byId.delete()
        }
        for ((root, core, name) in listOf(
                Triple(target.savesTree, target.saveCore, target.saveName),
                Triple(target.savesTree, target.saveCore, target.stem + ".rtc"),
                Triple(target.statesTree, target.core, target.stem + ".state.auto"))) {
            val mark = pendingMark(files, core, name)
            if (!mark.isFile) continue
            if (root == null) { mark.delete(); continue }
            try {
                if (!reachable(context, root)) continue
                val print = lastSynced(files, root.toString(), core, name)
                val bytes = readNamed(context, root, core, name,
                    if (name.endsWith(".state.auto")) MAX_STATE else MAX_SAVE)
                // .rtc has no print: it goes with its .srm.
                val unchanged = bytes != null && (if (name.endsWith(".rtc")) true
                    else print != null && digestOf(bytes) == print)
                if (unchanged) deleteNamed(context, root, core, name)
                syncPrint(files, core, name).delete()
                mark.delete()
                SlotLog.i(TAG, "RetroArch $core/$name: ${if (unchanged) "deleted" else "kept, newer"}")
            } catch (error: Exception) {
                SlotLog.w(TAG, "RetroArch $core/$name deletion waits", error)
            }
        }
    }

    fun importBeforeLaunch(context: Context, target: Target,
                           folderChoice: FolderSaveChoice? = null) {
        val started = SystemClock.elapsedRealtime()
        val files = context.filesDir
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
                        ?.contentEquals(RetroArchCompression.decode(folderState))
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
                hasResumePoint(context, target) { stateRead.value }, stateOutside.value,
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
                    rememberSynced(files, saveTree!!, target.saveCore, saveName, folderSave, saveDigest.value)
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
            rememberSynced(files, saveTree, target.saveCore, saveName, folderSave, saveDigest.value)
        }
        target.savesTree?.let { root ->
            readNamed(context, root, target.saveCore, target.stem + ".rtc", 4096)
                ?.let { bytes ->
                    require(bytes.isNotEmpty()) { "Empty RetroArch RTC" }
                    stage(target.rtcLocal, bytes)
                }
            // The Neo Geo's other saves, as RetroArch left them.
            for ((name, local) in target.companions) {
                readNamed(context, root, target.saveCore, name, MAX_SAVE)
                    ?.takeIf { it.isNotEmpty() }?.let { stage(local, it) }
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
                val bytes = export.readBytes()
                require(bytes.size in 16..MAX_STATE && bytes.startsWithRASTATE()) {
                    "Invalid uncompressed RASTATE export"
                }
                // Keep the exact #RZIPv1# format used by this KONKR RetroArch.
                val compressed = RetroArchCompression.encode(bytes)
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
            .firstOrNull { it.isFile && it.length() > 0 }?.readBytes()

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
    private fun ownExportMark(target: Target): File =
        File(target.stateDefaultLocal.parentFile, "." + target.stateDefaultLocal.name + ".slot-export")

    private fun stamp(file: File): String = "${file.length()}:${file.lastModified()}"

    private fun markOwnExport(target: Target) {
        try { ownExportMark(target).writeText(stamp(target.stateDefaultLocal)) }
        catch (error: Exception) { SlotLog.w(TAG, "Own export mark not written", error) }
    }

    /** slot.'s own copy is still the one slot. wrote, and the engine's own
     *  state it came from is there to resume. */
    private fun ownExportUnchanged(context: Context, target: Target): Boolean {
        val mark = ownExportMark(target)
        if (!mark.isFile || !target.stateDefaultLocal.isFile) return false
        if (mark.readText() != stamp(target.stateDefaultLocal)) return false
        return ownState(context, target) != null
    }

    /** What slot. last wrote as the game's .state.auto in the RetroArch
     *  folder: that folder, the file's digest and the engine's own state it
     *  came from (size and date), beside slot.'s own copy (a dot file:
     *  never in the slot. folder). */
    private fun folderExportMark(target: Target): File =
        File(target.stateDefaultLocal.parentFile, "." + target.stateDefaultLocal.name + ".slot-folder-export")

    private fun markFolderExport(context: Context, target: Target, tree: String, written: ByteArray) {
        val own = ownState(context, target) ?: return
        try { stage(folderExportMark(target), "$tree\n${digestOf(written)}\n${stamp(own)}".toByteArray()) }
        catch (error: Exception) { SlotLog.w(TAG, "Folder export mark not written", error) }
    }

    private fun readFolderExportMark(target: Target): String? = try {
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
    private fun ownState(context: Context, target: Target): File? {
        val lower = coreLower(target.core)
        val index = File(context.filesDir, "Saves/${target.romIdentity}.$lower.state-generation.active")
        val key = index.takeIf { it.isFile }?.readText()?.trim()
            ?.takeIf { it.startsWith("${target.romIdentity}.$lower.gen-") && it.matches(Regex("[a-zA-Z0-9.-]{1,180}")) }
        val own = File(context.filesDir, "Saves/${key ?: "${target.romIdentity}.$lower"}.state")
        return own.takeIf { it.isFile && it.length() > 0 }
    }

    /** The state slot. last wrote for RetroArch: its protected generation's
     *  export after a core switch, else the plain one. */
    private fun activeExport(context: Context, target: Target): File {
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
    private fun backUpAutoState(context: Context, target: Target) {
        val name = target.stem + ".state.auto"
        val old = stateDir(context, target).read(name) ?: return
        val lower = coreLower(target.core)
        stage(File(context.filesDir, "Saves/RetroArchBackups/" +
            "${target.romIdentity}.$lower.${System.currentTimeMillis()}.state.auto"), old)
    }

    /** True when RetroArch saved this game's .state.auto after slot.'s
     *  protected state, i.e. the player went on in RetroArch since. */
    private fun retroArchAutoIsNewer(context: Context, target: Target): Boolean = try {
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

    /** Shared GBA battery RAM only. Save states and RTC remain core-specific.
     *  A new shared journal is recorded ONLY after both RetroArch mirrors were
     *  verified. If existing mGBA/gpSP saves disagree without a reliable
     *  common ancestor, NEVER choose a winner behind the user's back.
     */
    private fun sharedFiles(context: Context, target: Target): Pair<File, File> {
        val root = File(context.filesDir, "Saves/SharedGBA").apply { mkdirs() }
        val snapshot = File(root, target.romIdentity + ".srm")
        val loaded = File(root, target.romIdentity + ".loaded.srm")
        return snapshot to loaded
    }

    private fun otherCore(core: String) = if (core == "mGBA") "gpSP" else "mGBA"

    private fun otherPrivate(context: Context, target: Target) =
        File(context.filesDir, "Saves/${otherCore(target.saveCore)}/${target.stem}.srm")

    private fun validGbaRam(data: ByteArray): Boolean {
        // GBA EEPROM 512B/8KiB, SRAM 32KiB, Flash 64KiB/128KiB.
        // Leave exotic sizes unmirrored until actually validated on both cores.
        return data.size in setOf(512, 8192, 32768, 65536, 131072)
    }

    /**
     * gpSP's pinned libretro core always exports 128 KiB, while mGBA exports
     * the cartridge's actual EEPROM/SRAM/Flash capacity. Treat only erased
     * 0xFF suffixes as equivalent: a non-erased suffix is real save data.
     * This does not compare save histories by timestamps and never chooses
     * between genuinely different prefixes.
     */
    internal fun sameGbaRam(a: ByteArray?, b: ByteArray?): Boolean {
        if (a == null || b == null) return a == null && b == null
        if (a.contentEquals(b)) return true
        if (!validGbaRam(a) || !validGbaRam(b)) return false
        val small = if (a.size < b.size) a else b
        val large = if (a.size < b.size) b else a
        for (i in small.indices) if (small[i] != large[i]) return false
        for (i in small.size until large.size) {
            if (large[i] != 0xff.toByte()) return false
        }
        return true
    }

    /** Only change capacity through erased bytes, never truncate progress. */
    internal fun gbaRamAtSize(save: ByteArray, size: Int): ByteArray? {
        if (!validGbaRam(save) || size !in setOf(512, 8192, 32768, 65536, 131072)) {
            return null
        }
        if (save.size > size && (size until save.size).any { save[it] != 0xff.toByte() }) {
            return null
        }
        if (save.size >= size) return save.copyOf(size)
        return ByteArray(size) { 0xff.toByte() }.also { save.copyInto(it) }
    }

    internal enum class SharedGbaSource { NONE, OWN, OTHER, CONFLICT }

    /** Pure migration decision: never infer recency from SAF timestamp or
     * file size, which Syncthing / document providers frequently rewrite.
     */
    internal fun chooseGbaSource(
        own: ByteArray?, other: ByteArray?, lastPublished: ByteArray?
    ): SharedGbaSource = when {
        own == null && other == null -> SharedGbaSource.NONE
        own == null -> SharedGbaSource.OTHER
        other == null -> SharedGbaSource.OWN
        sameGbaRam(own, other) -> SharedGbaSource.OWN
        lastPublished != null && sameGbaRam(own, lastPublished) -> SharedGbaSource.OTHER
        lastPublished != null && sameGbaRam(other, lastPublished) -> SharedGbaSource.OWN
        else -> SharedGbaSource.CONFLICT
    }




    /** Pure preflight: never truncate non-erased bytes or invent a size.
     * Used before any conflict resolution writes and covered by JVM tests.
     */
    internal fun prepareSharedChoice(selected: ByteArray, sizes: List<Int>): List<ByteArray> {
        require(validGbaRam(selected)) { "Selected GBA SRAM size is not supported" }
        require(sizes.isNotEmpty() && sizes.size <= 2) { "Expected one or two core capacities" }
        return sizes.map { size ->
            gbaRamAtSize(selected, size)
                ?: error("Cannot share cartridge SRAM without losing non-erased data")
        }
    }

    /** User-approved conflict arbitration. All reads, hash/size checks and
     * immutable backups happen BEFORE any SRAM mirror is changed. SAF has no
     * multi-document atomic commit, so on a provider failure best-effort
     * rollback is attempted, with original bytes always retained in the
     * private recovery generation.
     *
     * IMPORTANT: no save state is copied between mGBA and gpSP. Only
     * cartridge battery RAM for this exact ROM identity is considered.
     */
    fun resolveSharedGbaConflict(context: Context, target: Target, chosenCore: String) {
        require(target.isGba && target.shareGbaSaves) { "Sharing disabled" }
        require(chosenCore == "mGBA" || chosenCore == "gpSP") { "Invalid core selection" }
        val root = File(context.filesDir, "Saves/SharedGBA")
        val journal = File(root, "${target.romIdentity}.srm")
        val privateFiles = listOf(
            File(context.filesDir, "Saves/mGBA/${target.stem}.srm"),
            File(context.filesDir, "Saves/gpSP/${target.stem}.srm")
        )
        val cores = listOf("mGBA", "gpSP")
        val oldPrivate = privateFiles.map { it.takeIf(File::isFile)?.readBytes() }
        val oldExternal = cores.map { core ->
            target.savesTree?.let { readNamed(context, it, core, "${target.stem}.srm", MAX_SAVE) }
        }
        val authoritative = cores.indices.map { oldExternal[it] ?: oldPrivate[it] }
        val chosenIndex = cores.indexOf(chosenCore)
        require(authoritative.all { it == null || validGbaRam(it) }) {
            "Unsupported SRAM size; kept both original saves"
        }
        val chosen = authoritative[chosenIndex]
            ?: error("No $chosenCore cartridge save to select")
        // Re-run conflict detection at the exact preflight snapshot.
        val prior = journal.takeIf(File::isFile)?.readBytes()
        require(chooseGbaSource(authoritative[target.saveCore.let(cores::indexOf)],
            authoritative[1 - cores.indexOf(target.saveCore)], prior) == SharedGbaSource.CONFLICT) {
            "Saves changed while selecting; reopen to see updated source"
        }
        val nativeSizes = cores.indices.map { index ->
            oldExternal[index]?.size ?: oldPrivate[index]?.size
                ?: if (cores[index] == "gpSP") 131072 else chosen.size
        }
        val converted = prepareSharedChoice(chosen, nativeSizes)
        val canonical = gbaRamAtSize(chosen, 131072)
            ?: error("Selected SRAM contains data beyond supported capacity")

        val backupDir = File(root, "Conflicts/${target.romIdentity}/" +
            "choice-${System.currentTimeMillis()}-${System.nanoTime()}")
        check(backupDir.mkdirs()) { "Cannot allocate immutable SRAM recovery generation" }
        fun record(name: String, data: ByteArray?) {
            val out = File(backupDir, name + if (data == null) ".absent" else ".before")
            stage(out, data ?: byteArrayOf())
        }
        // Save BOTH providers' originals and the previous shared journal
        // before making any changes, even if a core had no prior save.
        for (i in cores.indices) {
            record("${cores[i]}.private", oldPrivate[i])
            record("${cores[i]}.retroarch", oldExternal[i])
        }
        record("shared.journal", prior)
        stage(File(backupDir, "selected.core"), chosenCore.toByteArray(Charsets.UTF_8))
        stage(File(backupDir, "selected.srm"), chosen)
        stage(File(backupDir, "validated"), "preflight complete".toByteArray())

        val changedExternal = mutableListOf<Int>()
        try {
            val external = target.savesTree
            if (external != null) {
                // A different RetroArch/Syncthing writer wins; stop rather
                // than overwriting a change made since the dialog opened.
                for (i in cores.indices) {
                    val observed = readNamed(context, external, cores[i],
                        "${target.stem}.srm", MAX_SAVE)
                    check(sameOptionalBytes(observed, oldExternal[i])) {
                        "RetroArch/${cores[i]} SRAM changed during selection"
                    }
                }
                for (i in cores.indices) {
                    // Even a failed provider write may have truncated the
                    // document before throwing. Track it for rollback.
                    changedExternal.add(i)
                    writeSaf(context, external, cores[i],
                        "${target.stem}.srm", converted[i], isState = false)
                }
            }
            // External writes verified. Now commit private files, including
            // absent destinations; each original already has a backup.
            for (i in cores.indices) stage(privateFiles[i], converted[i])
            stage(journal, canonical)
            stage(File(journal.path + ".core"), chosenCore.toByteArray())
            File(journal.path + ".loaded.srm").delete()
            val conflict = File(journal.path + ".conflict")
            if (conflict.isFile && !conflict.delete()) {
                error("Could not clear SRAM conflict after recovery backup")
            }
            // BOTH cores' old automatic states may point to the discarded
            // timeline. Keep every old byte; launch new SRAM generations.
            for (core in (cores + target.core).distinct()) {
                val lower = coreLower(core)
                stage(File(context.filesDir,
                    "Saves/${target.romIdentity}.$lower.skip-resume.once"), byteArrayOf(1))
            }
            stage(File(backupDir, "committed"), "validated".toByteArray())
        } catch (e: Exception) {
            // A partial SAF write can be rolled back only when no external
            // writer changed the value in between. Otherwise retain the
            // immutable recovery generation for explicit repair.
            val external = target.savesTree
            if (external != null) for (i in changedExternal.asReversed()) {
                try {
                    val latest = readNamed(context, external, cores[i],
                        "${target.stem}.srm", MAX_SAVE)
                    if (sameOptionalBytes(latest, converted[i])) {
                        if (oldExternal[i] != null) {
                            writeSaf(context, external, cores[i],
                                "${target.stem}.srm", oldExternal[i]!!, isState = false)
                        } else {
                            // Revert a newly created file only if nobody
                            // else modified it after our attempted export.
                            val folder = coreFolder(context, external, cores[i], false)
                            if (folder != null) {
                                val id = DocumentsContract.getDocumentId(folder)
                                val created = children(context, external, id)
                                    .firstOrNull { it.first == "${target.stem}.srm" }?.second
                                if (created != null) check(DocumentsContract.deleteDocument(
                                    context.contentResolver, created)) {
                                    "Cannot remove newly created SRAM after failed sync"
                                }
                            }
                        }
                    }
                } catch (rollback: Exception) {
                    SlotLog.e(TAG, "SRAM external rollback needs manual recovery", rollback)
                }
            }
            // Restore each modified private mirror iff it is still our
            // chosen image. Another writer's modification is never replaced.
            for (i in cores.indices) try {
                val now = privateFiles[i].takeIf(File::isFile)?.readBytes()
                if (sameOptionalBytes(now, converted[i])) {
                    val old = oldPrivate[i]
                    if (old != null) stage(privateFiles[i], old)
                    else if (privateFiles[i].isFile && !privateFiles[i].delete()) {
                        SlotLog.e(TAG, "Failed to remove newly seeded private SRAM")
                    }
                }
            } catch (restore: Exception) {
                SlotLog.e(TAG, "Private SRAM rollback needs recovery backup", restore)
            }
            // Never delete an immutable recovery snapshot on failure.
            throw SaveConflict("Sharing not changed safely: ${e.message}. Originals backed up.")
        }
    }

    private fun sameOptionalBytes(a: ByteArray?, b: ByteArray?) =
        if (a == null || b == null) a == null && b == null else a.contentEquals(b)

    /** [ownFolder]: this core's save in the folder, already read by the
     *  caller; null after "Resume where you left off" set it aside. */
    private fun importSharedGba(context: Context, target: Target, ownFolder: ByteArray?) {
        val (journal, loaded) = sharedFiles(context, target)
        val conflict = File(journal.path + ".conflict")
        val previous = journal.takeIf { it.isFile }?.readBytes()
        val ownPrivate = target.saveLocal.takeIf { it.isFile }?.readBytes()
        val peerPrivateFile = otherPrivate(context, target)
        val peerPrivate = peerPrivateFile.takeIf { it.isFile }?.readBytes()
        val ownExternal = ownFolder
        val peerExternal = target.savesTree?.let {
            readNamed(context, it, otherCore(target.saveCore), target.stem + ".srm", MAX_SAVE)
        }
        // External RetroArch saves are authoritative if the user edited
        // either one; private caches only fill genuine external absences.
        val own = ownExternal ?: ownPrivate
        val peer = peerExternal ?: peerPrivate
        val decision = chooseGbaSource(own, peer, previous)
        if (decision == SharedGbaSource.CONFLICT) {
            // The caller MUST ask which source to keep. Do not stage one
            // source over the private or external SRAM while asking: Cancel
            // must leave BOTH cartridges and all their auto-states unchanged.
            stage(conflict, "Unresolved mGBA / gpSP SRAM conflict".toByteArray())
            throw SaveConflict("Different mGBA / gpSP SRAM. Choose a source or cancel.")
        }
        val source = if (decision == SharedGbaSource.OTHER) otherCore(target.saveCore)
            else target.saveCore
        val choice = when (decision) {
            SharedGbaSource.OWN -> own
            SharedGbaSource.OTHER -> peer
            SharedGbaSource.NONE -> previous
            SharedGbaSource.CONFLICT -> null
        }
        if (choice == null) {
            loaded.delete()
            return
        }
        if (!validGbaRam(choice) || (previous != null && !validGbaRam(previous))) {
            stage(conflict, "Unsupported GBA SRAM size; no shared writes".toByteArray())
            return
        }
        conflict.delete()
        if (ownPrivate != null && !ownPrivate.contentEquals(choice)) {
            // Preserve an old private slot cache before importing a newer
            // SRAM from the other core or from RetroArch's SAF folder.
            val backup = File(journal.path + ".${target.saveCore}.before-share.srm")
            if (!backup.exists()) stage(backup, ownPrivate)
        }
        stage(target.saveLocal, choice)
        // Never overwrite the OTHER core's existing private save before the
        // launched core confirms it can deserialize the shared battery RAM.
        stage(loaded, choice)
        val lastWriter = File(journal.path + ".core").takeIf { it.isFile }?.readText()?.trim()
        if (source != target.saveCore || (lastWriter != null && lastWriter != target.saveCore)) {
            // A stale per-core .state.auto must NEVER roll back a newer SRAM
            // imported from the other emulator.
            val lower = coreLower(target.core)
            val marker = File(context.filesDir, "Saves/${target.romIdentity}.$lower.skip-resume.once")
            stage(marker, byteArrayOf(1))
        }
    }

    private fun exportSharedGba(context: Context, target: Target) {
        val current = target.saveLocal.takeIf { it.isFile }?.readBytes() ?: return
        if (!validGbaRam(current)) error("unsupported GBA SRAM size, keeping existing mirrors")
        val (journal, loadedFile) = sharedFiles(context, target)
        if (File(journal.path + ".conflict").exists()) {
            // The currently selected core can keep its own progress; do not
            // destroy the other emulator's differing SRAM.
            target.savesTree?.let {
                writeSaf(context, it, target.saveCore, target.stem + ".srm",
                    current, isState = false)
            }
            error("mGBA and gpSP saves conflict; both folders kept separate")
        }
        val baseline = journal.takeIf { it.isFile }?.readBytes()
        val atLaunch = loadedFile.takeIf { it.isFile }?.readBytes()
        if (baseline != null && (gbaRamAtSize(current, baseline.size) == null ||
                    gbaRamAtSize(baseline, current.size) == null)) {
            SlotLog.w(TAG, "Shared GBA mismatch: core=${target.saveCore} " +
                "current=${current.size} published=${baseline.size} " +
                "loaded=${atLaunch?.size ?: 0}, non-erased bytes prevent safe capacity conversion")
            error("GBA save sizes differ with non-erased data; no mirrors overwritten")
        }

        // Construct all file payloads before touching either core's mirrors.
        // A 128 KiB gpSP buffer may safely contain a 512B/8K/32K/64K mGBA
        // save followed ONLY by 0xFF. Never truncate other bytes.
        val otherLocal = otherPrivate(context, target)
        val otherOld = otherLocal.takeIf { it.isFile }?.readBytes()
        if (otherOld != null && !validGbaRam(otherOld)) {
            error("Other core private save has an unsupported SRAM size; no mirrors overwritten")
        }
        if (otherOld != null && !sameGbaRam(otherOld, current) &&
            !sameGbaRam(otherOld, baseline) && !sameGbaRam(otherOld, atLaunch)) {
            error("Other core private SRAM changed independently; no mirrors overwritten")
        }
        val peerSize = otherOld?.size ?: if (otherCore(target.saveCore) == "gpSP") 131072 else current.size
        val peerData = gbaRamAtSize(current, peerSize)
            ?: error("Other core has a different active SRAM capacity; no mirrors overwritten")
        val canonical = gbaRamAtSize(current, 131072)
            ?: error("Cannot safely represent shared GBA SRAM; no mirrors overwritten")

        val external = target.savesTree
        val writes = mutableListOf<Pair<String, ByteArray>>()
        if (external != null) {
            // PRE-FLIGHT both destinations before writing ANY of them. A
            // concurrent RetroArch/Syncthing edit is a conflict, not a signal
            // to overwrite the other core's progress.
            for (core in arrayOf(target.saveCore, otherCore(target.saveCore))) {
                val old = readNamed(context, external, core, target.stem + ".srm", MAX_SAVE)
                if (old != null && !validGbaRam(old)) {
                    error("$core SRAM has an unrecognized size; mirroring cancelled")
                }
                if (old != null && !sameGbaRam(old, current) &&
                    !sameGbaRam(baseline, old) && !sameGbaRam(atLaunch, old)) {
                    error("$core SRAM changed outside Slot; mirroring cancelled")
                }
                val destSize = old?.size ?: if (core == target.saveCore) current.size
                    else peerSize
                val data = gbaRamAtSize(current, destSize)
                    ?: error("$core SRAM has non-erased data beyond its capacity; mirroring cancelled")
                writes.add(core to data)
            }
        }
        SlotLog.i(TAG, "Shared GBA export: core=${target.saveCore}, native=${current.size}, " +
            "published=${baseline?.size ?: 0}, loaded=${atLaunch?.size ?: 0}, " +
            "peer=${otherOld?.size ?: 0}, erased-padding-only=true")
        if (external != null) {
            for ((core, data) in writes) {
                writeSaf(context, external, core, target.stem + ".srm",
                    data, isState = false)
            }
        }
        if (otherOld != null && !otherOld.contentEquals(peerData)) {
            val backup = File(journal.path + ".${otherCore(target.saveCore)}.before-share.srm")
            if (!backup.exists()) stage(backup, otherOld)
        }
        stage(otherLocal, peerData)
        // Canonical journal is always 128 KiB; private and external per-core
        // files retain their actual capacity whenever a file already exists.
        stage(journal, canonical)
        stage(File(journal.path + ".core"), target.saveCore.toByteArray())
        loadedFile.delete()
    }

    /** One core's RetroArch states folder: the user's SAF tree, or slot.'s
     *  private default when no RetroArch folder was chosen. */
    private interface StateDir {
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
    private val slowManualLists = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()
    private const val MANUAL_LIST_BUDGET_MS = 100L

    private class SafStateDir(val context: Context, val root: Uri, val core: String) : StateDir {
        private var found: Map<String, Uri> = emptyMap()
        override fun list(): Map<String, ManualStateLinks.Seen> {
            val folder = coreFolder(context, root, core, create = false) ?: return emptyMap()
            return listFolder(folder)
        }
        private fun listFolder(folder: Uri): Map<String, ManualStateLinks.Seen> {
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

    private class LocalStateDir(val dir: File) : StateDir {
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

    private fun stateDir(context: Context, target: Target): StateDir =
        target.statesTree?.let { SafStateDir(context, it, target.core) }
            ?: LocalStateDir(requireNotNull(target.stateDefaultLocal.parentFile))

    private fun linksFile(context: Context, target: Target) = File(context.filesDir,
        "Saves/ManualLinks/${target.romIdentity}.${coreLower(target.core)}.links")

    private fun readLinks(context: Context, target: Target) = linksFile(context, target)
        .takeIf(File::isFile)?.let { ManualStateLinks.parse(it.readText()) } ?: emptyMap()

    private fun writeLinks(context: Context, target: Target, links: Map<String, ManualStateLinks.Link>) =
        stage(linksFile(context, target), ManualStateLinks.format(links).toByteArray())

    /** Where slot. finds RetroArch's manual states for the next launch:
     *  <stamp>.rastate (uncompressed) and <stamp>.png, made into Polaroids. */
    private fun manualImports(context: Context, target: Target) = File(context.filesDir,
        "Saves/ManualImports/${target.romIdentity}.${coreLower(target.core)}")

    /** Bring every manual state RetroArch wrote since the last sync into the
     *  Polaroids. A state RetroArch deleted leaves its Polaroid alone. */
    /** One manual-state import at a time (a quick relaunch). */
    private val manualLock = Any()

    private fun importManualStates(context: Context, target: Target) {
        val dir = stateDir(context, target)
        val listed = dir.seen(ManualStateLinks.SUFFIXES.map { target.stem + it })
        val seen = ManualStateLinks.SUFFIXES
            .mapNotNull { s -> listed[target.stem + s]?.let { s to it } }.toMap()
        val links = readLinks(context, target).filterKeys { it in seen }.toMutableMap()
        val unchanged = ManualStateLinks.unchanged(links, seen)
        val staging = manualImports(context, target)
        val taken = links.values.map { it.stamp }.toMutableSet()
        staging.list()?.forEach { taken.add(it.substringBefore('.')) }
        for ((suffix, file) in seen) {
            if (suffix in unchanged) continue
            val name = target.stem + suffix
            try {
                val bytes = dir.read(name) ?: continue
                val hash = ManualStateLinks.hash(bytes)
                val link = links[suffix]
                if (link != null && link.hash == hash) {
                    // Same bytes, new time: a sync service touched it.
                    links[suffix] = link.copy(modified = file.modified, size = file.size)
                    continue
                }
                val state = RetroArchCompression.decode(bytes)
                val stamp = ManualStateLinks.stampFor(file.modified, taken)
                taken.add(stamp)
                dir.read("$name.png")?.let { stage(File(staging, "$stamp.png"), it) }
                stage(File(staging, "$stamp.rastate"), state)
                links[suffix] = ManualStateLinks.Link(hash, stamp, file.modified, file.size)
            } catch (e: Exception) {
                SlotLog.w(TAG, "RetroArch $name not brought into the Polaroids", e)
            }
        }
        writeLinks(context, target, links)
    }

    /** Copy a new Polaroid to RetroArch: the first empty manual slot, else
     *  the slot of the oldest Polaroid that RetroArch has not changed since. */
    fun exportManualState(context: Context, target: Target, stamp: String): List<String> {
        val failures = mutableListOf<String>()
        try {
            require(stamp.matches(Regex("[0-9]{4}-[0-9]{2}-[0-9]{2}_[0-9]{2}-[0-9]{2}-[0-9]{2}"))) {
                "Invalid Slot state timestamp"
            }
            val staged = File(target.manualExportPrefix.absolutePath + "." + stamp + ".rastate")
            val thumb = File(target.manualExportPrefix.absolutePath + "." + stamp + ".png")
            val bytes = staged.readBytes()
            RetroArchCompression.requireSupportedContainer(bytes)
            val compressed = RetroArchCompression.encode(bytes)
            val dir = stateDir(context, target)
            val listed = dir.seen(ManualStateLinks.SUFFIXES.map { target.stem + it })
            val present = ManualStateLinks.SUFFIXES.filter { target.stem + it in listed }.toSet()
            val links = readLinks(context, target).filterKeys { it in present }.toMutableMap()
            val suffix = ManualStateLinks.slotFor(links, present) { s ->
                dir.read(target.stem + s)?.let { ManualStateLinks.hash(it) } == links[s]?.hash
            } ?: error("RetroArch's 10 manual slots hold states slot. did not make; Polaroid kept in slot.")
            val name = target.stem + suffix
            dir.write(name, compressed)
            // RetroArch shows <state>.png as the slot's picture.
            if (thumb.isFile) dir.write("$name.png", thumb.readBytes()) else dir.delete("$name.png")
            val written = dir.seen(listOf(name))[name] ?: ManualStateLinks.Seen(0L, compressed.size.toLong())
            links[suffix] = ManualStateLinks.Link(ManualStateLinks.hash(compressed), stamp,
                written.modified, written.size)
            writeLinks(context, target, links)
            if (!staged.delete()) SlotLog.w(TAG, "Manual staging cleanup deferred: $staged")
            thumb.delete()
        } catch (e: Exception) {
            SlotLog.e(TAG, "RetroArch manual state export skipped", e)
            failures.add("Manual state sync skipped: " + (e.message ?: "unsupported format"))
        }
        return failures
    }

    /** A Polaroid deleted in slot. leaves RetroArch too, unless RetroArch has
     *  written over its slot since. */
    fun deleteManualState(context: Context, target: Target, stamp: String): List<String> {
        val failures = mutableListOf<String>()
        try {
            File(target.manualExportPrefix.absolutePath + "." + stamp + ".rastate").delete()
            File(target.manualExportPrefix.absolutePath + "." + stamp + ".png").delete()
            val links = readLinks(context, target).toMutableMap()
            val suffix = links.entries.firstOrNull { it.value.stamp == stamp }?.key ?: return failures
            val name = target.stem + suffix
            val dir = stateDir(context, target)
            val link = links.getValue(suffix)
            if (dir.read(name)?.let { ManualStateLinks.hash(it) } == link.hash) {
                dir.delete(name)
                dir.delete("$name.png")
            }
            links.remove(suffix)
            writeLinks(context, target, links)
        } catch (e: Exception) {
            SlotLog.e(TAG, "RetroArch manual state delete skipped", e)
            failures.add("Manual state delete skipped: " + (e.message ?: "access denied"))
        }
        return failures
    }

    private fun queryRomName(context: Context, uri: Uri): String {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME),
            null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val n = cursor.getString(0)
                if (!n.isNullOrBlank()) return n
            }
        }
        error("Cannot read ROM filename from Android document provider")
    }

    private fun ByteArray.startsWithRASTATE(): Boolean =
        size >= 8 && copyOfRange(0, 7).contentEquals("RASTATE".toByteArray()) && this[7] == 1.toByte()

    private fun children(context: Context, root: Uri, parent: String): List<Pair<String, Uri>> {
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

    private fun coreFolder(context: Context, root: Uri, core: String, create: Boolean,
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

    private fun coreFolder(context: Context, root: Uri, core: String, create: Boolean): Uri? {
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
    private fun directExists(context: Context, uri: Uri): Boolean? = try {
        context.contentResolver.query(uri,
            arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)
            ?.use { if (it.moveToFirst()) true else null }
    } catch (error: IllegalArgumentException) {
        if (isMissingDirectDocument(error, DocumentsContract.getDocumentId(uri))) false else null
    } catch (_: FileNotFoundException) {
        false
    }

    private fun directDocument(root: Uri, core: String, name: String): Uri? {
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

    private fun readNamed(context: Context, root: Uri, core: String,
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

    private fun find(context: Context, root: Uri, core: String, name: String): Uri? {
        val dir = coreFolder(context, root, core, create = false, name = name) ?: return null
        val id = DocumentsContract.getDocumentId(dir)
        return children(context, root, id).firstOrNull { it.first == name }?.second
    }

    private fun read(context: Context, uri: Uri, limit: Int): ByteArray =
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
    class TransferItem(val core: String, val file: File, val state: Boolean) {
        val name: String get() = file.name
    }

    /** What a transfer would do: files the folder lacks, has the same, or
     *  holds a different copy of (the player chooses which one it keeps). */
    class TransferPlan(val root: Uri, val states: Boolean,
                       val missing: List<TransferItem>, val same: Int,
                       val different: List<TransferItem>)

    /** RetroArch's per-core files slot. keeps privately, by kind. States are
     *  the auto-state and the manual slots (.state, .state1-9) that mirror
     *  the Polaroids, each with the picture RetroArch shows for it. */
    internal fun transferKind(name: String, states: Boolean): Boolean =
        if (states) Regex(".+\\.state(\\.auto|[1-9])?(\\.png)?").matches(name)
        else Systems.isSaveName(name) || name.endsWith(".rtc")

    fun planTransfer(context: Context, root: Uri, states: Boolean): TransferPlan {
        val base = File(context.filesDir, if (states) "States" else "Saves")
        val missing = mutableListOf<TransferItem>()
        val different = mutableListOf<TransferItem>()
        var same = 0
        for (core in CORES.sorted()) {
            val files = File(base, core).listFiles()?.filter { it.isFile }.orEmpty()
            for (file in files.sortedBy { it.name }) {
                val name = file.name
                if (name.startsWith(".") || !transferKind(name, states)) continue
                val item = TransferItem(core, file, states && !name.endsWith(".png"))
                val limit = if (item.state) MAX_STATE else MAX_SAVE
                if (file.length() !in 1L..limit.toLong()) continue
                try {
                    val existing = readNamed(context, root, core, name, limit)
                    when {
                        existing == null -> missing.add(item)
                        existing.contentEquals(file.readBytes()) -> same++
                        else -> different.add(item)
                    }
                } catch (error: Exception) {
                    SlotLog.w(TAG, "Folder transfer cannot compare $core/$name; treated as different", error)
                    different.add(item)
                }
            }
        }
        return TransferPlan(root, states, missing, same, different)
    }

    /**
     * Copy slot.'s files into the folder in RetroArch's layout; its private
     * copies stay. Where the folder holds a different copy, `keepSlot` says
     * which one the folder keeps under the game's name; the other is written
     * beside it, untouched: the folder's as <file>.before-transfer-<date>,
     * slot.'s as <file>.slot-<date>. An unsupported RetroArch state is never
     * replaced. Runs on the game loader, so no launch syncs meanwhile.
     */
    fun applyTransfer(context: Context, plan: TransferPlan, keepSlot: Boolean): Transfer {
        val stamp = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT)
            .format(java.util.Date())
        var copied = 0; var replaced = 0; var kept = 0; var failed = 0
        for (item in plan.missing) {
            try {
                writeSaf(context, plan.root, item.core, item.name, item.file.readBytes(), item.state,
                    createOnly = true, backup = false)
                copied++
            } catch (error: Exception) {
                SlotLog.w(TAG, "Folder transfer skipped ${item.core}/${item.name}; kept in slot.", error)
                failed++
            }
        }
        for (item in plan.different) {
            try {
                val bytes = item.file.readBytes()
                if (keepSlot) {
                    writeSaf(context, plan.root, item.core, item.name, bytes, item.state,
                        backupAs = "${item.name}.before-transfer-$stamp")
                    replaced++
                } else {
                    writeSaf(context, plan.root, item.core, "${item.name}.slot-$stamp", bytes,
                        item.state, createOnly = true, backup = false)
                    // The folder's save wins: slot.'s own save state, from
                    // before, must not bring slot.'s old save back over it
                    // at the next start (amadeus12, 2026-11-15).
                    if (!plan.states && Systems.isSaveName(item.name)) {
                        markFolderSave(context.filesDir, item.core, Systems.saveStem(item.name))
                    }
                    kept++
                }
            } catch (error: Exception) {
                SlotLog.w(TAG, "Folder transfer skipped ${item.core}/${item.name}; both copies kept", error)
                failed++
            }
        }
        SlotLog.i(TAG, "Folder transfer (${if (plan.states) "states" else "saves"}): copied=$copied " +
            "same=${plan.same} replaced=$replaced kept=$kept failed=$failed")
        return Transfer(copied, plan.same, replaced, kept, failed)
    }

    private fun writeSaf(context: Context, root: Uri, core: String,
                         name: String, bytes: ByteArray, isState: Boolean,
                         createOnly: Boolean = false, backup: Boolean = true,
                         backupAs: String? = null) {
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
        val printed = !createOnly && (Systems.isSaveName(name) || name.endsWith(".state.auto"))
        if (existing != null) {
            val old = read(context, existing, if (isState) MAX_STATE else MAX_SAVE)
            if (old.contentEquals(bytes)) {
                if (printed) rememberSynced(context.filesDir, root.toString(), core, name, bytes)
                return
            }
            if (isState) {
                // Never overwrite unsupported or damaged RetroArch states,
                // including legacy raw files we cannot validate.
                RetroArchCompression.requireSupportedContainer(old)
            }
            // Never destroy the pre-Slot save on first sync. A backup is
            // retained in a dedicated subdirectory of the same core folder.
            val backupName = backupAs ?: (name + ".before-slot")
            if (backup && lookup(backupName) == null) {
                val backup = DocumentsContract.createDocument(resolver, folder,
                    "application/octet-stream", backupName)
                    ?: error("Cannot back up existing RetroArch file")
                resolver.openOutputStream(backup, "wt")?.use { it.write(old) }
                    ?: error("Cannot write RetroArch backup")
                check(read(context, backup, if (isState) MAX_STATE else MAX_SAVE)
                    .contentEquals(old)) {
                    "RetroArch backup verification failed; external state preserved"
                }
            }
            // Best-effort conflict guard: abort if a sync service or RetroArch
            // modified the source while we were preparing the replacement.
            check(read(context, existing, if (isState) MAX_STATE else MAX_SAVE)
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
        // Write with truncate, and verify contents. The untouched .before-slot
        // copy remains recoverable if a provider fails mid-write.
        resolver.openOutputStream(target, "wt")?.use { it.write(bytes); it.flush() }
            ?: error("Cannot write RetroArch save")
        check(read(context, target, if (isState) MAX_STATE else MAX_SAVE).contentEquals(bytes)) {
            "RetroArch sync verification failed; backup is preserved"
        }
        if (printed) rememberSynced(context.filesDir, root.toString(), core, name, bytes)
    }
}
