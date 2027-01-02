package fyi.slot.konkr

import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.os.Build
import android.view.InputDevice
import android.view.KeyEvent

/**
 * Which way up slot. is shown (issue #167). Some controllers that hold a phone
 * have its USB port on the left, others on the right: slot. was upside down in
 * half of them. A phone turns slot. to the landscape it is held in, never to
 * portrait. A handheld only has one way up: slot. stays as it always was there,
 * and on anything it isn't sure of.
 */
internal object ScreenSide {
    /** Makers of handhelds, as Android's maker, brand or model says them:
     *  a word of theirs ("Retroid Pocket 6"), or its start ("RG405M"). */
    private val HANDHELD_WORDS = setOf("konkr", "ayaneo", "retroid", "moorechip", "anbernic", "rg", "ayn",
        "mangmi", "gpd", "powkiddy", "abxylute",
        // The KONKR Pocket Advance's own (maker ARBOR, model GT78-VN).
        "arbor", "gt78")
    private val HANDHELD_CODE = Regex("(rg|odin)\\d.*")

    fun isHandheld(maker: String, brand: String, model: String): Boolean =
        "$maker $brand $model".lowercase(java.util.Locale.ROOT).split(Regex("[^a-z0-9]+"))
            .any { it in HANDHELD_WORDS || HANDHELD_CODE.matches(it) || it == "odin" }

    /** A phone makes calls, and has no gamepad of its own: a controller that
     *  holds it is plugged in. Both, as a handheld's Android may be a phone's. */
    fun isPhone(telephony: Boolean, ownGamepad: Boolean, maker: String, brand: String, model: String): Boolean =
        telephony && !ownGamepad && !isHandheld(maker, brand, model)

    /** What slot. asks Android for. [tilting]: a game is played by tilting,
     *  and the screen must not turn over under it. */
    fun orientation(square: Boolean, phone: Boolean, tilting: Boolean): Int = when {
        // A square panel (RG Rotate) has no landscape: asking for one
        // turned the screen 90 degrees for an instant on each unlock.
        square -> ActivityInfo.SCREEN_ORIENTATION_NOSENSOR
        !phone -> ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
        tilting -> ActivityInfo.SCREEN_ORIENTATION_LOCKED
        else -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    }

    fun ofThisDevice(activity: MainActivity): Boolean = isPhone(
        activity.packageManager.hasSystemFeature(PackageManager.FEATURE_TELEPHONY), ownGamepad(),
        Build.MANUFACTURER.orEmpty(), Build.BRAND.orEmpty(), Build.MODEL.orEmpty())

    /** A gamepad inside the device. Its buttons are asked for: a phone's
     *  fingerprint reader may say it is a D-pad. */
    private fun ownGamepad(): Boolean = InputDevice.getDeviceIds().any { id ->
        val device = InputDevice.getDevice(id)
        device != null && !device.isVirtual && !device.isExternal &&
            (device.sources and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD &&
            device.hasKeys(KeyEvent.KEYCODE_BUTTON_A)[0]
    }
}

/** At the start, and as a game begins or stops reading the phone's tilt. The
 *  manifest's landscape is the handhelds': nothing is asked of Android there. */
internal fun MainActivity.holdScreenSide() {
    if (!onPhone && !squarePanel) return
    val wanted = ScreenSide.orientation(squarePanel, onPhone,
        sensorsListening and (MainActivity.SENSOR_ACCELEROMETER or MainActivity.SENSOR_GYROSCOPE) != 0)
    if (requestedOrientation != wanted) requestedOrientation = wanted
}
