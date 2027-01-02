package fyi.slot.konkr

import android.app.Activity
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View

/**
 * Another way in for frontends that empty the app they start: Cocoon counts a
 * game as open for a while after it is left, whatever its settings, and a game
 * started meanwhile closes everything slot. had open first
 * (FLAG_ACTIVITY_CLEAR_TASK): slot. started again. Seen 3 s and 11 s after
 * the last game, no longer 16 s after (Retroid Pocket Nova, Siham
 * 2026-12-31). This one is alone in a task of its own: it is what gets closed,
 * and it hands the game to the slot. running, as a second slot. does
 * (SlotHome.play), without a screen.
 *
 * It is black first, slot. open or closed: Cocoon, its own screen dark by then,
 * lit the game's page again before slot. was on screen (KONKR Pocket Advance
 * and Retroid Pocket Classic, Siham 2027-01-02). Android 14's start screen
 * came too late to hide it. With slot. closed, up to Android 13, Android also
 * slides in the start screen of an app opened from another, whatever the app
 * asks (KONKR Pocket Advance, Siham 2027-01-01). Once black, slot. starts
 * over it, without that start screen (values-v31/slot_launch_theme.xml), and
 * nothing slides.
 */
class PlayActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private var waits = true

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Read while Android draws the black: no start is longer for it.
        if (!SlotHome.isRunning) Thread { MainActivity.loaded }.start()
        setContentView(View(this))
        @Suppress("DEPRECATION")
        window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
            View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_LAYOUT_STABLE
        main.postDelayed(::play, BLACK_AT_MOST_MS)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) play()
    }

    private fun play() {
        if (!waits || isFinishing || isDestroyed) return
        waits = false
        SlotHome.play(this, stays = true)
        main.postDelayed(::finishAndRemoveTask, UNDER_SLOT_AT_MOST_MS)
    }

    /** slot. is over it: gone before, the frontend would show in between.
     *  Its task goes too: closed by Android (noHistory), each game started
     *  left a slot. in the recent apps (Retroid Pocket Nova, Siham
     *  2027-01-02). Left before slot. came, it goes the same way. */
    override fun onStop() {
        super.onStop()
        finishAndRemoveTask()
    }

    private companion object {
        const val BLACK_AT_MOST_MS = 400L
        const val UNDER_SLOT_AT_MOST_MS = 4_000L
    }
}
