package fyi.slot.konkr

import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.provider.OpenableColumns
import fyi.slot.konkr.MainActivity.Companion.TAG

/* A game started by a frontend (ES-DE, Daijisho, Beacon, Cocoon...): the
 * ROM handed over as RetroArch or a standalone emulator takes it, and the
 * way back to that frontend once its cart is out (runtime/frontend.rs). */

internal object FrontendLaunch {
    /** The core a frontend may ask for: mgba, gpsp, gambatte, pokedaisy... */
    const val EXTRA_CORE = "core"
    const val EXTRA_CORE_LONG = "fyi.slot.konkr.extra.CORE"
    /** A library key (`gba/pokemon emerald.gba`), from apps that send one. */
    const val EXTRA_GAME_ID = "fyi.slot.konkr.extra.GAME_ID"
    /** The frontend's file, when a second slot. hands it to the first. */
    const val EXTRA_URI = "fyi.slot.konkr.extra.FRONTEND_URI"
    /** That file's name, and the app that started the game. */
    const val EXTRA_NAME = "fyi.slot.konkr.extra.FRONTEND_NAME"
    const val EXTRA_FROM = "fyi.slot.konkr.extra.FRONTEND_FROM"
    /** How long slot. waits for the save's copies (RetroArch folders,
     *  RomM) before it goes back, its screen dark: they go on in the
     *  background after. Short, so the way back stays smooth. */
    const val COPIES_WAIT_MS = 1_000L
    /** When slot., opened for a frontend's game, reads the ROM folder. */
    const val SCAN_AFTER_MS = 4_000L

    /** The app that started the game, to go back to. */
    @Volatile var returnPackage: String? = null
    /** The frontend was opened from APPS: it still is once it is back, the
     *  slot. button coming back from it (SlotModeService). */
    @Volatile var fromApps = false
    /** slot. left the front since the game started (the slot. button, the
     *  recent apps, sleep): the frontend may no longer be the app below. */
    @Volatile var leftSince = false
    /** Asked, its ROM not handed over yet (MainGameLaunch takes it). */
    val launching = java.util.concurrent.atomic.AtomicBoolean(false)
    /** Since when the way back waits for the save's copies, 0 if it doesn't. */
    @Volatile var leavingSince = 0L
    /** Since when slot. lets the frontend be drawn behind it, 0 if it
     *  doesn't (uncoverFrontend). */
    @Volatile var uncoveredAt = 0L

    /** How long Android and the frontend take to draw it again behind slot.:
     *  Android 14 and later move it in meanwhile, unseen. Shown after 0.35 s,
     *  ES-DE had a white line at its side, the last of that move, and after
     *  0.5 s a thin one still (Odin 3, Retroid Pocket Classic, 2027-01-02). */
    private fun drawnAgainMs(sdk: Int): Long = if (sdk < 34) 100L else 600L
    const val COCOON = "rip.moth.cocoonshell"
    const val ES_DE = "org.es_de.frontend"

    /** What is left of it before slot. may show the frontend. */
    fun hiddenFor(sdk: Int, uncoveredAt: Long, now: Long): Long {
        val all = drawnAgainMs(sdk)
        return (uncoveredAt + all - now).coerceIn(0L, all)
    }

    /** The ROM folder's reading stops meanwhile, for a second and a half at
     *  most: Android was busy with it, the frontend took five times as long
     *  to draw and was seen sliding in (Cocoon, a game left a few seconds
     *  after slot. started; Retroid Pocket Classic, 2027-01-01). */
    fun makesWay(uncoveredAt: Long, now: Long): Boolean = uncoveredAt != 0L && now - uncoveredAt < 1_500L
    fun makeWay() {
        while (makesWay(uncoveredAt, SystemClock.elapsedRealtime())) Thread.sleep(20L)
    }

    /** slot.'s black then fades out over it: gone at once, it was like a
     *  flash, above all on an OLED screen (Odin 3, Siham 2027-01-02). */
    const val FADE_MS = 180L

    /** ES-DE draws nothing until it is in front again: slot. faded out over
     *  black, and ES-DE only came later (Odin 3, 2027-01-02). */
    fun fadesTo(frontend: String?): Boolean = frontend != ES_DE

    /** slot., no longer seen, goes to the back once that is on screen. */
    const val UNSEEN_MS = 50L

