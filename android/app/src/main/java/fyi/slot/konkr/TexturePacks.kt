package fyi.slot.konkr

import com.github.luben.zstd.Zstd
import com.github.luben.zstd.ZstdException
import java.io.IOException
import java.io.InputStream
import org.json.JSONArray
import org.json.JSONObject

/**
 * N64 HD texture packs downloaded by slot. (3.5.0), written straight where
 * the player's own go: slot./Textures/N64 (N64Textures).
 *
 * A pack is 34 MB to download and 244 MB in the folder, up to 2 GB: it is
 * decompressed while it comes, so it never takes its room twice. It is cut
 * in blocks (8 MB each in the folder), each its own zstd frame with its
 * checksum: a download cut by the network, the sleep or an empty battery
 * goes on from the last whole block.
 */
internal object TexturePacks {
    /** One pack of the catalog. [ident]: the game's name for GLideN64.
     *  [note]: said in place of the usual word about its speed. [older]: the
     *  sizes of the versions slot. gave before, which it can replace.
     *  [parts]: the files after [url], for a pack too big for one (GitHub
     *  takes 2 GB): the block each starts at, and where it is. */
    class Pack(val ident: String, val title: String, val author: String, val version: String,
               val file: String, val url: String, val size: Long, val block: Int, val blocks: List<Int>,
               val note: String = "", val older: List<Long> = emptyList(),
               val parts: List<Pair<Int, String>> = emptyList()) {
        /** What there is to download. */
        val download: Long = blocks.sumOf { it.toLong() }
        /** Its name while it isn't whole: another version never goes on
         *  from this one's blocks, and GLideN64 never opens it. */
        val part: String get() = "$file.$version$PART"
        fun rawSize(index: Int): Int =
            if (index < blocks.size - 1) block else (size - block.toLong() * (blocks.size - 1)).toInt()
        /** Where block [index] starts in the download. */
        fun offset(index: Int): Long = (0 until index).sumOf { blocks[it].toLong() }
        /** The file that holds byte [at] of the download: its address, where
         *  it starts and where it ends. */
        fun file(at: Long): Triple<String, Long, Long> {
            val starts = listOf(0L to url) + parts.map { (block, url) -> offset(block) to url }
            val last = starts.indexOfLast { it.first <= at }
            return Triple(starts[last].second, starts[last].first, starts.getOrNull(last + 1)?.first ?: download)
        }
    }

    const val PART = ".part"
    private const val VERSION = 1
    private const val MAX_BLOCK = 16 * 1024 * 1024
    private const val MAX_SIZE = 4L * 1024 * 1024 * 1024 - 1 // One file on a FAT32 card.
    /** Left free after a pack: saves and states still need room. */
    const val SPARE = 200L * 1024 * 1024
    /** Cuts in a row, without a block gained, before the player is told. */
    private const val TRIES = 4

    /** The packs slot. offers, listed in the app and, for those published
     *  since, by TextureCatalog: a launch reads no server to know them. None
     *  listed, nothing is ever asked. */
    private const val CATALOG = "n64-texture-packs.json"
    @Volatile private var listed: List<Pack>? = null
    fun catalog(context: android.content.Context): List<Pack> = listed ?: (try {
        parse(context.assets.open(CATALOG).use { it.readBytes().toString(Charsets.UTF_8) })
    } catch (_: IOException) { emptyList() }).let { TextureCatalog.join(it, TextureCatalog.brought(context)) }
        .also { listed = it }

    fun listAgain() { listed = null }

    /** The catalog's packs; one that isn't sound is left out, never guessed. */
    fun parse(json: String): List<Pack> {
        val root = try { JSONObject(json) } catch (_: org.json.JSONException) { return emptyList() }
        if (root.optInt("version") != VERSION) return emptyList()
        val list = root.optJSONArray("packs") ?: JSONArray()
        return (0 until list.length()).mapNotNull { i -> list.optJSONObject(i)?.let(::pack) }
    }

