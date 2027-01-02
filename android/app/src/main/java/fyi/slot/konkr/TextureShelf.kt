package fyi.slot.konkr

import fyi.slot.konkr.TextureOffer.Row
import fyi.slot.konkr.TextureOffer.Screen
import fyi.slot.konkr.TexturePacks.End
import fyi.slot.konkr.TexturePacks.Folder
import fyi.slot.konkr.TexturePacks.Pack

/**
 * Settings > Systems > Nintendo 64 > HD Textures (3.5.0): the packs the
 * player has and the ones there are for the games on the shelf, and what
 * each row's window leads to. The player's own packs are treated as the
 * downloaded ones, but for what slot. can't give back or update. The
 * windows are Android's (MainTextures); nothing here needs a handheld.
 */
internal object TextureShelf {
    /** An N64 game on the shelf, by the name GLideN64 gives it. */
    class Game(val uri: String, val title: String, val ident: String, val core: String)

    /** A file of the packs' folder. */
    class Stored(val name: String, val size: Long)

    enum class State {
        /** To download. */
        AWAY,
        /** Some of it came. */
        PAUSED,
        READY,
        /** A version slot. gave before. */
        OUTDATED,
        /** The player's own. */
        MANUAL,
    }

    /** A row: a game and its pack. [stored]: its files, the used one first. */
    class Entry(val ident: String, val title: String, val pack: Pack?, val state: State,
                val stored: List<Stored>, val games: List<Game>, val on: Boolean) {
        val size: Long = stored.sumOf { it.size }
        /** None of its games runs on a core that shows them. */
        val unseen: Boolean = games.isNotEmpty() && games.none { it.core in TexturePacks.CORES }
        /** The row's right side. */
        val value: String = when (state) {
            State.AWAY -> TextureOffer.size(pack?.download ?: 0L)
            State.PAUSED -> "PAUSED"
            State.OUTDATED -> "UPDATE"
            State.READY, State.MANUAL -> if (on) "ON" else "OFF"
        }
    }

