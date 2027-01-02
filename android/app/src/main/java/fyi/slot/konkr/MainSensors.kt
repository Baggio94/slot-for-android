package fyi.slot.konkr

import android.hardware.SensorManager
import android.os.SystemClock
import android.os.VibrationEffect
import fyi.slot.konkr.MainActivity.Companion.TAG

/* Motion and light sensors for the games that use them, and rumble. */

internal fun MainActivity.publishSensors() {
    val manager = sensorManager
    val mask = sensorTypes.sumOf { (bit, type) ->
        if (manager?.getDefaultSensor(type) != null) bit else 0
    }
    nativeSensorsAvailable(mask)
}

internal fun MainActivity.updateSensors() {
    val wanted = if (resumed && nativeIsPlaying()) nativeSensorsWanted() else 0
    if (wanted == sensorsListening) return
    val manager = sensorManager ?: return
    manager.unregisterListener(sensorListener)
    for ((bit, type) in sensorTypes) {
        if (wanted and bit == 0) continue
        val sensor = manager.getDefaultSensor(type) ?: continue
        manager.registerListener(sensorListener, sensor, SensorManager.SENSOR_DELAY_GAME)
    }
    sensorsListening = wanted
    holdScreenSide()
    SlotLog.i(TAG, "Sensors listening: $wanted")
}

internal fun MainActivity.stopSensors() {
    if (sensorsListening == 0) return
    sensorManager?.unregisterListener(sensorListener)
    sensorsListening = 0
    holdScreenSide()
}

internal fun MainActivity.stopRumble() {
    if (lastRumbleAmplitude != 0) {
        try { vibrator?.cancel() } catch (_: RuntimeException) { }
    }
    lastRumbleAmplitude = 0
    lastRumbleAt = 0L
    rumbleUntil = 0L
}

internal fun MainActivity.pollRumble() {
    if (!resumed || !nativeGameUnpaused()) { stopRumble(); return }
    val packet = nativePollRumbleStrength()
    val current = packet and 0xffff
    val peak = packet ushr 16
    val strength = maxOf(current, peak)
    val now = SystemClock.elapsedRealtime()
    if (strength == 0) {
        if (now >= rumbleUntil) stopRumble()
        return
    }
    val device = vibrator ?: return
    if (!device.hasVibrator()) return
    try {
        val intensity = if (device.hasAmplitudeControl())
            ((strength + 256) / 257).coerceIn(1, 255)
        else VibrationEffect.DEFAULT_AMPLITUDE
        // A transient gets a brief physical pulse. Renew a sustained
        // signal before expiry, without restarting it on every frame.
        if (peak > current) rumbleUntil = maxOf(rumbleUntil, now + 32L)
        if (intensity != lastRumbleAmplitude || now - lastRumbleAt >= 32L) {
            device.vibrate(VibrationEffect.createOneShot(48L, intensity))
            lastRumbleAt = now
            lastRumbleAmplitude = intensity
        }
        if (current != 0) rumbleUntil = maxOf(rumbleUntil, now + 16L)
    } catch (error: RuntimeException) {
        stopRumble()
        SlotLog.w(TAG, "KONKR rumble unavailable", error)
    }
}
