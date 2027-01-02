package fyi.slot.konkr

import android.app.Activity
import android.app.ActivityManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import fyi.slot.konkr.MainActivity.Companion.TAG
import java.lang.ref.WeakReference

/**
 * slot. as Android's Home app (3.5.0). Its Home entry, SlotHomeActivity, is
 * slot. itself in an activity of its own, as ES-DE's MainActivityHomeApp:
 * alone in its home task (singleInstance), which the recent apps never list,
 * with no window animations (3.5.0-beta30, Siham 2026-12-11: as an alias of
 * MainActivity, the RG Rotate's Quickstep stayed drawn over slot. for half a
 * second when its side button brought slot. back; the see-through entry of
 * beta29 left slot. among the recent apps). From Android 14 the entry is
 * the .SlotHomeAndroid14 alias of MainActivity instead, slot. itself in the
 * home task, as up to beta29 (useEntry).
 *
 * The RG Rotate too since 3.5.0-beta23 (homeTask). From beta16 to beta22 it
 * ran in an ordinary task there, its Home entry only bringing it back: in
 * beta8 to beta13's home task the Rotate's Quickstep, which its side button
 * switches to, became an ordinary app among the recent apps, and the recent
 * apps over slot. took Android's makeshift screen, which could stay stuck.
 *
 * Android makes a second MainActivity when slot. is asked for the other way
 * (Home while slot. runs in an ordinary task, or slot.'s icon, the RG
 * Rotate's Quick Launcher or Settings while it runs as Home): the second
 * one only brings back the slot. running and goes, before anything of its
 * own starts (RG Rotate, 2026-11-14: two slot.s on one engine).
 */
internal object SlotHome {
    /** On the intent the slot. running gets: Android's Home pressed. */
    const val EXTRA_HOME = "fyi.slot.konkr.HOME"

    @Volatile private var running: WeakReference<MainActivity>? = null
    /** The slot. running is in Android's home task. */
    @Volatile var runningAsHome = false
        private set

    /** slot. is the Home app Android goes to. */
    fun isDefault(context: Context): Boolean = defaultPackage(context) == context.packageName

    /** The Home app Android goes to. */
    fun defaultPackage(context: Context): String? = context.packageManager.resolveActivity(
        Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME),
        PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.packageName

    /** Home, as Android's Home key asks for it: slot.'s home task. No
     *  component, or Android would make an ordinary task of it. */
    fun intent(context: Context): Intent = homeOf(context.packageName)

    /** The same for the Home app [pkg]. */
    fun homeOf(pkg: String): Intent = Intent(Intent.ACTION_MAIN)
        .addCategory(Intent.CATEGORY_HOME)
        .setPackage(pkg)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /** MainActivity.onCreate: false, this is the slot.; true, another one
     *  runs (or slot. belongs in the home task) and this one was sent
     *  there and finished. */
    fun forwarded(activity: MainActivity): Boolean {
        val asHome = activity.intent?.hasCategory(Intent.CATEGORY_HOME) == true
        val live = running?.get()?.takeIf { it !== activity && !it.isFinishing && !it.isDestroyed }
        if (live == null) {
            // RG Rotate: Home starts slot. in an ordinary task.
            if (asHome && !homeTask) {
                return forward(activity, ordinary(activity).putExtra(EXTRA_HOME, true), "into an ordinary task")
            }
            // Asked for the ordinary way while slot. is Home: the home
            // task instead, the only one it runs in then. The entry first:
            // the RG Rotate's older one, still Home after an update, would
            // send slot. back here, and here back there.
            if (!asHome && homeTask) useEntry(activity)
            if (!asHome && homeTask && isDefault(activity)) {
                return forward(activity, carried(activity, intent(activity)), "into its home task")
            }
            running = WeakReference(activity)
            runningAsHome = asHome
            return false
        }
        if (runningAsHome) {
            if (isDefault(activity)) {
                return forward(activity, carried(activity, intent(activity)), "to the home one")
            }
            // No longer the Home app: its task, as it is, with the game a
            // frontend asked for.
            live.acceptFrontendLaunch(Intent().also { activity.carryFrontendLaunch(it) })
            try {
                activity.getSystemService(ActivityManager::class.java)?.moveTaskToFront(live.taskId, 0)
            } catch (error: Exception) {
                SlotLog.w(TAG, "slot.'s home task not brought back", error)
            }
            SlotLog.i(TAG, "A second slot. went: back to the home one")
            activity.finishAndRemoveTask()
            return true
        }
        // The slot. running is an ordinary task's, from before slot. became
        // the Home app (the RG Rotate's side button, or slot. chosen as Home
        // after it started): Home moves it into the home task. Two slot.s
        // never share the engine, and a Home app that only forwards and
        // goes makes Android start Home again and again (3.5.0-beta15): the
        // ordinary one goes with slot.'s process, and Android starts Home,
        // slot. alone, in its home task. Not over a game (its progress) nor
        // an Android game it started: brought back as before.
        if (asHome && homeTask && isDefault(activity) &&
            AndroidGames.playing == null && !live.nativeIsPlaying()) {
            SlotLog.i(TAG, "Home: slot. moves from its ordinary task into the home task (restart)")
            live.finishAndRemoveTask()
            activity.finish()
            @Suppress("DEPRECATION")
            activity.overridePendingTransition(0, 0)
            android.os.Process.killProcess(android.os.Process.myPid())
            return true
        }
        // Otherwise Home brings it back, as before 3.5.0.
        val back = if (AndroidGames.playing != null) AndroidGames.backToSlot(activity) else ordinary(activity)
        if (asHome) back.putExtra(EXTRA_HOME, true)
        return forward(activity, back, "to the running one")
    }

