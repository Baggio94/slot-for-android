package fyi.slot.konkr

import com.github.luben.zstd.ZstdCompressCtx
import fyi.slot.konkr.TexturePacks.End
import fyi.slot.konkr.TexturePacks.Folder
import fyi.slot.konkr.TexturePacks.Offer
import java.io.ByteArrayInputStream
import java.io.IOException
import java.io.InputStream
import java.net.ServerSocket
import kotlin.concurrent.thread
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TexturePacksTest {
    private val block = 1000
    private val raw = ByteArray(4_300) { (it * 31 / 7).toByte() }
    private val frames = raw.toList().chunked(block).map { bytes ->
        ZstdCompressCtx().use { it.setChecksum(true).setLevel(3).compress(bytes.toByteArray()) }
    }
    private val stream = frames.reduce { a, b -> a + b }

    private fun json(file: String = "BANJO TOOIE_HIRESTEXTURES.hts", url: String = "https://example.org/p.zst",
                     size: Int = raw.size, version: String = "0.1.1", blocks: List<Int> = frames.map { it.size },
                     ident: String = "BANJO TOOIE") =
        """{"version":1,"packs":[{"ident":"$ident","title":"Banjo-Tooie Reloaded","author":"GhostlyDark",
            "version":"$version","file":"$file","url":"$url","size":$size,"block":$block,"blocks":$blocks}]}"""

    private val pack = TexturePacks.parse(json()).single()

    @Test fun a_pack_published_since_is_offered_without_an_update() {
        fun of(ident: String, version: String) =
            TexturePacks.parse(json("${ident}_HIRESTEXTURES.hts", ident = ident, version = version))
        val own = of("BANJO TOOIE", "0.1.1") + of("GOLDENEYE", "1")
        val brought = of("BANJO TOOIE", "0.2") + of("NEW GAME", "1")
        val joined = TextureCatalog.join(own, brought)
        assertEquals(listOf("BANJO TOOIE", "GOLDENEYE", "NEW GAME"), joined.map { it.ident })
        assertEquals("the newer one", "0.2", joined.first().version)
        assertEquals("offline, the app's own", own, TextureCatalog.join(own, emptyList()))
    }

    @Test fun the_list_is_read_once_a_day() {
        val day = 24L * 60 * 60 * 1000
        assertTrue("never read", TextureCatalog.due(day * 20_000, 0))
        assertFalse(TextureCatalog.due(day * 20_000 + day - 1, day * 20_000))
        assertTrue(TextureCatalog.due(day * 20_000 + day, day * 20_000))
        assertTrue("slot. was updated", TextureCatalog.due(day * 20_000 + 1, day * 20_000, updated = true))
        assertTrue("the clock was set back", TextureCatalog.due(day * 19_000, day * 20_000))
    }

    @Test fun the_list_only_leads_to_slots_own_releases() {
        fun from(url: String) = TextureCatalog.sound(json(url = url)).size
        assertEquals(1, from("https://github.com/Baggio94/slot-n64-textures/releases/download/a/a.zst"))
        assertEquals(0, from("https://example.org/p.zst"))
        assertEquals(0, from("https://github.com/Baggio94/../other/p.zst"))
        assertEquals("not a list", 0, TextureCatalog.sound("<html>").size)
    }

    private inner class Card(var bytes: ByteArray = ByteArray(0), var room: Long = Long.MAX_VALUE / 2) : TexturePacks.Target {
        var finished = false
        var full = false
        /** The card taken out in the middle of a block. */
        var gone = false
        override val size get() = bytes.size.toLong()
        override fun free() = if (gone && bytes.isNotEmpty()) throw IOException("EIO") else room
        override fun cut(size: Long) { bytes = bytes.copyOf(size.toInt()) }
        override fun add(bytes: ByteArray, count: Int) {
            if (full) { room = 0; throw IOException("ENOSPC") }
            if (gone) { this.bytes += bytes.copyOf(count / 2); throw IOException("EIO") }
            this.bytes += bytes.copyOf(count)
        }
        override fun finish() { finished = true }
        var discarded = false
        override fun discard() { discarded = true }
    }

    /** Gives [each] bytes at a connection, then cuts. */
    private inner class Network(private val each: Int = Int.MAX_VALUE, private val data: ByteArray = stream) : TexturePacks.Source {
        val asked = ArrayList<Long>()
        override fun open(from: Long): InputStream {
            asked += from
            val end = minOf(data.size.toLong(), from + each).toInt()
            return ByteArrayInputStream(data, from.toInt(), end - from.toInt())
        }
    }

    private fun run(source: TexturePacks.Source, card: Card, stop: () -> Boolean = { false },
                    progress: (Long) -> Unit = {}) =
        TexturePacks.download(pack, source, card, progress, stop, wait = {})

    @Test fun aPackIsUnpackedWhileItComes() {
        val card = Card()
        val seen = ArrayList<Long>()
        assertEquals(End.DONE, run(Network(), card, progress = { seen += it }))
        assertArrayEquals(raw, card.bytes)
        assertTrue(card.finished)
        assertEquals(0L, seen.first())
        assertEquals(pack.download, seen.last())
        assertEquals("the bar never goes back", seen.sorted(), seen)
    }

    @Test fun aCutDownloadGoesOnFromItsLastWholeBlock() {
        val card = Card()
        // Wi-Fi lost in the third block: what came stays there.
        val cut = Network(frames[0].size + frames[1].size + 5)
        assertEquals(End.STOPPED, run(cut, card, stop = { card.bytes.size == 2 * block }))
        assertFalse(card.finished)
        assertEquals(2 * block, card.bytes.size)
        // The console died while a block was being written.
        card.bytes += ByteArray(300) { 9 }
        val later = Network()
        assertEquals(End.DONE, run(later, card))
        assertEquals(listOf(pack.offset(2)), later.asked)
        assertArrayEquals(raw, card.bytes)
    }

    @Test fun aNetworkThatComesAndGoesStillBringsThePack() {
        val card = Card()
        assertEquals(End.DONE, run(Network(frames.maxOf { it.size } + 3), card))
        assertArrayEquals(raw, card.bytes)
    }

    @Test fun withoutNetworkThePlayerIsToldAndNothingIsLost() {
        val card = Card(raw.copyOf(2 * block))
        var tries = 0
        assertEquals(End.NETWORK, run({ tries++; throw IOException("no route") }, card))
        assertEquals(4, tries)
        assertArrayEquals(raw.copyOf(2 * block), card.bytes)
    }

    @Test fun aPackThatDoesNotFitIsNotStarted() {
        val need = raw.size + TexturePacks.SPARE
        val network = Network()
        assertEquals(End.NO_ROOM, run(network, Card(room = need - 1)))
        assertTrue(network.asked.isEmpty())
        assertEquals(1L, TexturePacks.missing(pack, 0, need - 1))
        assertEquals(End.DONE, run(Network(), Card(room = need)))
        // Filled by something else meanwhile.
        assertEquals(End.NO_ROOM, run(Network(), Card(room = need).also { it.full = true }))
    }

    /** An empty file left on a full KPA would have offered CONTINUE. */
    @Test fun aDownloadThatNeverBeganIsNotOfferedToContinue() {
        val full = Card(room = 0)
        assertEquals(End.NO_ROOM, run(Network(), full))
        assertTrue(full.discarded)
        val offline = Card()
        assertEquals(End.NETWORK, run({ throw IOException("no route") }, offline))
        assertTrue(offline.discarded)
        // One block there: it stays, for the next time.
        val begun = Card(raw.copyOf(block))
        assertEquals(End.NETWORK, run({ throw IOException("no route") }, begun))
        assertFalse(begun.discarded)
        val whole = Card()
        assertEquals(End.DONE, run(Network(), whole))
        assertFalse(whole.discarded)
    }

    @Test fun aCardTakenOutStopsTheDownloadWithoutSpoilingIt() {
        val card = Card().also { it.gone = true }
        val network = Network()
        assertEquals(End.STORAGE, run(network, card))
        assertEquals("not tried again over half a block", 1, network.asked.size)
        // Back in: that half goes, the rest comes.
        card.gone = false
        assertEquals(End.DONE, run(Network(), card))
        assertArrayEquals(raw, card.bytes)
    }

    @Test fun aDamagedPackIsNeverGivenToTheGame() {
        val bad = stream.copyOf().also { it[frames[0].size + frames[1].size - 2] = (it[frames[0].size + frames[1].size - 2] + 1).toByte() }
        val card = Card()
        val network = Network(data = bad)
        assertEquals(End.DAMAGED, run(network, card))
        assertEquals("asked for again once", 2, network.asked.size)
        assertFalse(card.finished)
        assertArrayEquals(raw.copyOf(block), card.bytes)
    }

    @Test fun aPackAlreadyWholeOnlyTakesItsName() {
        val network = Network()
        val card = Card(raw.copyOf())
        assertEquals(End.DONE, run(network, card))
        assertTrue(card.finished && network.asked.isEmpty())
    }

    /** Ocarina's pack: 3.2 GB, where GitHub takes files of 2 GB. */
    @Test fun aPackInTwoFilesComesAsOne() {
        fun parts(vararg from: Int) = json().replace("\"size\"", from.joinToString(",", "\"parts\":[", "],") {
            """{"block":$it,"url":"https://example.org/p$it.zst"}""" } + "\"size\"")
        val two = TexturePacks.parse(parts(2)).single()
        val cut = two.offset(2).toInt()
        val files = mapOf(two.url to stream.copyOf(cut), "https://example.org/p2.zst" to stream.copyOfRange(cut, stream.size))
        val asked = ArrayList<Pair<String, Long>>()
        val source = TexturePacks.whole(two) { url, from ->
            asked += url to from
            files.getValue(url).let { ByteArrayInputStream(it, from.toInt(), it.size - from.toInt()) }
        }
        var waits = 0
        val card = Card()
        assertEquals(End.DONE, TexturePacks.download(two, source, card, {}, { false }) { waits++ })
        assertArrayEquals(raw, card.bytes)
        assertEquals(listOf(two.url to 0L, "https://example.org/p2.zst" to 0L), asked)
        assertEquals("the second file isn't a cut", 0, waits)
        // Goes on in the middle of the second file, without the first.
        asked.clear()
        val later = Card(raw.copyOf(3 * block))
        assertEquals(End.DONE, TexturePacks.download(two, source, later, {}, { false }) { waits++ })
        assertArrayEquals(raw, later.bytes)
        assertEquals(listOf("https://example.org/p2.zst" to frames[2].size.toLong()), asked)
        for (bad in listOf(parts(0), parts(5), parts(3, 2), parts(2).replace("https://example.org/p2", "http://example.org/p2"))) {
            assertTrue(bad, TexturePacks.parse(bad).isEmpty())
        }
    }

    @Test fun aCatalogEntryThatIsNotSoundIsLeftOut() {
        assertNotNull(pack)
        for (bad in listOf(json(file = "../../slot.json"), json(file = "MARIOKART64_HIRESTEXTURES.hts"),
            json(file = "BANJO TOOIE_HIRESTEXTURES.exe"), json(url = "http://example.org/p.zst"),
            json(size = raw.size + block), json(version = "../1"), json(blocks = List(5) { Int.MAX_VALUE }),
            json(blocks = List(5) { 0 }), "{", """{"version":2,"packs":[]}""", """{"version":1}""")) {
            assertTrue(bad, TexturePacks.parse(bad).isEmpty())
        }
    }

    @Test fun theLibraryAndTheFolderNameAGameAsGLideN64Does() {
        assertEquals("Turok 3- Shadow of O", N64Textures.identOfTitle("Turok 3: Shadow of O"))
        assertEquals("STARFOX64", N64Textures.identOfTitle("STARFOX64   "))
        assertEquals(null, N64Textures.identOfTitle(""))
        assertEquals("BANJO TOOIE", N64Textures.identOfPack("BANJO TOOIE_HIRESTEXTURES.hts"))
        assertEquals("BANJO TOOIE", N64Textures.identOfPack("BANJO TOOIE_hirestextures.HTC"))
        for (other in listOf("README.txt", pack.part, "_HIRESTEXTURES.hts")) assertEquals(null, N64Textures.identOfPack(other))
    }

    @Test fun theOfferIsMadeOnlyWhenItHelps() {
        val core = "Mupen64Plus-Next"
        val readme = mapOf("README.txt" to 12L)
        assertEquals(Offer.ASK, TexturePacks.offer(pack, core, Folder.READY, readme, never = false))
        assertEquals(Offer.ASK, TexturePacks.offer(pack, "Joey64", Folder.READY, readme, never = false))
        assertEquals(Offer.RESUME, TexturePacks.offer(pack, core, Folder.READY, mapOf(pack.part to 9L), never = false))
        assertEquals(Offer.FOLDER, TexturePacks.offer(pack, core, Folder.NONE, emptyMap(), never = false))
        // Never again, a core that can't, no pack, the card taken out.
        assertEquals(Offer.NONE, TexturePacks.offer(pack, core, Folder.READY, readme, never = true))
        assertEquals(Offer.NONE, TexturePacks.offer(pack, "ParaLLEl N64", Folder.READY, readme, never = false))
        assertEquals(Offer.NONE, TexturePacks.offer(null, core, Folder.READY, readme, never = false))
        assertEquals(Offer.NONE, TexturePacks.offer(pack, core, Folder.AWAY, emptyMap(), never = false))
        // The player's own pack, in either of GLideN64's kinds.
        assertEquals(Offer.NONE, TexturePacks.offer(pack, core, Folder.READY,
            mapOf("banjo tooie_HIRESTEXTURES.htc" to 9L), never = false))
    }

    @Test fun theDownloadAsksTheServerForTheRestOnly() {
        val server = ServerSocket(0, 5, java.net.InetAddress.getLoopbackAddress())
        val ranges = java.util.Collections.synchronizedList(ArrayList<String?>())
        val obeys = java.util.concurrent.atomic.AtomicBoolean(true)
        thread(isDaemon = true) {
            while (true) {
                val call = try { server.accept() } catch (_: IOException) { return@thread }
                try {
                    call.use {
                        val lines = it.getInputStream().bufferedReader()
                        val head = generateSequence { lines.readLine() }.takeWhile { line -> line.isNotEmpty() }.toList()
                        val range = head.firstOrNull { line -> line.startsWith("Range:", true) }?.substringAfter(": ")
                        ranges += range
                        val from = if (obeys.get()) range?.removePrefix("bytes=")?.removeSuffix("-")?.toInt() ?: 0 else 0
                        it.getOutputStream().run {
                            write(((if (from > 0) "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes " +
                                "$from-${stream.size - 1}/${stream.size}\r\n" else "HTTP/1.1 200 OK\r\n") +
                                "Content-Length: ${stream.size - from}\r\nConnection: close\r\n\r\n").toByteArray())
                            write(stream, from, stream.size - from)
                            flush()
                        }
                    }
                } catch (_: IOException) { }
            }
        }
        try {
            val source = PackDownload(TexturePacks.Pack(pack.ident, pack.title, pack.author, pack.version, pack.file,
                "http://127.0.0.1:${server.localPort}/p", pack.size, pack.block, pack.blocks))
            val card = Card(raw.copyOf(3 * block))
            assertEquals(End.DONE, run(source, card))
            assertArrayEquals(raw, card.bytes)
            assertEquals(listOf<String?>("bytes=${pack.offset(3)}-"), ranges.toList())
            // A server that sends it all again must not spoil the file.
            obeys.set(false)
            val kept = Card(raw.copyOf(3 * block))
            assertEquals(End.NETWORK, run(source, kept))
            assertArrayEquals(raw.copyOf(3 * block), kept.bytes)
        } finally { server.close() }
    }

    /** On Android, disconnect ends a read under way; the JVM's own waits for
     *  it, so the network is played here (PackDownload.cancel: the KPA). */
    @Test fun pauseAndPlayNeverWaitsForANetworkGoneQuiet() {
        val cancelled = java.util.concurrent.CountDownLatch(1)
        val quiet = TexturePacks.Source {
            object : InputStream() {
                override fun read(): Int { cancelled.await(); throw IOException("Socket closed") }
                override fun read(b: ByteArray, off: Int, len: Int): Int = read()
            }
        }
        thread(isDaemon = true) { Thread.sleep(100); cancelled.countDown() }
        var slept = 0
        val end = TexturePacks.download(pack, quiet, Card(), {}, { cancelled.count == 0L }, { slept++ })
        assertEquals("stopped, not a lost connection", End.STOPPED, end)
        assertEquals("no wait before the game", 0, slept)
    }
}
