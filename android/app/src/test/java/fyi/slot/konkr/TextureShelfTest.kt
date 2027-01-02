package fyi.slot.konkr

import fyi.slot.konkr.TextureOffer.Place
import fyi.slot.konkr.TextureOffer.Result
import fyi.slot.konkr.TextureOffer.Row
import fyi.slot.konkr.TextureOffer.Screen
import fyi.slot.konkr.TexturePacks.End
import fyi.slot.konkr.TexturePacks.Folder
import fyi.slot.konkr.TextureShelf.Game
import fyi.slot.konkr.TextureShelf.State
import fyi.slot.konkr.TextureShelf.Stored
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Settings > Systems > Nintendo 64 > HD Textures. */
class TextureShelfTest {
    private val next = "Mupen64Plus-Next"
    private val mario = TexturePacks.Pack("SUPER MARIO 64", "Super Mario 64 Reloaded", "GhostlyDark", "2.6.0",
        "SUPER MARIO 64_HIRESTEXTURES.hts", "https://example.org/m.zst", 229_104_413, 8_388_608, List(28) { 7_898_045 },
        older = listOf(200_000_000L))
    private val kart = TexturePacks.Pack("MARIOKART64", "Mario Kart 64 Reloaded", "GhostlyDark", "1",
        "MARIOKART64_HIRESTEXTURES.hts", "https://example.org/k.zst", 615_668_304, 8_388_608, List(74) { 8_054_054 })
    private val packs = listOf(mario, kart)
    private val shelf = listOf(Game("m", "Super Mario 64", "SUPER MARIO 64", next), Game("k", "Mario Kart 64", "MARIOKART64", next),
        Game("t", "Banjo-Tooie", "BANJO TOOIE", next), Game("w", "Wave Race 64", "WAVE RACE 64", next))

    private fun list(vararg files: Stored, games: List<Game> = shelf, off: Set<String> = emptySet()) =
        TextureShelf.list(packs, games, files.toList()) { it !in off }
    private fun rows(entries: List<TextureShelf.Entry>) = entries.map { it.title to it.value }
    private fun whole(pack: TexturePacks.Pack) = Stored(pack.file, pack.size)
    private fun words(screen: Screen) = screen.message to screen.rows.map { it.label }

    private class Player(vararg answers: Row?) : TextureShelf.Table {
        val left = ArrayDeque(answers.toList())
        val asked = ArrayList<Screen>()
        val said = ArrayList<String>()
        val turned = ArrayList<Boolean>()
        val ends = ArrayDeque<Result?>()
        val network = ArrayDeque<Boolean>()
        var folder = Folder.READY
        var inFolder = emptyList<String>()
        var downloads = 0
        var deleted = 0
        var allowed = false
        override fun folder() = folder
        override fun place() = Place.CARD
        override fun files() = inFolder.associateWith { 9L }
        override fun came() = 90_000_000L
        override fun ask(screen: Screen): Row? {
            asked.add(screen)
            val row = left.removeFirstOrNull()
            assertTrue("$row isn't in ${screen.rows}", row == null || row in screen.rows)
            return row
        }
        override fun card() = true
        override fun makeFolder(place: Place): Boolean? { folder = Folder.READY; return true }
        override fun download(): Result? { downloads++; return ends.removeFirst() }
        override fun never() = error("nothing is refused for good on the page")
        var keeps = false
        override fun kept() = keeps
        override fun keep() { keeps = true }
        override fun say(message: String) { said.add(message) }
        override fun online() = network.removeFirstOrNull() ?: true
        override fun turn(on: Boolean) { turned.add(on) }
        override fun delete(): Boolean { deleted++; return true }
        override fun allow() { allowed = true }
        fun words() = asked.map { it.message }
    }

    private fun open(entry: TextureShelf.Entry, vararg answers: Row?, set: Player.() -> Unit = {}): Player =
        Player(*answers).apply(set).also { TextureShelf.open(entry, it) }

    private val done = Result(End.DONE, 0, 0)

