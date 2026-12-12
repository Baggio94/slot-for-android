package fyi.slot.konkr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.Drawable
import android.text.TextPaint
import android.text.TextUtils
import java.io.File
import java.io.FileOutputStream

/**
 * An Android game's label: its icon, then its name in white on a band of
 * the icon's own colour (Siham 2026-12-10). The Android mould's label is
 * 218 x 252: the icon 218 square, the band 34; drawn here three times over.
 * The cart rounds its corners as its window's floor (cart.rs label_frame).
 */
internal object AndroidGameLabels {
    private const val TAG = "SlotAndroidLabels"
    const val ICON = 654
    const val BAND = 102
    const val WIDTH = ICON
    const val HEIGHT = ICON + BAND

    /** Android's own green, for an icon with no colour to take. */
    private const val ANDROID_GREEN = 0xFF3DDC84.toInt()
    /** The band's brightest: white text stays readable on it. */
    const val MAX_LUMA = 70.0

    /** The labels still to draw, written into Labels; their addresses.
     *  slot.'s own are drawn again when the game is updated (its icon or
     *  name may have changed); a label the player made in Cart Studio is
     *  never touched (3.5.0-beta22). */
    fun ensure(context: Context, games: List<AndroidGames.Game>, shouldContinue: () -> Boolean): List<String> {
        val written = ArrayList<String>()
        val drawnBy = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        for (game in games) {
            if (!shouldContinue()) break
            val target = CartLabelPaths.file(context.filesDir, game.uri)
            val updated = try {
                context.packageManager.getPackageInfo(game.packageName, 0).lastUpdateTime
            } catch (_: Exception) { 0L }
            if (target.exists() && !redraw(context, drawnBy, game, target, updated)) continue
            try {
                val icon = sharpestIcon(context, game.packageName)
                val label = draw(context, icon, game.title)
                try {
                    target.parentFile?.mkdirs()
                    val temp = File(target.parentFile, target.name + ".tmp")
                    FileOutputStream(temp).use { label.compress(Bitmap.CompressFormat.PNG, 100, it) }
                    if (!temp.renameTo(target)) { temp.delete(); continue }
                    drawnBy.edit().putString(game.uri, ours(target, updated)).apply()
                    written += game.uri
                } finally {
                    label.recycle()
                }
            } catch (error: Exception) {
                SlotLog.w(TAG, "Label not drawn for ${game.packageName}", error)
            }
        }
        return written
    }

    /** The labels slot. drew: address -> "update time:file time:length",
     *  or PLAYERS for one the player made. */
    private const val PREFS = "slot_android_labels"
    private const val PLAYERS = "player"

    private fun ours(file: File, updated: Long) = "$updated:${file.lastModified()}:${file.length()}"

    /** Whether the label already there is slot.'s own and the game was
     *  updated since it was drawn. */
    private fun redraw(context: Context, drawnBy: android.content.SharedPreferences,
                       game: AndroidGames.Game, target: File, updated: Long): Boolean {
        // One of ours from 3.5.0-beta1 (654 x 759) is drawn again.
        if (pngSize(target) == OLD_SIZE) return true
        val record = drawnBy.getString(game.uri, null)
        if (record == PLAYERS) return false
        if (record == null) {
            // Drawn before slot. kept a record: ours only if it is exactly
            // what slot. draws now; anything else is the player's.
            val mine = pngSize(target) == (WIDTH to HEIGHT) && sameAsDrawn(context, game, target)
            drawnBy.edit().putString(game.uri, if (mine) ours(target, updated) else PLAYERS).apply()
            return false
        }
        val parts = record.split(':')
        val drawnFor = parts.getOrNull(0)?.toLongOrNull() ?: return false
        if (parts.getOrNull(1)?.toLongOrNull() != target.lastModified() ||
            parts.getOrNull(2)?.toLongOrNull() != target.length()) {
            // Changed since slot. wrote it: Cart Studio's now.
            drawnBy.edit().putString(game.uri, PLAYERS).apply()
            return false
        }
        if (updated <= drawnFor) return false
        SlotLog.i(TAG, "${game.packageName} updated: its label drawn again")
        return true
    }

    /** The same picture, give or take the rounding a PNG's unpremultiplied
     *  edge pixels pick up. */
    private fun alike(a: Bitmap, b: Bitmap): Boolean {
        if (a.width != b.width || a.height != b.height) return false
        val n = a.width * a.height
        val pa = IntArray(n).also { a.getPixels(it, 0, a.width, 0, 0, a.width, a.height) }
        val pb = IntArray(n).also { b.getPixels(it, 0, b.width, 0, 0, b.width, b.height) }
        for (i in 0 until n) {
            val x = pa[i]
            val y = pb[i]
            if (x == y) continue
            for (shift in intArrayOf(0, 8, 16, 24)) {
                if (kotlin.math.abs((x ushr shift and 0xFF) - (y ushr shift and 0xFF)) > 3) return false
            }
        }
        return true
    }

    private fun sameAsDrawn(context: Context, game: AndroidGames.Game, target: File): Boolean = try {
        val saved = android.graphics.BitmapFactory.decodeFile(target.path)
        val fresh = draw(context, sharpestIcon(context, game.packageName), game.title)
        try { saved != null && alike(saved, fresh) } finally { saved?.recycle(); fresh.recycle() }
    } catch (error: Exception) {
        SlotLog.w(TAG, "Label of ${game.packageName} not compared", error)
        false
    }

    private val OLD_SIZE = 654 to 759

