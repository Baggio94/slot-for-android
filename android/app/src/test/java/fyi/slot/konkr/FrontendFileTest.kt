package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FrontendFileTest {
    @Test fun a_game_is_found_in_the_folders_slot_may_read_whatever_the_frontend_s_address() {
        val place = "primary:Download/GBA/Fire & Ice + (USA).gba"
        for (address in listOf(
            "content://com.android.externalstorage.documents/tree/primary%3A/document/primary%3ADownload%2FGBA%2FFire%20%26%20Ice%20%2B%20(USA).gba",
            "file:///storage/emulated/0/Download/GBA/Fire%20%26%20Ice%20%2B%20(USA).gba",
            "file:///sdcard/Download/GBA/Fire%20&%20Ice%20+%20(USA).gba",
            "content://org.es_de.frontend.files/storage/emulated/0/Download/GBA/Fire%20%26%20Ice%20%2B%20(USA).gba",
        )) assertEquals(place, FrontendFile.documentId(address))
        assertEquals("1A2B-3C4D:ROMs/gb/x.gb", FrontendFile.documentId("file:///storage/1A2B-3C4D/ROMs/gb/x.gb"))
        assertNull(FrontendFile.documentId("content://media/external/file/123"))
        assertTrue(FrontendFile.holds("primary:Download", place))
        assertTrue(FrontendFile.holds("primary:", place))
        assertFalse(FrontendFile.holds("primary:Down", place))
    }

    @Test fun a_file_name_with_a_percent_of_its_own_is_read_whole() {
        for (address in listOf("file:///sdcard/GBA/Zelda 100% (USA).gba", "file:///sdcard/GBA/Zelda%20100%25%20(USA).gba"))
            assertEquals("primary:GBA/Zelda 100% (USA).gba", FrontendFile.documentId(address))
        assertEquals("primary:GBA/50%.gba", FrontendFile.documentId("file:///sdcard/GBA/50%.gba"))
        assertEquals("primary:GBA/Pokémon 9%", FrontendFile.documentId("file:///sdcard/GBA/Pok%C3%A9mon 9%"))
    }

    /** 3.5.0-textures33: « Save folder unreadable », the game never started. */
    @Test fun a_game_slot_had_to_copy_finds_its_save_by_its_own_name() {
        assertEquals("Fire & Ice + (USA).gb", RetroArchStorage.copiedName(
            "file:///data/user/0/fyi.slot.konkr/cache/frontend/Fire%20%26%20Ice%20+%20(USA).gb"))
        assertNull(RetroArchStorage.copiedName("content://media/external/file/123"))
    }

    @Test fun the_window_says_where_the_game_is_and_where_slot_looks() {
        assertEquals("This game is in Download/GBA. slot. reads the games in ROMs.",
            FrontendFile.places("Download/GBA", "ROMs"))
        assertEquals("slot. reads the games in ROMs.", FrontendFile.places("", "ROMs"))
    }

    @Test fun a_file_slot_doesn_t_play_isn_t_read() {
        assertTrue(RomLibrary.plays("Zelda (USA).gbc"))
        assertFalse(RomLibrary.plays("Mario Kart DS (USA).nds"))
        assertFalse(RomLibrary.plays("neogeo.zip"))
    }
}