    private fun pack(o: JSONObject): Pack? {
        val blocks = o.optJSONArray("blocks") ?: return null
        val pack = Pack(o.optString("ident"), o.optString("title"), o.optString("author"),
            o.optString("version"), o.optString("file"), o.optString("url"), o.optLong("size"),
            o.optInt("block"), (0 until blocks.length()).map { blocks.optInt(it) }, o.optString("note"),
            o.optJSONArray("older")?.let { sizes -> (0 until sizes.length()).map { sizes.optLong(it) } }.orEmpty(),
            o.optJSONArray("parts")?.let { parts -> (0 until parts.length()).map { i ->
                parts.optJSONObject(i).let { (it?.optInt("block") ?: 0) to it?.optString("url").orEmpty() }
            } }.orEmpty())
        return pack.takeIf(::sound)
    }

    /** A name from the network never leaves the packs' folder, and the
     *  sizes agree: nothing is asked of the memory or the card before. */
    private fun sound(pack: Pack): Boolean {
        fun plain(name: String) = name.isNotBlank() && name.length <= 80 && !name.startsWith(".") &&
            name.none { it in "/\\:*?\"<>|" || it.code < 32 }
        if (pack.title.isBlank() || !plain(pack.ident) || !plain(pack.file) || !plain(pack.version)) return false
        if (N64Textures.packName(listOf(pack.file), pack.ident) == null) return false
        if (!pack.url.startsWith("https://")) return false
        if (pack.block !in 1..MAX_BLOCK || pack.size !in 1..MAX_SIZE) return false
        if (pack.blocks.size.toLong() != (pack.size + pack.block - 1) / pack.block) return false
        if (pack.parts.any { (block, url) -> block !in 1 until pack.blocks.size || !url.startsWith("https://") }) return false
        if (pack.parts.zipWithNext().any { (a, b) -> a.first >= b.first }) return false
        // zstd never makes a block more than a little bigger than it was.
        return pack.blocks.all { it in 1..(pack.block + pack.block / 128 + 1024) }
    }

    enum class Offer {
        /** The game starts, nothing is asked. */
        NONE,
        /** Download, Not now, Never for this game. */
        ASK,
        /** The same, a part of it there already. */
        RESUME,
        /** No slot. folder yet: it is made first. */
        FOLDER,
        /** An older version slot. gave is there: Update, Keep this one. */
        UPDATE,
        /** The same, a part of the newer one there already. */
        GO_ON,
    }

    enum class Folder { NONE, AWAY, READY }

    /**
     * What is asked before a game starts, for its [pack]. [files]: those in
     * the packs' folder, by name, and their sizes. The player's own pack is
     * never replaced, and a card taken out asks nothing: the pack may well
     * be on it. [kept]: he keeps the version he has rather than this one.
     */
    fun offer(pack: Pack?, core: String, folder: Folder, files: Map<String, Long>, never: Boolean,
              kept: Boolean = false): Offer {
        if (pack == null || never || core !in CORES || folder == Folder.AWAY) return Offer.NONE
        if (folder == Folder.NONE) return Offer.FOLDER
        val there = N64Textures.packName(files.keys, pack.ident)
            ?: return if (pack.part in files) Offer.RESUME else Offer.ASK
        return when {
            !outdated(pack, files.getValue(there)) -> Offer.NONE
            // Asked for since, on the page: it goes on.
            pack.part in files -> Offer.GO_ON
            kept -> Offer.NONE
            else -> Offer.UPDATE
        }
    }

    /** A version slot. gave before, by its [size]; the player's own isn't. */
    fun outdated(pack: Pack, size: Long): Boolean = size != pack.size && size in pack.older

    /** The cores that read GLideN64's packs; ParaLLEl doesn't. */
    val CORES = setOf("Mupen64Plus-Next", "Joey64")

    /** Where the pack comes from: its bytes from [from] on. */
    fun interface Source { fun open(from: Long): InputStream }

    /** [pack]'s download read as one, whatever the files it is in. [open]
     *  gives a file from one of its bytes on. */
    fun whole(pack: Pack, open: (url: String, from: Long) -> InputStream) = Source { from ->
        object : InputStream() {
            private var at = from
            private var end = 0L
            private var input: InputStream? = null

            override fun read(): Int = ByteArray(1).let { if (read(it, 0, 1) < 0) -1 else it[0].toInt() and 0xff }

            override fun read(bytes: ByteArray, off: Int, len: Int): Int {
                if (at >= pack.download) return -1
                if (input == null || at >= end) {
                    input?.close()
                    input = null
                    val (url, start, stop) = pack.file(at)
                    end = stop
                    input = open(url, at - start)
                }
                val n = input!!.read(bytes, off, minOf(len.toLong(), end - at).toInt())
                if (n > 0) at += n
                return n
            }

            override fun close() { input?.close() }
        }
    }

