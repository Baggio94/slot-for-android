package fyi.slot.konkr

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.SystemClock
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.PREFS
import fyi.slot.konkr.MainActivity.Companion.TAG
import fyi.slot.konkr.TexturePacks.End
import fyi.slot.konkr.TexturePacks.Folder
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/* The HD textures' windows: before an N64 game (TextureOffer), on the game
 * loader's thread, where the launch waits for the answer or the pack; and
 * on Nintendo 64 > HD Textures (TextureShelf), on the page's own. */

private const val TEXTURES_NEVER = "textures_never"
/** With the game's ident after it: the version its player didn't want. */
private const val TEXTURES_KEPT = "textures_kept_"

/**
 * Offers [rom]'s HD texture pack when the catalog has one it lacks. False:
 * the player went back to the shelf. A game without a pack costs nothing:
 * neither the folder nor the network is looked at.
 */
internal fun MainActivity.offerTextures(rom: File, core: String, filename: String, uri: String): Boolean {
    val packs = TexturePacks.catalog(this)
    if (packs.isEmpty()) return true
    val ident = N64Textures.identOf(rom) ?: return true
    val pack = packs.firstOrNull { it.ident == ident } ?: return true
    val prefs = getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    val refused = prefs.getStringSet(TEXTURES_NEVER, null).orEmpty()
    // Offline, there is nothing to offer: the game starts.
    if (ident in refused || !online()) return true
    val title = shelfTitle(filename).ifEmpty { pack.title }
    val windows = TextureWindows(this, title, launching = true)
    val table = TextureTable(this, pack, windows, shown = { nativeTexturesOn(uri) }) {
        prefs.edit().putStringSet(TEXTURES_NEVER, refused + ident).apply()
    }
    FrontendLaunch.question = FrontendLaunch.Question(filename, windows::cancel)
    return try {
        val plays = try {
            TextureOffer.run(pack, core, never = false, table)
        } catch (error: InterruptedException) {
            throw error
        } catch (error: Exception) {
            // Textures never keep a game from starting.
            SlotLog.w(TAG, "HD textures not offered", error)
            true
        }
        // Black before the last window goes: no shelf in between.
        if (plays && windows.asked) nativeLaunchAnswered()
        plays
    } finally {
        FrontendLaunch.question = null
        table.close()
    }
}

private fun shelfTitle(filename: String) = Systems.titleOf(filename).substringBefore(" (").trim()

/** What Nintendo 64 > HD Textures lists, and its windows, one at a time. */
internal object TexturesPage {
    private val worker = java.util.concurrent.Executors.newSingleThreadExecutor { task ->
        Thread(task, "slot-textures-page").apply { isDaemon = true }
    }
    private var entries = emptyList<TextureShelf.Entry>()

    fun refresh(activity: MainActivity) = worker.execute { push(activity) }

    /** The packs published since, once a day (TextureCatalog). */
    fun readList(activity: MainActivity) = worker.execute {
        TextureCatalog.refresh(activity.applicationContext, System.currentTimeMillis()) {
            activity.online() && activity.libraryHas(Systems.N64)
        }
    }

    /** A on the row of [ident]; the page waits (ExternalReturn). */
    fun open(activity: MainActivity, ident: String) = worker.execute {
        try {
            val entry = entries.firstOrNull { it.ident == ident } ?: return@execute
            val table = PageTable(activity, entry)
            try { TextureShelf.open(entry, table) } finally { table.close() }
        } catch (error: Exception) {
            SlotLog.w(TAG, "HD textures page", error)
        } finally {
            push(activity)
            activity.nativeExternalReturn()
        }
    }

    private fun push(activity: MainActivity) {
        entries = try { list(activity) } catch (error: Exception) {
            SlotLog.w(TAG, "HD textures not listed", error)
            emptyList()
        }
        val json = org.json.JSONArray()
        entries.forEach {
            json.put(org.json.JSONObject().put("id", it.ident).put("title", it.title).put("value", it.value))
        }
        activity.nativeTexturesList(json.toString())
    }

