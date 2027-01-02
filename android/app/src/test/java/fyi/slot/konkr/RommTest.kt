package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.assertNull
import org.junit.Test

class RommTest {
    @Test
    fun serverAddressesGetTheirScheme() {
        assertEquals("http://192.168.1.20:8080", Romm.normalizeServer(" 192.168.1.20:8080/ "))
        assertEquals("http://nas:8080", Romm.normalizeServer("nas:8080"))
        assertEquals("http://romm.local", Romm.normalizeServer("romm.local"))
        assertEquals("https://romm.example.com", Romm.normalizeServer("romm.example.com"))
        assertEquals("https://romm.example.com/sub", Romm.normalizeServer("romm.example.com/sub/api/"))
        assertEquals("http://romm.example.com", Romm.normalizeServer("http://romm.example.com"))
        assertNull(Romm.normalizeServer(""))
        assertNull(Romm.normalizeServer("ftp://romm.example.com"))
        assertNull(Romm.normalizeServer("my server"))
    }

    @Test
    fun rommSlugsAreSlotsSystems() {
        assertEquals(Systems.GBA, Romm.platformOf("gba"))
        assertEquals(Systems.NES, Romm.platformOf("famicom"))
        assertEquals(Systems.SNES, Romm.platformOf("sfam"))
        assertEquals(Systems.MD, Romm.platformOf("genesis"))
        assertNull(Romm.platformOf("psx"))
    }

    @Test
    fun eachSystemGoesToItsEsDeFolder() {
        assertEquals("gba", Romm.folderNames("gba", Systems.GBA).first())
        assertEquals("megadrive", Romm.folderNames("genesis", Systems.MD).first())
        assertEquals(listOf("famicom", "nes"), Romm.folderNames("famicom", Systems.NES))
        assertEquals("snes", Romm.folderNames("snes", Systems.SNES).first())
    }

    @Test
    fun headersAreReadAsTheShelfReadsThem() {
        val gb = ByteArray(0x150)
        "POKEMON YEL".toByteArray().copyInto(gb, 0x134)
        "BYTE".toByteArray().copyInto(gb, 0x13f)
        gb[0x143] = 0x80.toByte()
        gb[0x14a] = 1
        gb[0x147] = 0x1e
        val header = Romm.parseHeader(Systems.GBC, gb)!!
        assertEquals("POKEMON YEL", header.gbTitle)
        assertEquals("BYTE", header.gbCode)
        assertEquals(0x80, header.gbCgbFlag)
        assertEquals(0x1e, header.gbMapper)
        assertFalse(header.gbJapan)
        val gba = ByteArray(0x150)
        "AXVE".toByteArray().copyInto(gba, 0xac)
        assertEquals("AXVE", Romm.parseHeader(Systems.GBA, gba)!!.code)
        assertNull(Romm.parseHeader(Systems.GB, ByteArray(16)))
    }

    @Test
    fun onlyGameBoyFilesBareOrZippedHaveAHeaderRead() {
        fun game(file: String, platform: String) = Romm.Game(1, platform, "gb", file, file, 1, "")
        assertTrue(Romm.wantsHeader(game("Tetris (World).gb", Systems.GB)))
        assertTrue(Romm.wantsHeader(game("Tetris (World).zip", Systems.GB)))
        assertFalse(Romm.wantsHeader(game("Tetris (World).7z", Systems.GB)))
        assertFalse(Romm.wantsHeader(game("Sonic (USA).md", Systems.MD)))
    }

    @Test
    fun theArtSetNamesMatchAsTheCarouselDoes() {
        val catalog = OfficialArtMatcher.Catalog.fromNames(Systems.GBA, mapOf(
            "11111111" to "Apotris (World) (v3.4.5)",
            "22222222" to "Apotris (World) (v4.1.0)",
            "33333333" to "Advance Wars (USA)",
            "44444444" to "Advance Wars (Europe)",
        ))
        assertEquals("22222222", OfficialArtMatcher.fromCatalog(Systems.GBA,
            "Apotris (Ultimate Remix Soundpack) (Tudd) (v1.1) (Aftermarket)", ByteArray(0), catalog) { it })
        assertEquals("33333333", OfficialArtMatcher.fromCatalog(Systems.GBA,
            "Advance Wars (USA) (Rev 1)", ByteArray(0), catalog) { it })
    }

