package fyi.slot.konkr

import android.content.Intent
import fyi.slot.konkr.MainActivity.Companion.TAG
import java.util.concurrent.atomic.AtomicBoolean

/* The Android system: its games on the shelf, started by Android and back. */

private val androidGamesListing = AtomicBoolean(false)

/** The installed games to the shelf, and the labels they lack drawn: at
 *  each return to slot. (a game may have come or gone meanwhile). */
internal fun MainActivity.refreshAndroidGames() {
    if (!androidGamesListing.compareAndSet(false, true)) return
    try {
        androidGamesWorker.execute {
            try {
                AndroidGames.options = nativeAndroidOptions()
                val games = AndroidGames.installed(applicationContext, AndroidGames.options)
                val shown = nativeSetAndroidGames(AndroidGames.json(games))
                if (shown < 0) SlotLog.w(TAG, "Android games not taken by the shelf")
                val drawn = AndroidGameLabels.ensure(applicationContext, games) { !androidGamesWorker.isShutdown }
                if (drawn.isNotEmpty()) {
                    autoLabelUpdates.addAll(drawn)
                    SlotLog.i(TAG, "Android games: ${games.size}, ${drawn.size} labels drawn")
                }
            } catch (error: Exception) {
                SlotLog.w(TAG, "Android games not listed", error)
            } finally {
                androidGamesListing.set(false)
            }
        }
    } catch (_: java.util.concurrent.RejectedExecutionException) {
        androidGamesListing.set(false)
    }
}

/** The seated cart's game, started by Android over slot. Back to slot.
 *  off: asked first (Siham 2026-12-11), each time until it is on or the
 *  player says DON'T ASK AGAIN (3.5.0-beta22). */
internal fun MainActivity.startAndroidGame(uri: String) {
    val neverAsk = getSharedPreferences(MainActivity.PREFS, android.content.Context.MODE_PRIVATE)
        .getBoolean(BACK_TO_SLOT_NEVER_ASK, false)
    if (!neverAsk && !modeServiceEnabled()) askBackToSlot(uri) else launchAndroidGame(uri)
}

/** BACK TO SLOT. answered DON'T ASK AGAIN: Settings > Systems > Android >
 *  Back to slot. stays the way to turn it on. */
private const val BACK_TO_SLOT_NEVER_ASK = "back_to_slot_never_ask"

/** Settings > Systems > Android > Back to slot.: Android's switch for
 *  the slot. button's service. */
internal fun MainActivity.modeServiceEnabled(): Boolean {
    val service = android.content.ComponentName(this, SlotModeService::class.java).flattenToString()
    return android.provider.Settings.Secure.getString(contentResolver,
        android.provider.Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
        .split(':').any { it.equals(service, ignoreCase = true) }
}

/** BACK TO SLOT., as ROMM SAVE asks: TURN ON (the default) opens Android's
 *  accessibility settings and the game waits for the next insert; PLAY
 *  ANYWAY starts it; DON'T ASK AGAIN starts it and never asks again; B,
 *  no game. */
private fun MainActivity.askBackToSlot(uri: String) {
    var choice = 0
    val askedAt = android.os.SystemClock.elapsedRealtime()
    val dialog = try {
        SlotModalDialog(this, "BACK TO SLOT.",
            "To come back to slot. from Android games with the slot. button or SELECT + START, " +
                "turn on Back to slot. in Android's accessibility settings.",
            onDismiss = {
                nativeLaunchAsked(android.os.SystemClock.elapsedRealtime() - askedAt)
                when (choice) {
                    2 -> launchAndroidGame(uri)
                    3 -> {
                        getSharedPreferences(MainActivity.PREFS, android.content.Context.MODE_PRIVATE).edit()
                            .putBoolean(BACK_TO_SLOT_NEVER_ASK, true).apply()
                        SlotLog.i(TAG, "Back to slot.: not asked again")
                        launchAndroidGame(uri)
                    }
                    1 -> {
                        nativeGameError(uri, "quiet:Back to slot. turned on first")
                        try {
                            startActivity(Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS))
                        } catch (error: Exception) {
                            SlotLog.w(TAG, "Accessibility settings not opened", error)
                            SlotToast.makeText(this, "Couldn't open Android's settings.", android.widget.Toast.LENGTH_SHORT).show()
                        }
                    }
                    else -> nativeGameError(uri, "quiet:Back to slot. choice cancelled")
                }
            })
    } catch (error: Exception) {
        SlotLog.w(TAG, "Back to slot. not asked", error)
        launchAndroidGame(uri)
        return
    }
    SlotLog.i(TAG, "Back to slot. off: asked before the Android game")
    dialog.addButton("TURN ON") { choice = 1; dialog.dismiss() }
    dialog.addButton("PLAY ANYWAY") { choice = 2; dialog.dismiss() }
    dialog.addButton("DON'T ASK AGAIN") { choice = 3; dialog.dismiss() }
    dialog.show()
}

