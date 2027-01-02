package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import java.io.File

/**
 * What FinalBurn Neo reads besides the games, from the player's own files:
 * the recorded sounds of the oldest boards (Donkey Kong, Space Invaders,
 * Zaxxon: samples/dkong.zip) and hiscore.dat, which keeps the best scores of
 * games that forgot them. Taken where RetroArch has them, in the BIOS folder
 * (fbneo/ or its root), else beside the games. slot. ships neither.
 */
internal object ArcadeSounds {
    private const val MAX_SOUNDS = 128L * 1024 * 1024
    private const val MAX_SCORES = 8L * 1024 * 1024
    private const val PROVIDER = "com.android.externalstorage.documents"

    /** A folder of the player's: the tree they chose, and the folder in it. */
    internal class Place(val tree: Uri, val folder: String)

    /** Brings them where the core looks. A game plays without them, so
     *  nothing here stops one. */
    fun prepare(context: Context, game: Uri, set: String, bios: Uri?) {
        val dir = File(context.filesDir, "BIOS/fbneo")
        val beside = beside(game)
        val root = bios?.takeIf { it.authority == PROVIDER }
            ?.let { Place(it, DocumentsContract.getTreeDocumentId(it)) }
        stage(context, scorePlaces(root?.folder, beside?.folder), root, beside, File(dir, "hiscore.dat"), MAX_SCORES)
        val sounds = ArcadeSets.all(context)[set]?.sounds.orEmpty()
        if (sounds.isEmpty()) return
        val target = File(dir, "samples/$sounds.zip")
        if (!stage(context, soundPlaces(root?.folder, beside?.folder, sounds), root, beside, target, MAX_SOUNDS))
            SlotLog.i("Slot", "Arcade: $set has recorded sounds in $sounds.zip, not in the BIOS folder's samples")
    }

    /** Where the ZIP of sounds may be, the first found is used; the flag
     *  says a place of the BIOS folder. */
    internal fun soundPlaces(bios: String?, games: String?, sounds: String): List<Pair<Boolean, String>> =
        listOfNotNull(
            bios?.let { true to child(it, "fbneo/samples/$sounds.zip") },
            bios?.let { true to child(it, "samples/$sounds.zip") },
            games?.let { false to child(it, "samples/$sounds.zip") })

    internal fun scorePlaces(bios: String?, games: String?): List<Pair<Boolean, String>> =
        listOfNotNull(
            bios?.let { true to child(it, "fbneo/hiscore.dat") },
            bios?.let { true to child(it, "hiscore.dat") },
            games?.let { false to child(it, "hiscore.dat") })

    /** A document's name below a folder's ("primary:" is a card's root). */
    internal fun child(folder: String, path: String): String =
        if (folder.endsWith(":")) folder + path else "$folder/$path"

    /** The folder a document is in; null at the root of what was chosen. */
    internal fun parent(document: String): String? = when {
        '/' in document -> document.substringBeforeLast('/')
        ':' in document -> document.substringBefore(':') + ":"
        else -> null
    }

    private fun beside(game: Uri): Place? {
        if (game.authority != PROVIDER || !DocumentsContract.isTreeUri(game)) return null
        val folder = parent(DocumentsContract.getDocumentId(game)) ?: return null
        val tree = DocumentsContract.buildTreeDocumentUri(PROVIDER, DocumentsContract.getTreeDocumentId(game))
        return Place(tree, folder)
    }

    /** The first of `places` that exists, copied to `target` when it is
     *  another file than last time. True when the core has one. */
    private fun stage(context: Context, places: List<Pair<Boolean, String>>, bios: Place?, beside: Place?,
                      target: File, max: Long): Boolean {
        for ((fromBios, document) in places) {
            val tree = (if (fromBios) bios else beside)?.tree ?: continue
            try {
                val uri = DocumentsContract.buildDocumentUriUsingTree(tree, document)
                val (size, modified) = sizeAndDate(context, uri) ?: continue
                if (size !in 1..max) continue
                if (target.isFile && target.length() == size && target.lastModified() == modified) return true
                copy(context, uri, target, max)
                if (modified > 0L) target.setLastModified(modified)
                SlotLog.i("Slot", "Arcade: ${target.name} brought in, $size bytes")
                return true
            } catch (_: java.io.FileNotFoundException) {
            } catch (_: IllegalArgumentException) {
                // ExternalStorageProvider: "Missing file for ...".
            } catch (error: Exception) {
                SlotLog.w("Slot", "Arcade: ${target.name} couldn't be read", error)
            }
        }
        // One brought in before stays while its card is out.
        return target.isFile
    }

    private fun sizeAndDate(context: Context, uri: Uri): Pair<Long, Long>? =
        context.contentResolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED), null, null, null)?.use {
            if (it.moveToFirst()) it.getLong(0) to (if (it.isNull(1)) 0L else it.getLong(1)) else null
        }

    private fun copy(context: Context, uri: Uri, target: File, max: Long) {
        val dir = checkNotNull(target.parentFile).apply { mkdirs() }
        val temp = File(dir, ".${target.name}.tmp")
        try {
            context.contentResolver.openInputStream(uri)?.use { input ->
                temp.outputStream().use { output ->
                    val buffer = ByteArray(64 * 1024)
                    var copied = 0L
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        copied += n
                        check(copied <= max) { "Too large" }
                        output.write(buffer, 0, n)
                    }
                }
            } ?: error("Cannot read it")
            check(temp.renameTo(target)) { "Cannot keep it" }
        } finally { temp.delete() }
    }
}
