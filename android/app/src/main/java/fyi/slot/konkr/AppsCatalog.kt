package fyi.slot.konkr

import android.app.role.RoleManager
import android.content.ComponentName
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.provider.Settings
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.nio.ByteBuffer
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * APPS, slot.'s own page (3.5.0, runtime/apps_page.rs): the launcher's apps
 * and their icons handed to the engine, and what the page asks for (UI
 * action 104): open an app, mark one as a game, choose the Home app.
 * In place of AppsActivity, an Android page slow to open.
 */
internal object AppsCatalog {
    private const val TAG = "SlotApps"
    /** Icons drawn this many pixels square: sharp on a 1080p panel too. */
    private const val ICON_PX = 160

    private val worker = Executors.newSingleThreadExecutor { task ->
        Thread(task, "slot-apps").apply { priority = Thread.NORM_PRIORITY - 1 }
    }
    private val loading = AtomicBoolean(false)

    private class App(val label: String, val packageName: String, val component: ComponentName,
                      val filed: Boolean, val updated: Long)

    /** The last list, by package. */
    @Volatile private var apps: Map<String, App> = emptyMap()

    /** The app opened from APPS, until slot. is back: the slot. button
     *  brings slot. back over it (SlotModeService). */
    @Volatile var open: String? = null

    /** The list, then the icons slot. lacks or that changed, in the
     *  page's order. Icons wait while a game plays. */
    fun refresh(activity: MainActivity) {
        if (!loading.compareAndSet(false, true)) return
        worker.execute {
            try { load(activity) }
            catch (error: Exception) { SlotLog.w(TAG, "APPS: list not read", error) }
            finally { loading.set(false) }
        }
    }

    private fun load(activity: MainActivity) {
        val pm = activity.packageManager
        val started = android.os.SystemClock.uptimeMillis()
        val infos = pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
            .filter { it.activityInfo != null && it.activityInfo.packageName != activity.packageName }
            .distinctBy { it.activityInfo.packageName }
        val list = infos.map { info ->
            val a = info.activityInfo
            val updated = runCatching { pm.getPackageInfo(a.packageName, 0).lastUpdateTime }.getOrDefault(0L)
            App(info.loadLabel(pm).toString(), a.packageName, ComponentName(a.packageName, a.name),
                AndroidGames.filedAsGame(a.applicationInfo), updated) to info
        }.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.first.label })
        apps = list.associate { it.first.packageName to it.first }
        val marks = AndroidGames.marks(activity)
        val json = JSONArray()
        for ((app, _) in list) {
            json.put(JSONObject().put("l", app.label).put("p", app.packageName)
                .put("g", AndroidGames.badged(app.packageName, app.filed, AndroidGames.options, marks)))
        }
        activity.nativeAppsList(json.toString())
        activity.runOnUiThread { activity.wakeCarouselRender() }
        SlotLog.i(TAG, "APPS: ${list.size} apps in ${android.os.SystemClock.uptimeMillis() - started} ms")
        var drawn = 0
        for ((app, info) in list) {
            if (activity.isDestroyed || activity.nativeIsPlaying()) break
            if (app.updated != 0L && activity.nativeAppIconStamp(app.packageName) == app.updated) continue
            val bytes = try { icon(info.loadIcon(pm)) } catch (error: Exception) {
                SlotLog.w(TAG, "APPS: ${app.packageName}'s icon not drawn", error); continue
            }
            activity.nativeAppIcon(app.packageName, app.updated, bytes, ICON_PX, ICON_PX)
            if (++drawn % 6 == 0) activity.runOnUiThread { activity.wakeCarouselRender() }
        }
        if (drawn > 0) {
            activity.runOnUiThread { activity.wakeCarouselRender() }
            SlotLog.i(TAG, "APPS: $drawn icons drawn in ${android.os.SystemClock.uptimeMillis() - started} ms")
        }
    }

    /** The icon as RGBA rows (Android's premultiplied ones). */
    private fun icon(drawable: android.graphics.drawable.Drawable): ByteArray {
        val bitmap = Bitmap.createBitmap(ICON_PX, ICON_PX, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        drawable.setBounds(0, 0, ICON_PX, ICON_PX)
        drawable.draw(canvas)
        val bytes = ByteArray(ICON_PX * ICON_PX * 4)
        bitmap.copyPixelsToBuffer(ByteBuffer.wrap(bytes))
        bitmap.recycle()
        return bytes
    }

    /** Y: a game for the Android shelf, or one no more. The shelf follows
     *  as the page closes (UI action 100). */
    fun toggleGame(activity: MainActivity, packageName: String) {
        val app = apps[packageName] ?: return
        val marks = AndroidGames.marks(activity)
        val wasGame = AndroidGames.badged(packageName, app.filed, AndroidGames.options, marks)
        AndroidGames.storeMarks(activity, AndroidGames.toggled(marks, packageName, wasGame))
        SlotLog.i(TAG, "$packageName: ${if (wasGame) "no longer a game" else "a game"}")
    }

    fun launch(activity: MainActivity, packageName: String): Intent? {
        val component = apps[packageName]?.component
        val intent = if (component != null) {
            Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setComponent(component)
        } else activity.packageManager.getLaunchIntentForPackage(packageName)
        return intent?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED)
    }
}

