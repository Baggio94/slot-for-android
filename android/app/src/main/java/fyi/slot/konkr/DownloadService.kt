package fyi.slot.konkr

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock

/**
 * RomM's downloads go on with the screen off or another app in front: Android
 * stops the network of an app out of sight within minutes, unless it says
 * what it does with a notification. Up only while games download.
 */
class DownloadService : Service() {
    private var cpu: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    @Suppress("DEPRECATION")
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // Always first, even when the downloads ended in the meantime:
        // Android closes an app whose service was asked for and never showed.
        startForeground(NOTIFICATION, notification(this, progress))
        synchronized(DownloadService) {
            running = this
            if (batches == 0) { finish(); return START_NOT_STICKY }
        }
        if (cpu == null) cpu = getSystemService(PowerManager::class.java)
            ?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "slot:downloads")
            ?.apply { setReferenceCounted(false); acquire(LONGEST_MS) }
        if (wifi == null) wifi = applicationContext.getSystemService(WifiManager::class.java)
            ?.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "slot:downloads")
            ?.apply { setReferenceCounted(false); acquire() }
        return START_NOT_STICKY
    }

    @Suppress("DEPRECATION")
    private fun finish() {
        running = null
        stopForeground(true)
        stopSelf()
    }

    override fun onDestroy() {
        synchronized(DownloadService) { if (running === this) running = null }
        cpu?.takeIf { it.isHeld }?.release()
        wifi?.takeIf { it.isHeld }?.release()
        cpu = null
        wifi = null
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "downloads"
        private const val NOTIFICATION = 41
        /** The processor is let go after this long, whatever happened. */
        private const val LONGEST_MS = 6 * 60 * 60 * 1000L

        private var batches = 0
        private var running: DownloadService? = null
        /** Games done, games in the batch, the current one's percent. */
        private var progress = intArrayOf(0, 0, -1)
        private var shownAt = 0L

        /** A batch was asked for, slot. in front (Android refuses a service
         *  started from behind: the download then goes on as before). */
        fun begin(context: Context, games: Int) {
            SleepWork.begin(SleepWork.Kind.DOWNLOAD)
            synchronized(this) {
                if (batches++ == 0) progress = intArrayOf(0, games, -1)
                if (running != null) return
            }
            try {
                context.startForegroundService(Intent(context, DownloadService::class.java))
            } catch (error: Exception) {
                SlotLog.w("SlotRomm", "Download service refused: ${error.message}")
            }
        }

        fun progress(done: Int, total: Int, percent: Int) {
            synchronized(this) {
                val game = progress[0] != done || progress[1] != total
                progress = intArrayOf(done, total, percent)
                val service = running ?: return
                // Android drops a notification updated too often.
                val now = SystemClock.elapsedRealtime()
                if (!game && now - shownAt < 1_000L) return
                shownAt = now
                service.getSystemService(NotificationManager::class.java)
                    ?.notify(NOTIFICATION, notification(service, progress))
            }
        }

        fun end() {
            SleepWork.end(SleepWork.Kind.DOWNLOAD)
            synchronized(this) {
                batches = (batches - 1).coerceAtLeast(0)
                if (batches == 0) running?.finish()
            }
        }

        /** "Game 3 of 12", or how far the only one is. */
        internal fun words(progress: IntArray): String {
            val (done, total, percent) = progress
            val how = if (percent in 0..100) "$percent%" else ""
            return if (total <= 1) how
                else "Game ${(done + 1).coerceAtMost(total)} of $total" + if (how.isEmpty()) "" else " · $how"
        }

        private fun notification(context: Context, progress: IntArray): Notification {
            context.getSystemService(NotificationManager::class.java)?.createNotificationChannel(
                NotificationChannel(CHANNEL, "Downloads", NotificationManager.IMPORTANCE_LOW)
                    .apply { setShowBadge(false) })
            val back = context.packageManager.getLaunchIntentForPackage(context.packageName)
            return Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_launcher_monochrome_vector)
                .setContentTitle("Downloading from RomM")
                .setContentText(words(progress))
                .setProgress(100, progress[2].coerceIn(0, 100), progress[2] !in 0..100)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setCategory(Notification.CATEGORY_PROGRESS)
                .apply {
                    if (back != null) setContentIntent(PendingIntent.getActivity(context, 0, back,
                        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
                }
                .build()
        }
    }
}