    /** slot. is the Home app and the app that started the game can't be
     *  brought back (it has no screen of its own to open, or is gone):
     *  nothing is under slot., and hiding it showed Android's recent apps
     *  on the RG Rotate. The shelf stays. */
    fun staysOnShelf(home: Boolean, broughtBack: Boolean): Boolean = home && !broughtBack

    /** slot. closes, as RetroArch does, rather than wait behind: Cocoon, its
     *  Enhanced device access on, took a slot. left open for the game still
     *  being played. It kept its picture in a corner, and the same game
     *  chosen again showed slot.'s shelf (Retroid Pocket Nova and Odin 3,
     *  2027-01-02). Never the Home app, nor while a save is being copied. */
    fun closes(frontend: String?, home: Boolean, copying: Boolean): Boolean =
        frontend == COCOON && !home && !copying

    /** The game asked for, by its file's name. */
    @Volatile var name = ""
    /** Its file, as the frontend gave it: read itself when the ROM folder
     *  doesn't hold it. */
    @Volatile var file: Uri? = null
    /** Each ask's own number: a file read for the last one is dropped. */
    val serial = java.util.concurrent.atomic.AtomicInteger()
    /** The ROM folder is read again for it. */
    @Volatile var looking = false
    /** The folder picker was opened for it. */
    @Volatile var choosing = false
    /** The window asking for the ROM folder. */
    var folderWindow: SlotModalDialog? = null

    /** The shelf read again holds [name], whatever its case. */
    fun holds(index: String?, name: String): Boolean = index != null && name.isNotBlank() &&
        index.contains("\"filename\":" + org.json.JSONObject.quote(name), ignoreCase = true)

    /** A window about [game]'s textures, up before it starts. */
    class Question(private val game: String, private val close: () -> Unit) {
        /** Another game is asked for: this one goes back to the shelf, or
         *  the new one waited behind the window (it gave up after 30 s). */
        fun asked(name: String) { if (!name.equals(game, ignoreCase = true)) close() }
    }
    @Volatile var question: Question? = null

    /** A ROM handed over: a content:// or file:// address. */
    fun romUri(intent: Intent?): Uri? {
        if (intent == null) return null
        val uri = intent.data ?: intent.getStringExtra(EXTRA_URI)?.let(Uri::parse)
        return uri?.takeIf { it.scheme == "content" || it.scheme == "file" }
    }

    /** A game is asked for, by its file or its library key. */
    fun asked(intent: Intent?): Boolean = intent != null &&
        (romUri(intent) != null || !intent.getStringExtra(EXTRA_GAME_ID).isNullOrBlank())

    /** The app to go back to: the one the second slot. was asked by, else
     *  the one that asked this slot. Never slot. itself. */
    fun askedBy(carried: String?, referrer: String?, own: String): String? =
        (carried?.ifBlank { null } ?: referrer)?.takeIf { it != own }

    /** slot.'s start asked for the slot. folder's copy already: coming on
     *  screen doesn't ask for a second one, unless that took a while (the
     *  handheld slept in between, and another may have played). */
    fun folderJustAsked(askedAt: Long, now: Long): Boolean = askedAt > 0L && now - askedAt < 5_000L

    fun core(intent: Intent): String =
        (intent.getStringExtra(EXTRA_CORE) ?: intent.getStringExtra(EXTRA_CORE_LONG) ?: "").take(64)

    /** The core is slot.'s own choice. */
    fun ownCore(intent: Intent): Boolean = ownCore(core(intent))
    internal fun ownCore(core: String): Boolean = core.isBlank() || core.trim().equals("auto", ignoreCase = true)
}

