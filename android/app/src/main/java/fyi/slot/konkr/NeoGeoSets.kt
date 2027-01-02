package fyi.slot.konkr

import android.content.Context
import java.util.Locale

/** The Neo Geo sets FinalBurn Neo plays (assets/neogeo-sets.tsv, from its
 *  Neo Geo dat: tools/neogeo-sets/make_sets.py): a ZIP named after one in
 *  an arcade folder (arcade, fbneo, fba, mame) is a Neo Geo cart, and its
 *  shelf name is the dat's title (Siham 2026-11-28). */
internal object NeoGeoSets {
    /** [own]: how many files a version has of its own, 0 when it shares none. */
    internal class Entry(val parent: String, val title: String, val own: Int = 0)

    @Volatile private var sets: Map<String, Entry>? = null

    internal fun parse(lines: Sequence<String>): Map<String, Entry> {
        val out = HashMap<String, Entry>(1024)
        for (line in lines) {
            val parts = line.split('\t')
            if (parts.size !in 3..4 || parts[0].isBlank() || parts[2].isBlank()) continue
            out[parts[0].trim().lowercase(Locale.ROOT)] = Entry(parts[1].trim().lowercase(Locale.ROOT), parts[2].trim(),
                parts.getOrNull(3)?.trim()?.toIntOrNull() ?: 0)
        }
        return out
    }

    private fun all(context: Context): Map<String, Entry> = sets ?: synchronized(this) {
        sets ?: try {
            context.assets.open("neogeo-sets.tsv").bufferedReader().useLines { parse(it) }
        } catch (_: Exception) { emptyMap() }.also { sets = it }
    }

    private val TRAILING_SET = Regex("""\(([a-z0-9_]+)\)\s*$""")

    /** The set a file names: its name without the extension, lower case;
     *  or, when that is no set, the known set it ends with in brackets:
     *  "Stakes Winner 2 (stakwin2).neo" (Siham 2026-11-28). */
    internal fun setIn(sets: Map<String, Entry>, filename: String): String {
        val stem = filename.substringAfterLast('/').substringBeforeLast('.').trim().lowercase(Locale.ROOT)
        if (stem in sets) return stem
        val named = TRAILING_SET.find(stem) ?: return stem
        val set = named.groupValues[1]
        if (set in sets) return set
        // A set name the dat doesn't know ("Tecmo World Soccer '96
        // (tws96).neo"): the game whose title the name before it has.
        // A Neo Geo CD conversion ("Last Hope CD (lasthpcd).neo") wears
        // the cartridge game's label.
        val title = stem.substring(0, named.range.first).trim()
        return byTitle(sets, title) ?: byTitle(sets, title.removeSuffix(" cd")) ?: stem
    }

    private val BRACKETS = Regex("""\([^)]*\)|\[[^\]]*\]""")

    /** A title to compare: its first name, no brackets, ", The" first,
     *  letters and digits only. */
    internal fun titleKey(title: String): String {
        var t = title.substringBefore(" / ").replace(BRACKETS, " ").trim().lowercase(Locale.ROOT)
        if (t.endsWith(", the")) t = "the " + t.removeSuffix(", the")
        return t.filter { it.isLetterOrDigit() }
    }

    /** The set whose dat title is `title`, a parent before its clones. */
    internal fun byTitle(sets: Map<String, Entry>, title: String): String? {
        val key = titleKey(title)
        if (key.length < 3) return null
        val found = sets.filter { titleKey(it.value.title) == key }
        return found.entries.sortedWith(compareBy({ it.value.parent.isNotBlank() }, { it.key }))
            .firstOrNull()?.key
    }

    /** The sets made from `set` (its clones), parents' labels' last resort. */
    fun clonesOf(context: Context, set: String): List<String> =
        all(context).filter { it.value.parent == set }.keys.sorted()

    /** The set whose label a file wears: its own, else the game its name is
     *  the title of ("Metal Slug (USA).neo"). */
    internal fun labelSet(sets: Map<String, Entry>, filename: String): String {
        val set = setIn(sets, filename)
        if (set in sets) return set
        val title = filename.substringAfterLast('/').substringBeforeLast('.')
        // Said without its subtitle, when a single game has that name.
        return byTitle(sets, title) ?: titleKey(title).takeIf { it.length >= 3 }?.let { key ->
            sets.entries.filter { it.value.parent.isBlank() && titleKey(it.value.title.substringBefore(" - ")) == key }
                .singleOrNull()?.key
        } ?: set
    }

    fun labelSet(context: Context, filename: String): String = labelSet(all(context), filename)

    fun setOf(context: Context, filename: String): String = setIn(all(context), filename)

    fun isSet(context: Context, filename: String): Boolean = setOf(context, filename) in all(context)

    /** The set's parent in the dat (a clone's original), or null. */
    fun parentOf(context: Context, set: String): String? =
        all(context)[set]?.parent?.takeIf { it.isNotBlank() && it != set }

    /** The other ZIP a version's own reads, its original's: only a set's ZIP
     *  has one (a .neo holds its whole game). */
    internal fun needs(sets: Map<String, Entry>, filename: String): List<String> {
        if (!filename.endsWith(".zip", ignoreCase = true)) return emptyList()
        val set = ArcadeSets.setOf(filename)
        return listOfNotNull(sets[set]?.parent?.takeIf { it.isNotBlank() && it != set })
    }

    fun needs(context: Context, filename: String): List<String> = needs(all(context), filename)

    fun ownFiles(context: Context, filename: String): Int = all(context)[ArcadeSets.setOf(filename)]?.own ?: 0

    /** The shelf name of a Neo Geo set's file, or "" when the dat has none. */
    fun title(context: Context, filename: String): String =
        all(context)[setOf(context, filename)]?.title?.let(::shelfTitle).orEmpty()

    /** "Samurai Shodown / Samurai Spirits (NGM-045)": its first name. */
    internal fun shelfTitle(title: String): String =
        title.substringBefore(" / ").trim().take(200)
}
