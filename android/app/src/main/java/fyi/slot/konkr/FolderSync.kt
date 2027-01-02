package fyi.slot.konkr

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/**
 * The two-way copy between slot.'s private files and the slot. folder
 * (slot. 2.5). Pure logic over two
 * [Side]s, so it is tested on plain folders.
 *
 * The private files stay slot.'s working copy; the folder is their mirror,
 * on the card that goes from one handheld to another. What each file was at
 * the last copy (its size and date on both sides, and its fingerprint) is
 * kept in a [Base], so each side's changes are known:
 *  - changed on one side only: copied to the other;
 *  - changed on both: the newer one wins, the other is kept in the
 *    folder's Conflicts/ (nothing is lost, rule 4; but the list of the
 *    last games played has no copy);
 *  - removed from slot. (a polaroid deleted): removed from the folder too,
 *    but only if the folder's copy is the one slot. last wrote, and noted
 *    in the folder (a [Tomb]) so other handhelds remove theirs too;
 *  - a game's save or state removed from the folder by hand: held back
 *    until the player says, at that game's launch, whether to put it back
 *    or delete it everywhere (Siham 2026-11-18, SaveDeletes);
 *  - anything else removed from the folder by hand: put back (rule 3).
 * Only what travels is taken from the folder: nothing a Mac or another app
 * leaves there (._ files, .DS_Store, copies Android renamed).
 * Every copy goes through a temporary file, so a cut never leaves half a
 * file, and is checked by size before it counts.
 */
internal object FolderSync {
    /** A file's size and last change, in ms. */
    data class Meta(val size: Long, val modified: Long)

    /** Two different saves of a game, met in a copy: [other] is the one set
     *  aside, the handheld's when [handheldSetAside]. */
    class TwoSaves(val path: String, val other: ByteArray, val handheldSetAside: Boolean,
                   val handheldModified: Long, val folderModified: Long)

    /** What a copy looks at, on both sides. */
    class Scope private constructor(val name: String, private val holds: (String) -> Boolean,
                                    private val goesDown: (String) -> Boolean,
                                    /** Files read when a game starts ([forLaunch]). */
                                    val launch: Boolean = false) {
        fun includes(path: String): Boolean = travels(path) && holds(path)
        fun descends(path: String): Boolean = goesDown(path)

        companion object {
            private fun top(path: String) = path.substringBefore('/')
            val ALL = Scope("ALL", { true }, { top(it) in WALKED_DIRS })
            val ARTWORK = Scope("ARTWORK",
                { it.startsWith("Labels/") || it.startsWith("ArtNames/") || PortableArtwork.travels(it) },
                { top(it) in ARTWORK_DIRS })
            val SAVES = Scope("SAVES", { it.startsWith("Saves/") || it.startsWith("States/") }, { top(it) in SAVE_DIRS })
            val LAUNCH = Scope("LAUNCH", ::forLaunch, { top(it) in LAUNCH_DIRS }, launch = true)
            // Also down to the folders that must go ([Side.dropStale]), and
            // no further: they are among the saves, that this pass leaves.
            val REST = Scope("REST", { !forLaunch(it) }, { path -> top(path) in WALKED_DIRS && top(path) !in LAUNCH_DIRS ||
                UNWALKED_DIRS.any { it.startsWith("$path/") } })
            /** The player's overlays and shaders (Refresh Library). */
            val LOOKS = Scope("LOOKS", { top(it) in LOOK_DIRS }, { top(it) in LOOK_DIRS })
            /** [LAUNCH] in two passes, no file in both nor in neither: where
             *  [game]'s files may be, which its launch waits for, then the
             *  other systems' and games' folders. */
            fun launchOf(game: GameFiles) = Scope("LAUNCH, its game", { forLaunch(it) && game.mayBeIn(it) },
                { LAUNCH.descends(it) && game.mayBeIn(it) }, launch = true)
            fun launchBut(game: GameFiles) = Scope("LAUNCH, the others", { forLaunch(it) && !game.mayBeIn(it) },
                LAUNCH.goesDown, launch = true)
        }
    }

    /** Where a game about to start may have files in Saves, States and the
     *  cheats: everywhere but in the folders of a system or a core it has
     *  nothing to do with, and of another game's states. A folder slot.
     *  doesn't know may hold some. [digests]: GameKeys' of the game. */
    class GameFiles private constructor(private val names: Set<String>, private val digests: Set<String>) {
        fun mayBeIn(path: String): Boolean {
            val parts = path.split('/')
            val folder = parts.getOrNull(1)?.lowercase(Locale.ROOT)
            if (folder in SYSTEM_FOLDERS && folder !in names) return false
            return parts.none { DIGEST.matches(it) && it !in digests }
        }
        /** Whether [asked]'s own files are among these. */
        fun has(asked: Priority): Boolean = digests.any(asked::isAbout)

