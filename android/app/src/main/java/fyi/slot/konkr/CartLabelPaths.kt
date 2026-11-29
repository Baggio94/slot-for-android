package fyi.slot.konkr

import java.io.File

/**
 * A cart's label: Labels/<key>.png, keyed like slot-android's
 * core_selection::key by the game's portable name (GameKeys, slot. 2.5).
 */
internal object CartLabelPaths {
    /** Told of a cart that took the label of its .zip (3.2.2), so the
     *  shelf shows it without a search. */
    @Volatile var carried: ((String) -> Unit)? = null

    fun file(filesDir: File, romUri: String): File {
        val dir = File(filesDir, "Labels")
        val file = GameKeys.file(dir, romUri, ".png")
        if (!file.exists() && GameKeys.copyFromZip(dir, romUri, ".png", file)) carried?.invoke(romUri)
        return file
    }
}
