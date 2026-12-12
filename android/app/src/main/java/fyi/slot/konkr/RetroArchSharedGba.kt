package fyi.slot.konkr

import android.content.Context
import android.provider.DocumentsContract
import fyi.slot.konkr.RetroArchStorage.SaveConflict
import fyi.slot.konkr.RetroArchStorage.SharedGbaSource
import fyi.slot.konkr.RetroArchStorage.Target
import java.io.File

/* The GBA's battery save, shared by mGBA and gpSP: which one is newer, and a conflict the player settles. */

/** Shared GBA battery RAM only. Save states and RTC remain core-specific.
 *  A new shared journal is recorded ONLY after both RetroArch mirrors were
 *  verified. If existing mGBA/gpSP saves disagree without a reliable
 *  common ancestor, NEVER choose a winner behind the user's back.
 */
internal fun RetroArchStorage.sharedFiles(context: Context, target: Target): Pair<File, File> {
    val root = File(context.filesDir, "Saves/SharedGBA").apply { mkdirs() }
    val snapshot = File(root, target.romIdentity + ".srm")
    val loaded = File(root, target.romIdentity + ".loaded.srm")
    return snapshot to loaded
}

internal fun RetroArchStorage.otherCore(core: String) = if (core == "mGBA") "gpSP" else "mGBA"

internal fun RetroArchStorage.otherPrivate(context: Context, target: Target) =
    File(context.filesDir, "Saves/${otherCore(target.saveCore)}/${target.stem}.srm")

internal fun RetroArchStorage.validGbaRam(data: ByteArray): Boolean {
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
internal fun RetroArchStorage.sameGbaRam(a: ByteArray?, b: ByteArray?): Boolean {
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
internal fun RetroArchStorage.gbaRamAtSize(save: ByteArray, size: Int): ByteArray? {
    if (!validGbaRam(save) || size !in setOf(512, 8192, 32768, 65536, 131072)) {
        return null
    }
    if (save.size > size && (size until save.size).any { save[it] != 0xff.toByte() }) {
        return null
    }
    if (save.size >= size) return save.copyOf(size)
    return ByteArray(size) { 0xff.toByte() }.also { save.copyInto(it) }
}

/** Pure migration decision: never infer recency from SAF timestamp or
 * file size, which Syncthing / document providers frequently rewrite.
 */
internal fun RetroArchStorage.chooseGbaSource(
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
internal fun RetroArchStorage.prepareSharedChoice(selected: ByteArray, sizes: List<Int>): List<ByteArray> {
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
internal fun RetroArchStorage.resolveSharedGbaConflict(context: Context, target: Target, chosenCore: String) {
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

internal fun RetroArchStorage.sameOptionalBytes(a: ByteArray?, b: ByteArray?) =
    if (a == null || b == null) a == null && b == null else a.contentEquals(b)

/** [ownFolder]: this core's save in the folder, already read by the
 *  caller; null after "Resume where you left off" set it aside. */
internal fun RetroArchStorage.importSharedGba(context: Context, target: Target, ownFolder: ByteArray?) {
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

internal fun RetroArchStorage.exportSharedGba(context: Context, target: Target) {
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