    /** The pack's file in the folder while it comes. */
    interface Target {
        /** What is written already. */
        val size: Long
        /** The storage's free room, in bytes. */
        fun free(): Long
        /** Cuts the file at [size]: a block half written goes. */
        fun cut(size: Long)
        /** Adds a block, kept even if the battery goes at once. */
        fun add(bytes: ByteArray, count: Int)
        /** The pack is whole: it takes its name. */
        fun finish()
        /** The file goes. */
        fun discard()
    }

    enum class End { DONE, STOPPED, NO_ROOM, NETWORK, DAMAGED, STORAGE }

    /** The room still missing for the rest of [pack], 0 when it fits. */
    fun missing(pack: Pack, written: Long, free: Long): Long =
        (pack.size - written + SPARE - free).coerceAtLeast(0L)

    /**
     * Brings [pack] from [source] into [target], on from what is there.
     * [progress]: what is downloaded, of [Pack.download]. [stop] is asked
     * at each step; [wait] sleeps between two tries. Whatever the end, what
     * is written stays for the next time; with nothing written, no empty
     * file stays, or the next launch would offer to continue it.
     */
    fun download(pack: Pack, source: Source, target: Target, progress: (Long) -> Unit,
                 stop: () -> Boolean, wait: (Long) -> Unit = Thread::sleep): End {
        val end = bring(pack, source, target, progress, stop, wait)
        if (end != End.DONE && try { target.size == 0L } catch (_: IOException) { false }) target.discard()
        return end
    }

    private fun bring(pack: Pack, source: Source, target: Target, progress: (Long) -> Unit,
                      stop: () -> Boolean, wait: (Long) -> Unit): End {
        var next: Int
        try {
            next = (target.size / pack.block).toInt().coerceAtMost(pack.blocks.size)
            if (target.size >= pack.size) next = pack.blocks.size
            val whole = minOf(next.toLong() * pack.block, pack.size)
            if (target.size != whole) target.cut(whole)
            if (missing(pack, whole, target.free()) > 0) return End.NO_ROOM
        } catch (_: IOException) { return End.STORAGE }
        val raw = ByteArray(pack.block)
        val packed = ByteArray(pack.blocks.max())
        var tries = 0
        var damaged = false
        progress(pack.offset(next))
        while (next < pack.blocks.size) {
            if (stop()) return End.STOPPED
            val began = next
            try {
                var at = pack.offset(next)
                source.open(at).use { input ->
                    while (next < pack.blocks.size) {
                        val size = pack.blocks[next]
                        var got = 0
                        while (got < size) {
                            if (stop()) return End.STOPPED
                            val n = input.read(packed, got, minOf(size - got, 64 * 1024))
                            if (n < 0) throw IOException("cut")
                            got += n
                            progress(at + got)
                        }
                        // The same block wrong twice is the pack's fault.
                        if (!unpack(packed, size, raw, pack.rawSize(next))) {
                            if (damaged) return End.DAMAGED
                            damaged = true
                            throw IOException("damaged block $next")
                        }
                        damaged = false
                        try { target.add(raw, pack.rawSize(next)) } catch (_: IOException) {
                            // Never tried again here: half a block may be written.
                            val free = try { target.free() } catch (_: IOException) { Long.MAX_VALUE }
                            return if (free < pack.block) End.NO_ROOM else End.STORAGE
                        }
                        at += size
                        next++
                    }
                }
            } catch (_: IOException) {
                tries = if (next > began) 1 else tries + 1
                if (tries >= TRIES) return End.NETWORK
                if (stop()) return End.STOPPED
                wait(1000L shl (tries - 1))
            }
        }
        return try { target.finish(); End.DONE } catch (_: IOException) { End.STORAGE }
    }

    private fun unpack(packed: ByteArray, size: Int, raw: ByteArray, expected: Int): Boolean = try {
        Zstd.decompressByteArray(raw, 0, expected, packed, 0, size) == expected.toLong()
    } catch (_: ZstdException) { false }
}
