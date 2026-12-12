package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Cart names as players' sets write them, against the art set's (Siham 2026-12-07). */
class LooseNamesTest {
    private fun matcher(platform: String, names: Map<String, String>,
                        titles: Map<String, List<String>> = emptyMap()): (String) -> String? {
        val catalog = OfficialArtMatcher.Catalog.fromNames(platform, names)
        val byName = names.entries.associate { it.value.lowercase() to it.key }
        val keys = catalog.entries.map { it.titleKey }.filter { it.split(' ').size >= 2 }
            .distinct().sortedByDescending { it.length }
        val loose = ArtNames.looseIndex(catalog, titles)
        return { title -> ArtNames.match(platform, ArtNames.stem(title), byName, catalog, keys, loose) }
    }

    @Test
    fun keysForgetArticlesSpacesHyphensAndNumerals() {
        val addams = LooseNames.key("Addams Family, The - Pugsley's Scavenger Hunt (USA, Europe)")
        assertEquals(addams, LooseNames.key("Addams Family-pugsley's scavenger hunt"))
        assertEquals(addams, LooseNames.key("The Addams Family - Pugsley's Scavenger Hunt (USA)"))
        assertEquals(LooseNames.key("Amazing Spider-Man, The (USA, Europe)"), LooseNames.key("Amazing spiderman I"))
        assertEquals(LooseNames.key("Arkanoid II (Japan) (En)"), LooseNames.key("Arkanoid 2"))
        assertEquals(LooseNames.key("Castlevania - The Adventure (USA)"), LooseNames.key("Castlevania the adventure"))
        assertEquals(LooseNames.key("Castlevania - The Adventure (USA)"), LooseNames.key("Castlevania Adventure"))
        assertEquals(LooseNames.key("Boy and His Blob, A (USA)"), LooseNames.key("A Boy & His Blob"))
        assertEquals(LooseNames.key("BurgerTime Deluxe (World)"), LooseNames.key("Burger Time Deluxe [!]"))
        assertEquals(LooseNames.key("B-Wings (Japan) (En)"), LooseNames.key("B - Wings"))
    }

    @Test
    fun gameBoyNamesFromAPlayersSet() {
        val crc = matcher(Systems.GB, mapOf(
            "7E054A88" to "Addams Family, The - Pugsley's Scavenger Hunt (USA, Europe)",
            "C170A732" to "Addams Family, The (USA)",
            "2A4EAFE4" to "Amazing Spider-Man, The (USA, Europe)",
            "0000CA51" to "Castlevania - The Adventure (USA)",
            "0000B1B0" to "Blues Brothers, The (USA, Europe)",
            "88219A49" to "BurgerTime Deluxe (World)",
            "0000BA71" to "Batman - Return of the Joker (USA, Europe)",
            "0000BA72" to "Batman - The Video Game (World)",
            "0000BA73" to "Batman - The Animated Series (USA, Europe)",
        ))
        assertEquals("7E054A88", crc("Addams Family-pugsley's scavenger hunt.gb"))
        assertEquals("C170A732", crc("The Addams Family.gb"))
        assertEquals("2A4EAFE4", crc("Amazing spiderman I.gb"))
        assertEquals("0000CA51", crc("Castlevania Adventure.gb"))
        assertEquals("0000CA51", crc("Castlevania the adventure.gb"))
        assertEquals("0000B1B0", crc("Blues brothers.gb"))
        assertEquals("88219A49", crc("Burger Time Deluxe.gb"))
        // GoodTools' "Batman" is the first one, the closest name.
        assertEquals("0000BA72", crc("Batman.gb"))
        // Mega Man 2 or 3: equally close, so no label by name.
        val megaMan = matcher(Systems.NES, mapOf("22222222" to "Mega Man 2 (USA)", "33333333" to "Mega Man 3 (USA)"))
        assertNull(megaMan("Mega Man.nes"))
    }

