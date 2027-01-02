package fyi.slot.konkr

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ArcadeSetsTest {
    /** The list the app ships. */
    private val sets = File("src/main/assets/arcade-sets.tsv").useLines { ArcadeSets.parse(it) }

    @Test fun anArcadeZipIsAGameAndItsBiosIsNot() {
        assertTrue(sets.size > 8000)
        for (game in listOf("sf2ce.zip", "DINO.ZIP", "roms/1942.zip")) assertTrue(game, ArcadeSets.isGame(sets, game))
        for (file in listOf("pgm.zip", "unknown.zip", "sf2ce.7z", "sf2ce.txt")) assertFalse(file, ArcadeSets.isGame(sets, file))
    }

    @Test fun aNeoGeoGameStaysOnItsOwnShelf() {
        val neoGeo = File("src/main/assets/neogeo-sets.tsv").useLines { NeoGeoSets.parse(it) }
        assertEquals(emptySet<String>(), sets.keys intersect neoGeo.keys)
        for (set in listOf("neogeo", "neocdz", "mslug")) assertFalse(set, set in sets)
    }

    @Test fun aGameKnowsTheOtherZipsItNeeds() {
        assertEquals(emptyList<String>(), ArcadeSets.companions(sets, "sf2ce"))
        assertEquals(listOf("ffight"), ArcadeSets.companions(sets, "ffightj"))
        assertEquals(listOf("kovshp", "pgm"), ArcadeSets.companions(sets, "kovassge"))
        // Every ZIP a game asks for is one the list knows.
        for (set in sets.keys) for (other in ArcadeSets.companions(sets, set))
            assertTrue("$set needs $other", other in sets)
    }

    @Test fun aGameShowsItsNameAndAVariantWhatTellsItApart() {
        fun title(set: String) = ArcadeSets.shelfTitle(sets.getValue(set))
        assertEquals("Street Fighter II': Champion Edition", title("sf2ce"))
        assertEquals("Final Fight (Japan)", title("ffightj"))
        for ((set, entry) in sets) assertTrue(set, ArcadeSets.shelfTitle(entry).isNotBlank())
    }

    @Test fun aGameKnowsItsBoardAndWhetherItsScreenStoodUp() {
        assertEquals("capcom/d_cps2", sets.getValue("19xx").driver)
        assertTrue(sets.getValue("19xx").vertical)
        assertFalse(sets.getValue("sf2ce").vertical)
    }

    @Test fun donkeyKongFindsItsRecordedSoundsWhereRetroArchKeepsThem() {
        for (set in listOf("dkong", "dkongj")) assertEquals("dkong", sets.getValue(set).sounds)
        assertEquals("zaxxon", sets.getValue("zaxxon").sounds)
        assertEquals("", sets.getValue("sf2ce").sounds)
        assertEquals(listOf(true to "primary:BIOS/fbneo/samples/dkong.zip", true to "primary:BIOS/samples/dkong.zip",
            false to "primary:ROMs/arcade/samples/dkong.zip"),
            ArcadeSounds.soundPlaces("primary:BIOS", ArcadeSounds.parent("primary:ROMs/arcade/dkongj.zip"), "dkong"))
        // A card's root, and a player with no BIOS folder.
        assertEquals(listOf(false to "1234-ABCD:hiscore.dat"),
            ArcadeSounds.scorePlaces(null, ArcadeSounds.parent("1234-ABCD:dkong.zip")))
    }

    @Test fun theBestScoresGoWithTheSave() {
        assertTrue(Systems.isSaveName("dkong.hi"))
        assertTrue("hi" in Systems.saveCompanions("FinalBurn Neo"))
    }

    @Test fun arcadeFoldersAreKnownByAllTheirUsualNames() {
        for (name in listOf("arcade", "Arcade (FBN)", "ARCADE (MAME2003-PLUS)", "mame", "mame-libretro", "mame-advmame",
            "MAME2003", "HBMAME", "fbneo", "FBNeo", "fba", "fba_libretro", "FinalBurn Neo", "cps", "cps1", "CPS2", "cps3",
            "pgm", "consolearcade")) assertTrue(name, ArcadeSets.isFolder(name))
        for (name in listOf("arcadia", "neogeo", "snes", "gba", "ports", "ROMs", "")) assertFalse(name, ArcadeSets.isFolder(name))
    }

    @Test fun everyBoardsBiosIsTakenFromTheBiosFolder() {
        assertEquals(sets.filterValues { it.bios }.keys, ArcadeSets.BIOS_SETS.toSet())
        assertEquals(ArcadeSets.BIOS_SETS.map { "$it.zip" }, BiosLibrary.namesFor(Systems.ARCADE))
    }

    @Test fun aGameInTwoFoldersIsOneCart() {
        fun cart(uri: String, file: String) = RomLibrary.arcadeCart(sets, file, file.dropLast(4), uri, 1L, 1L)
        val mame = cart("content://roms/mame/sf2.zip", "sf2.zip")
        val fbneo = cart("content://roms/fbneo/sf2.zip", "SF2.zip")
        val japan = cart("content://roms/mame/sf2j.zip", "sf2j.zip")
        val slug = org.json.JSONObject().put("platform", "NEOGEO").put("filename", "mslug.zip").put("uri", "content://a")
        val rank = { uri: String -> ArcadeSets.folderRank(uri.substringAfter("roms/").substringBefore('/')) }
        assertEquals(listOf(slug, fbneo, japan), ArcadeSets.oncePerSet(listOf(slug, mame, fbneo, japan), rank))
        // In no better folder than the other: the first one met.
        assertEquals(listOf(mame), ArcadeSets.oncePerSet(listOf(mame, cart("content://roms/mame/x/sf2.zip", "sf2.zip")), rank))
    }

    @Test fun aNeoGeoGameInAnArcadeFolderTooIsOneCart() {
        fun cart(uri: String, file: String) = org.json.JSONObject().put("platform", "NEOGEO").put("filename", file).put("uri", uri)
        val arcade = cart("content://roms/arcade/garou.zip", "garou.zip")
        val fbneo = cart("content://roms/fbneo/garou.zip", "garou.zip")
        val own = cart("content://roms/neogeo/garou.zip", "garou.zip")
        val neo = cart("content://roms/neogeo/garou.neo", "garou.neo")
        val rank = { uri: String -> if ("/neogeo/" in uri) -1 else ArcadeSets.folderRank(uri.substringAfter("roms/").substringBefore('/')) }
        assertEquals(listOf(fbneo), ArcadeSets.oncePerSet(listOf(arcade, fbneo), rank))
        assertEquals(listOf(own, neo), ArcadeSets.oncePerSet(listOf(arcade, fbneo, own, neo), rank))
    }

    @Test fun aVersionFindsItsOriginalInItsOwnFolderFirst() {
        fun zip(set: String, folder: String) = ArcadeSets.Zip(set, "content://$folder/$set.zip", folder, ArcadeSets.folderRank(folder))
        val zips = mapOf("sf2" to listOf(zip("sf2", "fbneo"), zip("sf2", "mame")))
        assertEquals("sf2=content://mame/sf2.zip", ArcadeSets.parts(sets, "sf2j", "mame", zips))
        assertEquals("sf2=content://fbneo/sf2.zip", ArcadeSets.parts(sets, "sf2j", "roms", zips))
        assertEquals("sf2=", ArcadeSets.parts(sets, "sf2j", "roms", emptyMap()))
        assertEquals("", ArcadeSets.parts(sets, "sf2", "mame", zips))
        assertEquals(listOf("sf2" to "content://a=b", "pgm" to ""), ArcadeSets.partsOf("sf2=content://a=b\npgm="))
    }

    @Test fun anArcadeCartKeepsItsSetsNameAndShowsItsTitle() {
        val cart = RomLibrary.arcadeCart(sets, "sf2.zip", "sf2", "content://roms/arcade/sf2.zip", 5L, 7L)
        assertEquals("ARCADE", cart.getString("platform"))
        assertEquals("sf2", cart.getString("title"))
        assertTrue(cart.getString("display_title"), cart.getString("display_title").startsWith("Street Fighter II"))
        assertEquals("capcom/d_cps1", cart.getString("arcade_board"))
    }

    @Test fun aGamesOriginalFoundLaterIsANewIndex() {
        fun index(parts: String) = org.json.JSONArray().put(
            RomLibrary.arcadeCart(sets, "sf2j.zip", "sf2j", "content://a", 5L, 7L).put("arcade_parts", parts)).toString()
        assertFalse(RomLibrary.sameIndex(index("sf2="), index("sf2=content://b")))
        assertTrue(RomLibrary.sameIndex(index("sf2="), index("sf2=")))
    }
}