        companion object {
            private val DIGEST = Regex("[0-9a-f]{64}")
            private val SYSTEM_FOLDERS = Systems.saveFolders(Systems.PLATFORMS)

            /** The game of library key [name] (`gba/pokemon emerald.gba`);
             *  null when it names no system slot. knows. */
            fun of(name: String, digests: Set<String>): GameFiles? {
                val system = name.substringBefore('/', "")
                val platform = Systems.PLATFORMS.firstOrNull { it.equals(system, ignoreCase = true) } ?: return null
                if (digests.isEmpty()) return null
                val gameBoys = listOf(Systems.GB, Systems.GBC, Systems.GBA)
                val systems = when (platform) {
                    // The three share their cores and mGBA's saves.
                    in gameBoys -> gameBoys
                    // The Transfer Pak reads a Game Boy game's save.
                    Systems.N64 -> gameBoys + platform
                    else -> listOf(platform)
                }
                return GameFiles(Systems.saveFolders(systems), digests)
            }
        }
    }

    /** One side: the private files or the folder. Paths are relative,
     *  with '/' (`Saves/mGBA/Pokemon.srm`). */
    interface Side {
        fun list(): Map<String, Meta>
        fun list(scope: Scope): Map<String, Meta> = list().filterKeys(scope::includes)
        fun read(path: String): ByteArray
        /** Read an already-listed file, without altering a provider's index.
         * Initial artwork comparisons use this only while no writes run. */
        fun readListed(path: String): ByteArray = read(path)
        /** Writes through a temporary file; returns the file's new meta. */
        fun write(path: String, bytes: ByteArray): Meta
        fun delete(path: String)
        /** The folders [paths] go in, made before [writeNew]. */
        fun makeFolders(paths: Collection<String>) {}
        /** [write], for a file the folder doesn't have: several at once.
         *  The date it returns may not be the one the folder then lists. */
        fun writeNew(path: String, bytes: ByteArray): Meta = write(path, bytes)
        /** Removes what the folder should no longer hold (beta39: the
         *  RetroAchievements cache and slot.'s old RetroArch copies); how
         *  many it removed. Never anything that travels. */
        fun dropStale(): Int = 0
        /** The folder answers [path] by the file it listed as [listed]: the
         *  same file, its folders' names in other letter case (3.1.1). */
        fun alias(path: String, listed: String) {}
        /** Moves a file to another folder without copying it (the same
         *  card); its meta after, or null where the folder can't. */
        fun move(from: String, to: String): Meta? = null
    }

    /**
     * slot.'s own per-game files, named after the game's digest (its resume
     * states and their guards), sit at the top of slot.'s private Saves; in
     * the slot. folder they go in Saves/Resume, out of the way of the saves
     * the player looks at (Siham 2026-11-27). The sync knows them by their
     * private paths; copies left at the top by earlier versions are moved in
     * as the folder is listed (or replaced when next written).
     */
    class OwnFilesInFolder(private val inner: Side) : Side {
        /** Private path -> where an earlier version left it in the folder. */
        private val left = HashMap<String, String>()
        override fun list(): Map<String, Meta> = list(Scope.ALL)
        override fun list(scope: Scope): Map<String, Meta> {
            val raw = inner.list(scope)
            left.clear()
            val out = HashMap<String, Meta>(raw.size)
            for ((path, meta) in raw) if (!own(path)) out[fromFolder(path)] = meta
            for ((path, meta) in raw) {
                if (!own(path)) continue
                val moved = inFolder(path)
                val there = raw[moved]
                when {
                    // Both: the newer stays, in Resume.
                    there != null && there.modified >= meta.modified -> try { inner.delete(path) } catch (_: Exception) {}
                    else -> {
                        if (there != null) try { inner.delete(moved) } catch (_: Exception) {}
                        val after = try { inner.move(path, moved) } catch (_: Exception) { null }
                        if (after == null) left[path] = path
                        out[path] = after ?: meta
                    }
                }
            }
            return out
        }
        override fun read(path: String): ByteArray = inner.read(left[path] ?: inFolder(path))
        override fun readListed(path: String): ByteArray = inner.readListed(left[path] ?: inFolder(path))
        override fun write(path: String, bytes: ByteArray): Meta {
            val meta = inner.write(inFolder(path), bytes)
            left.remove(path)?.let { try { inner.delete(it) } catch (_: Exception) {} }
            return meta
        }
        override fun makeFolders(paths: Collection<String>) = inner.makeFolders(paths.map(::inFolder))
        override fun writeNew(path: String, bytes: ByteArray): Meta = inner.writeNew(inFolder(path), bytes)
        override fun delete(path: String) { inner.delete(left.remove(path) ?: inFolder(path)) }
        override fun dropStale(): Int = inner.dropStale()
        override fun alias(path: String, listed: String) = inner.alias(inFolder(path), inFolder(listed))
        override fun move(from: String, to: String): Meta? = inner.move(inFolder(from), inFolder(to))

        companion object {
            const val DIR = "Saves/Resume/"
            private val OWN = Regex("""Saves/[0-9a-f]{32,64}\.[^/]+""")
            /** A digest-named file at the top of Saves. */
            fun own(path: String): Boolean = OWN.matches(path)
            fun inFolder(path: String): String = if (own(path)) DIR + path.removePrefix("Saves/") else path
            fun fromFolder(path: String): String =
                if (path.startsWith(DIR) && own("Saves/" + path.removePrefix(DIR))) "Saves/" + path.removePrefix(DIR) else path
        }
    }

