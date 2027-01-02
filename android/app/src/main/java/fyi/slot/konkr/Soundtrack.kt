package fyi.slot.konkr

import android.net.Uri
import android.provider.DocumentsContract
import java.io.File
import java.util.Locale

/**
 * A Super Nintendo hack's CD soundtrack (MSU-1), beside its ROM as RetroArch
 * and every MSU-1 pack have it: `Game.msu`, `Game-1.pcm`, `Game-2.pcm`...,
 * or the whole in one `Game.msu1`. Often hundreds of megabytes: never
 * copied. Android opens the files through the ROM folder's access, and
 * Snes9x reads them in place while the game plays (companions.rs).
 */
internal object Soundtrack {
    private val TRACK = Regex("-0*([0-9]{1,5})\\.pcm")
    private const val MAX_TRACKS = 1000

    /** The name Snes9x looks for when its ROM is [rom] (without extension)
     *  and the file beside the player's [game] is [file]; null: not one. */
    fun nameFor(rom: String, game: String, file: String): String? {
        if (!file.startsWith(game, ignoreCase = true)) return null
        val rest = file.substring(game.length).lowercase(Locale.ROOT)
        if (rest == ".msu" || rest == ".msu1") return rom + rest
        return TRACK.matchEntire(rest)?.let { "$rom-${it.groupValues[1]}.pcm" }
    }

    /** The document [name] beside [id] ("primary:ROMs/snes/Game.sfc"), and
     *  their folder; null where ids aren't paths. */
    fun beside(id: String, name: String): String? {
        val folder = folder(id) ?: return null
        return if (folder.endsWith(':')) folder + name else "$folder/$name"
    }

    fun folder(id: String): String? = when {
        '/' in id -> id.substringBeforeLast('/')
        ':' in id -> id.substringBefore(':') + ":"
        else -> null
    }

    /**
     * Hands the soundtrack beside [source] to the core that will open
     * [target]; hands nothing (and closes a previous one) without. The
     * folder is listed only when its first file is there: a folder of
     * thousands of games costs an ordinary launch nothing.
     */
    fun hand(activity: MainActivity, source: Uri, target: File, reads: Boolean) {
        val files = if (reads) try { open(activity, source, target.nameWithoutExtension) }
            catch (error: Exception) {
                SlotLog.w(MainActivity.TAG, "Soundtrack not read", error)
                emptyMap()
            } else emptyMap()
        activity.nativeSoundtrack(files.keys.toTypedArray(), files.values.toIntArray())
        if (files.isNotEmpty()) SlotLog.i(MainActivity.TAG, "MSU-1: ${files.size} files read in place")
    }

    private fun open(activity: MainActivity, source: Uri, rom: String): Map<String, Int> {
        val id = try { DocumentsContract.getDocumentId(source) } catch (_: IllegalArgumentException) { return emptyMap() }
        val game = id.substringAfterLast('/').substringAfterLast(':').substringBeforeLast('.')
        fun fd(doc: String): Int? = try {
            activity.contentResolver.openFileDescriptor(
                DocumentsContract.buildDocumentUriUsingTree(source, doc), "r")?.detachFd()
        } catch (_: Exception) { null }
        val data = beside(id, "$game.msu")?.let(::fd)
        val pack = beside(id, "$game.msu1")?.let(::fd)
        val found = java.util.concurrent.ConcurrentHashMap<String, Int>()
        data?.let { found["$rom.msu"] = it }
        pack?.let { found["$rom.msu1"] = it }
        if (data == null) return found
        val folder = folder(id) ?: return found
        val tracks = try { SafSide(activity, source, folder).children(folder) }
            catch (error: Exception) {
                SlotLog.w(MainActivity.TAG, "Soundtrack's folder not listed", error)
                emptyList()
            }.filter { !it.dir && it.name.endsWith(".pcm", ignoreCase = true) }
            .mapNotNull { file -> nameFor(rom, game, file.name)?.let { it to file.id } }
            .toMap().entries.take(MAX_TRACKS)
        // A soundtrack is 30 to 100 files, each a call to another process.
        tracks.parallelStream().forEach { (name, doc) -> fd(doc)?.let { found[name] = it } }
        return found
    }
}