/** onCreate and onNewIntent: a frontend's game, to the engine. */
internal fun MainActivity.acceptFrontendLaunch(intent: Intent?) {
    if (intent == null || !FrontendLaunch.asked(intent)) return
    val uri = FrontendLaunch.romUri(intent)
    val key = intent.getStringExtra(FrontendLaunch.EXTRA_GAME_ID).orEmpty()
    val name = intent.getStringExtra(FrontendLaunch.EXTRA_NAME) ?: uri?.let { fileName(it) }.orEmpty()
    val from = FrontendLaunch.askedBy(
        intent.getStringExtra(FrontendLaunch.EXTRA_FROM), referrer?.host, packageName)
    FrontendLaunch.returnPackage = from
    FrontendLaunch.fromApps = from != null && AppsCatalog.open == from
    FrontendLaunch.leftSince = false
    FrontendLaunch.leavingSince = 0L
    coverFrontend()
    withoutTransition()
    SlotLog.i(TAG, "Frontend launch from ${from ?: "an unknown app"}: $name")
    FrontendLaunch.question?.asked(name)
    FrontendLaunch.launching.set(true)
    FrontendLaunch.name = name
    FrontendLaunch.file = uri
    FrontendLaunch.serial.incrementAndGet()
    CartStudioCatalog.guest = null
    FrontendLaunch.looking = false
    FrontendLaunch.choosing = false
    FrontendLaunch.folderWindow?.dismiss()
    val rom = nativeFrontendLaunch(uri?.toString().orEmpty(), name, key, FrontendLaunch.core(intent), romRoot() == null)
    frontendGameToCome?.found(rom.takeIf { it.isNotEmpty() }?.let {
        FolderSync.GameFiles.of(GameKeys.name(it), setOf(GameKeys.digest(it), GameKeys.legacyDigest(it)))
    })
    val starting = frontendGameToCome != null
    frontendGameToCome = null
    if (rom.isNotEmpty()) {
        // slot. just starts: the game is prepared while its screen does, not
        // once the engine asks for it (0.1 s, Retroid Pocket Nova
        // 2026-12-31). A core asked for by the frontend is the engine's to
        // accept first.
        if (starting && FrontendLaunch.ownCore(intent) && rom != Systems.SPLORE_URI && !AndroidGames.isGame(rom)) {
            nativeLaunchEarly(rom)
            startLaunch(rom)
        } else warmFrontendGame(rom)
    }
    // Taken once: a later return to slot. doesn't start it again.
    setIntent(Intent(Intent.ACTION_MAIN).setClass(this, MainActivity::class.java))
    wakeCarouselRender()
}

/** The ROM of a game asked for is copied while the screen starts: its launch
 *  waits for that copy ([RomWarmCache.awaitCopy]) rather than begin one once
 *  the screen is up. Nothing when it is already there. */
private fun MainActivity.warmFrontendGame(rom: String) {
    val serial = FrontendLaunch.serial.get()
    fun wanted() = FrontendLaunch.serial.get() == serial
    try {
        romWarmWorker.execute {
            val thread = Thread.currentThread()
            val before = thread.priority
            thread.priority = Thread.NORM_PRIORITY
            try {
                RomWarmCache.prepare(applicationContext, rom,
                    shouldContinue = { wanted() && !nativeIsPlaying() }, superseded = { !wanted() })
            } finally { thread.priority = before }
        }
    } catch (_: java.util.concurrent.RejectedExecutionException) { /* shutting down */ }
}

/** The file's name, as its app gives it, else the address's last part. */
private fun android.app.Activity.fileName(uri: Uri): String {
    if (uri.scheme == "content") {
        try {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { row ->
                if (row.moveToFirst()) row.getString(0)?.let { return it }
            }
        } catch (_: SecurityException) {
            // ES-DE gives no right to read the file: its address has the name.
        } catch (error: Exception) {
            SlotLog.w(TAG, "Frontend file's name not readable", error)
        }
    }
    return uri.lastPathSegment?.substringAfterLast('/')?.substringAfterLast(':').orEmpty()
}

/** The 100 ms pulse: the frontend's game isn't in the library. slot. reads
 *  the ROM folder only when it starts: a game added since is found now. */
internal fun MainActivity.pollFrontendLook() {
    when (nativeTakeFrontendLook()) {
        0 -> return
        2 -> return readFrontendFile()
    }
    val root = romRoot() ?: return nativeFrontendLooked(false)
    SlotLog.i(TAG, "Frontend game not in the library: the ROM folder is read again")
    FrontendLaunch.looking = true
    // The one at slot.'s start may still be reading it.
    if (scansRunning.get() == 0) scanFolder(root, quiet = true, shown = false)
}

/** slot. opened for a frontend's game: the ROM folder is read again once that
 *  game is on. Read as slot. started, it held up the slot. folder's own
 *  reading, which the game's saves wait for: 0.2 s of the launch (Retroid
 *  Pocket Nova 2026-12-31). A game the library doesn't hold has it read at
 *  once (pollFrontendLook). */
internal fun MainActivity.scanAfterFrontendGame(root: Uri) {
    val before = scanSerial.get()
    uiHandler.postDelayed({
        // Read since, or another folder chosen.
        if (!isDestroyed && scanSerial.get() == before && romRoot() == root) scanFolder(root, quiet = true)
    }, FrontendLaunch.SCAN_AFTER_MS)
}

