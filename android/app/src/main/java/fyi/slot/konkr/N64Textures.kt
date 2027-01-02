package fyi.slot.konkr

import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.system.Os
import java.io.File
import java.util.Locale

/**
 * The N64's HD texture packs (3.5.0), read where the player put them:
 * slot./Textures/N64/<NAME>_HIRESTEXTURES.hts or .htc, GLideN64's own
 * names, as RetroArch's system/Mupen64plus/cache holds them. A pack is
 * often 200 MB to 2 GB: it is never copied (Siham 2026-12-18). When a
 * game starts, its pack is opened through the folder's access and
 * GLideN64's cache folder gets a link to that open file; the core reads
 * it as its own. The native side sees the link and turns HD textures on.
 */
internal object N64Textures {
    const val FOLDER = "Textures"
    const val SYSTEM = "N64"
    private const val MARK = "_HIRESTEXTURES."
    /** The packs' two kinds: streamed (.hts) first, then whole (.htc). */
    private val KINDS = listOf("hts", "htc")

    /** The pack opened for the game running, kept open while it plays. */
    @Volatile private var open: ParcelFileDescriptor? = null

    /** GLideN64's name for a game: its header's 20-byte name in the
     *  console's own byte order, cut at the first NUL, trailing spaces
     *  off, ':' turned to '-' (RSP_Init, TxFilter::init). */
    fun ident(header: ByteArray): String? {
        val bytes = N64Rom.bigEndian(header)
        if (bytes.size < 0x34) return null
        val name = StringBuilder()
        for (i in 0x20 until 0x34) {
            val c = bytes[i].toInt() and 0xff
            if (c == 0) break
            name.append(c.toChar())
        }
        return name.toString().trimEnd(' ').replace(':', '-').takeIf { it.isNotBlank() }
    }

    /** GLideN64's name for the game in [rom], read from its header. */
    fun identOf(rom: File): String? = try {
        rom.inputStream().use { input ->
            val header = ByteArray(0x40)
            var got = 0
            while (got < header.size) {
                val n = input.read(header, got, header.size - got)
                if (n < 0) break
                got += n
            }
            ident(header)
        }
    } catch (_: java.io.IOException) { null }

    /** The pack among [names] for the game GLideN64 calls [ident]: the
     *  .hts first, any letter case. */
    fun packName(names: Collection<String>, ident: String): String? =
        KINDS.firstNotNullOfOrNull { kind ->
            names.firstOrNull { it.equals("$ident$MARK$kind", ignoreCase = true) }
        }

    /** The same name from what the library keeps of a game's header. */
    fun identOfTitle(title: String): String? = title.substringBefore('\u0000').trimEnd(' ')
        .replace(':', '-').takeIf { it.isNotBlank() }

    /** The game a pack's file is for, by its name; null: not a pack. */
    fun identOfPack(name: String): String? =
        if (isPackName(name)) name.dropLast(MARK.length + 3).takeIf { it.isNotBlank() } else null

    /** The link's name GLideN64 opens: [ident] and the pack's kind. */
    fun linkName(ident: String, pack: String): String =
        ident + MARK + pack.substringAfterLast('.').lowercase(Locale.ROOT)

    /** Is this a link slot. made in GLideN64's cache folder? */
    fun isPackName(name: String): Boolean =
        KINDS.any { name.endsWith(MARK + it, ignoreCase = true) }

    /**
     * Links [rom]'s pack, when the slot. folder has one, into
     * <systemDir>/Mupen64plus/cache, after taking every older link away.
     * Returns the pack's name, or null.
     */
    fun link(activity: MainActivity, rom: File, systemDir: File): String? {
        val cache = cache(systemDir)
        release(cache)
        val ident = identOf(rom) ?: return null
        val (tree, folder) = activity.slotFolder.textures(SYSTEM) ?: return null
        val packs = try { SafSide(activity, tree, folder).children(folder).filter { !it.dir } }
            catch (_: Exception) { return null }
        val name = packName(packs.map { it.name }, ident) ?: return null
        val doc = packs.first { it.name == name }
        return try {
            val fd = activity.contentResolver.openFileDescriptor(
                DocumentsContract.buildDocumentUriUsingTree(tree, doc.id), "r") ?: return null
            cache.mkdirs()
            Os.symlink("/proc/self/fd/${fd.fd}", File(cache, linkName(ident, name)).path)
            open = fd
            SlotLog.i(MainActivity.TAG, "N64 HD textures: $name (${doc.size shr 20} MB), read in place")
            name
        } catch (error: Exception) {
            SlotLog.w(MainActivity.TAG, "N64 HD textures not linked: $name", error)
            release(cache)
            null
        }
    }

    /** Another game starts: the last one's pack isn't held open under it. */
    fun close(systemDir: File) = release(cache(systemDir))

    private fun cache(systemDir: File) = File(systemDir, "Mupen64plus/cache")

    /** Takes the links away and closes the pack they led to. */
    private fun release(cache: File) {
        cache.listFiles()?.forEach { file ->
            if (isPackName(file.name) && java.nio.file.Files.isSymbolicLink(file.toPath())) file.delete()
        }
        open?.let { try { it.close() } catch (_: java.io.IOException) { } }
        open = null
    }
}