    /** The page's rows, by name: a game with a pack to download or in the
     *  folder, then a pack whose game isn't on the shelf, to free its room. */
    fun list(packs: List<Pack>, games: List<Game>, files: List<Stored>, on: (String) -> Boolean): List<Entry> {
        fun key(ident: String) = ident.uppercase(java.util.Locale.ROOT)
        val offered = packs.associateBy { key(it.ident) }
        val stored = files.mapNotNull { file -> N64Textures.identOfPack(file.name)?.let { key(it) to file } }
            .groupBy({ it.first }, { it.second })
        val shelf = games.groupBy { key(it.ident) }
        val parts = files.filter { it.size > 0 }.associateBy { it.name }
        val shown = shelf.keys.filter { it in offered || it in stored } + stored.keys.filter { it !in shelf } +
            offered.filter { (key, pack) -> key !in shelf && key !in stored && pack.part in parts }.keys
        return shown.map { key ->
            val pack = offered[key]
            val own = shelf[key].orEmpty()
            val ident = own.firstOrNull()?.ident ?: pack?.ident
                ?: N64Textures.identOfPack(stored.getValue(key).first().name) ?: key
            val here = stored[key].orEmpty()
            val used = N64Textures.packName(here.map { it.name }, ident)?.let { name -> here.first { it.name == name } }
            val part = pack?.let { parts[it.part] }
            val state = when {
                used == null -> if (part != null) State.PAUSED else State.AWAY
                pack == null -> State.MANUAL
                used.size == pack.size -> State.READY
                TexturePacks.outdated(pack, used.size) -> State.OUTDATED
                else -> State.MANUAL
            }
            Entry(ident, own.firstOrNull()?.title ?: pack?.title ?: ident, pack, state,
                if (used == null) listOfNotNull(part) else listOf(used) + here.filter { it !== used },
                own, own.isEmpty() || own.any { on(it.uri) })
        }.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.title })
    }

    fun installed(entry: Entry) = Screen(
        (if (entry.state == State.MANUAL || entry.pack == null) "You added these HD textures."
            else TextureOffer.credit(entry.pack)) + "\n${TextureOffer.size(entry.size)} in your slot. folder.",
        // Without its game there is nothing to turn off.
        listOfNotNull((if (entry.on) Row.TURN_OFF else Row.TURN_ON).takeIf { entry.games.isNotEmpty() }, Row.DELETE))

    fun delete(entry: Entry) = Screen(
        if (entry.state == State.MANUAL) "Delete the HD textures you added?\nslot. can't download them again."
        else "Delete these HD textures? It frees ${TextureOffer.size(entry.size)}.\nYou can download them again here.",
        listOf(Row.KEEP, Row.DELETE))

    val UNSEEN = Screen("This game uses ParaLLEl, which can't show them.\nSwap its chip for Mupen64Plus-Next or Joey64\n" +
        "to see them.", listOf(Row.ANYWAY, Row.NOT_NOW))

    val OFFLINE = Screen("You're offline.\nConnect to download these HD textures.", listOf(Row.TRY_AGAIN))

    /** The handheld, for [open]. */
    interface Table : TextureOffer.Table {
        fun online(): Boolean
        /** The game's own HD Textures, the one its Screen page has. */
        fun turn(on: Boolean)
        /** The row's files go; false: one couldn't. */
        fun delete(): Boolean
        /** Offered again before the game, if the player had said never. */
        fun allow()
    }

    /** A on a row: its window, and what the answer does. */
    fun open(entry: Entry, table: Table) {
        when (entry.state) {
            State.READY, State.MANUAL -> when (table.ask(installed(entry))) {
                Row.TURN_ON -> table.turn(true)
                Row.TURN_OFF -> table.turn(false)
                Row.DELETE -> remove(entry, table)
                else -> {}
            }
            State.OUTDATED -> when (table.ask(TextureOffer.update(entry.pack ?: return, page = true))) {
                Row.UPDATE -> bring(entry.pack, table)
                // The game doesn't ask again.
                Row.KEEP_THIS -> table.keep()
                Row.DELETE -> remove(entry, table)
                else -> {}
            }
            State.PAUSED -> when (table.ask(TextureOffer.resume(entry.pack ?: return, table.came(), page = true))) {
                Row.CONTINUE -> bring(entry.pack, table)
                Row.DELETE -> remove(entry, table)
                else -> {}
            }
            State.AWAY -> get(entry, entry.pack ?: return, table)
        }
    }

    private fun remove(entry: Entry, table: Table) {
        if (table.ask(delete(entry)) != Row.DELETE) return
        if (!table.delete()) table.say("Couldn't delete the HD textures.")
        // Downloaded or added again, they show.
        else if (!entry.on) table.turn(true)
    }

    private fun get(entry: Entry, pack: Pack, table: Table) {
        val folder = table.folder()
        if (folder == Folder.AWAY) { table.say("Your slot. folder isn't ready. Try again in a moment."); return }
        if (entry.unseen && table.ask(UNSEEN) != Row.ANYWAY) return
        if (folder == Folder.READY) {
            if (!entry.unseen && table.ask(TextureOffer.ask(pack, page = true)) != Row.DOWNLOAD) return
            bring(pack, table)
            return
        }
        while (true) {
            val place = when (table.ask(TextureOffer.noFolder(pack, table.card(), page = true))) {
                Row.INTERNAL -> TextureOffer.Place.INTERNAL
                Row.CARD -> TextureOffer.Place.CARD
                else -> return
            }
            // Not made: asked again.
            if (table.makeFolder(place) ?: return) break
        }
        // Another handheld's folder may hold the pack already.
        if (N64Textures.packName(table.files().keys, pack.ident) == null) bring(pack, table)
    }

    private fun bring(pack: Pack, table: Table) {
        while (!table.online()) if (table.ask(OFFLINE) != Row.TRY_AGAIN) return
        if (TextureOffer.bring(pack, table, refuse = null) == End.DONE) {
            table.allow()
            table.turn(true)
        }
    }
}
