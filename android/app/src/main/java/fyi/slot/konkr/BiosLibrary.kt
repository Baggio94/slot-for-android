package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.util.AtomicFile
import java.security.MessageDigest
import java.io.File

/**
 * Safely stages user-owned BIOS into the cores' private libretro system directory.
 * The selected SAF tree is read-only; only known original Slot BIOS names
 * are considered. On its own thread; a launch waits for it ([mayRead]).
 */
internal object BiosLibrary {
    /** Each BIOS slot. takes, by its lower-case name: the name the cores
     *  look for (case matters on Android) and the largest size accepted. */
    private class Kind(val name: String, val max: Int, val platform: String,
                       val valid: (ByteArray) -> Boolean)

    private fun sized(vararg sizes: Int): (ByteArray) -> Boolean = { it.size in sizes }

    /** A Master System BIOS: 8 KB (Japan, 1.3) up to the 256 KB ones with a
     *  built-in game. */
    private val smsBios: (ByteArray) -> Boolean = { it.size in setOf(8_192, 16_384, 32_768,
        65_536, 131_072, 262_144) }

    private val KINDS = listOf(
        Kind("gba_bios.bin", 16_384, Systems.GBA) { it.size == 16_384 && it[0] == 0x18.toByte() },
        Kind("gbc_bios.bin", 2_304, Systems.GBC, sized(2_304)),
        Kind("gb_bios.bin", 256, Systems.GB, sized(256)),
        // Beetle Lynx needs it; Handy uses it when there.
        Kind("lynxboot.img", 512, Systems.LYNX, sized(512)),
        Kind("bios.gg", 1_024, Systems.GG, sized(1_024)),
        Kind("bios_U.sms", 262_144, Systems.SMS, smsBios),
        Kind("bios_E.sms", 262_144, Systems.SMS, smsBios),
        Kind("bios_J.sms", 262_144, Systems.SMS, smsBios),
        // TMSS: Genesis Plus GX reads its first 2 KB and checks "GENESIS OS".
        Kind("bios_MD.bin", 16_384, Systems.MD) { bytes ->
            bytes.size in 2_048..16_384 &&
                String(bytes, 0x120, 10, Charsets.US_ASCII) == "GENESIS OS" },
        Kind("bios.min", 4_096, Systems.POKEMINI, sized(4_096)),
        // The Neo Geo's, from a recent MAME set: neogeo.zip (MVS and
        // Universe BIOS, also FinalBurn Neo's), aes.zip (the AES, Geolith).
        Kind("neogeo.zip", NEOGEO_BIOS_MAX, Systems.NEOGEO, ::isZip),
        Kind("aes.zip", NEOGEO_BIOS_MAX, Systems.NEOGEO, ::isZip),
        // The 64DD's IPL (3.6.0), 4 MB, in any of the N64's byte orders:
        // ParaLLEl N64 boots a .ndd disk with it.
        Kind("64DD_IPL.bin", 4_194_304, Systems.N64) { bytes ->
            bytes.size == 4_194_304 && (bytes[0].toInt() and 0xff) in setOf(0x80, 0x40, 0x27) },
    ) + ArcadeSets.BIOS_SETS.map { Kind("$it.zip", NEOGEO_BIOS_MAX, Systems.ARCADE, ::isZip) }

    /** A Neo Geo BIOS set is a few MB (neogeo.zip with every Universe BIOS),
     *  an arcade board's at most as much. */
    private const val NEOGEO_BIOS_MAX = 16 * 1024 * 1024

    private fun isZip(bytes: ByteArray): Boolean = bytes.size > 22 &&
        bytes[0] == 'P'.code.toByte() && bytes[1] == 'K'.code.toByte() &&
        bytes[2] == 3.toByte() && bytes[3] == 4.toByte()

    private fun kindOf(name: String): Kind? =
        KINDS.firstOrNull { it.name.equals(name, ignoreCase = true) }

    /** The BIOS a system's games can use, including explicitly imported BIOS. */
    fun namesFor(platform: String): List<String> =
        KINDS.filter { it.platform == platform }.map { it.name }

    /** Whether a game of this file type may read something of the BIOS folder:
     *  a BIOS slot. takes there, or the player's own PICO-8. On the N64 only
     *  the 64DD's disks do. */
    fun mayRead(ext: String): Boolean = when (val platform = Systems.platformFor(ext)) {
        null, Systems.PICO8 -> true
        Systems.N64 -> ext.equals("ndd", ignoreCase = true)
        else -> KINDS.any { it.platform == platform }
    }

