package fyi.slot.konkr

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

/**
 * The Android system's games: the installed apps Android files as games,
 * those the player marked with Y on the APPS page, or every app (Settings >
 * Systems > Android). Each is a cart on the Android shelf, addressed
 * `android-app:<package>` (library.rs android_package), and named by its
 * package on every handheld.
 */
internal object AndroidGames {
    const val PLATFORM = "ANDROID"
    private const val SCHEME = "android-app:"
    private const val PREFS = "slot-android-games"
    private const val ADDED = "added"
    private const val REMOVED = "removed"

    /** Settings > Systems > Android, as settings::android_options packs them. */
    const val AUTO = 1
    const val ALL_APPS = 2
    /** Slot Cap Hold CLOSE GAME (On Eject on a handheld without a slot
     *  cap): the slot cap held, or SELECT+START, closes the game. */
    const val CLOSE_ON_EJECT = 4
    /** In Recent Apps OFF: the games slot. starts stay out of them. */
    const val HIDE_RECENTS = 8
    /** Slot Cap Press (3.5.0-rc1), bits 4-5: NONE (nothing, as over a ROM;
     *  a centre button is the game's Back), KEEP OPEN or CLOSE GAME. */
    const val PRESS_NONE = 0
    const val PRESS_KEEP_OPEN = 1
    const val PRESS_CLOSE_GAME = 2
    val press: Int get() = (options shr 4) and 3
    val holdCloses: Boolean get() = options and CLOSE_ON_EJECT != 0

    /** slot. can stop an Android game it leaves: Android 13 and older.
     *  From Android 14 no app can stop another, so On Eject and In Recent
     *  Apps aren't offered there and the game always stays open
     *  (3.5.0-beta22). */
    val closable: Boolean get() = android.os.Build.VERSION.SDK_INT < 34

    /** Settings > Systems > Android's options, as last read from slot. */
    @Volatile var options = AUTO

    /** No transition either way: the game takes the place of the seated
     *  cart's screen, and slot. takes it back (Siham 2026-12-10).
     *
     *  Android 14's transitions keep neither FLAG_ACTIVITY_NO_ANIMATION nor
     *  a custom animation from one app's task to another's, and slid the
     *  game in and slot. back (Retroid Pocket Classic, Siham 2026-12-11).
     *  They do keep a scale-up, the launchers' own way to open an app: one
     *  from the whole screen to the whole screen leaves nothing to move. */
    fun noTransition(context: Context): android.os.Bundle {
        if (android.os.Build.VERSION.SDK_INT >= 34) {
            try {
                val screen = context.resources.displayMetrics
                return android.app.ActivityOptions.makeScaleUpAnimation(android.view.View(context), 0, 0,
                    screen.widthPixels, screen.heightPixels).toBundle()
            } catch (error: Exception) {
                SlotLog.w(MainActivity.TAG, "Whole-screen scale-up not made", error)
            }
        }
        return android.app.ActivityOptions.makeCustomAnimation(context, R.anim.slot_none, R.anim.slot_none).toBundle()
    }

