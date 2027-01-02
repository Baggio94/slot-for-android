package fyi.slot.konkr

import android.widget.FrameLayout
import android.widget.ImageView
import fyi.slot.konkr.MainActivity.Companion.TAG

/* The start-up splash: slot.'s boot logo until the first frame. Started by a
 * frontend for a game, no logo (Siham 2026-12-31): the same dark screen, until
 * the engine draws. It stayed over the game, already playing, for 0.8 s. */

internal object StartSplash {
    /** The logo's time over the shelf, then its fade. */
    const val LOGO_MS = 650L
    const val FADE_MS = 220L

    /** slot. opens for itself, not for a frontend's game. One Android only
     *  brings back ([broughtBack]) opens on its shelf: the logo. */
    fun showsLogo(frontendGame: Boolean, broughtBack: Boolean): Boolean = !frontendGame || broughtBack

    /** The game's ask comes just after such a slot. is made (closed while a
     *  game played, by Cocoon or by Android itself), before anything is
     *  drawn: its logo goes. */
    fun dropsLogo(frontendGame: Boolean, logo: Boolean): Boolean = frontendGame && logo

    /** A frontend's game waits until slot. is seen: Android showed it up to
     *  0.2 s after that game's screen had come on. */
    fun gameWaits(frontendGame: Boolean, broughtBack: Boolean): Boolean = !showsLogo(frontendGame, broughtBack)

    /** How long the splash stays once the engine is ready to draw. */
    fun staysFor(logo: Boolean): Long = if (logo) LOGO_MS else 0L
}

/** onCreate, the engine loaded: the game's screen comes on once slot. is on
 *  screen (StartScreen, runtime/frontend.rs). Android has no start screen of
 *  its own over that game (values-v31/slot_launch_theme.xml). */
internal fun MainActivity.holdGameUntilSeen(frontendGame: Boolean, broughtBack: Boolean) {
    if (StartSplash.gameWaits(frontendGame, broughtBack)) nativeStartScreen(true)
}

/** Android has slot. on screen (onEnterAnimationComplete). */
internal fun MainActivity.slotIsSeen() = nativeStartScreen(false)

internal fun MainActivity.showSlotStartupSplash(frame: FrameLayout, withLogo: Boolean) {
    startupLogo = withLogo
    // slot.'s wordmark, drawn as vector paths so it stays sharp at any size.
    val logo = if (!withLogo) null else try {
        getDrawable(R.drawable.slot_boot_wordmark_vector)
    } catch (error: Exception) {
        SlotLog.w(TAG, "Boot wordmark unavailable", error)
        null
    } ?: return

    val overlay = FrameLayout(this).apply {
        setBackgroundColor(getColor(R.color.slot_start_background))
        isFocusable = false
        isClickable = false
    }
    if (logo != null) {
        val image = ImageView(this).apply {
            setImageDrawable(logo)
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "slot. boot logo"
        }
        overlay.addView(image, FrameLayout.LayoutParams(-1, -1))
    }
    frame.addView(overlay, FrameLayout.LayoutParams(-1, -1))
    startupSplash = overlay
}

/** onNewIntent: a frontend's game for a slot. still starting. */
internal fun MainActivity.splashForNewIntent(frontendGame: Boolean) {
    val splash = startupSplash ?: return
    if (!StartSplash.dropsLogo(frontendGame, startupLogo)) return
    startupLogo = false
    (splash as? FrameLayout)?.removeAllViews()
}

internal fun MainActivity.hideSlotStartupSplash() {
    val splash = startupSplash ?: return
    if (!startupLogo) {
        (splash.parent as? FrameLayout)?.removeView(splash)
        startupSplash = null
        return
    }
    splash.animate().alpha(0f).setDuration(StartSplash.FADE_MS).withEndAction {
        (splash.parent as? FrameLayout)?.removeView(splash)
        startupSplash = null
    }.start()
}