private fun MainActivity.launchAndroidGame(uri: String) {
    val pkg = AndroidGames.packageOf(uri)
    val launch = pkg?.let { packageManager.getLaunchIntentForPackage(it) }
    if (pkg == null || launch == null) {
        nativeGameError(uri, "say:This game is no longer installed.")
        refreshAndroidGames()
        return
    }
    // No animation: Android 12 keeps this flag across tasks, where it
    // drops the custom one and slid the game in from the right.
    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED or
        AndroidGames.noAnimationFlag)
    // In Recent Apps OFF: its cart is the way back to it, as on a console.
    // Android applies it to a task it makes now; one the game already had
    // keeps its place until the game is closed (3.5.0-beta22).
    if (AndroidGames.closable && nativeAndroidOptions() and AndroidGames.HIDE_RECENTS != 0) {
        launch.addFlags(Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS)
    }
    // A or the slot. button held as the cart went in: the game starts
    // afresh, as a game without its save state (its own saves are its own).
    val fresh = nativeAndroidFresh()
    if (fresh) {
        closeAndroidGame(pkg, "to start afresh")
        launch.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TASK)
    }
    // The slot. button's choices as they are now (SlotModeService).
    AndroidGames.options = nativeAndroidOptions()
    AndroidGames.closeOnReturn = null
    AndroidGames.playing = uri
    AndroidGames.lidShut = false
    AndroidGames.pictureAsked()
    // Its return to slot. with no transition either (Android 14 and later).
    if (android.os.Build.VERSION.SDK_INT >= 34) {
        overrideActivityTransition(android.app.Activity.OVERRIDE_TRANSITION_OPEN, R.anim.slot_none, R.anim.slot_none)
    }
    try {
        startActivity(launch, AndroidGames.noTransition(this))
        SlotLog.i(TAG, "Android game started: $pkg${if (fresh) ", afresh" else ""}")
    } catch (error: Exception) {
        AndroidGames.playing = null
        SlotLog.w(TAG, "Android game not started: $pkg", error)
        nativeGameError(uri, "say:Android couldn't start this game.")
    }
}

/** slot. is back in front: the Android game it handed over is done with,
 *  left open as a game's save state, or closed when Settings > Systems >
 *  Android > On Eject says so. */
internal fun MainActivity.androidGameReturned() {
    val uri = AndroidGames.playing ?: return
    AndroidGames.playing = null
    // slot. comes back over the game with no transition of its own
    // (Android 14 and later: asked as the game started).
    if (android.os.Build.VERSION.SDK_INT >= 34) {
        uiHandler.postDelayed({
            if (AndroidGames.playing == null) clearOverrideActivityTransition(android.app.Activity.OVERRIDE_TRANSITION_OPEN)
        }, CLOSE_AFTER_MS)
    } else {
        @Suppress("DEPRECATION")
        overridePendingTransition(R.anim.slot_none, R.anim.slot_none)
    }
    val pkg = AndroidGames.packageOf(uri)
    // The RG Rotate's lid shut over the game: its cover, the cart seated
    // and the game left open; the lid opened, Android has it again.
    if (AndroidGames.lidShut) {
        AndroidGames.lidShut = false
        SlotLog.i(TAG, "Android game under the RG Rotate's lid: left open, its cover: $pkg")
        AndroidGames.lastPicture?.let { (rgba, width, height) -> nativeAndroidPicture(rgba, width, height) }
        AndroidGames.lastPicture = null
        if (hasLidCover) lidCover.close()
        return
    }
    // The slot. button decides: its press, its hold, SELECT+START (Slot Cap
    // Press and Slot Cap Hold, 3.5.0-rc1); come back otherwise, On Eject
    // (Slot Cap Hold). A hold shows by now or before the close below.
    val close = AndroidGames.closable
    SlotLog.i(TAG, "Android game left: $pkg")
    val picture = AndroidGames.lastPicture
    picture?.let { (rgba, width, height) -> nativeAndroidPicture(rgba, width, height) }
    AndroidGames.lastPicture = null
    // Its cart's eject comes in a second: Android's audio output awake by then.
    cartSounds.wakeOutput()
    nativeAndroidReturn()
    returnToExternalFrontend()
    // Once it is in the background (Android closes only those), after
    // its cart's eject has begun.
    if (close && pkg != null) uiHandler.postDelayed({
        when {
            AndroidGames.playing != null -> {}
            !(AndroidGames.closeOnReturn ?: (nativeAndroidOptions() and AndroidGames.CLOSE_ON_EJECT != 0)) ->
                SlotLog.i(TAG, "Android game left open")
            else -> closeAndroidGame(pkg, "on eject")
        }
    }, CLOSE_AFTER_MS)
}

private const val CLOSE_AFTER_MS = 1200L