/** The ROM folder, if one is chosen and Android still lets slot. read it. */
private fun MainActivity.romRoot(): Uri? =
    getSharedPreferences(MainActivity.PREFS, android.content.Context.MODE_PRIVATE)
        .getString(MainActivity.ROM_ROOT, null)?.let(Uri::parse)
        ?.takeIf { root -> contentResolver.persistedUriPermissions.any { it.uri == root && it.isReadPermission } }

/** The game isn't in the ROM folder, or there is none: the frontend's file
 *  itself makes the cart, for as long as it is played. Android not letting
 *  slot. read it, the window asks for the folder it is in. */
private fun MainActivity.readFrontendFile() {
    val (file, name, serial) = Triple(FrontendLaunch.file, FrontendLaunch.name, FrontendLaunch.serial.get())
    if (file == null) {
        nativeFrontendFile("", false)
        return SlotToast.makeText(this, "This game isn't in slot.'s library: check Library > Choose ROM Folder.",
            android.widget.Toast.LENGTH_LONG).show()
    }
    scanner.execute {
        val read = try {
            FrontendFile.cart(this, file, name)?.also {
                if (FrontendLaunch.serial.get() == serial) CartStudioCatalog.guest = it
            }?.toString().orEmpty()
        } catch (error: Exception) {
            SlotLog.w(TAG, "Frontend's file not readable: $name", error)
            null
        }
        runOnUiThread {
            if (isDestroyed || FrontendLaunch.serial.get() != serial) return@runOnUiThread
            val window = read == null && !nativeIsPlaying()
            nativeFrontendFile(read.orEmpty(), window)
            when {
                window -> askFrontendFolder()
                read == null -> SlotToast.makeText(this, "$name isn't in your ROM folder, and Android doesn't let slot. read it.",
                    android.widget.Toast.LENGTH_LONG).show()
                read.isEmpty() -> SlotToast.makeText(this, "slot. doesn't play this kind of file: $name",
                    android.widget.Toast.LENGTH_LONG).show()
                else -> SlotLog.i(TAG, "Frontend game from outside the ROM folder: $name")
            }
        }
    }
}

/** ROM FOLDER, or NOT IN YOUR ROM FOLDER (Siham 2026-12-30): the game starts
 *  once its folder is chosen; B goes back to the frontend. */
private fun MainActivity.askFrontendFolder() {
    val root = romRoot()
    val game = Systems.titleOf(FrontendLaunch.name).substringBefore(" (").trim()
    val choose = {
        FrontendLaunch.choosing = true
        nativeExternalBegin()
        openRomFolderPicker(FrontendLaunch.file?.let(FrontendFile::folderOf))
    }
    var chosen = false
    val serial = FrontendLaunch.serial.get()
    val closed: () -> Unit = {
        // Another game asked for closes it too: slot. stays for that one.
        if (FrontendLaunch.serial.get() == serial) {
            FrontendLaunch.folderWindow = null
            if (!chosen) nativeFrontendWindowBack()
        }
    }
    val dialog = if (root == null) SlotModalDialog(this, "ROM FOLDER",
        "slot. needs your ROM folder to start this game. Choose it once, and the game starts.",
        path = game, onDismiss = closed)
    else SlotModalDialog(this, "NOT IN YOUR ROM FOLDER",
        FrontendFile.places(FrontendFile.folderName(FrontendLaunch.file), romFolderPath()),
        path = game, onDismiss = closed)
    val back = FrontendLaunch.returnPackage?.let { pkg ->
        try { packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString() }
        catch (_: android.content.pm.PackageManager.NameNotFoundException) { null }
    }
    dialog.addButton(if (root == null) "CHOOSE ROM FOLDER" else "CHOOSE ANOTHER ROM FOLDER") {
        chosen = true
        dialog.dismiss()
        choose()
    }
    dialog.addButton(if (back == null) "BACK" else "BACK TO ${back.uppercase()}") { dialog.dismiss() }
    FrontendLaunch.folderWindow = dialog
    dialog.show()
}

/** The picker opened from that window: its folder is being read. */
internal fun MainActivity.frontendFolderChosen() {
    if (!FrontendLaunch.choosing) return
    FrontendLaunch.choosing = false
    FrontendLaunch.looking = true
}