    /** Download policy only: activation is independently decided by each core. */
    internal val ROMM_AUTO_PLATFORMS = KINDS.map { it.platform }.toSet()

    internal fun automaticNamesFor(platform: String): List<String> =
        if (platform in ROMM_AUTO_PLATFORMS) namesFor(platform) else emptyList()

    /** CRC-32 of every dump known of the small BIOS, as MAME, mGBA and
     *  RetroArch list them. The others have too many good versions (Master
     *  System, Neo Geo) or are read by what they hold (Mega Drive). */
    private val KNOWN_DUMPS = mapOf(
        "gba_bios.bin" to setOf(0x81977335L, 0xa6473709L),
        "gb_bios.bin" to setOf(0x59c8598eL, 0xc2f5cc97L, 0xe6920754L, 0xec8a83b9L, 0x53d0dd63L,
            0x66cc6d94L, 0x908ba8deL, 0x69236128L, 0x783e69c2L),
        "gbc_bios.bin" to setOf(0x41884e46L, 0xe8ef5318L, 0xe95dc95dL, 0xffd6b0f1L, 0x570337eaL),
        "lynxboot.img" to setOf(0x0d973c9dL, 0xe1ffecb6L),
        "bios.gg" to setOf(0x0ebea9d4L),
        "bios.min" to setOf(0xaed3c14dL),
    )

    /** A BIOS of the right size whose bytes no known console has: a bad dump,
     *  or one somebody wrote. Used all the same, and said. */
    internal fun unknownDump(name: String, bytes: ByteArray): Boolean {
        val known = KNOWN_DUMPS[name] ?: return false
        return java.util.zip.CRC32().apply { update(bytes) }.value !in known
    }

    /** What the player should know of a BIOS in their folder: [used] is false
     *  for a file that is not one (a wrong size, a page saved as a file). */
    internal data class Note(val name: String, val used: Boolean, val mark: String)

    /** One sentence for these notes, the files not used first. */
    internal fun sentence(notes: List<Note>): String? {
        val refused = notes.filterNot { it.used }.map { it.name }
        val unknown = notes.filter { it.used }.map { it.name }
        return when {
            refused.size == 1 -> "${refused[0]} isn't a ${systemOf(refused[0])} BIOS: not used."
            refused.isNotEmpty() -> "Not BIOS files, not used: ${refused.joinToString()}."
            unknown.size == 1 -> "${unknown[0]} isn't a known ${systemOf(unknown[0])} BIOS dump. " +
                "Replace it if games don't start."
            unknown.isNotEmpty() -> "Not known BIOS dumps: ${unknown.joinToString()}. " +
                "Replace them if games don't start."
            else -> null
        }
    }

    /** Short system names for "BIOS added: GBA." */
    fun systemOf(name: String): String = when (kindOf(name)?.platform) {
        Systems.GBA -> "GBA"
        Systems.GBC -> "GBC"
        Systems.GB -> "GB"
        Systems.LYNX -> "Lynx"
        Systems.GG -> "Game Gear"
        Systems.SMS -> "Master System"
        Systems.MD -> "Mega Drive"
        Systems.POKEMINI -> "Pokemon mini"
        Systems.NEOGEO -> "Neo Geo"
        Systems.SEGA32X -> "Sega 32X"
        Systems.N64 -> "Nintendo 64"
        Systems.ARCADE -> "arcade"
        else -> name
    }

    /** Check each regional firmware independently. */
    internal fun missingNames(platforms: Set<String>, exists: (String) -> Boolean): Set<String> =
        platforms.flatMapTo(linkedSetOf()) { platform ->
            automaticNamesFor(platform).filterNot(exists).map { it.lowercase(java.util.Locale.ROOT) }
        }

    fun missing(context: Context, platforms: Set<String>): Set<String> {
        val dest = File(context.filesDir, "BIOS")
        return missingNames(platforms) { File(dest, it).isFile }
    }

    internal fun valid(name: String, bytes: ByteArray): Boolean =
        kindOf(name)?.valid?.invoke(bytes) == true

    /** A BIOS from the player's RomM server, kept only where slot. has none:
     *  one already there, from the BIOS folder or anywhere, is never
     *  replaced (Siham 2026-11-17). */
    @Synchronized
    fun addIfMissing(context: Context, name: String, bytes: ByteArray): Boolean {
        val kind = kindOf(name) ?: return false
        if (!kind.valid(bytes)) return false
        val dest = File(context.filesDir, "BIOS").apply { mkdirs() }
        val target = File(dest, kind.name)
        if (target.exists()) return false
        val temp = File(dest, ".${kind.name}.tmp")
        try {
            temp.outputStream().use { out -> out.write(bytes); out.fd.sync() }
            check(temp.renameTo(target)) { "Could not install ${kind.name}" }
        } finally {
            temp.delete()
        }
        return true
    }

