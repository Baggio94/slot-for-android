package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import java.io.File
import java.io.IOException
import java.util.Locale
import java.util.concurrent.Executors

/**
 * Cart share's Android side (the network and the scenes are native,
 * runtime/cart_share.rs): the file of a cart being sent, copied where the
 * native side can read it, and a game received, put in its system's folder
 * of the ROM folder as RomM's downloads are.
 */
internal object CartShare {
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "slot-share-files") }

    /** Copies the cart's file into the cache, under its own name. */
    fun copyRom(activity: MainActivity, uri: String) {
        worker.execute {
            val path = try {
                val source = Uri.parse(uri)
                val name = displayName(activity, source)?.takeIf { plain(it) }
                    ?: throw IOException("No name for $uri")
                val dir = File(activity.cacheDir, "slot-share-out")
                dir.deleteRecursively()
                dir.mkdirs()
                val target = File(dir, name)
                (activity.contentResolver.openInputStream(source) ?: throw IOException("Can't open $uri")).use { input ->
                    target.outputStream().use { input.copyTo(it, 64 * 1024) }
                }
                target.absolutePath
            } catch (error: Exception) {
                SlotLog.w("CartShare", "Cart file not copied for sharing", error)
                ""
            }
            activity.runOnUiThread { if (!activity.isDestroyed) activity.nativeShareRomReady(path) }
        }
    }

    /** Moves a received game into the ROM folder: "<name>.part" first,
     *  named when whole, as RomM's downloads, then onto the shelf. */
    fun importGame(activity: MainActivity, info: String, tree: Uri?) {
        val path = info.substringBefore('\n')
        val platform = info.substringAfter('\n', "")
        worker.execute {
            val saved = try {
                if (tree == null) throw IOException("No ROM folder slot. may write in")
                val file = File(path)
                val name = file.name.takeIf { plain(it) } ?: throw IOException("Unsafe name")
                val (folder, folderName) = systemFolder(activity, tree, platform)
                val resolver = activity.contentResolver
                val existing = childNamed(activity, tree, folder, name)
                val uri = existing ?: run {
                    childNamed(activity, tree, folder, "$name.part")?.let { DocumentsContract.deleteDocument(resolver, it) }
                    val part = DocumentsContract.createDocument(resolver, folder, "application/octet-stream", "$name.part")
                        ?: throw IOException("Couldn't write the game")
                    var whole = false
                    try {
                        (resolver.openOutputStream(part, "w") ?: throw IOException("Couldn't write the game")).use { out ->
                            file.inputStream().use { it.copyTo(out, 64 * 1024) }
                        }
                        whole = true
                    } finally {
                        if (!whole) try { DocumentsContract.deleteDocument(resolver, part) } catch (_: Exception) {}
                    }
                    DocumentsContract.renameDocument(resolver, part, name) ?: throw IOException("Couldn't name the game")
                }
                file.delete()
                RomLibrary.SavedFile(uri, folderName)
            } catch (error: Exception) {
                SlotLog.w("CartShare", "Received game not saved", error)
                null
            }
            activity.runOnUiThread {
                if (activity.isDestroyed) return@runOnUiThread
                if (saved != null) {
                    activity.addDownloadedGames(listOf(saved))
                    activity.nativeShareImported(saved.uri.toString())
                } else activity.nativeShareImported("")
            }
        }
    }

    private fun plain(name: String) = name.isNotBlank() && !name.startsWith(".") &&
        name.none { it == '/' || it == '\\' || it.isISOControl() } && name.length <= 255

    private fun displayName(context: Context, uri: Uri): String? =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: uri.lastPathSegment?.substringAfterLast('/')?.substringAfterLast(':')

    /** The system's folder in the ROM folder, by any of its usual names,
     *  else made; the ROM folder itself when it is that system's folder. */
    private fun systemFolder(context: Context, tree: Uri, platform: String): Pair<Uri, String> {
        val resolver = context.contentResolver
        val rootId = DocumentsContract.getTreeDocumentId(tree)
        val root = DocumentsContract.buildDocumentUriUsingTree(tree, rootId)
        val wanted = Romm.folderNames("", platform)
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
                val name = it.getString(1) ?: continue
                found[name.lowercase(Locale.ROOT)] = it.getString(0)
            }
        }
        // With its name as a scan sees it, as RomM's downloads do.
        wanted.firstOrNull { it in found }?.let {
            return DocumentsContract.buildDocumentUriUsingTree(tree, found.getValue(it)) to it
        }
        val made = DocumentsContract.createDocument(resolver, root, DocumentsContract.Document.MIME_TYPE_DIR, wanted.first())
            ?: throw IOException("Couldn't make the ${wanted.first()} folder")
        return made to wanted.first()
    }

    private fun childNamed(context: Context, tree: Uri, folder: Uri, name: String): Uri? {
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
}
