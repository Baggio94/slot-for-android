package fyi.slot.konkr

import android.content.Context
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast

/**
 * The app's short messages, drawn like slot.'s own pills: a rounded charcoal
 * plate with slot.'s font. On the shelf, MainActivity draws them itself
 * (tryShelfToast); anywhere else they are an Android Toast at the bottom.
 * Foreground only: no overlay permission and no notification channel.
 */
internal object SlotToast {
    fun makeText(context: Context, message: CharSequence, duration: Int): Toast {
        val friendly = userMessage(message.toString())
        // slot.'s canvas pixels (480 high), like its own pills (beta14).
        val unit = SlotUi.canvasScale(context)
        fun dp(value: Int) = (value * unit + 0.5f).toInt()

        return try {
            val background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                // The in-game pill's ground: fully rounded, no hairline.
                setColor(Color.argb(224, 20, 22, 24))
                cornerRadius = dp(40).toFloat()
            }
            val row = LinearLayout(context).apply {
                orientation = LinearLayout.HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(14), dp(5), dp(14), dp(5))
                this.background = background
                elevation = 0f
            }
            val text = TextView(context).apply {
                // As written, like slot.'s pills, at their text size.
                this.text = friendly
                setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, 15f * unit)
                includeFontPadding = false
                gravity = Gravity.CENTER
                maxWidth = (context.resources.displayMetrics.widthPixels - dp(48)).coerceAtLeast(dp(100))
                typeface = SlotUi.font(context)
                letterSpacing = .09f
                setTextColor(SlotUi.ink)
                maxLines = 3
                contentDescription = friendly
            }
            row.addView(text, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ))
            @Suppress("DEPRECATION")
            object : Toast(context.applicationContext) {
                fun showAndroid() {
                    // Over a game: it goes with the game (3.4.0-beta4).
                    if (context is MainActivity && context.nativeIsPlaying()) {
                        overGame = this
                        overGameAt = android.os.SystemClock.uptimeMillis()
                    }
                    super.show()
                }
                override fun show() {
                    if (context is MainActivity &&
                        context.tryShelfToast(friendly, duration == LENGTH_LONG) { showAndroid() }) return
                    showAndroid()
                }
            }.apply {
                this.duration = duration
                setGravity(Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL, 0,
                    (context.resources.displayMetrics.heightPixels * .085f).toInt().coerceAtLeast(dp(24)))
                view = row
            }
        } catch (_: Exception) {
            // A device-specific toast restriction must never break an action.
            Toast.makeText(context, friendly, duration)
        }
    }

    enum class Place { SLOT, WAIT, ANDROID }

    /** Whether slot. is on its way back in front: an Android page over it
     *  closed ([started]), or gave its [answered] result, which Android 12
     *  hands over while slot. is still stopped. */
    fun returning(resumed: Boolean, started: Boolean, answered: Boolean): Boolean =
        !resumed && (started || answered)

    /** Where a message goes: slot.'s own place as soon as it is in front
     *  again, Android's toast when another window stays over it.
     *  [returning]: slot. is on its way back from an Android page. */
    fun place(resumed: Boolean, returning: Boolean, playing: Boolean, focused: Boolean, tries: Int): Place = when {
        playing -> Place.ANDROID
        resumed && focused -> Place.SLOT
        tries < 30 && (resumed || returning) -> Place.WAIT
        else -> Place.ANDROID
    }

    /** The message last shown over a game, by Android. */
    @Volatile private var overGame: Toast? = null
    @Volatile private var overGameAt = 0L

    /** The game closed: its message doesn't stay over the shelf. One said
     *  as it closed (a save kept, a state not written) stays. */
    fun closeGameMessage() {
        val toast = overGame ?: return
        overGame = null
        if (android.os.SystemClock.uptimeMillis() - overGameAt >= 150L) toast.cancel()
    }

    internal fun userMessage(raw: String): String {
        val msg = raw.trim()
        if (msg.isEmpty()) return "Done."
        return when {
            msg.startsWith("Multiplayer:", true) && msg.length > 90 ->
                "Multiplayer failed. Check both consoles."
            msg.contains("java.lang.", true) || msg.contains("Exception:", true) ||
                msg.contains("content://", true) ->
                "Something went wrong. Check your files."
            else -> msg
        }
    }
}
