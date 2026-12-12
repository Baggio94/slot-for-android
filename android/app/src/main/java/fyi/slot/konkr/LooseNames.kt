package fyi.slot.konkr

import java.text.Normalizer
import java.util.Locale

/**
 * A permissive second look at a cart's name, when the art set's names don't
 * match it as written (Siham 2026-12-07: find every label we possibly can).
 * A name is reduced to a key without articles, spaces, hyphens or
 * apostrophes, "&" read as "and", Roman numerals as digits:
 * "The Addams Family - Pugsley's Scavenger Hunt", "Addams Family-pugsley's
 * scavenger hunt" and "Addams Family, The - Pugsley's Scavenger Hunt" share
 * one key, as do "Spiderman" and "Spider-Man", "Arkanoid 2" and "Arkanoid II".
 *
 * A name then answers a game in turn: by its key; by the key of a set of
 * names that's the cart's with a game's console prefix or subtitle ("Aleste"
 * for "GG Aleste", "Inspector Gadget Advance" for "Inspector Gadget -
 * Advance Mission"), the closest such names only. Each step answers only
 * when every name it finds is one game; several games answer nothing.
 */
internal object LooseNames {
    /** Articles dropped at either end of a title or of one of its parts. */
    private val ARTICLES = setOf("the", "a", "an", "les", "le", "la", "l", "die", "der", "das",
        "el", "los", "las", "il", "lo")
    private val ROMAN = mapOf("ii" to "2", "iii" to "3", "iv" to "4", "v" to "5", "vi" to "6",
        "vii" to "7", "viii" to "8", "ix" to "9")
    private val mark = Regex("\\p{M}+")
    private val parts = Regex("""[,:;]|\s-\s|\s-|-\s|\s~\s""")
    private val words = Regex("[^a-z0-9]+")
    /** The shortest key the prefix/subtitle step may answer for. */
    private const val MIN_PARTIAL = 5

    /** The title before its tags, reduced to its key. */
    fun key(name: String): String = words(name).joinToString("")

    private fun words(name: String): List<String> {
        val cut = listOf(name.indexOf('('), name.indexOf('[')).filter { it > 0 }.minOrNull()
        val base = (if (cut != null) name.substring(0, cut) else name)
            .replace("&", " and ").replace("'", "").replace("’", "")
        val flat = Normalizer.normalize(base, Normalizer.Form.NFKD)
            .lowercase(Locale.ROOT).replace(mark, "")
        val out = ArrayList<String>()
        for (part in flat.split(parts)) {
            var w = part.split(words).filter { it.isNotEmpty() }
            // ", The" / ", A" after the title: the part is only an article.
            if (w.size == 1 && w[0] in ARTICLES) continue
            if (w.size > 1 && w.first() in ARTICLES) w = w.drop(1)
            if (w.size > 1 && w.last() in ARTICLES) w = w.dropLast(1)
            for (word in w) {
                if (word == "the" || word == "and") continue
                out.add(ROMAN[word] ?: word)
            }
        }
        // "Amazing Spiderman I": a first game rarely says it is the first.
        if (out.size > 1 && (out.last() == "i" || out.last() == "1")) out.removeAt(out.size - 1)
        return out
    }

    /**
     * The art set's games by key. [titles] maps each name the set knows
     * (a dump's, or another title of it) to its game: OfficialArtMatcher's
     * title of the dump that name belongs to.
     */
    class Index(titles: Map<String, String>) {
        internal val byKey: Map<String, Set<String>>
        private val keys: List<String>

        init {
            val map = HashMap<String, MutableSet<String>>()
            for ((name, game) in titles) {
                val k = key(name)
                if (k.isNotEmpty()) map.getOrPut(k) { HashSet() }.add(game)
            }
            byKey = map
            keys = map.keys.toList()
        }

        /** The one game a cart's name answers, or null; with [partial]
         *  false, by its whole key only. */
        fun game(name: String, partial: Boolean = true): String? {
            val k = key(name)
            if (k.length < 2) return null
            byKey[k]?.let { return it.singleOrNull() }
            if (!partial || k.length < MIN_PARTIAL) return null
            // A prefix or a subtitle more or less ("Aleste" is "GG Aleste"'s
            // end, not "GG Aleste 3"'s), the closest names first: "Batman"
            // is "Batman - The Video Game" (GoodTools' "Batman"), but "Mega
            // Man" is Mega Man 2 as much as Mega Man 3.
            var extra = Int.MAX_VALUE
            val near = HashSet<String>()
            for (other in keys) {
                if (other.length <= k.length || other.length - k.length > extra) continue
                if (!other.startsWith(k) && !other.endsWith(k)) continue
                if (other.length - k.length < extra) { extra = other.length - k.length; near.clear() }
                near.addAll(byKey.getValue(other))
            }
            return near.singleOrNull()
        }
    }
}