    private fun list(activity: MainActivity): List<TextureShelf.Entry> {
        val root = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .getString(MainActivity.ROM_ROOT, null)?.let(android.net.Uri::parse)
        val library = org.json.JSONArray(root?.let(activity::cachedLibraryGames) ?: "[]")
        val games = (0 until library.length()).mapNotNull { i ->
            val game = library.optJSONObject(i)?.takeIf { it.optString("platform") == Systems.N64 } ?: return@mapNotNull null
            val ident = N64Textures.identOfTitle(game.optString("home_title")) ?: return@mapNotNull null
            val uri = game.optString("uri")
            val name = game.optString("filename")
            TextureShelf.Game(uri, shelfTitle(name).ifEmpty { game.optString("title") }, ident,
                Systems.coreFolder(activity.nativeCoreForUri(uri), game.optString("rom_ext").ifEmpty { name.substringAfterLast('.') }))
        }
        return TextureShelf.list(TexturePacks.catalog(activity), games,
            activity.textureFiles().map { TextureShelf.Stored(it.name, it.size) }, activity::nativeTexturesOn)
    }
}

private fun MainActivity.libraryHas(platform: String): Boolean {
    val root = getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(MainActivity.ROM_ROOT, null) ?: return false
    val library = org.json.JSONArray(cachedLibraryGames(android.net.Uri.parse(root)) ?: return false)
    return (0 until library.length()).any { library.optJSONObject(it)?.optString("platform") == platform }
}

/** UI action 105: the page's requests, in order. */
internal fun MainActivity.texturesCommands() {
    while (true) {
        val command = nativeTexturesCommand() ?: return
        if (command == "refresh") TexturesPage.refresh(this)
        else if (command.startsWith("open:")) TexturesPage.open(this, command.removePrefix("open:"))
    }
}

/** The packs' folder's files, none without a folder. */
private fun MainActivity.textureFiles(): List<FolderChild> {
    val (tree, folder) = slotFolder.textures(N64Textures.SYSTEM) ?: return emptyList()
    return SafSide(this, tree, folder).children(folder).filter { !it.dir }
}

/** Those of [names] go; false: one couldn't. */
private fun MainActivity.deleteTextures(names: Collection<String>): Boolean {
    val (tree, folder) = slotFolder.textures(N64Textures.SYSTEM) ?: return false
    var whole = true
    SafSide(this, tree, folder).children(folder).filter { !it.dir && it.name in names }.forEach {
        whole = try {
            android.provider.DocumentsContract.deleteDocument(contentResolver,
                android.provider.DocumentsContract.buildDocumentUriUsingTree(tree, it.id))
        } catch (error: Exception) { SlotLog.w(TAG, "HD textures: ${it.name} stays", error); false } && whole
    }
    return whole
}

private fun MainActivity.online(): Boolean {
    val manager = getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return false
    return manager.getNetworkCapabilities(manager.activeNetwork)
        ?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) == true
}

