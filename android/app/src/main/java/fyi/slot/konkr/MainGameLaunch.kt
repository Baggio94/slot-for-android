package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.os.SystemClock
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.PREFS
import fyi.slot.konkr.MainActivity.Companion.SAVE_ROOT
import fyi.slot.konkr.MainActivity.Companion.SHARE_GBA_SAVES
import fyi.slot.konkr.MainActivity.Companion.STATE_ROOT
import fyi.slot.konkr.MainActivity.Companion.TAG
import fyi.slot.konkr.MainActivity.CoreStateChoice
import fyi.slot.konkr.MainActivity.SharedGbaChoice
import java.io.File

/* Starting a game: the launch the engine asks for, read from the Storage Access Framework. */

/** The cart's launch request, taken on the main thread: at the 100 ms
 *  pulse, and at once when the GL thread sees one waiting after its
 *  frame (3.2 perf, launchSoon). Saves to copy go first, as before. */
internal fun MainActivity.pollLaunch() {
    drainPendingSaveFlush()
    val request = nativePollLaunchUri()
    // An Android game: Android starts it (MainAndroidGames).
    if (request != null && AndroidGames.isGame(request)) {
        startAndroidGame(request)
        return
    }
    if (request != null) startLaunch(request)
}

/** A game's files are prepared, its saves come in, then the engine opens it. */
internal fun MainActivity.startLaunch(uri: String) {
    raLaunchPending = true
    raLaunchRequestedAt = SystemClock.elapsedRealtime()
    raPendingGameNotice = null
    loadGameFromSaf(uri)
}

