package fyi.slot.konkr

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.os.storage.StorageManager
import android.provider.DocumentsContract
import android.widget.Toast
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.UUID
import java.util.concurrent.Executors

/**
 * The slot. folder (slot. 2.5, Library > Choose slot. Folder): a folder the
 * player picks, in the handheld's storage or on a card, that holds a mirror
 * of slot.'s saves, states, settings, favourites, labels and per-game
 * choices (FolderSync.travels), so another handheld picking it gets
 * everything back. ROMs are never copied into it.
 *
 * The private files stay
 * slot.'s working copy: without the card slot. plays as before, and the
 * copy catches up when the folder is back.
 */
/**
 * The id of the folder a file at `path` ("Saves/mGBA/x.srm") goes in, under
 * `root`: each folder on the way is looked up in `known`, else found or made
 * by `make(parent id, name)`, and remembered. It once asked for the folder of
 * "<parent>/x", the same parent again, without end: a new slot. folder with
 * subfolders to write overflowed the stack (2.5.0-beta34, KPA, 18 Nov).
 */
internal fun folderFor(path: String, root: String, known: MutableMap<String, String>,
                       make: (String, String) -> String): String {
    if (!path.contains('/')) return root
    val parent = path.substringBeforeLast('/')
    known[parent]?.let { return it }
    val above = folderFor(parent, root, known, make)
    val id = make(above, parent.substringAfterLast('/'))
    known[parent] = id
    return id
}

/** Android gave `asked` a number because the folder already holds that name:
 *  "Saves" made again is "Saves (1)". */
internal fun numberedCopy(asked: String, given: String): Boolean =
    given.length > asked.length && given.startsWith(asked) && Regex(""" \(\d+\)""").matches(given.substring(asked.length))

/**
 * Whether a folder listed as empty is in fact full. Android may answer that
 * a folder has nothing in it, without an error, while its files are there
 * ("Queried directory is hidden", Odin 3, Android 15): slot. took them for
 * gone and wrote them all again beside them, "Saves (1)", "Labels (2)"... at
 * each launch. A folder it asks for tells the two apart; it is not kept.
 */
internal fun hidesItsFiles(make: (String) -> String, drop: (String) -> Unit): Boolean {
    val given = make("Saves")
    drop(given)
    return numberedCopy("Saves", given)
}

internal class SlotFolder(private val activity: MainActivity) {
    companion object {
        /** Something to keep in [files]: favourites, saves or settings of its
         *  own. Files only: the first start leaves an empty folder for
         *  PICO-8's saves, and each new handheld was asked what to keep. */
        internal fun hasData(files: File): Boolean =
            File(files, "konkr-favorites.json").isFile || File(files, "slot-konkr-settings.json").isFile ||
                File(files, "Saves").walk().any { it.isFile }

        /** Whether the storage a folder chosen through Android lives on is
         *  there: internal always, a card only while mounted. */
        fun volumeMounted(context: android.content.Context, volume: String?): Boolean {
            volume ?: return false
            if (volume == "primary") return true
            return try {
                context.getSystemService(StorageManager::class.java).storageVolumes.any {
                    it.uuid.equals(volume, ignoreCase = true) && it.state == android.os.Environment.MEDIA_MOUNTED
                }
            } catch (_: Exception) { false }
        }

        /** The storage of a folder chosen through Android ("primary", or a card's id). */
        fun volumeOf(tree: Uri): String? = try {
            DocumentsContract.getTreeDocumentId(tree).substringBefore(':', "")
        } catch (_: Exception) { null }

        internal const val TAG = "SlotFolder"
        private const val PREFS = "slot-folder"
        private const val TREE = "tree"
        private const val ROOT = "root"
        private const val ENV = "env"
        const val REQUEST = 4720
        internal const val JSON = "slot.json"
        /** The folder's deletions (FolderSync.Tomb), for every handheld. */
        private const val TOMBS = "deleted.json"
        /** The systems' folders made in CustomCheats/ for the player's files. */
        internal val CHEAT_SYSTEMS = Systems.PLATFORMS
        internal const val CHEAT_README = "CustomCheats/README.txt"
        internal val CHEAT_HELP = ("Your own cheats, in RetroArch's .cht format: put each file in its " +
            "system's folder, named exactly like the game's ROM with .cht at the end, for example " +
            "GBA/Golden Sun (USA).cht. slot. shows them first in the game's Cheats, as My Cheats.\n")
        internal const val OVERLAY_README = "Overlays/README.txt"
        internal val OVERLAY_HELP = ("Your own overlays, as RetroArch's: put them in their system's folder, " +
            "a .png alone or with its .cfg (overlay0_overlay = \"name.png\", and the game's place with " +
            "custom_viewport_x/y/width/height if you have it), the .png beside its .cfg.\n\n" +
            "The .png must have your screen's shape (any size): 3:2 on a KONKR, 16:9 on a 1920x1080 " +
            "screen... Others are not shown. Put one of each shape for handhelds with other screens.\n\n" +
            "Without a viewport, slot. puts the game in the .png's transparent window, at the top of it " +
            "when the window touches the top of the picture.\n\n" +
            "Then choose it in Settings > Systems > the system > Overlay, or in game in Screen, after " +
            "slot.'s own.\n\n" +
            "Each system's folder also gets a list.txt with slot.'s overlays and yours, in the order " +
            "the menus show them (OFF always first): move a line to move it, move it under HIDDEN: " +
            "to hide that overlay, back up to show it again. New overlays are added at the end of " +
            "the shown ones.\n")
        internal const val SHADER_README = "Shaders/README.txt"
        internal const val THEME_README = "Themes/README.txt"
        internal const val TEXTURE_README = "Textures/N64/README.txt"
        internal val TEXTURE_HELP = ("Your N64 HD texture packs, as GLideN64 names them: put the game's " +
            "pack here, for example THE LEGEND OF ZELDA_HIRESTEXTURES.hts (or .htc). slot. reads it " +
            "where it is, without copying it, when the game starts on Mupen64Plus-Next or Joey64.\n")
        internal val THEME_HELP = ("Your own themes: put a theme file here, named like my-theme.toml " +
            "(letters, digits, - and _), and choose it in Settings > Interface > Theme.\n\n" +
            "A theme gives its colours to the pages, the shelf and every shelf's Default wallpaper, " +
            "and must cover every system: slot. says what a file lacks and leaves it out until it is " +
            "complete. How to write one, with an example to copy:\n" +
            "https://github.com/Baggio94/slot-for-android/blob/main/docs/THEMES.md\n")
        internal const val OLD_MENU_PATH = "Settings > Screen > the system"
        internal val SHADER_HELP = ("Your own shaders, in RetroArch's GLSL format: a .glsl file, or a " +
            ".glslp preset with its passes and textures (in folders beside it, never above). " +
            "Shaders made for RetroArch's \"glsl\" driver work as they are; .slang, .slangp and .cg " +
            "don't.\n\n" +
            "CRT holds the home consoles' (NES, Super Nintendo, Mega Drive, Master System, PC Engine, " +
            "Neo Geo), LCD the handhelds' (Game Boy, Game Boy Color, GBA, Game Gear, Neo Geo Pocket, " +
            "WonderSwan, Lynx, PICO-8). Put the .glsl or .glslp right in CRT or LCD, or copy a folder " +
            "of RetroArch's presets there (crt/, handheld/...): its .glslp are listed with the " +
            "folder's name, and the folders they read (blurs/...) go beside it.\n\n" +
            "Then choose it in Settings > Systems > the system > Shader, or in game in Screen, after " +
            "slot.'s own. It replaces slot.'s shader and its LCD Effect, Vignette and Curvature " +
            "(those rows hide while it is on); Frame Blending, Color Correction and Screen Size " +
            "still apply. A preset's parameters take its values, else each shader's defaults.\n\n" +
            "A shader that can't run on this handheld says why, and the game shows without it. One " +
            "that stopped slot. stays off until you change its file.\n\n" +
            "CRT and LCD each get a list.txt with slot.'s shaders and yours, in the order the menus " +
            "show them (OFF always first; each system shows the ones it can use): move a line to " +
            "move it, move it under HIDDEN: to hide that shader, back up to show it again. New " +
            "shaders are added at the end of the shown ones.\n")
        private const val FORMAT = 1
        private const val EXTERNAL = "com.android.externalstorage.documents"
        private const val WRITE_RETRY_MS = 30_000L
    }