private class TextureTable(private val activity: MainActivity, private val pack: TexturePacks.Pack,
                           private val windows: TextureWindows, private val shown: () -> Boolean = { true },
                           private val refuse: () -> Unit) : TextureOffer.Table {
    private val slotFolder get() = activity.slotFolder

    fun close() = windows.close()

    override fun folder(): Folder = when {
        // Its first copy is under way: the launch says so and waits.
        slotFolder.copyPercent() != null -> Folder.AWAY
        !slotFolder.inUse() -> Folder.NONE
        slotFolder.away() -> Folder.AWAY
        else -> Folder.READY
    }

    override fun place() =
        if (slotFolder.volume() == "primary") TextureOffer.Place.INTERNAL else TextureOffer.Place.CARD

    override fun files(): Map<String, Long> = activity.textureFiles().associate { it.name to it.size }

    override fun came(): Long = sent(activity.textureFiles().firstOrNull { it.name == pack.part }?.size ?: 0L)

    /** What was sent for [written] bytes of the file: whole blocks count. */
    private fun sent(written: Long): Long = pack.offset((written / pack.block).toInt().coerceIn(0, pack.blocks.size))

    override fun card(): Boolean = slotFolder.hasCard()

    /** Never again: what came of it leaves too, it was only taking room. */
    override fun never() {
        refuse()
        dropPart()
    }

    /** Turned off for this game, the textures aren't worth an update. */
    override fun kept(): Boolean = prefs.getString(TEXTURES_KEPT + pack.ident, null) == pack.version || !shown()

    override fun keep() {
        prefs.edit().putString(TEXTURES_KEPT + pack.ident, pack.version).apply()
        dropPart()
    }

    private val prefs get() = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun dropPart() {
        try { activity.deleteTextures(listOf(pack.part)) }
        catch (error: Exception) { SlotLog.w(TAG, "HD textures: the part stays", error) }
    }

    override fun say(message: String) = activity.runOnUiThread {
        if (!activity.isDestroyed) SlotToast.makeText(activity, message, Toast.LENGTH_LONG).show()
    }

    override fun ask(screen: TextureOffer.Screen): TextureOffer.Row? = windows.ask(screen)

    override fun makeFolder(place: TextureOffer.Place): Boolean? {
        close()
        activity.runOnUiThread {
            if (!activity.isDestroyed) slotFolder.chooseOn(place == TextureOffer.Place.CARD)
        }
        var window: TextureWindows.Window? = null
        val since = SystemClock.elapsedRealtime()
        // The picker takes a moment to open; then as long as he wants.
        while (!activity.isDestroyed && (slotFolder.choosing() || SystemClock.elapsedRealtime() - since < 500L)) {
            val percent = slotFolder.copyPercent()
            // slot.'s own question about the folder is on top until it
            // copies: 101 is still being looked at.
            if (percent != null && percent != 101 && window == null) {
                window = windows.Window(TextureOffer.FOLDER_COMING, emptyList(), progress = true)
            }
            window?.show(TextureOffer.folderProgress(percent))
            if (window?.closed() == true) return null
            Thread.sleep(100L)
        }
        return slotFolder.inUse()
    }

    override fun download(): TextureOffer.Result? {
        val window = if (windows.launching) windows.Window(TextureOffer.COMING, listOf(TextureOffer.Row.PAUSE), progress = true)
            else windows.Window(TextureOffer.COMING_PAGE, listOf(TextureOffer.Row.HOLD), progress = true)
        val source = PackDownload(pack)
        kotlin.concurrent.thread(isDaemon = true, name = "slot-textures-stop") {
            window.awaitAnswer(Long.MAX_VALUE)
            source.cancel()
        }
        val at = SystemClock.elapsedRealtime()
        var began = -1L
        var shownAt = 0L
        var written = 0L
        var missing = 0L
        SleepWork.begin(SleepWork.Kind.DOWNLOAD)
        val end = try {
            val (tree, folder) = slotFolder.makeTextures(N64Textures.SYSTEM)
            PackFile(activity, tree, folder, pack).use { file ->
                written = file.size
                missing = TexturePacks.missing(pack, written, file.free())
                TexturePacks.download(pack, source, file, progress = { came ->
                    if (began < 0) began = came
                    val now = SystemClock.elapsedRealtime()
                    if (now - shownAt >= 200L) {
                        shownAt = now
                        window.show(TextureOffer.progress(pack, came, began, now - at))
                    }
                }, stop = { window.closed() || activity.isDestroyed }, wait = window::awaitAnswer).also { end ->
                    if (end != End.DONE) try {
                        written = file.size
                        missing = TexturePacks.missing(pack, written, file.free())
                    } catch (_: java.io.IOException) { /* The file is gone: nothing came. */ }
                }
            }
        } catch (error: InterruptedException) {
            throw error
        } catch (error: Exception) {
            SlotLog.w(TAG, "HD textures not saved", error)
            End.STORAGE
        } finally { SleepWork.end(SleepWork.Kind.DOWNLOAD) }
        window.tell()
        SlotLog.i(TAG, "N64 HD textures: ${pack.file} ${pack.version}, $end after " +
            "${SystemClock.elapsedRealtime() - at} ms")
        // The player's word first, whatever the download came to meanwhile:
        // B is the shelf, the row is the game.
        if (window.closed()) return if (window.row == null) null
            else TextureOffer.Result(End.STOPPED, sent(written), missing)
        return TextureOffer.Result(end, sent(written), missing)
    }

}