    @Test fun eachGameShowsItsPackOnOffOrTheSizeToDownload() {
        assertEquals("a game without any pack isn't listed", listOf("Mario Kart 64" to "596 MB", "Super Mario 64" to "221 MB"),
            rows(list(Stored("README.txt", 300))))
        val tooie = Stored("BANJO TOOIE_HIRESTEXTURES.htc", 138_000_000)
        assertEquals(listOf("Banjo-Tooie" to "ON", "Mario Kart 64" to "PAUSED", "Super Mario 64" to "OFF"),
            rows(list(whole(mario), tooie, Stored(kart.part, 90_000_000), off = setOf("m"))))
        assertEquals("a version slot. gave before", "UPDATE",
            list(Stored(mario.file, 200_000_000)).first { it.title == "Super Mario 64" }.value)
        // Two dumps of one game share a pack: one row, on while one is.
        val twice = shelf + Game("m2", "Super Mario 64", "SUPER MARIO 64", next)
        assertEquals(listOf("ON", "OFF"), listOf(setOf("m"), setOf("m", "m2")).map { off ->
            list(whole(mario), games = twice, off = off).single { it.title == "Super Mario 64" }.value })
    }

    @Test fun aPackWhoseGameLeftTheShelfCanStillBeDeleted() {
        val entries = list(whole(mario), Stored("BANJO TOOIE_HIRESTEXTURES.hts", 5_000_000), games = emptyList())
        assertEquals(listOf("BANJO TOOIE" to "ON", "Super Mario 64 Reloaded" to "ON"), rows(entries))
        assertEquals(listOf(Row.DELETE), TextureShelf.installed(entries[0]).rows)
        assertTrue("and a download left half way", list(Stored(kart.part, 9), games = emptyList()).single().state == State.PAUSED)
    }

    @Test fun eachWindowSaysWhatTheRowIs() {
        val here = list(whole(mario)).last()
        assertEquals("Super Mario 64 Reloaded, by GhostlyDark.\n229 MB in your slot. folder." to listOf("TURN OFF", "DELETE"),
            words(TextureShelf.installed(here)))
        assertEquals("TURN ON", words(TextureShelf.installed(list(whole(mario), off = setOf("m")).last())).second.first())
        assertEquals("Delete these HD textures? It frees 229 MB.\nYou can download them again here." to listOf("KEEP", "DELETE"),
            words(TextureShelf.delete(here)))
        assertEquals("A newer version is out.\n596 MB to download. It replaces the one you have." to
            listOf("UPDATE", "KEEP THIS ONE", "DELETE"), words(TextureOffer.update(kart, page = true)))
        assertEquals("You're offline.\nConnect to download these HD textures." to listOf("TRY AGAIN"), words(TextureShelf.OFFLINE))
        assertEquals("This game uses ParaLLEl, which can't show them.\nSwap its chip for Mupen64Plus-Next or Joey64\nto see them." to
            listOf("DOWNLOAD ANYWAY", "NOT NOW"), words(TextureShelf.UNSEEN))
        assertEquals("nothing is refused for good here", listOf("DOWNLOAD", "NOT NOW"), words(TextureOffer.ask(mario, page = true)).second)
        assertEquals(listOf("TRY AGAIN", "NOT NOW"), words(TextureOffer.lost(mario, 9, page = true)).second)
        assertEquals(listOf("NOT NOW"), words(TextureOffer.noRoom(mario, 9, Place.CARD, page = true)).second)
    }

    @Test fun thePlayersOwnPackIsTreatedAsTheOthersButNeverUpdated() {
        // His own pack for a game slot. has one for: another size.
        val own = list(Stored("super mario 64_HIRESTEXTURES.hts", 138_000_000)).last()
        assertEquals(State.MANUAL to "ON", own.state to own.value)
        assertEquals("You added these HD textures.\n138 MB in your slot. folder." to listOf("TURN OFF", "DELETE"),
            words(TextureShelf.installed(own)))
        assertEquals("Delete the HD textures you added?\nslot. can't download them again." to listOf("KEEP", "DELETE"),
            words(TextureShelf.delete(own)))
        assertEquals(listOf(false), open(own, Row.TURN_OFF).turned)
        assertEquals(1, open(own, Row.DELETE, Row.DELETE).deleted)
        assertEquals(0, open(own).downloads)
    }