internal fun MainActivity.loadGameFromSaf(rawUri: String) {
    val uri = try { Uri.parse(rawUri) } catch (_: Exception) {
        nativeGameError(rawUri, "Invalid ROM URI")
        return
    }
    val queuedAt = SystemClock.elapsedRealtime()
    // Its warm copy, when one is under way, goes on for this launch.
    RomWarmCache.launching.set(rawUri)
    LaunchBoost.loadUp()
    gameLoader.execute {
        LaunchBoost.join(this@loadGameFromSaf)
        LaunchBoost.loadUp()
        val launchStart = SystemClock.elapsedRealtime()
        val queueWait = launchStart - queuedAt
        if (queueWait > 20) {
            SlotLog.i(TAG, "Slot launch queue delay: ${queueWait}ms (waiting for the game loader)")
        }
        // Which step failed, for the message on screen (runtime.rs).
        var step = "rom"
        try {
            // Document-provider IDs may contain the complete tree path:
            // keep only the terminal basename before using it for a
            // RetroArch save target, never a provider path or colon prefix.
            // A Neo Geo game found both as a set (.zip) and as a .neo is
            // one cart, its .zip's (Siham 2026-11-28): on Geolith the
            // .neo is read, everything else stays the cart's.
            val twin = if (rawUri != Systems.SPLORE_URI && nativeCoreForUri(rawUri) == "geolith")
                nativeTwinUri(rawUri).takeIf { it.isNotEmpty() }?.let { text ->
                    try { Uri.parse(text) } catch (_: Exception) { null }
                } else null
            val source = twin ?: uri
            val name = source.lastPathSegment.orEmpty().substringAfterLast('/')
            // SAF ZIPs contain an actual cartridge, not a libretro ZIP
            // input. Inspect the embedded extension before selecting a
            // core, a save target or a private cache extension.
            val splore = rawUri == Systems.SPLORE_URI
            // A Neo Geo set is the whole ZIP: on its shelf FinalBurn Neo
            // plays it (the native side imposes it), else its first chip
            // names it.
            val neoGeoSet = !splore && RomSource.isContainer(name) &&
                nativeCoreForUri(rawUri) == "fbneo"
            val inspectAt = SystemClock.elapsedRealtime()
            // A ZIP whose cartridge is already in the ROM cache isn't
            // opened again to learn its type (3.2 perf): its type was
            // noted beside the cache the first time.
            val romDir = File(cacheDir, "rom-cache")
            // The file replaced since its copy, under the same name (a hack's
            // new version, issue #186): its copy is made again.
            val sourceExt = name.substringAfterLast('.', "").lowercase(java.util.Locale.ROOT)
            val stamp = if (splore) null else RomCacheStamp.of(this@loadGameFromSaf, source)
            if (RomCacheStamp.dropStale(romDir, GameKeys.digest(rawUri), sourceExt, stamp))
                SlotLog.i(TAG, "ROM changed on the card: copied again")
            val zipNote = File(romDir, GameKeys.digest(rawUri) + ".type")
            val noted = if (!splore && !neoGeoSet && RomSource.isContainer(name)) try {
                zipNote.takeIf { it.isFile }?.readText()?.trim()?.takeIf {
                    it in Systems.ROM_EXTENSIONS &&
                        File(romDir, GameKeys.digest(rawUri) + ".$it").let { cached ->
                            cached.isFile && cached.length() >= Systems.minRomBytes(it)
                        }
                }
            } catch (_: java.io.IOException) { null } else null
            val ext = if (splore) "p8" else if (neoGeoSet) Systems.NEOGEO_SET
            else if (noted != null) noted else if (RomSource.isContainer(name)) {
                try {
                    contentResolver.openInputStream(source)?.use { input ->
                        RomSource.inspect(input, name).extension
                    }?.also { found ->
                        try { romDir.mkdirs(); zipNote.writeText(found) } catch (_: java.io.IOException) { }
                    } ?: error("Cannot inspect cartridge ZIP")
                } catch (_: RomSource.NeoGeoSet) { Systems.NEOGEO_SET }
            } else name.substringAfterLast('.', "").lowercase(java.util.Locale.ROOT)
            require(ext in Systems.ROM_EXTENSIONS || ext == Systems.NEOGEO_SET) { "Unsupported ROM type" }
            // Saves, states and the cache by the game's portable name
            // (slot. 2.5), its files from 2.4 carried over first.
            val digest = GameKeys.digest(rawUri)
            val carryAt = SystemClock.elapsedRealtime()
            // The 2.4 names carried over once per game (3.2 perf): the
            // Saves folder isn't listed at every launch any more.
            val carried = File(noBackupFilesDir, "carried/$digest")
            if (!carried.isFile &&
                GameKeys.carryGameFiles(File(filesDir, "Saves"), GameKeys.legacyDigest(rawUri), digest)) {
                try { carried.parentFile?.mkdirs(); carried.createNewFile() } catch (_: java.io.IOException) { }
            }
            val copyAt = SystemClock.elapsedRealtime()
            val dir = File(cacheDir, "rom-cache").apply { mkdirs() }
            val target = File(dir, "$digest.$ext")
            // Always open via Android SAF; no assumptions about physical filesystem paths.
            // A warm copy of this ROM under way is waited for, not made twice.
            // Splore is no file: PICO-8 opens it with -splore, and the
            // cart it is given only names it.
            if (splore && !target.isFile) target.writeText(Systems.SPLORE_CART)
            if (twin == null && (!target.isFile || target.length() < Systems.minRomBytes(ext))) RomWarmCache.awaitCopy(rawUri, target)
            if (!target.isFile || target.length() < Systems.minRomBytes(ext)) {
                val temp = File(dir, "$digest.tmp")
                try {
                    if (ext == Systems.NEOGEO_SET) contentResolver.openInputStream(source)?.use { input ->
                        RomSource.copyNeoGeoSet(input, temp)
                    } ?: error("Cannot read this ROM")
                    else contentResolver.openInputStream(source)?.use { input ->
                        RomSource.useRom(input, name) { raw, embeddedExt ->
                            require(embeddedExt == ext) { "ZIP cartridge type changed" }
                            temp.outputStream().buffered().use { output ->
                                val buffer = ByteArray(64 * 1024)
                                var copied = 0L
                                while (true) {
                                    val n = raw.read(buffer)
                                    if (n < 0) break
                                    copied += n
                                    require(copied <= RomSource.maxRomBytes(ext)) {
                                        "ROM exceeds ${RomSource.maxRomBytes(ext) shr 20} MiB"
                                    }
                                    output.write(buffer, 0, n)
                                }
                                require(copied >= Systems.minRomBytes(ext)) { "ROM too small" }
                            }
                        }
                    } ?: error("Cannot read this ROM")
                    RomCacheStamp.write(dir, digest, sourceExt, stamp)
                    check(temp.renameTo(target)) { "Cannot cache ROM" }
                } finally { temp.delete() }
            }
            RomWarmCache.launching.compareAndSet(rawUri, null)
            RomWarmCache.played(target)
            // An arcade game reads its parent's and its board's ZIPs too, a
            // Neo Geo version its original's.
            if (neoGeoSet) {
                ArcadeParts.prepare(this@loadGameFromSaf, dir, nativeArcadeParts(rawUri))
                ArcadeSounds.prepare(this@loadGameFromSaf, Uri.parse(rawUri), ArcadeSets.setOf(name),
                    getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(MainActivity.BIOS_ROOT, null)?.let(Uri::parse))
            }
            step = "saves"
            val romReadyAt = SystemClock.elapsedRealtime()
            val savedCore = nativeCoreForUri(rawUri)
            // The native pick when it runs this system, else its default core.
            val core = Systems.coreFolder(savedCore, ext)
            // HD textures to download (3.5.0): asked before the saves are
            // read, as a slot. folder made here may bring some.
            if (Systems.platformFor(ext) == Systems.N64 && !offerTextures(target, core, name, rawUri)) {
                nativeGameError(rawUri, "quiet:HD textures choice cancelled")
                return@execute
            }
            val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            val storage = SlotBuildBehavior.storagePolicy(
                packageName,
                prefs.getString(SAVE_ROOT, null),
                prefs.getString(STATE_ROOT, null),
                prefs.getBoolean(SHARE_GBA_SAVES, false)
            )
            val saves = storage.savesRoot?.let(Uri::parse)
            val states = storage.statesRoot?.let(Uri::parse)
            val shared = RetroArchStorage.target(this, rawUri, core, saves, states,
                scannedFileName = if (splore) "Splore.p8" else if (ext == Systems.NEOGEO_SET || twin != null) name
                    else if (RomSource.isContainer(name)) RomSource.archiveSaveFilename(name, ext) else null,
                shareGbaSaves = storage.shareGbaSaves)
            // A save folder that can't be read no longer stops the game
            // (amadeus12, 2026-11-15): it starts with slot.'s own saves,
            // and nothing is copied to the folder this time, so a save
            // there that slot. couldn't read is never overwritten.
            // A save put in the folder outside slot. while slot. would
            // resume its own state: the player chooses (issue #116).
            // A save or state deleted outside slot.: the player says
            // first, put back or deleted everywhere (Siham 2026-11-18).
            // A copy with the slot. folder under way (slot. just came
            // back, the card just went in) finishes first: the game
            // starts from what it brings, and its deletions are known.
            // A whole copy (a folder just chosen) can take minutes: the
            // player is told instead of waiting (beta38). A copy that
            // only writes to the folder isn't waited for.
            // This game's saves still being copied to the RetroArch
            // folders (its last eject): the launch reads them whole.
            // Another game's copy goes on meanwhile (3.2 perf).
            awaitExports(exportKey(shared)).takeIf { it > 20 }?.let {
                SlotLog.i(TAG, "Slot launch waited ${it}ms for ${shared.stem}'s save export")
            }
            slotFolder.copyPercent()?.let { percent ->
                nativeGameError(rawUri, when (percent) {
                    101 -> "say:Preparing your slot. folder…"
                    100 -> "say:Finalizing your slot. folder…"
                    else -> "say:Copying to your slot. folder… $percent%"
                })
                return@execute
            }
            // What the core reads beside its saves: once, before it opens.
            fun handBeside() {
                awaitBios(ext)
                // The N64's HD texture pack, read where it is (3.6.0): on the
                // two cores whose GLideN64 looks in the system folder's cache.
                if (Systems.platformFor(ext) == Systems.N64 && core != "ParaLLEl N64") {
                    N64Textures.link(this@loadGameFromSaf, target, File(filesDir, "BIOS"))
                } else N64Textures.close(File(filesDir, "BIOS"))
                // The Transfer Pak's Game Boy cart (3.6.0), for the N64 games that read one.
                if (Systems.platformFor(ext) == Systems.N64) N64TransferPak.plug(this@loadGameFromSaf, target)
                // A Super Nintendo hack's CD soundtrack (MSU-1): Snes9x plays it.
                Soundtrack.hand(this@loadGameFromSaf, source, target,
                    reads = Systems.platformFor(ext) == Systems.SNES && core == Systems.coreFolder("snes9x", ext))
            }
            // A frontend's game opens while the folder is still being read,
            // when nothing but the folder can change what it starts from.
            val beside = if (FrontendLaunch.launching.get() && slotFolder.launchFilesPending() &&
                !RommSaves.enabled(this) && opensAhead(shared, ext, core)) {
                handBeside()
                nativeSetNextResumeMode(-1)
                // The Transfer Pak's save belongs to another game, which may
                // still be coming in.
                !N64TransferPak.plugged(target) && aheadGame.ask(rawUri, target.absolutePath,
                    listOf(shared.saveLocal, shared.rtcLocal) + shared.companions.map { it.second })
            } else false
            val folderWaitAt = SystemClock.elapsedRealtime()
            val targetMs = folderWaitAt - romReadyAt
            // Only this game's saves, states, cheats and settings are
            // waited for (3.0.1-beta11): the copy takes them first, the
            // other games' follow after the launch. A game whose own
            // files haven't come in doesn't start without them.
            if (slotFolder.launchFilesPending()) {
                val own = setOf(shared.stem, GameKeys.digest(rawUri), GameKeys.legacyDigest(rawUri),
                    GameKeys.key(rawUri), GameKeys.legacyKey(rawUri))
                if (!slotFolder.awaitGameFiles(own, 15_000L)) {
                    SlotLog.w(TAG, "Slot folder still bringing ${shared.stem}'s files: not launched")
                    nativeGameError(rawUri, "say:Still copying this game's saves from your slot. folder. Try again in a moment.")
                    return@execute
                }
            }
            (SystemClock.elapsedRealtime() - folderWaitAt).takeIf { it > 20 }?.let {
                SlotLog.i(TAG, "Slot launch waited ${it}ms for the slot. folder")
            }
            // The folder brought nothing for it, but its launch has a question
            // to ask or a save to change: opened again after that.
            if (beside && !opensAhead(shared, ext, core)) aheadGame.letGo()
            val openAlready = aheadGame.settle()
            val importAt = SystemClock.elapsedRealtime()
            if (!settleDeletedOutside(shared)) {
                nativeGameError(rawUri, "quiet:Deleted save choice cancelled")
                return@execute
            }
            // Two different saves met in the slot. folder (beta39): the
            // player says which one this game starts from.
            slotFolder.twoSavesFor(shared)?.let { two ->
                val handheldWanted = askTwoSaves(shared.stem, two) ?: run {
                    nativeGameError(rawUri, "quiet:Two saves choice cancelled")
                    return@execute
                }
                val useSetAside = handheldWanted == two.handheldSetAside
                slotFolder.settleTwoSaves(two, useSetAside)
                if (useSetAside) {
                    RetroArchStorage.markFolderSave(filesDir, shared.saveCore, shared.stem)
                    RetroArchStorage.applyFolderSaveMark(filesDir, shared.saveCore, shared.stem,
                        shared.romIdentity, shared.core)
                }
                SlotLog.i(TAG, "Two saves of ${shared.stem}: " +
                    (if (handheldWanted) "this handheld's" else "the folder's") + " chosen")
            }
            var folderChoice: RetroArchStorage.FolderSaveChoice? = null
            val folderFailed = try {
                var importing = true
                var conflictResolved = false
                while (importing) {
                    try {
                        RetroArchStorage.importBeforeLaunch(this@loadGameFromSaf, shared, folderChoice)
                        importing = false
                    } catch (error: RetroArchStorage.FolderSaveChanged) {
                        folderChoice = askFolderSave()
                        if (folderChoice == null) {
                            nativeGameError(rawUri, "Save choice cancelled")
                            return@execute
                        }
                    } catch (error: RetroArchStorage.SaveConflict) {
                        // Asked once, as before: still in conflict, the
                        // folder is treated as unreadable below.
                        if (conflictResolved) throw error
                        conflictResolved = true
                        SlotLog.w(TAG, "Conflicting mGBA/gpSP SRAM needs explicit choice", error)
                        when (val choice = askSharedGbaConflict()) {
                            SharedGbaChoice.CANCEL -> {
                                nativeGameError(rawUri, "Shared save selection cancelled")
                                return@execute
                            }
                            SharedGbaChoice.MGBA, SharedGbaChoice.GPSP -> {
                                val source = if (choice == SharedGbaChoice.MGBA)
                                    "mGBA" else "gpSP"
                                RetroArchStorage.resolveSharedGbaConflict(
                                    this@loadGameFromSaf, shared, source)
                            }
                        }
                    }
                }
                false
            } catch (error: Exception) {
                if (shared.savesTree == null && shared.statesTree == null) throw error
                SlotLog.e(TAG, "Save folder unreadable; starting with slot.'s own saves", error)
                true
            }
            if (folderFailed) {
                runOnUiThread {
                    if (!isDestroyed) SlotToast.makeText(this@loadGameFromSaf,
                        "Save folder unreadable: slot.'s save used.",
                        Toast.LENGTH_LONG).show()
                }
            }
            // Sync Saves with RomM (2.5): the server's newer save comes
            // in first. Never stops the game.
            // Not while this game's save is still going up: it's the newest.
            val rommStartAt = SystemClock.elapsedRealtime()
            awaitResend(rommKey(shared))
            if (rommBusy.containsKey(rommKey(shared))) {
                SlotLog.i(TAG, "RomM: ${shared.stem}'s save is still being sent; launching with it")
            } else {
                val rommAt = SystemClock.elapsedRealtime()
                val romm = RommSaves.beforeLaunch(this@loadGameFromSaf, shared, { askRommConflict() },
                    { askDeletedElsewhere(shared.stem) })
                if (romm.deleteHere) {
                    // Another handheld deleted it (DELETE IT): gone here
                    // too, with its state, which holds it as well.
                    val kinds = if (RetroArchStorage.hasOwnState(this@loadGameFromSaf, shared))
                        setOf(SaveDeletes.Kind.SAVE, SaveDeletes.Kind.STATE) else setOf(SaveDeletes.Kind.SAVE)
                    RetroArchStorage.deleteEverywhere(this@loadGameFromSaf, shared, kinds)
                    if (SaveDeletes.Kind.STATE in kinds) rommLater(shared, upload = false) {
                        RommStates.deleted(this@loadGameFromSaf, shared)
                        null
                    }
                }
                // Sync States with RomM (3.0, beta): the server's newer
                // resume state, for this core, in what's left of the wait.
                // One wait for both, 2 s at most: none left, the
                // handheld's state, checked again at the next launch.
                val left = RommSaves.LAUNCH_BUDGET_MS - (SystemClock.elapsedRealtime() - rommAt)
                val stateNote = if (romm.deleteHere || !RommStates.enabled(this@loadGameFromSaf)) null
                else if (left < 150L) {
                    RommStates.unchecked(this@loadGameFromSaf, shared)
                    null
                } else {
                    val states = RommStates.beforeLaunch(this@loadGameFromSaf, shared, romm, left,
                        { askRommStateConflict() }, { askStateDeletedElsewhere(shared.stem) })
                    if (states.deleteHere) {
                        RetroArchStorage.deleteEverywhere(this@loadGameFromSaf, shared, setOf(SaveDeletes.Kind.STATE))
                    }
                    states.message
                }
                (romm.message ?: stateNote)?.let { note ->
                    runOnUiThread {
                        if (!isDestroyed) SlotToast.makeText(this@loadGameFromSaf, note, Toast.LENGTH_SHORT).show()
                    }
                }
            }
            val rommMs = SystemClock.elapsedRealtime() - rommStartAt
            if (!openAlready) handBeside()
            step = "core"
            // Share Saves never silently chooses an old same-core state
            // over freshly imported cross-core SRAM. A direct same-core
            // launch has no dialogue and behaves exactly as before.
            val previous = if (ext == "gba")
                (prefs.getString("last_gba_core_$digest", null)
                    ?: prefs.getString("last_gba_core_${GameKeys.legacyDigest(rawUri)}", null)) else null
            val switched = !folderFailed && ext == "gba" && shared.shareGbaSaves &&
                previous != null && previous != core
            var resumeChoice = -1 // Existing default Slot behavior.
            if (switched) {
                val exists = RetroArchStorage.hasCoreAutoState(this@loadGameFromSaf, shared)
                if (RetroArchStorage.shouldOfferCoreResume(
                        shared.shareGbaSaves, previous, core, exists)) {
                    when (askCoreSwitchResume(core)) {
                        CoreStateChoice.CANCEL -> {
                            nativeGameError(rawUri, "Core switch cancelled")
                            return@execute
                        }
                        CoreStateChoice.EXISTING -> {
                            // Do not delete the one-shot SRAM guard until
                            // an explicitly requested external RetroArch
                            // state has actually been decoded and staged.
                            // Existing protected generations remain higher
                            // priority than stale external auto-states.
                            RetroArchStorage.importExplicitExistingState(
                                this@loadGameFromSaf, shared)
                            val lower = RetroArchStorage.coreLower(core)
                            // The previous SRAM-first attempt may have
                            // allocated a generation but never written a
                            // state (e.g. Android killed the app before
                            // Save & Eject). Explicitly choosing the OLD
                            // state must not be masked by that empty
                            // redirect. Completed generations stay valid.
                            val genIndex = File(filesDir,
                                "Saves/$digest.$lower.state-generation.active")
                            if (genIndex.isFile) {
                                val name = genIndex.readText()
                                val valid = name.startsWith("$digest.$lower.gen-") &&
                                    name.matches(Regex("[a-zA-Z0-9.-]{1,180}"))
                                val genState = File(filesDir, "Saves/$name.state")
                                if (!valid) error("Invalid protected state generation")
                                if (!genState.isFile) {
                                    if (!genIndex.delete()) {
                                        error("Cannot select existing state over empty generation")
                                    }
                                    val hold = File(filesDir,
                                        "Saves/$digest.$lower.state-export-protected")
                                    if (hold.isFile && !hold.delete()) {
                                        error("Cannot clear empty generation export guard")
                                    }
                                }
                            }
                            val skipped = File(filesDir,
                                "Saves/$digest.$lower.skip-resume.once")
                            if (skipped.isFile && !skipped.delete()) {
                                error("Cannot restore existing state while SRAM guard is active")
                            }
                            resumeChoice = 1
                        }
                        CoreStateChoice.SHARED -> {
                            val lower = RetroArchStorage.coreLower(core)
                            RetroArchStorage.stage(File(filesDir,
                                "Saves/$digest.$lower.skip-resume.once"), byteArrayOf(1))
                            resumeChoice = 0
                        }
                    }
                } else {
                    // No old state on the new core: start from shared
                    // SRAM, not a state from the previous emulator.
                    resumeChoice = 0
                }
            }
            if (folderFailed) activeTargets.remove(rawUri) else activeTargets[rawUri] = shared
            val readyAt = SystemClock.elapsedRealtime()
            SlotLog.i(TAG, "Slot launch preparation: ROM cache=${romReadyAt - launchStart}ms, " +
                "RetroArch import=${readyAt - romReadyAt}ms, total=${readyAt - launchStart}ms")
            SlotLog.i(TAG, "Slot launch steps: queue=${queueWait}ms, zip check=${carryAt - inspectAt}ms, " +
                "old names=${copyAt - carryAt}ms, ROM copy=${romReadyAt - copyAt}ms, save target=${targetMs}ms, " +
                "slot. folder=${importAt - folderWaitAt}ms, RetroArch folders=${rommStartAt - importAt}ms, " +
                "RomM=${rommMs}ms, rest=${readyAt - rommStartAt - rommMs}ms")
            nativeSetNextResumeMode(resumeChoice)
            nativeGameReady(rawUri, target.absolutePath)
            if (FrontendLaunch.launching.getAndSet(false)) fetchFrontendLabel(rawUri)
            if (ext == "gba") prefs.edit().putString("last_gba_core_$digest", core).apply()
        } catch (error: Exception) {
            SlotLog.e(TAG, "Could not prepare ROM ($step)", error)
            nativeGameError(rawUri, "$step: " + (error.message ?: "Cannot open ROM"))
        } finally {
            // Not started: the engine closes what was open ahead.
            aheadGame.settle()
            RomWarmCache.launching.compareAndSet(rawUri, null)
        }
    }
}

/** Whether nothing but the slot. folder can change what this game starts
 *  from: no question to ask, no save to take in or set aside. */
private fun MainActivity.opensAhead(shared: RetroArchStorage.Target, ext: String, core: String): Boolean {
    if (shared.shareGbaSaves && ext == "gba") {
        // The other core played it last: its launch asks which state.
        val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val last = prefs.getString("last_gba_core_${shared.romIdentity}", null)
        if (last != core) return false
    }
    return RetroArchStorage.opensAsItIs(filesDir, shared, RetroArchStorage.ownExportUnchanged(this, shared)) &&
        slotFolder.twoSavesFor(shared) == null &&
        SaveDeletes.forGame(slotFolder.gonePaths(), shared.core, shared.stem, shared.romIdentity,
            shared.isGba && shared.shareGbaSaves, shared.saveCore).isEmpty()
}