    /** slot. runs in Android's home task as the Home app, out of the
     *  recent apps, on every handheld, as ES-DE does (Siham 2026-12-11). */
    private const val homeTask = true

    /** slot. as its icon starts it: an ordinary task, even from the home
     *  one (Android never puts an ordinary start into a home task). */
    private fun ordinary(activity: Activity): Intent =
        Intent(activity, MainActivity::class.java)
            .setAction(Intent.ACTION_MAIN)
            .addCategory(Intent.CATEGORY_LAUNCHER)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /** What the second slot. was asked with, on the way to the first. */
    private fun carried(activity: Activity, to: Intent): Intent {
        activity.intent?.extras?.let { to.putExtras(it) }
        return to
    }

    val isRunning: Boolean get() = running?.get()?.let { !it.isFinishing && !it.isDestroyed } == true

    /** PlayActivity: its game goes to the slot. running, or starts one. It
     *  [stays] under the one it starts, and goes by itself. */
    fun play(activity: Activity, stays: Boolean = false) {
        val live = running?.get()?.takeIf { !it.isFinishing && !it.isDestroyed }
        val home = playsAsHome(isDefault(activity), running = live != null, runningAsHome = runningAsHome)
        forward(activity, carried(activity, if (home) intent(activity) else ordinary(activity)),
            if (live != null) "to the running one" else "to a new one", stays)
    }

    /** Which slot. a frontend's game goes to: the home one, unless one runs
     *  in an ordinary task (Home would close it and start again). */
    internal fun playsAsHome(isHome: Boolean, running: Boolean, runningAsHome: Boolean): Boolean =
        isHome && (!running || runningAsHome)

    /** Whether slot. takes the screen with nothing sliding: a frontend's game
     *  (ES-DE slid away to the left for a quarter of a second on the RG
     *  Rotate, slot. being its Home app, 2026-12-31) or an Android game slot.
     *  started. From its icon, Android's own way to open an app. */
    internal fun crossesStill(frontend: Boolean, androidGame: Boolean): Boolean = frontend || androidGame

    /** What asks Android for it, besides the whole-screen scale-up
     *  (AndroidGames.noTransition). A slot. that [opens] is on screen before
     *  Android reads the scale-up: Cocoon slid away with a white edge for a
     *  third of a second before the game, slot. having been closed (Odin 3,
     *  Android 15, 2027-01-01). The flag, as iiSU, NeoStation and ES-DE put
     *  it, is read at once. A slot. only brought back keeps the scale-up,
     *  which Android 14 and later take only without the flag. */
    internal fun stillFlag(sdk: Int, opens: Boolean): Int =
        if (sdk < 34 || opens) Intent.FLAG_ACTIVITY_NO_ANIMATION else 0

