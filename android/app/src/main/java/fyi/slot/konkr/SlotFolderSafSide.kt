package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import fyi.slot.konkr.SlotFolder.Companion.CHEAT_HELP
import fyi.slot.konkr.SlotFolder.Companion.CHEAT_README
import fyi.slot.konkr.SlotFolder.Companion.CHEAT_SYSTEMS
import fyi.slot.konkr.SlotFolder.Companion.JSON
import fyi.slot.konkr.SlotFolder.Companion.OLD_MENU_PATH
import fyi.slot.konkr.SlotFolder.Companion.OVERLAY_HELP
import fyi.slot.konkr.SlotFolder.Companion.OVERLAY_README
import fyi.slot.konkr.SlotFolder.Companion.SHADER_HELP
import fyi.slot.konkr.SlotFolder.Companion.SHADER_README
import fyi.slot.konkr.SlotFolder.Companion.TAG
import fyi.slot.konkr.SlotFolder.Companion.THEME_HELP
import fyi.slot.konkr.SlotFolder.Companion.THEME_README
import fyi.slot.konkr.SlotFolder.Companion.TEXTURE_HELP
import fyi.slot.konkr.SlotFolder.Companion.TEXTURE_README
import java.io.IOException
import java.util.UUID
import org.json.JSONObject

/* The slot. folder through Android's document provider: reading, writing
 * and listing files in the folder the player picked. */

/** Folders listed at once by [SafSide.list]: the time goes in Android's own
 *  process, which answers up to about fifteen together. */
private const val LISTERS = 8

internal class FolderChild(val id: String, val name: String, val dir: Boolean, val size: Long, val modified: Long)