    @Test
    fun consolePrefixesSubtitlesAndOtherTitles() {
        val gg = matcher(Systems.GG, mapOf(
            "1B80A75B" to "GG Aleste (Japan) (En)",
            "5AE64731" to "GG Aleste 3 (Japan) (En) (Aleste Collection)",
            "09DE1528" to "Power Strike II (Japan, Europe) (En)",
        ), titles = mapOf("09DE1528" to listOf("Aleste II - Power Strike II", "GG Aleste II")))
        assertEquals("1B80A75B", gg("Aleste.gg"))
        assertEquals("5AE64731", gg("Aleste 3.gg"))
        assertEquals("09DE1528", gg("Aleste II - Power Strike II.gg"))
        val gba = matcher(Systems.GBA, mapOf(
            "EF131209" to "Inspector Gadget - Advance Mission (USA)",
            "B0D1C070" to "Inspector Gadget Racing (Europe) (En,Fr,De,Es,It,Nl)",
        ))
        assertEquals("EF131209", gba("Inspector gadget advance.gba"))
        val nes = matcher(Systems.NES, mapOf(
            "163ECCAE" to "Kekkyoku Nankyoku Daibouken (Japan)",
            "86ACB36B" to "Banana (Japan) (En)",
            "11111111" to "Soko Banana (World) (Later)",
        ), titles = mapOf("163ECCAE" to listOf("Antarctic Adventure")))
        assertEquals("163ECCAE", nes("Antarctic Adventure.nes"))
        assertEquals("86ACB36B", nes("Banana.nes"))
    }

    @Test
    fun aGameBoyGameOnTheColourShelfIsReadInBothLists() {
        fun loose(platform: String, names: Map<String, String>): (String, Boolean) -> String? {
            val catalog = OfficialArtMatcher.Catalog.fromNames(platform, names)
            val index = ArtNames.looseIndex(catalog)
            return { title, partial -> ArtNames.looseMatch(platform, ArtNames.stem(title), catalog, index, partial) }
        }
        val gb = loose(Systems.GB, mapOf(
            "46DF91AD" to "Tetris (World) (Rev 1)",
            "0000BA72" to "Batman - The Video Game (World)",
            "0000B1B0" to "Blues Brothers, The (USA, Europe)",
        ))
        val gbc = loose(Systems.GBC, mapOf("6F9A5B8E" to "Tetris DX (World)"))
        // On the GBC shelf a GB "Tetris" is a whole name in GB's list only:
        // GBC's "Tetris DX" would answer it as a prefix, so whole names come first.
        assertNull(gbc("Tetris.gb", false))
        assertEquals("6F9A5B8E", gbc("Tetris.gb", true))
        assertEquals("46DF91AD", gb("Tetris.gb", false))
        // Then a prefix or a subtitle in the other list.
        assertNull(gb("Batman.gb", false))
        assertEquals("0000BA72", gb("Batman.gb", true))
        assertEquals("0000B1B0", gb("Blues brothers.gb", false))
    }

    @Test
    fun aJapaneseDumpGivesARegionlessCartItsRegion() {
        assertEquals("J", HomeCartLabels.dumpRegion("Argus (Japan) (En)"))
        assertEquals("U", HomeCartLabels.dumpRegion("Super Mario Bros. (Japan, USA)"))
        assertEquals("E", HomeCartLabels.dumpRegion("Addams Family, The (Europe) (En,Fr,De)"))
        assertNull(HomeCartLabels.dumpRegion("Gotta Protectors"))
        // Drawn as that region's cart, the label search then asks for its label.
        val argus = HomeCartLabels.Rom("content://x", Systems.NES, "Argus", "Argus.nes", 1, 1, "J", "")
        assertEquals("fc", HomeCartLabels.shell(argus))
        assertEquals(listOf("jp"), HomeCartLabels.labelRegions(argus))
    }

    @Test
    fun aCartWithOnlyAnotherRegionsScanStillGetsALabel() {
        val jp = HomeCartLabels.Media("support-texture", "jp", "https://a/tex-jp")
        val metroid = HomeCartLabels.Rom("content://x", Systems.NES, "Metroid (USA)", "Metroid (USA).nes", 1, 1, "", "")
        assertEquals(jp, HomeCartLabels.pick(listOf(jp), metroid))
    }
}