    /**
     * The game's launcher icon at its sharpest: the densest the app ships
     * (xxxhdpi, 432 px a layer), not the handheld's own density, which
     * gave a soft label once enlarged (Siham 2026-12-10). Vector icons are
     * sharp at any size either way.
     */
    fun sharpestIcon(context: Context, pkg: String): Drawable {
        val pm = context.packageManager
        val info = pm.getApplicationInfo(pkg, 0)
        try {
            val res = pm.getResourcesForApplication(info)
            val launcher = pm.getLaunchIntentForPackage(pkg)
                ?.let { pm.resolveActivity(it, 0)?.activityInfo?.iconResource } ?: 0
            for (id in listOf(launcher, info.icon).filter { it != 0 }.distinct()) {
                try {
                    res.getDrawableForDensity(id, android.util.DisplayMetrics.DENSITY_XXXHIGH, null)
                        ?.let { return it }
                } catch (_: android.content.res.Resources.NotFoundException) { }
            }
        } catch (error: Exception) {
            SlotLog.w(TAG, "Sharp icon unavailable for $pkg", error)
        }
        return pm.getApplicationIcon(info)
    }

    /** A PNG's width and height, read from its header. */
    fun pngSize(file: File): Pair<Int, Int>? = try {
        val head = ByteArray(24)
        val read = file.inputStream().use { it.read(head) }
        if (read < 24 || head[12] != 'I'.code.toByte() || head[13] != 'H'.code.toByte()) null
        else java.nio.ByteBuffer.wrap(head, 16, 8).let { it.int to it.int }
    } catch (_: java.io.IOException) { null }

    fun draw(context: Context, icon: Drawable, title: String): Bitmap {
        val square = Bitmap.createBitmap(ICON, ICON, Bitmap.Config.ARGB_8888)
        val adaptive = icon as? AdaptiveIconDrawable
        if (adaptive != null) {
            // Its layers reach a quarter beyond the part a launcher shows
            // (108 against 72): the shown part fills the square.
            val canvas = Canvas(square)
            val reach = ICON / 4
            for (layer in listOf(adaptive.background, adaptive.foreground)) {
                layer ?: continue
                layer.setBounds(-reach, -reach, ICON + reach, ICON + reach)
                layer.draw(canvas)
            }
        } else {
            val canvas = Canvas(square)
            icon.setBounds(0, 0, ICON, ICON)
            icon.draw(canvas)
        }
        val pixels = IntArray(ICON * ICON)
        square.getPixels(pixels, 0, ICON, 0, 0, ICON, ICON)
        val band = darkened(dominant(pixels, ICON))
        val out = Bitmap.createBitmap(WIDTH, HEIGHT, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(out)
        canvas.drawColor(band)
        if (adaptive != null) {
            canvas.drawBitmap(square, 0f, 0f, null)
        } else {
            // An old square icon keeps its own shape, on its colour.
            val inset = ICON / 8f
            canvas.drawBitmap(square, null,
                android.graphics.RectF(inset, inset, ICON - inset, ICON - inset),
                Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG))
        }
        square.recycle()
        val text = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            typeface = SlotUi.font(context)
            textAlign = Paint.Align.CENTER
            textSize = BAND * 0.56f
        }
        // Clear of the window's round lower corners.
        val room = WIDTH * 0.84f
        while (text.textSize > BAND * 0.38f && text.measureText(title) > room) text.textSize -= 2f
        val shown = TextUtils.ellipsize(title, text, room, TextUtils.TruncateAt.END).toString()
        val baseline = ICON + BAND / 2f - (text.descent() + text.ascent()) / 2f
        canvas.drawText(shown, WIDTH / 2f, baseline, text)
        return out
    }

    /**
     * The icon's colour: the commonest of its opaque colours, its vivid
     * ones counting more than its greys. Android green when it has none.
     */
    fun dominant(pixels: IntArray, width: Int): Int {
        val weight = DoubleArray(4096)
        val sums = Array(4096) { DoubleArray(3) }
        val step = maxOf(1, width / 64)
        var y = 0
        while (y < pixels.size / width) {
            var x = 0
            while (x < width) {
                val p = pixels[y * width + x]
                x += step
                if ((p ushr 24) < 200) continue
                val r = (p shr 16) and 0xff; val g = (p shr 8) and 0xff; val b = p and 0xff
                val max = maxOf(r, g, b); val min = minOf(r, g, b)
                val saturation = if (max == 0) 0.0 else (max - min) / max.toDouble()
                // Near white and near black are the icon's light and
                // shadow, rarely its colour.
                val w = if (max < 24 || (min > 235)) 0.15 else 1.0 + 4.0 * saturation
                val bucket = (r shr 4 shl 8) or (g shr 4 shl 4) or (b shr 4)
                weight[bucket] += w
                sums[bucket][0] += r * w; sums[bucket][1] += g * w; sums[bucket][2] += b * w
            }
            y += step
        }
        val best = weight.indices.maxByOrNull { weight[it] } ?: return ANDROID_GREEN
        if (weight[best] <= 0.0) return ANDROID_GREEN
        val sum = sums[best]
        return rgb((sum[0] / weight[best]).toInt(), (sum[1] / weight[best]).toInt(),
            (sum[2] / weight[best]).toInt())
    }

    /** The colour dimmed until white text reads on it (luma at most 70). */
    fun darkened(color: Int): Int {
        val r = (color shr 16) and 0xff; val g = (color shr 8) and 0xff; val b = color and 0xff
        val luma = 0.299 * r + 0.587 * g + 0.114 * b
        if (luma <= MAX_LUMA) return rgb(r, g, b)
        val k = MAX_LUMA / luma
        return rgb((r * k).toInt(), (g * k).toInt(), (b * k).toInt())
    }

    private fun rgb(r: Int, g: Int, b: Int): Int =
        (0xff shl 24) or (r.coerceIn(0, 255) shl 16) or (g.coerceIn(0, 255) shl 8) or b.coerceIn(0, 255)
}
