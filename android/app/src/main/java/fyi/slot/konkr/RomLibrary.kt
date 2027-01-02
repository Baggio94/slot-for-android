package fyi.slot.konkr

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import org.json.JSONArray
import org.json.JSONObject
import java.util.ArrayDeque
import java.util.HashSet
import java.util.Locale

/**
 * Read-only ROM discovery using the Storage Access Framework.
 * Only file names, small cartridge headers and opaque content URIs are read.
 * No commercial games, BIOS files, or writable access are requested or copied.
 */
internal object RomLibrary {
    /** Systems whose cart battery 3.0.0-rc3 learned (entries marked battery_v3). */
    private val BATTERY_V3 = setOf(Systems.WS, Systems.SMS, Systems.GG)

    /** A GBA Video's game code (M then three letters or digits), as
     *  slot_store::gba_video reads it: such a cart's CRC is read too. */
    internal fun gbaVideoCode(code: String): Boolean =
        code.length == 4 && code[0] == 'M' && code.drop(1).all { it in 'A'..'Z' || it in '0'..'9' }

    /** The CRC32 of a whole ROM, upper-case hex, read from a stream. */
    internal fun crc32(input: java.io.InputStream): String {
        val crc = java.util.zip.CRC32()
        val buffer = ByteArray(256 * 1024)
        while (true) {
            if (Thread.currentThread().isInterrupted) return ""
            val n = input.read(buffer)
            if (n < 0) break
            crc.update(buffer, 0, n)
        }
        return java.lang.Long.toHexString(crc.value).uppercase(java.util.Locale.ROOT).padStart(8, '0')
    }

    /**
     * The most carts a shelf holds (library.rs keeps the same bound). 5,000
     * left a 6,000-game folder with an empty shelf (issue #122). Each cart
     * costs about 1 KB of Java heap per copy of the index, and a scan holds
     * a few copies at once: 10,000 stays far below what ran the RG Rotate
     * out of memory with RomM's pages (2026-11-19).
     */
    internal const val MAX_ROMS = 10_000
    /** Files listed before reading: room for ZIPs and .bins that are not
     *  carts (other systems' ZIPs in folders with names slot. doesn't know). */
    private const val MAX_CANDIDATES = MAX_ROMS * 3
    private const val MAX_DIRECTORIES = 5000
    /** The saved index of MAX_ROMS carts, with long non-Latin names. */
    internal const val CACHE_MAX_BYTES = 32 * 1024 * 1024
    private const val MAX_DEPTH = 12

    internal data class ScanResult(val json: String, val count: Int, val truncated: Boolean)
    /** Ignore SAF iteration order, but never hide real additions/removals. */
    internal data class IndexEntry(
        val uri: String, val title: String, val filename: String, val platform: String,
        val code: String, val colorOnly: Boolean, val size: Long, val modified: Long,
        val gbTitle: String = "", val gbCode: String = "",
        val gbJapan: Boolean = false, val gbCgbFlag: Int = -1,
        // The cartridge type: a Rumble cart's or the Camera's shape.
        val gbMapper: Int = -1,
        // Read by nothing but sameIndex: a change to them is a new index.
        val homeTitle: String = "", val homeRegion: String = "",
        val homeBattery: Boolean = false, val homeMaker: String = "",
        val displayTitle: String = "",
        val neoSet: String = "",
        // A GBA Video is known by it: a new CRC is a new index.
        val crc: String = "",
        // An arcade game's parent or BIOS found, moved or gone.
        val arcadeParts: String = ""
    )
    internal fun equivalentEntries(left: List<IndexEntry>, right: List<IndexEntry>): Boolean {
        if (left.size != right.size) return false
        val a = left.associateBy { it.uri }
        val b = right.associateBy { it.uri }
        return a.size == left.size && b.size == right.size && a == b
    }
    internal fun indexEntries(json: String): List<IndexEntry> {
        val arr = JSONArray(json)
        require(arr.length() <= MAX_ROMS) { "ROM index exceeds bound" }
        return (0 until arr.length()).map { i ->
            val obj = arr.getJSONObject(i)
            IndexEntry(obj.getString("uri"), obj.optString("title"),
                obj.optString("filename"), obj.optString("platform"),
                obj.optString("code"), obj.optBoolean("color_only"),
                obj.optLong("size", -1), obj.optLong("modified", -1),
                obj.optString("gb_title"), obj.optString("gb_code"),
                obj.optBoolean("gb_japan"), obj.optInt("gb_cgb_flag", -1), obj.optInt("gb_mapper", -1),
                obj.optString("home_title"), obj.optString("home_region"),
                obj.optBoolean("home_battery"), obj.optString("home_maker"),
                obj.optString("display_title"), obj.optString("neo_set"), obj.optString("crc"),
                obj.optString("arcade_parts"))
        }
    }
    internal fun sameIndex(before: String, after: String): Boolean =
        equivalentEntries(indexEntries(before), indexEntries(after))
    /** [neoGeo]: in a Neo Geo folder (neogeo, or under one), where a .zip
     *  without a cartridge in it is a Neo Geo set. [arcade]: the arcade
     *  folder it is or is under (ArcadeSets.isFolder), or "": there, only
     *  the sets FinalBurn Neo knows are carts, the Neo Geo's and the
     *  arcade's. [cartridges]: in a cartridge system's own folder (snes,
     *  gba...), where a ZIP is never an arcade game. */
    private data class Directory(val id: String, val depth: Int, val folder: String,
                                 val neoGeo: Boolean = false, val arcade: String = "",
                                 val cartridges: Boolean = false,
                                 val superGrafx: Boolean = false)
    /** A cart file listed in the first pass, read in the second. */
    private data class Candidate(val id: String, val name: String, val extension: String,
                                 val size: Long, val modified: Long, val dir: Directory)

