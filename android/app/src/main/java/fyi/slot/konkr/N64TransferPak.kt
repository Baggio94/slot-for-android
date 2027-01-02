package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.text.Normalizer
import java.util.Locale

/**
 * The N64's Transfer Pak (3.6.0): the N64 games that read a Game Boy cart
 * get the compatible Game Boy game whose save was played last, with no
 * menu: Pokémon Stadium 1 and 2 take the player's Pokémon game, Mario Golf,
 * Mario Tennis and Perfect Dark their Game Boy Color versions. The cart and
 * its save go beside the N64 ROM under the core's own names (<rom>.gb,
 * <rom>.sav, as in RetroArch) with <rom>.tpak saying whose save it is; the
 * native side plugs the pak and gives the save back when the game closes
 * (game/transfer_pak.rs).
 */
internal object N64TransferPak {
    internal enum class Kind { POKEMON_1, POKEMON_1_2, MARIO_GOLF, MARIO_TENNIS, PERFECT_DARK }

    /** The N64 games by their header's game id (0x3B..0x3D). */
    private val GAMES = mapOf(
        "CPS" to Kind.POKEMON_1,     // Pokémon Stadium (Japan, 1998)
        "CP2" to Kind.POKEMON_1,     // Pokémon Stadium 2 (Japan): the world's Stadium
        "NPO" to Kind.POKEMON_1,     // Pokémon Stadium
        "NP3" to Kind.POKEMON_1_2,   // Pokémon Stadium 2, Stadium Kin Gin
        "NMF" to Kind.MARIO_GOLF,
        "NM8" to Kind.MARIO_TENNIS,
        "NPD" to Kind.PERFECT_DARK,
    )

    /** The Game Boy carts' header titles (their first 11 letters, as the
     *  library keeps them): Red, Blue, Yellow (Pikachu), Green. */
    private val POKEMON_1 = listOf("POKEMON RED", "POKEMON BLU", "POKEMON YEL", "POKEMON GRE")
    /** Gold, Silver, Crystal. */
    private val POKEMON_2 = listOf("POKEMON_GLD", "POKEMON_SLV", "PM_CRYSTAL")

    /** The game folders whose save a Game Boy game keeps in slot. */
    private val SAVE_FOLDERS = listOf("Gambatte", "mGBA")

    fun kindOf(header: ByteArray): Kind? {
        val bytes = N64Rom.bigEndian(header)
        if (bytes.size < 0x3E) return null
        val id = String(bytes, 0x3B, 3, Charsets.US_ASCII)
        return GAMES[id]
    }

    private fun plain(text: String): String =
        Normalizer.normalize(text, Normalizer.Form.NFD).replace(Regex("\\p{M}"), "")
            .lowercase(Locale.ROOT)

    /** Does the Game Boy cart [gbTitle] / [name] go in [kind]'s pak? */
    fun fits(kind: Kind, platform: String, gbTitle: String, name: String): Boolean {
        if (platform != "GB" && platform != "GBC") return false
        val title = gbTitle.trim().uppercase(Locale.ROOT)
        val gen1 = POKEMON_1.any { title.startsWith(it) }
        val gen2 = POKEMON_2.any { title.startsWith(it) }
        val words = plain(name)
        return when (kind) {
            Kind.POKEMON_1 -> gen1
            Kind.POKEMON_1_2 -> gen1 || gen2
            Kind.MARIO_GOLF -> platform == "GBC" && "mario golf" in words
            Kind.MARIO_TENNIS -> platform == "GBC" && "mario tennis" in words
            Kind.PERFECT_DARK -> platform == "GBC" && "perfect dark" in words
        }
    }

    /** The cart's RAM, from its header: what the Transfer Pak reads. */
    fun ramSize(rom: ByteArray): Int {
        if (rom.size < 0x150) return 0
        val type = rom[0x147].toInt() and 0xff
        if (type == 0x05 || type == 0x06) return 512 // MBC2's own RAM
        return when (rom[0x149].toInt() and 0xff) {
            1 -> 2 * 1024
            2 -> 8 * 1024
            3 -> 32 * 1024
            4 -> 128 * 1024
            5 -> 64 * 1024
            else -> 0
        }
    }

    /** Has the player never saved in this Game Boy game? Its RAM is then all
     *  0xFF or all 0 (a clock kept after it, 48 bytes or fewer, aside). */
    fun neverSaved(save: ByteArray): Boolean {
        val ram = save.size - save.size % 512
        if (ram == 0) return true
        val first = save[0]
        return (first == 0xff.toByte() || first == 0.toByte()) && (1 until ram).all { save[it] == first }
    }