    private val prefs get() = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private val worker = Executors.newSingleThreadExecutor()
    private val backupRoot get() = File(activity.filesDir, "SlotFolder/Backups")

    init {
        // Before the first sync or migration, reclaim obsolete snapshots.
        // Never traverse saves, states or the selected external slot folder.
        worker.execute {
            try {
                logBackupCleanup(FolderBackup.cleanup(backupRoot))
            } catch (error: Exception) {
                SlotLog.w(TAG, "Slot folder backup cleanup failed", error)
            }
        }
    }

    private fun logBackupCleanup(result: FolderBackup.Cleanup) {
        SlotLog.i(TAG, "Slot folder backup cleanup: removed=${result.removed} " +
            "reclaimed_bytes=${result.reclaimedBytes} kept=${result.kept ?: "none"} " +
            "interrupted=${result.interrupted} failures=${result.failures}")
    }

    private val baseFile get() = File(File(activity.filesDir, "SlotFolder"), "base.json")
    /** Saves and states removed from the folder by hand, held back until
     *  the player says at the game's launch (SaveDeletes). */
    private val goneFile get() = File(File(activity.filesDir, "SlotFolder"), "gone.txt")
    /** Of those, the ones the player chose to put back. */
    private val restoreFile get() = File(File(activity.filesDir, "SlotFolder"), "restore.txt")
    @Volatile private var warnedMissing = false
    /** The storage the player chose in slot.'s window, for the picker. */
    private var wantedVolume: String? = null

    /** Library's value: 0 none, 1 internal storage, 2 SD card. */
    fun place(): Int {
        val root = prefs.getString(ROOT, null) ?: return 0
        return if (root.startsWith("primary:")) 1 else 2
    }

    private fun tree(): Uri? = prefs.getString(TREE, null)?.let(Uri::parse)

    /** The folder's Textures/<system> (3.6.0), as its tree and document,
     *  when it has one; never made here. */
    fun textures(system: String): Pair<Uri, String>? =
        try { findTextures(system, make = false) } catch (_: Exception) { null }

    /** The same, made if it isn't there: a pack is about to be written. */
    fun makeTextures(system: String): Pair<Uri, String> =
        findTextures(system, make = true) ?: throw IOException("no slot. folder")

    private fun findTextures(system: String, make: Boolean): Pair<Uri, String>? {
        val tree = tree() ?: return null
        val root = rootDoc() ?: return null
        val side = SafSide(activity, tree, root)
        var at = root
        for (name in listOf(N64Textures.FOLDER, system)) {
            at = side.children(at).firstOrNull { it.dir && it.name.equals(name, ignoreCase = true) }?.id
                ?: if (make) side.createDir(at, name) else return null
        }
        return tree to at
    }

    /** Has the player chosen a slot. folder? */
    fun inUse(): Boolean = tree() != null

    /** Its storage isn't in. */
    fun away(): Boolean = tree() != null && !mounted()

    /** Is there an SD card a slot. folder could go on? */
    fun hasCard(): Boolean = removableVolume() != null
    /** The storage the folder is on: `primary`, or the card's id. */
    fun volume(): String? = prefs.getString(ROOT, null)?.substringBefore(':', "")?.takeIf { it.isNotEmpty() }
    private fun rootDoc(): String? = prefs.getString(ROOT, null)

    /** The copy queued and not started yet: 0 none, 1 sending only, 2 both
     *  ways. Asking again while it waits only makes it do more (beta39: on
     *  the KPA, three passes of 10 s each ran one after the other for
     *  nothing after a long one). */
    private val queued = java.util.concurrent.atomic.AtomicInteger(0)
    /** Copies that bring files in, queued or running, whose saves, states,
     *  cheats and game settings aren't settled yet: a launch waits for those
     *  only (beta39), never for labels and pictures behind them. */
    private val launchPending = java.util.concurrent.atomic.AtomicInteger(0)
    @Volatile private var syncRunning = false
    @Volatile private var syncHasChanges = false
    private val saveCopyQueued = java.util.concurrent.atomic.AtomicBoolean(false)

    /** The one copy of the rest on its way (copying, yielding or waiting
     *  for a game to end): a later ask joins it rather than starting another
     *  (3.5.0-beta9: each return to slot. started one, they piled up behind
     *  each other, and a launch waited 9.9 s behind them). */
    private class RestCopy(var pull: Boolean, var announce: Boolean, var again: Boolean = false)
    private val restLock = Any()
    private var restCopy: RestCopy? = null
    /** When the rest was last copied: the next waits REST_GAP_MS after it. */
    @Volatile private var restDoneAt = 0L
    /** When a copy last brought the launch files in from the folder. */
    @Volatile private var pulledAt = 0L

    /** A copy both ways brought the folder in less than [millis] ago: slot.
     *  back to the front needs no other yet (3.5.0-beta11). */
    fun pulledWithin(millis: Long): Boolean =
        pulledAt != 0L && SystemClock.elapsedRealtime() - pulledAt < millis
    private val confirmAfterSync = java.util.concurrent.atomic.AtomicBoolean(false)
    @Volatile private var retryTree: String? = null
    @Volatile private var retryAt = 0L
    /** The next copy follows the card's return: it says so when done (beta41). */
    @Volatile private var confirmNextPull = false
    /** -1 idle, 101 preparing, 0..99 copying, 100 finalizing. */
    @Volatile private var copyAt = -1

    private fun copyStatus(status: Int) {
        copyAt = status
        activity.nativeSetSlotFolderCopy(status)
    }

    private fun clearPreparation() {
        if (copyAt == 101) copyStatus(-1)
    }

    /** Same single worker as sync and old-folder deletion. Show preparation
     * before queueing, and measure its wait separately from the copy. */
    private fun prepareWork(tree: Uri, action: () -> Unit) {
        val requested = SystemClock.elapsedRealtime()
        try {
            worker.execute {
                SlotLog.i(TAG, "Slot folder preparation queued: ${SystemClock.elapsedRealtime() - requested} ms")
                try {
                    action()
                } catch (error: Exception) {
                    SlotLog.w(TAG, "Slot folder preparation failed", error)
                    clearPreparation()
                    ui {
                        activity.nativeExternalReturn()
                        TaskPill.problem(storageProblem(tree, listOf(SlotStorageProblem.describe(error))))
                        toast("Couldn't prepare this slot. folder.")
                    }
                }
            }
        } catch (error: java.util.concurrent.RejectedExecutionException) {
            clearPreparation()
            SlotLog.w(TAG, "Slot folder worker unavailable", error)
        }
    }

    /** The folder's labels are on their way in (3.0.1-beta11): a new handheld
     *  doesn't look for them on the Internet while they're coming. Settled
     *  by the first copy, by the first two-way pass (done or failed), or
     *  after two minutes at most. */
    @Volatile private var artworkIn = false
    private val createdAt = SystemClock.elapsedRealtime()
    fun artworkSettled(): Boolean = copyAt < 0 &&
        (tree() == null || artworkIn || SystemClock.elapsedRealtime() - createdAt > 120_000L)
    private fun artworkArrived() {
        if (artworkIn) return
        artworkIn = true
        ui { activity.folderArtworkIn() }
    }
    fun copyPercent(): Int? = copyAt.takeIf { it >= 0 }