/** Return to the app that launched Slot after its external game ejects. */
internal fun MainActivity.returnToExternalFrontend(delayMillis: Long = CLOSE_AFTER_MS) {
    val returnPackage = AndroidGames.externalReturnPackage ?: return
    AndroidGames.externalReturnPackage = null
    val returnActivity = AndroidGames.externalReturnActivity
    AndroidGames.externalReturnActivity = null
    uiHandler.postDelayed({
        val returnIntent = returnActivity?.let {
            Intent(Intent.ACTION_MAIN).setClassName(returnPackage, it)
        } ?: packageManager.getLaunchIntentForPackage(returnPackage)
            ?: Intent(Intent.ACTION_MAIN).setPackage(returnPackage)
        runCatching {
            startActivity(returnIntent.addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or
                    Intent.FLAG_ACTIVITY_CLEAR_TOP or
                    Intent.FLAG_ACTIVITY_SINGLE_TOP
            ))
        }.onSuccess {
            SlotLog.i(TAG, "Returned to external frontend: $returnPackage")
        }.onFailure {
            SlotLog.w(TAG, "External frontend could not be brought back: $returnPackage", it)
        }
    }, delayMillis)
}

/** Leave Slot as soon as the ejected game's save has finished writing. */
internal fun MainActivity.returnToExternalFrontendAfterEject() {
    if (AndroidGames.externalReturnPackage == null) return
    val waitForSave = object : Runnable {
        override fun run() {
            if (isDestroyed) return
            when (nativePollEjectSaveStatus()) {
                1 -> returnToExternalFrontend(delayMillis = 0L)
                -1 -> {
                    AndroidGames.externalReturnPackage = null
                    AndroidGames.externalReturnActivity = null
                    SlotLog.w(TAG, "External frontend return cancelled because the eject save failed")
                }
                else -> uiHandler.postDelayed(this, 16L)
            }
        }
    }
    uiHandler.post(waitForSave)
}

/** Android closes a game only in the background, as it is here. */
private fun MainActivity.closeAndroidGame(pkg: String, why: String) {
    try {
        if (!AndroidGames.closable) {
            // Android 14 and later stop no other app's process: the game's
            // task starts afresh, the game stays in memory till Android
            // frees it.
            SlotLog.i(TAG, "Android game not stopped $why (Android 14 and later): $pkg")
            return
        }
        getSystemService(android.app.ActivityManager::class.java)?.killBackgroundProcesses(pkg)
        SlotLog.i(TAG, "Android game stopped $why: $pkg")
    } catch (error: Exception) {
        SlotLog.w(TAG, "Android game not closed $why: $pkg", error)
    }
}

/** What Settings > Systems > Android shows of Android's own settings: the
 *  slot. button's service, and whether slot. is the Home app. */
internal fun MainActivity.pushAndroidStatus() {
    val enabled = modeServiceEnabled()
    val homeApp = packageManager.resolveActivity(
        Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME),
        android.content.pm.PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo
    val home = homeApp?.packageName == packageName
    // The other Home app by its name; none when Android asks each time
    // (its chooser is the "android" package).
    val name = if (home || homeApp == null || homeApp.packageName == "android") ""
        else try { homeApp.applicationInfo.loadLabel(packageManager).toString() } catch (_: Exception) { "" }
    nativeSetAndroidSdk(android.os.Build.VERSION.SDK_INT)
    nativeSetAndroidStatus(enabled, home, name)
    hideFromRecents(home)
}

private var hiddenFromRecents: Boolean? = null

/** slot. as the Home app is out of Android's recent apps, as Android's
 *  own Home is; otherwise in them, as any app (Siham 2026-12-11). Its home
 *  task never is (SlotHome); this is for an ordinary task it still runs
 *  in, from before it became the Home app. */
private fun MainActivity.hideFromRecents(home: Boolean) {
    if (hiddenFromRecents == home) return
    try {
        getSystemService(android.app.ActivityManager::class.java)?.appTasks?.forEach {
            it.setExcludeFromRecents(home)
        }
        hiddenFromRecents = home
        SlotLog.i(TAG, if (home) "slot. is Home: out of the recent apps" else "slot. in the recent apps")
    } catch (error: Exception) {
        SlotLog.w(TAG, "slot.'s place in the recent apps not changed", error)
    }
}

/** Settings > Systems > Android's actions (runtime.rs ANDROID_*_ACTION). */
internal fun MainActivity.androidGamesAction(action: Int) {
    if (action == 100) { refreshAndroidGames(); return }
    if (action == 103) {
        // The service may turn itself off; Android says so at the next look.
        SlotModeService.turnOff()
        uiHandler.postDelayed({ pushAndroidStatus() }, 300L)
        return
    }
    val page = when (action) {
        101 -> Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS)
        else -> Intent(android.provider.Settings.ACTION_HOME_SETTINGS)
    }
    try {
        returnFromSlotChild = true
        startActivity(page)
    } catch (error: Exception) {
        returnFromSlotChild = false
        nativeExternalReturn()
        SlotLog.w(TAG, "Android settings not opened ($action)", error)
        SlotToast.makeText(this, "Couldn't open Android's settings.", android.widget.Toast.LENGTH_SHORT).show()
    }
}
