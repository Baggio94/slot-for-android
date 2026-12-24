package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SoundtrackTest {
    @Test fun theFilesTakeTheCachedRomsName() {
        fun name(file: String) = Soundtrack.nameFor("0a1b", "Zelda (MSU-1)", file)
        assertEquals("0a1b.msu", name("Zelda (MSU-1).msu"))
        assertEquals("0a1b.msu1", name("zelda (msu-1).MSU1"))
        assertEquals("0a1b-3.pcm", name("Zelda (MSU-1)-3.pcm"))
        // Snes9x asks for the plain number.
        assertEquals("0a1b-3.pcm", name("Zelda (MSU-1)-03.PCM"))
        assertEquals("0a1b-0.pcm", name("Zelda (MSU-1)-0.pcm"))
        for (other in listOf("Zelda (MSU-1).sfc", "Zelda (MSU-1)-3.wav", "Zelda (MSU-1)-intro.pcm",
            "Zelda (MSU-1) 2.msu", "Metroid.msu", "Metroid-1.pcm")) assertNull(other, name(other))
    }

    @Test fun aFileIsLookedForBesideItsRom() {
        assertEquals("primary:ROMs/snes/Game.msu", Soundtrack.beside("primary:ROMs/snes/Game.sfc", "Game.msu"))
        assertEquals("1234-ABCD:Game.msu", Soundtrack.beside("1234-ABCD:Game.sfc", "Game.msu"))
        assertEquals("1234-ABCD:", Soundtrack.folder("1234-ABCD:Game.sfc"))
        assertNull(Soundtrack.beside("42", "Game.msu"))
    }
}
