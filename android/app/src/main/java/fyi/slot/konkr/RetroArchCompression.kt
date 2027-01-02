package fyi.slot.konkr

import com.github.luben.zstd.Zstd
import com.github.luben.zstd.ZstdException
import java.io.ByteArrayOutputStream
import java.util.zip.Inflater
import java.util.zip.Deflater

/** RetroArch libretro-common rzip_stream.c chunk format, strict bounded v1
 * (zlib) and v2 (zstd) decoding. Writes remain v1 for existing RetroArch builds.
 */
internal object RetroArchCompression {
    private val marker = byteArrayOf(35,82,90,73,80,118) // #RZIPv
    private const val LIMIT = 65 * 1024 * 1024

    fun isRzip(data: ByteArray): Boolean =
        data.size >= 20 && marker.indices.all { data[it] == marker[it] } &&
        data[7] == 35.toByte()

    fun isRzip(file: java.io.File): Boolean = head(file)?.let(::isRzip) == true

    private fun head(file: java.io.File): ByteArray? = try {
        ByteArray(20).also { java.io.DataInputStream(file.inputStream()).use { input -> input.readFully(it) } }
    } catch (_: java.io.IOException) { null }

    /** The state's size once out of its compression, from the file's head. */
    fun fullSize(file: java.io.File): Long {
        val head = head(file)?.takeIf(::isRzip) ?: return file.length()
        return (0..7).fold(0L) { v, i -> v or ((head[12 + i].toLong() and 255L) shl (8 * i)) }
    }

    /** As RetroArch keeps it: a file the engine already compressed goes as
     *  it is, once read back whole; one from before 3.5.0 is compressed. */
    fun forRetroArch(stored: ByteArray): ByteArray =
        if (isRzip(stored) && stored[6] == 1.toByte()) stored else encode(decode(stored))

    /** The chunks are independent: they are compressed and decompressed on
     *  several cores at once (beta18: a 33 MB PICO-8 state took 2.2 s to
     *  send to RetroArch and 0.75 s to read back on one). Same bytes as
     *  one after another. */
    private val pool: java.util.concurrent.ExecutorService by lazy {
        val threads = Runtime.getRuntime().availableProcessors().coerceIn(2, 4)
        java.util.concurrent.Executors.newFixedThreadPool(threads) { task ->
            Thread(task, "slot-rzip").apply { isDaemon = true }
        }
    }

    private fun <T> inParallel(count: Int, work: (Int) -> T): List<T> {
        if (count <= 1) return List(count, work)
        return pool.invokeAll((0 until count).map { i -> java.util.concurrent.Callable { work(i) } })
            .map { future ->
                try { future.get() } catch (e: java.util.concurrent.ExecutionException) { throw e.cause ?: e }
            }
    }

    private fun deflateChunk(data: ByteArray, offset: Int, len: Int, level: Int, chunkSize: Int): ByteArray {
        val deflater = Deflater(level, false)
        val compressed = ByteArrayOutputStream(len / 2 + 64)
        try {
            deflater.setInput(data, offset, len)
            deflater.finish()
            val buffer = ByteArray(65536)
            while (!deflater.finished()) {
                val n = deflater.deflate(buffer)
                check(n > 0) { "RetroArch compression stalled" }
                compressed.write(buffer, 0, n)
                check(compressed.size() <= 2 * chunkSize) {
                    "Oversized compressed RetroArch chunk"
                }
            }
        } finally {
            deflater.end()
        }
        val chunk = compressed.toByteArray()
        require(chunk.isNotEmpty())
        return chunk
    }

    /** RetroArch #RZIPv1# zlib writer: 128 KiB independent chunks.
     *  Preserve the format of the existing KONKR .state.auto files.
     */
    fun encode(data: ByteArray): ByteArray {
        require(data.isNotEmpty() && data.size <= LIMIT) {
            "RetroArch state outside supported size limit"
        }
        val chunkSize = 131_072
        // Every state at zlib's fastest level (3.2 perf): the same format,
        // RetroArch reads any level, a fraction of the time to write.
        val level = 1
        val chunks = inParallel((data.size + chunkSize - 1) / chunkSize) { i ->
            val offset = i * chunkSize
            deflateChunk(data, offset, minOf(chunkSize, data.size - offset), level, chunkSize)
        }
        val out = ByteArrayOutputStream(chunks.sumOf { it.size + 4 } + 20)
        out.write(byteArrayOf(35,82,90,73,80,118,1,35)) // #RZIPv1#
        fun write32(value: Long) {
            require(value in 0..0xffff_ffffL)
            for (i in 0..3) out.write(((value ushr (i * 8)) and 255).toInt())
        }
        write32(chunkSize.toLong())
        write32(data.size.toLong())
        write32(0)
        for (chunk in chunks) {
            write32(chunk.size.toLong())
            out.write(chunk)
        }
        val result = out.toByteArray()
        check(decode(result).contentEquals(data)) {
            "Compressed RetroArch state failed its round trip"
        }
        return result
    }

