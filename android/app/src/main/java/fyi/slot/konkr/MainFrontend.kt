package fyi.slot.konkr

import android.content.ClipData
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
    /** How long slot. waits for the save's copies (RetroArch folders,
     *  RomM) before it goes back, its screen dark: they go on in the
     *  background after. Short, so the way back stays smooth. */
    const val COPIES_WAIT_MS = 1_000L

    /** The app that started the game, to go back to. */
    @Volatile var returnPackage: String? = null
    /** Since when the way back waits for the save's copies, 0 if it doesn't. */
    @Volatile var leavingSince = 0L

    /** A ROM handed over: a content:// or file:// address. */
    fun romUri(intent: Intent?): Uri? {
        if (intent == null) return null
        val uri = intent.data ?: intent.getStringExtra(EXTRA_URI)?.let(Uri::parse)
        return uri?.takeIf { it.scheme == "content" || it.scheme == "file" }
    }

    fun core(intent: Intent): String =
        (intent.getStringExtra(EXTRA_CORE) ?: intent.getStringExtra(EXTRA_CORE_LONG) ?: "").take(64)
}

/** onCreate and onNewIntent: a frontend's game, to the engine. */
internal fun MainActivity.acceptFrontendLaunch(intent: Intent?) {
    if (intent == null) return
    val uri = FrontendLaunch.romUri(intent)
    val key = intent.getStringExtra(FrontendLaunch.EXTRA_GAME_ID).orEmpty()
    if (uri == null && key.isBlank()) return
    val name = uri?.let { fileName(it) }.orEmpty()
    val from = referrer?.host?.takeIf { it != packageName }
    FrontendLaunch.returnPackage = from
    FrontendLaunch.leavingSince = 0L
    SlotLog.i(TAG, "Frontend launch from ${from ?: "an unknown app"}: $name")
    nativeFrontendLaunch(uri?.toString().orEmpty(), name, key, FrontendLaunch.core(intent))
    // Taken once: a later return to slot. doesn't start it again.
    setIntent(Intent(Intent.ACTION_MAIN).setClass(this, MainActivity::class.java))
    wakeCarouselRender()
}

/** The file's name, as its app gives it, else the address's last part. */
private fun MainActivity.fileName(uri: Uri): String {
    if (uri.scheme == "content") {
        try {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { row ->
                if (row.moveToFirst()) row.getString(0)?.let { return it }
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Frontend file's name not readable", error)
        }
    }
    return uri.lastPathSegment?.substringAfterLast('/')?.substringAfterLast(':').orEmpty()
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
    if (copying) SlotLog.i(TAG, "Frontend: back before the save's copies ended; they go on")
    if (moveTaskToBack(true)) {
        SlotLog.i(TAG, "Frontend: back to ${FrontendLaunch.returnPackage ?: "the app below"}")
        return
    }
    // slot. as the Home app: its task can't go behind, the frontend comes forward.
    val pkg = FrontendLaunch.returnPackage ?: return
    val back = packageManager.getLaunchIntentForPackage(pkg) ?: return
    try {
        startActivity(back.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        SlotLog.i(TAG, "Frontend: $pkg brought back")
    } catch (error: Exception) {
        SlotLog.w(TAG, "Frontend $pkg not brought back", error)
    }
}

/** SlotHome's forward of a second slot.: the frontend's file goes along. */
internal fun carryFrontendFile(from: Intent?, to: Intent) {
    val uri = FrontendLaunch.romUri(from) ?: return
    from?.extras?.let { to.putExtras(it) }
    to.putExtra(FrontendLaunch.EXTRA_URI, uri.toString())
    to.clipData = ClipData.newRawUri("", uri)
    to.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
}