    /**
     * Has the player surely saved in this Game Boy game? The Pokémon games
     * draw their pictures in the save's RAM, so it is never blank once the
     * game ran: one only started and left took the place of the player's
     * own (3.5.0). They sign a save: the first generation with a checksum
     * of it (its end is further in the Japanese games), the second with 99
     * before it. The others leave their RAM alone until a save.
     */
    fun surelySaved(gbTitle: String, save: ByteArray): Boolean {
        val title = gbTitle.trim().uppercase(Locale.ROOT)
        fun byte(at: Int) = save[at].toInt() and 0xff
        return when {
            neverSaved(save) -> false
            POKEMON_1.any { title.startsWith(it) } -> save.size >= 32 * 1024 && listOf(0x3523, 0x3594).any { end ->
                (0x2598 until end).sumOf { byte(it) }.inv() and 0xff == byte(end)
            }
            POKEMON_2.any { title.startsWith(it) } -> save.size >= 32 * 1024 && byte(0x2008) == 99
            else -> true
        }
    }

    /** A game's save as the pak's choice: one surely the player's first,
     *  then the one played last. */
    internal class Choice(val saved: Boolean, val playedAt: Long) : Comparable<Choice> {
        override fun compareTo(other: Choice): Int = compareValuesBy(this, other, { it.saved }, { it.playedAt })
    }

    private fun side(rom: File, ext: String) = File(rom.path + "." + ext)

    /** Whether [rom] starts with a Game Boy cart in its Transfer Pak. */
    fun plugged(rom: File): Boolean = side(rom, "tpak").isFile

    /**
     * Puts the cart for the N64 ROM [rom] beside it, when the game takes one
     * and the player has one with a save. A pak still plugged (the game
     * didn't close) stays as it is: its save goes back first, natively.
     */
    fun plug(context: Context, rom: File) {
        if (side(rom, "tpak").isFile) {
            SlotLog.i(MainActivity.TAG, "Transfer Pak: still plugged")
            return
        }
        for (ext in listOf("gb", "sav")) side(rom, ext).delete()
        val kind = try {
            rom.inputStream().use { input ->
                val header = ByteArray(0x40)
                var got = 0
                while (got < header.size) {
                    val n = input.read(header, got, header.size - got)
                    if (n < 0) break
                    got += n
                }
                kindOf(header)
            }
        } catch (_: java.io.IOException) { null } ?: return
        val games = try {
            val cache = File(context.filesDir, "rom-library-cache-v1.json")
            JSONObject(cache.readText(Charsets.UTF_8)).optJSONArray("games")
        } catch (_: Exception) { null } ?: return
        // The compatible cart whose save was played last.
        var best: Pair<JSONObject, File>? = null
        var bestChoice: Choice? = null
        for (i in 0 until games.length()) {
            val game = games.optJSONObject(i) ?: continue
            val filename = game.optString("filename")
            if (!fits(kind, game.optString("platform"), game.optString("gb_title"),
                    game.optString("title").ifBlank { filename })) continue
            val stem = Systems.titleOf(filename)
            for (folder in SAVE_FOLDERS) {
                val save = File(context.filesDir, "Saves/$folder/$stem.srm")
                if (!save.isFile || save.length() == 0L) continue
                RetroArchStorage.unpackOwn(save)?.let { SlotLog.i(MainActivity.TAG, it) }
                val ram = save.readBytes()
                if (neverSaved(ram)) continue
                val choice = Choice(surelySaved(game.optString("gb_title"), ram), save.lastModified())
                if (bestChoice == null || choice > bestChoice) {
                    best = game to save
                    bestChoice = choice
                }
            }
        }
        val (game, save) = best ?: return
        try {
            val cart = side(rom, "gb")
            val temp = File(cart.path + ".tmp")
            context.contentResolver.openInputStream(Uri.parse(game.optString("uri")))?.use { source ->
                RomSource.useRom(source, game.optString("filename")) { input, _ ->
                    temp.outputStream().use { input.copyTo(it) }
                }
            } ?: return
            val head = ByteArray(0x150)
            temp.inputStream().use { input ->
                var got = 0
                while (got < head.size) {
                    val n = input.read(head, got, head.size - got)
                    if (n < 0) break
                    got += n
                }
            }
            val size = ramSize(head)
            if (size == 0 || !temp.renameTo(cart)) {
                temp.delete()
                return
            }
            val ram = save.readBytes().copyOf(size)
            side(rom, "sav").writeBytes(ram)
            val print = MessageDigest.getInstance("SHA-256").digest(ram)
                .joinToString("") { "%02x".format(it.toInt() and 0xff) }
            // Last: the native side plugs the pak only with this mark.
            side(rom, "tpak").writeText("${save.absolutePath}\n$print\n${GameKeys.digest(game.optString("uri"))}\n")
            SlotLog.i(MainActivity.TAG, "Transfer Pak: ${save.parentFile?.name}/${save.name}")
        } catch (error: Exception) {
            SlotLog.w(MainActivity.TAG, "Transfer Pak not plugged", error)
            for (ext in listOf("gb", "gb.tmp", "sav")) side(rom, ext).delete()
        }
    }
}