    /** What a file was on both sides at the last copy. */
    data class Entry(val privateSize: Long, val privateModified: Long,
                     val folderSize: Long, val folderModified: Long, val sha1: String)

    class Base(val entries: MutableMap<String, Entry> = HashMap()) {
        fun toJson(): String {
            val json = JSONObject()
            for ((path, e) in entries) json.put(path, JSONArray().put(e.privateSize).put(e.privateModified)
                .put(e.folderSize).put(e.folderModified).put(e.sha1))
            return json.toString()
        }
        companion object {
            fun parse(text: String?): Base {
                val base = Base()
                if (text.isNullOrBlank()) return base
                try {
                    val json = JSONObject(text)
                    for (path in json.keys()) {
                        val a = json.getJSONArray(path)
                        base.entries[path] = Entry(a.getLong(0), a.getLong(1), a.getLong(2), a.getLong(3), a.getString(4))
                    }
                } catch (_: Exception) {}
                return base
            }
        }
    }

    /** A file deleted on purpose: what it was then, and when. Kept in the
     *  folder, so every handheld knows not to put its own copy back. */
    data class Tomb(val sha1: String, val at: Long)

    /** Tombs are forgotten after this long (a handheld away a year puts
     *  its copies back, as before). */
    private const val TOMB_MS = 365L * 24 * 3600 * 1000

    fun tombsToJson(tombs: Map<String, Tomb>): String {
        val json = JSONObject()
        for ((path, t) in tombs) json.put(path, JSONArray().put(t.sha1).put(t.at))
        return json.toString()
    }

    fun tombsFromJson(text: String?): MutableMap<String, Tomb> {
        val tombs = HashMap<String, Tomb>()
        if (text.isNullOrBlank()) return tombs
        try {
            val json = JSONObject(text)
            for (path in json.keys()) {
                val a = json.getJSONArray(path)
                tombs[path] = Tomb(a.getString(0), a.getLong(1))
            }
        } catch (_: Exception) {}
        return tombs
    }

    /** New files of the first copy written together, four at a time; a
     *  bigger one goes alone, so memory never holds four of them. */
    private const val WRITE_AHEAD = 32
    private const val WRITE_AHEAD_MAX = 8L * 1024 * 1024

    private val LAUNCH_ONLY = listOf("Saves/", "States/", "Cheats/", "CustomCheats/", "GameEmulation/")
    /** Files the shelves take in place, without a rebuild (beta19). */
    private val LABEL_DIRS = listOf("Labels/", "ArtNames/", "ArtworkHistory/", "home-real-labels/")
    private val SHELF_FILES = setOf("library-organizer.json", "library-organizer-local.json",
        "konkr-favorites.json", "konkr-recents.json")

    /** How the first copy into a folder decides. */
    enum class Start {
        /** Later copies: each side's changes since the last one. */
        SYNC,
        /** A new, empty folder, or Merge: no base yet, newer wins. */
        MERGE,
        /** "Use this folder's": the folder wins (the device was backed up). */
        FOLDER_WINS,
    }

    class Report {
        var toFolder = 0
        var toPrivate = 0
        val copyNanosByDirectory = LinkedHashMap<String, Long>()
        var parallelArtworkMatches = 0
        var conflicts = 0
        var removed = 0
        val failures = ArrayList<String>()
        /** Saves and states removed from the folder by hand: held back. */
        val gone = LinkedHashSet<String>()
        /** Removed here because another handheld deleted them on purpose. */
        val deletedHere = ArrayList<String>()
        var tombsChanged = false
        var yielded = false
        /** What came in from the folder. */
        val pulled = ArrayList<String>()
        /** Old leftovers removed from the folder ([Side.dropStale]). */
        var stale = 0
        /** A game's two different saves: the newer one is in place, the
         *  player chooses at the game's launch (beta39). */
        val twoSaves = ArrayList<TwoSaves>()
        val changedPrivate: Boolean get() = toPrivate > 0 || deletedHere.isNotEmpty()
        /** Whether the shelf must be rebuilt: not for saves, states, cheats or
         *  a game's settings, read when a game starts (beta38: a rebuild
         *  froze the shelf for seconds). */
        val changedShelf: Boolean get() = (pulled + deletedHere).any { path ->
            LAUNCH_ONLY.none { path.startsWith(it) }
        }
        /** Only labels, favourites, recents or collections came: the
         *  shelves take them in place, every face kept (no flash, beta19). */
        val shelfOnly: Boolean get() = (pulled + deletedHere)
            .filter { path -> LAUNCH_ONLY.none { path.startsWith(it) } }
            .all { path -> LABEL_DIRS.any { path.startsWith(it) } || path.substringAfterLast('/') in SHELF_FILES }
        val labelsChanged: Boolean get() = (pulled + deletedHere).any { path -> LABEL_DIRS.any { path.startsWith(it) } }
    }

