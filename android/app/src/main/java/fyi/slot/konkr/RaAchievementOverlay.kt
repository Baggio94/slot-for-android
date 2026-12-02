package fyi.slot.konkr

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.LayoutTransition
import android.animation.ValueAnimator
import android.app.Activity
import android.content.Context
import android.os.SystemClock
import org.json.JSONObject
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.animation.DecelerateInterpolator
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
    @Volatile private var destroyed = false
    @Volatile private var serial = 0
    private var popupAnimator: ValueAnimator? = null
    private val popupEase = DecelerateInterpolator(1f)
    private val popupPhaseMs = 330L
    private val indicatorPhaseMs = 180L
    private var progressShown = false
    private var challengeShown = false
    private var progressEpoch = 0
    private var challengeEpoch = 0
    private val challengeViews = LinkedHashMap<Long, Pair<Indicator, FrameLayout>>()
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
    // Sized in slot.'s own canvas pixels (480 high), like its pills and
    // menus, not in Android dp: the popup grows with the screen as slot does.
    private val unit by lazy { SlotUi.canvasScale(activity) }
    private fun dp(x: Int) = (unit * x + 0.5f).toInt()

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
            // slot.'s pills have no outline: the ground alone (beta14).
        }
    }.apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(6), dp(6), dp(14), dp(6))
        background = GradientDrawable().apply {
            // slot.'s in-game pill: the same ground and opacity, fully rounded.
            setColor(Color.argb(224, 20, 22, 24))
            cornerRadius = dp(30).toFloat()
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
        setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, 22f * unit)
        gravity = Gravity.CENTER
        setTextColor(accent)
        background = GradientDrawable().apply {
            setColor(Color.rgb(47, 43, 40))
            cornerRadius = dp(14).toFloat()
        }
    }
    private val texts = LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER_VERTICAL
    }
    private val heading = label(11f, accent).apply { letterSpacing = .05f }
    private val title = label(15f, ink).apply {
        letterSpacing = .05f
        setSingleLine(true)
        ellipsize = android.text.TextUtils.TruncateAt.END
    }
    private val modeLabel = label(11f, accent).apply {
        setSingleLine(true)
        visibility = View.GONE
        letterSpacing = .05f
    }
    private val gameLine = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.CENTER_VERTICAL
    }
    private val subtitle = label(12f, secondary).apply { maxLines = 1; letterSpacing = .05f }
    private val syncMark = label(15f, secondary).apply {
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
        setPadding(dp(3), dp(3), dp(10), dp(3))
        background = GradientDrawable().apply {
            setColor(Color.argb(224, 20, 22, 24))
            cornerRadius = dp(16).toFloat()
        }
    }
    private val progressText = label(13f, ink)
    private val challengeRow = LinearLayout(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        gravity = Gravity.END
        visibility = View.GONE
    }

    init {
        // The badge's corners follow the pill's round end.
        badge.outlineProvider = object : android.view.ViewOutlineProvider() {
            override fun getOutline(view: View, outline: android.graphics.Outline) {
                outline.setRoundRect(0, 0, view.width, view.height, dp(14).toFloat())
            }
        }
        badge.clipToOutline = true
        card.addView(badge, LinearLayout.LayoutParams(dp(46), dp(46)).apply {
            rightMargin = dp(9)
        })
        card.addView(badgeFallback, LinearLayout.LayoutParams(dp(46), dp(46)).apply {
            rightMargin = dp(9)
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
        card.addView(syncMark, LinearLayout.LayoutParams(dp(22), dp(42)))
        indicatorLayer.addView(progressRow, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = dp(4) })
        indicatorLayer.addView(challengeRow, LinearLayout.LayoutParams(-2, -2))
        parent.addView(indicatorLayer, FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.END).apply {
            rightMargin = dp(10)
            bottomMargin = dp(10)
        })
        parent.addView(card, FrameLayout.LayoutParams(dp(340), -2, Gravity.TOP or Gravity.START).apply {
            leftMargin = dp(12)
            topMargin = dp(12)
        })
        card.bringToFront()
    }

    private fun label(size: Float, colour: Int) = TextView(activity).apply {
        typeface = face
        // Canvas pixels: 15 is the text of slot.'s pills, 12 its task rail's.
        setTextSize(android.util.TypedValue.COMPLEX_UNIT_PX, size * unit)
        setTextColor(colour)
        letterSpacing = 0.09f
        includeFontPadding = false
        gravity = Gravity.CENTER_VERTICAL
        ellipsize = android.text.TextUtils.TruncateAt.END
    }

    private fun indicatorBadge(item: Indicator): FrameLayout {
        val frame = FrameLayout(activity).apply {
            background = GradientDrawable().apply {
                setColor(Color.argb(224, 20, 22, 24))
                cornerRadius = dp(8).toFloat()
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

    private val challengeTransition by lazy {
        LayoutTransition().apply {
            for (type in intArrayOf(LayoutTransition.APPEARING, LayoutTransition.DISAPPEARING,
                LayoutTransition.CHANGE_APPEARING, LayoutTransition.CHANGE_DISAPPEARING)) {
                setDuration(type, indicatorPhaseMs)
                setStartDelay(type, 0)
                setInterpolator(type, popupEase)
            }
            disableTransitionType(LayoutTransition.CHANGING)
            setAnimateParentHierarchy(false)
        }
    }

    private fun refreshIndicatorLayer() {
        indicatorLayer.visibility = if (gameplayVisible &&
            (progressRow.visibility == View.VISIBLE || challengeRow.visibility == View.VISIBLE))
            View.VISIBLE else View.GONE
    }

    private fun updateIndicatorVisibility(animate: Boolean = false) {
        val progress = gameplayVisible && lastProgress != null &&
            RaIndicatorPrefs.enabled(activity, "progress")
        val challenges = gameplayVisible && challengeItems.isNotEmpty() &&
            RaIndicatorPrefs.enabled(activity, "challenges")

        if (!animate || !gameplayVisible) {
            ++progressEpoch
            ++challengeEpoch
            progressRow.animate().cancel()
            challengeRow.layoutTransition = null
            progressShown = progress
            challengeShown = challenges
            progressRow.alpha = 1f
            progressRow.translationX = 0f
            progressRow.translationY = 0f
            progressRow.visibility = if (progress) View.VISIBLE else View.GONE
            challengeRow.visibility = if (challenges) View.VISIBLE else View.GONE
        } else {
            if (progress != progressShown) {
                progressShown = progress
                val epoch = ++progressEpoch
                progressRow.animate().cancel()
                if (progress) {
                    if (progressRow.visibility != View.VISIBLE) {
                        progressRow.alpha = 0f
                        progressRow.translationX = dp(7).toFloat()
                        progressRow.translationY = dp(4).toFloat()
                    }
                    progressRow.visibility = View.VISIBLE
                    progressRow.animate().alpha(1f).translationX(0f).translationY(0f)
                        .setDuration(indicatorPhaseMs).setInterpolator(popupEase).start()
                } else {
                    progressRow.animate().alpha(0f).translationX(dp(7).toFloat())
                        .translationY(dp(4).toFloat()).setDuration(indicatorPhaseMs)
                        .setInterpolator(popupEase).withEndAction {
                            if (!destroyed && epoch == progressEpoch && !progressShown) {
                                progressRow.visibility = View.GONE
                                refreshIndicatorLayer()
                            }
                        }.start()
                }
            }
            if (challenges != challengeShown) {
                challengeShown = challenges
                val epoch = ++challengeEpoch
                if (challenges) {
                    challengeRow.visibility = View.VISIBLE
                } else {
                    // Keep the row attached for the disappearing badge.
                    handler.postDelayed({
                        if (!destroyed && epoch == challengeEpoch && !challengeShown) {
                            challengeRow.visibility = View.GONE
                            refreshIndicatorLayer()
                        }
                    }, indicatorPhaseMs)
                }
            }
        }
        refreshIndicatorLayer()
    }

    fun setGameplayVisible(visible: Boolean) {
        if (gameplayVisible == visible) return
        gameplayVisible = visible
        // Returning from a menu restores the last authoritative snapshot,
        // not another entrance animation for every existing challenge.
        updateIndicatorVisibility(false)
    }

    fun clearIndicators() {
        ++progressEpoch
        ++challengeEpoch
        progressRow.animate().cancel()
        challengeRow.layoutTransition = null
        lastProgress = null
        challengeItems = emptyList()
        progressRow.removeAllViews()
        challengeRow.removeAllViews()
        challengeViews.clear()
        updateIndicatorVisibility(false)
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
                // A null snapshot starts the exit animation with its old
                // contents still intact. Counter-only changes update in place.
                if (progress != null && (progress.id != lastProgress?.id || progress.path != lastProgress?.path)) {
                    progressRow.removeAllViews()
                    progressRow.addView(indicatorBadge(progress), LinearLayout.LayoutParams(dp(26), dp(26)))
                    progressRow.addView(progressText, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(6) })
                }
                lastProgress = progress
                if (progress != null) progressText.text = progress.text
            }
            val items = value.optJSONArray("challenges")?.let { array ->
                (0 until minOf(array.length(), 6)).mapNotNull { array.optJSONObject(it)?.let { obj -> item(obj) } }
            }.orEmpty().distinctBy { it.id }
            if (items != challengeItems) {
                val animate = gameplayVisible && RaIndicatorPrefs.enabled(activity, "challenges")
                challengeRow.layoutTransition = if (animate) challengeTransition else null
                val nextIds = items.map { it.id }.toSet()
                for (id in challengeViews.keys.toList()) {
                    val old = challengeViews[id] ?: continue
                    val next = items.firstOrNull { it.id == id }
                    if (id !in nextIds || next?.path != old.first.path) {
                        challengeRow.removeView(old.second)
                        challengeViews.remove(id)
                    }
                }
                // Keep surviving children. LayoutTransition moves them when
                // another badge enters/leaves instead of blinking the row.
                for (challenge in items) {
                    if (challenge.id !in challengeViews) {
                        val badgeView = indicatorBadge(challenge)
                        challengeViews[challenge.id] = challenge to badgeView
                        challengeRow.addView(badgeView, LinearLayout.LayoutParams(dp(26), dp(26)).apply {
                            leftMargin = dp(3)
                        })
                        if (animate && !challengeShown) {
                            badgeView.alpha = 0f
                            badgeView.animate().alpha(1f).setDuration(indicatorPhaseMs).start()
                        }
                    }
                }
                challengeItems = items
            }
            updateIndicatorVisibility(gameplayVisible)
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
            cancelPopupMotion()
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
        val otherContent = dp(6 + 14 + (if (notice.badge != null || notice.earned) 55 else 0) +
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
        val hasBadge = notice.badge != null || notice.earned
        val targetWidth = card.layoutParams.width
        cancelPopupMotion()
        // Views added to the frame since (dialogs, other overlays) would sit
        // over the popup and hide it: put it back on top each time (beta15).
        card.bringToFront()
        card.alpha = 1f
        card.translationY = -dp(100).toFloat()
        card.visibility = View.VISIBLE
        card.post {
            if (seq != serial || destroyed) return@post
            val h = maxOf(card.height, dp(if (hasBadge) 58 else 30))
            val badgeWidth = minOf(targetWidth, dp(6 + 46 + 6))
            if (!hasBadge) {
                // Text-only status/sync notices do not invent a badge.
                card.translationY = 0f
                card.alpha = 0f
                card.animate().alpha(1f).setDuration(180).start()
                handler.postDelayed({
                    if (seq == serial && !destroyed) {
                        card.animate().alpha(0f).setDuration(180).withEndAction {
                            if (seq == serial && !destroyed) showNext()
                        }.start()
                    }
                }, 1750L)
                return@post
            }
            val hiddenY = -(h + dp(14)).toFloat()
            setUnfold(0f, badgeWidth, targetWidth, h)
            card.translationY = hiddenY
            // RetroArch: badge first, then masked horizontal expansion;
            // reverse the two independent phases on exit.
            animatePhase(seq, { t -> card.translationY = hiddenY * (1f - t) }) {
                animatePhase(seq, { t -> setUnfold(t, badgeWidth, targetWidth, h) }) {
                    handler.postDelayed({
                        if (seq == serial && !destroyed) {
                            animatePhase(seq, { t -> setUnfold(1f - t, badgeWidth, targetWidth, h) }) {
                                animatePhase(seq, { t -> card.translationY = hiddenY * t }) {
                                    showNext()
                                }
                            }
                        }
                    }, 4000L)
                }
            }
        }
    }

    private fun setUnfold(t: Float, badgeWidth: Int, fullWidth: Int, h: Int) {
        val fraction = t.coerceIn(0f, 1f)
        val visible = badgeWidth + ((fullWidth - badgeWidth) * fraction).toInt()
        // The card can grow after the popup starts (its badge arriving, a
        // longer line): clip to its height now, never the first one measured,
        // or its bottom is cut off (beta14).
        card.clipBounds = if (fraction >= 1f) null else Rect(0, 0, visible, maxOf(h, card.height))
        // Mask, rather than scale, the already laid out text. This keeps
        // the font, mode label and badge pixels at their final dimensions.
        val offset = ((fullWidth - badgeWidth) * (1f - fraction) * .12f).toInt()
        texts.translationX = -offset.toFloat()
        texts.clipBounds = if (offset > 0) Rect(minOf(offset, texts.width), 0, texts.width, texts.height) else null
        card.invalidate()
    }

    private fun animatePhase(seq: Int, update: (Float) -> Unit, done: () -> Unit) {
        if (destroyed || seq != serial) return
        val animation = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = popupPhaseMs
            interpolator = popupEase
            addUpdateListener {
                if (!destroyed && seq == serial) update(it.animatedValue as Float)
            }
            addListener(object : AnimatorListenerAdapter() {
                private var cancelled = false
                override fun onAnimationCancel(animation: Animator) { cancelled = true }
                override fun onAnimationEnd(animation: Animator) {
                    if (popupAnimator === animation) popupAnimator = null
                    if (!cancelled && !destroyed && seq == serial) done()
                }
            })
        }
        popupAnimator = animation
        animation.start()
    }

    private fun cancelPopupMotion() {
        popupAnimator?.cancel()
        popupAnimator = null
        card.animate().cancel()
        card.clipBounds = null
        texts.clipBounds = null
        texts.translationX = 0f
        card.translationY = 0f
        card.translationX = 0f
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
        popupAnimator?.cancel()
        popupAnimator = null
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
        cancelPopupMotion()
        progressRow.animate().cancel()
        challengeRow.layoutTransition = null
        card.visibility = View.GONE
        loader.shutdownNow()
        indicatorLoader.shutdownNow()
        indicatorLayer.visibility = View.GONE
        indicatorCache.evictAll()
    }
}