/** Left without choosing: the window again. */
internal fun MainActivity.frontendFolderCancelled() {
    if (!FrontendLaunch.choosing) return
    FrontendLaunch.choosing = false
    askFrontendFolder()
}

/** A folder scan ended, the shelf given what it found if no game plays. */
internal fun MainActivity.frontendLooked() {
    if (!FrontendLaunch.looking) return
    FrontendLaunch.looking = false
    nativeFrontendLooked(FrontendLaunch.holds(pendingLibraryIndex?.json, FrontendLaunch.name))
}

/** The 100 ms pulse: the frontend's game is ejected and saved; slot. goes
 *  back once the save's copies are made (at most COPIES_WAIT_MS). */
internal fun MainActivity.pollFrontendLeave() {
    if (nativeTakeFrontendLeave()) FrontendLaunch.leavingSince = SystemClock.elapsedRealtime()
    val since = FrontendLaunch.leavingSince
    if (since == 0L) return
    val copying = exportsPending.isNotEmpty() || rommBusy.isNotEmpty()
    if (copying && SystemClock.elapsedRealtime() - since < FrontendLaunch.COPIES_WAIT_MS) return
    FrontendLaunch.leavingSince = 0L
    // The frontend in front, the pulse no longer takes it away: "HD textures
    // on" stayed over ES-DE (Odin 3, 2027-01-01).
    SlotToast.closeGameMessage()
    if (copying) SlotLog.i(TAG, "Frontend: back before the save's copies ended; they go on")
    if (FrontendLaunch.fromApps) AppsCatalog.open = FrontendLaunch.returnPackage
    // slot. as the Home app, or left since: another app, or Home, may be
    // under it. The frontend itself comes forward (Siham 2026-12-27).
    val home = SlotHome.isDefault(this)
    val broughtBack = (FrontendLaunch.leftSince || home) && bringFrontendBack()
    if (broughtBack) {
        // Once the frontend is over it: nothing of this is seen.
        if (closesForFrontend()) {
            val serial = FrontendLaunch.serial.get()
            uiHandler.postDelayed({
                if (!isDestroyed && !inFront && FrontendLaunch.serial.get() == serial) finishAndRemoveTask()
            }, FrontendLaunch.COPIES_WAIT_MS)
        }
        return
    }
    if (FrontendLaunch.staysOnShelf(home, broughtBack)) {
        SlotLog.i(TAG, "Frontend: none to go back to, slot. is the Home app and stays")
        return
    }
    uncoverFrontend()
    if (FrontendLaunch.uncoveredAt == 0L) { goUnderFrontend(); return }
    val serial = FrontendLaunch.serial.get()
    val ours = { !isDestroyed && FrontendLaunch.uncoveredAt != 0L && FrontendLaunch.serial.get() == serial }
    uiHandler.postDelayed({
        if (ours()) fadeOut(ours) {
            uiHandler.postDelayed({ if (ours()) goUnderFrontend() }, FrontendLaunch.UNSEEN_MS)
        }
    }, FrontendLaunch.hiddenFor(android.os.Build.VERSION.SDK_INT, FrontendLaunch.uncoveredAt, SystemClock.elapsedRealtime()))
}

/** slot. behind everything: the frontend below is in front. */
private fun MainActivity.goUnderFrontend() {
    if (closesForFrontend()) {
        SlotLog.i(TAG, "Frontend: closed, back to ${FrontendLaunch.returnPackage}")
        finishAndRemoveTask()
        withoutTransition()
        return
    }
    if (!moveTaskToBack(true)) { bringFrontendBack(); return }
    withoutTransition()
    SlotLog.i(TAG, "Frontend: back to ${FrontendLaunch.returnPackage ?: "the app below"}")
}

private fun MainActivity.closesForFrontend(): Boolean = FrontendLaunch.closes(
    FrontendLaunch.returnPackage, home = SlotHome.isDefault(this),
    copying = exportsPending.isNotEmpty() || rommBusy.isNotEmpty())

/** The frontend is the app right below: Android draws it again behind slot.,
 *  still whole on screen. It is then shown as it was left and nothing
 *  slides: slot. going to the back with the frontend not drawn yet, Android
 *  slides it in by the frontend's own rules, whatever slot. asks (KONKR
 *  Pocket Advance, Siham 2027-01-01), and a frontend asked to come forward
 *  may leave its page (Cocoon went from its games to its folders). */
