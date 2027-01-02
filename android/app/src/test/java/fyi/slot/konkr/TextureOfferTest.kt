package fyi.slot.konkr

import fyi.slot.konkr.TextureOffer.Place
import fyi.slot.konkr.TextureOffer.Result
import fyi.slot.konkr.TextureOffer.Row
import fyi.slot.konkr.TextureOffer.Screen
import fyi.slot.konkr.TexturePacks.End
import fyi.slot.konkr.TexturePacks.Folder
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The windows before an N64 game whose HD textures can be downloaded. */
class TextureOfferTest {
    private val core = "Mupen64Plus-Next"
    // Banjo-Kazooie Reloaded's own sizes: 50 MB sent, 244 MB in the folder.
    private val pack = TexturePacks.Pack("Banjo-Kazooie", "Banjo-Kazooie Reloaded", "GhostlyDark", "0.2.1",
        "Banjo-Kazooie_HIRESTEXTURES.hts", "https://example.org/p.zst", 244_010_705L, 8_388_608,
        List(29) { 1_700_000 } + 974_718)

    /** A player who answers [answers] in order (null: B), then B. */
    private inner class Player(vararg answers: Row?) : TextureOffer.Table {
        val left = ArrayDeque(answers.toList())
        val asked = ArrayList<Screen>()
        var folder = Folder.READY
        var names = listOf("README.txt")
        var came = 0L
        var card = false
        var afterFolder: (Player) -> Boolean? = { it.folder = Folder.READY; true }
        val made = ArrayList<Place>()
        val ends = ArrayDeque<Result?>()
        var downloads = 0
        var refused = false
        val said = ArrayList<String>()
        var looked = false

        override fun folder(): Folder { looked = true; return folder }
        override fun place() = Place.CARD
        var size = pack.size
        override fun files(): Map<String, Long> { looked = true; return names.associateWith { size } }
        override fun came() = came
        override fun ask(screen: Screen): Row? {
            asked.add(screen)
            val row = left.removeFirstOrNull()
            assertTrue("$row isn't in ${screen.rows}", row == null || row in screen.rows)
            return row
        }
        override fun card() = card
        override fun makeFolder(place: Place): Boolean? { made.add(place); return afterFolder(this) }
        override fun download(): Result? { downloads++; return ends.removeFirst() }
        override fun never() { refused = true }
        var kept = false
        override fun kept() = kept
        override fun keep() { kept = true }
        override fun say(message: String) { said.add(message) }
        fun starts(core: String = this@TextureOfferTest.core, never: Boolean = false, pack: TexturePacks.Pack = this@TextureOfferTest.pack) =
            TextureOffer.run(pack, core, never, this)
        fun words() = asked.map { it.message }
    }

    private fun words(screen: Screen) = screen.message to screen.rows.map { it.label }

    @Test fun eachWindowSaysWhatThereIsToDownloadAndWhatToChoose() {
        val never = "NEVER FOR THIS GAME"
        assertEquals("Banjo-Kazooie Reloaded, by GhostlyDark.\n50 MB to download, 244 MB in your slot. folder.\n" +
            "They can slow some games down a little." to
            listOf("DOWNLOAD", "NOT NOW", never), words(TextureOffer.ask(pack)))
        assertEquals("The download stopped at 21 of 50 MB.\nIt goes on from there." to
            listOf("CONTINUE", "NOT NOW", never), words(TextureOffer.resume(pack, 21_400_000)))
        assertEquals("Connection lost at 21 of 50 MB.\nWhat came is kept." to
            listOf("TRY AGAIN", "PLAY NOW"), words(TextureOffer.lost(pack, 21_400_000)))
        assertEquals("Not enough room: 244 MB needed.\nFree 180 MB more on your SD card." to
            listOf("PLAY NOW", never), words(TextureOffer.noRoom(pack, 179_100_000, Place.CARD)))
        assertEquals("50 MB to download. They go in your slot. folder, and you don't have one yet. Where?" to
            listOf("INTERNAL STORAGE", "SD CARD", "NOT NOW", never), words(TextureOffer.noFolder(pack, card = true)))
        assertEquals("no card, no SD CARD row", listOf("INTERNAL STORAGE", "NOT NOW", never),
            words(TextureOffer.noFolder(pack, card = false)).second)
        // Nothing came: nothing is said to be kept.
        assertEquals("Connection lost at 0 of 50 MB.", TextureOffer.lost(pack, 0).message)
    }

    @Test fun theBarSaysHowFarItIsAndTheTimeLeft() {
        val start = TextureOffer.progress(pack, 1_000_000, 0, 1_000)
        assertEquals("1 OF 50 MB", start.label)
        assertEquals("the speed isn't known yet", "", start.left)
        val later = TextureOffer.progress(pack, 21_000_000, 0, 42_000)
        assertEquals("21 OF 50 MB" to "1 MIN LEFT", later.label to later.left)
        assertEquals(.42f, later.done, .01f)
        // Gone on from 21 MB: what had come before isn't this try's speed.
        assertEquals("5 MIN LEFT", TextureOffer.progress(pack, 22_000_000, 21_000_000, 10_000).left)
        assertEquals("a stalled network promises nothing", "",
            TextureOffer.progress(pack, 21_000_000, 21_000_000, 10_000).left)
        assertEquals("80%", TextureOffer.folderProgress(80).label)
        assertEquals("1.9 GB" to "0.4 of 1.9 GB", TextureOffer.size(1_900_000_000) to TextureOffer.of(410_000_000, 1_900_000_000))
    }