    /** Every cartridge of Systems.ROM_EXTENSIONS, and ZIPs holding one. */
    internal fun isSupportedRomExtension(extension: String): Boolean =
        extension.lowercase(Locale.ROOT).let { it == "zip" || it in Systems.ROM_EXTENSIONS }

    /**
     * Re-scan the selected tree, but avoid re-opening every ROM header when
     * its exact SAF URI, display name, size and last-modified time match our
     * previously persisted library index. Unknown provider metadata still
     * forces a real header read (never trust size=0 or modified=0).
     *
     * Two passes: the folders are listed first (progress reports the carts
     * found, total 0), then each cart is read (progress reports done/total).
     */
    fun scan(context: Context, treeUri: Uri, oldGamesJson: String? = null,
             progress: ((done: Int, total: Int) -> Unit)? = null,
             shouldContinue: () -> Boolean = { true }): ScanResult {
        val started = android.os.SystemClock.elapsedRealtime()
        fun checkActive() {
            if (!shouldContinue()) throw java.util.concurrent.CancellationException("ROM scan superseded")
        }
        val previous = previousEntries(context, treeUri, oldGamesJson)
        var headersRead = 0
        var headersReused = 0
        val resolver = context.contentResolver
        val rootId = DocumentsContract.getTreeDocumentId(treeUri)
        val pending = ArrayDeque<Directory>()
        val seen = HashSet<String>()
        // Search the user-selected SAF tree, including custom layouts, but
        // skip folders that ES-DE names after systems slot. does not run.
        // The ROM folder may be the Neo Geo's own ("primary:ROMs/neogeo").
        val rootName = rootId.substringAfterLast(':').substringAfterLast('/')
        val rootArcade = ArcadeSets.isFolder(rootName)
        pending.add(Directory(rootId, 0, "", neoGeoFolder(rootName) || rootArcade,
            if (rootArcade) rootName else "", cartridgeFolder(rootName), superGrafxFolder(rootName)))
        val arcadeSets = ArcadeSets.all(context)
        // Every arcade ZIP met, BIOS too: where a game finds its parent's.
        val arcadeZips = HashMap<String, ArrayList<ArcadeSets.Zip>>()
        val neoGeoZips = HashMap<String, ArrayList<ArcadeSets.Zip>>()
        val setRanks = HashMap<String, Int>()
        android.util.Log.i("Slot", "ROM scan scope: selected tree without other systems' folders")
        val games = JSONArray()
        var directories = 0
        var truncated = false
        val columns = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED
        )

