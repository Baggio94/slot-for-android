package fyi.slot.konkr

import fyi.slot.konkr.TexturePacks.End
import fyi.slot.konkr.TexturePacks.Folder
import fyi.slot.konkr.TexturePacks.Offer
import fyi.slot.konkr.TexturePacks.Pack

/**
 * What the player is asked about HD textures before an N64 game (3.5.0),
 * and what each answer leads to. The windows themselves are Android's
 * (MainTextures); nothing here needs a handheld, so it is all tested.
 */
internal object TextureOffer {
    /** A window's row, by its words. */
    enum class Row(val label: String) {
        DOWNLOAD("DOWNLOAD"),
        CONTINUE("CONTINUE"),
        TRY_AGAIN("TRY AGAIN"),
        INTERNAL("INTERNAL STORAGE"),
        CARD("SD CARD"),
        PAUSE("PAUSE AND PLAY"),
        PLAY("PLAY NOW"),
        NOT_NOW("NOT NOW"),
        NEVER("NEVER FOR THIS GAME"),
        // Nintendo 64 > HD Textures (TextureShelf).
        HOLD("PAUSE"),
        ANYWAY("DOWNLOAD ANYWAY"),
        TURN_ON("TURN ON"),
        TURN_OFF("TURN OFF"),
        UPDATE("UPDATE"),
        KEEP_THIS("KEEP THIS ONE"),
        KEEP("KEEP"),
        DELETE("DELETE"),
    }

    class Screen(val message: String, val rows: List<Row>)

    /** The bar's line: how much of it is full, and the words at its ends. */
    class Progress(val done: Float, val label: String, val left: String)

    /** Where the slot. folder is, or could be. */
    enum class Place(val room: String) { INTERNAL("internal storage"), CARD("SD card") }

    /* Each window, before a game or on Nintendo 64 > HD Textures ([page]):
     * there, no game waits and nothing is refused for good. */

    fun credit(pack: Pack) = if (pack.author.isBlank()) "${pack.title}." else "${pack.title}, by ${pack.author}."

    fun ask(pack: Pack, page: Boolean = false) = Screen(
        credit(pack) + "\n${size(pack.download)} to download, ${size(pack.size)} in your slot. folder.\n" +
            pack.note.ifBlank { SLOWER },
        listOfNotNull(Row.DOWNLOAD, Row.NOT_NOW, Row.NEVER.takeIf { !page }))

    fun resume(pack: Pack, came: Long, page: Boolean = false) = Screen(
        "The download stopped at ${of(came, pack.download)}.\nIt goes on from there.",
        if (page) listOf(Row.CONTINUE, Row.DELETE) else listOf(Row.CONTINUE, Row.NOT_NOW, Row.NEVER))

    /** Asked once for each version: the answer holds until the next one. */
    fun update(pack: Pack, page: Boolean = false) = Screen(
        "A newer version is out.\n${size(pack.download)} to download. It replaces the one you have.",
        listOfNotNull(Row.UPDATE, Row.KEEP_THIS, Row.DELETE.takeIf { page }))

    fun goOn(pack: Pack, came: Long) = Screen(
        "The update stopped at ${of(came, pack.download)}.\nIt goes on from there.", listOf(Row.CONTINUE, Row.KEEP_THIS))

    fun lost(pack: Pack, came: Long, page: Boolean = false) = Screen(
        "Connection lost at ${of(came, pack.download)}." + if (came > 0) "\nWhat came is kept." else "",
        listOf(Row.TRY_AGAIN, if (page) Row.NOT_NOW else Row.PLAY))

    fun noRoom(pack: Pack, missing: Long, place: Place, page: Boolean = false, update: Boolean = false) = Screen(
        "Not enough room: ${size(pack.size)} needed.\nFree ${size(missing + 499_999L)} more on your ${place.room}.",
        if (page) listOf(Row.NOT_NOW) else listOf(Row.PLAY, if (update) Row.KEEP_THIS else Row.NEVER))

    fun noFolder(pack: Pack, card: Boolean, page: Boolean = false) = Screen(
        "${size(pack.download)} to download. They go in your slot. folder, and you don't have one yet. Where?",
        listOfNotNull(Row.INTERNAL, Row.CARD.takeIf { card }, Row.NOT_NOW, Row.NEVER.takeIf { !page }))

    const val SLOWER = "They can slow some games down a little."
    /** Said over the game he wants none for. */
    const val FIND_AGAIN = "Find them again in Nintendo 64, HD Textures."
    const val COMING = "The game starts with them when it's done."
    const val COMING_PAGE = "The game has them the next time it starts."
    const val FOLDER_COMING = "Copying to your slot. folder first."

    /** Megabytes as a store counts them, to the nearest one. */
    fun size(bytes: Long): String = if (bytes < 1_000_000_000L) "${mb(bytes)} MB"
        else String.format(java.util.Locale.ROOT, "%.1f GB", bytes / 1e9)

    /** "21 of 50 MB", or in GB once the whole is one. */
    fun of(done: Long, all: Long): String = if (all < 1_000_000_000L) "${done / 1_000_000L} of ${mb(all)} MB"
        else String.format(java.util.Locale.ROOT, "%.1f of ", done / 100_000_000L / 10.0) + size(all)

    private fun mb(bytes: Long): Long = ((bytes + 500_000L) / 1_000_000L).coerceAtLeast(1L)

