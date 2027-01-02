package fyi.slot.konkr

/**
 * A game copied again in another form (its ZIP unpacked next to it, or the
 * other way round: `megadrive/aladdin (usa).zip` and `.md`) is a new cart
 * with a new portable name, so it had no label until the search found it
 * again, one ScreenScraper lookup at a time (2026-11-29: an
 * `adb push --sync` of unpacked ROMs left whole systems blank). Its twins'
 * files are the same game's: GameKeys.copyFromTwin takes them over.
 */
internal object CartLabelTwins {
    /** The forms one game takes on a shelf: archives and the systems' images. */
    internal val FORMS = listOf(
        "zip", "7z",
        "nes", "unf", "unif", "fds",
        "sfc", "smc", "swc", "fig",
        "md", "gen", "smd", "bin", "32x",
        "sms", "gg", "sg",
        "pce", "sgx",
        "gb", "gbc", "sgb", "gba",
        "ngp", "ngc", "ws", "wsc",
        "neo", "min", "lnx", "lyx",
        "z64", "n64", "v64",
    )

    /** Every other form of [name] (`system/title.ext`), same system and title. */
    internal fun twins(name: String): List<String> {
        val dot = name.lastIndexOf('.')
        if (dot <= name.lastIndexOf('/') + 1) return emptyList()
        val ext = name.substring(dot + 1).lowercase()
        if (ext !in FORMS) return emptyList()
        val stem = name.substring(0, dot)
        return FORMS.filter { it != ext }.map { "$stem.$it" }
    }
}
