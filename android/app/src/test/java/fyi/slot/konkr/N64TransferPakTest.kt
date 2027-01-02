package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class N64TransferPakTest {
    private fun header(id: String): ByteArray = ByteArray(0x40).also {
        it[0] = 0x80.toByte(); it[1] = 0x37; it[2] = 0x12; it[3] = 0x40
        id.toByteArray().copyInto(it, 0x3B)
    }

    @Test fun pokemonStadiumAndTheOtherGamesTakeAGameBoyCart() {
        assertEquals(N64TransferPak.Kind.POKEMON_1, N64TransferPak.kindOf(header("NPOE")))
        assertEquals(N64TransferPak.Kind.POKEMON_1_2, N64TransferPak.kindOf(header("NP3P")))
        assertEquals(N64TransferPak.Kind.MARIO_GOLF, N64TransferPak.kindOf(header("NMFE")))
        assertNull(N64TransferPak.kindOf(header("NSME")))
        // A .v64 dump says the same, its bytes swapped back.
        val v64 = header("NP3E").copyOf()
        for (i in v64.indices step 2) { val a = v64[i]; v64[i] = v64[i + 1]; v64[i + 1] = a }
        assertEquals(N64TransferPak.Kind.POKEMON_1_2, N64TransferPak.kindOf(v64))
    }

    @Test fun stadiumTakesThePokemonGamesOfItsTime() {
        val one = N64TransferPak.Kind.POKEMON_1
        val two = N64TransferPak.Kind.POKEMON_1_2
        assertTrue(N64TransferPak.fits(one, "GB", "POKEMON RED", "Pokemon - Red Version (USA, Europe)"))
        assertTrue(N64TransferPak.fits(one, "GBC", "POKEMON YEL", "Pokemon - Yellow Version"))
        assertFalse(N64TransferPak.fits(one, "GBC", "PM_CRYSTAL", "Pokemon - Crystal Version"))
        assertTrue(N64TransferPak.fits(two, "GBC", "PM_CRYSTAL", "Pokemon - Crystal Version"))
        assertTrue(N64TransferPak.fits(two, "GBC", "POKEMON_GLD", "Pokémon Or"))
        // Pinball is a Pokémon game the pak doesn't read.
        assertFalse(N64TransferPak.fits(two, "GBC", "POKEPINBALL", "Pokemon Pinball"))
        assertTrue(N64TransferPak.fits(N64TransferPak.Kind.MARIO_TENNIS, "GBC", "", "Mario Tennis (USA)"))
        assertFalse(N64TransferPak.fits(N64TransferPak.Kind.MARIO_GOLF, "GBA", "", "Mario Golf - Advance Tour"))
    }

    @Test fun aCartNeverSavedStaysOutOfThePak() {
        val erased = ByteArray(32 * 1024) { 0xff.toByte() }
        assertTrue(N64TransferPak.neverSaved(erased))
        assertTrue(N64TransferPak.neverSaved(ByteArray(32 * 1024)))
        assertTrue(N64TransferPak.neverSaved(ByteArray(0)))
        // The clock mGBA keeps after the RAM says nothing about a save.
        assertTrue(N64TransferPak.neverSaved(erased + ByteArray(48) { 7 }))
        assertFalse(N64TransferPak.neverSaved(erased.copyOf().also { it[0x2598] = 0x8f.toByte() }))
    }

    /** Pokémon Red, started and left in its introduction, took the place of
     *  the Pokémon Blue the player saves in: it had been played last. */
    @Test fun thePokemonGameThePlayerSavesInGoesInThePak() {
        // What its pictures leave in a Pokémon game's RAM, no save made.
        fun started() = ByteArray(32 * 1024) { 0xff.toByte() }.also { ram -> ram.fill(3, 0, 0x188) }
        fun first(end: Int) = started().also { ram ->
            ram.fill(0, 0x2598, end)
            ram[0x2598] = 0x80.toByte(); ram[0x25a3] = 0x15
            ram[end] = (0x80 + 0x15).inv().toByte()
        }
        assertFalse(N64TransferPak.neverSaved(started()))
        for (title in listOf("POKEMON RED", "POKEMON BLUE", "POKEMON_GLD", "PM_CRYSTAL"))
            assertFalse(title, N64TransferPak.surelySaved(title, started()))
        assertTrue(N64TransferPak.surelySaved("POKEMON BLUE", first(0x3523)))
        assertTrue("a Japanese game", N64TransferPak.surelySaved("POKEMON GREEN", first(0x3594)))
        assertTrue(N64TransferPak.surelySaved("PM_CRYSTAL", started().also { it[0x2008] = 99 }))
        assertTrue("another game's own RAM", N64TransferPak.surelySaved("MARIOGOLF", started()))
        // The player's save first; else, as before, the game played last.
        val saved = N64TransferPak.Choice(saved = true, playedAt = 1)
        val left = N64TransferPak.Choice(saved = false, playedAt = 9)
        assertTrue(saved > left)
        assertTrue(N64TransferPak.Choice(true, 2) > saved && N64TransferPak.Choice(false, 10) > left)
    }

    @Test fun theCartsRamSizeComesFromItsHeader() {
        val rom = ByteArray(0x150)
        rom[0x147] = 0x13; rom[0x149] = 3
        assertEquals(32 * 1024, N64TransferPak.ramSize(rom))
        rom[0x147] = 0x06
        assertEquals(512, N64TransferPak.ramSize(rom))
        assertEquals(0, N64TransferPak.ramSize(ByteArray(0x20)))
    }
}
