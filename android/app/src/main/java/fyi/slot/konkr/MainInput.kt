package fyi.slot.konkr

import android.view.InputDevice
import android.view.InputEvent
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import fyi.slot.konkr.MainActivity.Companion.BUTTONS
import fyi.slot.konkr.MainActivity.Companion.DPAD_KEYS
import org.json.JSONArray
import org.json.JSONObject

/* Controllers and touch, as the engine reads them. */

/** A controller's own device, or null for a key that has none (virtual). */
internal fun MainActivity.controllerOf(event: InputEvent): InputDevice? {
    val device = event.device ?: return null
    return if (device.isVirtual || event.deviceId <= 0) null else device
}

internal fun MainActivity.isController(device: InputDevice): Boolean {
    val sources = device.sources
    return !device.isVirtual && (
        (sources and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
        (sources and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK ||
        (sources and InputDevice.SOURCE_DPAD) == InputDevice.SOURCE_DPAD)
}

/** Tell slot. every controller connected now. The handheld's own input
 *  devices are all one controller, "builtin"; any other is known by its
 *  descriptor, which stays the same when it reconnects. */
internal fun MainActivity.pushControllers() {
    val list = JSONArray()
    knownControllers.clear()
    for (id in InputDevice.getDeviceIds()) {
        val device = InputDevice.getDevice(id) ?: continue
        if (!isController(device)) continue
        knownControllers.add(id)
        list.put(JSONObject()
            .put("id", id)
            .put("name", device.name ?: "Controller")
            .put("fp", if (isBuiltIn(device)) "builtin" else device.descriptor)
            // Its own mark, for the choices made before slot. knew that this
            // one is the handheld's own.
            .put("own", device.descriptor)
            // L3 / R3 (stick clicks): the Hotkeys page offers them only if present.
            .put("sticks", device.hasKeys(KeyEvent.KEYCODE_BUTTON_THUMBL,
                KeyEvent.KEYCODE_BUTTON_THUMBR).all { it })
            // C and Z (six-button pads): Systems' Controls offer a C / Z row.
            // Not to be believed from the handheld's own controls: the
            // 4-button Retroid Pocket Classic says it has them too.
            .put("cz", device.hasKeys(KeyEvent.KEYCODE_BUTTON_C,
                KeyEvent.KEYCODE_BUTTON_Z).all { it })
            // USB vendor:product: the 6-button Retroid Pocket Classic's own
            // controller is 2022:3002 (controls.rs SIX_BUTTON_PADS).
            .put("vp", "%04x:%04x".format(device.vendorId, device.productId)))
    }
    nativeControllers(list.toString())
}

/** The handheld's own controls. Some report as external: the KONKR's
 *  are an internal USB "Microsoft X-box 360 pad" (045e:028e, dumpsys
 *  input 2026-11-06), and a Retroid's may be too. Anbernic's (the RG
 *  Rotate's) is an external "Retrogame_Joypad" (Siham 2026-11-15), and
 *  AYN's (the Odin 3's) an external "Odin Controller" (2026-12-30). */
internal fun MainActivity.isBuiltIn(device: InputDevice): Boolean =
    handheldsOwn(device.isExternal, device.vendorId, device.productId, device.name.orEmpty())

internal fun handheldsOwn(external: Boolean, vendor: Int, product: Int, name: String): Boolean =
    !external ||
        (vendor == 0x045e && product == 0x028e) ||
        name.contains("Retroid", ignoreCase = true) ||
        name.equals("Retrogame_Joypad", ignoreCase = true) ||
        name.equals("Odin Controller", ignoreCase = true)

/** A key (or hat direction) of a controller: to Settings > Controls. */
internal fun MainActivity.sendKey(event: InputEvent, code: Int, pressed: Boolean, stick: Boolean = false) {
    val device = controllerOf(event)
    if (device == null) {
        nativeKey(code, pressed)
        return
    }
    if (event.deviceId !in knownControllers && isController(device)) pushControllers()
    nativePadKey(event.deviceId, code, pressed, stick)
}

/** A D-pad key Android made from a controller's left stick. */
internal fun MainActivity.fromStick(event: KeyEvent): Boolean =
    (event.flags and KeyEvent.FLAG_FALLBACK) != 0 &&
        event.keyCode in DPAD_KEYS

internal fun MainActivity.readsKey(keyCode: Int): Boolean =
    keyCode in BUTTONS || KeyEvent.isGamepadButton(keyCode)

/** A Retroid's built-in controller is connected (its centre key). */
internal fun MainActivity.retroidController(): Boolean = InputDevice.getDeviceIds().any { id ->
    InputDevice.getDevice(id)?.let { !it.isVirtual && it.name.contains("Retroid", ignoreCase = true) } == true
}

internal fun MainActivity.twoSlop(): Float = 24f * resources.displayMetrics.density

internal fun MainActivity.trackTwoFingers(event: MotionEvent) {
    if (!hasView || nativeIsPlaying()) return
    when (event.actionMasked) {
        MotionEvent.ACTION_POINTER_DOWN -> if (event.pointerCount == 2) {
            twoDownAt = event.eventTime
            twoStart = floatArrayOf(event.getX(0), event.getY(0), event.getX(1), event.getY(1))
            twoMoved = 0f; twoDy = 0f; twoFired = false
            view.surfaceView.removeCallbacks(twoHold)
            view.surfaceView.postDelayed(twoHold, 500L)
            // The middle cart rises as under one finger (beta17.1).
            nativeTwoFingers(4)
            wakeCarouselRender()
        } else { twoDownAt = 0L; view.surfaceView.removeCallbacks(twoHold) }
        MotionEvent.ACTION_MOVE -> if (twoDownAt != 0L && event.pointerCount >= 2) {
            val dx = (event.getX(0) - twoStart[0] + event.getX(1) - twoStart[2]) / 2f
            val dy = (event.getY(0) - twoStart[1] + event.getY(1) - twoStart[3]) / 2f
            twoMoved = maxOf(twoMoved, kotlin.math.hypot(dx, dy))
            twoDy = dy
            if (twoMoved >= twoSlop() && !twoFired) {
                view.surfaceView.removeCallbacks(twoHold)
                nativeTwoFingers(5)
            }
        }
        MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
            view.surfaceView.removeCallbacks(twoHold)
            if (twoDownAt != 0L && !twoFired && event.eventTime - twoDownAt < 900L) {
                val h = view.surfaceView.height.toFloat()
                val dx = (event.getX(0) - twoStart[0])
                if (h > 0f && kotlin.math.abs(twoDy) > h * 0.15f && kotlin.math.abs(twoDy) > kotlin.math.abs(dx)) {
                    nativeTwoFingers(if (twoDy > 0f) 2 else 3)
                    wakeCarouselRender()
                } else nativeTwoFingers(5)
            }
            twoFired = twoFired || twoDownAt != 0L
            twoDownAt = 0L
        }
    }
}

/** Touch on the carousel (runtime/touch.rs): one finger, its position
 *  from 0 to 1 across the view. The native side ignores it anywhere but
 *  on the carousel, in a PokeDaisy game (its touchscreen) and in an N64
 *  game (its touch stick). A second finger cancels. */
internal fun MainActivity.sendTouch(event: MotionEvent) {
    if (!hasView) return
    trackTwoFingers(event)
    val playing = nativeIsPlaying()
    val w = view.surfaceView.width.toFloat()
    val h = view.surfaceView.height.toFloat()
    if (w <= 0f || h <= 0f) return
    val action = when (event.actionMasked) {
        MotionEvent.ACTION_DOWN -> 0
        MotionEvent.ACTION_MOVE -> 1
        MotionEvent.ACTION_UP -> 2
        MotionEvent.ACTION_CANCEL, MotionEvent.ACTION_POINTER_DOWN -> 3
        else -> return
    }
    if (action == 1) {
        // Android batches moves to the frame: its samples in between
        // keep a fling's speed exact.
        for (i in 0 until event.historySize) {
            nativeTouch(1, event.getHistoricalX(0, i) / w,
                event.getHistoricalY(0, i) / h, event.getHistoricalEventTime(i))
        }
    }
    nativeTouch(action, event.getX(0) / w, event.getY(0) / h, event.eventTime)
    if (!playing) wakeCarouselRender()
}

// Android batches joystick motion to the next UI frame; RetroArch's
// input queue reads it as soon as it arrives. Do the same for a D-pad
// that reports as a hat. The request only counts once the views are in
// the window and follows the focused view, so it is renewed whenever
// the window gains focus, on both the game view and the window root.
internal fun MainActivity.requestUnbufferedJoystick() {
    for (target in listOf<View>(view.surfaceView, window.decorView)) {
        target.requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_NONE)
        target.requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_JOYSTICK)
    }
}

/** A Back button: the slot. button on every handheld (Siham 2027-01-02; the
 *  Retroids' alone before, and one press ejected on the Odin 3). */
internal fun isSlotBack(keyCode: Int, event: KeyEvent): Boolean =
    isSlotBack(keyCode, event.flags, event.device?.isVirtual ?: true)

/** [virtual]: the navigation bar's or the gesture's Back (onBackPressed).
 *  A fallback is Android's own Back, made from a button nobody took. */
internal fun isSlotBack(keyCode: Int, flags: Int, virtual: Boolean): Boolean =
    keyCode == KeyEvent.KEYCODE_BACK && !virtual &&
        flags and (KeyEvent.FLAG_FALLBACK or KeyEvent.FLAG_VIRTUAL_HARD_KEY) == 0
