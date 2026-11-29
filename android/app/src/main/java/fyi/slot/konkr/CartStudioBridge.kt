package fyi.slot.konkr

import android.content.Context
import java.io.File

/**
 * Where Cart Studio keeps a cart's shell: Studio/<key>.shell, keyed by the
 * ROM's URI. The native Cart Studio writes it; the shelf reads it back here.
 */
internal object CartStudioBridge {
    fun key(uri: String): String = GameKeys.key(uri)

    private fun profile(context: Context, uri: String): File {
        val dir = File(context.filesDir, "Studio")
        // A game in another form keeps its twin's Cart Studio shell (3.2.2).
        return GameKeys.file(dir, uri, ".shell").also { GameKeys.copyFromTwin(dir, uri, ".shell", it) }
    }

    fun savedShell(context: Context, uri: String): String? {
        val file = profile(context, uri)
        if (!file.isFile || file.length() !in 1..100) return null
        val raw = file.readText(Charsets.UTF_8).trim()
        return raw.takeIf(::validShell)
    }

    private fun validShell(value: String): Boolean =
        Regex("(auto|notched|rounded|nes|famicom|famicom-namco|famicom-konami|snes|snes-us|" +
            "megadrive|megadrive-jp|megadrive-ea|megadrive-accolade|megadrive-codemasters|megadrive-vr|megadrive-sk|" +
            "mastersystem|mastersystem-jp|mastersystem-card|gamegear|gamegear-codemasters|" +
            "ngp|wonderswan|wonderswan-color|lynx|pokemini|pico8|neogeo|pce) [0-9a-fA-F]{6} (solid|clear|glitter|solid-glitter|clear-glitter)")
            .matches(value)
}
