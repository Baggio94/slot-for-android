package fyi.slot.konkr

import android.content.Context
import java.util.Locale
import org.json.JSONObject

/** The arcade sets FinalBurn Neo plays (assets/arcade-sets.tsv, from its
 *  arcade dat: tools/arcade-sets/make_sets.py). A ZIP named after one in an
 *  arcade folder is an Arcade cart; the Neo Geo's keep their own shelf and
 *  list (NeoGeoSets). */
internal object ArcadeSets {
    /** [needs]: the set whose files this one also reads, its parent or its
     *  board's BIOS. [driver]: its driver in the core, "capcom/d_cps2".
     *  [sounds]: the ZIP of recorded sounds it plays, or "". [own]: how many
     *  files a version has of its own, 0 when it shares none. */
    internal class Entry(val needs: String, val clone: Boolean, val bios: Boolean,
                         val driver: String, val vertical: Boolean, val title: String, val sounds: String,
                         val own: Int = 0)

    @Volatile private var sets: Map<String, Entry>? = null

    internal fun parse(lines: Sequence<String>): Map<String, Entry> {
        val out = HashMap<String, Entry>(12000)
        for (line in lines) {
            val parts = line.split('\t')
            if (parts.size !in 6..8 || parts[0].isBlank() || parts[5].isBlank()) continue
            out[parts[0]] = Entry(parts[1], parts[2] == "clone", parts[2] == "bios",
                parts[3], parts[4] == "v", parts[5], parts.getOrElse(6) { "" },
                parts.getOrNull(7)?.toIntOrNull() ?: 0)
        }
        return out
    }

    fun all(context: Context): Map<String, Entry> = sets ?: synchronized(this) {
        sets ?: try {
            context.assets.open("arcade-sets.tsv").bufferedReader().useLines { parse(it) }
        } catch (_: Exception) { emptyMap() }.also { sets = it }
    }

    /** The set a file names: the core knows a set by its ZIP's name alone. */
    fun setOf(filename: String): String =
        filename.substringAfterLast('/').substringBeforeLast('.').trim().lowercase(Locale.ROOT)

    /** Whether a file is an arcade game: a known set's ZIP, not a BIOS. */
    internal fun isGame(sets: Map<String, Entry>, filename: String): Boolean =
        filename.substringAfterLast('.', "").equals("zip", ignoreCase = true) &&
            sets[setOf(filename)]?.bios == false

    /** The other ZIPs a set reads, the nearest first: its parent, then the
     *  parent's or its own board's BIOS. */
    internal fun companions(sets: Map<String, Entry>, set: String): List<String> {
        val out = ArrayList<String>(2)
        var at = sets[set]?.needs.orEmpty()
        while (at.isNotEmpty() && at != set && at !in out) {
            out += at
            at = sets[at]?.needs.orEmpty()
        }
        return out
    }

    /** The boards' own BIOS sets, read from the BIOS folder or beside the
     *  games: never a cart on the shelf. */
    internal val BIOS_SETS = listOf("pgm", "skns", "decocass", "isgsm", "systemy2", "bubsys", "atarisy1",
        "midssio", "nmk004", "ym2608", "cchip", "namcoc69", "namcoc70", "namcoc75", "model1io", "model1io2")

    private val LETTERS = Regex("[^a-z0-9]")
    private val FOLDER_STARTS = listOf("arcade", "mame", "hbmame", "fbneo", "fbn", "fba", "finalburn",
        "cps", "pgm", "varcade", "cave3rd", "consolearcade")
    private val FBNEO_STARTS = listOf("fbneo", "fbn", "fba", "finalburn", "cps")

    /** Whether a folder holds arcade games, by the names ES-DE, Batocera,
     *  RetroPie and the others give it: "arcade", "mame2003-plus",
     *  "FBNeo", "Arcade (FBN)", "cps2"... */
    internal fun isFolder(name: String): Boolean {
        val plain = name.lowercase(Locale.ROOT).replace(LETTERS, "")
        return FOLDER_STARTS.any { plain.startsWith(it) }
    }