    /** A game's own files (save, states, settings, cheats), asked for first
     *  by its launch while a copy brings files in (3.0.1-beta11): a path
     *  is the game's when one of its parts is a [tokens] name, or starts
     *  with one and a dot (`Pokemon Emerald.srm`, `<digest>.mgba.state`). */
    class Priority(tokens: Set<String>) {
        private val tokens = tokens.filter { it.isNotBlank() }.toSet()
        val served = java.util.concurrent.CountDownLatch(1)
        fun isAbout(name: String): Boolean = name in tokens
        fun wants(path: String): Boolean = path.split('/').any { part ->
            tokens.any { part == it || part.startsWith("$it.") }
        }
    }

    /**
     * [pull]: false copies to the folder only (during a game, at pause).
     * [tombs]: the folder's deletions, read and updated ([Report.tombsChanged]).
     * [restore]: held-back paths the player chose to put back.
     * [progress]: of the files the folder brings in (new or changed there
     *  since the last copy), how many are done (3.0.1-beta12: SYNCING
     *  counts these, not every file compared). None for a push.
     */
    fun sync(private: Side, folder: Side, base: Base, start: Start = Start.SYNC,
             pull: Boolean = true, now: Long = System.currentTimeMillis(),
             tombs: MutableMap<String, Tomb> = HashMap(), restore: Set<String> = emptySet(),
             progress: (Int, Int) -> Unit = { _, _ -> },
             launchFilesDone: () -> Unit = {}, scope: Scope = Scope.ALL,
             changed: () -> Unit = {}, shouldYield: () -> Boolean = { false },
             priority: () -> Priority? = { null },
             copyProgress: ((Int, Int) -> Unit)? = null,
             parallel: Boolean = false): Report {
        val report = Report()
        // What no longer travels is forgotten, never taken for a deletion
        // (beta39: the RetroAchievements cache left the folder).
        base.entries.keys.removeAll { !travels(it) }
        if (tombs.keys.removeAll { !travels(it) }) report.tombsChanged = true
        // Both sides are read at once, and compared once both are known: a
        // game's launch waits for this, and read this handheld's files, then
        // the folder's (Retroid Pocket Nova 2026-12-31).
        val own = java.util.concurrent.FutureTask { private.list(scope).filterKeys(scope::includes) }
        Thread(own, "slot-folder-own").start()
        val there = folder.list(scope).filterKeys(scope::includes)
        val mine = try { own.get() } catch (error: java.util.concurrent.ExecutionException) { throw error.cause ?: error }
        val theirs = sameInAnyCase(mine.keys, there, folder)
        // What a game reads at its launch first (beta39): a launch waits for
        // those only, never for the labels behind them.
        val paths = (mine.keys + theirs.keys).sortedWith(compareBy({ !forLaunch(it) }, { it }))
        val inbound = if (!pull) emptySet() else paths.filterTo(HashSet()) { path ->
            val f = theirs[path] ?: return@filterTo false
            val b = if (start == Start.SYNC) base.entries[path] else null
            !path.startsWith("Conflicts/") && when {
                b != null -> f.size != b.folderSize || f.modified != b.folderModified
                else -> mine[path]?.let { it.size != f.size } ?: true
            }
        }
        var inboundDone = 0
        progress(0, inbound.size)
        var launchDone = false
        var processed = 0
        copyProgress?.invoke(0, paths.size)

        // Compare small artwork files in bounded batches through SAF.
        // No writes run until all reads finish. Compare actual bytes, not
        // just metadata; changed or unreadable files use the original path.
        val comparisons = if (parallel && start != Start.SYNC && copyProgress != null)
            java.util.concurrent.Executors.newFixedThreadPool(4) else null
        val verified = HashMap<String, String>()
        var comparedThrough = 0
        fun compareAhead(at: Int) {
            val pool = comparisons ?: return
            if (at < comparedThrough) return
            val dir = paths[at].substringBefore('/')
            if (dir !in setOf("Labels", "ArtworkHistory", "home-real-labels")) return
            val end = (at + 16).coerceAtMost(paths.size)
            val group = paths.subList(at, end).takeWhile { it.substringBefore('/') == dir }
            comparedThrough = at + group.size
            val candidates = group.filter { path ->
                val p = mine[path]
                val f = theirs[path]
                p != null && f != null && p.size == f.size && p.size in 0L..2_097_152L
            }
            if (candidates.isEmpty()) return
            val started = System.nanoTime()
            val jobs = candidates.map { path -> java.util.concurrent.Callable {
                try {
                    val left = private.readListed(path)
                    val right = folder.readListed(path)
                    if (left.size.toLong() == mine.getValue(path).size &&
                        right.size.toLong() == theirs.getValue(path).size && left.contentEquals(right))
                        sha1(left) else null
                } catch (_: Exception) { null }
            } }
            for ((index, result) in pool.invokeAll(jobs).withIndex()) {
                result.get()?.let { verified[candidates[index]] = it }
            }
            report.copyNanosByDirectory[dir] =
                (report.copyNanosByDirectory[dir] ?: 0L) + (System.nanoTime() - started)
        }
        // The files the folder doesn't have, several at once (3.5.0): each
        // is a few calls to Android one after the other, and 2,759 files
        // took 3 min 57 on the KONKR. One the folder has is never written
        // here, nor one whose write failed: they take the usual path, alone.
        val written = HashMap<String, Entry>()
        val sentAhead = ArrayList<String>()
        val early = HashSet<String>()
        var writtenThrough = 0
        fun writeAhead(at: Int) {
            val pool = comparisons ?: return
            if (at < writtenThrough) return
            val dir = paths[at].substringBefore('/')
            val group = paths.subList(at, (at + WRITE_AHEAD).coerceAtMost(paths.size)).takeWhile { it.substringBefore('/') == dir }
            writtenThrough = at + group.size
            val fresh = group.filter { path ->
                path !in theirs && path !in early && path !in tombs && !path.startsWith("Conflicts/") &&
                    mine[path]?.let { it.size <= WRITE_AHEAD_MAX } == true
            }
            if (fresh.size < 2) return
            val started = System.nanoTime()
            try { folder.makeFolders(fresh) } catch (_: Exception) { return }
            val jobs = fresh.map { path -> java.util.concurrent.Callable {
                try {
                    val meta = mine.getValue(path)
                    val bytes = private.readListed(path)
                    val there = folder.writeNew(path, bytes)
                    check(there.size == bytes.size.toLong()) { "copy to the folder came out short" }
                    Entry(meta.size, meta.modified, there.size, there.modified, sha1(bytes))
                } catch (_: Exception) { null }
            } }
            for ((index, result) in pool.invokeAll(jobs).withIndex()) result.get()?.let { written[fresh[index]] = it }
            report.copyNanosByDirectory[dir] =
                (report.copyNanosByDirectory[dir] ?: 0L) + (System.nanoTime() - started)
        }
        fun copy(path: String) {
            val started = if (copyProgress != null) System.nanoTime() else 0L
            try {
                if (path.startsWith("Conflicts/")) return
                val before = report.toFolder + report.toPrivate + report.removed + report.deletedHere.size
                val equal = verified.remove(path)
                val sent = written.remove(path)
                if (sent != null) {
                    base.entries[path] = sent
                    sentAhead.add(path)
                    report.toFolder++
                } else if (equal != null) {
                    val p = mine.getValue(path)
                    val f = theirs.getValue(path)
                    base.entries[path] = Entry(p.size, p.modified, f.size, f.modified, equal)
                    report.parallelArtworkMatches++
                } else step(path, mine[path], theirs[path], base, private, folder, start, pull, now, report,
                    tombs, restore)
                if (report.toFolder + report.toPrivate + report.removed + report.deletedHere.size > before) changed()
            } catch (error: FolderBackup.Failure) {
                // A failed migration journal must stop the copy immediately,
                // before any further private files can be replaced.
                throw error
            } catch (error: Exception) {
                report.failures.add("$path: ${SlotStorageProblem.describe(error)}")
            } finally {
                if (path in inbound) {
                    inboundDone++
                    progress(inboundDone, inbound.size)
                }
                processed++
                if (copyProgress != null) {
                    val directory = path.substringBefore('/')
                    report.copyNanosByDirectory[directory] =
                        (report.copyNanosByDirectory[directory] ?: 0L) + (System.nanoTime() - started)
                    copyProgress(processed, paths.size)
                }
            }
        }
        // A launch's own files go first, by the same steps (conflicts,
        // deletions, the one writer): the rest follows in its order.
        var asked: Priority? = null
        try {
            for ((done, path) in paths.withIndex()) {
                priority()?.takeIf { it !== asked }?.let { want ->
                    asked = want
                    for (next in paths.subList(done, paths.size)) {
                        if (next !in early && want.wants(next)) { early.add(next); copy(next) }
                    }
                    want.served.countDown()
                }
                if (!launchDone && !forLaunch(path)) { launchDone = true; launchFilesDone() }
                if (!forLaunch(path) && shouldYield()) {
                    report.yielded = true
                    return report
                }
                if (path in early) continue
                compareAhead(done)
                writeAhead(done)
                copy(path)
            }
        } finally {
            comparisons?.shutdownNow()
        }
        if (!launchDone) launchFilesDone()
        // One listing gives the dates of all those written together. Without
        // them the next copy took each for changed, and read it again.
        if (sentAhead.isNotEmpty()) try {
            val there = sameInAnyCase(mine.keys, folder.list(scope).filterKeys(scope::includes), folder)
            for (path in sentAhead) {
                val sent = base.entries[path] ?: continue
                there[path]?.takeIf { it.size == sent.folderSize }
                    ?.let { base.entries[path] = sent.copy(folderModified = it.modified) }
            }
        } catch (_: Exception) {}
        // Old leftovers go last (beta40): removing thousands of badges from
        // a card takes minutes, and held up a launch when it came first.
        if (pull && (scope == Scope.ALL || scope == Scope.REST)) report.stale = folder.dropStale()
        // Gone from both since the last copy: deleted here on purpose (DELETE
        // IT, at a game's launch). Other handhelds follow it.
        for ((path, entry) in base.entries) {
            if (scope.includes(path) && path !in mine && path !in theirs && tombs[path]?.sha1 != entry.sha1) {
                tombs[path] = Tomb(entry.sha1, now)
                report.tombsChanged = true
            }
        }
        // Forget what neither side holds any more, and old tombs.
        base.entries.keys.removeAll { scope.includes(it) && it !in mine && it !in theirs }
        if (tombs.entries.removeAll { scope.includes(it.key) && now - it.value.at > TOMB_MS }) report.tombsChanged = true
        return report
    }

