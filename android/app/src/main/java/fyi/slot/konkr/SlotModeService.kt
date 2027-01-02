package fyi.slot.konkr

import android.accessibilityservice.AccessibilityService
import android.content.Intent
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Display
import android.view.KeyEvent
import android.view.accessibility.AccessibilityEvent
import java.nio.ByteBuffer
import java.util.concurrent.Executors

/**
 * The slot. button over an Android game started from slot. (3.5.0): back to
 * slot., whose cart comes out. Settings > Systems > Android > Slot Cap Press
 * says what a press does (NONE by default, as over a ROM: nothing, or the
 * game's Back from a centre button; KEEP OPEN or CLOSE GAME: slot. back as
 * it goes down), Slot Cap Hold what holding it (HOLD_MS) and SELECT+START
 * do (KEEP OPEN by default, as a game's save state). Without a slot cap,
 * On Eject decides both (3.5.0-rc1). The RG Rotate's centre button held
 * half a second: Android's Home then says so.
 * - MODE: the KONKR Pocket Advance's slot. button.
 * - The centre button (BACK from the built-in controller): the RG Rotate's
 *   and the Retroid's slot. button, as in slot. itself.
 * - SELECT and START together, on every device: as a press.
 * Every other key, and these whenever no such game plays, go on as if this
 * service weren't there. Before slot. comes back it takes the game's last
 * picture, which slot.'s screen shows as it goes off. Enabled by the player in Android's accessibility settings
 * (Settings > Systems > Android > Back to slot.).
 */
class SlotModeService : AccessibilityService() {
    override fun onServiceConnected() {
        super.onServiceConnected()
        running = this
    }

    override fun onUnbind(intent: Intent?): Boolean {
        if (running === this) running = null
        return super.onUnbind(intent)
    }

    override fun onDestroy() {
        if (running === this) running = null
        pictures.shutdown()
        super.onDestroy()
    }

    private val handler = Handler(Looper.getMainLooper())
    private val pictures = Executors.newSingleThreadExecutor()
    /** The slot. button's key, down: its up is this service's too. */
    private var slotKeyDown = -1
    /** SELECT and START, down; both down, this service's till both are up. */
    private var selectDown = false
    private var startDown = false
    private var comboTaken = false
    /** Once per return: a second press before slot. is back does nothing. */
    private var leavingAt = -LEAVING_MS

