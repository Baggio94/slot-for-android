package fyi.slot.konkr

import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.SystemClock
import android.view.InputDevice
import fyi.slot.konkr.MainActivity.Companion.TAG

/* The status shown around the shelf: battery, clock, task pill, touchscreen. */

/** Whether a touchscreen is among Android's input devices (beta41):
 *  Controls shows Touchscreen only then. Unknown counts as one. */
internal fun MainActivity.reportTouchscreen() {
    val has = try {
        InputDevice.getDeviceIds().any { id ->
            val device = InputDevice.getDevice(id) ?: return@any false
            !device.isVirtual && device.supportsSource(InputDevice.SOURCE_TOUCHSCREEN)
        }
    } catch (error: Exception) {
        SlotLog.w(TAG, "Touchscreen unknown; Controls keeps it", error)
        true
    }
    try { nativeSetHasTouchscreen(has) } catch (_: UnsatisfiedLinkError) {}
}

/** The task pill's tasks (beta39), sent to the engine when they change. */
internal fun MainActivity.publishTaskPill() {
    if (!hasTaskIndicators) return
    val tasks = ArrayList<TaskPill.Task>()
    slotFolder.copyPercent()?.takeIf { it != 101 }?.let {
        tasks.add(if (it == 100) TaskPill.Task(TaskPill.COPY, "FINALIZING", -1f)
            else TaskPill.Task(TaskPill.COPY, "COPYING $it%", it / 100f))
    }
    slotFolder.syncProgress()?.let { (done, total) ->
        // Files coming in from the folder, counted as they arrive; a
        // Refresh Library's check shows even when none come in.
        tasks.add(if (total > 0) TaskPill.Task(TaskPill.SYNC, "SYNCING $done/$total", done.toFloat() / total)
            else TaskPill.Task(TaskPill.SYNC, "SYNCING", -1f))
    }
    taskIndicators.downloads.pillWords?.let {
        tasks.add(TaskPill.Task(TaskPill.DOWNLOADS, it, taskIndicators.downloads.pillProgress))
    }
    if (rommBusy.isNotEmpty()) tasks.add(TaskPill.Task(TaskPill.ROMM_SAVE, "ROMM SAVE", -1f))
    taskIndicators.library.pillWords?.let {
        tasks.add(TaskPill.Task(TaskPill.SCAN, it, taskIndicators.library.pillProgress))
    }
    val labelWords = taskIndicators.labels.pillWords
    if (labelWords != null) tasks.add(TaskPill.Task(TaskPill.LABELS, labelWords, taskIndicators.labels.pillProgress))
    else if (manualArtworkRefresh.get() && autoLabelsRunning.get()) {
        tasks.add(TaskPill.Task(TaskPill.LABELS, "LABELS", -1f))
    }
    TaskPill.spec(tasks, nativeIsPlaying())?.let {
        nativeSetTaskPill(it)
        if (!nativeIsPlaying()) wakeCarouselRender()
    }
}

/** The clock and battery now (the Rotate woken shut: no old time). */
internal fun MainActivity.refreshSystemStatus() {
    lastStatusPoll = -15000L
    pollSystemStatus()
}

internal fun MainActivity.pollSystemStatus() {
    val now = SystemClock.elapsedRealtime()
    if (now - lastStatusPoll < 15000L) return
    lastStatusPoll = now
    // PR #2 by Its-TroyM: JNI passes locale-independent 24h ASCII;
    // Slot's native saved preference handles 12h AM/PM presentation.
    val clock = java.text.SimpleDateFormat("HH:mm", java.util.Locale.ROOT)
        .format(java.util.Date())
    val battery = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
    val level = battery?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
    val scale = battery?.getIntExtra(BatteryManager.EXTRA_SCALE, -1) ?: -1
    val percent = if (level >= 0 && scale > 0) (100 * level / scale).coerceIn(0, 100)
        else -1
    val state = battery?.getIntExtra(BatteryManager.EXTRA_STATUS, -1) ?: -1
    // Some handhelds (the Retroid Pocket Classic) report NOT_CHARGING or
    // DISCHARGING while on a weak USB port: plugged in counts as charging.
    val plugged = battery?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0
    val charging = state == BatteryManager.BATTERY_STATUS_CHARGING ||
        state == BatteryManager.BATTERY_STATUS_FULL || plugged != 0
    nativeSystemDate(java.text.SimpleDateFormat("EEE d MMM", java.util.Locale.getDefault())
        .format(java.util.Date()))
    nativeSystemStatus(clock, percent, charging)

}