    @Test fun deletingAsksFirst() {
        val here = list(whole(mario)).last()
        assertEquals(1, open(here, Row.DELETE, Row.DELETE).deleted)
        assertEquals(0, open(here, Row.DELETE, Row.KEEP).deleted)
        assertEquals("B keeps them", 0, open(here, Row.DELETE, null).deleted)
        // Off, then deleted: on again the day they come back.
        assertEquals(listOf(true), open(list(whole(mario), off = setOf("m")).last(), Row.DELETE, Row.DELETE).turned)
        assertEquals(listOf(true), open(list(whole(mario), off = setOf("m")).last(), Row.TURN_ON).turned)
    }

    @Test fun aGameRefusedForGoodCanBeDownloadedHere() {
        val away = list().last()
        val player = open(away, Row.DOWNLOAD) { ends.add(done) }
        assertEquals(1, player.downloads)
        assertTrue("offered again before the game", player.allowed)
        assertEquals(listOf(true), player.turned)
        val paused = open(away, Row.DOWNLOAD) { ends.add(Result(End.STOPPED, 9, 0)) }
        assertFalse(paused.allowed)
        assertEquals(0, open(away, Row.NOT_NOW).downloads)
    }

    @Test fun offlineTheDownloadWaitsForTheConnection() {
        val away = list().last()
        val again = open(away, Row.DOWNLOAD, Row.TRY_AGAIN, Row.TRY_AGAIN) { network.addAll(listOf(false, false, true)); ends.add(done) }
        assertEquals(1, again.downloads)
        assertEquals(TextureShelf.OFFLINE.message, again.words().last())
        assertEquals(0, open(away, Row.DOWNLOAD, null) { network.add(false) }.downloads)
        // What is there already needs no network.
        assertEquals(listOf(false), open(list(whole(mario)).last(), Row.TURN_OFF) { network.add(false) }.turned)
    }

    @Test fun aDownloadCutGoesOnOrFreesItsRoom() {
        val paused = list(Stored(kart.part, 95_000_000)).first()
        val on = open(paused, Row.CONTINUE) { ends.add(done) }
        assertEquals("The download stopped at 90 of 596 MB.\nIt goes on from there.", on.words().single())
        assertEquals(1, on.downloads)
        val gone = open(paused, Row.DELETE, Row.DELETE)
        assertEquals("Delete these HD textures? It frees 95 MB.\nYou can download them again here.", gone.words().last())
        assertEquals(1, gone.deleted)
        val lost = open(paused, Row.CONTINUE, Row.TRY_AGAIN, Row.NOT_NOW) {
            ends.addAll(listOf(Result(End.NETWORK, 9, 0), Result(End.NETWORK, 9, 0))) }
        assertEquals(2, lost.downloads)
    }

    @Test fun aNewerVersionReplacesTheOneThere() {
        val old = list(Stored(mario.file, 200_000_000)).last()
        assertEquals(1, open(old, Row.UPDATE) { ends.add(done) }.downloads)
        val kept = open(old, Row.KEEP_THIS)
        assertEquals(0 to 0, kept.downloads to kept.deleted)
        assertTrue("the game doesn't ask it again", kept.keeps)
    }

    @Test fun aGameOnParallelSaysItCantShowThem() {
        val away = list(games = listOf(Game("m", "Super Mario 64", "SUPER MARIO 64", "ParaLLEl N64"))).single()
        val told = open(away, Row.NOT_NOW)
        assertEquals(listOf(TextureShelf.UNSEEN.message), told.words())
        assertEquals(0, told.downloads)
        assertEquals("one question, not two", 1, open(away, Row.ANYWAY) { ends.add(done) }.asked.size)
    }

    @Test fun withoutASlotFolderItIsMadeFirstAndACardOutIsSaid() {
        val away = list().last()
        val made = open(away, Row.CARD) { folder = Folder.NONE; ends.add(done) }
        assertEquals(1, made.downloads)
        assertEquals(listOf(Row.INTERNAL, Row.CARD, Row.NOT_NOW), made.asked.single().rows)
        val held = open(away, Row.INTERNAL) { folder = Folder.NONE; inFolder = listOf(mario.file) }
        assertEquals("another handheld brought it already", 0, held.downloads)
        val out = open(away) { folder = Folder.AWAY }
        assertEquals(1 to 0, out.said.size to out.asked.size)
    }
}