    private fun step(path: String, p: Meta?, f: Meta?, base: Base, private: Side, folder: Side,
                     start: Start, pull: Boolean, now: Long, report: Report,
                     tombs: MutableMap<String, Tomb>, restore: Set<String>) {
        var b = if (start == Start.SYNC) base.entries[path] else null
        var pChanged = p != null && (b == null || p.size != b.privateSize || p.modified != b.privateModified)
        var fChanged = f != null && (b == null || f.size != b.folderSize || f.modified != b.folderModified)
        // Only the time changed, not the size: the bytes say (beta38). An SD
        // card gives back other times than at the copy, and a save rewritten
        // as it was is not a change: copying hundreds of such files froze
        // the shelf, and a deleted save came back without asking.
        if (b != null && pChanged && p!!.size == b.privateSize && sha1(private.read(path)) == b.sha1) {
            b = b.copy(privateModified = p.modified)
            base.entries[path] = b
            pChanged = false
        }
        if (b != null && fChanged && f!!.size == b.folderSize && sha1(folder.read(path)) == b.sha1) {
            b = b.copy(folderModified = f.modified)
            base.entries[path] = b
            fChanged = false
        }
        when {
            p != null && f == null -> {
                val tomb = tombs[path]
                val deletedElsewhere = tomb != null &&
                    ((b != null && !pChanged && b.sha1 == tomb.sha1) || sha1(private.read(path)) == tomb.sha1)
                when {
                    deletedElsewhere -> {
                        // Another handheld deleted this very file on purpose:
                        // this one follows (the private side keeps a backup of
                        // a save or state). Not during a game.
                        if (!pull) return
                        private.delete(path)
                        base.entries.remove(path)
                        report.deletedHere.add(path)
                    }
                    // (A deletion made on purpose elsewhere, after this one
                    // played on: this handheld's save stays, as before.)
                    b != null && SaveDeletes.kindOf(path) != null && path !in restore &&
                        (tomb == null || !pChanged) -> {
                        // A save or state removed from the folder by hand:
                        // the player says at the game's launch what to do,
                        // even after playing on here (PUT IT BACK then puts
                        // this handheld's newer one back, beta38).
                        report.gone.add(path)
                    }
                    else -> {
                        // New in slot., or removed from the folder by hand: put back.
                        val bytes = private.read(path)
                        val written = folder.write(path, bytes)
                        check(written.size == bytes.size.toLong()) { "copy to the folder came out short" }
                        base.entries[path] = Entry(p.size, p.modified, written.size, written.modified, sha1(bytes))
                        if (tombs.remove(path) != null) report.tombsChanged = true
                        report.toFolder++
                    }
                }
            }
            p == null && f != null -> {
                if (b != null && !fChanged) {
                    // slot. removed it, and the folder's is the one it wrote:
                    // gone from the folder, and other handhelds are told.
                    folder.delete(path)
                    base.entries.remove(path)
                    tombs[path] = Tomb(b.sha1, now)
                    report.tombsChanged = true
                    report.removed++
                } else if (pull) {
                    val bytes = folder.read(path)
                    val written = private.write(path, bytes)
                    base.entries[path] = Entry(written.size, written.modified, f.size, f.modified, sha1(bytes))
                    report.toPrivate++
                    report.pulled.add(path)
                }
            }
            p != null && f != null -> when {
                !pChanged && !fChanged -> {}
                pChanged && !fChanged -> toFolder(path, p, private, folder, base, report)
                !pChanged && fChanged -> if (pull) toPrivate(path, f, private, folder, base, report)
                else -> {
                    // Both changed, or the first copy: the same bytes are fine.
                    val mineBytes = private.read(path)
                    val theirBytes = folder.read(path)
                    val (ms, ts) = sha1(mineBytes) to sha1(theirBytes)
                    if (ms == ts) {
                        base.entries[path] = Entry(p.size, p.modified, f.size, f.modified, ms)
                        return
                    }
                    val folderWins = when (start) {
                        Start.FOLDER_WINS -> true
                        else -> f.modified > p.modified
                    }
                    if (folderWins && !pull) {
                        // A game is on: the choice waits for the next pull.
                        return
                    }
                    // "Use the folder's": the handheld's copy is in its backup.
                    // The last games played: the newest list wins, and the
                    // other is no loss. A slot. closed by a frontend right
                    // after a game left a copy of it at each launch.
                    val keep = start != Start.FOLDER_WINS && path != RECENTS
                    if (keep) report.conflicts++
                    if (start != Start.FOLDER_WINS && Systems.isSaveName(path) && SaveDeletes.kindOf(path) != null) {
                        report.twoSaves.add(TwoSaves(path, if (folderWins) mineBytes else theirBytes,
                            folderWins, p.modified, f.modified))
                    }
                    val stamp = stamp(now)
                    if (folderWins) {
                        if (keep) folder.write("Conflicts/$path.$stamp", mineBytes)
                        val written = private.write(path, theirBytes)
                        base.entries[path] = Entry(written.size, written.modified, f.size, f.modified, ts)
                        report.toPrivate++
                        report.pulled.add(path)
                    } else {
                        if (keep) folder.write("Conflicts/$path.$stamp", theirBytes)
                        val written = folder.write(path, mineBytes)
                        base.entries[path] = Entry(p.size, p.modified, written.size, written.modified, ms)
                        report.toFolder++
                    }
                }
            }
        }
    }