    /** A Neo Geo BIOS set found in the ROM folder (neogeo.zip next to the
     *  games, as FinalBurn Neo has it): staged for both cores unless the
     *  BIOS folder gave its own. True when it was written. */
    @Synchronized
    fun stageFromRomFolder(context: Context, uri: Uri, name: String): Boolean {
        val kind = kindOf(name)?.takeIf { it.platform == Systems.NEOGEO } ?: return false
        val owners = context.getSharedPreferences("local-bios-provenance", Context.MODE_PRIVATE)
        if (owners.getString(kind.name, null) != null) return false
        val bytes = context.contentResolver.openInputStream(uri)?.use { stream ->
            val data = ByteArray(kind.max + 1)
            var count = 0
            while (count < data.size) {
                val n = stream.read(data, count, data.size - count)
                if (n < 0) break
                count += n
            }
            data.copyOf(count)
        } ?: return false
        if (bytes.size > kind.max || !kind.valid(bytes)) return false
        val dest = File(context.filesDir, "BIOS").apply { mkdirs() }
        val target = File(dest, kind.name)
        if (target.isFile && target.length() == bytes.size.toLong() &&
            fingerprint(target.readBytes()) == fingerprint(bytes)) return false
        val atomic = AtomicFile(target)
        val stream = atomic.startWrite()
        try {
            stream.write(bytes)
            atomic.finishWrite(stream)
        } catch (error: Exception) {
            atomic.failWrite(stream)
            throw error
        }
        return true
    }