/** UI action 104: the APPS page's requests, in order. */
internal fun MainActivity.appsCommands() {
    while (true) {
        val command = nativeAppsCommand() ?: return
        when {
            command == "refresh" -> AppsCatalog.refresh(this)
            command == "home" -> chooseHomeApp()
            command.startsWith("open:") -> openApp(command.removePrefix("open:"))
            command.startsWith("game:") -> AppsCatalog.toggleGame(this, command.removePrefix("game:"))
        }
    }
}

/** A: the app, slot. waiting on APPS for its return (ExternalReturn). */
private fun MainActivity.openApp(packageName: String) {
    try {
        val intent = AppsCatalog.launch(this, packageName) ?: error("no launcher activity")
        returnFromSlotChild = true
        AppsCatalog.open = packageName
        startActivity(intent)
        SlotLog.i("SlotApps", "APPS: $packageName opened")
    } catch (error: Exception) {
        returnFromSlotChild = false
        AppsCatalog.open = null
        nativeExternalReturn()
        SlotLog.w("SlotApps", "APPS: $packageName not opened", error)
        SlotToast.makeText(this, "Couldn't open that app.", Toast.LENGTH_SHORT).show()
    }
}

/** Set as Home: Android's own choice of Home app, else its role chooser. */
private fun MainActivity.chooseHomeApp() {
    try {
        returnFromSlotChild = true
        startActivity(Intent(Settings.ACTION_HOME_SETTINGS))
        return
    } catch (error: Exception) {
        returnFromSlotChild = false
        SlotLog.w("SlotApps", "Android Home settings unavailable; trying role chooser", error)
    }
    try {
        val manager = getSystemService(RoleManager::class.java)
        if (manager?.isRoleAvailable(RoleManager.ROLE_HOME) == true) {
            if (manager.isRoleHeld(RoleManager.ROLE_HOME)) {
                nativeExternalReturn()
                SlotToast.makeText(this, "slot. is already your Home app.", Toast.LENGTH_SHORT).show()
            } else {
                returnFromSlotChild = true
                startActivity(manager.createRequestRoleIntent(RoleManager.ROLE_HOME))
            }
            return
        }
    } catch (error: Exception) {
        returnFromSlotChild = false
        SlotLog.w("SlotApps", "Android Home role chooser unavailable", error)
    }
    nativeExternalReturn()
    SlotToast.makeText(this, "No Home app chooser on this device.", Toast.LENGTH_LONG).show()
}
