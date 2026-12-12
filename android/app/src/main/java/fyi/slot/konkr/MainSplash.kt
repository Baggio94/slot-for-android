package fyi.slot.konkr

import android.graphics.Color
import android.widget.FrameLayout
import android.widget.ImageView
import fyi.slot.konkr.MainActivity.Companion.TAG

/* The start-up splash: slot.'s boot logo until the first frame. */

internal fun MainActivity.showSlotStartupSplash(frame: FrameLayout) {
    // slot.'s wordmark, drawn as vector paths so it stays sharp at any size.
    val logo = try {
        getDrawable(R.drawable.slot_boot_wordmark_vector)
    } catch (error: Exception) {
        SlotLog.w(TAG, "Boot wordmark unavailable", error)
        null
    } ?: return

    val overlay = FrameLayout(this).apply {
        setBackgroundColor(Color.rgb(11, 14, 17))
        isFocusable = false
        isClickable = false
    }
    val image = ImageView(this).apply {
        setImageDrawable(logo)
        scaleType = ImageView.ScaleType.FIT_CENTER
        contentDescription = "slot. boot logo"
    }
    overlay.addView(image, FrameLayout.LayoutParams(-1, -1))
    frame.addView(overlay, FrameLayout.LayoutParams(-1, -1))
    startupSplash = overlay
}

internal fun MainActivity.hideSlotStartupSplash() {
    val splash = startupSplash ?: return
    splash.animate().alpha(0f).setDuration(220L).withEndAction {
        (splash.parent as? FrameLayout)?.removeView(splash)
        startupSplash = null
    }.start()
}
