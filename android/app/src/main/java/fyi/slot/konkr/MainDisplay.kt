package fyi.slot.konkr

import android.opengl.GLSurfaceView
import android.os.Looper
import android.os.Build
import android.os.SystemClock
import android.view.Choreographer
import android.view.Surface
import fyi.slot.konkr.MainActivity.Companion.TAG

/* The display's pace: vsync, refresh rate and when the carousel draws. */

internal fun MainActivity.recordVsync(frameTimeNanos: Long) {
    // One fixed-time record per scheduler VSync; avoid allocations,
    // network calls, EGL queries and render-policy changes.
    val previous = previousUiVsyncFrameNs
    if (previous > 0L && frameTimeNanos > previous) {
        val uiGap = frameTimeNanos - previous
        if (uiGap > 25_000_000L) uiVsyncOver25ms.incrementAndGet()
        if (uiGap > 40_000_000L) uiVsyncOver40ms.incrementAndGet()
    }
    previousUiVsyncFrameNs = frameTimeNanos
    latestVsyncFrameNs = frameTimeNanos
    latestVsyncSequence++
    uiVsyncCallbacks.incrementAndGet()
}

// RETROARCH pacing clocks the core from the panel, so it needs the
// current refresh rate (it can change with the display mode).
internal fun MainActivity.publishDisplayRefresh() {
    val hz = display?.refreshRate ?: 0f
    nativeSetDisplayRefresh(if (hz > 0f) (hz * 1000f).toInt() else 0)
}

internal fun MainActivity.updateDisplaySyncMode() {
    if (!hasView) return
    val enabled = resumed && nativeIsPlaying() && nativeDisplaySyncEnabled()
    val dozing = enabled && nativePauseQuiet()
    val swapLoop = enabled && !dozing && nativeRaSwapLoop()
    if (enabled == displaySyncApplied && swapLoop == raSwapLoopApplied && dozing == pauseDozing) return
    if (enabled) publishDisplayRefresh()
    // Diagnostic-only event: a switch from continuous GL rendering to
    // Choreographer during the first 100ms of gameplay could explain
    // an isolated startup hitch. Do not change frame scheduling here.
    SlotLog.i(TAG, "Game display pacing transition: " +
        (if (dozing) "Paused at rest" else if (swapLoop) "Swap-paced" else if (enabled) "Choreographer" else "Continuous") +
        ", playing=${nativeIsPlaying()}")
    displaySyncApplied = enabled
    raSwapLoopApplied = swapLoop
    pauseDozing = dozing
    if (enabled && !swapLoop) {
        view.renderMode = GLSurfaceView.RENDERMODE_WHEN_DIRTY
        Choreographer.getInstance().removeFrameCallback(vsyncCallback)
        Choreographer.getInstance().postFrameCallback(vsyncCallback)
    } else {
        Choreographer.getInstance().removeFrameCallback(vsyncCallback)
        previousUiVsyncFrameNs = 0L
        view.renderMode = GLSurfaceView.RENDERMODE_CONTINUOUSLY
    }
}

/** A paused menu at rest costs the shader and the battery one frame in
 *  three (at 60 Hz): enough for its clock and what the network brings. */
private const val PAUSE_DRAW_MS = 48L

internal fun MainActivity.drawRestingPause() {
    val now = SystemClock.uptimeMillis()
    if (now - lastPauseDraw < PAUSE_DRAW_MS) return
    lastPauseDraw = now
    view.requestRender()
}

/** Asks a screen with several refresh rates for the game's own (a multiple
 *  of it will do), and for its fastest in the menus: some Androids give
 *  60 Hz to an app that asks nothing. Only a change without a black screen
 *  is accepted (Android 11 cannot promise it, so it is not asked), and a
 *  screen with one rate is never asked. */
internal fun MainActivity.updateDisplayRate() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
    if (!hasView || !resumed) return
    val screen = display ?: return
    val mode = screen.mode ?: return
    val rates = screen.supportedModes
        .filter { it.physicalWidth == mode.physicalWidth && it.physicalHeight == mode.physicalHeight }
        .map { it.refreshRate }
    val wanted = wantedDisplayRate(rates, if (nativeIsPlaying()) nativeGameFps() else 0)
    if (wanted == 0 || wanted == displayRateAsked) return
    val surface = view.surfaceView.holder.surface
    if (!surface.isValid) return
    runCatching {
        surface.setFrameRate(wanted / 1000f,
            if (nativeIsPlaying()) Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE
            else Surface.FRAME_RATE_COMPATIBILITY_DEFAULT,
            Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS)
    }.onFailure { SlotLog.i(TAG, "Screen rate not asked: ${it.message}") }
    displayRateAsked = wanted
    SlotLog.i(TAG, "Screen asked for ${wanted / 1000f} Hz (now ${screen.refreshRate})")
}

