package fyi.slot.konkr

import android.opengl.GLSurfaceView
import android.os.Looper
import android.os.SystemClock
import android.view.Choreographer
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
    val swapLoop = enabled && nativeRaSwapLoop()
    if (enabled == displaySyncApplied && swapLoop == raSwapLoopApplied) return
    if (enabled) publishDisplayRefresh()
    // Diagnostic-only event: a switch from continuous GL rendering to
    // Choreographer during the first 100ms of gameplay could explain
    // an isolated startup hitch. Do not change frame scheduling here.
    SlotLog.i(TAG, "Game display pacing transition: " +
        (if (swapLoop) "Swap-paced" else if (enabled) "Choreographer" else "Continuous") +
        ", playing=${nativeIsPlaying()}")
    displaySyncApplied = enabled
    raSwapLoopApplied = swapLoop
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
 *  region. Dialogs, games and Android pages retain the fallback toast. */
internal fun MainActivity.tryShelfToast(text: String, long: Boolean, fallback: () -> Unit = {}): Boolean {
    if (!resumed || isDestroyed || !hasView ||
        nativeIsPlaying() || android.os.Looper.myLooper() != android.os.Looper.getMainLooper()) return false
    if (hasWindowFocus() && nativeTryShelfToast(text, long)) {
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
            if (resumed && !nativeIsPlaying() && hasWindowFocus()) {
                nativeQueueShelfToast(text, long)
                wakeCarouselFor(if (long) 4300L else 2700L)
            } else if (++tries < 30 && resumed && !nativeIsPlaying()) {
                uiHandler.postDelayed(this, 50L)
            } else fallback()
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
