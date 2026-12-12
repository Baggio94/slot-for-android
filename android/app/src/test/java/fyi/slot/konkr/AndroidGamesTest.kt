package fyi.slot.konkr

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 3.5.0: the Android system's games, their names and their labels' band. */
class AndroidGamesTest {
    @Test fun anAndroidGameIsAddressedByItsPackage() {
        val game = AndroidGames.Game("com.Example.Space", "Space Game")
        assertEquals("android-app:com.Example.Space", game.uri)
        assertEquals("com.Example.Space", AndroidGames.packageOf(game.uri))
        assertTrue(AndroidGames.isGame(game.uri))
        assertFalse(AndroidGames.isGame("content://roms/emerald"))
        assertNull(AndroidGames.packageOf("android-app:"))
        assertNull(AndroidGames.packageOf("android-app:a/b"))
    }

    @Test fun itsFilesAreNamedByItsPackageAsTheShelfNamesIt() {
        // library.rs game_keys: "android/" and the package, in lower case.
        assertEquals("android/com.example.space", AndroidGames.portableName("android-app:com.Example.Space"))
        assertEquals("android/com.example.space", GameKeys.name("android-app:com.Example.Space"))
        assertEquals(GameKeys.fnv("android/com.example.space"), GameKeys.key("android-app:com.Example.Space"))
        assertNull(AndroidGames.portableName("content://roms/emerald"))
    }

    @Test fun theShelfReadsEachGameAsAnAndroidCart() {
        val json = JSONArray(AndroidGames.json(listOf(AndroidGames.Game("com.example.race", "Racing Rivals"))))
        val entry = json.getJSONObject(0)
        assertEquals("Racing Rivals", entry.getString("title"))
        assertEquals("com.example.race", entry.getString("filename"))
        assertEquals("ANDROID", entry.getString("platform"))
        assertEquals("android-app:com.example.race", entry.getString("uri"))
    }

    private fun argb(a: Int, r: Int, g: Int, b: Int) = (a shl 24) or (r shl 16) or (g shl 8) or b

    @Test fun theBandTakesTheIconsVividColourOverItsLightAndShadow() {
        val width = 64
        // A red icon on white, with a black outline and a clear corner.
        val pixels = IntArray(width * width) { i ->
            val (x, y) = i % width to i / width
            when {
                x < 8 && y < 8 -> 0
                x < 12 || y < 12 -> argb(255, 0, 0, 0)
                x < 34 -> argb(255, 255, 255, 255)
                else -> argb(255, 220, 30, 40)
            }
        }
        val colour = AndroidGameLabels.dominant(pixels, width)
        assertEquals(220, (colour shr 16) and 0xff)
        assertEquals(30, (colour shr 8) and 0xff)
        assertEquals(40, colour and 0xff)
    }

    @Test fun anIconWithNoColourTakesAndroidsGreen() {
        assertEquals(0xFF3DDC84.toInt(), AndroidGameLabels.dominant(IntArray(64 * 64), 64))
    }

    @Test fun whiteTextAlwaysReadsOnTheBand() {
        for (colour in listOf(argb(255, 255, 255, 255), argb(255, 61, 220, 132), argb(255, 255, 200, 0))) {
            val band = AndroidGameLabels.darkened(colour)
            val luma = 0.299 * ((band shr 16) and 0xff) + 0.587 * ((band shr 8) and 0xff) + 0.114 * (band and 0xff)
            assertTrue("$colour: $luma", luma <= AndroidGameLabels.MAX_LUMA + 0.5)
            assertEquals(0xff, band ushr 24)
        }
        // A dark colour is kept as it is.
        assertEquals(argb(255, 20, 30, 40), AndroidGameLabels.darkened(argb(255, 20, 30, 40)))
    }

    @Test fun aLabelsSizeIsReadFromItsHeader() {
        val file = java.io.File.createTempFile("label", ".png")
        try {
            val head = ByteArray(33)
            byteArrayOf(0x89.toByte(), 'P'.code.toByte(), 'N'.code.toByte(), 'G'.code.toByte(), 13, 10, 26, 10)
                .copyInto(head)
            java.nio.ByteBuffer.wrap(head, 8, 16).putInt(13).put("IHDR".toByteArray()).putInt(654).putInt(759)
            file.writeBytes(head)
            assertEquals(654 to 759, AndroidGameLabels.pngSize(file))
            file.writeBytes(ByteArray(10))
            assertNull(AndroidGameLabels.pngSize(file))
        } finally {
            file.delete()
        }
    }

    @Test fun theShelfFollowsTheSettingsAndThePlayersMarks() {
        val none = AndroidGames.Marks(emptySet(), emptySet())
        val auto = AndroidGames.AUTO
        assertTrue(AndroidGames.onShelf("game", true, auto, none))
        assertFalse(AndroidGames.onShelf("app", false, auto, none))
        // Auto Detection off: only the player's games.
        assertFalse(AndroidGames.onShelf("game", true, 0, none))
        // Show All Apps: every app, the badge still the games'.
        assertTrue(AndroidGames.onShelf("app", false, auto or AndroidGames.ALL_APPS, none))
        assertFalse(AndroidGames.badged("app", false, auto or AndroidGames.ALL_APPS, none))
        // Y: an app becomes a game, a game found by Android one no more.
        val marked = AndroidGames.toggled(none, "app", wasGame = false)
        assertTrue(AndroidGames.onShelf("app", false, auto, marked))
        assertTrue(AndroidGames.onShelf("app", false, 0, marked))
        val unmarked = AndroidGames.toggled(marked, "game", wasGame = true)
        assertFalse(AndroidGames.onShelf("game", true, auto, unmarked))
        assertTrue(AndroidGames.onShelf("app", false, auto, unmarked))
        // And back again.
        val again = AndroidGames.toggled(unmarked, "game", wasGame = false)
        assertTrue(AndroidGames.onShelf("game", true, auto, again))
        assertFalse(AndroidGames.onShelf("app", false, auto, AndroidGames.toggled(again, "app", wasGame = true)))
    }
}
