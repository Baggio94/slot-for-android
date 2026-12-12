package fyi.slot.konkr

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Library scan feedback in the shared transparent status rail. Visibility
 * is GONE when idle so the other task can take its position automatically.
 */
internal class SlotLibraryRefreshIndicator(context: Context, rail: LinearLayout) {
    private val scale =
        SlotUi.canvasScale(context).coerceIn(1f, 4f)
    private fun dim(n: Int) = (n * scale + .5f).toInt()
    private val root = LinearLayout(context).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dim(3), 0, dim(3), 0)
        isClickable = false
        isFocusable = false
        visibility = View.GONE
    }
    private val spinner = object : View(context) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = dim(2).toFloat()
            strokeCap = Paint.Cap.ROUND
            color = SlotUi.ink
        }
        val arc = RectF()
        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            if (root.visibility != View.VISIBLE) return
            val pad = paint.strokeWidth + 1f
            arc.set(pad, pad, width - pad, height - pad)
            canvas.drawArc(arc,
                (SystemClock.uptimeMillis() / 4L % 360L).toFloat(),
                265f, false, paint)
            postInvalidateDelayed(40L)
        }
    }
    private val caption: TextView =
        SlotUi.label(context, "UPDATING LIBRARY", 9f, SlotUi.ink)
    init {
        root.addView(spinner, LinearLayout.LayoutParams(dim(13), dim(13)))
        caption.setPadding(dim(6), 0, 0, 0)
        val text = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_VERTICAL
        }
        text.addView(caption)
        root.addView(text)
        rail.addView(root, LinearLayout.LayoutParams(-2, dim(22)).apply {
            bottomMargin = dim(2)
            gravity = Gravity.END
        })
    }

    fun setLightTheme(light: Boolean) {
        val ink = if (light) Color.BLACK else SlotUi.ink
        caption.setTextColor(ink)
        if (spinner.paint.color != ink) {
            spinner.paint.color = ink
            spinner.invalidate()
        }
    }

    /** What the task pill says for it (beta39: drawn by the engine), with
     *  its progress, -1 without a count; null when idle. */
    @Volatile var pillWords: String? = null
        private set
    @Volatile var pillProgress = -1f
        private set

    fun show() {
        pillWords = "UPDATING LIBRARY"; pillProgress = -1f
        caption.text = "UPDATING LIBRARY"
        root.visibility = View.VISIBLE
        spinner.invalidate()
    }

    /** Refresh Library: "SCANNING 240/1200" beside the spinner, as the
     * labels' (Siham 2026-11-10); carts found so far while the folders are
     * listed. */
    fun showScan(done: Int, total: Int) {
        pillWords = when {
            total > 0 -> "SCANNING ${done.coerceAtMost(total)}/$total"
            done > 0 -> "SCANNING $done"
            else -> "SCANNING"
        }
        pillProgress = if (total > 0) done.coerceAtMost(total).toFloat() / total else -1f
        caption.text = when {
            total > 0 -> "SCANNING ${done.coerceAtMost(total)}/$total"
            done > 0 -> "SCANNING $done"
            else -> "SCANNING"
        }
        root.visibility = View.VISIBLE
        spinner.invalidate()
    }
    /** Library > RomM's downloads once its page is left: "DOWNLOADING 3/15"
     *  (Siham 2026-11-16), the game being downloaded counted. */
    fun showDownload(done: Int, total: Int) {
        val text = "DOWNLOADING ${(done + 1).coerceAtMost(total)}/$total"
        pillWords = text
        pillProgress = if (total > 0) done.coerceIn(0, total).toFloat() / total else -1f
        if (caption.text != text) caption.text = text
        if (root.visibility != View.VISIBLE) {
            root.visibility = View.VISIBLE
            spinner.invalidate()
        }
    }
    fun hide() {
        pillWords = null
        root.visibility = View.GONE
    }
}