    override fun onKeyEvent(event: KeyEvent): Boolean {
        val code = event.keyCode
        val down = event.action == KeyEvent.ACTION_DOWN
        if (code == KeyEvent.KEYCODE_BUTTON_SELECT || code == KeyEvent.KEYCODE_BUTTON_START) {
            return comboKey(code, down, event.repeatCount)
        }
        // A new press while the last one's up never came: Android kept that
        // up (the RG Rotate's own Home, once the centre button is held half
        // a second), so this press is a press of its own (Siham 2026-12-11:
        // the presses after one went unseen, slot. waiting for its up).
        if (code == slotKeyDown && down && event.repeatCount == 0 && event.downTime != slotKeyDownAt) {
            SlotLog.i(TAG, "slot. button down again: the last press's up never came")
            slotKeyDown = -1
            handler.removeCallbacks(held)
            pressWaiting = false
            swallowed = false
        }
        if (code == slotKeyDown) {
            if (!down) {
                slotKeyDown = -1
                handler.removeCallbacks(held)
                val heldMs = event.eventTime - slotKeyDownAt
                SlotLog.i(TAG, "slot. button up after $heldMs ms${if (event.isCanceled) " (cancelled)" else ""}")
                when {
                    swallowed -> swallowed = false
                    holdCounts && heldMs >= HOLD_MS -> held.run()
                    pressWaiting -> pressed(code)
                }
            }
            return true
        }
        if (!down) return false
        // The RG Rotate's lid shut over the game: slot. back for its cover,
        // the game kept open for the lid's opening. Its key goes on: the
        // lid's repeats reach slot., in front by then, which closes its
        // cover with them.
        if (RgRotate.lidKey(code, event)) {
            if (event.repeatCount == 0 && AndroidGames.playing != null && !AndroidGames.lidShut && !elsewhere()) {
                AndroidGames.lidShut = true
                back("RG Rotate's lid shut")
                AndroidGames.closeOnReturn = false
            }
            return false
        }
        // A second press right after the first brought slot. back: nothing,
        // as a press of its own (it put the cart back in, or started the
        // game afresh held, Siham 2026-12-12).
        if (AndroidGames.playing == null && event.repeatCount == 0 && isSlotKey(event)
            && SystemClock.uptimeMillis() - leavingAt < LEAVING_MS) {
            SlotLog.i(TAG, "slot. button pressed again as slot. comes back: nothing")
            slotKeyDown = code
            slotKeyDownAt = event.downTime
            swallowed = true
            pressWaiting = false
            return true
        }
        // An app opened from APPS: MODE alone brings slot. back, onto APPS.
        // The RG Rotate's and the Retroid's centre key is the apps' Back:
        // they come back with Home (3.5.0).
        if (AndroidGames.playing == null && AppsCatalog.open != null && code == KeyEvent.KEYCODE_BUTTON_MODE) {
            slotKeyDown = code
            if (event.repeatCount == 0) {
                slotKeyDownAt = event.downTime
                swallowed = true
                appBack()
            }
            return true
        }
        if (AndroidGames.playing == null || !isSlotKey(event)) return false
        if (event.repeatCount == 0 && elsewhere()) return false
        slotKeyDown = code
        if (event.repeatCount == 0) {
            slotKeyDownAt = event.downTime
            swallowed = false
            // The RG Rotate's centre button: Android keeps its up once held
            // half a second and sends Home instead. That Home tells slot.
            // the button was held (MainActivity.onPause) (Siham 2026-12-11).
            rotateCentre = RgRotate.device && code == KeyEvent.KEYCODE_BACK
            holdCounts = !rotateCentre
            handler.removeCallbacks(held)
            // Slot Cap Press (3.5.0-rc1): KEEP OPEN or CLOSE GAME, slot. back
            // at once, the hold may change the game's fate; NONE, slot.
            // waits for the hold, a press alone is nothing, or the game's
            // Back from a centre button.
            val press = AndroidGames.press
            pressWaiting = press == AndroidGames.PRESS_NONE
            if (!pressWaiting) {
                if (rotateCentre) AndroidGames.rotateCentreAt = SystemClock.uptimeMillis()
                back("slot. button ${KeyEvent.keyCodeToString(code)}")
                AndroidGames.closeOnReturn = press == AndroidGames.PRESS_CLOSE_GAME
            }
            // The RG Rotate's held centre button: slot. on its way back
            // before Android's own Home, half a second in.
            if (rotateCentre) { if (pressWaiting) handler.postDelayed(held, ROTATE_HOLD_MS) }
            else handler.postDelayed(held, HOLD_MS)
        }
        return true
    }

    private var slotKeyDownAt = 0L
    /** This press can keep the game open by being held. */
    private var holdCounts = true
    /** This press is the RG Rotate's centre button. */
    private var rotateCentre = false
    /** Slot Cap Press NONE: slot. not back yet, waiting for the hold. */
    private var pressWaiting = false
    /** A second press as slot. came back: its up is nothing either. */
    private var swallowed = false
    /** The slot. button held: Slot Cap Hold decides, slot. back if it
     *  wasn't yet. */
    private val held = Runnable {
        if (pressWaiting) {
            pressWaiting = false
            if (rotateCentre) AndroidGames.rotateCentreAt = SystemClock.uptimeMillis()
            back("slot. button held")
        }
        val close = AndroidGames.holdCloses
        if (AndroidGames.closeOnReturn != close) {
            SlotLog.i(TAG, "slot. button held: the Android game ${if (close) "closes" else "stays open"}")
        }
        AndroidGames.closeOnReturn = close
    }