        val found = ArrayList<Candidate>()
        val neoGeoBios = ArrayList<Pair<Uri, String>>()
        while (pending.isNotEmpty()) {
            checkActive()
            if (directories >= MAX_DIRECTORIES || found.size >= MAX_CANDIDATES) {
                truncated = true
                break
            }
            val dir = pending.removeFirst()
            if (!seen.add(dir.id)) continue
            directories++
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, dir.id)
            // Null means provider unavailable, not an empty ROM folder.
            val listing = resolver.query(children, columns, null, null, null)
                ?: throw java.io.IOException("SAF folder listing unavailable")
            listing.use { cursor ->
                val idIndex = cursor.getColumnIndexOrThrow(columns[0])
                val nameIndex = cursor.getColumnIndexOrThrow(columns[1])
                val mimeIndex = cursor.getColumnIndexOrThrow(columns[2])
                // Cloud/document providers may omit these optional columns.
                val sizeIndex = cursor.getColumnIndex(columns[3])
                val modifiedIndex = cursor.getColumnIndex(columns[4])
                while (cursor.moveToNext()) {
                    val id = cursor.getString(idIndex) ?: continue
                    val name = cursor.getString(nameIndex) ?: continue
                    val mime = cursor.getString(mimeIndex) ?: continue
                    if (name.startsWith(".")) continue
                    if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                        val arcadeHere = ArcadeSets.isFolder(name)
                        val arcade = dir.arcade.ifEmpty { if (arcadeHere) name else "" }
                        val aside = arcade.isNotEmpty() && name.lowercase(Locale.ROOT) in ArcadeSets.SIDE_FOLDERS
                        if (dir.depth < MAX_DEPTH && !aside && (arcadeHere || !ignoredDirectory(name))) {
                            pending.add(Directory(id, dir.depth + 1, name,
                                dir.neoGeo || neoGeoFolder(name) || arcade.isNotEmpty(), arcade,
                                dir.cartridges || cartridgeFolder(name),
                                dir.superGrafx || superGrafxFolder(name)))
                        }
                        continue
                    }

                    val extension = name.substringAfterLast('.', "").lowercase(Locale.ROOT)
                    if (!isSupportedRomExtension(extension) || !Systems.acceptsName(name)) continue
                    // neogeo.zip / aes.zip next to the games: the Neo Geo's BIOS.
                    if (Systems.isNeoGeoBios(name)) {
                        neoGeoBios += DocumentsContract.buildDocumentUriUsingTree(treeUri, id) to name
                        continue
                    }
                    if (extension == "zip" && !dir.cartridges) {
                        val set = ArcadeSets.setOf(name)
                        val known = arcadeSets[set]
                        if (known != null) {
                            val uri = DocumentsContract.buildDocumentUriUsingTree(treeUri, id).toString()
                            val rank = ArcadeSets.folderRank(dir.arcade.ifEmpty { dir.folder })
                            arcadeZips.getOrPut(set) { ArrayList(1) } += ArcadeSets.Zip(set, uri, dir.id, rank)
                            setRanks[uri] = rank
                            if (known.bios) continue
                        }
                    }
                    // An arcade folder holds games of machines FinalBurn Neo doesn't know too.
                    if (dir.arcade.isNotEmpty() && !ArcadeSets.isGame(arcadeSets, name) &&
                        (extension !in NEOGEO_FILES || !NeoGeoSets.isSet(context, name))) continue
                    // A Neo Geo set's ZIP: its own system's folder first.
                    if (extension == "zip" && NeoGeoSets.isSet(context, name)) {
                        val uri = DocumentsContract.buildDocumentUriUsingTree(treeUri, id).toString()
                        val rank = if (dir.neoGeo) -1 else ArcadeSets.folderRank(dir.arcade.ifEmpty { dir.folder })
                        val set = ArcadeSets.setOf(name)
                        neoGeoZips.getOrPut(set) { ArrayList(1) } += ArcadeSets.Zip(set, uri, dir.id, rank)
                        setRanks[uri] = rank
                    }
                    if (found.size >= MAX_CANDIDATES) {
                        truncated = true
                        break
                    }
                    val size = if (sizeIndex >= 0 && !cursor.isNull(sizeIndex))
                        cursor.getLong(sizeIndex) else -1L
                    val modified = if (modifiedIndex >= 0 && !cursor.isNull(modifiedIndex))
                        cursor.getLong(modifiedIndex) else -1L
                    found.add(Candidate(id, name, extension, size, modified, dir))
                }
            }
            progress?.invoke(found.size, 0)
        }
        for ((uri, name) in neoGeoBios) {
            try {
                if (BiosLibrary.stageFromRomFolder(context, uri, name))
                    android.util.Log.i("Slot", "Neo Geo BIOS staged from the ROM folder: $name")
            } catch (error: Exception) {
                android.util.Log.w("Slot", "Neo Geo BIOS $name not staged", error)
            }
        }
        val listedAt = android.os.SystemClock.elapsedRealtime()
        // Bound both open SAF streams and in-flight results. Keep listing
        // order deterministic, even when workers finish out of order.
        val readers = java.util.concurrent.Executors.newFixedThreadPool(RomReads.headerReaders(treeUri.toString())) { task ->
            Thread(task, "slot-rom-header").apply { isDaemon = true }
        }
        try {
            var index = 0
            while (index < found.size) {
                checkActive()
                if (games.length() >= MAX_ROMS) { truncated = true; break }
                val end = minOf(found.size, index + 8)
                val jobs = (index until end).map { i ->
                    readers.submit<ReadEntry?> {
                        checkActive()
                        val (id, name, extension, size, modified, dir) = found[i]
                        val uri = DocumentsContract.buildDocumentUriUsingTree(treeUri, id)
                        readEntry(context, uri, name, extension, size, modified,
                            dir.folder, previous[uri.toString()], dir.neoGeo, dir.arcade.isNotEmpty(), dir.superGrafx,
                            dir.cartridges)
                    }
                }
                for (job in jobs) {
                    checkActive()
                    if (games.length() >= MAX_ROMS) { truncated = true; break }
                    // A worker that saw the scan superseded reports it as a
                    // superseded scan, not as a failed one.
                    val read = try { job.get() } catch (error: java.util.concurrent.ExecutionException) {
                        throw (error.cause as? java.util.concurrent.CancellationException) ?: error
                    }
                    index++
                    progress?.invoke(index, found.size)
                    if (read != null) {
                        if (read.reused) headersReused++ else headersRead++
                        games.put(read.game)
                    }
                }
            }
        } finally { readers.shutdownNow() }
        val readAt = android.os.SystemClock.elapsedRealtime()
        progress?.invoke(found.size, found.size)
        // A partial read never removes a cart: the carts of the last index
        // this scan didn't reach stay, after the ones it found (issue #122:
        // a fresh install used to keep its empty shelf instead).
        var kept = 0
        if (truncated) {
            val listed = HashSet<String>(games.length() * 2)
            for (i in 0 until games.length()) listed.add(games.getJSONObject(i).optString("uri"))
            for ((uri, old) in previous) {
                if (games.length() >= MAX_ROMS) break
                if (uri in listed) continue
                games.put(old)
                kept++
            }
        }
        // An arcade or Neo Geo game once, whatever the folders it is in, with
        // where its parent's (and an arcade board's) ZIPs are.
        val folderOf = HashMap<String, String>()
        for (zips in arcadeZips.values + neoGeoZips.values) for (zip in zips) folderOf[zip.uri] = zip.folder
        val listedGames = (0 until games.length()).map { games.getJSONObject(it) }
        val once = ArcadeSets.oncePerSet(listedGames) { setRanks[it] ?: Int.MAX_VALUE }
        while (games.length() > 0) games.remove(games.length() - 1)
        for (game in once) {
            if (game.optString("platform") == Systems.ARCADE) game.put("arcade_parts", ArcadeSets.parts(arcadeSets,
                ArcadeSets.setOf(game.optString("filename")), folderOf[game.optString("uri")].orEmpty(), arcadeZips))
            else if (game.optString("platform") == Systems.NEOGEO) NeoGeoSets.needs(context, game.optString("filename"))
                .takeIf { it.isNotEmpty() }?.let { needs -> game.put("arcade_parts", ArcadeSets.parts(needs,
                    folderOf[game.optString("uri")].orEmpty(), neoGeoZips)) }
            games.put(game)
        }
        android.util.Log.i("Slot", "ROM scan: $directories folders, ${games.length()} carts, " +
            "headers read=$headersRead, reused=$headersReused" +
            (if (truncated) ", partial (limit reached; $kept earlier carts kept)" else ""))
        val json = games.toString()
        android.util.Log.i("Slot", "ROM scan timings: listing/cache=${listedAt-started}ms, headers=${readAt-listedAt}ms, index=${android.os.SystemClock.elapsedRealtime()-readAt}ms")
        return ScanResult(json, games.length(), truncated)
    }

    /** The last index's carts by URI, in its order. In its own function so
     *  the index's text is gone before the scan builds the new one (memory:
     *  issue #122 raised the bound). A bad cache only costs speed. */
    private fun previousEntries(context: Context, treeUri: Uri,
                                oldGamesJson: String?): LinkedHashMap<String, JSONObject> {
        val previous = LinkedHashMap<String, JSONObject>()
        val cachedJson = oldGamesJson ?: try {
            val cache = java.io.File(context.filesDir, "rom-library-cache-v1.json")
            if (cache.length() > CACHE_MAX_BYTES) null
            else JSONObject(cache.readText(Charsets.UTF_8)).let { meta ->
                if (meta.optInt("schema") == 1 &&
                    meta.optString("root") == treeUri.toString())
                    meta.optJSONArray("games")?.toString()
                else null
            }
        } catch (_: Exception) { null }
        if (cachedJson != null) {
            try {
                val cached = JSONArray(cachedJson)
                for (index in 0 until cached.length().coerceAtMost(MAX_ROMS)) {
                    val entry = cached.optJSONObject(index) ?: continue
                    val uri = entry.optString("uri")
                    if (uri.startsWith("content://")) previous[uri] = entry
                }
            } catch (_: Exception) {
                // Bad cache affects speed only; discovery still reads headers.
            }
        }
        return previous
    }

    /** One cart as the index keeps it, and whether its header came from
     *  the old index. Null when the file is not a cart slot. runs. */
    private class ReadEntry(val game: JSONObject, val reused: Boolean)

    private fun readEntry(context: Context, fileUri: Uri, name: String, extension: String,
                          size: Long, modified: Long, folder: String,
                          old: JSONObject?, neoGeo: Boolean = false,
                          arcade: Boolean = false,
                          superGrafx: Boolean = superGrafxFolder(folder),
                          cartridges: Boolean = cartridgeFolder(folder)): ReadEntry? {
        val resolver = context.contentResolver
        // neogeo.zip and aes.zip are the Neo Geo's BIOS (BiosLibrary), not games.
        if (Systems.isNeoGeoBios(name)) return null
        // Keep the shelf title identical to the RetroArch save basename.
        val title = Systems.titleOf(name).trim().take(200)
        if (title.isEmpty()) return null
        val uriText = fileUri.toString()
        val arcadeSets = ArcadeSets.all(context)
        val arcadeGame = !cartridges && ArcadeSets.isGame(arcadeSets, name)
        fun arcadeEntry(reused: Boolean) =
            ReadEntry(arcadeCart(arcadeSets, name, title, uriText, size, modified), reused)
        // Its name says it in an arcade or Neo Geo folder; elsewhere only a
        // ZIP with no cartridge in it is one (below).
        if (arcadeGame && (arcade || neoGeo)) return arcadeEntry(old != null)
        if (extension == "zip" && arcadeSets[ArcadeSets.setOf(name)]?.bios == true && !cartridges) return null
        if (arcadeGame && old?.optString("platform") == Systems.ARCADE &&
            canReuseHeader(old.optString("title"), old.optLong("size", -1), old.optLong("modified", -1),
                title, size, modified)) return arcadeEntry(true)
        val reuse = old != null && canReuseHeader(
            old.optString("title"), old.optLong("size", -1),
            old.optLong("modified", -1), title, size, modified) &&
            // Old indexes lack the GB header metadata used by
            // Cart Studio. Read only 0x150 bytes once to migrate.
            // Older ones also lack whether a GB/GBA cart has a
            // battery (2026-11): read once more to learn it.
            (old.has("home_battery") && (old.optString("platform") == "GBA" ||
                old.has("gb_cgb_flag") || old.has("home_maker"))) &&
            // 3.5.0 learns the Game Boy carts' type, for the shape of the
            // bigger ones: their older entries are read once more.
            (!old.has("gb_cgb_flag") || old.has("gb_mapper")) &&
            // 3.0.0-rc3 learns the WonderSwan's, Master System's and Game
            // Gear's batteries: their older entries are read once more.
            (old.optString("platform") !in BATTERY_V3 || old.has("battery_v3")) &&
            // A GBA cart with a GBA Video's M code is read once more for
            // its CRC (3.5.0): only known GBA Video dumps are videos. So is
            // one whose reading was cut short.
            !(old.optString("platform") == "GBA" && gbaVideoCode(old.optString("code")) && old.optString("crc").isEmpty()) &&
            (!Systems.isHome(if (extension == "zip") old.optString("rom_ext") else extension) ||
                old.optBoolean("header_v2"))
        // ZIP archives remain a single shelf cartridge identified
        // by the ZIP's SAF URI and filename. Resolve the embedded
        // ROM header/extension only on cache misses.
        val zipped = extension == "zip"
        // A Neo Geo set is known by its first chip (RomSource.NeoGeoSet), or
        // in a Neo Geo folder as a ZIP with no cartridge in it.
        val neoGeoSet = RomSource.Header(Systems.NEOGEO_SET, ByteArray(0))
        val zipHeader = if (zipped && !reuse && arcade) neoGeoSet
        else if (zipped && !reuse) {
            try {
                resolver.openInputStream(fileUri)?.use { input ->
                    RomSource.inspectWithBattery(input, name)
                }
            } catch (_: RomSource.NeoGeoSet) {
                if (arcadeGame) return arcadeEntry(false)
                neoGeoSet
            } catch (error: IllegalArgumentException) {
                if (arcadeGame) return arcadeEntry(false)
                if (neoGeo) neoGeoSet else {
                    android.util.Log.w("Slot",
                        "Skipping unsupported/corrupt cartridge ZIP: " + name.take(80), error)
                    null
                }
            } catch (error: Exception) {
                android.util.Log.w("Slot",
                    "Skipping unsupported/corrupt cartridge ZIP: " +
                        name.take(80), error)
                null
            }
        } else null
        if (zipped && !reuse && zipHeader == null) return null
        val embeddedExtension = zipHeader?.extension
            ?: if (zipped) old?.optString("rom_ext")?.takeIf { it.isNotEmpty() }
                ?: when (old?.optString("platform")) {
                "GBA" -> "gba"
                "GBC" -> "gbc"
                else -> "gb"
            } else extension
        val gba = embeddedExtension == "gba"
        val home = Systems.isHome(embeddedExtension)
        var homeHeader = Systems.HomeHeader("", "", false)
        var code: String
        var crc = ""
        var colorOnly: Boolean
        var platform: String
        var gbTitle = ""
        var gbCode = ""
        var gbJapan = false
        var gbCgbFlag = -1
        var gbMapper = -1
        if (reuse) {
            code = old.optString("code")
            crc = old.optString("crc")
            colorOnly = old.optBoolean("color_only")
            platform = old.optString("platform")
            gbTitle = old.optString("gb_title")
            gbCode = old.optString("gb_code")
            gbJapan = old.optBoolean("gb_japan")
            gbCgbFlag = old.optInt("gb_cgb_flag", -1)
            gbMapper = old.optInt("gb_mapper", -1)
            homeHeader = Systems.HomeHeader(old.optString("home_title"),
                old.optString("home_region"), old.optBoolean("home_battery"),
                old.optString("home_maker"))
        } else {
            val header = zipHeader?.bytes
                ?: cartridgeHeader(context, fileUri, Systems.headerBytes(embeddedExtension))
            // A .bin is a Mega Drive cart only with a SEGA header.
            // An arcade set's chips are often .bin files too.
            if (!Systems.acceptsHeader(embeddedExtension, header)) return if (arcadeGame) arcadeEntry(false) else null
            if (home) homeHeader = Systems.homeHeader(embeddedExtension, header, name)
            // The WonderSwan's save type is in the footer, at the ROM's end.
            if (Systems.platformFor(embeddedExtension) == Systems.WS) {
                homeHeader = homeHeader.copy(battery = zipHeader?.battery ?: wsBattery(context, fileUri, name))
            } else if (gba) {
                homeHeader = Systems.HomeHeader("", "", zipHeader?.battery ?: try {
                    resolver.openInputStream(fileUri)?.use { input ->
                        RomSource.useRom(input, name) { rom, _ -> Systems.gbaBattery(rom) }
                    } ?: false
                } catch (_: Exception) { false })
            } else if (!home) homeHeader = Systems.HomeHeader("", "", Systems.gbBattery(header))
            // Use the exact Nintendo GB header fields read by
            // Cart Studio's automatic shell selector. Never infer
            // colours from the ROM filename or download artwork.
            if (!gba && !home && header.size >= 0x14b) {
                gbTitle = String(header, 0x134, 11, Charsets.US_ASCII)
                    .substringBefore('\u0000').trim()
                gbCode = String(header, 0x13f, 4, Charsets.US_ASCII)
                    .takeIf { value -> value.all { it in 'A'..'Z' || it in '0'..'9' } }
                    ?: ""
                gbJapan = header[0x14a].toInt() == 0
                gbCgbFlag = header[0x143].toInt() and 0xff
                gbMapper = header[0x147].toInt() and 0xff
            }
            code = if (gba && header.size >= 0xb0) {
                String(header, 0xac, 4, Charsets.US_ASCII)
                    .takeIf { it.all { c -> c in 'A'..'Z' || c in '0'..'9' } }
                    ?: ""
            } else ""
            // Whether an M code is a GBA Video's is told by the ROM's CRC
            // (slot_store::gba_video): read for those carts only.
            if (gba && gbaVideoCode(code)) crc = try {
                resolver.openInputStream(fileUri)?.use { input ->
                    RomSource.useRom(input, name) { rom, _ -> crc32(rom) }
                } ?: ""
            } catch (_: Exception) { "" }
            colorOnly = !gba && !home && (embeddedExtension == "gbc" ||
                (header.size > 0x143 && (header[0x143].toInt() and 0xff) == 0xc0))
            val container = folder.lowercase(Locale.ROOT)
            val gbColor = !gba && !home && (embeddedExtension == "gbc" || colorOnly ||
                container == "gbc" || container == "game boy color")
            platform = when {
                home -> Systems.platformFor(embeddedExtension)!!
                gba -> "GBA"
                gbColor -> "GBC"
                else -> "GB"
            }
        }
        // A cart with no region in its name or header: the region of the dump
        // the label search recognised it as (a Famicom cart for Argus.nes).
        if (home && homeHeader.region.isEmpty()) {
            DumpRegions.of(context, uriText, size, modified).takeIf { it.isNotEmpty() }
                ?.let { homeHeader = homeHeader.copy(region = it) }
        }
        val game = JSONObject()
            .put("title", title)
            .put("filename", name)
            .put("platform", platform)
            .put("uri", uriText)
            .put("code", code)
            .put("color_only", colorOnly)
            .apply { if (gba && gbaVideoCode(code)) put("crc", crc) }
            .put("size", size)
            .put("modified", modified)
        // A Neo Geo set's real name, its file keeping the set's (FinalBurn
        // Neo needs it): "Metal Slug" for mslug.zip.
        if (platform == Systems.NEOGEO) {
            NeoGeoSets.title(context, name).takeIf { it.isNotEmpty() }?.let { game.put("display_title", it) }
            // The set pairs a .zip and a .neo of one game in one cart.
            game.put("neo_set", NeoGeoSets.setOf(context, name))
            // A version's ZIP reads its original's too: the scan says where.
            NeoGeoSets.needs(context, name).takeIf { it.isNotEmpty() }
                ?.let { game.put("arcade_parts", ArcadeSets.parts(it, "", emptyMap())) }
        }
        if (home) {
            // The home console shells, labels and battery read
            // these; rom_ext lets a cached ZIP keep its system. A HuCard in
            // a SuperGrafx folder is a SuperGrafx game (No-Intro names them
            // .pce): "sgx" gives it Beetle PCE (Core::imposed_by).
            game.put("rom_ext", superGrafxCart(embeddedExtension, superGrafx))
                .put("home_title", homeHeader.title)
                .put("home_region", homeHeader.region)
                .put("home_battery", homeHeader.battery)
                .put("home_maker", homeHeader.maker)
                .put("battery_v3", true)
                .put("header_v2", true)
        } else {
            // GB/GBC/GBA: the board shows a battery only for a
            // cart that keeps its save on one.
            game.put("home_battery", homeHeader.battery)
        }
        if (!home && !gba) {
            game.put("gb_title", gbTitle)
                .put("gb_code", gbCode)
                .put("gb_japan", gbJapan)
                .put("gb_cgb_flag", gbCgbFlag)
                .put("gb_mapper", gbMapper)
        }
        return ReadEntry(game, reuse)
    }

    /** An arcade game's cart: known by its ZIP's name alone, never opened.
     *  Its title is the list's, its saves keep the set's name. */
    internal fun arcadeCart(sets: Map<String, ArcadeSets.Entry>, name: String, title: String, uri: String,
                            size: Long, modified: Long): JSONObject {
        val entry = sets.getValue(ArcadeSets.setOf(name))
        return JSONObject()
            .put("title", title)
            .put("filename", name)
            .put("platform", Systems.ARCADE)
            .put("uri", uri)
            .put("code", "")
            .put("color_only", false)
            .put("size", size)
            .put("modified", modified)
            .put("display_title", ArcadeSets.shelfTitle(entry))
            .put("arcade_board", entry.driver)
            .put("arcade_parts", ArcadeSets.parts(sets, ArcadeSets.setOf(name), "", emptyMap()))
            .put("rom_ext", Systems.NEOGEO_SET)
            .put("home_title", "").put("home_region", "").put("home_battery", false).put("home_maker", "")
            .put("battery_v3", true).put("header_v2", true)
    }

    /** A file slot. just saved in the ROM folder (RomM): its folder's name
     *  ("" for the ROM folder itself), as a scan would see it. */
    internal data class SavedFile(val uri: Uri, val folder: String,
                                  val label: java.io.File? = null, val labelPlatform: String = "")

    /** Whether slot. plays a file of this name: a cart, not a BIOS. */
    fun plays(name: String): Boolean = isSupportedRomExtension(name.substringAfterLast('.', "")) &&
        Systems.acceptsName(name) && !Systems.isNeoGeoBios(name)

    /** One file a frontend handed over, as a scan reads the ROM folder's:
     *  [folders] the ones it is in, from the storage's top. */
    fun handed(context: Context, file: Uri, name: String, folders: List<String>, size: Long, modified: Long): JSONObject? {
        val extension = name.substringAfterLast('.', "").lowercase(Locale.ROOT)
        val set = extension in NEOGEO_FILES && NeoGeoSets.isSet(context, name)
        val arcade = folders.any(ArcadeSets::isFolder)
        if (arcade && !set && !ArcadeSets.isGame(ArcadeSets.all(context), name)) return null
        return readEntry(context, file, name, extension, size, modified, folders.lastOrNull().orEmpty(), null,
            neoGeo = set || folders.any(::neoGeoFolder), arcade = arcade,
            superGrafx = folders.any(::superGrafxFolder), cartridges = folders.any(::cartridgeFolder))?.game
    }

    /** The URI a scan gives this file, whatever form its provider gave. */
    fun indexUri(treeUri: Uri, file: Uri): Uri =
        DocumentsContract.buildDocumentUriUsingTree(treeUri, DocumentsContract.getDocumentId(file))

    /**
     * The index with files slot. just saved added to it, read the way a scan
     * reads them, so the next scan finds the same index. No folder listing.
     * Null when it can't be done safely (no index, a file unreadable or not a
     * cart): the caller scans the folder instead.
     */
    fun withSavedFiles(context: Context, treeUri: Uri, gamesJson: String,
                       files: List<SavedFile>): String? {
        val resolver = context.contentResolver
        val columns = arrayOf(
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED
        )
        val added = ArrayList<JSONObject>()
        // RomM's games arrive one by one, each add naming them all: those
        // already in the index aren't read again (each read was the whole
        // file, RetroPup's 18 games took seconds per add).
        val known = JSONArray(gamesJson).let { games ->
            (0 until games.length()).mapNotNullTo(HashSet()) { games.optJSONObject(it)?.optString("uri") }
        }
        for (file in files) {
            val fileUri = indexUri(treeUri, file.uri)
            if (fileUri.toString() in known) continue
            val (name, size, modified) = resolver.query(fileUri, columns, null, null, null)?.use { c ->
                if (!c.moveToFirst()) return null
                val name = c.getString(c.getColumnIndexOrThrow(columns[0])) ?: return null
                // Providers may leave these out, as in a scan.
                val sizeIndex = c.getColumnIndex(columns[1])
                val modifiedIndex = c.getColumnIndex(columns[2])
                Triple(name,
                    if (sizeIndex >= 0 && !c.isNull(sizeIndex)) c.getLong(sizeIndex) else -1L,
                    if (modifiedIndex >= 0 && !c.isNull(modifiedIndex)) c.getLong(modifiedIndex) else -1L)
            } ?: return null
            if (name.startsWith(".")) return null
            val extension = name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            if (!isSupportedRomExtension(extension) || !Systems.acceptsName(name)) return null
            added += readEntry(context, fileUri, name, extension, size, modified,
                file.folder, null, neoGeoFolder(file.folder), ArcadeSets.isFolder(file.folder))?.game ?: return null
        }
        return mergeGames(gamesJson, added)
    }

    /** The index with these carts in it, each replacing the one at its URI.
     *  Null past the shelf's bound. */
    internal fun mergeGames(gamesJson: String, added: List<JSONObject>): String? {
        val old = JSONArray(gamesJson)
        val replaced = added.mapTo(HashSet()) { it.optString("uri") }
        val games = JSONArray()
        for (i in 0 until old.length()) {
            val game = old.optJSONObject(i) ?: continue
            if (game.optString("uri") !in replaced) games.put(game)
        }
        for (game in added) games.put(game)
        return if (games.length() > MAX_ROMS) null else games.toString()
    }

    /** Only stable nonzero provider metadata permits skipping a header read. */
    internal fun canReuseHeader(oldTitle: String?, oldSize: Long, oldModified: Long,
                                title: String, size: Long, modified: Long): Boolean =
        oldTitle == title && size > 0 && modified > 0 &&
            oldSize == size && oldModified == modified

    /** A folder of Neo Geo games, by an ES-DE name of the system's. */
    private fun neoGeoFolder(name: String): Boolean =
        Systems.row(Systems.NEOGEO)?.folders?.contains(name.lowercase(Locale.ROOT)) == true

    /** A folder named after a cartridge system slot. plays. */
    private fun cartridgeFolder(name: String): Boolean {
        val lower = name.lowercase(Locale.ROOT)
        return Systems.TABLE.any { lower in it.folders && it.platform != Systems.NEOGEO && it.platform != Systems.ARCADE }
    }

    private val NEOGEO_FILES = setOf("zip", "neo")

    /** ES-DE's SuperGrafx folder (RomM's SuperGrafx games go there). */
    private fun superGrafxFolder(name: String): Boolean = name.equals("supergrafx", ignoreCase = true)

    /** The cart's extension as the shelf keeps it: a .pce in a SuperGrafx
     *  folder is a SuperGrafx game. */
    internal fun superGrafxCart(extension: String, superGrafx: Boolean): String =
        if (superGrafx && extension == "pce") "sgx" else extension

    private fun ignoredDirectory(name: String): Boolean {
        val lower = name.lowercase(Locale.ROOT)
        return lower in IGNORED_DIRECTORIES || lower in OTHER_SYSTEM_DIRECTORIES
    }

    internal val IGNORED_DIRECTORIES = setOf(
        "bios", "saves", "savestates", "states", "screenshots", "videos",
        "themes", "media", "images", "artwork", "covers", "system volume information",
        // ES-DE's scraped media, gamelists and its own folder: never ROMs.
        "downloaded_media", "gamelists", "manuals", "es-de"
    )

    /**
     * ES-DE ROM folder names of systems slot. does not run (the ES-DE
     * convention most handheld setups follow). Their folders can hold
     * thousands of files, and listing them through SAF is most of a scan's
     * time. Our own systems' folders (gb, gbc, gba, sgb, nes, famicom, snes,
     * sfc, snesna, megadrive, megadrivejp, genesis, mastersystem, gamegear, ngp, ngpc,
     * wonderswan, wonderswancolor, neogeo, pcengine, tg16, supergrafx...), the arcade's
     * (ArcadeSets.isFolder) and any folder with an
     * unknown name are still searched, so custom layouts keep working.
     */
    internal val OTHER_SYSTEM_DIRECTORIES = setOf(
        "3do", "adam", "ags", "amiga", "amiga1200", "amiga600", "amigacd32", "amstradcpc",
        "android", "apple2", "apple2gs", "arcadia", "archimedes", "arduboy",
        "astrocde", "atari2600", "atari5200", "atari7800", "atari800", "atarijaguar",
        "atarijaguarcd", "atarist", "atarixe", "atomiswave", "bbcmicro", "c64",
        "cdimono1", "cdtv", "chailove", "channelf", "coco", "colecovision",
        "crvision", "daphne", "desktop", "doom", "dos",
        "dragon32", "dreamcast", "easyrpg", "electron", "emulators", "epic",
        "fds", "flash", "fm7", "fmtowns", "fpinball", "gamate", "gameandwatch", "gamecom",
        "gc", "gmaster", "gx4000", "intellivision", "j2me", "kodi", "laserdisc",
        "lcdgames", "lowresnx", "lutro", "macintosh",
        "megacd", "megacdjp", "megaduck", "mess", "model2", "model3", "moto", "msx", "msx1",
        "msx2", "msxturbor", "mugen", "multivision", "n3ds", "naomi",
        "naomi2", "naomigd", "nds", "neogeocd", "neogeocdjp", "ngage",
        "odyssey2", "openbor", "oric", "palm", "pc", "pc88", "pc98", "pcarcade",
        "pcenginecd", "pcfx", "plus4", "ports", "ps2", "ps3",
        "ps4", "psp", "psvita", "psx", "pv1000", "quake", "samcoupe", "saturn", "saturnjp",
        "scummvm", "scv", "segacd", "sg-1000",
        "solarus", "spectravideo", "steam", "stv", "supervision", "supracan",
        "switch", "symbian", "tanodragon", "tg-cd", "ti99", "tic80", "to8", "trs-80",
        "uzebox", "vectrex", "vic20", "videopac", "virtualboy", "vpinball", "vsmile",
        "wasm4", "wii", "wiiu", "windows", "windows3x", "windows9x",
        "x1", "x68000", "xbox", "xbox360", "zmachine", "zx81", "zxnext",
        "zxspectrum"
    )

    private fun wsBattery(context: Context, fileUri: Uri, name: String): Boolean {
        // Local SAF documents are usually seekable. A pipe/cloud provider
        // may not be: retain the bounded stream fallback.
        try {
            context.contentResolver.openFileDescriptor(fileUri, "r")?.use { fd ->
                val length = fd.statSize
                if (length in 10..RomSource.MAX_ROM_BYTES) {
                    java.io.FileInputStream(fd.fileDescriptor).use { input ->
                        input.channel.position(length - 10)
                        return Systems.wsBattery(input)
                    }
                }
            }
        } catch (_: Exception) { }
        return try {
            context.contentResolver.openInputStream(fileUri)?.use { input ->
                RomSource.useRom(input, name) { rom, _ -> Systems.wsBattery(rom) }
            } ?: false
        } catch (_: Exception) { false }
    }

    private fun cartridgeHeader(context: Context, fileUri: Uri, length: Int): ByteArray {
        return try {
            context.contentResolver.openInputStream(fileUri)?.use { stream ->
                val header = ByteArray(length)
                var n = 0
                while (n < header.size) {
                    val bytes = stream.read(header, n, header.size - n)
                    if (bytes <= 0) break
                    n += bytes
                }
                header.copyOf(n)
            } ?: byteArrayOf()
        } catch (_: Exception) {
            byteArrayOf()
        }
    }
}