internal fun MainActivity.uncoverFrontend() {
    if (FrontendLaunch.uncoveredAt != 0L || FrontendLaunch.leftSince || isDestroyed || SlotHome.isDefault(this)) return
    if (setTranslucent(true)) FrontendLaunch.uncoveredAt = SystemClock.elapsedRealtime()
}

/** slot. whole again: gone to the back, its save failed, or another game is
 *  asked for. */
internal fun MainActivity.coverFrontend() {
    if (FrontendLaunch.uncoveredAt == 0L) return
    FrontendLaunch.uncoveredAt = 0L
    setTranslucent(false)
    seen(1f)
}

/** slot.'s black gives way to the frontend behind it, then [gone]. Another
 *  game asked for meanwhile, no longer [ours]: slot. is whole again. */
private fun MainActivity.fadeOut(ours: () -> Boolean, gone: () -> Unit) {
    android.animation.ValueAnimator.ofFloat(1f, 0f).apply {
        duration = if (FrontendLaunch.fadesTo(FrontendLaunch.returnPackage)) FrontendLaunch.FADE_MS else 0L
        interpolator = android.view.animation.LinearInterpolator()
        addUpdateListener { if (ours()) seen(it.animatedValue as Float) else cancel() }
        addListener(object : android.animation.AnimatorListenerAdapter() {
            override fun onAnimationEnd(animation: android.animation.Animator) { if (ours()) gone() }
        })
        start()
    }
}

/** slot.'s window, its game's picture with it, seen or not. */
private fun MainActivity.seen(alpha: Float) {
    window.attributes = window.attributes.also { it.alpha = alpha }
}

/** From the frontend's screen to the game's and back with nothing sliding
 *  between, as with Android games (Android 14 keeps its own). */
private fun MainActivity.withoutTransition() {
    if (android.os.Build.VERSION.SDK_INT >= 34) return
    @Suppress("DEPRECATION")
    overridePendingTransition(0, 0)
}

/** The app that started the game, to the front as it was left. The Home app
 *  by its Home screen: ES-DE has another one for its icon, which opened over
 *  the first, flashed white and closed, and slot.'s shelf was left (Retroid
 *  Pocket Nova, 2026-12-31). */
private fun MainActivity.bringFrontendBack(): Boolean {
    val pkg = FrontendLaunch.returnPackage ?: return false
    val back = (if (SlotHome.defaultPackage(this) == pkg) SlotHome.homeOf(pkg)
        else packageManager.getLaunchIntentForPackage(pkg)) ?: return false
    return try {
        startActivity(back.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or AndroidGames.noAnimationFlag), AndroidGames.noTransition(this))
        SlotLog.i(TAG, "Frontend: $pkg brought back")
        true
    } catch (error: Exception) {
        SlotLog.w(TAG, "Frontend $pkg not brought back", error)
        false
    }
}

/** SlotHome's forward of a second slot.: the frontend's game goes along. Its
 *  address and name as text: slot. finds the game in its own library,
 *  and Android refuses to pass on a file the frontend gave no right to read
 *  (ES-DE, slot. being the Home app: the game never started). */
internal fun android.app.Activity.carryFrontendLaunch(to: Intent) {
    val from = intent ?: return
    if (!FrontendLaunch.asked(from)) return
    for (extra in listOf(FrontendLaunch.EXTRA_GAME_ID, FrontendLaunch.EXTRA_CORE, FrontendLaunch.EXTRA_CORE_LONG)) {
        from.getStringExtra(extra)?.let { to.putExtra(extra, it) }
    }
    FrontendLaunch.romUri(from)?.let {
        to.putExtra(FrontendLaunch.EXTRA_URI, it.toString())
        to.putExtra(FrontendLaunch.EXTRA_NAME, fileName(it))
        // The right to read it goes along when the frontend gave one, for a
        // game outside the ROM folder: Android refuses to pass on another.
        if (it.scheme == "content" && checkUriPermission(it, android.os.Process.myPid(), android.os.Process.myUid(),
                Intent.FLAG_GRANT_READ_URI_PERMISSION) == android.content.pm.PackageManager.PERMISSION_GRANTED) {
            to.clipData = android.content.ClipData.newRawUri("", it)
            to.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
    }
    to.putExtra(FrontendLaunch.EXTRA_FROM, referrer?.host.orEmpty())
}
