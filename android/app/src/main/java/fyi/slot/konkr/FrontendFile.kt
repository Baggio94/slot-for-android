package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import java.io.File
import org.json.JSONObject

/**
 * A frontend's ROM from outside slot.'s ROM folder, read where it is: by the
 * address the frontend gave, else through a folder the player let slot. read
 * (the ROM folder skips other systems' folders). An address that doesn't end
 * with the file's name (a file manager's `.../file/123`) is copied first:
 * slot. names a game's saves after its file.
 */
internal object FrontendFile {
    private const val DOCUMENTS = "com.android.externalstorage.documents"

    /** The cart of [file] as a scan makes it; null when slot. plays no such
     *  file. Throws when Android doesn't let slot. read it. */
    fun cart(context: Context, file: Uri, name: String): JSONObject? {
        if (!RomLibrary.plays(name)) return null
        val source = listOfNotNull(file, throughFolder(context, file)).firstNotNullOfOrNull { uri ->
            try { uri.takeIf { context.contentResolver.openInputStream(it)?.use { true } == true } }
            catch (_: java.io.IOException) { null } catch (_: SecurityException) { null }
            catch (_: IllegalArgumentException) { null }
        } ?: throw java.io.FileNotFoundException(name)
        val named = source.lastPathSegment.orEmpty().substringAfterLast('/').substringAfterLast(':') == name
        val stamp = RomCacheStamp.of(context, source)
        val uri = if (named && source.scheme == "content") source else copy(context, source, name, stamp?.modified ?: 0L)
        return RomLibrary.handed(context, uri, name, folders(file), stamp?.size ?: -1L, stamp?.modified ?: -1L)
    }

    /** One copy at a time, in the cache. */
    private fun copy(context: Context, source: Uri, name: String, modified: Long): Uri {
        val dir = File(context.cacheDir, "frontend")
        dir.deleteRecursively()
        dir.mkdirs()
        val copy = File(dir, name.replace('/', '_'))
        context.contentResolver.openInputStream(source)?.use { input ->
            copy.outputStream().use { input.copyTo(it, 256 * 1024) }
        } ?: throw java.io.FileNotFoundException(name)
        // The file's own date, so the same one isn't taken for a new version;
        // today's when the frontend doesn't say, so a new one never goes unseen.
        if (modified > 0L) copy.setLastModified(modified)
        return Uri.fromFile(copy)
    }

    /** [file] by a folder the player let slot. read, when it is in one. */
    private fun throughFolder(context: Context, file: Uri): Uri? {
        val id = documentId(file.toString()) ?: return null
        return context.contentResolver.persistedUriPermissions.firstNotNullOfOrNull { grant ->
            val tree = grant.uri.takeIf { grant.isReadPermission && it.authority == DOCUMENTS && DocumentsContract.isTreeUri(it) }
            tree?.takeIf { holds(DocumentsContract.getTreeDocumentId(it), id) }
                ?.let { DocumentsContract.buildDocumentUriUsingTree(it, id) }
        }
    }

    internal fun holds(tree: String, id: String): Boolean =
        id.startsWith(if (tree.endsWith(":")) tree else "$tree/", ignoreCase = true)

    /** An address's %20 and the like read; a % that is the file's own, which
     *  some frontends leave as it is ("100%.gba"), stays (URLDecoder throws). */
    internal fun decoded(address: String): String {
        val bytes = address.toByteArray()
        val out = java.io.ByteArrayOutputStream(bytes.size)
        var at = 0
        while (at < bytes.size) {
            val high = if (bytes[at] == '%'.code.toByte() && at + 2 < bytes.size) digit(bytes[at + 1]) else -1
            val low = if (high >= 0) digit(bytes[at + 2]) else -1
            if (low >= 0) { out.write(high * 16 + low); at += 3 } else { out.write(bytes[at].toInt()); at++ }
        }
        return out.toString("UTF-8")
    }

    private fun digit(byte: Byte): Int = Character.digit(byte.toInt().toChar(), 16)

    /** Where a file is on the handheld (`primary:Download/GBA/x.gba`), from
     *  any app's address of it; null when the address doesn't say. */
    internal fun documentId(address: String): String? {
        val text = decoded(address)
        if ("/document/" in address && DOCUMENTS in address) {
            return decoded(address.substringAfterLast("/document/"))
                .takeIf { ':' in it }
        }
        for (start in listOf("/storage/emulated/0/", "/sdcard/")) {
            if (start in text) return "primary:" + text.substringAfter(start)
        }
        val card = text.substringAfter("/storage/", "")
        return if ('/' in card) card.replaceFirst('/', ':') else null
    }

    private fun folders(file: Uri): List<String> =
        documentId(file.toString())?.substringAfter(':')?.split('/')?.dropLast(1).orEmpty()

    /** The folder a file is in, as the player knows it: `Download/GBA`. */
    fun folderName(file: Uri?): String = file?.let(::folders).orEmpty().joinToString("/")

    /** The picker opens on it. */
    fun folderOf(file: Uri): Uri? = documentId(file.toString())
        ?.let { DocumentsContract.buildDocumentUri(DOCUMENTS, if ('/' in it) it.substringBeforeLast('/') else it.substringBefore(':') + ":") }

    /** Where the game is, and where slot. reads the games. */
    internal fun places(game: String, roms: String?): String =
        (if (game.isEmpty()) "" else "This game is in $game. ") +
            (if (roms == null) "slot. can only start a game from your ROM folder." else "slot. reads the games in $roms.")
}
