package fyi.slot.konkr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

/** 3.5.0: a card put in a handheld where slot. had just been installed: it
 *  asked whether to keep "its own saves and settings", and there were none. */
class NewHandheldFolderTest {
    @get:Rule val root = TemporaryFolder()

    private fun put(path: String) = File(root.root, path).apply { parentFile!!.mkdirs(); writeText("x") }

    @Test fun aNewHandheldTakesTheCardsFolderWithoutAQuestion() {
        // What the first start leaves.
        File(root.root, "Saves/PICO-8/pico-8").mkdirs()
        File(root.root, "GameEmulationLocal").mkdirs()
        put("slot-konkr-device.json")
        assertFalse(SlotFolder.hasData(root.root))
    }

    @Test fun aHandheldWithASaveOfItsOwnIsAskedWhatToKeep() {
        put("Saves/mGBA/Metroid Fusion (USA).srm")
        assertTrue(SlotFolder.hasData(root.root))
    }

    @Test fun aHandheldWithFavouritesOrSettingsIsAskedWhatToKeep() {
        val favourites = put("konkr-favorites.json")
        assertTrue(SlotFolder.hasData(root.root))
        favourites.delete()
        put("slot-konkr-settings.json")
        assertTrue(SlotFolder.hasData(root.root))
    }
}
