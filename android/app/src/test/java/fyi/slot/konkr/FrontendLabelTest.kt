package fyi.slot.konkr

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** A frontend's game slot. doesn't have in its library had no label: slot.
 *  just installed, never opened, had none for any (2026-12-31). */
class FrontendLabelTest {
    private fun game(uri: String, platform: String = Systems.GBA) = JSONObject()
        .put("uri", uri).put("platform", platform).put("title", "Game").put("filename", "Game.gba").put("size", 4)

    private fun index(vararg games: JSONObject) =
        JSONObject().put("schema", 1).put("games", org.json.JSONArray(games.toList())).toString()

    @Test fun aGameStartedByAFrontendHasItsLabelBeforeSlotWasEverOpened() {
        val game = game("content://frontend/Game.gba")
        assertEquals(listOf("content://frontend/Game.gba"), CartStudioCatalog.games(null, game).map { it.uri })
        // Copied, its address having no name.
        assertEquals(listOf("file:///cache/frontend/Game.gba"),
            CartStudioCatalog.games(null, game("file:///cache/frontend/Game.gba")).map { it.uri })
    }

    @Test fun itIsLookedForOnceBesideTheLibrary() {
        val mine = game("content://roms/Mine.gba")
        val library = index(mine, game("file:///not/a/document.gba"))
        assertEquals(listOf("content://roms/Mine.gba"), CartStudioCatalog.games(library, null).map { it.uri })
        assertEquals(listOf("content://roms/Mine.gba"), CartStudioCatalog.games(library, mine).map { it.uri })
        assertEquals(2, CartStudioCatalog.games(library, game("content://frontend/Other.gba")).size)
        assertEquals(1, CartStudioCatalog.games(library, game("content://frontend/x.bin", "NONE")).size)
        assertEquals(emptyList<CartStudioCatalog.Rom>(), CartStudioCatalog.games(null, null))
    }
}