internal class SafSide(private val context: Context, private val tree: Uri, private val root: String,
              private val initialCopy: Boolean = false) : FolderSync.Side {
    private val resolver = context.contentResolver
    // Read by several threads at once (writeNew), changed by one or more.
    private val dirs = java.util.concurrent.ConcurrentHashMap<String, String>()
    private val failedDirs = HashMap<Pair<String, String>, Exception>()
    private val descriptorChecks = java.util.concurrent.atomic.AtomicInteger()
    private val tempQueries = java.util.concurrent.atomic.AtomicInteger()
    private val listings = java.util.concurrent.atomic.AtomicInteger()

    fun copyDiagnostics(): String =
        "descriptor_checks=${descriptorChecks.get()} temp_metadata_queries=${tempQueries.get()} directory_queries=${listings.get()}"

    fun children(doc: String): List<FolderChild> {
        listings.incrementAndGet()
        val uri = DocumentsContract.buildChildDocumentsUriUsingTree(tree, doc)
        val out = ArrayList<FolderChild>()
        resolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED),
            null, null, null)?.use { c ->
            while (c.moveToNext()) {
                out.add(FolderChild(c.getString(0), c.getString(1) ?: continue,
                    c.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR,
                    if (c.isNull(3)) 0 else c.getLong(3), if (c.isNull(4)) 0 else c.getLong(4)))
            }
        } ?: throw IOException("folder unreadable")
        return out
    }

    fun reachable(): Boolean = try { children(root); true } catch (_: Exception) { false }

    fun ensureNoMedia() {
        try {
            if (children(root).any { it.name == ".nomedia" }) return
            val parent = DocumentsContract.buildDocumentUriUsingTree(tree, root)
            val made = DocumentsContract.createDocument(resolver, parent,
                "application/octet-stream", ".nomedia") ?: return
            // Some document providers append an extension. Do not leave
            // an unexpected marker if the provider cannot name it exactly.
            if (name(DocumentsContract.getDocumentId(made)) != ".nomedia")
                DocumentsContract.deleteDocument(resolver, made)
        } catch (error: Exception) {
            SlotLog.i(TAG, "Optional .nomedia marker unavailable: ${error.message}")
        }
    }

    fun name(doc: String): String =
        resolver.query(DocumentsContract.buildDocumentUriUsingTree(tree, doc),
            arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) c.getString(0) else null
        }.orEmpty()

    fun readDoc(id: String): ByteArray =
        resolver.openInputStream(DocumentsContract.buildDocumentUriUsingTree(tree, id))?.use { it.readBytes() }
            ?: throw IOException("unreadable")

    fun readJson(rootEntries: List<FolderChild>? = null): JSONObject? =
        (rootEntries ?: children(root)).firstOrNull { it.name == JSON }?.let {
            try { JSONObject(String(readDoc(it.id), Charsets.UTF_8)) } catch (_: Exception) { null }
        }
    fun readJsonEnv(rootEntries: List<FolderChild>? = null): String? =
        readJson(rootEntries)?.optString("env")?.takeIf { it.isNotBlank() }

    fun createDir(parent: String, name: String): String {
        val uri = DocumentsContract.createDocument(resolver,
            DocumentsContract.buildDocumentUriUsingTree(tree, parent), DocumentsContract.Document.MIME_TYPE_DIR, name)
            ?: throw IOException("couldn't create $name")
        // Only asked for when the listing doesn't have it: a number means
        // Android hides the folder that is there. Never a copy beside it.
        if (numberedCopy(name, givenName(uri))) {
            DocumentsContract.deleteDocument(resolver, uri)
            throw IOException("Android hides the folder $name")
        }
        return DocumentsContract.getDocumentId(uri)
    }

    /** The name a new document got: the end of its id on this handheld's
     *  own storage, asked for elsewhere. */
    private fun givenName(uri: Uri): String {
        val id = DocumentsContract.getDocumentId(uri)
        return if (tree.authority == "com.android.externalstorage.documents") id.substringAfterLast('/').substringAfterLast(':')
            else name(id)
    }

    /** The slot. folder, listed as empty, still has its files (see [hidesItsFiles]). */
    fun hidesItsFiles(): Boolean {
        val parent = DocumentsContract.buildDocumentUriUsingTree(tree, root)
        var made: Uri? = null
        return hidesItsFiles({ asked ->
            val uri = DocumentsContract.createDocument(resolver, parent, DocumentsContract.Document.MIME_TYPE_DIR, asked)
                ?: throw IOException("couldn't create $asked")
            made = uri
            givenName(uri)
        }, { made?.let { DocumentsContract.deleteDocument(resolver, it) } }).also {
            if (it) SlotLog.w(TAG, "Android hides the slot. folder's files: nothing written")
        }
    }

    override fun list(): Map<String, FolderSync.Meta> = list(FolderSync.Scope.ALL)
    override fun list(scope: FolderSync.Scope): Map<String, FolderSync.Meta> {
        val started = android.os.SystemClock.elapsedRealtime()
        val queriesBefore = listings.get()
        val out = HashMap<String, FolderSync.Meta>()
        dirs.clear(); files.clear(); staleIds.clear(); failedDirs.clear()
        // A level at a time, the level's folders asked for together: one
        // after the other, the first game after slot. started waited 1 to
        // 2 s for the listing of the saves and states (3.4.0-beta5).
        var level = listOf(root to "")
        var top = rootJustListed
        rootJustListed = null
        while (level.isNotEmpty()) {
            val listed = top?.let { listOf(it) } ?: childrenOf(level.map { it.first })
            top = null
            val next = ArrayList<Pair<String, String>>()
            for ((index, parent) in level.withIndex()) for (child in listed[index]) {
                val path = parent.second + child.name
                if (child.dir && path in FolderSync.UNWALKED_DIRS) { staleIds.add(child.id); continue }
                if (child.dir) { dirs[path] = child.id; if (scope == FolderSync.Scope.ALL || scope.descends(path)) next.add(child.id to "$path/") }
                else if (FolderSync.stale(path)) staleIds.add(child.id)
                else if (!child.name.endsWith(".slot-tmp")) {
                    // Every file's id, slot.json's too: written again,
                    // it replaces the old one rather than making
                    // "slot (1).json" beside it (2.5.0-beta35).
                    files[path] = child.id
                    if (path != JSON && scope.includes(path)) out[path] = FolderSync.Meta(child.size, child.modified)
                }
            }
            level = next
        }
        listed = true
        if (scope.launch) SlotLog.i(TAG, "Slot folder listing (${scope.name}): " +
            "${listings.get() - queriesBefore} folders, ${out.size} files in " +
            "${android.os.SystemClock.elapsedRealtime() - started} ms")
        return out
    }

    /** The folder's top, read a few ms ago: the next [list] doesn't ask for
     *  it again while a game waits. */
    var rootJustListed: List<FolderChild>? = null

    /** Each folder's children, in the same order; four asked at once.
     *  A folder that can't be read fails the listing, as one at a time. */
    private fun childrenOf(docs: List<String>): List<List<FolderChild>> {
        if (docs.size == 1) return listOf(children(docs[0]))
        val pool = java.util.concurrent.Executors.newFixedThreadPool(minOf(LISTERS, docs.size))
        try {
            return pool.invokeAll(docs.map { doc -> java.util.concurrent.Callable { children(doc) } }).map {
                try { it.get() } catch (error: java.util.concurrent.ExecutionException) { throw error.cause ?: error }
            }
        } finally { pool.shutdownNow() }
    }
    private val files = java.util.concurrent.ConcurrentHashMap<String, String>()
    override fun alias(path: String, listed: String) { files[listed]?.let { files[path] = it } }
    /** What the last listing found that the folder should no longer hold. */
    private val staleIds = ArrayList<String>()

    override fun dropStale(): Int {
        var dropped = 0
        for (id in staleIds) {
            try {
                if (DocumentsContract.deleteDocument(resolver, DocumentsContract.buildDocumentUriUsingTree(tree, id))) dropped++
            } catch (error: Exception) {
                SlotLog.w(TAG, "An old file stays in the slot folder", error)
            }
        }
        staleIds.clear()
        return dropped
    }
    private var listed = false
    /** Pictures, written straight when new (see write). */
    private val DIRECT = listOf("Labels/", "ArtNames/", "Studio/", "Wallpapers/", "home-real-labels/", "ArtworkHistory/")

    private fun dirOf(path: String): String = folderFor(path, root, dirs) { above, name ->
        val key = above to name
        failedDirs[key]?.let { throw it }
        try {
            // The folder of that name in another letter case is the same
            // one where letter case isn't told apart (internal storage,
            // SD cards): asked to make it, Android made "POKEMINI (1)",
            // "(2)"... each copy, until it refused (3.0.0).
            val here = children(above).filter { it.dir }
            (here.firstOrNull { it.name == name } ?: here.firstOrNull { it.name.equals(name, ignoreCase = true) })
                ?.id ?: createDir(above, name)
        } catch (error: Exception) {
            failedDirs[key] = error
            throw error
        }
    }

    /** One disposable byte, through the exact provider used by sync. */
    fun probeWrite() {
        val parent = DocumentsContract.buildDocumentUriUsingTree(tree, root)
        val name = ".write-${UUID.randomUUID()}.slot-tmp"
        val probe = DocumentsContract.createDocument(resolver, parent,
            "application/octet-stream", name) ?: throw IOException("Cannot create write probe")
        try {
            resolver.openOutputStream(probe, "wt")?.use { it.write(0) }
                ?: throw IOException("Cannot write probe")
        } catch (error: Exception) {
            try { DocumentsContract.deleteDocument(resolver, probe) } catch (_: Exception) {}
            throw error
        }
        check(DocumentsContract.deleteDocument(resolver, probe)) { "Cannot remove write probe" }
    }

    /** A file at the folder's top, as text; null if absent. */
    fun readRootText(name: String, rootEntries: List<FolderChild>? = null): String? = try {
        (rootEntries ?: children(root)).firstOrNull { !it.dir && it.name == name }?.let {
            files[name] = it.id
            String(readDoc(it.id), Charsets.UTF_8)
        }
    } catch (_: Exception) { null }

    /** CustomCheats/ and a folder per system, ready for the player's
     *  .cht files, with a word on how to name them. */
    fun makeCheatFolders(): String? {
        try {
            for (system in CHEAT_SYSTEMS) dirOf("CustomCheats/$system/x")
            val readme = dirOf(CHEAT_README)
            if (children(readme).none { it.name == "README.txt" }) {
                write(CHEAT_README, CHEAT_HELP.toByteArray(Charsets.UTF_8))
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "CustomCheats folders not made", error)
            return "CustomCheats: ${SlotStorageProblem.describe(error)}"
        }
        // The player's own overlays (3.2.3): a folder per system too.
        try {
            for (system in CHEAT_SYSTEMS) dirOf("Overlays/$system/x")
            val readme = dirOf(OVERLAY_README)
            val old = children(readme).firstOrNull { !it.dir && it.name == "README.txt" }
            // 3.2.3-perso10: the first betas' help named the wrong menu.
            if (old == null || String(readDoc(old.id), Charsets.UTF_8).contains(OLD_MENU_PATH)) {
                write(OVERLAY_README, OVERLAY_HELP.toByteArray(Charsets.UTF_8))
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Overlays folders not made", error)
            return "Overlays: ${SlotStorageProblem.describe(error)}"
        }
        // And their own shaders: CRT for the home consoles, LCD for the handhelds.
        try {
            for (family in listOf("CRT", "LCD")) dirOf("Shaders/$family/x")
            val readme = dirOf(SHADER_README)
            val old = children(readme).firstOrNull { !it.dir && it.name == "README.txt" }
            // 3.2.3-perso10: the first betas' help named the wrong menu.
            if (old == null || String(readDoc(old.id), Charsets.UTF_8).contains(OLD_MENU_PATH)) {
                write(SHADER_README, SHADER_HELP.toByteArray(Charsets.UTF_8))
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Shaders folders not made", error)
            return "Shaders: ${SlotStorageProblem.describe(error)}"
        }
        // And the N64's HD texture packs (3.5.0), read where they are.
        try {
            val readme = dirOf(TEXTURE_README)
            if (children(readme).none { !it.dir && it.name == "README.txt" }) {
                write(TEXTURE_README, TEXTURE_HELP.toByteArray(Charsets.UTF_8))
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Textures folder not made", error)
            return "Textures: ${SlotStorageProblem.describe(error)}"
        }
        // And their own themes (3.4).
        try {
            val readme = dirOf(THEME_README)
            if (children(readme).none { !it.dir && it.name == "README.txt" }) {
                write(THEME_README, THEME_HELP.toByteArray(Charsets.UTF_8))
            }
            return null
        } catch (error: Exception) {
            SlotLog.w(TAG, "Themes folder not made", error)
            return "Themes: ${SlotStorageProblem.describe(error)}"
        }
    }

    override fun read(path: String): ByteArray {
        val id = files[path] ?: run { list(); files[path] } ?: throw IOException("missing $path")
        return readDoc(id)
    }

    // Initial artwork batches read this stable index concurrently,
    // never relist or mutate it from a comparison thread.
    override fun readListed(path: String): ByteArray =
        readDoc(files[path] ?: throw IOException("missing listed $path"))

    /** New files in the initial copy only: Android's own provider exposes
     * a regular file descriptor. fstat gives the same file's length
     * without another Binder query; its date still moves as the file is
     * closed, so it is only good for [writeNew]. Existing saves
     * still use the post-close provider check before any replacement.
     * Unknown/pipe descriptors fall back to that check too. */
    private fun writeNewFile(uri: Uri, bytes: ByteArray): FolderSync.Meta? {
        val descriptor = if (initialCopy && tree.authority == "com.android.externalstorage.documents") {
            try { resolver.openFileDescriptor(uri, "wt") }
            catch (_: java.io.FileNotFoundException) { null }
            catch (_: UnsupportedOperationException) { null }
        } else null
        if (descriptor == null) {
            resolver.openOutputStream(uri, "wt")?.use { it.write(bytes) }
                ?: throw IOException("couldn't write the file")
            return null
        }
        return android.os.ParcelFileDescriptor.AutoCloseOutputStream(descriptor).use { output ->
            output.write(bytes)
            output.flush()
            descriptorChecks.incrementAndGet()
            try { android.system.Os.fstat(descriptor.fileDescriptor) } catch (_: android.system.ErrnoException) { null }
                ?.takeIf { android.system.OsConstants.S_ISREG(it.st_mode) }
                ?.let { FolderSync.Meta(it.st_size, it.st_mtim.tv_sec * 1000 + it.st_mtim.tv_nsec / 1_000_000) }
        }
    }

    override fun makeFolders(paths: Collection<String>) = paths.forEach { dirOf(it) }

    override fun writeNew(path: String, bytes: ByteArray): FolderSync.Meta = put(path, bytes, dated = false)

    override fun write(path: String, bytes: ByteArray): FolderSync.Meta = put(path, bytes, dated = true)

    private fun put(path: String, bytes: ByteArray, dated: Boolean): FolderSync.Meta {
        val parent = dirOf(path)
        val name = path.substringAfterLast('/')
        val parentUri = DocumentsContract.buildDocumentUriUsingTree(tree, parent)
        val existing = files[path]
            ?: if (!listed || path.startsWith("Conflicts/")) children(parent).firstOrNull { !it.dir && it.name == name }?.id else null
        // A new label or picture straight under its name: three calls to
        // Android instead of six, the first copy of hundreds of labels
        // took minutes (beta38). Saves, states and settings still go
        // through a temporary file.
        if (existing == null && DIRECT.any { path.startsWith(it) }) {
            val made = DocumentsContract.createDocument(resolver, parentUri, "application/octet-stream", name)
                ?: throw IOException("couldn't write $path")
            val there = try { writeNewFile(made, bytes) } catch (error: Exception) {
                try { DocumentsContract.deleteDocument(resolver, made) } catch (_: Exception) {}
                throw error
            }
            val id = DocumentsContract.getDocumentId(made)
            files[path] = id
            return there?.takeIf { !dated } ?: meta(id) ?: FolderSync.Meta(bytes.size.toLong(), System.currentTimeMillis())
        }
        // Through a temporary file: a cut never leaves half a save.
        val temp = DocumentsContract.createDocument(resolver, parentUri, "application/octet-stream",
            "$name.slot-tmp") ?: throw IOException("couldn't write $path")
        try {
            val there = if (existing == null) writeNewFile(temp, bytes) else {
                resolver.openOutputStream(temp, "wt")?.use { it.write(bytes) }
                    ?: throw IOException("couldn't write $path")
                null
            }
            val checkedSize = if (there != null) there.size else {
                tempQueries.incrementAndGet()
                meta(DocumentsContract.getDocumentId(temp))?.size
            }
            if (checkedSize != null && checkedSize != bytes.size.toLong()) throw IOException("$path came out short")
            if (existing != null) {
                DocumentsContract.deleteDocument(resolver, DocumentsContract.buildDocumentUriUsingTree(tree, existing))
            }
            // Some SD cards' providers refuse the rename: the file is then
            // written under its own name from the bytes in hand, and the
            // temporary one goes (3.1.0). A refused rename used to leave
            // "<name>.slot-tmp" in the folder.
            val renamed = try { DocumentsContract.renameDocument(resolver, temp, name) } catch (_: Exception) { null }
            val placed = renamed ?: run {
                SlotLog.w(TAG, "Slot folder: rename refused for $path, written under its name instead")
                val made = DocumentsContract.createDocument(resolver, parentUri, "application/octet-stream", name)
                    ?: throw IOException("couldn't write $path")
                try {
                    resolver.openOutputStream(made, "wt")?.use { it.write(bytes) } ?: throw IOException("couldn't write $path")
                } catch (error: Exception) {
                    try { DocumentsContract.deleteDocument(resolver, made) } catch (_: Exception) {}
                    throw error
                }
                try { DocumentsContract.deleteDocument(resolver, temp) } catch (_: Exception) {}
                made
            }
            val id = DocumentsContract.getDocumentId(placed)
            files[path] = id
            return there?.takeIf { !dated && renamed != null } ?: meta(id)
                ?: FolderSync.Meta(bytes.size.toLong(), System.currentTimeMillis())
        } catch (error: Exception) {
            try { DocumentsContract.deleteDocument(resolver, temp) } catch (_: Exception) {}
            throw error
        }
    }

    /** One document's size and date. */
    private fun meta(id: String): FolderSync.Meta? =
        resolver.query(DocumentsContract.buildDocumentUriUsingTree(tree, id),
            arrayOf(DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED),
            null, null, null)?.use { c ->
            if (c.moveToFirst()) FolderSync.Meta(if (c.isNull(0)) 0 else c.getLong(0),
                if (c.isNull(1)) 0 else c.getLong(1)) else null
        }

    override fun delete(path: String) {
        val id = files[path] ?: return
        DocumentsContract.deleteDocument(resolver, DocumentsContract.buildDocumentUriUsingTree(tree, id))
        files.remove(path)
    }

    /** Within the card (Saves/Resume, 3.2.0-beta10): Android moves the
     *  file itself, its size and time kept. Null where the provider can't. */
    override fun move(from: String, to: String): FolderSync.Meta? {
        val id = files[from] ?: return null
        val above = from.substringBeforeLast('/', "")
        val source = if (above.isEmpty()) root else dirs[above] ?: return null
        val target = dirOf(to)
        val moved = DocumentsContract.moveDocument(resolver,
            DocumentsContract.buildDocumentUriUsingTree(tree, id),
            DocumentsContract.buildDocumentUriUsingTree(tree, source),
            DocumentsContract.buildDocumentUriUsingTree(tree, target)) ?: return null
        val newId = DocumentsContract.getDocumentId(moved)
        files.remove(from)
        files[to] = newId
        return meta(newId)
    }

    /** Deletes what slot. put in this folder (scenario A10, confirmed). */
    fun clear() {
        if (readJson() == null) return // Not a slot folder: never.
        for (child in children(root)) {
            DocumentsContract.deleteDocument(resolver, DocumentsContract.buildDocumentUriUsingTree(tree, child.id))
        }
    }
}