    /** A frontend's game isn't slot. opened by its icon: for that one Android
     *  first shows the picture it kept of slot., the old game's, 0.3 s
     *  before the new one (Home, then another game chosen in Cocoon; Retroid
     *  Pocket Nova, Siham 2026-12-31). Asked as ES-DE asks, it doesn't. The
     *  recent apps keep their picture. */
    internal fun forAGame(to: Intent) {
        if (!to.hasCategory(Intent.CATEGORY_LAUNCHER)) return
        to.removeCategory(Intent.CATEGORY_LAUNCHER)
        to.action = Intent.ACTION_VIEW
    }

    /** Its own task goes with it: a task left empty stays among the
     *  recent apps otherwise. Not Android's home task: taken away at once,
     *  before the slot. it went to is in front, Android starts Home again,
     *  which went again, about 25 times a second (RG Rotate, 3.5.0-beta14,
     *  Siham 2026-12-11). Finished, it goes once that slot. is in front, as
     *  SlotHomeActivity did before 3.5.0-beta8. */
    private fun forward(activity: Activity, to: Intent, where: String, stays: Boolean = false): Boolean {
        activity.carryFrontendLaunch(to)
        if (FrontendLaunch.asked(activity.intent)) forAGame(to)
        val still = crossesStill(FrontendLaunch.asked(activity.intent), AndroidGames.playing != null)
        val live = running?.get()?.takeIf { !it.isFinishing && !it.isDestroyed }
        if (still) to.addFlags(stillFlag(android.os.Build.VERSION.SDK_INT, opens = live == null))
        try {
            activity.startActivity(to, if (still) AndroidGames.noTransition(activity) else null)
            SlotLog.i(TAG, "A second slot. went: $where")
        } catch (error: Exception) {
            SlotLog.w(TAG, "A second slot. couldn't go $where", error)
        }
        if (stays) return true
        if (activity.intent?.hasCategory(Intent.CATEGORY_HOME) == true) activity.finish()
        else activity.finishAndRemoveTask()
        @Suppress("DEPRECATION")
        activity.overridePendingTransition(0, 0)
        return true
    }

    /** The Home entry for this Android: SlotHomeActivity up to Android 13,
     *  the .SlotHomeAndroid14 alias of MainActivity from Android 14, the
     *  other one off. Android 14 slid an activity of its own as Home in and
     *  out around Android games, whatever its theme or launch mode; slot.
     *  itself as Home (3.5.0-beta18 to beta22) it didn't, once Home's own
     *  no-transition request is left to Android 13 (MainActivity.onNewIntent,
     *  3.5.0-beta35; RPC, Siham 2026-12-12). Players on Android 14 choose
     *  slot. as Home once more after the update: Android forgets the entry
     *  turned off. */
    fun useEntry(context: Context) {
        val own = ComponentName(context, SlotHomeActivity::class.java)
        val alias = ComponentName(context.packageName, "fyi.slot.konkr.SlotHomeAndroid14")
        val android14 = android.os.Build.VERSION.SDK_INT >= 34
        // The one to use first, so Android never has none.
        if (android14) {
            setEntry(context, alias, PackageManager.COMPONENT_ENABLED_STATE_ENABLED)
            setEntry(context, own, PackageManager.COMPONENT_ENABLED_STATE_DISABLED)
        } else {
            setEntry(context, own, PackageManager.COMPONENT_ENABLED_STATE_DEFAULT)
            setEntry(context, alias, PackageManager.COMPONENT_ENABLED_STATE_DEFAULT)
        }
    }

    private fun setEntry(context: Context, entry: ComponentName, state: Int) {
        val pm = context.packageManager
        if (pm.getComponentEnabledSetting(entry) == state) return
        try {
            pm.setComponentEnabledSetting(entry, state, PackageManager.DONT_KILL_APP)
            SlotLog.i(TAG, "Home entry ${entry.shortClassName}: ${if (state == PackageManager.COMPONENT_ENABLED_STATE_DISABLED) "off" else "on"}")
        } catch (error: Exception) {
            SlotLog.w(TAG, "Home entry ${entry.shortClassName} not set", error)
        }
    }

    /** The slot. running, if any. */
    fun current(): MainActivity? = running?.get()

    /** MainActivity.onDestroy of the slot. running. */
    fun gone(activity: MainActivity) {
        if (running?.get() === activity) running = null
    }
}