    /** Slot Cap Press NONE, the button up before the hold: nothing, as over
     *  a ROM; the RG Rotate's and the Retroid's centre button (BACK) is the
     *  game's own Back then. */
    private fun pressed(code: Int) {
        pressWaiting = false
        if (code == KeyEvent.KEYCODE_BACK) {
            SlotLog.i(TAG, "slot. button pressed: the game's Back")
            performGlobalAction(GLOBAL_ACTION_BACK)
        } else {
            SlotLog.i(TAG, "slot. button pressed: nothing (Slot Cap Press NONE)")
        }
    }

    private fun isSlotKey(event: KeyEvent): Boolean = when (event.keyCode) {
        KeyEvent.KEYCODE_BUTTON_MODE -> true
        KeyEvent.KEYCODE_BACK -> RgRotate.middleKey(event.keyCode, event) || retroidKey(event)
        else -> false
    }

    /** BACK from a Retroid's built-in controller. Other handhelds' Back stays
     *  the Android game's own. */
    private fun retroidKey(event: KeyEvent): Boolean {
        val device = event.device ?: return false
        return !device.isVirtual && device.name.contains("Retroid", ignoreCase = true)
    }

    /** SELECT and START: the game has the first; with the second, slot.
     *  takes both until they're up (Android cancels the game's first one
     *  as slot. comes to the front). */
    private fun comboKey(code: Int, down: Boolean, repeat: Int): Boolean {
        if (code == KeyEvent.KEYCODE_BUTTON_SELECT) selectDown = down else startDown = down
        if (comboTaken) {
            if (!selectDown && !startDown) comboTaken = false
            return true
        }
        if (down && repeat == 0 && selectDown && startDown && AndroidGames.playing != null && !elsewhere()) {
            comboTaken = true
            back("SELECT and START")
            // As the slot cap held (On Eject without a slot cap).
            AndroidGames.closeOnReturn = AndroidGames.holdCloses
            return true
        }
        return false
    }

    /** From an app opened from APPS: slot. at once, no picture. */
    private fun appBack() {
        val now = SystemClock.uptimeMillis()
        if (now - leavingAt < LEAVING_MS) return
        leavingAt = now
        SlotLog.i(TAG, "slot. button over ${AppsCatalog.open}: back to APPS")
        backToSlot()
    }

    /** The game's picture first, then slot. */
    private fun back(why: String) {
        val now = SystemClock.uptimeMillis()
        if (now - leavingAt < LEAVING_MS) return
        leavingAt = now
        SlotLog.i(TAG, "$why over an Android game: back")
        val serial = AndroidGames.pictureAsked()
        var done = false
        val go = Runnable { if (!done) { done = true; backToSlot() } }
        // Never more than this behind the press, picture or not.
        handler.postDelayed(go, PICTURE_WAIT_MS)
        try {
            takeScreenshot(Display.DEFAULT_DISPLAY, pictures, object : TakeScreenshotCallback {
                override fun onSuccess(screenshot: ScreenshotResult) {
                    // The bitmap holds the buffer on its own.
                    val shown = try {
                        Bitmap.wrapHardwareBuffer(screenshot.hardwareBuffer, screenshot.colorSpace)
                    } catch (error: Exception) {
                        SlotLog.w(TAG, "Android game's picture not wrapped", error)
                        null
                    } finally {
                        screenshot.hardwareBuffer.close()
                    }
                    // Taken: slot. comes back at once, the game no longer
                    // runs on ahead of its picture while it's read
                    // (3.5.0-beta7: a few frames' jump back). The picture
                    // laid over everything until slot. showed it (3.5.0-beta21
                    // and beta22) didn't hide Android 14's transition, drawn
                    // above it: gone (Siham 2026-12-11).
                    handler.post { handler.removeCallbacks(go); go.run() }
                    val picture = if (shown == null) null else try { rgba(shown) } catch (error: Exception) {
                        SlotLog.w(TAG, "Android game's picture not read", error)
                        null
                    }
                    handler.post { AndroidGames.pictureTaken(serial, picture) }
                }

                override fun onFailure(errorCode: Int) {
                    SlotLog.w(TAG, "Android game's picture not taken: $errorCode")
                    handler.post { handler.removeCallbacks(go); go.run() }
                }
            })
        } catch (error: Exception) {
            SlotLog.w(TAG, "Android game's picture not asked", error)
            handler.removeCallbacks(go)
            go.run()
        }
    }

