package fyi.slot.konkr

import android.app.Activity
import android.content.Context
import android.os.SystemClock
import org.json.JSONObject
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import java.io.File
import java.util.ArrayDeque
import java.util.Locale
import java.util.concurrent.Executors

/**
 * RetroArch-inspired achievement card with Slot's REAL upstream label.ttf.
 * An in-Activity overlay, NOT an Android Toast: precise upper-left placement,
 * cached achievement badge art, no SYSTEM_ALERT_WINDOW permission and no
 * changes to the EGL surface, input, emulation or award synchronisation.
 */
internal object RaIndicatorPrefs {
    private const val FILE = "slot-ra-indicators"
    fun enabled(context: Context, key: String) =
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).getBoolean(key, true)
    fun toggle(context: Context, key: String) {
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit()
            .putBoolean(key, !enabled(context, key)).apply()
    }
}

internal class RaAchievementOverlay(
    private val activity: Activity,
    parent: FrameLayout,
) {
    data class Notice(
        val title: String,
        val detail: String,
        val earned: Boolean,
        val badge: String?,
        // Nullable means ordinary RA notice (not a game-launch status).
        // For the launch notice, true/false is the Android-validated internet
        // snapshot, independent of whether RA data came from the local cache.
        val onlineMode: Boolean? = null,
        val awardId: Long = 0L,
        val offlineEarned: Boolean = false,
        val syncSummary: Boolean = false,
        val syncedCount: Int = 0,
    )

    private val handler = Handler(Looper.getMainLooper())
    private val loader = Executors.newSingleThreadExecutor { task ->
        Thread(task, "slot-ra-badge-ui").apply { priority = Thread.MIN_PRIORITY }
    }
    private val queue = ArrayDeque<Notice>()
    private var showing = false
    private var currentNotice: Notice? = null
    private var destroyed = false
    private var serial = 0
    private val acknowledged = LinkedHashSet<Long>()
    private val offlineEarned = LinkedHashSet<Long>()
    private var deferredCount = 0
    private var deferredAt = 0L
    private var syncSurfaceVisible = false
    private var gameplayVisible = false
    private var lastProgress: Indicator? = null
    private var challengeItems = emptyList<Indicator>()
    private val indicatorLoader = Executors.newSingleThreadExecutor { task ->
        Thread(task, "slot-ra-indicators").apply { priority = Thread.MIN_PRIORITY }
    }
    private val indicatorCache = android.util.LruCache<String, Bitmap>(24)
    private data class Indicator(val id: Long, val path: String, val text: String)
    private val ink = SlotUi.ink
    private val secondary = SlotUi.muted
    private val accent = SlotUi.accent
    private val face: Typeface by lazy { SlotUi.font(activity) }
    private fun dp(x: Int) = (activity.resources.displayMetrics.density * x + 0.5f).toInt()

    // Android 12 clips a one-pixel GradientDrawable stroke at some display
    // densities. Draw this inset outline in the foreground AFTER text/images:
    // all four edges remain visible, including the right-hand side.
    private val outline = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(126, 122, 132)
        style = Paint.Style.STROKE
        strokeWidth = dp(1).toFloat()
    }
    private val card = object : LinearLayout(activity) {
        override fun onDrawForeground(canvas: Canvas) {
            super.onDrawForeground(canvas)
            val inset = outline.strokeWidth / 2 + dp(1)
            if (width > dp(4) && height > dp(4)) {
                canvas.drawRoundRect(
                    RectF(inset, inset, width - inset, height - inset),
                    dp(4).toFloat(), dp(4).toFloat(), outline
                )
            }
        }
    }.apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(5), dp(4), dp(7), dp(4))
        background = GradientDrawable().apply {
            // 92% opaque: subtly reveal gameplay under the popup, without
            // fading the achievement badge, text or crisp foreground border.
            setColor(Color.argb(235, 23, 22, 25))
            cornerRadius = dp(6).toFloat()
        }
        elevation = 0f
        isClickable = false
        isFocusable = false
        visibility = View.GONE
    }
    private val badge = ImageView(activity).apply {
        scaleType = ImageView.ScaleType.FIT_CENTER
        contentDescription = "RetroAchievements badge"
    }
    private val badgeFallback = TextView(activity).apply {
        text = "★"
        // Keep the approved star, but render its backing label consistently.
        typeface = face
        letterSpacing = .09f
        includeFontPadding = false
        textSize = 24f
        gravity = Gravity.CENTER
        setTextColor(accent)
        background = GradientDrawable().apply {
            setColor(Color.rgb(47, 43, 40))
            cornerRadius = dp(3).toFloat()
        }
    }
    private val texts = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER_VERTICAL
    }
    private val heading = label(7.5f, accent).apply { letterSpacing = .05f }
    private val title = label(10.5f, ink).apply {
        letterSpacing = .05f
        setSingleLine(true)
        ellipsize = android.text.TextUtils.TruncateAt.END
    }
    private val modeLabel = label(8.5f, accent).apply {
        setSingleLine(true)
        visibility = View.GONE
        letterSpacing = .05f
    }
    private val gameLine = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
    }
    private val subtitle = label(8f, secondary).apply { maxLines = 1; letterSpacing = .05f }
    private val syncMark = label(13f, secondary).apply {
        typeface = Typeface.DEFAULT
        gravity = Gravity.CENTER
        visibility = View.GONE
    }
    private val indicatorLayer = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.END
        visibility = View.GONE
        isClickable = false
        isFocusable = false
    }
    private val progressRow = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        visibility = View.GONE
        setPadding(dp(2), dp(2), dp(7), dp(2))
        background = GradientDrawable().apply {
            setColor(Color.argb(220, 23, 22, 25))
            cornerRadius = dp(6).toFloat()
        }
    }
    private val progressText = label(12f, ink)
    private val challengeRow = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.END
        visibility = View.GONE
    }

    init {
        card.addView(badge, LinearLayout.LayoutParams(dp(42), dp(42)).apply {
            rightMargin = dp(6)
        })
        card.addView(badgeFallback, LinearLayout.LayoutParams(dp(42), dp(42)).apply {
            rightMargin = dp(6)
        })
        texts.addView(heading)
        // WRAP_CONTENT keeps the mode directly after SHORT titles even when
        // a long subtitle makes the notification card wider.
        // Reserve mode width before the weighted title is measured.
        gameLine.addView(title, LinearLayout.LayoutParams(0, -2, 1f))
        gameLine.addView(modeLabel, LinearLayout.LayoutParams(-2, -2).apply {
            leftMargin = dp(6)
        })
        texts.addView(gameLine, LinearLayout.LayoutParams(-1, -2))
        texts.addView(subtitle, LinearLayout.LayoutParams(-1, -2))
        card.addView(texts, LinearLayout.LayoutParams(0, -2, 1f))
        card.addView(syncMark, LinearLayout.LayoutParams(dp(22), dp(38)))
        indicatorLayer.addView(progressRow, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = dp(4) })
        indicatorLayer.addView(challengeRow, LinearLayout.LayoutParams(-2, -2))
        parent.addView(indicatorLayer, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.END).apply {
            rightMargin = dp(10)
            bottomMargin = dp(10)
        })
        parent.addView(card, FrameLayout.LayoutParams(dp(358), -2, Gravity.TOP or Gravity.START).apply {
            leftMargin = dp(15)
            topMargin = dp(14)
        })
        card.bringToFront()
    }

    private fun label(size: Float, colour: Int) = TextView(activity).apply {
        typeface = face
        textSize = size
        setTextColor(colour)
        letterSpacing = 0.09f
        includeFontPadding = false
        gravity = Gravity.CENTER_VERTICAL
        ellipsize = android.text.TextUtils.TruncateAt.END
    }

    private fun indicatorBadge(item: Indicator): FrameLayout {
        val frame = FrameLayout(activity).apply {
            background = GradientDrawable().apply {
                setColor(Color.argb(220, 23, 22, 25))
                cornerRadius = dp(4).toFloat()
            }
        }
        val fallback = label(13f, accent).apply {
            typeface = Typeface.DEFAULT
            text = "★"
            gravity = Gravity.CENTER
        }
        frame.addView(fallback, FrameLayout.LayoutParams(-1, -1))
        val image = ImageView(activity).apply { scaleType = ImageView.ScaleType.FIT_CENTER }
        frame.addView(image, FrameLayout.LayoutParams(-1, -1))
        if (item.path.isNotBlank()) {
            indicatorCache.get(item.path)?.let {
                image.setImageBitmap(it)
                fallback.visibility = View.GONE
            } ?: indicatorLoader.execute {
                var bitmap: Bitmap? = null
                for (attempt in 0 until 3) {
                    if (Thread.currentThread().isInterrupted || destroyed) break
                    bitmap = loadValidatedBadge(item.path)
                    if (bitmap != null) break
                    if (attempt < 2) try { Thread.sleep(150L) }
                    catch (_: InterruptedException) { break }
                }
                bitmap?.let { loaded ->
                    indicatorCache.put(item.path, loaded)
                    handler.post {
                        if (!destroyed && frame.isAttachedToWindow) {
                            image.setImageBitmap(loaded)
                            fallback.visibility = View.GONE
                        }
                    }
                }
            }
        }
        return frame
    }

    private fun updateIndicatorVisibility() {
        val progress = gameplayVisible && lastProgress != null &&
            RaIndicatorPrefs.enabled(activity, "progress")
        val challenges = gameplayVisible && challengeItems.isNotEmpty() &&
            RaIndicatorPrefs.enabled(activity, "challenges")
        progressRow.visibility = if (progress) View.VISIBLE else View.GONE
        challengeRow.visibility = if (challenges) View.VISIBLE else View.GONE
        indicatorLayer.visibility = if (progress || challenges) View.VISIBLE else View.GONE
    }

    fun setGameplayVisible(visible: Boolean) {
        gameplayVisible = visible
        updateIndicatorVisibility()
    }

    fun clearIndicators() {
        lastProgress = null
        challengeItems = emptyList()
        progressRow.removeAllViews()
        challengeRow.removeAllViews()
        updateIndicatorVisibility()
    }

    fun indicators(raw: String, gameActive: Boolean) {
        if (destroyed || !gameActive) return
        try {
            val value = JSONObject(raw)
            fun item(obj: JSONObject): Indicator = Indicator(
                obj.optLong("id"), obj.optString("badge").takeUnless { it == "null" }.orEmpty(),
                obj.optString("text").take(32))
            val progress = value.optJSONObject("progress")?.let { item(it) }
            if (progress != lastProgress) {
                if (progress?.id != lastProgress?.id || progress?.path != lastProgress?.path) {
                    progressRow.removeAllViews()
                    progress?.let {
                        progressRow.addView(indicatorBadge(it), LinearLayout.LayoutParams(dp(26), dp(26)))
                        progressRow.addView(progressText, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(6) })
                    }
                }
                lastProgress = progress
                progressText.text = progress?.text.orEmpty()
            }
            val items = value.optJSONArray("challenges")?.let { array ->
                (0 until minOf(array.length(), 6)).mapNotNull { array.optJSONObject(it)?.let { obj -> item(obj) } }
            }.orEmpty()
            if (items != challengeItems) {
                challengeItems = items
                challengeRow.removeAllViews()
                for (challenge in items) {
                    challengeRow.addView(indicatorBadge(challenge), LinearLayout.LayoutParams(dp(26), dp(26)).apply {
                        leftMargin = dp(3)
                    })
                }
            }
            updateIndicatorVisibility()
        } catch (_: Exception) { clearIndicators() }
    }

    private fun updateSyncMark(notice: Notice) {
        if (!notice.earned && !notice.syncSummary) {
            syncMark.visibility = View.GONE
            return
        }
        syncMark.visibility = View.VISIBLE
        val synced = notice.syncSummary || notice.awardId in acknowledged
        syncMark.text = if (synced) "✓" else if (notice.offlineEarned) "◷" else "↻"
        syncMark.contentDescription = if (synced) "Synced" else "Sync pending"
        syncMark.setTextColor(if (synced) Color.rgb(147, 205, 162) else secondary)
    }

    fun acknowledge(id: Long, deferred: Boolean) {
        if (id <= 0L || !acknowledged.add(id)) return
        while (acknowledged.size > 256) acknowledged.remove(acknowledged.first())
        val wasOffline = offlineEarned.remove(id)
        currentNotice?.takeIf { it.awardId == id }?.let { updateSyncMark(it) }
        if (deferred || wasOffline) {
            deferredCount++
            deferredAt = SystemClock.elapsedRealtime()
        }
    }

    fun setSyncSurfaceVisible(visible: Boolean) {
        syncSurfaceVisible = visible
        val current = currentNotice
        if (!visible && current?.syncSummary == true) {
            deferredCount += current.syncedCount
            ++serial
            card.animate().cancel()
            card.visibility = View.GONE
            currentNotice = null
            showing = false
            showNext()
        }
        if (visible && !showing && deferredCount > 0 &&
            SystemClock.elapsedRealtime() - deferredAt >= 1800L) {
            val count = deferredCount
            deferredCount = 0
            push(Notice(if (count == 1) "Achievement synced" else "$count achievements synced",
                "", false, null, syncSummary = true, syncedCount = count))
        }
    }

    /** Only called on Activity's main thread. Never blocks gameplay. */
    fun push(notice: Notice) {
        if (destroyed) return
        if (notice.earned && notice.offlineEarned && notice.awardId > 0L &&
            notice.awardId !in acknowledged) {
            offlineEarned.add(notice.awardId)
            while (offlineEarned.size > 256) offlineEarned.remove(offlineEarned.first())
        }
        // Keep real unlocked rewards over ordinary status updates if busy.
        if (queue.size >= 12) {
            val iterator = queue.iterator()
            var removedStatus = false
            while (iterator.hasNext()) {
                if (!iterator.next().earned) {
                    iterator.remove()
                    removedStatus = true
                    break
                }
            }
            if (!removedStatus) queue.removeFirst()
        }
        queue.addLast(notice)
        if (!showing) showNext()
    }

    private fun showNext() {
        if (destroyed) return
        val notice = queue.pollFirst() ?: run {
            showing = false
            currentNotice = null
            card.visibility = View.GONE
            return
        }
        showing = true
        currentNotice = notice
        val seq = ++serial
        val status = notice.title.trim()
        updateSyncMark(notice)
        if (notice.earned) {
            heading.text = "ACHIEVEMENT EARNED"
            title.text = status.uppercase(Locale.ROOT)
            modeLabel.visibility = View.GONE
            subtitle.text = notice.detail.uppercase(Locale.ROOT)
            subtitle.visibility = if (notice.detail.isBlank()) View.GONE else View.VISIBLE
            badge.visibility = View.GONE
            badgeFallback.text = "★"
            badgeFallback.visibility = View.VISIBLE
            loadBadge(notice.badge, seq)
        } else {
            heading.text = "RETROACHIEVEMENTS"
            title.text = status.uppercase(Locale.ROOT)
            // Two independent single-line labels guarantee that the mode
            // can never wrap below a long game title.
            modeLabel.visibility = if (notice.onlineMode != null) View.VISIBLE else View.GONE
            modeLabel.text = when (notice.onlineMode) {
                true -> "ONLINE MODE"
                false -> "OFFLINE MODE"
                null -> ""
            }
            modeLabel.setTextColor(if (notice.onlineMode == true) accent else secondary)
            subtitle.text = notice.detail.uppercase(Locale.ROOT)
            subtitle.visibility = if (notice.detail.isBlank()) View.GONE else View.VISIBLE
            badge.visibility = View.GONE
            badgeFallback.text = "RA"
            badgeFallback.visibility = if (notice.badge != null) View.VISIBLE else View.GONE
            loadBadge(notice.badge, seq)
        }
        // Prefer the natural text width and enlarge only as far as the screen
        // allows. Exceptionally long titles ellipsize rather than wrapping or
        // shrinking the status mode out of view.
        val maxWidth = (activity.resources.displayMetrics.widthPixels * .85f).toInt()
        val minWidth = minOf(dp(120), maxWidth)
        val textPixels = maxOf(
            title.paint.measureText(title.text.toString()) +
                if (modeLabel.visibility == View.VISIBLE)
                    modeLabel.paint.measureText(modeLabel.text.toString()) + dp(8)
                else 0f,
            subtitle.paint.measureText(subtitle.text.toString()),
            heading.paint.measureText(heading.text.toString())
        )
        val otherContent = dp(5 + 7 + (if (notice.badge != null || notice.earned) 48 else 0) +
            (if (notice.earned || notice.syncSummary) 22 else 0))
        val desired = (textPixels + otherContent).toInt() + dp(4)
        (card.layoutParams as? FrameLayout.LayoutParams)?.let {
            it.width = desired.coerceIn(minWidth, maxWidth)
            card.layoutParams = it
            val modeWidth = if (modeLabel.visibility == View.VISIBLE)
                kotlin.math.ceil(modeLabel.paint.measureText(modeLabel.text.toString()).toDouble()).toInt() + dp(8)
                else 0
            // Long titles ellipsize while the ON/OFFLINE MODE label remains
            // fully visible on its own single line.
            modeLabel.minWidth = (modeWidth - dp(6)).coerceAtLeast(0)
            title.maxWidth = (it.width - otherContent - modeWidth).coerceAtLeast(1)
        }
        card.visibility = View.VISIBLE
        card.animate().cancel()
        // Never translate the card beyond its 15dp inset: Android would clip
        // the left border during the entrance. Fade the full card in place.
        card.translationX = 0f
        card.alpha = 0f
        card.animate().alpha(1f).setDuration(220).start()
        handler.postDelayed({
            if (seq == serial && !destroyed) {
                card.animate().alpha(0f)
                    .setDuration(180).withEndAction {
                        if (seq == serial && !destroyed) showNext()
                    }.start()
            }
        }, if (notice.earned) 3600L else if (notice.badge != null) 3200L else 1750L)
    }

    /** Called after game ejection, never for a real earned-achievement toast.
     * A stale launch notification must not remain on the empty cartridge shelf.
     */
    fun dismissGameLaunchNotices() {
        if (destroyed) return
        queue.removeAll { it.onlineMode != null }
        if (currentNotice?.onlineMode == null) return
        // Invalidate delayed fades and pending asynchronous icon loads.
        val cancelled = ++serial
        currentNotice = null
        card.animate().cancel()
        card.animate().alpha(0f).setDuration(130L).withEndAction {
            if (!destroyed && serial == cancelled) {
                card.visibility = View.GONE
                showNext() // earned notices, if any, are preserved
            }
        }.start()
    }

    private fun loadBadge(path: String?, seq: Int) {
        if (path.isNullOrBlank()) return
        loader.execute {
            // The native HTTP worker may still be downloading this exact badge.
            // Retry for a short bounded window, never downloading on UI/GL.
            for (attempt in 0 until 7) {
                if (Thread.currentThread().isInterrupted || destroyed || serial != seq) break
                val bitmap = loadValidatedBadge(path)
                if (bitmap != null) {
                    handler.post {
                        if (seq == serial && !destroyed) {
                            badge.setImageBitmap(bitmap)
                            badge.visibility = View.VISIBLE
                            badgeFallback.visibility = View.GONE
                        } else bitmap.recycle()
                    }
                    break
                }
                if (attempt < 6) {
                    try { Thread.sleep(350L) }
                    catch (_: InterruptedException) {
                        Thread.currentThread().interrupt()
                        break
                    }
                }
            }
        }
    }

    /** Only cached, bounded, app-private RA PNGs; never fetch art on UI thread. */
    private fun loadValidatedBadge(path: String): Bitmap? = runCatching {
        val safeRoot = File(activity.filesDir, "Saves/RetroAchievements").canonicalFile
        val file = File(path).canonicalFile
        if (!file.path.startsWith(safeRoot.path + File.separator) ||
            file.parentFile?.name != "badges" ||
            !file.name.matches(Regex("[A-Za-z0-9_]{1,64}\\.png")) ||
            !file.isFile || file.length() !in 1L..(128L * 1024)
        ) return@runCatching null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        if (bounds.outWidth !in 1..256 || bounds.outHeight !in 1..256) return@runCatching null
        BitmapFactory.decodeFile(file.path)
    }.getOrNull()

    fun destroy() {
        destroyed = true
        ++serial
        queue.clear()
        currentNotice = null
        handler.removeCallbacksAndMessages(null)
        card.animate().cancel()
        card.visibility = View.GONE
        loader.shutdownNow()
        indicatorLoader.shutdownNow()
        indicatorLayer.visibility = View.GONE
        indicatorCache.evictAll()
    }
}