/** In mHz, 0 to ask nothing. [gameMilliHz] is 0 in the menus. */
internal fun wantedDisplayRate(rates: List<Float>, gameMilliHz: Int): Int {
    val fastest = rates.maxOrNull() ?: return 0
    if (fastest - rates.min() < 1f) return 0
    return if (gameMilliHz > 0) gameMilliHz else Math.round(fastest * 1000f)
}

// The engine still runs every frame while animating, scrolling, playing,
// or preparing cartridge art. A settled shelf is refreshed at 4 Hz for
// clocks, library scans and asynchronous UI changes.
/** Keeps the shelf drawing every frame for a while (RG Rotate lid). */
internal fun MainActivity.wakeCarouselFor(ms: Long) {
    // Kept even before onResume (the lid opening out of sleep): the
    // cover animation then runs at full rate from its first frame.
    carouselAwakeUntil = maxOf(carouselAwakeUntil, SystemClock.uptimeMillis() + ms)
    wakeCarouselRender()
}

/** Route only the foreground carousel's feedback to the native title
 *  region, a menu's to its buttons' place, the paused game's menus
 *  included. Dialogs, a running game and Android pages retain the toast. */
internal fun MainActivity.tryShelfToast(text: String, long: Boolean, fallback: () -> Unit = {}): Boolean {
    if (isDestroyed || !hasView ||
        android.os.Looper.myLooper() != android.os.Looper.getMainLooper()) return false
    // A picker just closed: Android gives its answer before slot. is back
    // in front (a chosen folder's message was over the buttons, 3.5.0).
    var returning = SlotToast.returning(resumed, started, answered)
    if (!resumed && !returning) return false
    // A game: only its paused menus, in their buttons' place.
    if (nativeIsPlaying()) return hasWindowFocus() && nativeTryShelfToast(text, long)
    if (resumed && hasWindowFocus() && nativeTryShelfToast(text, long)) {
        wakeCarouselFor(if (long) 4300L else 2700L)
        return true
    }
    // An Android window closing: slot. gets its focus back within a few
    // frames; queue the message then, for slot. to show it in its own
    // place (beta16.1). A window that stays open keeps Android's toast.
    var tries = 0
    val retry = object : Runnable {
        override fun run() {
            if (isDestroyed) return
            if (resumed) returning = false
            when (SlotToast.place(resumed, returning, nativeIsPlaying(), hasWindowFocus(), ++tries)) {
                SlotToast.Place.SLOT -> {
                    nativeQueueShelfToast(text, long)
                    wakeCarouselFor(if (long) 4300L else 2700L)
                }
                SlotToast.Place.WAIT -> uiHandler.postDelayed(this, 50L)
                SlotToast.Place.ANDROID -> fallback()
            }
        }
    }
    uiHandler.postDelayed(retry, 50L)
    return true
}

internal fun MainActivity.wakeCarouselRender() {
    if (!hasView || !resumed) return
    carouselAwakeUntil = maxOf(carouselAwakeUntil, SystemClock.uptimeMillis() + 500L)
    if (carouselDozing) {
        carouselDozing = false
        view.renderMode = GLSurfaceView.RENDERMODE_CONTINUOUSLY
    }
    view.requestRender()
}

internal fun MainActivity.updateCarouselPacing() {
    if (!hasView || !resumed) return
    val canDoze = !displaySyncApplied && !nativeIsPlaying() && nativeCarouselQuiet()
        && SystemClock.uptimeMillis() >= carouselAwakeUntil
    if (!canDoze) {
        if (carouselDozing) wakeCarouselRender()
        return
    }
    if (!carouselDozing) {
        carouselDozing = true
        lastCarouselHeartbeat = SystemClock.uptimeMillis()
        view.renderMode = GLSurfaceView.RENDERMODE_WHEN_DIRTY
    }
    val now = SystemClock.uptimeMillis()
    if (now - lastCarouselHeartbeat >= 250L) {
        lastCarouselHeartbeat = now
        view.requestRender()
    }
}

internal fun MainActivity.updateRomWarmCandidate() {
    val next = if (nativeIsPlaying()) null else nativeWarmRomCandidate()
    if (warmedCandidate.getAndSet(next) == next || next == null) return
    try {
        romWarmWorker.execute {
            RomWarmCache.prepare(applicationContext, next,
                shouldContinue = { resumed && !nativeIsPlaying() && warmedCandidate.get() == next },
                superseded = { warmedCandidate.get().let { it != null && it != next } })
        }
    } catch (_: java.util.concurrent.RejectedExecutionException) { /* shutting down */ }
}