    /** The screenshot as RGBA rows, no wider than PICTURE_MAX_W. */
    private fun rgba(hardware: Bitmap): Triple<ByteArray, Int, Int>? {
        var bitmap = hardware.copy(Bitmap.Config.ARGB_8888, false) ?: return null
        if (bitmap.width > PICTURE_MAX_W) {
            val scaled = Bitmap.createScaledBitmap(bitmap, PICTURE_MAX_W,
                maxOf(1, bitmap.height * PICTURE_MAX_W / bitmap.width), true)
            bitmap.recycle()
            bitmap = scaled
        }
        val bytes = ByteArray(bitmap.width * bitmap.height * 4)
        bitmap.copyPixelsToBuffer(ByteBuffer.wrap(bytes))
        val picture = Triple(bytes, bitmap.width, bitmap.height)
        bitmap.recycle()
        hardware.recycle()
        return picture
    }

    /** slot. to the front: its MainActivity is singleTask. */
    private fun backToSlot() {
        try {
            startActivity(AndroidGames.backToSlot(this)
                .addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT),
                AndroidGames.noTransition(this))
        } catch (error: Exception) {
            SlotLog.w(TAG, "slot. not brought back; Home instead", error)
            performGlobalAction(GLOBAL_ACTION_HOME)
        }
    }

    /** The app whose window last came to the front, as Android tells it. */
    private var frontPackage: String? = null

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event?.eventType != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) return
        event.packageName?.toString()?.let { frontPackage = it }
    }

    /** Another app than the game is in front: the player went to it from
     *  the game (recent apps, a notification). Its keys are its own and
     *  slot. takes no picture of it (3.5.0-beta22). Only an app with a
     *  launcher entry counts: the system's panels, dialogs and keyboards
     *  open over the game are part of it. */
    private fun elsewhere(): Boolean {
        val game = AndroidGames.playing?.let(AndroidGames::packageOf) ?: return false
        val front = frontPackage ?: return false
        if (front == game || front == packageName) return false
        val launchable = try {
            packageManager.getLaunchIntentForPackage(front) != null
        } catch (_: Exception) { false }
        if (launchable) SlotLog.i(TAG, "$front in front, not $game: its keys are its own")
        return launchable
    }

    override fun onInterrupt() {
        handler.removeCallbacks(held)
        slotKeyDown = -1
        pressWaiting = false
        swallowed = false
        selectDown = false
        startDown = false
        comboTaken = false
    }

    companion object {
        private const val TAG = "SlotMode"
        @Volatile private var running: SlotModeService? = null

        /** Settings > Systems > Android > Back to slot., turned off. */
        fun turnOff() {
            running?.disableSelf() ?: SlotLog.w(TAG, "slot. button service not running: nothing to turn off")
        }
        /** The picture's longest wait before slot. comes back anyway. */
        private const val PICTURE_WAIT_MS = 300L
        /** Held this long, the slot. button keeps the game open (the
         *  KONKR Pocket Advance's MODE, as Siham likes it, 2026-12-11). */
        private const val HOLD_MS = 650L
        /** The RG Rotate's centre button held: before Android's own Home,
         *  half a second in, which takes its up. */
        private const val ROTATE_HOLD_MS = 400L
        /** A return under way: further presses wait for slot. */
        private const val LEAVING_MS = 1000L
        /** Wide enough for slot.'s screen; a 1080p panel's picture halved. */
        private const val PICTURE_MAX_W = 1280
    }
}