    private fun toFolder(path: String, p: Meta, private: Side, folder: Side, base: Base, report: Report) {
        val bytes = private.read(path)
        val written = folder.write(path, bytes)
        check(written.size == bytes.size.toLong()) { "copy to the folder came out short" }
        base.entries[path] = Entry(p.size, p.modified, written.size, written.modified, sha1(bytes))
        report.toFolder++
    }

    private fun toPrivate(path: String, f: Meta, private: Side, folder: Side, base: Base, report: Report) {
        val bytes = folder.read(path)
        val written = private.write(path, bytes)
        check(written.size == bytes.size.toLong()) { "copy from the folder came out short" }
        base.entries[path] = Entry(written.size, written.modified, f.size, f.modified, sha1(bytes))
        report.toPrivate++
        report.pulled.add(path)
    }

    private const val RECENTS = "konkr-recents.json"

    private fun stamp(now: Long): String = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT)
        .apply { timeZone = TimeZone.getTimeZone("UTC") }.format(Date(now))

    fun sha1(bytes: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-1").digest(bytes)
        val hex = "0123456789abcdef"
        return buildString(digest.size * 2) {
            for (byte in digest) {
                val n = byte.toInt() and 0xff
                append(hex[n ushr 4]); append(hex[n and 15])
            }
        }
    }

    // -----------------------------------------------------------------
    // What travels in the slot. folder (scenarios §2), from slot.'s files.

    /** Folders that travel whole. */
    private val TRAVELLING_DIRS = listOf("Saves", "States", "Labels", "Studio", "GameEmulation",
        "Cheats", "CustomCheats", "Wallpapers", "ArtNames", "Overlays", "Shaders", "Themes")
    private val ARTWORK_DIRS = setOf("Labels", "ArtNames", "ArtworkHistory", "home-real-labels")
    private val SAVE_DIRS = setOf("Saves", "States")
    private val LOOK_DIRS = setOf("Overlays", "Shaders", "Themes")
    private val LAUNCH_DIRS = LAUNCH_ONLY.map { it.trimEnd('/') }.toSet()
    private val WALKED_DIRS = TRAVELLING_DIRS.toSet() + ARTWORK_DIRS + setOf("Config")
    /** Single files that travel. */
    private val TRAVELLING_FILES = setOf("slot-konkr-settings.json", "slot-konkr-controls.json",
        "konkr-favorites.json", "konkr-recents.json", "Config/cart_shell.ini",
        "Config/default_core.ini", "Config/selected_core.ini", "Config/library-organizer.json")
    // Not Config/video_mode.ini: Screen Size depends on each screen's shape,
    // so every handheld keeps its own (Siham 2026-11-16).

    /** The saves held back after a pass: those it met, and those met before
     *  where it didn't look. */
    fun goneAfter(before: Collection<String>, met: Collection<String>, scope: Scope): Set<String> =
        before.filterNotTo(LinkedHashSet(), scope::includes) + met

    /** Read when a game starts: its save, state, cheats and settings. */
    fun forLaunch(path: String): Boolean = LAUNCH_ONLY.any { path.startsWith(it) }

    /** Folders that are never walked on either side: RetroAchievements'
     *  cache (thousands of badges) and its sign-in (beta39: they went to the
     *  card, a full copy took minutes and the token left the handheld). */
    val UNWALKED_DIRS = setOf("Saves/RetroAchievements",
        // The player's own PICO-8's home: Splore's downloads, its config and
        // logs. Its game saves travel as fake-08's (pico8::SaveBridge).
        "Saves/PICO-8/pico-8",
        // PokeDaisy's own recordings of the songs for Fast Forward: up to
        // 8 MB each, 42 MB for one game, recorded again when missing (3.5.0).
        "Saves/PokeDaisy/pokedaisy/ffmusic")

    /** A folder path the folder should no longer hold (dropped once, beta39). */
    /**
     * The folder's files under the names slot. keeps them by: internal
     * storage and SD cards don't tell letter case apart, so slot.'s
     * "States/POKEMINI" and RetroArch's "States/PokeMini" are one folder
     * there, listed under one of the two names. Compared as they were
     * listed, the other name's files looked missing, and each copy asked
     * Android for another "POKEMINI (n)" until it refused (3.0.0,
     * BogWizard's Pocket Block). A name both sides hold as it is stays as it is.
     */
    internal fun sameInAnyCase(mine: Set<String>, theirs: Map<String, Meta>, folder: Side): Map<String, Meta> {
        if (theirs.keys.all { it in mine }) return theirs
        val byCase = mine.groupBy { it.lowercase(Locale.ROOT) }
        val out = HashMap<String, Meta>(theirs.size)
        for ((listed, meta) in theirs) {
            val own = if (listed in mine) listed
                else byCase[listed.lowercase(Locale.ROOT)]?.singleOrNull()?.takeIf { it !in theirs } ?: listed
            if (own != listed) folder.alias(own, listed)
            out[own] = meta
        }
        return out
    }

    /** "States/POKEMINI (3)": the folder Android made beside one whose name
     *  differs only in letter case, again at each copy, before 3.1.1. */
    private val CASE_COPY_DIR = Regex(""".+ \(\d{1,3}\)""")

    fun stale(path: String): Boolean = UNWALKED_DIRS.any { path == it || path.startsWith("$it/") } ||
        path.endsWith(".retroarch-export.state.auto") || path.endsWith(".retroarch-import.state.auto") ||
        path.endsWith(".state-export-protected")

    /** Whether a private file travels: never secrets (RomM, RetroAchievements),
     *  device links, caches, nor slot.'s own one-shot markers and copies. */
    fun travels(path: String): Boolean {
        if (path in TRAVELLING_FILES) return true
        // Only portable per-game records and CRC-keyed Studio images; never
        // the legacy URI-keyed databases or other private caches.
        if (PortableArtwork.travels(path)) return true
        if (UNWALKED_DIRS.any { path.startsWith("$it/") }) return false
        val top = path.substringBefore('/')
        if (top !in TRAVELLING_DIRS || !path.contains('/')) return false
        val name = path.substringAfterLast('/')
        // A copy still being written (RetroArchStorage's ".partial"): it is
        // renamed or gone a moment later, and copying it failed (3.2.0-beta8).
        if (name.endsWith(".tmp") || name.endsWith(".partial") || name.endsWith(".carried") ||
            name.endsWith(".once")) return false
        // Never back into slot.: the player can delete those folders.
        if ((top == "States" || top == "Saves") && CASE_COPY_DIR.matches(path.split('/')[1])) return false
        // Which of mGBA and PokeDaisy last ran a save, with this handheld's
        // file time (gb_core_switch.rs): this handheld's own.
        if (name.endsWith(".srm.holder")) return false
        // The RetroArch state decoded at each launch, and the guard that
        // protects this handheld's own RetroArch auto-state: both belong to
        // this handheld. Travelling, one handheld's routine deletion of them
        // reached the others (2.5).
        if (name.endsWith(".retroarch-import.state.auto") || name.endsWith(".state-export-protected")) return false
        // The copy staged for this handheld's RetroArch: made again from the
        // game's own state, it doubled the states' room in the folder (beta38).
        if (name.endsWith(".retroarch-export.state.auto")) return false
        if (name.startsWith(".")) return false
        if (path.startsWith("Saves/RetroArchBackups/") || path.startsWith("Saves/ManualImports/") ||
            path.startsWith("Saves/FolderBackups/")) return false
        if (path.startsWith("Saves/LinkBackups/") || path.startsWith("Saves/Link")) return false
        return true
    }

    /** slot.'s private files as a [Side], only those that travel. */
    open class PrivateSide(private val root: File) : Side {
        override fun list(): Map<String, Meta> = list(Scope.ALL)
        override fun list(scope: Scope): Map<String, Meta> {
            val out = HashMap<String, Meta>()
            fun walk(dir: File, prefix: String) {
                for (file in dir.listFiles() ?: return) {
                    val path = prefix + file.name
                    if (file.isDirectory) { if (path !in UNWALKED_DIRS && scope.descends(path)) walk(file, "$path/") }
                    else if (scope.includes(path)) out[path] = Meta(file.length(), file.lastModified())
                }
            }
            walk(root, "")
            return out
        }
        override fun read(path: String): ByteArray = File(root, path).readBytes()
        override fun write(path: String, bytes: ByteArray): Meta {
            val file = File(root, path)
            file.parentFile?.mkdirs()
            val temp = File(file.parentFile, file.name + ".sync.tmp")
            try {
                temp.writeBytes(bytes)
                if (!temp.renameTo(file)) throw java.io.IOException("couldn't replace $path")
                return Meta(file.length(), file.lastModified())
            } finally {
                // ENOSPC must not leave a partial private temporary file.
                temp.delete()
            }
        }
        override fun delete(path: String) { File(root, path).delete() }
    }
}