    fun launchFilesPending(): Boolean = launchPending.get() > 0

    /** The launch's own files, asked for first by the copy bringing files in. */
    private val priority = java.util.concurrent.atomic.AtomicReference<FolderSync.Priority?>(null)

    /** The game whose files a copy under way has brought in already, first. */
    @Volatile private var gameIn: FolderSync.GameFiles? = null
    private val firstGame = java.util.concurrent.atomic.AtomicReference<GameToCome?>(null)

    /** The game a frontend opened slot. for, not known yet as the copy it
     *  waits for is asked (sync's `game`): null once known to be none slot.
     *  can look for apart. */
    class GameToCome {
        private val known = java.util.concurrent.CountDownLatch(1)
        @Volatile private var files: FolderSync.GameFiles? = null
        fun found(game: FolderSync.GameFiles?) { files = game; known.countDown() }
        fun get(): FolderSync.GameFiles? {
            known.await(500L, java.util.concurrent.TimeUnit.MILLISECONDS)
            return files
        }
    }

    /** Waits, at most [millis], until this game's own files ([tokens]: see
     *  FolderSync.Priority) have come in: the copy takes them first, the
     *  rest goes on after the launch. True when they have, or when nothing
     *  comes in (3.0.1-beta11: no more launching anyway after 15 s). */
    fun awaitGameFiles(tokens: Set<String>, millis: Long): Boolean {
        if (launchPending.get() == 0) return true
        val want = FolderSync.Priority(tokens)
        priority.set(want)
        try {
            val until = SystemClock.elapsedRealtime() + millis
            while (launchPending.get() > 0 && want.served.count > 0L && gameIn?.has(want) != true) {
                if (SystemClock.elapsedRealtime() >= until) return false
                want.served.await(20L, java.util.concurrent.TimeUnit.MILLISECONDS)
            }
            return true
        } finally { priority.compareAndSet(want, null) }
    }

    /** A copy bringing files in, as the task pill shows it: of the files
     *  the folder brings, how many are in; null when none runs or nothing
     *  comes in (3.0.1-beta12: a push, saves after a game or labels found,
     *  blocks nothing and shows nothing). */
    @Volatile private var syncDone = 0
    @Volatile private var syncTotal = 0
    /** The pass under way was asked for by the player (Refresh Library):
     *  it shows even when nothing comes in, as he waits for it. */
    @Volatile private var syncAsked = false
    fun syncProgress(): IntArray? =
        if (syncRunning && (syncTotal > 0 || syncAsked)) intArrayOf(syncDone, syncTotal) else null

    /** Runs [block] once no game is on (a window, the ROM picker, a reload
     *  never land on a game, beta38). */
    private fun whenFree(block: () -> Unit) {
        if (activity.isDestroyed) return
        if (!activity.nativeIsPlaying()) block()
        else activity.window.decorView.postDelayed({ whenFree(block) }, 2_000L)
    }

    /** Whether the folder's storage is in (Android's volumes only: cheap). */
    private fun mounted(): Boolean = volumeMounted(activity, volume())

    private var wasMounted: Boolean? = null
    private var pullWhenFree = false

    /** Every 2 seconds: the card came back while slot. was open, what changed
     *  in the folder comes in, once no game is on ([canPull]). */
    fun cardCheck(canPull: Boolean) {
        if (tree() == null) { wasMounted = null; pullWhenFree = false; return }
        val now = mounted()
        if (wasMounted == false && now) {
            SlotLog.i(TAG, "Slot folder's card is back")
            retryAt = 0L
            pullWhenFree = true
        }
        wasMounted = now
        if (pullWhenFree && now && canPull) {
            pullWhenFree = false
            confirmNextPull = true
            sync(pull = true)
        }
    }

    // -----------------------------------------------------------------
    // Choosing it

    /** Library > Choose slot. Folder: slot.'s window, then Android's picker. */
    fun choose() {
        copyPercent()?.let { percent ->
            // One copy at a time: the row shows how far it is.
            activity.nativeExternalReturn()
            if (percent != 101) toast(if (percent == 100) "Finalizing your slot. folder…"
                else "Copying to your slot. folder… $percent%")
            return
        }
        val volumes = removableVolume()
        val dialog = SlotModalDialog(activity, "SLOT. FOLDER",
            "Where should slot. keep its own data? Already have a slot. folder from " +
                "another handheld? Pick it to get everything back.",
            onDismiss = { if (!picking) activity.nativeExternalReturn() })
        dialog.addButton("INTERNAL STORAGE") { picking = true; dialog.dismiss(); pick("primary") }
        if (volumes != null) dialog.addButton("SD CARD") { picking = true; dialog.dismiss(); pick(volumes) }
        if (tree() != null) dialog.addButton("NONE") { dialog.dismiss(); stopUsing() }
        picking = false
        dialog.show()
    }
    private var picking = false

    /** The same, its storage chosen in another window (HD textures). */
    fun chooseOn(card: Boolean) {
        val volume = if (card) removableVolume() else "primary"
        if (volume != null && copyPercent() == null) pick(volume)
    }

    /** Android's picker is open, or the folder chosen is being looked at
     *  or copied to. */
    fun choosing(): Boolean = pickerOpen || copyPercent() != null
    @Volatile private var pickerOpen = false

    /** The SD card's volume id, if one is in. */
    private fun removableVolume(): String? = try {
        val storage = activity.getSystemService(StorageManager::class.java)
        storage.storageVolumes.firstOrNull { it.isRemovable &&
            (it.state == android.os.Environment.MEDIA_MOUNTED ||
                it.state == android.os.Environment.MEDIA_MOUNTED_READ_ONLY) }?.uuid
    } catch (_: Exception) { null }

    /** The volume's ("primary" or an SD card's id) slot. folder at its top,
     *  by its own name: slot. or slot, whatever the case (3.5.0-rc4). */
    private fun slotFolderName(volume: String): String? = try {
        val top = if (volume == "primary") android.os.Environment.getExternalStorageDirectory()
            else activity.getSystemService(StorageManager::class.java).storageVolumes
                .firstOrNull { it.uuid == volume }?.directory
        top?.let { topFolder(it, "slot.", "slot") }
    } catch (_: Exception) { null }

