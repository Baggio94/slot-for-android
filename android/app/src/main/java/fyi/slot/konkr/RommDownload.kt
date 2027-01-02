package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import fyi.slot.konkr.Romm.Game
import fyi.slot.konkr.Romm.SignedOut
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.URLEncoder
import java.util.Locale

/* Downloading a game into the player's ROM folder, in its system's folder. */

/** The folder for a game's system in the ROM folder: an existing one by
 *  any of its usual names, else made with ES-DE's. The ROM folder itself
 *  when it is that system's folder. With its name as a scan sees it
 *  ("" for the ROM folder itself). */
internal fun Romm.systemFolder(context: Context, tree: Uri, game: Game): Pair<Uri, String> {
    val resolver = context.contentResolver
    val rootId = DocumentsContract.getTreeDocumentId(tree)
    val root = DocumentsContract.buildDocumentUriUsingTree(tree, rootId)
    val wanted = folderNames(game.slug, game.platform)
    resolver.query(root, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst() && (it.getString(0) ?: "").lowercase(Locale.ROOT) in wanted) return root to ""
    }
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, rootId)
    val found = HashMap<String, String>()
    resolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID,
        DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE),
        null, null, null)?.use {
        while (it.moveToNext()) {
            if (it.getString(2) != DocumentsContract.Document.MIME_TYPE_DIR) continue
            found[it.getString(1).lowercase(Locale.ROOT)] = it.getString(0)
        }
    }
    wanted.firstOrNull { it in found }?.let {
        return DocumentsContract.buildDocumentUriUsingTree(tree, found.getValue(it)) to it
    }
    return (DocumentsContract.createDocument(resolver, root, DocumentsContract.Document.MIME_TYPE_DIR, wanted.first())
        ?: throw IOException("Couldn't make the ${wanted.first()} folder")) to wanted.first()
}

internal fun Romm.childNamed(context: Context, tree: Uri, folder: Uri, name: String): Uri? {
    val id = DocumentsContract.getDocumentId(folder)
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
    context.contentResolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID,
        DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use {
        while (it.moveToNext()) {
            if (it.getString(1).equals(name, ignoreCase = true)) {
                return DocumentsContract.buildDocumentUriUsingTree(tree, it.getString(0))
            }
        }
    }
    return null
}

/** Downloads one game into its system's folder. Written as "<name>.part"
 *  and renamed when whole, so a cut download never shows on the shelf.
 *  The game's file, there already or just saved, for the shelf. */
internal fun Romm.download(context: Context, tree: Uri, game: Game, progress: (Long, Long) -> Unit): RomLibrary.SavedFile {
    val account = account(context) ?: throw SignedOut()
    val (folder, folderName) = systemFolder(context, tree, game)
    // Already there, under its name or the one Android gave it.
    val stored = storedName(game.file)
    (childNamed(context, tree, folder, game.file)
        ?: stored.takeIf { it != game.file }?.let { childNamed(context, tree, folder, it) })
        ?.let { return RomLibrary.SavedFile(it, folderName) }
    for (part in setOf(game.file + ".part", stored + ".part")) {
        childNamed(context, tree, folder, part)?.let {
            DocumentsContract.deleteDocument(context.contentResolver, it)
        }
    }
    val path = "/api/roms/${game.id}/content/" + URLEncoder.encode(game.file, "UTF-8").replace("+", "%20")
    var connection = open(account.server + path, "GET", authorization(context, account))
    connection.readTimeout = 60_000
    try {
        var code = connection.responseCode
        if (code == 401 && account.kind == "oauth") {
            connection.disconnect()
            synchronized(this) { access = null }
            connection = open(account.server + path, "GET", authorization(context, account))
            code = connection.responseCode
        }
        if (code == 401) { signOut(context); throw SignedOut() }
        if (code != 200) throw IOException("RomM download HTTP $code")
        val total = connection.contentLengthLong.takeIf { it > 0 } ?: game.size
        val part = DocumentsContract.createDocument(context.contentResolver, folder,
            "application/octet-stream", game.file + ".part") ?: throw IOException("Couldn't write the ROM")
        var whole = false
        try {
            (context.contentResolver.openOutputStream(part, "w") ?: throw IOException("Couldn't write the ROM")).use { out ->
                copy(connection.inputStream, out, total, progress)
            }
            whole = true
        } finally {
            if (!whole) try { DocumentsContract.deleteDocument(context.contentResolver, part) } catch (_: Exception) {}
        }
        val file = DocumentsContract.renameDocument(context.contentResolver, part, game.file)
            ?: throw IOException("Couldn't name the ROM")
        return RomLibrary.SavedFile(file, folderName)
    } finally {
        connection.disconnect()
    }
}

internal fun Romm.copy(input: InputStream, out: OutputStream, total: Long, progress: (Long, Long) -> Unit) {
    input.use {
        val buffer = ByteArray(64 * 1024)
        var done = 0L
        var told = 0L
        while (true) {
            val n = it.read(buffer)
            if (n < 0) break
            out.write(buffer, 0, n)
            done += n
            if (done - told >= 256 * 1024) { told = done; progress(done, total) }
        }
        progress(done, total)
    }
}

/** How many files a ZIP holds, from the last bytes of it, -1 when they are
 *  no ZIP's end. */
internal fun Romm.filesInZip(tail: ByteArray): Int {
    for (at in tail.size - 22 downTo 0) {
        if (tail[at] == 0x50.toByte() && tail[at + 1] == 0x4b.toByte() && tail[at + 2] == 5.toByte() && tail[at + 3] == 6.toByte())
            return (tail[at + 10].toInt() and 0xff) or ((tail[at + 11].toInt() and 0xff) shl 8)
    }
    return -1
}

/** Whether a version's ZIP leaves its shared files to its original's:
 *  [own], the files only it has, [files], those it holds. */
internal fun Romm.leavesFilesOut(own: Int, files: Int): Boolean = own > 0 && files in 1..own

/** The game of the server's an arcade or Neo Geo version just saved also
 *  reads: its original's, when its own ZIP leaves the files they share out.
 *  Null when it holds everything or the server hasn't it. */
internal fun Romm.originalOf(context: Context, game: Game, saved: Uri, all: Collection<Game>): Game? {
    val (original, own) = when (game.platform) {
        Systems.ARCADE -> {
            val entry = ArcadeSets.all(context)[ArcadeSets.setOf(game.file)] ?: return null
            (if (entry.clone) entry.needs else return null) to entry.own
        }
        Systems.NEOGEO -> (NeoGeoSets.needs(context, game.file).firstOrNull() ?: return null) to
            NeoGeoSets.ownFiles(context, game.file)
        else -> return null
    }
    if (own == 0) return null
    val files = context.contentResolver.openFileDescriptor(saved, "r")?.use { file ->
        java.io.FileInputStream(file.fileDescriptor).channel.use { channel ->
            val tail = java.nio.ByteBuffer.allocate(minOf(channel.size(), 22L + 0xffff).toInt())
            channel.position(channel.size() - tail.capacity())
            while (tail.hasRemaining() && channel.read(tail) >= 0) Unit
            filesInZip(tail.array())
        }
    } ?: return null
    if (!leavesFilesOut(own, files)) return null
    return all.firstOrNull { it.platform == game.platform && it.file.equals("$original.zip", ignoreCase = true) }
}