    /** [began]: what had come before this try, [millis] ago. The time left
     *  is said once the speed is known. */
    fun progress(pack: Pack, came: Long, began: Long, millis: Long): Progress {
        val speed = if (millis < 3_000L) 0.0 else (came - began).toDouble() / millis
        val left = if (speed <= 0.0) "" else {
            val minutes = Math.ceil((pack.download - came) / speed / 60_000.0).toLong().coerceAtLeast(1L)
            if (minutes < 60) "$minutes MIN LEFT" else "${(minutes + 59) / 60} H LEFT"
        }
        return Progress((came.toFloat() / pack.download).coerceIn(0f, 1f),
            of(came, pack.download).uppercase(java.util.Locale.ROOT), left)
    }

    /** The first copy into a folder just made: [percent] as SlotFolder says it. */
    fun folderProgress(percent: Int?): Progress = when (percent) {
        null, 101 -> Progress(0f, "", "")
        else -> Progress(percent / 100f, "$percent%", "")
    }

    /** What a download came to, for the window that follows. */
    class Result(val end: End, val came: Long, val missing: Long)

    /** The handheld, for [run]. */
    interface Table {
        fun folder(): Folder
        fun place(): Place
        /** The packs' folder's files, by name, and their sizes. */
        fun files(): Map<String, Long>
        /** What came of the pack already, as it was sent. */
        fun came(): Long
        /** The row chosen; null: B. */
        fun ask(screen: Screen): Row?
        /** Is there a card a folder could go on? */
        fun card(): Boolean
        /** The slot. folder made there; false: the player went back.
         *  Null: B while its first copy went on. */
        fun makeFolder(place: Place): Boolean?
        /** The download, its window up; null: B. PAUSE is End.STOPPED. */
        fun download(): Result?
        fun never()
        /** He keeps the version he has rather than the pack's: kept? */
        fun kept(): Boolean
        fun keep()
        /** Said over the game that starts. */
        fun say(message: String)
    }

    /**
     * Asks for [pack], and brings it. True: the game starts, with or
     * without; false: B, back to the shelf.
     */
    fun run(pack: Pack?, core: String, never: Boolean, table: Table): Boolean {
        fun offer(): Offer {
            val folder = if (pack == null || never) Folder.AWAY else table.folder()
            return TexturePacks.offer(pack, core, folder,
                if (folder == Folder.READY) table.files() else emptyMap(), never, table.kept())
        }
        if (TexturePacks.offer(pack, core, Folder.NONE, emptyMap(), never) == Offer.NONE || pack == null) return true
        fun refuse(): Boolean { table.never(); table.say(FIND_AGAIN); return true }
        fun keep(): Boolean { table.keep(); return true }
        var asked = offer()
        while (asked == Offer.FOLDER) {
            val place = when (table.ask(noFolder(pack, table.card()))) {
                Row.INTERNAL -> Place.INTERNAL
                Row.CARD -> Place.CARD
                Row.NEVER -> return refuse()
                Row.NOT_NOW -> return true
                else -> return false
            }
            val made = table.makeFolder(place) ?: return false
            // Not made: asked again, nothing decided yet.
            if (!made) continue
            asked = offer()
            // Another handheld's folder may hold the pack already.
            if (asked == Offer.NONE) return true
            return bring(pack, table, ::refuse) != null
        }
        if (asked == Offer.NONE) return true
        if (asked == Offer.UPDATE || asked == Offer.GO_ON) {
            return when (table.ask(if (asked == Offer.GO_ON) goOn(pack, table.came()) else update(pack))) {
                // Stopped or lost, the version he has is still there.
                Row.UPDATE, Row.CONTINUE -> bring(pack, table, ::keep, update = true) != null
                Row.KEEP_THIS -> keep()
                else -> false
            }
        }
        return when (table.ask(if (asked == Offer.RESUME) resume(pack, table.came()) else ask(pack))) {
            Row.DOWNLOAD, Row.CONTINUE -> bring(pack, table, ::refuse) != null
            Row.NEVER -> refuse()
            Row.NOT_NOW -> true
            else -> false
        }
    }

    /**
     * The download, tried again as often as the player asks. How it ended;
     * null: B. [refuse]: never again for this game, or for this version if
     * it is an [update]; null on the page.
     */
    fun bring(pack: Pack, table: Table, refuse: (() -> Boolean)?, update: Boolean = false): End? {
        val page = refuse == null
        while (true) {
            val result = table.download() ?: return null
            when (result.end) {
                End.DONE, End.STOPPED -> return result.end
                End.NETWORK -> when (table.ask(lost(pack, result.came, page))) {
                    Row.TRY_AGAIN -> continue
                    Row.PLAY, Row.NOT_NOW -> return result.end
                    else -> return null
                }
                End.NO_ROOM -> return when (table.ask(noRoom(pack, result.missing, table.place(), page, update))) {
                    Row.NEVER, Row.KEEP_THIS -> { refuse?.invoke(); result.end }
                    Row.PLAY, Row.NOT_NOW -> result.end
                    else -> null
                }
                End.DAMAGED -> { table.say("These HD textures are damaged. Try again later."); return result.end }
                End.STORAGE -> { table.say("Couldn't save the HD textures."); return result.end }
            }
        }
    }
}
