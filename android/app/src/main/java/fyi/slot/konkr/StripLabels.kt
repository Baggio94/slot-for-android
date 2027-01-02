package fyi.slot.konkr

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import java.io.File
import kotlin.math.abs

/**
 * What goes with a Game Boy label on a Rumble cart, whose label is a strip:
 * the art set's own strip, else the game's logo, which slot. puts on the
 * label's blurred art. Strips/<label key>-<label size>.png: the size ties it
 * to that very label, so one the player chose since never wears it. Made
 * again on each handheld; it doesn't travel with the slot. folder.
 */
internal object StripLabels {
    const val TYPE = "support-strip"
    /** A Rumble cart's mappers (MBC5+RUMBLE, with or without RAM, battery). */
    private val RUMBLE = 0x1c..0x1e
    private const val WIDE = 2f
    private const val SAME = 14

    fun rumble(mapper: Int) = mapper in RUMBLE

    fun name(key: String, labelSize: Long) = "$key-$labelSize.png"

    fun file(filesDir: File, label: File): File =
        File(File(filesDir, "Strips"), name(label.nameWithoutExtension, label.length()))

    /** The strip or logo for a dump, as PNG. [scan]: its label as the art
     *  set has it, already a strip for some (Hole in One Golf). */
    fun source(context: Context, platform: String, crc: String, scan: ByteArray?): ByteArray? {
        val entries = SlotArtSet.entries(context, platform, crc).orEmpty()
        fun png(type: String) = entries.firstOrNull { it.type == type }
            ?.let { SlotArtSet.file(context, it) }?.let(SlotArtSet::toPng)
        return png(TYPE) ?: scan?.takeIf(::wide) ?: png("wheel")
    }

    private fun wide(png: ByteArray): Boolean {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(png, 0, png.size, bounds)
        return bounds.outHeight > 0 && bounds.outWidth >= WIDE * bounds.outHeight
    }

    fun save(filesDir: File, key: String, labelSize: Long, png: ByteArray) {
        val dir = File(filesDir, "Strips").apply { mkdirs() }
        val target = File(dir, name(key, labelSize))
        // The label's earlier ones.
        dir.listFiles { file -> file.name.startsWith("$key-") && file.name != target.name }?.forEach { it.delete() }
        // Whole or not at all: the shelf may read it at any time.
        val part = File(dir, target.name + ".part")
        part.writeBytes(png)
        if (!part.renameTo(target)) part.delete()
    }

    /** Whether a saved label is the automatic one and not the player's. By
     *  its picture: another handheld may have saved it, or an older slot. */
    fun samePicture(a: ByteArray, b: ByteArray): Boolean {
        if (a.contentEquals(b)) return true
        val (one, two) = (thumb(a) ?: return false) to (thumb(b) ?: return false)
        return close(one, two)
    }

    internal fun close(one: IntArray, two: IntArray): Boolean {
        if (one.size != two.size || one.isEmpty()) return false
        var sum = 0L
        for (i in one.indices) for (shift in intArrayOf(0, 8, 16))
            sum += abs((one[i] shr shift and 0xff) - (two[i] shr shift and 0xff))
        return sum / (one.size * 3L) < SAME
    }

    private fun thumb(png: ByteArray): IntArray? {
        val whole = BitmapFactory.decodeByteArray(png, 0, png.size) ?: return null
        val small = Bitmap.createScaledBitmap(whole, 16, 16, true)
        return try {
            IntArray(256).also { small.getPixels(it, 0, 16, 0, 0, 16, 16) }
        } finally {
            if (small !== whole) small.recycle()
            whole.recycle()
        }
    }
}
