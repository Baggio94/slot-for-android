package fyi.slot.konkr

import android.content.ActivityNotFoundException
import android.content.ContentValues
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import android.util.AtomicFile
import android.widget.Toast
import fyi.slot.konkr.MainActivity.Companion.TAG
import fyi.slot.konkr.MainActivity.Companion.WALLPAPER_REQUEST
import fyi.slot.konkr.MainActivity.Companion.WALLPAPER_TARGET_NAME
import java.io.ByteArrayOutputStream
import java.io.File

/* Files the player picks or keeps: wallpapers, screenshots and exported logs. */

internal fun MainActivity.openVisualPicker(kind: Int) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "image/png"
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    try {
        @Suppress("DEPRECATION")
        startActivityForResult(intent, kind)
    } catch (error: ActivityNotFoundException) {
        nativeExternalReturn()
        SlotToast.makeText(this, "Couldn't open the file picker.", Toast.LENGTH_LONG).show()
    }
}

internal fun MainActivity.visualFile(kind: Int): File {
    // While the Shelf wallpaper is picked, import/delete acts on the
    // current shelf's own file (GBA.png, GB.png, GBC.png, Recents.png,
    // Favorites.png), or a collection's (its name, 3.5.0-rc3); otherwise
    // on the single custom wallpaper.
    val target = nativeWallpaperTarget()
        ?.takeIf { WALLPAPER_TARGET_NAME.matches(it) } ?: "user.png"
    return File(filesDir, "Wallpapers/$target")
}

internal fun MainActivity.resetVisualFile(kind: Int) {
    val file = visualFile(kind)
    if (file.exists() && !file.delete()) {
        SlotToast.makeText(this, "Couldn't remove wallpaper. Try again.", Toast.LENGTH_LONG).show()
        return
    }
    nativeReloadVisualAssets()
}

internal fun MainActivity.importVisualFile(kind: Int, uri: Uri) {
    try {
        val maxBytes = 6 * 1024 * 1024
        val bytes = contentResolver.openInputStream(uri)?.use { stream ->
            val output = ByteArrayOutputStream()
            val chunk = ByteArray(8192)
            while (true) {
                val count = stream.read(chunk)
                if (count < 0) break
                if (output.size() + count > maxBytes) {
                    throw IllegalArgumentException("Selected file is too large")
                }
                output.write(chunk, 0, count)
            }
            output.toByteArray()
        } ?: throw IllegalArgumentException("Selected file could not be opened")
        if (kind == WALLPAPER_REQUEST) {
            val png = byteArrayOf(-119, 80, 78, 71, 13, 10, 26, 10)
            require(bytes.size >= 8 && bytes.copyOfRange(0, 8).contentEquals(png)) {
                "Wallpaper must be a PNG up to 4096 × 4096."
            }
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
            require(bounds.outWidth in 1..4096 && bounds.outHeight in 1..4096) {
                "Wallpaper must be a PNG up to 4096 × 4096."
            }
        }
        val target = visualFile(kind)
        target.parentFile?.mkdirs()
        val atomic = AtomicFile(target)
        val output = atomic.startWrite()
        try {
            output.write(bytes)
            atomic.finishWrite(output)
        } catch (error: Exception) {
            atomic.failWrite(output)
            throw error
        }
        nativeReloadVisualAssets()
        SlotToast.makeText(this, "Wallpaper updated.", Toast.LENGTH_SHORT).show()
    } catch (error: Exception) {
        SlotLog.e(TAG, "Cannot import Slot visual file", error)
        SlotToast.makeText(this, error.message?.takeIf { it.startsWith("Wallpaper must") }
            ?: "Couldn't import this file.", Toast.LENGTH_LONG).show()
    }
}

/** The Screenshot hotkey (Siham 2026-11-09): the PNG Rust read from the
 * screen, filed where Android keeps its own, Pictures/Screenshots. */
internal fun MainActivity.saveScreenshot() {
    val png = nativeTakeScreenshot() ?: return
    screenshotWorker.execute {
        val stamp = java.text.SimpleDateFormat("yyyyMMdd_HHmmss", java.util.Locale.US)
            .format(java.util.Date())
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, "slot_$stamp.png")
            put(MediaStore.Images.Media.MIME_TYPE, "image/png")
            put(MediaStore.Images.Media.RELATIVE_PATH,
                Environment.DIRECTORY_PICTURES + "/Screenshots")
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val saved = runCatching {
            val uri = contentResolver.insert(
                MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
                ?: error("No media entry")
            try {
                contentResolver.openOutputStream(uri)?.use { it.write(png) }
                    ?: error("No media stream")
                contentResolver.update(uri, ContentValues().apply {
                    put(MediaStore.Images.Media.IS_PENDING, 0)
                }, null, null)
            } catch (error: Exception) {
                contentResolver.delete(uri, null, null)
                throw error
            }
        }.onFailure { SlotLog.w(TAG, "Cannot save screenshot", it) }.isSuccess
        runOnUiThread {
            if (!isDestroyed) SlotToast.makeText(this,
                if (saved) "Screenshot saved." else "Couldn't save the screenshot.",
                Toast.LENGTH_SHORT).show()
        }
    }
}

/** About's X (#107): Android's "save as" page for slot.'s logs; About
 *  stays behind it. */
internal fun MainActivity.exportLogs() {
    nativeExternalBegin()
    try {
        @Suppress("DEPRECATION")
        startActivityForResult(LogExport.intent(), LogExport.REQUEST)
    } catch (error: ActivityNotFoundException) {
        nativeExternalReturn()
        SlotToast.makeText(this, "Couldn't open the file picker.", Toast.LENGTH_LONG).show()
    }
}