    /** Whether a folder or RomM library holds FinalBurn Neo's arcade sets,
     *  its own or the CPS boards'. */
    internal fun isFbNeoFolder(name: String): Boolean {
        val plain = name.lowercase(Locale.ROOT).replace(LETTERS, "")
        return FBNEO_STARTS.any { plain.startsWith(it) }
    }

    /** Which of two folders keeps a game both hold: the one named after the
     *  core that plays it first, MAME's (another version's files) last. */
    internal fun folderRank(name: String): Int {
        val plain = name.lowercase(Locale.ROOT).replace(LETTERS, "")
        return when {
            plain.startsWith("fbneo") || plain.startsWith("fbn") || plain.startsWith("finalburn") -> 0
            plain.startsWith("arcade") -> 1
            plain.startsWith("mame") || plain.startsWith("hbmame") -> 4
            isFolder(plain) -> 2
            else -> 3
        }
    }

    /** What MAME and FinalBurn Neo keep beside the games, in ZIPs named
     *  after them: never games. */
    internal val SIDE_FOLDERS = setOf("samples", "snap", "snaps", "titles", "flyers", "marquees", "cabinets",
        "cpanel", "icons", "cheat", "cheats", "hiscore", "hi", "ips", "patched", "romdata", "cfg", "nvram", "diff", "chd")

    /** A ZIP a scan met: its set, address, folder and that folder's rank. */
    internal class Zip(val set: String, val uri: String, val folder: String, val rank: Int)

    /** What a game's copies share: an arcade set, a Neo Geo set's ZIP. Null
     *  for any other game, and for a .neo, another file than its set's ZIP. */
    private fun copyKey(game: JSONObject): String? {
        val file = game.optString("filename")
        return when (game.optString("platform")) {
            Systems.ARCADE -> setOf(file)
            Systems.NEOGEO -> if (file.endsWith(".zip", ignoreCase = true)) "neogeo/" + setOf(file) else null
            else -> null
        }
    }

    /** One cart per game: of two copies of a set, the one in the better
     *  folder (folderRank), else the one found first. */
    internal fun oncePerSet(games: List<JSONObject>, rankOf: (String) -> Int): List<JSONObject> {
        val best = HashMap<String, JSONObject>()
        for (game in games) {
            val set = copyKey(game) ?: continue
            val held = best[set]
            if (held == null || rankOf(game.optString("uri")) < rankOf(held.optString("uri"))) best[set] = game
        }
        return games.filter { game -> copyKey(game).let { it == null || best[it] === game } }
    }

    /** Where the other ZIPs `set` reads are, a line each ("sf2=content://…",
     *  nothing after the = when no scan met it): the one in the game's own
     *  folder first, sets of one version going together. */
    internal fun parts(sets: Map<String, Entry>, set: String, folder: String,
                       zips: Map<String, List<Zip>>): String = parts(companions(sets, set), folder, zips)

    /** The same for the sets named (a Neo Geo version's original). */
    internal fun parts(needs: List<String>, folder: String, zips: Map<String, List<Zip>>): String =
        needs.joinToString("\n") { name ->
            val found = zips[name].orEmpty()
            val zip = found.firstOrNull { it.folder == folder } ?: found.minByOrNull { it.rank }
            "$name=${zip?.uri.orEmpty()}"
        }

    /** parts, read back: the set's name and its address or "". */
    internal fun partsOf(text: String): List<Pair<String, String>> =
        text.lines().filter { '=' in it }.map { it.substringBefore('=') to it.substringAfter('=') }

    private val NOTES = Regex("""\s*\([^)]*\)|\s*\[[^\]]*\]""")

    /** The shelf name: the dat's first title. A clone keeps its brackets
     *  ("Final Fight (Japan)"), what tells it from the others. */
    internal fun shelfTitle(entry: Entry): String {
        val first = entry.title.substringBefore(" / ").trim()
        val plain = if (entry.clone) first else first.replace(NOTES, "").trim()
        return plain.ifEmpty { first }.take(200)
    }
}