    /** Refuse overwriting unknown, legacy raw or corrupt external states.
     * A valid header alone is insufficient: require a complete MEM and END
     * block before replacing a RetroArch state.
     */
    fun requireSupportedContainer(data: ByteArray) {
        val decoded = decode(data)
        require(decoded.size >= 24 && decoded.copyOfRange(0, 8)
            .contentEquals(byteArrayOf(82,65,83,84,65,84,69,1))) {
            "Existing RetroArch state format is unsupported; preserved"
        }
        fun size32(pos: Int): Long =
            (0..3).fold(0L) { v, i ->
                v or ((decoded[pos + i].toLong() and 255L) shl (8 * i))
            }
        var offset = 8
        var memoryFound = false
        while (offset + 8 <= decoded.size) {
            val tag = decoded.copyOfRange(offset, offset + 4)
                .toString(Charsets.US_ASCII)
            val payloadSize = size32(offset + 4)
            val end = offset.toLong() + 8L + payloadSize
            require(end <= decoded.size.toLong()) {
                "Truncated RetroArch container; preserved"
            }
            when (tag) {
                "MEM " -> {
                    require(!memoryFound && payloadSize in 1..(64L * 1024 * 1024)) {
                        "Invalid RetroArch memory block; preserved"
                    }
                    memoryFound = true
                }
                "END " -> {
                    require(memoryFound && payloadSize == 0L && end == decoded.size.toLong()) {
                        "Incomplete RetroArch container; preserved"
                    }
                    return
                }
            }
            offset = ((end + 7) and -8L).toInt()
        }
        error("Missing RetroArch END block; preserved")
    }

    fun decode(data: ByteArray): ByteArray {
        if (!isRzip(data)) return data
        val version=data[6].toInt() and 255
        require(version==1 || version==2) {
            "Unknown RetroArch RZIP version"
        }
        fun readLE32(offset:Int):Long =
            (0..3).fold(0L){total,k->total or ((data[offset+k].toLong() and 255L) shl (8*k))}
        val block=readLE32(8)
        val total=readLE32(12) or (readLE32(16) shl 32)
        require(block in 1..(64L*1024*1024)) {"Invalid RZIP block size"}
        require(total in 1..LIMIT.toLong()) {"Invalid RZIP uncompressed size"}
        // Every chunk's place first (the headers alone), then all of them
        // at once, each into its own part of the output.
        val starts=ArrayList<Int>()
        val sizes=ArrayList<Int>()
        var offset=20
        var produced=0L
        while(produced<total) {
            require(offset+4<=data.size) {"Truncated RetroArch RZIP chunk"}
            val compressed=readLE32(offset)
            offset+=4
            require(compressed in 1..(block*2) && offset+compressed<=data.size) {
                "Invalid RetroArch RZIP compressed chunk size"
            }
            starts.add(offset)
            sizes.add(compressed.toInt())
            offset+=compressed.toInt()
            produced+=minOf(block,total-produced)
        }
        require(offset==data.size) {"Unexpected trailing RZIP data"}
        val output=ByteArray(total.toInt())
        inParallel(starts.size) { i ->
            val at=(i.toLong()*block).toInt()
            val expected=minOf(block,total-at).toInt()
            if (version==2) {
                decodeZstdChunk(data,starts[i],sizes[i],expected).copyInto(output,at)
            } else {
                val inflater=Inflater(false)  // independent zlib stream per chunk
                try {
                    inflater.setInput(data,starts[i],sizes[i])
                    var written=0
                    while(written<expected && !inflater.finished()) {
                        val n=inflater.inflate(output,at+written,expected-written)
                        if(n==0) {
                            require(!inflater.needsDictionary() && !inflater.needsInput()) {
                                "Malformed RZIP zlib chunk"
                            }
                            error("RetroArch inflater made no progress")
                        }
                        written+=n
                    }
                    require(written==expected && inflater.finished() && inflater.remaining==0) {
                        "Incomplete or oversized RetroArch RZIP chunk"
                    }
                } finally {
                    inflater.end()
                }
            }
        }
        return output
    }

    private fun decodeZstdChunk(data: ByteArray, offset: Int, size: Int, expected: Int): ByteArray {
        // Allocate only the already-bounded RZIP size, never a size advertised
        // inside an untrusted zstd frame. Each RZIP chunk is independent.
        val output = ByteArray(expected)
        val written = try {
            Zstd.decompressByteArray(output, 0, expected, data, offset, size)
        } catch (error: ZstdException) {
            throw IllegalArgumentException("Malformed RetroArch RZIP zstd chunk", error)
        } catch (error: LinkageError) {
            // Keep the existing import/export fallback if a device cannot
            // load the decoder; an unavailable codec must not crash a save.
            throw IllegalStateException("RetroArch zstd decoder unavailable; state preserved", error)
        }
        require(written == expected.toLong()) {
            "Incomplete or oversized RetroArch RZIP zstd chunk"
        }
        return output
    }
}