    @Test fun aGameWithNoPackStartsWithoutLookingAnywhere() {
        val player = Player()
        assertTrue(TextureOffer.run(null, core, false, player))
        assertTrue(player.starts(core = "ParaLLEl N64"))
        assertTrue(player.starts(never = true))
        assertFalse("the folder isn't read for nothing", player.looked)
        player.names = listOf(pack.file)
        assertTrue("the pack is there", player.starts())
        player.folder = Folder.AWAY
        assertTrue("the card is out", player.starts())
        assertTrue(player.asked.isEmpty())
    }

    @Test fun eachAnswerLeadsWhereItSays() {
        val download = Player(Row.DOWNLOAD).apply { ends.add(Result(End.DONE, 0, 0)) }
        assertTrue(download.starts())
        assertEquals(1, download.downloads)
        val notNow = Player(Row.NOT_NOW)
        assertTrue(notNow.starts())
        assertFalse("asked again next time", notNow.refused)
        val never = Player(Row.NEVER)
        assertTrue(never.starts())
        assertTrue(never.refused)
        assertEquals("he is told where they stay", listOf("Find them again in Nintendo 64, HD Textures."), never.said)
        assertEquals(0, notNow.downloads + never.downloads)
        assertFalse("B: back to the shelf", Player(null).starts())
        val pause = Player(Row.DOWNLOAD).apply { ends.add(Result(End.STOPPED, 9, 0)) }
        assertTrue("Pause and Play plays", pause.starts())
        val back = Player(Row.DOWNLOAD).apply { ends.add(null) }
        assertFalse("B while it downloads: back to the shelf", back.starts())
    }

    @Test fun aStoppedDownloadIsOfferedToContinue() {
        val player = Player(Row.CONTINUE).apply {
            names = listOf(pack.part); came = 21_400_000; ends.add(Result(End.DONE, 0, 0))
        }
        assertTrue(player.starts())
        assertEquals(listOf(TextureOffer.resume(pack, 21_400_000).message), player.words())
    }

    /** The pack's next version, for who has 0.2.1. */
    private val newer = TexturePacks.Pack(pack.ident, pack.title, pack.author, "0.3", pack.file, "https://example.org/q.zst",
        250_000_000L, 8_388_608, List(29) { 1_700_000 } + 2_700_000, older = listOf(pack.size))

    private fun owner(vararg answers: Row?) = Player(*answers).apply { names = listOf(pack.file) }

    @Test fun aNewerVersionIsAskedAboutOnceBeforeTheGame() {
        assertEquals("A newer version is out.\n52 MB to download. It replaces the one you have." to
            listOf("UPDATE", "KEEP THIS ONE"), words(TextureOffer.update(newer)))
        val update = owner(Row.UPDATE).apply { ends.add(Result(End.DONE, 0, 0)) }
        assertTrue(update.starts(pack = newer))
        assertEquals(1 to 1, update.asked.size to update.downloads)
        val keep = owner(Row.KEEP_THIS)
        assertTrue(keep.starts(pack = newer))
        assertEquals(0, keep.downloads)
        assertFalse("only this version: the game's textures are still his", keep.refused)
        assertTrue(keep.starts(pack = newer))
        assertEquals("never asked twice", 1, keep.asked.size)
        val back = owner(null, Row.KEEP_THIS)
        assertFalse("B: back to the shelf", back.starts(pack = newer))
        assertFalse("and no answer", back.kept)
        assertTrue(back.starts(pack = newer))
        assertEquals(2, back.asked.size)
    }

    @Test fun nothingIsAskedOfWhoHasTheLastVersionOrHisOwn() {
        for (size in listOf(newer.size, 99_000_000L)) owner().let {
            it.size = size
            assertTrue(it.starts(pack = newer))
            assertTrue("$size", it.asked.isEmpty())
        }
        val never = owner()
        assertTrue(never.starts(never = true, pack = newer))
        assertTrue(never.asked.isEmpty())
    }

