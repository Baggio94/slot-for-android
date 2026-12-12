package fyi.slot.konkr

import android.content.Context
import fyi.slot.konkr.RetroArchStorage.LocalStateDir
import fyi.slot.konkr.RetroArchStorage.SafStateDir
import fyi.slot.konkr.RetroArchStorage.StateDir
import fyi.slot.konkr.RetroArchStorage.Target
import java.io.File

/* RetroArch's manual states and slot.'s Polaroids, kept in step both ways. */

internal fun RetroArchStorage.stateDir(context: Context, target: Target): StateDir =
    target.statesTree?.let { SafStateDir(context, it, target.core) }
        ?: LocalStateDir(requireNotNull(target.stateDefaultLocal.parentFile))

internal fun RetroArchStorage.linksFile(context: Context, target: Target) = File(context.filesDir,
    "Saves/ManualLinks/${target.romIdentity}.${coreLower(target.core)}.links")

internal fun RetroArchStorage.readLinks(context: Context, target: Target) = linksFile(context, target)
    .takeIf(File::isFile)?.let { ManualStateLinks.parse(it.readText()) } ?: emptyMap()

internal fun RetroArchStorage.writeLinks(context: Context, target: Target, links: Map<String, ManualStateLinks.Link>) =
    stage(linksFile(context, target), ManualStateLinks.format(links).toByteArray())

/** Where slot. finds RetroArch's manual states for the next launch:
 *  <stamp>.rastate (uncompressed) and <stamp>.png, made into Polaroids. */
internal fun RetroArchStorage.manualImports(context: Context, target: Target) = File(context.filesDir,
    "Saves/ManualImports/${target.romIdentity}.${coreLower(target.core)}")

internal fun RetroArchStorage.importManualStates(context: Context, target: Target) {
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
internal fun RetroArchStorage.exportManualState(context: Context, target: Target, stamp: String): List<String> {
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
internal fun RetroArchStorage.deleteManualState(context: Context, target: Target, stamp: String): List<String> {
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
