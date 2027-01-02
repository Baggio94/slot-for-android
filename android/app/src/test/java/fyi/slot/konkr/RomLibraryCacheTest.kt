package fyi.slot.konkr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RomLibraryCacheTest {
    @Test fun scanAcceptsSupportedExtensionsIndependentOfParentFolder() {
        for (ext in listOf("gba", "gb", "gbc", "zip", "GBA", "GBC", "ZIP",
                "nes", "fc", "unf", "sfc", "SMC", "md", "gen", "smd", "bin")) {
            assertTrue(RomLibrary.isSupportedRomExtension(ext))
        }
        for (ext in listOf("ps2", "psp", "7z", "sav", "")) {
            assertFalse(RomLibrary.isSupportedRomExtension(ext))
        }
    }

    @Test fun silentRefreshComparesActualChangesWithoutDependingOnIterationOrder() {
        fun rom(name: String) = RomLibrary.IndexEntry(
            "content://rom/$name", name, "$name.gba", "GBA",
            "ABCD", false, 12345L, 1700000000L)
        val a = rom("a")
        val b = rom("b")
        org.junit.Assert.assertTrue(RomLibrary.equivalentEntries(listOf(a, b), listOf(b, a)))
        org.junit.Assert.assertFalse(RomLibrary.equivalentEntries(listOf(a, b), listOf(a)))
        org.junit.Assert.assertFalse(RomLibrary.equivalentEntries(listOf(a), listOf(a, b)))
        org.junit.Assert.assertFalse(RomLibrary.equivalentEntries(
            listOf(a), listOf(a.copy(modified=1700000001L))))
        org.junit.Assert.assertFalse(RomLibrary.equivalentEntries(listOf(a, a), listOf(a, b)))
    }

    @Test fun aGbaVideoCodeIsCheckedByTheRomsCrc() {
        assertTrue(RomLibrary.gbaVideoCode("MCNF"))
        assertFalse(RomLibrary.gbaVideoCode("AXVE"))
        assertFalse(RomLibrary.gbaVideoCode("M"))
        assertTrue(RomLibrary.crc32("123456789".byteInputStream()) == "CBF43926")
        // The CRC read after updating refreshes the shelf: a hack leaves GBA Video.
        val hack = RomLibrary.IndexEntry("content://rom/hack", "Hack", "Hack.gba", "GBA",
            "MHAK", false, 1L, 1L)
        assertFalse(RomLibrary.equivalentEntries(listOf(hack), listOf(hack.copy(crc = "12345678"))))
    }

    @Test fun newlyIndexedGbHeaderRefreshesLegacyShelfOnce() {
        val legacy = RomLibrary.IndexEntry(
            "content://rom/red", "Pokémon Red", "Pokemon Red.gb", "GB",
            "", false, 524288L, 1700000000L)
        val upgraded = legacy.copy(
            gbTitle = "POKEMON RED", gbCode = "", gbJapan = false, gbCgbFlag = 0)
        assertFalse(RomLibrary.equivalentEntries(listOf(legacy), listOf(upgraded)))
        assertTrue(RomLibrary.equivalentEntries(listOf(upgraded), listOf(upgraded.copy())))
        assertFalse(RomLibrary.equivalentEntries(
            listOf(upgraded), listOf(upgraded.copy(gbCgbFlag = 0xc0))))
        // Its type learnt after an update gives a Rumble cart its shape.
        assertFalse(RomLibrary.equivalentEntries(
            listOf(upgraded), listOf(upgraded.copy(gbMapper = 0x1e))))
    }

    @Test fun unchangedFileReusesHeaderSafely() {
        assertTrue(RomLibrary.canReuseHeader("Advance Wars", 8_388_608, 1_700_000_000_000,
            "Advance Wars", 8_388_608, 1_700_000_000_000))
    }

    @Test fun changedOrUnknownMetadataAlwaysReloadsHeader() {
        assertFalse(RomLibrary.canReuseHeader("Game", 1024, 1234, "Game", 1025, 1234))
        assertFalse(RomLibrary.canReuseHeader("Game", 1024, 1234, "Game", 1024, 1235))
        assertFalse(RomLibrary.canReuseHeader("Game", 1024, 1234, "Renamed", 1024, 1234))
        assertFalse(RomLibrary.canReuseHeader("Game", 1024, 1234, "Game", 1024, 0))
        assertFalse(RomLibrary.canReuseHeader("Game", 1024, 1234, "Game", -1, 1234))
        assertFalse(RomLibrary.canReuseHeader(null, 1024, 1234, "Game", 1024, 1234))
    }

    @Test fun aDownloadedGameJoinsTheIndexWithoutDroppingOrDoublingAny() {
        fun game(name: String, size: Long) = org.json.JSONObject()
            .put("uri", "content://rom/$name").put("title", name)
            .put("filename", "$name.gba").put("platform", "GBA")
            .put("size", size).put("modified", 1700000000L)
        val index = org.json.JSONArray().put(game("a", 1)).put(game("b", 2)).toString()
        val added = RomLibrary.mergeGames(index, listOf(game("c", 3)))!!
        val uris = RomLibrary.indexEntries(added).map { it.uri }
        org.junit.Assert.assertEquals(
            listOf("content://rom/a", "content://rom/b", "content://rom/c"), uris)
        // Saved again: the new read replaces the old one.
        val again = RomLibrary.indexEntries(RomLibrary.mergeGames(added, listOf(game("b", 9)))!!)
        org.junit.Assert.assertEquals(3, again.size)
        org.junit.Assert.assertEquals(9L, again.single { it.uri == "content://rom/b" }.size)
    }

    @Test fun aSavedGameAlreadyIndexedLeavesTheIndexTheSame() {
        val game = org.json.JSONObject().put("uri", "content://rom/a").put("title", "a")
            .put("filename", "a.gba").put("platform", "GBA").put("size", 1L)
            .put("modified", 1700000000L)
        val index = org.json.JSONArray().put(game).toString()
        val merged = RomLibrary.mergeGames(index, listOf(org.json.JSONObject(game.toString())))!!
        assertTrue(RomLibrary.sameIndex(index, merged))
    }
}