    private fun fingerprint(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it.toInt() and 255) }

    // Only copies known to have been installed from a local folder are
    // removable. An old untracked copy might be a RomM download.
    internal fun canRemove(owned: String?, current: String?, listed: Boolean): Boolean =
        !listed && owned != null && owned == current

    /** The file of the folder and slot.'s copy of it, as they were when the
     *  copy was last checked against it. */
    internal fun seen(document: String, size: Long, modified: Long, copy: File): String? =
        if (size <= 0 || modified <= 0 || !copy.isFile) null
        else "$document|$size|$modified|${copy.length()}|${copy.lastModified()}"

    /** [again]: every file is read, else those that changed since the last
     *  time (reading them all, 0.3 s, held each start from a frontend). */
    @Synchronized
    fun importFrom(context: Context, folder: Uri, allowEmpty: Boolean = false,
                   notes: MutableList<Note> = mutableListOf(), again: Boolean = false): List<String> {
        val resolver = context.contentResolver
        val seen = context.getSharedPreferences("local-bios-seen", Context.MODE_PRIVATE)
        val sources = HashMap<String, Triple<String, Long, Long>>()
        val same = linkedSetOf<String>()
        val found = linkedMapOf<String, ByteArray>()
        val listed = hashSetOf<String>()
        check(SlotFolder.volumeMounted(context, SlotFolder.volumeOf(folder))) { "BIOS volume unavailable" }
        val columns = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED
        )
        val rootId = DocumentsContract.getTreeDocumentId(folder)
        val root = DocumentsContract.buildDocumentUriUsingTree(folder, rootId)
        // An unavailable/deleted tree is not a valid empty BIOS folder.
        val rootReadable = resolver.query(root, arrayOf(DocumentsContract.Document.COLUMN_MIME_TYPE),
            null, null, null)?.use { it.moveToFirst() && it.getString(0) == DocumentsContract.Document.MIME_TYPE_DIR } == true
        check(rootReadable) { "Cannot read selected BIOS folder" }
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(folder, rootId)
        resolver.query(children, columns, null, null, null)?.use { cursor ->
            val idCol = cursor.getColumnIndexOrThrow(columns[0])
            val nameCol = cursor.getColumnIndexOrThrow(columns[1])
            val mimeCol = cursor.getColumnIndexOrThrow(columns[2])
            val sizeCol = cursor.getColumnIndexOrThrow(columns[3])
            val modifiedCol = cursor.getColumnIndexOrThrow(columns[4])
            while (cursor.moveToNext()) {
                if (cursor.getString(mimeCol) ==
                    DocumentsContract.Document.MIME_TYPE_DIR) continue
                val kind = kindOf(cursor.getString(nameCol) ?: continue) ?: continue
                val name = kind.name
                listed.add(name)
                val expected = kind.max
                if (cursor.isNull(sizeCol).not() &&
                    cursor.getLong(sizeCol) > expected.toLong()) {
                    notes.add(Note(name, false, "${cursor.getLong(sizeCol)}"))
                    continue
                }
                val source = Triple(cursor.getString(idCol), cursor.getLong(sizeCol), cursor.getLong(modifiedCol))
                val before = seen(source.first, source.second, source.third, File(context.filesDir, "BIOS/$name"))
                if (!again && before != null && before == seen.getString(name, null)) {
                    same.add(name)
                    continue
                }
                val uri = DocumentsContract.buildDocumentUriUsingTree(
                    folder, cursor.getString(idCol)
                )
                val bytes = resolver.openInputStream(uri)?.use { stream ->
                    // Android 12 compatibility: bounded read, no Java 9
                    // InputStream.readNBytes API dependency.
                    val data = ByteArray(expected + 1)
                    var count = 0
                    while (count < data.size) {
                        val n = stream.read(data, count, data.size - count)
                        if (n < 0) break
                        if (n == 0) continue
                        count += n
                    }
                    data.copyOf(count)
                } ?: error("Cannot read BIOS $name")
                if (bytes.size > expected || !kind.valid(bytes)) {
                    notes.add(Note(name, false, fingerprint(bytes)))
                    continue
                }
                // Looked at each time, for what is said of it (biosNote).
                if (unknownDump(name, bytes)) notes.add(Note(name, true, fingerprint(bytes)))
                else sources[name] = source
                found[name] = bytes
                same.remove(name)
            }
        } ?: error("Cannot read selected BIOS folder")

        // The player's own PICO-8 is staged on its own, cached between starts.
        val pico8 = try {
            Pico8Install.importFrom(context, folder)
        } catch (error: Exception) {
            android.util.Log.e("Slot", "PICO-8 staging failed", error)
            false
        }
        require(allowEmpty || found.isNotEmpty() || same.isNotEmpty() || pico8) {
            "No BIOS slot. knows found (gba_bios.bin, gb_bios.bin, gbc_bios.bin, " +
                "lynxboot.img, bios.gg, bios_U.sms, bios_E.sms, bios_J.sms, bios_MD.bin, bios.min, " +
                "neogeo.zip, aes.zip, 64DD_IPL.bin, PICO-8)"
        }
        val dest = File(context.filesDir, "BIOS").apply { mkdirs() }
        check(dest.isDirectory) { "BIOS destination unavailable" }

        val owners = context.getSharedPreferences("local-bios-provenance", Context.MODE_PRIVATE)
        // Never delete when the volume has vanished or the listing failed.
        check(SlotFolder.volumeMounted(context, SlotFolder.volumeOf(folder))) { "BIOS volume unavailable" }
        for ((name, bytes) in found) {
            val target = File(dest, name)
            val incoming = fingerprint(bytes)
            val existing = target.takeIf { it.isFile }?.readBytes()?.let(::fingerprint)
            if (existing != incoming) {
                val atomic = AtomicFile(target)
                val stream = atomic.startWrite()
                try {
                    stream.write(bytes)
                    atomic.finishWrite(stream)
                } catch (error: Exception) {
                    atomic.failWrite(stream)
                    throw error
                }
                check(owners.edit().putString(name, incoming).commit()) { "Could not record BIOS provenance" }
            }
            // Same bytes with no provenance: preserve the legacy/RomM copy
            // rather than silently declaring it folder-owned.
            seen.edit().putString(name, sources[name]?.let { seen(it.first, it.second, it.third, target) }).apply()
        }
        check(SlotFolder.volumeMounted(context, SlotFolder.volumeOf(folder))) { "BIOS volume unavailable" }
        for (kind in KINDS) {
            val name = kind.name
            if (name in same) continue
            val owned = owners.getString(name, null) ?: continue
            val target = File(dest, name)
            val current = target.takeIf { it.isFile }?.readBytes()?.let(::fingerprint)
            if (canRemove(owned, current, name in listed)) {
                check(target.delete()) { "Could not remove BIOS $name" }
                owners.edit().remove(name).commit()
            } else if (owned != current) {
                owners.edit().remove(name).commit()
            }
        }
        return (same + found.keys).toList() + if (pico8) listOf("PICO-8") else emptyList()
    }
}
