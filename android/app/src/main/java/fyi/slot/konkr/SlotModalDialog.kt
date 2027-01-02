package fyi.slot.konkr

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.graphics.drawable.ColorDrawable
import android.view.Gravity
import android.view.WindowInsets
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * Single native-Slot-style confirmation / form surface for application-owned
 * dialogs. A vertical selected-row list, authentic font and controller legend
 * match Slot's menus. Android-owned permission and IME screens stay native.
 *
 * B cancels; D-pad navigates all fields/actions; A selects (or edits a field).
 * Sensitive confirmations default to the first, caller-provided safe action.
 */
internal class SlotModalDialog(
    private val activity: Activity,
    title: String,
    message: String,
    /** The line above the title, when it isn't a menu's path: a game's name. */
    path: String? = null,
    private val onDismiss: () -> Unit = {},
) {
    private val isRaLogin = title.equals("RETROACHIEVEMENTS", ignoreCase = true)
    private val isRaSignOut = title.equals("SIGN OUT", ignoreCase = true)
    private var busy = false
    private val buttons = ArrayList<TextView>()
    private val secretFields = ArrayList<EditText>()
    private val fields = ArrayList<EditText>()
    /** Each field's label, shown and hidden with it. */
    private val fieldLabels = HashMap<EditText, View>()
    private var messageText: TextView? = null
    /** Rows whose value Left / Right (or A) change: the value's step. */
    private val choices = HashMap<TextView, (Int) -> Unit>()
    private var onL1: (() -> Unit)? = null
    private var onR1: (() -> Unit)? = null
    private lateinit var legend: LinearLayout
    private val dialog = object : Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen) {
        /** Closing: its window still takes the keys while it fades out,
         *  so an A pressed right after B reached it and was lost; they go
         *  to slot. instead (Siham 2026-11-17, Settings after RA). */
        private var closing = false

        override fun dismiss() {
            closing = true
            super.dismiss()
        }

        override fun dispatchKeyEvent(event: KeyEvent): Boolean {
            if (closing) return activity.dispatchKeyEvent(event)
            // Controller keys as the shelf reads them (Settings > Controls),
            // so a swapped A / B works here too (issue #123).
            val keyCode = SlotKeys.menuCode(event)
            if (keyCode == SlotKeys.NONE) return true
            when (keyCode) {
                KeyEvent.KEYCODE_BUTTON_B, KeyEvent.KEYCODE_BACK -> {
                    if (event.action == KeyEvent.ACTION_DOWN &&
                        event.repeatCount == 0 && !busy) {
                        // B while typing closes the keyboard only: the page
                        // and its text stay (Siham 2026-11-09).
                        val imeShown = window?.decorView?.rootWindowInsets
                            ?.isVisible(WindowInsets.Type.ime()) == true
                        val focus = currentFocus
                        if (imeShown && focus is EditText) {
                            (activity.getSystemService(Context.INPUT_METHOD_SERVICE)
                                as? InputMethodManager)?.hideSoftInputFromWindow(focus.windowToken, 0)
                        } else dismiss()
                    }
                    return true
                }
                KeyEvent.KEYCODE_BUTTON_L1, KeyEvent.KEYCODE_BUTTON_R1 -> {
                    val action = if (keyCode == KeyEvent.KEYCODE_BUTTON_L1) onL1 else onR1
                    if (action != null) {
                        if (event.action == KeyEvent.ACTION_DOWN &&
                            event.repeatCount == 0 && !busy) action()
                        return true
                    }
                }
                KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_DPAD_DOWN -> {
                    if (event.action == KeyEvent.ACTION_DOWN &&
                        event.repeatCount == 0 && !busy) {
                        moveFocus(if (keyCode == KeyEvent.KEYCODE_DPAD_DOWN) 1 else -1)
                    }
                    return true
                }
                KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT -> {
                    // Preserve editing/cursor semantics when IME has focus.
                    if (currentFocus is EditText) return super.dispatchKeyEvent(event)
                    if (event.action == KeyEvent.ACTION_DOWN &&
                        event.repeatCount == 0 && !busy) {
                        val step = if (keyCode == KeyEvent.KEYCODE_DPAD_RIGHT) 1 else -1
                        val choice = (currentFocus as? TextView)?.let { choices[it] }
                        if (choice != null) choice(step) else moveFocus(step)
                    }
                    return true
                }
                KeyEvent.KEYCODE_BUTTON_A, KeyEvent.KEYCODE_DPAD_CENTER -> {
                    if (event.action == KeyEvent.ACTION_DOWN &&
                        event.repeatCount == 0 && !busy) {
                        val focus = currentFocus
                        if (focus is EditText) {
                            focus.requestFocus()
                            val imm = activity.getSystemService(Context.INPUT_METHOD_SERVICE)
                                as? InputMethodManager
                            imm?.showSoftInput(focus, InputMethodManager.SHOW_IMPLICIT)
                        } else if (focus is TextView && choices.containsKey(focus)) {
                            choices[focus]?.invoke(1)
                        } else {
                            (focus as? TextView)?.takeIf { it in buttons && it.isEnabled }
                                ?.performClick()
                        }
                    }
                    return true
                }
            }
            return super.dispatchKeyEvent(event)
        }
    }
    private val root = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(SlotUi.menuPixel(activity, 32), SlotUi.menuPixel(activity, 20),
            SlotUi.menuPixel(activity, 32), dp(9))
        setBackgroundColor(SlotUi.menuBackground)
    }
    private val body = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        // The RA heading image contains a ~16 logical-pixel transparent
        // gutter; its first visible letter begins at x=32+16. Native Slot
        // menu entries begin 5 pixels after the title's visible ink.
        // Match the account dashboard: text and inputs begin at x=53.
        // Keep the smaller trailing inset to preserve input-field width.
        // Every form (RomM's too) lines up with it, as the RA page: they
        // sat 16 px left of the title (Siham 2026-11-15).
        val inset = if (isRaSignOut) {
            SlotUi.dp(activity, 12)
        } else {
            SlotUi.menuPixel(activity, 16) + SlotUi.menuEntryInset(activity)
        }
        setPadding(inset, 0, if (isRaSignOut) inset else SlotUi.menuEntryInset(activity), 0)
    }
    private val scroll = ScrollView(activity).apply {
        isVerticalScrollBarEnabled = false
        clipToPadding = false
        isFillViewport = false
    }
    private val actions = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
    }
    private val errorText = SlotUi.label(activity, "", 12f, SlotUi.error, upper = false).apply {
        visibility = View.GONE
        setPadding(0, dp(8), 0, 0)
    }

    private fun focusTargets(): List<View> =
        (fields + buttons).filter { it.isEnabled && it.visibility == View.VISIBLE }

    private fun moveFocus(delta: Int) {
        val items = focusTargets()
        if (items.isEmpty()) return
        val active = items.indexOf(dialog.currentFocus)
        val next = if (active < 0) 0
            else (active + delta + items.size) % items.size
        items[next].requestFocus()
        // Back on the first item: the page's top, the sentence under the
        // title in view again (Siham 2026-11-15).
        if (next == 0) scroll.post { scroll.smoothScrollTo(0, 0) }
    }

    /** Hints' gap: 35 where they fit, down to 18 on a narrow screen; still
     *  too wide, the obvious key goes (A SELECT, else B BACK), as slot.'s
     *  own legends (Siham 2026-11-15). */
    private fun fitLegend() {
        val room = activity.resources.displayMetrics.widthPixels -
            root.paddingLeft - root.paddingRight
        fun widths(): Int {
            var total = 0
            for (i in 0 until legend.childCount) {
                val child = legend.getChildAt(i)
                child.measure(View.MeasureSpec.UNSPECIFIED, View.MeasureSpec.UNSPECIFIED)
                total += child.measuredWidth
            }
            return total
        }
        fun setGap(gap: Int) {
            for (i in 1 until legend.childCount) {
                (legend.getChildAt(i).layoutParams as? LinearLayout.LayoutParams)?.leftMargin = gap
            }
            legend.requestLayout()
        }
        var gaps = (legend.childCount - 1).coerceAtLeast(0)
        if (widths() + gaps * dp(35) <= room) { setGap(dp(35)); return }
        val gap = if (gaps == 0) 0 else ((room - widths()) / gaps).coerceAtLeast(dp(18))
        setGap(gap.coerceAtMost(dp(35)))
        if (widths() + gaps * gap <= room || legend.childCount < 2) return
        val obvious = legendKeys.indexOfFirst { it == "A" }.takeIf { it >= 0 }
            ?: legendKeys.indexOfFirst { it == "B" }.takeIf { it >= 0 } ?: return
        legend.removeViewAt(obvious)
        legendKeys.removeAt(obvious)
        (legend.getChildAt(0)?.layoutParams as? LinearLayout.LayoutParams)?.leftMargin = 0
        gaps = (legend.childCount - 1).coerceAtLeast(0)
        if (gaps > 0) setGap(((room - widths()) / gaps).coerceIn(dp(18), dp(35)))
    }

    /** The keys in the legend, in order (fitLegend drops one by name). */
    private val legendKeys = mutableListOf<String>()

    init {
        root.addView(SlotUi.menuHeader(activity, title, path),
            LinearLayout.LayoutParams(-1, SlotUi.menuPixel(activity, 50)))
        root.addView(View(activity), LinearLayout.LayoutParams(-1,
            SlotUi.menuPixel(activity, if (isRaLogin) 9 else 19)))
        if (message.isNotBlank()) {
            val text = SlotUi.label(activity, message, 15f, SlotUi.menuMuted,
                upper = false).apply {
                setPadding(0, 0, 0, dp(14))
            }
            messageText = text
            scroll.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> scroll.post(::fitMessage) }
            body.addView(text)
        }
        body.addView(errorText)
        scroll.addView(body, android.widget.FrameLayout.LayoutParams(-1, -2))
        root.addView(scroll, LinearLayout.LayoutParams(-1, 0, 1f))
        root.addView(actions, LinearLayout.LayoutParams(-1, -2))
        legend = LinearLayout(activity).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
        }
        legend.addView(SlotUi.nativeHint(activity, "A", "SELECT"))
        legend.addView(SlotUi.nativeHint(activity, "B", "BACK"),
            LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(35) })
        legendKeys.addAll(listOf("A", "B"))
        fitLegend()
        root.addView(legend, LinearLayout.LayoutParams(-1,
            SlotUi.menuPixel(activity, 53)))
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
        dialog.setContentView(root)
        dialog.setCanceledOnTouchOutside(false)
        dialog.setOnDismissListener {
            secretFields.forEach { it.text.clear() }
            onDismiss()
        }
    }

    fun addInput(label: String, hint: String, password: Boolean = false): EditText {
        // Fixed logical pixels are essential on the 960x640 KONKR:
        // high OEM density formerly made two 48dp fields overflow the RA
        // viewport until the first D-pad focus movement scrolled it.
        val labelHeight = if (isRaLogin) SlotUi.menuPixel(activity, 22) else dp(27)
        val fieldHeight = if (isRaLogin) SlotUi.menuPixel(activity, 45) else dp(48)
        val fieldGap = if (isRaLogin) SlotUi.menuPixel(activity, 16) else dp(10)
        val caption = SlotUi.label(activity, label, 13f, SlotUi.menuMuted)
        body.addView(caption,
            LinearLayout.LayoutParams(-1, labelHeight).apply {
                topMargin = if (isRaLogin) SlotUi.menuPixel(activity, 3) else dp(4)
                // Give USERNAME/PASSWORD visible breathing room above the box.
                // The compact 960x640 RA viewport still fits without scrolling.
                if (isRaLogin) bottomMargin = SlotUi.menuPixel(activity, 7)
            })
        // The fields come first: two lines above them in the RA sign-in
        // (Siham 2026-11-15), five in the others.
        messageText?.maxLines = if (isRaLogin) 2 else 5
        val field = SlotUi.field(activity, hint, password)
        if (isRaLogin) {
            // The box is 45 canvas pixels: Android's 48dp minimum and 10dp
            // insets outgrew it on the KONKR and cut the text's top off.
            val side = SlotUi.menuPixel(activity, 13)
            field.setPadding(side, 0, side, 0)
            field.minHeight = 0
            field.minimumHeight = 0
            field.gravity = Gravity.CENTER_VERTICAL or Gravity.START
            field.includeFontPadding = false
        }
        field.contentDescription = label
        body.addView(field, LinearLayout.LayoutParams(-1, fieldHeight).apply {
            bottomMargin = fieldGap
        })
        fields.add(field)
        fieldLabels[field] = caption
        if (password) secretFields.add(field)
        body.removeView(errorText)
        body.addView(errorText)
        return field
    }

    fun addButton(label: String, onClick: () -> Unit): TextView {
        val button = SlotUi.label(activity, label, 16f, SlotUi.menuMuted).apply {
            gravity = Gravity.CENTER_VERTICAL
            val inset = if (isRaSignOut) {
                SlotUi.dp(activity, 12)
            } else SlotUi.menuPixel(activity, 16) + SlotUi.menuEntryInset(activity)
            setPadding(inset, 0, inset, 0)
            isFocusable = true
            isClickable = true
            contentDescription = label
            setOnFocusChangeListener { view, focused ->
                view.background = SlotUi.rowBackground(activity, focused)
                setTextColor(if (focused) SlotUi.menuInk else SlotUi.menuMuted)
            }
            setOnClickListener { if (!busy) onClick() }
        }
        actions.addView(button, LinearLayout.LayoutParams(-1,
            SlotUi.menuPixel(activity, 52)))
        buttons.add(button)
        return button
    }

    /**
     * A row with a value Left / Right (or A) step through, as slot.'s own
     * settings: "REGION   < USA >". [onChange] hears the new index.
     */
    fun addChoice(label: String, values: List<String>, selected: Int, onChange: (Int) -> Unit): TextView {
        var index = selected.coerceIn(0, values.size - 1)
        val row = SlotUi.label(activity, "", 16f, SlotUi.menuMuted).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(SlotUi.menuEntryInset(activity), 0, SlotUi.menuEntryInset(activity), 0)
            isFocusable = true
            contentDescription = label
            setOnFocusChangeListener { view, focused ->
                view.background = SlotUi.rowBackground(activity, focused)
                setTextColor(if (focused) SlotUi.menuInk else SlotUi.menuMuted)
            }
        }
        fun show() { row.text = "$label   < ${values[index]} >" }
        show()
        choices[row] = { step ->
            index = (index + step + values.size) % values.size
            show()
            onChange(index)
        }
        body.addView(row, LinearLayout.LayoutParams(-1, SlotUi.menuPixel(activity, 46)))
        buttons.add(row)
        body.removeView(errorText)
        body.addView(errorText)
        return row
    }

    /** The legend's keys, in place of A SELECT and B BACK. */
    fun setLegend(vararg keys: Pair<String, String>) {
        legend.removeAllViews()
        legendKeys.clear()
        keys.forEachIndexed { i, (key, action) ->
            legend.addView(SlotUi.nativeHint(activity, key, action),
                LinearLayout.LayoutParams(-2, -2).apply { if (i > 0) leftMargin = dp(35) })
            legendKeys.add(key)
        }
        fitLegend()
    }

    /** A bar under the sentence, how far it is on the left, what is left
     *  on the right (HD textures). */
    fun addProgress() {
        val gap = SlotUi.menuPixel(activity, 16)
        val bar = ProgressBar(activity)
        body.addView(bar, LinearLayout.LayoutParams(-1, SlotUi.menuPixel(activity, 9)).apply {
            topMargin = SlotUi.menuPixel(activity, 6)
        })
        val line = LinearLayout(activity).apply { orientation = LinearLayout.HORIZONTAL }
        val label = SlotUi.label(activity, "", 13f, SlotUi.menuInk)
        val left = SlotUi.label(activity, "", 13f, SlotUi.menuMuted)
        line.addView(label, LinearLayout.LayoutParams(0, -2, 1f))
        line.addView(left)
        body.addView(line, LinearLayout.LayoutParams(-1, -2).apply { topMargin = gap })
        progress = Triple(bar, label, left)
    }
    private var progress: Triple<ProgressBar, TextView, TextView>? = null

    fun setProgress(done: Float, label: String, left: String) {
        val (bar, labelText, leftText) = progress ?: return
        bar.done = done
        if (labelText.text.toString() != label) labelText.text = label
        if (leftText.text.toString() != left) leftText.text = left
    }

    /** The handheld doesn't sleep while this window waits for something. */
    fun keepScreenOn() { root.keepScreenOn = true }

    private class ProgressBar(context: Context) : View(context) {
        private val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
        var done = 0f
            set(value) { if (field != value) { field = value; invalidate() } }
        override fun onDraw(canvas: android.graphics.Canvas) {
            val w = width.toFloat(); val h = height.toFloat()
            paint.color = SlotUi.selected
            canvas.drawRoundRect(0f, 0f, w, h, h / 2, h / 2, paint)
            if (done <= 0f) return
            paint.color = SlotUi.menuInk
            // Never narrower than its round ends.
            canvas.drawRoundRect(0f, 0f, (w * done).coerceIn(h, w), h, h / 2, h / 2, paint)
        }
    }

    /** The sentence under the title, for a form with several modes. */
    fun setMessage(message: String) {
        messageText?.text = message
        scroll.post(::fitMessage)
    }

    /** A window without fields shows its whole sentence, in smaller letters
     *  where they are what it takes: no key scrolls it, and on the Rotate's
     *  square screen HD Textures ended at "They can slow some games down a". */
    private fun fitMessage() {
        val view = messageText ?: return
        val width = view.width - view.paddingLeft - view.paddingRight
        if (fields.isNotEmpty() || width <= 0) return
        val error = if (errorText.visibility == View.VISIBLE) errorText.height else 0
        fun pixels(sp: Float) = android.util.TypedValue.applyDimension(
            android.util.TypedValue.COMPLEX_UNIT_SP, sp, activity.resources.displayMetrics)
        val sp = messageSize(scroll.height - error) { size ->
            val paint = android.text.TextPaint(view.paint).apply { textSize = pixels(size) }
            android.text.StaticLayout.Builder.obtain(view.text, 0, view.text.length, paint, width)
                .setIncludePad(false).setUseLineSpacingFromFallbacks(true)
                .setBreakStrategy(view.breakStrategy)
                .setHyphenationFrequency(view.hyphenationFrequency)
                .build().height + view.paddingBottom
        }
        if (view.textSize != pixels(sp)) view.textSize = sp
    }

    /** Shows or hides a field with its label (a form's other mode). */
    fun setFieldVisible(field: EditText, visible: Boolean) {
        val state = if (visible) View.VISIBLE else View.GONE
        field.visibility = state
        fieldLabels[field]?.visibility = state
        if (!visible && dialog.currentFocus == field) focusTargets().firstOrNull()?.requestFocus()
    }

    /** L1 and R1 switch a form's modes; the legend names them in place of
     *  A, an obvious key, so it still fits narrow screens. */
    fun setShoulders(left: String, right: String, onLeft: () -> Unit, onRight: () -> Unit) {
        onL1 = onLeft
        onR1 = onRight
        legend.removeAllViews()
        legend.addView(SlotUi.nativeHint(activity, "L1", left))
        legend.addView(SlotUi.nativeHint(activity, "R1", right),
            LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(35) })
        legend.addView(SlotUi.nativeHint(activity, "B", "BACK"),
            LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(35) })
        legendKeys.clear()
        legendKeys.addAll(listOf("L1", "R1", "B"))
        fitLegend()
    }

    /** The first field or button shown, focused. */
    fun focusFirst() {
        focusTargets().firstOrNull()?.let(::focusStart)
    }

    /** A page of buttons only (RomM's account page) opened with nothing
     *  selected when Android was in touch mode, where a plain button can't
     *  take focus (Siham 2026-11-10): the first one is made able to. */
    private fun focusStart(view: View) {
        if (view.requestFocus()) return
        view.isFocusableInTouchMode = true
        view.requestFocus()
    }

    fun setError(message: String) {
        errorText.text = message
        errorText.visibility = if (message.isBlank()) View.GONE else View.VISIBLE
    }

    fun setBusy(value: Boolean) {
        busy = value
        buttons.forEach { it.isEnabled = !value; it.alpha = if (value) .52f else 1f }
        dialog.setCancelable(!value)
    }

    fun show() {
        dialog.show()
        dialog.window?.apply {
            setWindowAnimations(R.style.SlotWindowAnimation)
            setBackgroundDrawable(ColorDrawable(SlotUi.menuBackground))
            addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN)
            setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN or
                WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
            setLayout(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT)
            decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_FULLSCREEN or
                View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
        }
        // Safe first choice on confirmations; first editable field on forms.
        // The initial focused EditText must not rely on D-pad scrolling to
        // finish its layout. Start at the top after all inputs are measured.
        scroll.post { scroll.scrollTo(0, 0) }
        (fields.firstOrNull { it.visibility == View.VISIBLE } ?: buttons.firstOrNull())?.let { first ->
            focusStart(first)
            // A window not laid out yet can refuse it: once more after.
            first.post { if (dialog.currentFocus == null) focusStart(first) }
        }
    }

    fun dismiss() = dialog.dismiss()
    fun isShowing(): Boolean = dialog.isShowing
    private fun dp(amount: Int) = SlotUi.dp(activity, amount)

    companion object {
        /** The largest letters, from the usual 15 down to 11, whose sentence
         *  is no taller than [room]. */
        fun messageSize(room: Int, heightAt: (Float) -> Int): Float =
            listOf(15f, 14f, 13f, 12f).firstOrNull { heightAt(it) <= room } ?: 11f
    }
}