    @Test fun anUpdateStoppedOnItsWayGoesOnAtTheNextLaunch() {
        val pause = owner(Row.UPDATE).apply { ends.add(Result(End.STOPPED, 21_400_000, 0)) }
        assertTrue("Pause and Play plays with the ones he has", pause.starts(pack = newer))
        fun next(vararg answers: Row?) = owner(*answers).apply { names = listOf(pack.file, newer.part); came = 21_400_000 }
        val on = next(Row.CONTINUE).apply { ends.add(Result(End.DONE, 0, 0)) }
        assertTrue(on.starts(pack = newer))
        assertEquals("The update stopped at 21 of 52 MB.\nIt goes on from there." to listOf("CONTINUE", "KEEP THIS ONE"),
            words(on.asked.single()))
        val keep = next(Row.KEEP_THIS)
        assertTrue(keep.starts(pack = newer))
        assertTrue(keep.kept)
        assertEquals(0, keep.downloads)
        // Kept, then asked for on the page and paused there.
        val page = next(Row.CONTINUE).apply { kept = true; ends.add(Result(End.DONE, 0, 0)) }
        assertTrue(page.starts(pack = newer))
        assertEquals(1, page.downloads)
    }

    @Test fun anUpdateThatDoesntFitLeavesTheVersionThere() {
        val player = owner(Row.UPDATE, Row.KEEP_THIS).apply { ends.add(Result(End.NO_ROOM, 0, 180_000_000)) }
        assertTrue(player.starts(pack = newer))
        assertEquals(listOf("PLAY NOW", "KEEP THIS ONE"), player.asked.last().rows.map { it.label })
        assertTrue(player.kept)
        assertFalse(player.refused)
    }

    @Test fun aLostConnectionCanBeTriedAgainOrLeft() {
        val again = Player(Row.DOWNLOAD, Row.TRY_AGAIN, Row.TRY_AGAIN).apply {
            ends.addAll(listOf(Result(End.NETWORK, 5_000_000, 0), Result(End.NETWORK, 9_000_000, 0), Result(End.DONE, 0, 0)))
        }
        assertTrue(again.starts())
        assertEquals(3, again.downloads)
        assertTrue(again.words().last().startsWith("Connection lost at 9 of"))
        val play = Player(Row.DOWNLOAD, Row.PLAY).apply { ends.add(Result(End.NETWORK, 0, 0)) }
        assertTrue(play.starts())
        assertFalse(Player(Row.DOWNLOAD, null).apply { ends.add(Result(End.NETWORK, 0, 0)) }.starts())
    }

    @Test fun aFullCardSaysHowMuchToFreeAndTheGameStarts() {
        val player = Player(Row.DOWNLOAD, Row.PLAY).apply { ends.add(Result(End.NO_ROOM, 0, 180_000_000)) }
        assertTrue(player.starts())
        assertTrue(player.words().last().endsWith("Free 180 MB more on your SD card."))
        val never = Player(Row.DOWNLOAD, Row.NEVER).apply { ends.add(Result(End.NO_ROOM, 0, 180_000_000)) }
        assertTrue(never.starts())
        assertTrue(never.refused)
    }

    @Test fun withoutASlotFolderItIsMadeThenTheDownloadStarts() {
        val player = Player(Row.CARD).apply { folder = Folder.NONE; card = true; ends.add(Result(End.DONE, 0, 0)) }
        assertTrue(player.starts())
        assertEquals(listOf(Place.CARD), player.made)
        assertEquals("one question, not two", 1, player.asked.size)
        assertEquals(1, player.downloads)
        // Android's picker left without a folder: asked again.
        val changed = Player(Row.INTERNAL, Row.NOT_NOW).apply { folder = Folder.NONE; afterFolder = { false } }
        assertTrue(changed.starts())
        assertEquals(2, changed.asked.size)
        // Another handheld's folder, which has the pack.
        val other = Player(Row.INTERNAL).apply {
            folder = Folder.NONE
            afterFolder = { it.folder = Folder.READY; it.names = listOf(pack.file); true }
        }
        assertTrue(other.starts())
        assertEquals(0, other.downloads)
        // B while the folder is copied to.
        val back = Player(Row.INTERNAL).apply { folder = Folder.NONE; afterFolder = { null } }
        assertFalse(back.starts())
    }

    @Test fun aPackThatCantBeSavedNeverKeepsTheGame() {
        for (end in listOf(End.STORAGE, End.DAMAGED)) {
            val player = Player(Row.DOWNLOAD).apply { ends.add(Result(end, 0, 0)) }
            assertTrue(player.starts())
            assertEquals(1, player.said.size)
        }
    }

    @Test fun everyPackListedInTheAppIsSound() {
        val file = generateSequence(File("").absoluteFile) { it.parentFile }
            .map { File(it, "android/app/src/main/assets/n64-texture-packs.json") }.first { it.isFile }
        val listed = org.json.JSONObject(file.readText()).getJSONArray("packs").length()
        val packs = TexturePacks.parse(file.readText())
        assertEquals("an entry slot. would leave out", listed, packs.size)
        assertEquals("one pack for a game", packs.size, packs.map { it.ident }.toSet().size)
        assertEquals("the packs published for 3.5.0", 13, packs.size)
        assertEquals("Perfect Dark's first pack is offered the 0.99", listOf(404_281_445L), packs.single { it.ident == "Perfect Dark" }.older)
        // A window's five lines hold them on the narrowest screen.
        assertEquals(emptyList<String>(), packs.map { it.note }.filter { it.length > 60 })
        assertTrue("whom to thank", packs.none { it.author.isBlank() })
    }
}