/** A row of the page: its pack's windows, and what only the page does. */
private class PageTable private constructor(private val activity: MainActivity, private val entry: TextureShelf.Entry,
                                            private val windows: TextureWindows, private val pack: TextureOffer.Table) :
    TextureOffer.Table by pack, TextureShelf.Table {
    constructor(activity: MainActivity, entry: TextureShelf.Entry) :
        this(activity, entry, TextureWindows(activity, entry.title, launching = false))
    private constructor(activity: MainActivity, entry: TextureShelf.Entry, windows: TextureWindows) :
        this(activity, entry, windows, TextureTable(activity, entry.pack ?: NO_PACK, windows) {})

    fun close() = windows.close()

    override fun online(): Boolean = activity.online()
    override fun turn(on: Boolean) = entry.games.forEach { activity.nativeSetTexturesOn(it.uri, on) }
    override fun delete(): Boolean = activity.deleteTextures(entry.stored.map { it.name })

    override fun allow() {
        val prefs = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val refused = prefs.getStringSet(TEXTURES_NEVER, null).orEmpty()
        if (entry.ident in refused) prefs.edit().putStringSet(TEXTURES_NEVER, refused - entry.ident).apply()
    }

    private companion object {
        /** The player's own pack: nothing of it is ever downloaded. */
        val NO_PACK = TexturePacks.Pack("", "", "", "", "", "", 0L, 1, emptyList())
    }
}

/** The windows over the shelf, one after the other, all of [title]. */
private class TextureWindows(private val activity: MainActivity, private val title: String, val launching: Boolean) {
    /** The window up: it stays until the next one covers it, so the shelf
     *  never shows between two of them. */
    @Volatile private var current: Window? = null
    @Volatile private var cancelled = false
    /** Was there any? */
    @Volatile var asked = false
        private set

    /** B, on this window and any that would follow. */
    fun cancel() {
        cancelled = true
        current?.cancel()
    }

    fun close() { current?.leave(0L); current = null }

    fun ask(screen: TextureOffer.Screen): TextureOffer.Row? {
        val window = Window(screen.message, screen.rows)
        window.await()
        return window.row
    }

    /** One of the windows, made and closed on Android's thread. The time
     *  it stays is the player's, not the launch's (nativeLaunchAsked). */
    inner class Window(message: String, rows: List<TextureOffer.Row>, progress: Boolean = false) {
        private val gone = CountDownLatch(1)
        private val shownAt = SystemClock.elapsedRealtime()
        private var told = 0L
        @Volatile private var dialog: SlotModalDialog? = null
        /** The row chosen; null once closed: B. */
        @Volatile var row: TextureOffer.Row? = null
            private set

        init {
            val before = current
            current = this
            asked = true
            activity.runOnUiThread {
                if (activity.isDestroyed || activity.isFinishing || cancelled) { gone.countDown(); return@runOnUiThread }
                try {
                    val made = SlotModalDialog(activity, "HD TEXTURES", message, path = title,
                        onDismiss = { gone.countDown() })
                    // One answer: the window stays under the next one.
                    rows.forEach { choice -> made.addButton(choice.label) {
                        if (!closed()) { row = choice; gone.countDown() }
                    } }
                    if (progress) { made.addProgress(); made.keepScreenOn() }
                    if (rows.isEmpty()) made.setLegend("B" to "BACK")
                    dialog = made
                    made.show()
                } catch (error: Exception) {
                    SlotLog.e(TAG, "Cannot open the HD textures window", error)
                    gone.countDown()
                }
            }
            before?.leave(COVERED_MS)
        }

        fun cancel() = gone.countDown()

        /** Answered, or closed. */
        fun closed(): Boolean = gone.count == 0L

        /** At most [ms], as a sleep an answer cuts short. */
        fun awaitAnswer(ms: Long) { gone.await(ms, TimeUnit.MILLISECONDS) }

        fun await() {
            while (!gone.await(1L, TimeUnit.SECONDS)) { tell(); if (activity.isDestroyed) return }
            tell()
        }

        fun show(progress: TextureOffer.Progress) {
            tell()
            activity.runOnUiThread { dialog?.setProgress(progress.done, progress.label, progress.left) }
        }

        /** A frontend's game stays dark behind it, however long it takes. */
        fun tell() {
            if (!launching) return
            val spent = SystemClock.elapsedRealtime() - shownAt
            activity.nativeLaunchAsked(spent - told)
            told = spent
        }

        fun leave(afterMs: Long) = activity.runOnUiThread {
            activity.window.decorView.postDelayed({
                if (dialog?.isShowing() == true && !activity.isDestroyed) dialog?.dismiss()
            }, afterMs)
        }
    }

    private companion object {
        /** The next window's fade-in is over: this one is hidden. */
        const val COVERED_MS = 300L
    }
}
