package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import java.io.File

/**
 * The other ZIPs an arcade or Neo Geo game reads: the game it is a version
 * of, its board's BIOS. FinalBurn Neo looks for them by name beside the game it is
 * given (files/RomNames, where the native side names the game's own copy),
 * then in the BIOS folder: each gets its copy in the ROM cache and its name
 * there. One not found is left to the core: many ZIPs hold everything.
 */
internal object ArcadeParts {
    fun prepare(context: Context, cache: File, parts: String) {
        for ((set, address) in ArcadeSets.partsOf(parts)) {
            val link = File(File(context.filesDir, "RomNames").apply { mkdirs() }, "$set.zip")
            try {
                java.nio.file.Files.deleteIfExists(link.toPath())
                if (address.isEmpty()) continue
                android.system.Os.symlink(copy(context, cache, Uri.parse(address)).path, link.path)
            } catch (error: Exception) {
                SlotLog.w("Slot", "Arcade: $set.zip couldn't be brought beside the game", error)
            }
        }
    }

    /** Its copy in the ROM cache, the same as when it is played itself. */
    private fun copy(context: Context, cache: File, uri: Uri): File {
        val digest = GameKeys.digest(uri.toString())
        val target = File(cache, "$digest.${Systems.NEOGEO_SET}")
        val stamp = RomCacheStamp.of(context, uri)
        RomCacheStamp.dropStale(cache, digest, Systems.NEOGEO_SET, stamp)
        if (!target.isFile || target.length() < RomSource.MIN_ROM_BYTES) {
            val temp = File(cache, "$digest.part.tmp")
            try {
                context.contentResolver.openInputStream(uri)?.use { RomSource.copyNeoGeoSet(it, temp) }
                    ?: error("Cannot read it")
                RomCacheStamp.write(cache, digest, Systems.NEOGEO_SET, stamp)
                check(temp.renameTo(target)) { "Cannot cache it" }
            } finally { temp.delete() }
        }
        RomWarmCache.played(target)
        return target
    }
}
