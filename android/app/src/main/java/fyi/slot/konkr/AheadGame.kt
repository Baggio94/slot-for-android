package fyi.slot.konkr

import java.io.File
import java.io.IOException

/**
 * A frontend's game opened while the slot. folder is still being read: its
 * core and its save are ready by the time the folder has answered, and it
 * goes on screen only then. Before the folder changes any file here,
 * [letGo] closes it and leaves its saves as they were: a core that keeps its
 * save itself writes it as it closes, never over the one that comes in.
 */
internal class AheadGame(private val open: (uri: String, rom: String) -> Boolean,
                         private val close: (ms: Int) -> Boolean) {
    private class Kept(val file: File) {
        private val at = file.lastModified()
        private val bytes = file.takeIf { it.isFile }?.readBytes()

        fun putBack() {
            if (bytes == null) { file.delete(); return }
            if (file.isFile && file.lastModified() == at && file.length() == bytes.size.toLong()) return
            RetroArchStorage.stage(file, bytes)
            file.setLastModified(at)
        }
    }

    private var kept: List<Kept>? = null

    /** The game may open now, from [saves] and its state. */
    @Synchronized
    fun ask(uri: String, rom: String, saves: List<File>): Boolean {
        val before = saves.map(::Kept)
        kept = before.takeIf { open(uri, rom) }
        return kept != null
    }

    /** Nothing of the game is open once this returns. */
    @Synchronized
    fun letGo() {
        val saves = kept ?: return
        // Longer than a launch waits for its folder: that one gives up first,
        // and never starts from the older save.
        if (!close(CLOSES_WITHIN_MS)) throw IOException("the game opened ahead is still open")
        kept = null
        saves.forEach(Kept::putBack)
    }

    /** The launch goes on: true when the game is still the one opened
     *  ahead. From then on the folder no longer closes it. */
    @Synchronized
    fun settle(): Boolean = (kept != null).also { kept = null }

    companion object {
        const val CLOSES_WITHIN_MS = 20_000
    }
}

/** Whether a launch would leave every file of this game as it is: no
 *  RetroArch folder to look at, nothing set aside, no state waiting to be
 *  taken in, no newer save of another core's to carry over. Then it can be
 *  opened ahead, from the same files. */
internal fun RetroArchStorage.opensAsItIs(files: File, target: RetroArchStorage.Target, exportUnchanged: Boolean): Boolean {
    // The player's own PICO-8 is another program, with a 33 MB state.
    if (target.core == REAL_PICO8) return false
    if (target.savesTree != null || target.statesTree != null) return false
    if (folderSaveMark(files, target.saveCore, target.stem).isFile) return false
    // To unpack first (unpackOwn).
    if (RetroArchCompression.isRzip(target.saveLocal)) return false
    val saves = File(files, "Saves")
    val core = coreLower(target.core)
    val id = "${target.romIdentity}.$core"
    if (listOf("skip-resume.once", "state-stale.once", "state-export-protected").any { File(saves, "$id.$it").isFile }) return false
    if (target.stateImportLocal.isFile || target.stateDefaultLocal.isFile && !exportUnchanged) return false
    // mGBA and PokeDaisy play one file: the other one had it last.
    val holder = File(target.saveLocal.path + ".holder")
    if (holder.isFile && holder.readText().substringBefore(' ').trim() != core) return false
    val savedAt = target.saveLocal.lastModified()
    // Between mGBA and gpSP none is carried over: they are looked at below.
    if (!target.isGba && Systems.CORE_FOLDERS.any { other ->
            other != target.saveCore &&
                File(saves, "$other/${target.stem}.${Systems.saveExtension(other)}").lastModified() > savedAt
        }) return false
    if (target.isGba && target.shareGbaSaves) {
        // mGBA's and gpSP's save are one: the same everywhere, or the launch
        // chooses between them.
        val own = target.saveLocal.takeIf { it.isFile }?.readBytes()
        val others = listOf(File(saves, "${otherCore(target.saveCore)}/${target.stem}.srm"),
            File(saves, "SharedGBA/${target.romIdentity}.srm"))
        if (others.any { it.isFile && !it.readBytes().contentEquals(own) }) return false
    }
    return true
}
