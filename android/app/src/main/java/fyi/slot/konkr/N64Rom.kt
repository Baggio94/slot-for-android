package fyi.slot.konkr

import java.io.InputStream
import java.io.PushbackInputStream
import java.util.Locale

/**
 * Nintendo 64 dumps come in three byte orders: big-endian .z64 (the
 * console's own, No-Intro's), byte-swapped .v64 and little-endian .n64.
 * The first byte tells which. The art set and the cheats know a game by
 * the checksum of its .z64 form.
 */
internal object N64Rom {
    /** 2 for a .v64 (16-bit words swapped), 4 for a .n64 (32-bit words
     *  reversed), 0 for a .z64 or anything else. */
    fun swap(first: Byte): Int = when (first.toInt() and 0xff) {
        0x37 -> 2
        0x40 -> 4
        else -> 0
    }

    /** The bytes in the console's own order, word by word. */
    fun bigEndian(bytes: ByteArray): ByteArray {
        val size = swap(bytes.firstOrNull() ?: return bytes)
        if (size == 0) return bytes
        val out = bytes.copyOf()
        var i = 0
        while (i + size <= out.size) {
            for (k in 0 until size) out[i + k] = bytes[i + size - 1 - k]
            i += size
        }
        return out
    }

    /** A dump read in the console's own order, however it was saved. */
    fun bigEndian(input: InputStream): InputStream {
        val stream = PushbackInputStream(input, 1)
        val first = stream.read()
        if (first < 0) return stream
        stream.unread(first)
        val size = swap(first.toByte())
        return if (size == 0) stream else Swapped(stream, size)
    }

    /** Reverses every word of [size] bytes as it reads. */
    private class Swapped(private val input: InputStream, private val size: Int) : InputStream() {
        // A multiple of 4: words never straddle two fills.
        private val buffer = ByteArray(64 * 1024)
        private var have = 0
        private var next = 0

        private fun fill(): Boolean {
            var got = 0
            while (got < buffer.size) {
                val n = input.read(buffer, got, buffer.size - got)
                if (n < 0) break
                got += n
            }
            var i = 0
            while (i + size <= got) {
                buffer.reverse(i, i + size)
                i += size
            }
            have = got
            next = 0
            return got > 0
        }

        override fun read(): Int {
            if (next >= have && !fill()) return -1
            return buffer[next++].toInt() and 0xff
        }

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            if (len == 0) return 0
            if (next >= have && !fill()) return -1
            val n = minOf(len, have - next)
            System.arraycopy(buffer, next, b, off, n)
            next += n
            return n
        }

        override fun close() = input.close()
    }

    /** The games whose cartridge keeps its save in battery-backed SRAM (the
     *  others save to EEPROM, FlashRAM or a Controller Pak), by their
     *  header's first checksum (Mupen64Plus' game database). */
    private val SRAM = setOf(
        "0375CF67", "045C08C4", "09465AC3", "0ADAECA7", "0C5057AD", "0DE2CE36", "12737DA5", "1649D810",
        "1B5AAD82", "1D4136F3", "1FBAF161", "2153143F", "21FFFD0A", "2F493DD0", "457B9CD9", "485256FF",
        "4D3E622E", "551C7F43", "58FD3F25", "62E957D0", "664BA3D4", "665E8259", "67D20729", "68E8A875",
        "693BA2AE", "734F816B", "776646F6", "7EAE2488", "8066D58A", "80C1C05C", "90A59003", "916B8B5B",
        "917D18F6", "93053075", "93945F48", "98DF9DFC", "9B500E8E", "9D2B9C7F", "A1BFF9C9", "AA18B1A5",
        "B044B569", "B2055FBD", "B2C6D27F", "B30ED978", "B9CDC5C3", "C1D702BD", "C71353BE", "C7C3086D",
        "CA1BB86F", "CD094235", "CDB998BE", "D43DA81F", "D48944D1", "DD26FDA1", "DD318CE2", "DEE596AB",
        "E61CFF0A", "E6419BC5", "EC7011B7", "F034001A", "F3DD35BA", "F43B45BA", "F611F4BA", "F774EAEE",
        "F7F52DB8", "F8B1C7C7", "FB816989", "FB816D35", "FD0E716E", "FDFC3328",
        // Not in that database: Doubutsu no Mori and Dezaemon 3D.
    )

    /** What the shelf draws from an N64 header (its first 0x40 bytes in
     *  any order): the internal title, the region from the country code
     *  and whether the cart had a battery. The file name's region wins. */
    fun header(raw: ByteArray, nameRegion: String, filename: String): Systems.HomeHeader {
        if (raw.size < 0x40) return Systems.HomeHeader("", nameRegion, false)
        val h = bigEndian(raw.copyOf(0x40))
        if ((h[0].toInt() and 0xff) != 0x80) return Systems.HomeHeader("", nameRegion, false)
        val title = String(h, 0x20, 20, Charsets.ISO_8859_1).trim { it <= ' ' }
        val region = when (h[0x3e].toInt().toChar()) {
            'J' -> "J"
            'E', 'N' -> "U"
            'P', 'D', 'F', 'I', 'S', 'U', 'X', 'Y', 'H', 'W' -> "E"
            else -> ""
        }
        val crc1 = (0 until 4).fold(0L) { v, i -> (v shl 8) or (h[0x10 + i].toLong() and 0xff) }
        val key = java.lang.Long.toHexString(crc1).uppercase(Locale.ROOT).padStart(8, '0')
        val name = filename.substringAfterLast('/').lowercase(Locale.ROOT)
        val battery = key in SRAM || name.startsWith("doubutsu no mori") || name.startsWith("dezaemon 3d")
        return Systems.HomeHeader(title, nameRegion.ifEmpty { region }, battery)
    }
}