    private fun zipOf(name: String, rom: ByteArray, stored: Boolean): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        java.util.zip.ZipOutputStream(out).use { zip ->
            val entry = java.util.zip.ZipEntry(name)
            if (stored) {
                entry.method = java.util.zip.ZipEntry.STORED
                entry.size = rom.size.toLong()
                entry.compressedSize = rom.size.toLong()
                entry.crc = java.util.zip.CRC32().apply { update(rom) }.value
            }
            zip.putNextEntry(entry)
            zip.write(rom)
            zip.closeEntry()
        }
        return out.toByteArray()
    }

    @Test
    fun aZippedGamesHeaderIsReadFromTheZipsFirstBytes() {
        val rom = ByteArray(256 * 1024) { (it * 31 % 251).toByte() }
        "POKEMON YEL".toByteArray().copyInto(rom, 0x134)
        rom[0x143] = 0x80.toByte()
        for (stored in listOf(false, true)) {
            val zip = zipOf("Pokemon Yellow (USA).gbc", rom, stored)
            val head = Romm.zipHead(zip.copyOf(minOf(zip.size, 16 * 1024)))!!
            assertEquals(0x150, head.size)
            assertEquals("POKEMON YEL", Romm.parseHeader(Systems.GBC, head)!!.gbTitle)
        }
        assertNull(Romm.zipHead(zipOf("readme.txt", rom, false).copyOf(16 * 1024)))
        assertNull(Romm.zipHead(ByteArray(64)))
    }

    @Test
    fun pairingCodesGetTheirDash() {
        assertEquals("ABC", Romm.formatPairingCode("abc", grew = true))
        assertEquals("ABCD-", Romm.formatPairingCode("abcd", grew = true))
        assertEquals("ABCD", Romm.formatPairingCode("ABCD", grew = false))
        assertEquals("ABCD-E", Romm.formatPairingCode("ABCD-e", grew = true))
        assertEquals("ABCD-EFGH", Romm.formatPairingCode("abcdefghij", grew = true))
        assertNull(Romm.formatPairingCode("rmm_abc", grew = true))
        assertNull(Romm.formatPairingCode("rm", grew = true))
    }

    @Test
    fun hacksAndOtherRegionsWearTheirGamesLabel() {
        val names = mapOf(
            "00000001" to "Castlevania - Aria of Sorrow (USA)",
            "00000002" to "Castlevania - Aria of Sorrow (Europe) (En,Fr,De)",
            "00000003" to "Castlevania (USA)",
            "00000004" to "Super Mario World (USA)",
            "00000005" to "Super Mario World (Europe) (Rev 1)",
            "00000006" to "Crash Bandicoot XS (Europe) (En,Fr,De,Es,It,Nl)",
        )
        val catalog = OfficialArtMatcher.Catalog.fromNames(Systems.GBA, names)
        val byName = names.entries.associate { it.value.lowercase() to it.key }
        val keys = catalog.entries.map { it.titleKey }.filter { it.split(' ').size >= 2 }
            .distinct().sortedByDescending { it.length }
        fun crc(title: String) = ArtNames.match(Systems.GBA, title, byName, catalog, keys)
        assertEquals("00000002", crc("Castlevania - Aria of Sorrow (Europe) (En,Fr,De)"))
        assertEquals("00000001", crc("Castlevania - Aria of Sorrow (USA) (Recolor) (JonataGuitar) (v1.2)"))
        assertEquals("00000001", crc("Castlevania - Aria of Sorrow (Subset - Bonus)"))
        assertEquals("00000001", crc("Castlevania - Aria of Sorrow Reprise (Hack)"))
        assertNull(crc("Castlevania - Maria of Sorrow (Simple HUD) (Hack)"))
        assertEquals("00000004", crc("SMW - Grand Poo World 3 (Barbarian) (Hack)"))
        assertEquals("00000006", crc("Crash Bandicoot XS (USA)"))
        assertNull(crc("Celeste Classic (World) (v1.2) (Aftermarket)"))
    }

    @Test
    fun aServerThatNeverAnswersCostsTheLaunchOnlyItsBudget() {
        // RomM at home, the handheld elsewhere: the connection is taken,
        // nothing ever comes back (beta37).
        java.net.ServerSocket(0, 50, java.net.InetAddress.getLoopbackAddress()).use { silent ->
            val url = "http://127.0.0.1:${silent.localPort}/api/platforms"
            val started = System.nanoTime()
            val failed = try {
                Romm.within(300) { Romm.open(url, "GET", null).responseCode }
                false
            } catch (_: java.net.SocketTimeoutException) {
                true
            }
            val took = (System.nanoTime() - started) / 1_000_000
            assertTrue(failed)
            assertTrue("took ${took}ms", took < 2_000)
        }
    }

    @Test
    fun withoutABudgetTheUsualTimeoutsStay() {
        java.net.ServerSocket(0, 50, java.net.InetAddress.getLoopbackAddress()).use { silent ->
            val connection = Romm.open("http://127.0.0.1:${silent.localPort}/", "GET", null)
            assertEquals(10_000, connection.connectTimeout)
            assertEquals(30_000, connection.readTimeout)
            val bounded = Romm.within(500) { Romm.open("http://127.0.0.1:${silent.localPort}/", "GET", null) }
            assertTrue(bounded.connectTimeout in 1..500)
            assertTrue(bounded.readTimeout in 1..500)
        }
    }

    @Test
    fun aGameAndroidRenamedIsStillTheServersGame() {
        assertEquals("Zelda_ The Minish Cap (USA).gba", Romm.storedName("Zelda: The Minish Cap (USA).gba"))
        assertEquals("Who_ What_ (A_B).gb", Romm.storedName("Who? What* (A|B).gb"))
        assertEquals("Pokemon Emerald (USA).gba", Romm.storedName("Pokemon Emerald (USA).gba"))
        assertTrue(Romm.sameName("Zelda: The Minish Cap (USA)", "zelda_ the minish cap (usa)"))
        assertTrue(Romm.sameName("Pokemon Emerald (USA)", "Pokemon Emerald (USA)"))
        assertFalse(Romm.sameName("Pokemon Ruby (USA)", "Pokemon Emerald (USA)"))
    }

    private fun gba(core: String, shared: Boolean): RetroArchStorage.Target {
        val f = java.io.File("x")
        return RetroArchStorage.Target("content://roms/gba/Emerald.gba", "Emerald", core, f, f, f, f, f, f,
            null, null, true, "id", shared)
    }

    @Test
    fun withShareCoreSavesTheNewestOfBothCoresWins() {
        val saves = listOf(
            Romm.ServerSave(1, "Emerald.srm", "2026-11-18T10:00:00", "mgba", ""),
            Romm.ServerSave(2, "Emerald.srm", "2026-11-18T12:00:00", "gpsp", ""),
            Romm.ServerSave(3, "Emerald.rtc", "2026-11-18T13:00:00", "gpsp", ""),
        )
        // Shared: gpSP's newer save, never the clock.
        assertEquals(2L, RommSaves.newest(saves, gba("mGBA", true))?.id)
        // Not shared: mGBA's own, as before.
        assertEquals(1L, RommSaves.newest(saves, gba("mGBA", false))?.id)
        assertEquals(setOf("mgba", "gpsp"), RommSaves.emulators(gba("gpSP", true)))
        assertEquals(setOf("gpsp"), RommSaves.emulators(gba("gpSP", false)))
    }

    @Test
    fun aVersionBringsItsOriginalOnlyWhenItsZipLeavesFilesOut() {
        val sets = java.io.File("src/main/assets/arcade-sets.tsv").useLines { ArcadeSets.parse(it) }
        val neoGeo = java.io.File("src/main/assets/neogeo-sets.tsv").useLines { NeoGeoSets.parse(it) }
        val zip = java.io.ByteArrayOutputStream()
        java.util.zip.ZipOutputStream(zip).use { out ->
            for (i in 1..sets.getValue("sf2j").own) { out.putNextEntry(java.util.zip.ZipEntry("rom$i.bin")); out.write(i) }
            out.setComment("a set")
        }
        val files = Romm.filesInZip(zip.toByteArray())
        assertEquals(sets.getValue("sf2j").own, files)
        assertTrue(Romm.leavesFilesOut(sets.getValue("sf2j").own, files))
        // It holds everything, or shares nothing, or is no ZIP.
        assertFalse(Romm.leavesFilesOut(sets.getValue("sf2j").own, files + 1))
        assertFalse(Romm.leavesFilesOut(sets.getValue("sf2").own, 5))
        assertFalse(Romm.leavesFilesOut(sets.getValue("sf2j").own, Romm.filesInZip(ByteArray(64))))
        assertTrue(neoGeo.getValue("kof98a").own > 0)
        assertEquals(0, neoGeo.getValue("kof98").own)
    }

    @Test
    fun anArcadePlatformGivesItsNeoGeoSetsToTheNeoGeoAndItsOthersToTheArcade() {
        assertTrue(Romm.isArcade("arcade"))
        assertTrue(Romm.isArcade("FBNeo"))
        assertFalse(Romm.isArcade("neogeoaes"))
        assertTrue(Romm.isArcade("mame2003-plus"))
        assertTrue(Romm.isFbNeo("fbneo"))
        assertTrue(Romm.isFbNeo("FBNeo"))
        assertTrue(Romm.isFbNeo("FinalBurn Neo"))
        assertTrue(Romm.isFbNeo("cps"))
        assertTrue(Romm.isFbNeo("cps1"))
        assertTrue(Romm.isFbNeo("cps2"))
        assertTrue(Romm.isFbNeo("cps3"))
        assertFalse(Romm.isFbNeo("arcade"))
        assertFalse(Romm.isFbNeo("mame2003-plus"))
        assertEquals("ARCADE", Romm.platformOf("fbneo"))
        assertEquals("ARCADE", Romm.platformOf("cps1"))
        assertEquals("ARCADE", Romm.platformOf("cps2"))
        assertEquals("ARCADE", Romm.platformOf("cps3"))
        assertNull(Romm.platformOf("arcade"))
        assertNull(Romm.platformOf("mame"))
        assertEquals("arcade", Romm.folderNames("fbneo", Systems.ARCADE).first())
        assertEquals("neogeo", Romm.folderNames("fbneo", Systems.NEOGEO).first())
        val known = setOf("mslug.zip", "Metal Slug (mslug).neo")
        assertTrue(Romm.isNeoGeoSet("mslug.zip") { it in known })
        assertTrue(Romm.isNeoGeoSet("Metal Slug (mslug).neo") { it in known })
        assertFalse(Romm.isNeoGeoSet("sf2.zip") { it in known })
        assertFalse(Romm.isNeoGeoSet("neogeo.zip") { true })
        assertFalse(Romm.isNeoGeoSet("mslug.7z") { true })
    }

    private fun neoGeo(core: String): RetroArchStorage.Target {
        val f = java.io.File("x")
        return RetroArchStorage.Target("content://roms/neogeo/mslug.zip", "mslug", core, f, f, f, f, f, f,
            null, null, false, "id")
    }

    @Test
    fun theFilesBesideANeoGeoSaveAreFoundByName() {
        val saves = listOf(
            Romm.ServerSave(1, "mslug.fs", "2026-11-28T10:00:00", "fbneo", ""),
            Romm.ServerSave(2, "mslug.memcard", "2026-11-28T11:00:00", "fbneo", ""),
            Romm.ServerSave(3, "mslug.memcard", "2026-11-28T12:00:00", "other", ""),
            Romm.ServerSave(4, "mslug.nv", "2026-11-28T09:00:00", "geolith", ""),
        )
        val fbneo = neoGeo("FinalBurn Neo")
        assertEquals(listOf("mslug.memcard", "mslug.hi"), fbneo.companions.map { it.first })
        // slot.'s core's own first, then another client's.
        assertEquals(2L, RommSaves.newestNamed(saves, fbneo, "mslug.memcard")?.id)
        assertEquals(1L, RommSaves.newest(saves, fbneo)?.id)
        val geolith = neoGeo("Geolith")
        assertEquals(listOf("mslug.nv", "mslug.srm"), geolith.companions.map { it.first })
        assertEquals(4L, RommSaves.newestNamed(saves, geolith, "mslug.nv")?.id)
        assertNull(RommSaves.newestNamed(saves, geolith, "mslug.srm"))
    }

    @Test fun aNintendo64StateComesBackFromTheServer() {
        // 16.8 MB, a few MB less once compressed; a save stays small.
        assertTrue(Romm.assetLimit("states") >= 17 * 1024 * 1024)
        assertEquals(Romm.MAX_SAVE, Romm.assetLimit("saves"))
    }
}
