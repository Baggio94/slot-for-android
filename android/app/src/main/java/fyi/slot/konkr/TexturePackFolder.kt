package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/* A texture pack's two ends (TexturePacks): the network, and its file in
 * the slot. folder's Textures/N64 through Android's document provider. */

/** The pack's bytes from any point: how a cut download goes on. */
internal class PackDownload(pack: TexturePacks.Pack) : TexturePacks.Source {
    private val whole = TexturePacks.whole(pack, ::file)
    @Volatile private var asked: HttpURLConnection? = null

    /** The player stops it: a network that went quiet isn't waited for.
     *  Never on Android's main thread. */
    fun cancel() { asked?.disconnect() }

    override fun open(from: Long): java.io.InputStream = whole.open(from)

    private fun file(url: String, from: Long): java.io.InputStream {
        val connection = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000
            readTimeout = 20_000
            instanceFollowRedirects = true
            setRequestProperty("User-Agent", "slot. for Android")
            // Android would unzip it on its own, and lose count.
            setRequestProperty("Accept-Encoding", "identity")
            if (from > 0) setRequestProperty("Range", "bytes=$from-")
        }
        asked = connection
        try {
            val code = connection.responseCode
            val right = if (from > 0) code == 206 &&
                connection.getHeaderField("Content-Range")?.startsWith("bytes $from-") == true
                else code == 200
            if (!right) throw IOException("texture pack HTTP $code")
            return object : java.io.FilterInputStream(connection.inputStream) {
                override fun close() { connection.disconnect() }
            }
        } catch (error: IOException) {
            connection.disconnect()
            throw error
        }
    }
}

/** [pack]'s file in [folder], a document of [tree], opened for writing. */
internal class PackFile(private val context: Context, private val tree: Uri, private val folder: String,
                        private val pack: TexturePacks.Pack) : TexturePacks.Target, java.io.Closeable {
    private val resolver = context.contentResolver
    private val document: Uri
    private val descriptor: ParcelFileDescriptor

    init {
        val side = SafSide(context, tree, folder)
        val files = side.children(folder).filter { !it.dir }
        // What is left of an older version: its room is wanted back.
        files.filter { it.name != pack.part && it.name.startsWith(pack.file + ".") && it.name.endsWith(TexturePacks.PART) }
            .forEach { try { DocumentsContract.deleteDocument(resolver, uri(it.id)) } catch (_: Exception) { } }
        document = files.firstOrNull { it.name == pack.part }?.let { uri(it.id) }
            ?: DocumentsContract.createDocument(resolver, uri(folder), "application/octet-stream", pack.part)
            ?: throw IOException("couldn't make ${pack.part}")
        descriptor = resolver.openFileDescriptor(document, "rw") ?: throw IOException("couldn't open ${pack.part}")
    }

    private fun uri(id: String): Uri = DocumentsContract.buildDocumentUriUsingTree(tree, id)

    private inline fun <T> io(work: () -> T): T = try { work() } catch (error: ErrnoException) {
        throw IOException(error)
    }

    override val size: Long get() = io { Os.fstat(descriptor.fileDescriptor).st_size }
    override fun free(): Long = io { Os.fstatvfs(descriptor.fileDescriptor).let { it.f_bavail * it.f_frsize } }
    override fun cut(size: Long) = io { Os.ftruncate(descriptor.fileDescriptor, size) }

    override fun add(bytes: ByteArray, count: Int) = io {
        Os.lseek(descriptor.fileDescriptor, 0, OsConstants.SEEK_END)
        // Not closed: that would close the descriptor with it.
        FileOutputStream(descriptor.fileDescriptor).write(bytes, 0, count)
        Os.fsync(descriptor.fileDescriptor)
    }

    override fun finish() {
        close()
        // An update: the version it replaces goes once the new one is whole.
        SafSide(context, tree, folder).children(folder)
            .filter { !it.dir && it.name.equals(pack.file, ignoreCase = true) }.forEach {
                if (!DocumentsContract.deleteDocument(resolver, uri(it.id))) throw IOException("couldn't replace ${pack.file}")
            }
        val renamed = try { DocumentsContract.renameDocument(resolver, document, pack.file) }
            catch (_: Exception) { null }
        if (renamed != null) return
        // Some SD cards' providers refuse a rename (3.1.0): written again
        // under its name, when there is room for both.
        val made = DocumentsContract.createDocument(resolver, uri(folder), "application/octet-stream", pack.file)
            ?: throw IOException("couldn't name ${pack.file}")
        try {
            val input = resolver.openInputStream(document) ?: throw IOException("couldn't read ${pack.part}")
            val copied = input.use { from ->
                (resolver.openOutputStream(made, "wt") ?: throw IOException("couldn't write ${pack.file}"))
                    .use { from.copyTo(it, 1 shl 20) }
            }
            if (copied != pack.size) throw IOException("${pack.file} came out short")
        } catch (error: Exception) {
            try { DocumentsContract.deleteDocument(resolver, made) } catch (_: Exception) { }
            throw error as? IOException ?: IOException(error)
        }
        try { DocumentsContract.deleteDocument(resolver, document) } catch (_: Exception) { }
    }

    /** The part goes: nothing in it, or the player doesn't want the pack after all. */
    override fun discard() {
        close()
        try { DocumentsContract.deleteDocument(resolver, document) } catch (_: Exception) { }
    }

    override fun close() { try { descriptor.close() } catch (_: IOException) { } }
}