    /** slot. brought back over the game (MODE, Home): with no animation,
     *  which Android 12 keeps across tasks where it drops the custom one,
     *  and with an extra, so Android doesn't put up slot.'s last snapshot
     *  first: that window has no animations of its own and slid in from
     *  the right (3.5.0-beta4 video: only the returns with a snapshot
     *  slid). */
    fun backToSlot(context: Context): Intent {
        // slot. in Android's home task: Home's way there, or Android makes
        // a second slot. in an ordinary task (SlotHome).
        val back = if (SlotHome.runningAsHome && SlotHome.isDefault(context)) SlotHome.intent(context)
            else Intent(context, MainActivity::class.java)
        return back.putExtra(EXTRA_BACK, true)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or noAnimationFlag)
    }

    /** FLAG_ACTIVITY_NO_ANIMATION up to Android 13, which keeps it across
     *  tasks. Android 14 doesn't, and takes noTransition's scale-up only
     *  without it. */
    val noAnimationFlag: Int
        get() = if (android.os.Build.VERSION.SDK_INT >= 34) 0 else Intent.FLAG_ACTIVITY_NO_ANIMATION

    const val EXTRA_BACK = "fyi.slot.konkr.ANDROID_GAME_BACK"

    /** The game handed to Android, until slot. comes back. */
    @Volatile var playing: String? = null
    /** Optional frontend task to bring to the front after an externally launched game ejects. */
    @Volatile var externalReturnPackage: String? = null
    @Volatile var externalReturnActivity: String? = null
    /** The game's last picture, taken by SlotModeService as it brings
     *  slot. back: RGBA rows, then its width and height. slot.'s screen
     *  shows it as it goes off, as a game's (3.5.0, Siham 2026-12-11). */
    @Volatile var lastPicture: Triple<ByteArray, Int, Int>? = null
    private var pictureSerial = 0

    /** Whether the game is closed once slot. is back, as the slot. button
     *  said (SlotModeService: its press, its hold, SELECT+START, the RG
     *  Rotate's lid). Null when slot. came back some other way: On Eject
     *  (Slot Cap Hold) decides. Reset at each start. */
    @Volatile var closeOnReturn: Boolean? = null

    /** The RG Rotate's lid shut over the game (SlotModeService): slot.
     *  comes back for its cover, NOW PLAYING as over a game of its own,
     *  the cart seated; the lid opened, Android has the game again
     *  (runtime step_android_lid; Siham 2026-12-11). */
    @Volatile var lidShut = false

    /** When the RG Rotate's centre button last brought slot. back
     *  (SlotModeService). Held half a second, Android sends its Home, which
     *  came as slot.'s screen went off: slot. paused for it, its picture
     *  stuck for a few frames (Siham's video, 2026-12-11). */
    @Volatile var rotateCentreAt = 0L

    /** That Home, now: the button was held, the game stays open, and slot.
     *  goes on drawing through it (MainActivity.onPause). */
    fun rotateCentreHome(): Boolean {
        val at = rotateCentreAt
        if (at == 0L || android.os.SystemClock.uptimeMillis() - at > ROTATE_CENTRE_HOME_MS) return false
        rotateCentreAt = 0L
        return true
    }

    /** Android's Home comes 0.5 s after the press; a little slack. */
    private const val ROTATE_CENTRE_HOME_MS = 1000L

    /** A picture asked for (main thread): the one before no longer counts. */
    fun pictureAsked(): Int {
        lastPicture = null
        return ++pictureSerial
    }

    /** The picture asked for, read (main thread). slot. may be back
     *  already: then straight to its screen, which waits for it on
     *  (frame_steps::step_android_screen). */
    fun pictureTaken(serial: Int, picture: Triple<ByteArray, Int, Int>?) {
        if (serial != pictureSerial) return
        if (picture == null) return
        if (playing != null) {
            lastPicture = picture
            return
        }
        SlotHome.current()?.let { slot ->
            val (rgba, width, height) = picture
            slot.nativeAndroidPicture(rgba, width, height)
        }
    }

    internal data class Game(val packageName: String, val title: String) {
        val uri: String get() = SCHEME + packageName
    }

    /** The player's own choices on the APPS page: apps marked as games,
     *  games Android found that are not. */
    internal data class Marks(val added: Set<String>, val removed: Set<String>)

    fun packageOf(uri: String): String? =
        uri.takeIf { it.startsWith(SCHEME) }?.substring(SCHEME.length)
            ?.takeIf { it.isNotEmpty() && '/' !in it }

    fun isGame(uri: String): Boolean = packageOf(uri) != null

    /** Its portable name, as library.rs game_keys gives it: known before
     *  the shelf knows the game, so its label is named right at once. */
    fun portableName(uri: String): String? =
        packageOf(uri)?.let { "android/" + it.lowercase(Locale.ROOT) }

    /** Whether Android files the app as a game (its manifest's category,
     *  or the older isGame flag). */
    @Suppress("DEPRECATION")
    fun filedAsGame(info: ApplicationInfo): Boolean =
        info.category == ApplicationInfo.CATEGORY_GAME ||
            (info.flags and ApplicationInfo.FLAG_IS_GAME) != 0

    /** Whether an app goes on the Android shelf. */
    fun onShelf(packageName: String, filedAsGame: Boolean, options: Int, marks: Marks): Boolean = when {
        options and ALL_APPS != 0 -> true
        packageName in marks.removed -> false
        packageName in marks.added -> true
        else -> options and AUTO != 0 && filedAsGame
    }

    /** Whether the APPS page shows the app as a game (its badge): as the
     *  shelf, apart from Show All Apps. */
    fun badged(packageName: String, filedAsGame: Boolean, options: Int, marks: Marks): Boolean =
        onShelf(packageName, filedAsGame, options and ALL_APPS.inv(), marks)

    fun marks(context: Context): Marks {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return Marks(prefs.getStringSet(ADDED, emptySet()).orEmpty().toSet(),
            prefs.getStringSet(REMOVED, emptySet()).orEmpty().toSet())
    }

    /** Y on the APPS page: a game is one no more, an app becomes one,
     *  whatever Android says of it. */
    fun toggled(marks: Marks, packageName: String, wasGame: Boolean): Marks =
        if (wasGame) Marks(marks.added - packageName, marks.removed + packageName)
        else Marks(marks.added + packageName, marks.removed - packageName)

    fun storeMarks(context: Context, marks: Marks) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putStringSet(ADDED, marks.added).putStringSet(REMOVED, marks.removed).apply()
    }

    /** The apps a launcher can start, with whether Android files each as a game. */
    fun launchable(context: Context): List<Pair<ApplicationInfo, String>> {
        val pm = context.packageManager
        val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return pm.queryIntentActivities(intent, 0)
            .mapNotNull { it.activityInfo?.applicationInfo }
            .filter { it.packageName != context.packageName }
            .distinctBy { it.packageName }
            .map { info -> info to pm.getApplicationLabel(info).toString().trim().ifEmpty { info.packageName } }
    }

    /** The games on the Android shelf, by name. */
    fun installed(context: Context, options: Int): List<Game> {
        val marks = marks(context)
        return launchable(context)
            .filter { (info, _) -> onShelf(info.packageName, filedAsGame(info), options, marks) }
            .map { (info, title) -> Game(info.packageName, title) }
            .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.title })
    }

    /** The games as the shelf reads them (library.rs RomEntry). */
    fun json(games: List<Game>): String = JSONArray().apply {
        for (game in games) put(JSONObject()
            .put("title", game.title)
            .put("filename", game.packageName)
            .put("platform", PLATFORM)
            .put("uri", game.uri))
    }.toString()
}
