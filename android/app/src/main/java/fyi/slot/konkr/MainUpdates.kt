package fyi.slot.konkr

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.TAG

/* slot. for Android's own updates: installing a downloaded release. */

/** Asks Android's "install unknown apps" for slot. first, so the
 *  installer follows the download at once (Siham 2026-11-15). */
internal fun MainActivity.installUpdate() {
    if (nativeIsPlaying()) return
    if (pendingUpdateInstall.hasPending) {
        maybeOpenUpdateInstaller()
        return
    }
    if (!packageManager.canRequestPackageInstalls()) {
        try {
            updateAfterPermission = true
            SlotToast.makeText(this, "Allow slot. to install updates.",
                Toast.LENGTH_LONG).show()
            // About stays behind Android's page (it closed on the way
            // there and the player came back to the shelf, 2.4.1).
            nativeExternalBegin()
            returnFromSlotChild = true
            startActivity(Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:$packageName")))
            return
        } catch (error: Exception) {
            updateAfterPermission = false
            returnFromSlotChild = false
            nativeExternalReturn()
            SlotLog.w(TAG, "Cannot open the install permission; downloading first", error)
        }
    }
    slotUpdater.downloadAndInstall { apk ->
        if (!isDestroyed && !isFinishing) {
            pendingUpdateInstall.offer(apk)
            maybeOpenUpdateInstaller()
        }
    }
}

/** A verified download may finish during a short pause or focus loss.
 * Never drop it, start an installer behind another Activity, or open
 * it again automatically after the player cancels Android's installer. */
internal fun MainActivity.maybeOpenUpdateInstaller() {
    if (isDestroyed || isFinishing || !pendingUpdateInstall.hasPending) return
    val apk = pendingUpdateInstall.take(resumed, hasWindowFocus(), nativeIsPlaying()) ?: return
    if (!packageManager.canRequestPackageInstalls()) {
        SlotToast.makeText(this, "Allow slot. to install updates, then retry Install Update.",
            Toast.LENGTH_LONG).show()
        return
    }
    try {
        // Preserve About through onPause, including an installer cancel.
        nativeExternalBegin()
        returnFromSlotChild = true
        slotUpdater.startInstaller(apk)
    } catch (error: Exception) {
        returnFromSlotChild = false
        nativeExternalReturn()
        SlotLog.w(TAG, "User-confirmed installer not available; APK retained for retry", error)
        SlotToast.makeText(this, "Couldn't open Android installer. Retry Install Update.",
            Toast.LENGTH_LONG).show()
    }
}