    private fun pick(volume: String) {
        wantedVolume = volume
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
            // Right on the slot. folder when the volume has one already
            // (3.5.0-beta22), else at its top, where it is made.
            val existing = slotFolderName(volume).orEmpty()
            putExtra(DocumentsContract.EXTRA_INITIAL_URI, DocumentsContract.buildDocumentUri(EXTERNAL, "$volume:$existing"))
        }
        try {
            SlotToast.makeText(activity, "Pick or create a folder named slot.",
                Toast.LENGTH_LONG).show()
            @Suppress("DEPRECATION")
            activity.startActivityForResult(intent, REQUEST)
            pickerOpen = true
        } catch (error: ActivityNotFoundException) {
            activity.nativeExternalReturn()
            SlotToast.makeText(activity, "Couldn't open the folder picker.", Toast.LENGTH_LONG).show()
        }
    }

    /** NONE (scenario A11): slot. stops copying; the folder stays as it is. */
    private fun stopUsing() {
        prefs.edit().remove(TREE).remove(ROOT).apply()
        activity.nativeSetSlotFolder(0)
        activity.nativeExternalReturn()
        SlotToast.makeText(activity, "Kept on this handheld. Folder untouched.",
            Toast.LENGTH_LONG).show()
    }

    /** The picker's answer (MainActivity.onActivityResult). */
    fun picked(resultCode: Int, data: Intent?) {
        // Closed only once the folder is being looked at: no gap (choosing).
        try { answered(resultCode, data) } finally { pickerOpen = false }
    }

    private fun answered(resultCode: Int, data: Intent?) {
        val uri = data?.data
        if (resultCode != android.app.Activity.RESULT_OK || uri == null) {
            activity.nativeExternalReturn()
            return
        }
        try {
            activity.contentResolver.takePersistableUriPermission(uri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        } catch (error: SecurityException) {
            SlotLog.w(TAG, "No lasting access to the slot folder", error)
            TaskPill.problem(storageProblem(uri, listOf(SlotStorageProblem.describe(error))))
            activity.nativeExternalReturn()
            SlotToast.makeText(activity, "No access to this folder.", Toast.LENGTH_LONG).show()
            return
        }
        // Scenario A7: never a folder slot. already uses for something else.
        if (uri.toString() in activity.otherFolders()) {
            activity.nativeExternalReturn()
            SlotToast.makeText(activity, "Folder already in use. Choose another.", Toast.LENGTH_LONG).show()
            return
        }
        if (copyPercent() != null) {
            activity.nativeExternalReturn()
            return
        }
        // Give immediate feedback even if an earlier deletion or sync still
        // owns the worker. Never begin a second migration in the meantime.
        copyStatus(101)
        activity.nativeExternalReturn()
        prepareWork(uri) { look(uri, DocumentsContract.getTreeDocumentId(uri)) }
    }

    /** What the chosen folder holds decides what happens (scenarios A2-A6). */
    private fun look(tree: Uri, doc: String) {
        val lookedAt = SystemClock.elapsedRealtime()
        val side = SafSide(activity, tree, doc)
        val children = try { side.children(doc) } catch (error: Exception) {
            SlotLog.w(TAG, "Slot folder unreadable", error)
            clearPreparation()
            ui { activity.nativeExternalReturn()
                TaskPill.problem(storageProblem(tree, listOf(SlotStorageProblem.describe(error))))
                toast("Couldn't read this folder.") }
            return
        }
        val json = children.firstOrNull { it.name == JSON }?.let { side.readDoc(it.id) }
            ?.let { try { JSONObject(String(it, Charsets.UTF_8)) } catch (_: Exception) { null } }
        val folderName = side.name(doc)
        // The Rotate took about a minute here once, on a card it had just
        // mounted (beta38): the time it takes, for the next time.
        SlotLog.i(TAG, "Slot folder chosen: read in ${SystemClock.elapsedRealtime() - lookedAt} ms, " +
            "${children.size} entries, ${if (json != null) "a slot folder" else "no slot.json"}")
        when {
            json != null -> {
                if (json.optInt("format", 1) > FORMAT) {
                    // Scenario A8: written by a newer slot.
                    clearPreparation()
                    ui { activity.nativeExternalReturn(); toast("This slot. folder comes from a newer slot. Update slot. first.") }
                    return
                }
                val ours = prefs.getString(ENV, null) == json.optString("env")
                when {
                    ours || !hasData(activity.filesDir) -> use(tree, doc, json, FolderSync.Start.FOLDER_WINS)
                    else -> ui {
                        // Scenario A5: this handheld has its own too.
                        val dialog = SlotModalDialog(activity, "SLOT. FOLDER",
                            "This slot. folder comes from another handheld, and this one has its own saves " +
                                "and settings. Keep only the folder's, or merge both? Files that would be " +
                                "replaced or deleted on this handheld are backed up first.",
                            onDismiss = { if (!chosen) { clearPreparation(); activity.nativeExternalReturn() } })
                        dialog.addButton("CANCEL") { dialog.dismiss() }
                        dialog.addButton("FOLDER ONLY") {
                            chosen = true; dialog.dismiss()
                            prepareWork(tree) { use(tree, doc, json, FolderSync.Start.FOLDER_WINS) }
                        }
                        dialog.addButton("MERGE BOTH") {
                            chosen = true; dialog.dismiss()
                            prepareWork(tree) { use(tree, doc, json, FolderSync.Start.MERGE) }
                        }
                        chosen = false
                        dialog.show()
                    }
                }
            }
            children.isEmpty() || folderName.equals("slot", ignoreCase = true) ->
                use(tree, doc, null, FolderSync.Start.MERGE)
            else -> ui {
                // Scenario A6: a folder with other things in it.
                val dialog = SlotModalDialog(activity, "SLOT. FOLDER",
                    "This folder already holds other files. Create a folder named slot in it?",
                    onDismiss = { if (!chosen) { clearPreparation(); activity.nativeExternalReturn() } })
                dialog.addButton("CANCEL") { dialog.dismiss() }
                dialog.addButton("CREATE SLOT") {
                    chosen = true; dialog.dismiss()
                    prepareWork(tree) {
                        try {
                            val existing = children.firstOrNull { it.dir && it.name.equals("slot", ignoreCase = true) }
                            val child = existing?.id ?: side.createDir(doc, "slot")
                            look(tree, child)
                        } catch (error: Exception) {
                            SlotLog.w(TAG, "Couldn't create the slot folder", error)
                            clearPreparation()
                            ui { activity.nativeExternalReturn()
                                TaskPill.problem(storageProblem(tree, listOf(SlotStorageProblem.describe(error))))
                                toast("Couldn't create the slot. folder.") }
                        }
                    }
                }
                chosen = false
                dialog.show()
            }
        }
    }
    private var chosen = false

    /** Starts using a folder: the first copy, then slot.json. */
    private fun use(tree: Uri, doc: String, json: JSONObject?, start: FolderSync.Start) {
        val old = tree() to rootDoc()
        val first = old.first != tree || old.second != doc
        val prepareStarted = SystemClock.elapsedRealtime()
        val side = SafSide(activity, tree, doc, initialCopy = true)
        // Before touching the private copy or making a backup, test the
        // actual SAF write path rather than trusting a writable-looking URI.
        try {
            checkStorageWritable(tree)
            side.probeWrite()
        } catch (error: Exception) {
            val problem = storageProblem(tree, listOf(SlotStorageProblem.describe(error)))
            SlotLog.w(TAG, "Slot folder write test failed: $problem", error)
            clearPreparation()
            ui { activity.nativeExternalReturn(); TaskPill.problem(problem)
                toast("Couldn't write to this slot. folder. Check its storage and try again.") }
            return
        }
        val probeMs = SystemClock.elapsedRealtime() - prepareStarted
        val backup = FolderBackup.Differential(activity.filesDir, backupRoot)
        val base = if (first) FolderSync.Base() else FolderSync.Base.parse(baseFile.takeIf { it.isFile }?.readText())
        SlotLog.i(TAG, "Slot folder preparation: write probe=${probeMs}ms total=${SystemClock.elapsedRealtime() - prepareStarted}ms")
        // The copy can take minutes (labels): Library shows how far it is,
        // and the menus are free meanwhile (beta38: A did nothing until the
        // copy ended).
        copyStatus(0)
        val copyStarted = SystemClock.elapsedRealtime()
        ui { activity.nativeExternalReturn(); toast("Copying to your slot. folder…") }
        try {
            // This is slot.'s data folder, not a media library. A .nomedia marker
            // avoids unnecessary gallery indexing on providers that honor it.
            side.ensureNoMedia()
            val report = try {
                val tombs = readTombs(side)
                FolderSync.sync(privateSide(backup), FolderSync.OwnFilesInFolder(side), base, if (first) start else FolderSync.Start.SYNC,
                    tombs = tombs, restore = paths(restoreFile), copyProgress = progress(),
                    parallel = tree.authority == EXTERNAL).also {
                    copyStatus(100)
                    if (it.tombsChanged) writeTombs(side, tombs)?.let { error -> it.failures.add(error) }
                    keepGone(it, FolderSync.Scope.ALL)
                    keepTwoSaves(it)
                    if (it.failures.isEmpty()) side.makeCheatFolders()?.let { error -> it.failures.add(error) }
                }
            } catch (error: FolderBackup.Failure) {
                SlotLog.w(TAG, "Slot folder backup failed; unsafe replacement prevented", error)
                val problem = SlotStorageProblem.message(listOf(SlotStorageProblem.describe(error)))
                ui {
                    activity.nativeExternalReturn()
                    TaskPill.problem(problem)
                    toast(if (problem == "NOT ENOUGH SPACE")
                        "Not enough internal storage to protect your data. Migration stopped."
                        else "Couldn't protect this handheld's data. Migration stopped.")
                }
                return
            } catch (error: Exception) {
                SlotLog.w(TAG, "First copy into the slot folder failed", error)
                ui { TaskPill.problem(storageProblem(tree, listOf(SlotStorageProblem.describe(error)))) }
                ui { activity.nativeExternalReturn()
                    toast("Couldn't copy into this folder: ${error.message}") }
                return
            }
            SlotLog.i(TAG, "Slot folder copy: ${report.toFolder} out, ${report.toPrivate} in")
            SlotLog.i(TAG, "Slot folder copy by category (ms): " +
                report.copyNanosByDirectory.entries.joinToString { "${it.key}=${it.value / 1_000_000L}" })
            SlotLog.i(TAG, "Slot folder copy SAF: " + side.copyDiagnostics() +
                " parallel_artwork_matches=${report.parallelArtworkMatches}")
            // Scenario A13: the folder only counts once the copy is complete.
            if (report.failures.isNotEmpty()) {
                SlotLog.w(TAG, "Slot folder copy: " + report.failures.joinToString(" | "))
                ui { TaskPill.problem(storageProblem(tree, report.failures)) }
                ui { activity.nativeExternalReturn()
                    toast(if (SlotStorageProblem.message(report.failures) == "NOT ENOUGH SPACE")
                        "Not enough storage. Migration stopped."
                        else "Some files couldn't be copied. Check the storage and try again.") }
                return
            }
            val env = json?.optString("env")?.takeIf { it.isNotBlank() }
                ?: prefs.getString(ENV, null) ?: UUID.randomUUID().toString()
            try {
                writeJson(SafSide(activity, tree, doc), doc, env, json)
                saveBase(base)
            } catch (error: Exception) {
                SlotLog.w(TAG, "Slot folder metadata not written", error)
                ui { activity.nativeExternalReturn()
                    TaskPill.problem(storageProblem(tree, listOf(SlotStorageProblem.describe(error)))) }
                return
            }
            retryAt = 0L
            prefs.edit().putString(TREE, tree.toString()).putString(ROOT, doc).putString(ENV, env).apply()
            try {
                val cleanup = backup.complete()
                SlotLog.i(TAG, "Slot folder differential backup: files=${backup.count} bytes=${backup.bytes}")
                if (cleanup != null) logBackupCleanup(cleanup)
            } catch (error: Exception) {
                // All originals were journaled before replacement. If the
                // journal cannot be published, retain it and the old backup.
                SlotLog.w(TAG, "Slot folder backup journal retained", error)
            }
            artworkArrived()
            SlotLog.i(TAG, "Slot folder initial copy complete: ${SystemClock.elapsedRealtime() - copyStarted} ms")
            ui {
                activity.nativeSetSlotFolder(place())
                // slot. stays where the player is: the page, or the carousel
                // if they left it; files that came in show once the library
                // is built again behind (beta17, Siham 2026-12-03).
                activity.nativeExternalReturn()
                toast(if (report.changedPrivate) "slot. folder ready: your saves and settings are back."
                    else "slot. folder ready.")
                // The rest never over a game (beta38): the player may have
                // left Library during the copy.
                whenFree {
                    if (report.changedPrivate) activity.nativeReloadAll()
                    // Scenario D1: the ROM folder next to it, if this handheld has
                    // none, then its BIOS folder (3.0.1-beta12).
                    val roms = json?.optString("roms")?.takeIf { it.isNotBlank() }
                    val bios = json?.optString("bios")?.takeIf { it.isNotBlank() }
                    if (roms != null || bios != null) activity.suggestRomFolder(roms, bios)
                    // Scenario A10: the old folder, once the new one is complete.
                    val (oldTree, oldDoc) = old
                    if (first && oldTree != null && oldDoc != null && oldDoc != doc) offerToClear(oldTree, oldDoc)
                }
            }
        } finally {
            backup.close()
            copyStatus(-1)
        }
    }

    private fun writeJson(side: SafSide, doc: String, env: String, old: JSONObject?) {
        val json = (old ?: JSONObject()).put("format", FORMAT).put("env", env)
            .put("device", Build.MANUFACTURER + " " + Build.MODEL)
            .put("written", System.currentTimeMillis())
        activity.romFolderPath()?.let { json.put("roms", it) }
        activity.biosFolderPath()?.let { json.put("bios", it) }
        side.write(JSON, json.toString(2).toByteArray(Charsets.UTF_8))
    }

    private fun offerToClear(tree: Uri, doc: String) {
        val dialog = SlotModalDialog(activity, "OLD SLOT FOLDER",
            "Everything is now in the new slot. folder. Delete the old one's files?")
        dialog.addButton("KEEP IT") { dialog.dismiss() }
        dialog.addButton("DELETE") {
            dialog.dismiss()
            worker.execute {
                try {
                    // This worker also serializes selection and copy. A stale
                    // dialog must never delete the newly reselected folder.
                    if (this@SlotFolder.tree() == tree && rootDoc() == doc) {
                        SlotLog.w(TAG, "Old slot folder deletion skipped: folder is active again")
                        return@execute
                    }
                    val started = SystemClock.elapsedRealtime()
                    SlotLog.i(TAG, "Old slot folder deletion started")
                    SafSide(activity, tree, doc).clear()
                    SlotLog.i(TAG, "Old slot folder deletion complete: ${SystemClock.elapsedRealtime() - started} ms")
                } catch (error: Exception) {
                    SlotLog.w(TAG, "Old slot folder not cleared", error)
                    ui { toast("Couldn't delete the old slot. folder.") }
                }
            }
        }
        dialog.show()
    }

    private fun saveBase(base: FolderSync.Base) {
        baseFile.parentFile?.mkdirs()
        val json = base.toJson()
        // The metadata must still be written whenever any entry changed.
        // An identical base needs no second disk write on a no-op sync.
        if (baseFile.isFile && runCatching { baseFile.readText() == json }.getOrDefault(false)) return
        val temp = File(baseFile.parentFile, "base.json.tmp")
        temp.writeText(json)
        temp.renameTo(baseFile)
    }

    // -----------------------------------------------------------------
    // Keeping it in step

    /**
     * Copies both ways when slot. comes to the front, out of a game (B2, F1):
     * what another handheld changed comes in, then the shelf is built again.
     * [pull] false (during a game, at pause) only sends this one's changes.
     * [game]: its files are looked at first, in the few folders they may be
     * in, and it starts then; the other games' follow (3.5.0: each launch
     * waited for the listing of the whole folder, 97 folders).
     */
    fun sync(pull: Boolean, confirm: Boolean = false, game: GameToCome? = null) {
        if (tree() == null) return
        if (game != null) firstGame.set(game)
        if (confirm) confirmAfterSync.set(true)
        val want = if (pull) 2 else 1
        while (true) {
            val was = queued.get()
            if (was >= want) return
            if (!queued.compareAndSet(was, want)) continue
            if (pull) launchPending.incrementAndGet()
            // One is queued already: it now does this too.
            if (was != 0) return
            break
        }
        try {
            worker.execute {
                val asPull = queued.getAndSet(0) == 2
                val announce = confirmAfterSync.getAndSet(false)
                syncDone = 0; syncTotal = 0; syncHasChanges = false
                syncRunning = true
                val settled = java.util.concurrent.atomic.AtomicBoolean(!asPull)
                val settle = {
                    if (settled.compareAndSet(false, true)) {
                        if (launchPending.decrementAndGet() == 0) priority.get()?.served?.countDown()
                    }
                }
                val toCome = if (asPull) firstGame.getAndSet(null) else null
                var first: FolderSync.GameFiles? = null
                // Persist launch data and conflict choices before release.
                val ok = try {
                    val done = runSync(asPull, scope = FolderSync.Scope.LAUNCH, game = { toCome?.get().also { first = it } })
                    val game = first
                    if (done && game != null) {
                        gameIn = game
                        // Asked already: it starts now.
                        priority.get()?.takeIf(game::has)?.served?.countDown()
                        runSync(asPull, scope = FolderSync.Scope.launchBut(game))
                    } else done
                } finally { gameIn = null; syncRunning = false; settle() }
                if (ok && asPull) pulledAt = SystemClock.elapsedRealtime()
                // Labels come in with the rest: then the Internet's turn.
                if (ok) queueRest(asPull, announce)
                else {
                    if (announce) confirmAfterSync.set(true)
                    if (asPull) artworkArrived()
                }
            }
        } catch (error: Exception) {
            if (queued.getAndSet(0) == 2) launchPending.decrementAndGet()
            SlotLog.w(TAG, "Slot folder copy not queued", error)
        }
    }

    private fun queueRest(pull: Boolean, announce: Boolean) {
        synchronized(restLock) {
            restCopy?.let { copy ->
                copy.pull = copy.pull || pull
                copy.announce = copy.announce || announce
                copy.again = true
                return
            }
            restCopy = RestCopy(pull, announce)
        }
        runRest()
    }

    private fun runRest() {
        // Not back to back: a copy of the rest lists the whole folder (2 s
        // and more) for what has seldom changed (3.5.0-beta11).
        // One the player asked to see confirmed goes at once.
        val asked = synchronized(restLock) { restCopy?.announce == true }
        val wait = restDoneAt + REST_GAP_MS - SystemClock.elapsedRealtime()
        if (!asked && restDoneAt != 0L && wait > 0) {
            ui { activity.window.decorView.postDelayed({ runRest() }, wait) }
            return
        }
        val (pull, announce) = synchronized(restLock) {
            val copy = restCopy ?: return
            copy.again = false
            copy.pull to copy.announce
        }
        queueSecondary(FolderSync.Scope.REST, pull, announce) { ok ->
            // Asked again while it copied: once more, for what came since.
            restDoneAt = SystemClock.elapsedRealtime()
            val pulled = synchronized(restLock) {
                val copy = restCopy
                if (ok && copy?.again == true) null
                else { restCopy = null; copy?.pull ?: pull }
            }
            if (pulled == null) runRest()
            else if (pulled) { artworkArrived(); activity.nativeLooksArrived() }
        }
    }

    /** Artwork never needs to wait for, enumerate or modify saves and states.
     *  [asked]: Refresh Library's own pass, shown as SYNCING throughout. */
    fun syncArtwork(pull: Boolean, asked: Boolean = false, finished: (Boolean) -> Unit = {}) {
        if (tree() == null) { finished(true); return }
        queueSecondary(FolderSync.Scope.ARTWORK, pull, false, asked, finished)
    }

    /** Single writer, with checkpoints before handing over to urgent work. */
    private fun queueSecondary(scope: FolderSync.Scope, pull: Boolean, announce: Boolean,
                               asked: Boolean = false, finished: (Boolean) -> Unit) {
        val expectedTree = tree()
        if (expectedTree == null) { finished(false); return }
        val askedAt = SystemClock.elapsedRealtime()
        lateinit var enqueue: () -> Unit
        // Given way: on again once the game, if one plays, is over.
        fun resumeCopy() {
            if (activity.isDestroyed || tree() != expectedTree) { finished(false); return }
            if (activity.nativeIsPlaying()) activity.window.decorView.postDelayed({ resumeCopy() }, 500L)
            else enqueue()
        }
        enqueue = enqueue@{
            if (activity.isDestroyed || tree() != expectedTree) { finished(false); return@enqueue }
            // What comes in may change the shelf: it waits for the shelf to
            // take it (at the start, the launch's files came first without
            // it, 3.4.0-beta5), 20 s at most, then only sends as before.
            if (pull && !activity.nativeCanRefreshLibrary() && !activity.nativeIsPlaying()
                && SystemClock.elapsedRealtime() - askedAt < 20_000L) {
                activity.window.decorView.postDelayed({ enqueue() }, 300L)
                return@enqueue
            }
            try {
                worker.execute {
                    if (activity.isDestroyed || tree() != expectedTree) { finished(false); return@execute }
                    var yielded = false
                    val shouldYield = { queued.get() != 0 || launchPending.get() > 0 ||
                        saveCopyQueued.get() || activity.nativeIsPlaying() }
                    // Before its listing (2 s and more) too: what it gives
                    // way to doesn't wait behind one (3.5.0-beta9).
                    if (shouldYield()) {
                        ui { activity.window.decorView.postDelayed({ resumeCopy() }, 300L) }
                        return@execute
                    }
                    syncDone = 0; syncTotal = 0; syncHasChanges = false; syncAsked = asked; syncRunning = true
                    val ok = try {
                        runSync(pull && activity.nativeCanRefreshLibrary(), announce = announce, scope = scope,
                            shouldYield = shouldYield, onYield = { yielded = true })
                    } catch (error: Exception) {
                        SlotLog.w(TAG, "Secondary folder copy failed", error); false
                    } finally { syncRunning = false; syncAsked = false }
                    if (yielded && ok) ui { resumeCopy() } else finished(ok)
                }
            } catch (error: Exception) { finished(false) }
        }
        enqueue()
    }

    /** The player's overlays and shaders only (Refresh Library): [finished]
     *  once they are in, to list them. */
    fun syncLooks(finished: (Boolean) -> Unit = {}) {
        if (tree() == null) { finished(true); return }
        queueSecondary(FolderSync.Scope.LOOKS, true, false, false, finished)
    }

    /** A normal in-game save never needs to walk the artwork folders. */
    fun syncSaves() {
        if (tree() == null || !saveCopyQueued.compareAndSet(false, true)) return
        try {
            worker.execute {
                saveCopyQueued.set(false)
                syncDone = 0; syncTotal = 0; syncHasChanges = false; syncRunning = true
                // Below the game's threads while a game plays: copying a big
                // state no longer makes the next game stutter (3.4.0-beta7).
                val tid = android.os.Process.myTid()
                val before = android.os.Process.getThreadPriority(tid)
                android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_BACKGROUND)
                try { runSync(false, scope = FolderSync.Scope.SAVES) }
                catch (error: Exception) { SlotLog.w(TAG, "Save folder copy failed", error) }
                finally {
                    syncRunning = false
                    android.os.Process.setThreadPriority(before)
                }
            }
        } catch (error: Exception) { saveCopyQueued.set(false) }
    }

    private fun runSync(pull: Boolean, launchFilesDone: () -> Unit = {}, announce: Boolean = false,
                        scope: FolderSync.Scope = FolderSync.Scope.ALL,
                        game: () -> FolderSync.GameFiles? = { null },
                        shouldYield: () -> Boolean = { false }, onYield: () -> Unit = {}): Boolean =
        run {
            // Which folder, read when the copy runs: one asked for just
            // before the player chose another went to the old one with the
            // new one's base (2.5.0-beta35: 540 files copied back for nothing).
            val tree = tree() ?: return@run false
            val doc = rootDoc() ?: return@run false
            val beganAt = SystemClock.elapsedRealtime()
            if (retryTree == tree.toString() && SystemClock.elapsedRealtime() < retryAt) {
                // A later normal sync or card reinsert retries; don't hammer
                // the provider while the same storage error persists.
                if (announce) confirmAfterSync.set(true)
                return@run false
            }
            val base = FolderSync.Base.parse(baseFile.takeIf { it.isFile }?.readText())
            // A pause with no local changes needs no expensive SAF listing.
            // A two-way pass on resume/card insertion still checks external edits.
            if (!pull && scope == FolderSync.Scope.ALL && baseFile.isFile && paths(restoreFile).isEmpty()) {
                val local = privateSide().list()
                if (local.keys == base.entries.keys && local.all { (path, meta) ->
                        base.entries[path]?.let { it.privateSize == meta.size && it.privateModified == meta.modified } == true
                    }) return@run true
            }
            val side = SafSide(activity, tree, doc)
            try { checkStorageWritable(tree) } catch (error: Exception) {
                syncFailed(tree, listOf(SlotStorageProblem.describe(error)))
                if (announce) confirmAfterSync.set(true)
                return@run false
            }
            // One fresh root listing for reachability, slot.json and tombs.
            // FolderSync still lists the actual contents afresh before comparing.
            val rootEntries = try {
                side.children(doc).takeUnless { it.isEmpty() && side.hidesItsFiles() }
            } catch (_: Exception) { null }
            if (rootEntries == null) {
                // Scenario E1/E2: the card is away; slot. plays on its copy.
                if (!warnedMissing) {
                    warnedMissing = true
                    ui { toast("slot. folder unavailable: playing from this handheld's copy.") }
                }
                if (announce) confirmAfterSync.set(true)
                return@run false
            }
            warnedMissing = false
            val stranger = side.readJsonEnv(rootEntries)
            if (stranger != null && stranger != prefs.getString(ENV, null)) {
                // Scenario E3: another card's slot folder in the same place.
                SlotLog.w(TAG, "Another slot folder is in place: nothing written")
                return@run false
            }
            val started = SystemClock.elapsedRealtime()
            val launched = game()
            @Suppress("NAME_SHADOWING")
            val scope = launched?.let(FolderSync.Scope::launchOf) ?: scope
            if (launched != null) side.rootJustListed = rootEntries
            val report = try {
                val tombs = readTombs(side, rootEntries)
                if (scope.launch) SlotLog.i(TAG, "Slot folder reached in ${started - beganAt} ms, " +
                    "its deletions read in ${SystemClock.elapsedRealtime() - started} ms")
                FolderSync.sync(privateSide(), FolderSync.OwnFilesInFolder(side), base, pull = pull, tombs = tombs,
                    restore = paths(restoreFile), launchFilesDone = launchFilesDone,
                    progress = { done, total -> syncDone = done; syncTotal = total },
                    scope = scope, changed = { syncHasChanges = true }, shouldYield = shouldYield,
                    // Only a copy bringing the launch files in answers a
                    // launch: a push alone would let it start before them.
                    // Nor does a pass over another game's folders.
                    priority = if (pull && scope.launch) { { priority.get()?.takeIf { launched?.has(it) != false } } }
                        else { { null } }).also {
                    if (it.tombsChanged) writeTombs(side, tombs)?.let { error -> it.failures.add(error) }
                    if (scope == FolderSync.Scope.ALL || scope.launch || scope == FolderSync.Scope.SAVES) { keepGone(it, scope); keepTwoSaves(it) }
                    if (pull && (scope == FolderSync.Scope.ALL || scope == FolderSync.Scope.REST) && !it.yielded && it.failures.isEmpty()) side.makeCheatFolders()?.let { error -> it.failures.add(error) }
                }
            } catch (error: Exception) {
                SlotLog.w(TAG, "Slot folder sync failed", error)
                syncFailed(tree, listOf(SlotStorageProblem.describe(error)))
                if (announce) confirmAfterSync.set(true)
                return@run false
            }
            // Keep completed entries, but never confirm a partial or failed copy.
            saveBase(base)
            if (report.toFolder > 0 || report.toPrivate > 0) {
                try { writeJson(side, doc, prefs.getString(ENV, null) ?: return@run false, side.readJson()) }
                catch (error: Exception) {
                    SlotLog.w(TAG, "slot.json not updated", error)
                    report.failures.add("slot.json: ${SlotStorageProblem.describe(error)}")
                }
            }
            if (report.yielded && report.failures.isEmpty()) {
                SlotLog.i(TAG, "Slot folder (${scope.name}) yielded after ${report.toFolder} out, ${report.toPrivate} in")
                onYield()
            } else if (report.failures.isNotEmpty()) {
                syncFailed(tree, report.failures)
                if (announce) confirmAfterSync.set(true)
            } else {
                retryAt = 0L
                shownProblem = null
                if (pull && (scope == FolderSync.Scope.ALL || scope == FolderSync.Scope.REST) && (announce || confirmNextPull)) TaskPill.confirm("FOLDER UP TO DATE")
                // A push while paused/playing may defer incoming changes.
                // Confirm the whole folder only after a two-way pass.
                if (!pull && announce) confirmAfterSync.set(true)
                if (pull && (scope == FolderSync.Scope.ALL || scope == FolderSync.Scope.REST)) confirmNextPull = false
            }
            if (report.changedShelf) ui { whenFree {
                if (activity.nativeCanRefreshLibrary()) {
                    if (report.shelfOnly) activity.nativeRefreshShelf(report.labelsChanged) else activity.nativeReloadAll()
                }
            } }
            SlotLog.i(TAG, "Slot folder (${scope.name}): ${report.toFolder} out, ${report.toPrivate} in, " +
                "${report.conflicts} conflicts, ${report.removed} removed, " +
                "${report.deletedHere.size} deleted here, ${report.gone.size} held back" +
                (if (report.stale > 0) ", ${report.stale} old files cleared" else "") +
                " in ${SystemClock.elapsedRealtime() - started} ms")
            report.failures.isEmpty()
        }

    // -----------------------------------------------------------------
    // Deletions (SaveDeletes)

    /** slot.'s files, whose saves and states deleted because another
     *  handheld deleted them are kept in a backup, and their RetroArch
     *  copies deleted at the game's next launch. */
    private fun privateSide(backup: FolderBackup.Differential? = null): FolderSync.PrivateSide {
        val files = activity.filesDir
        return object : FolderSync.PrivateSide(files) {
            override fun write(path: String, bytes: ByteArray): FolderSync.Meta {
                activity.aheadGame.letGo()
                backup?.protect(path, bytes)
                return super.write(path, bytes)
            }
            override fun delete(path: String) {
                activity.aheadGame.letGo()
                backup?.protect(path)
                if (SaveDeletes.kindOf(path) != null) {
                    SaveDeletes.retire(files, File(files, path), SaveDeletes.coreOf(path), System.currentTimeMillis())
                    SaveDeletes.markRetroArch(files, path)
                } else {
                    super.delete(path)
                }
            }
        }
    }

    private fun readTombs(side: SafSide, rootEntries: List<FolderChild>? = null): MutableMap<String, FolderSync.Tomb> =
        FolderSync.tombsFromJson(side.readRootText(TOMBS, rootEntries))

    private fun writeTombs(side: SafSide, tombs: Map<String, FolderSync.Tomb>): String? = try {
        side.write(TOMBS, FolderSync.tombsToJson(tombs).toByteArray(Charsets.UTF_8))
        null
    } catch (error: Exception) {
        SlotLog.w(TAG, "Deletions not noted in the slot folder", error)
        "$TOMBS: ${SlotStorageProblem.describe(error)}"
    }

    private fun paths(file: File): Set<String> = try {
        if (file.isFile) file.readLines().filter { it.isNotBlank() }.toSet() else emptySet()
    } catch (_: Exception) { emptySet() }

    private fun writePaths(file: File, paths: Collection<String>) {
        try {
            file.parentFile?.mkdirs()
            if (paths.isEmpty()) file.delete() else file.writeText(paths.joinToString("\n"))
        } catch (error: Exception) {
            SlotLog.w(TAG, "Couldn't keep ${file.name}", error)
        }
    }

    /** What the copy held back is what the launch asks about; what was
     *  put back is no longer to restore. */
    private fun keepGone(report: FolderSync.Report, scope: FolderSync.Scope) {
        val gone = FolderSync.goneAfter(paths(goneFile), report.gone, scope)
        writePaths(goneFile, gone)
        writePaths(restoreFile, paths(restoreFile).filter { it in gone })
    }

    // -----------------------------------------------------------------
    // Two different saves of a game (beta39): the newer one is in place,
    // the player chooses at the game's launch.

    private val twoDir get() = File(File(activity.filesDir, "SlotFolder"), "TwoSaves")

    class TwoSavesFound(val path: String, val key: String, val handheldSetAside: Boolean,
                        val handheldModified: Long, val folderModified: Long)

    private fun keepTwoSaves(report: FolderSync.Report) {
        for (two in report.twoSaves) {
            try {
                twoDir.mkdirs()
                val key = FolderSync.sha1(two.path.toByteArray(Charsets.UTF_8))
                File(twoDir, "$key.srm").writeBytes(two.other)
                File(twoDir, "$key.json").writeText(JSONObject().put("path", two.path)
                    .put("handheldSetAside", two.handheldSetAside).put("handheld", two.handheldModified)
                    .put("folder", two.folderModified).toString(), Charsets.UTF_8)
                SlotLog.i(TAG, "Two saves of ${two.path}: the " +
                    (if (two.handheldSetAside) "folder's" else "handheld's") + " is in place, asked at launch")
            } catch (error: Exception) {
                SlotLog.w(TAG, "Two saves of ${two.path} not kept for the choice", error)
            }
        }
    }

    /** This game's two saves, if a copy met them. */
    fun twoSavesFor(target: RetroArchStorage.Target): TwoSavesFound? {
        if (!twoDir.isDirectory) return null
        val cores = if (target.isGba && target.shareGbaSaves) listOf("mGBA", "gpSP") else listOf(target.saveCore)
        for (core in cores) {
            val path = "Saves/$core/${target.stem}.${Systems.saveExtension(core)}"
            val key = FolderSync.sha1(path.toByteArray(Charsets.UTF_8))
            val json = File(twoDir, "$key.json").takeIf { it.isFile } ?: continue
            return try {
                val j = JSONObject(json.readText(Charsets.UTF_8))
                TwoSavesFound(path, key, j.getBoolean("handheldSetAside"), j.getLong("handheld"), j.getLong("folder"))
            } catch (_: Exception) { null }
        }
        return null
    }

    /** The player's choice: [useSetAside] puts the other save in place, the
     *  one in place kept beside it; the folder follows. */
    fun settleTwoSaves(found: TwoSavesFound, useSetAside: Boolean) {
        val other = File(twoDir, "${found.key}.srm")
        if (useSetAside && other.isFile) {
            val file = File(activity.filesDir, found.path)
            file.takeIf { it.isFile }?.let { File(it.parentFile, it.name + ".before-choice").writeBytes(it.readBytes()) }
            RetroArchStorage.stage(file, other.readBytes())
        }
        other.delete()
        File(twoDir, "${found.key}.json").delete()
        if (useSetAside) sync(pull = false)
    }

    /** Saves and states removed from the folder by hand, still held back. */
    fun gonePaths(): Set<String> = if (tree() == null) emptySet() else paths(goneFile)

    /** PUT IT BACK: these go back into the folder now. */
    fun putBack(paths: Collection<String>) {
        if (paths.isEmpty()) return
        writePaths(restoreFile, paths(restoreFile) + paths)
        sync(pull = false)
    }

    /** DELETE IT: slot.'s copies are gone; the folder follows now. */
    fun deleted(paths: Collection<String>) {
        writePaths(goneFile, paths(goneFile) - paths.toSet())
        sync(pull = false)
    }

    /** The first copy's progress on Library's row, a few times a second. */
    private fun progress(): (Int, Int) -> Unit {
        var shown = -1
        var at = 0L
        return { done, all ->
            val percent = if (all == 0) 99 else (done.toLong() * 100 / all).toInt().coerceAtMost(99)
            val now = android.os.SystemClock.elapsedRealtime()
            if (percent != shown && (now - at >= 250 || percent == 99)) {
                shown = percent
                at = now
                copyStatus(percent)
            }
        }
    }

    private fun ui(block: () -> Unit) = activity.runOnUiThread { if (!activity.isDestroyed) block() }

    /** Android's volume state can lag a filesystem that remounts itself
     *  read-only. Inspect mountinfo when available, but never guess from a
     *  generic provider mkdir failure alone. */
    private fun readOnly(tree: Uri): Boolean {
        val volume = volumeOf(tree)?.takeIf { it != "primary" && it.isNotEmpty() } ?: return false
        val reported = try {
            activity.getSystemService(StorageManager::class.java).storageVolumes.any {
                it.uuid.equals(volume, ignoreCase = true) &&
                    it.state == android.os.Environment.MEDIA_MOUNTED_READ_ONLY
            }
        } catch (_: Exception) { false }
        if (reported) return true
        return try {
            File("/proc/self/mountinfo").useLines { lines ->
                lines.any { SlotStorageProblem.readOnlyMount(it, volume) }
            }
        } catch (_: Exception) { false }
    }

    private fun checkStorageWritable(tree: Uri) {
        if (readOnly(tree)) throw IOException("EROFS: Read-only file system")
        if (!activity.contentResolver.persistedUriPermissions.any {
                it.uri == tree && it.isReadPermission && it.isWritePermission
            }) throw SecurityException("No persistent write access to slot folder")
    }

    private fun storageProblem(tree: Uri, failures: List<String>): String =
        SlotStorageProblem.message(failures, readOnly(tree))

    /** The problem last shown and the files it was about: the same one
     *  again, retried every 30 s, is logged but not shown again until a copy
     *  goes through (3.1.0: "COPY FAILED" kept coming back). */
    @Volatile private var shownProblem: String? = null

    private fun syncFailed(tree: Uri, failures: List<String>) {
        val problem = storageProblem(tree, failures)
        retryTree = tree.toString()
        retryAt = SystemClock.elapsedRealtime() + WRITE_RETRY_MS
        SlotLog.w(TAG, "Slot folder: $problem (${failures.size} failures): " +
            failures.take(8).joinToString(" | "))
        val key = problem + "|" + failures.map { it.substringBefore(": ") }.sorted().joinToString("|")
        if (key == shownProblem) return
        shownProblem = key
        ui { TaskPill.problem(problem) }
    }
    private fun toast(text: String) = SlotToast.makeText(activity, text, Toast.LENGTH_LONG).show()
}

/** Copies of the rest of the slot. folder: at least this far apart. */
private const val REST_GAP_MS = 60_000L
