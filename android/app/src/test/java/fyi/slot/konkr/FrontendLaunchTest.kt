package fyi.slot.konkr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FrontendLaunchTest {
    private val own = "fyi.slot.konkr"

    @Test fun ejecting_goes_back_to_the_frontend_when_slot_is_the_home_app() {
        // The second slot. hands the game to the home one: Android then
        // names slot. itself as the app that asked.
        assertEquals("org.es_de.frontend", FrontendLaunch.askedBy("org.es_de.frontend", own, own))
    }

    @Test fun ejecting_goes_back_to_the_frontend_that_asked_slot_directly() {
        assertEquals("org.es_de.frontend", FrontendLaunch.askedBy(null, "org.es_de.frontend", own))
    }

    @Test fun an_unknown_app_is_never_slot_itself() {
        assertNull(FrontendLaunch.askedBy("", own, own))
        assertNull(FrontendLaunch.askedBy(null, null, own))
    }

    @Test fun another_game_from_the_frontend_closes_the_question_about_the_first() {
        var closed = 0
        val question = FrontendLaunch.Question("Mario Kart 64 (USA).z64") { closed++ }
        question.asked("Mario Kart 64 (USA).z64")
        assertEquals("the same game again: its question stays", 0, closed)
        question.asked("Sonic & Knuckles (World).md")
        assertEquals(1, closed)
    }

    @Test fun a_game_added_since_slot_started_is_seen_in_the_folder_read_again() {
        val index = org.json.JSONArray().put(org.json.JSONObject()
            .put("filename", "Zelda \"DX\" (Europe).gbc").put("platform", "GBC")).toString()
        assertTrue(FrontendLaunch.holds(index, "ZELDA \"DX\" (Europe).gbc"))
        assertFalse(FrontendLaunch.holds(index, "Zelda.gbc"))
        assertFalse(FrontendLaunch.holds(index, ""))
        assertFalse("nothing waits for the shelf", FrontendLaunch.holds(null, "Zelda.gbc"))
    }

    /** Emulator, 2026-12-30: a Pixel's launcher has no icon, slot. didn't see it. */
    @Test fun slot_sees_the_home_app_it_isn_t() {
        val manifest = java.io.File("src/main/AndroidManifest.xml").readText()
        val seen = manifest.substringAfter("<queries>").substringBefore("</queries>")
        assertTrue(seen.contains("android.intent.category.HOME"))
    }

    private fun source(name: String) = java.io.File("src/main/$name").readText()

    /** KONKR Pocket Advance, Siham 2027-01-01: Cocoon slid in from the left
     *  after each game; asked to come forward, as it was on Android 13 and
     *  14, it left its games for its folders. */
    @Test fun back_in_the_frontend_nothing_slides_and_its_page_is_kept() {
        val leave = source("java/fyi/slot/konkr/MainFrontend.kt")
        val poll = leave.substringAfter("fun MainActivity.pollFrontendLeave()").substringBefore("\n}")
        assertTrue("only an app no longer below slot. is asked to come forward",
            poll.contains("(FrontendLaunch.leftSince || home) && bringFrontendBack()"))
        assertEquals("nowhere else", 1, Regex("bringFrontendBack\\(\\)").findAll(poll).count())
        assertTrue("it is drawn behind slot., then slot. is no longer seen, then goes",
            poll.indexOf("uncoverFrontend()") < poll.indexOf("fadeOut(ours)") &&
                poll.indexOf("fadeOut(ours)") < poll.lastIndexOf("goUnderFrontend()"))
    }

    /** Odin 3, Siham 2027-01-02: half a second of black, then ES-DE at once
     *  was like a flash. */
    @Test fun the_frontend_comes_out_of_the_black_without_a_flash() {
        val fade = source("java/fyi/slot/konkr/MainFrontend.kt").substringAfter("fun MainActivity.fadeOut(").substringBefore("\n}")
        assertTrue("little by little", fade.contains("ofFloat(1f, 0f)") && fade.contains("seen(it.animatedValue as Float)"))
        assertTrue("a game asked for meanwhile is not faded", fade.contains("if (ours())") && fade.contains("else cancel()"))
        assertTrue("seen, and short", FrontendLaunch.FADE_MS in 120L..200L)
        for (frontend in listOf(FrontendLaunch.COCOON, "com.neogamelab.neostation", "com.iisulauncher", null))
            assertTrue("$frontend", FrontendLaunch.fadesTo(frontend))
        assertFalse("ES-DE is black until it is in front: no longer wait for it", FrontendLaunch.fadesTo("org.es_de.frontend"))
    }

    /** Retroid Pocket Classic, 2027-01-01: shown 0.15 s after, Cocoon was
     *  still sliding; 0.35 s after, it stood still, or nearly: a line of the
     *  slide was left in ES-DE (2027-01-02). */
    @Test fun the_frontend_is_shown_once_it_stands_still() {
        for (sdk in 34..36) assertEquals("Odin 3, Retroid Pocket Classic: a white line was left at ES-DE's side", 600L,
            FrontendLaunch.hiddenFor(sdk, uncoveredAt = 1_000L, now = 1_000L))
        assertEquals("the game's screen went dark meanwhile", 400L, FrontendLaunch.hiddenFor(34, 1_000L, 1_200L))
        assertEquals("a long save: at once", 0L, FrontendLaunch.hiddenFor(34, 1_000L, 9_000L))
        assertEquals("Android 12 moves nothing behind", 100L, FrontendLaunch.hiddenFor(32, 1_000L, 1_000L))
    }

    /** Retroid Pocket Classic, 2027-01-01: a game left a few seconds after
     *  slot. started, the ROM folder still being read: Cocoon took long to
     *  draw and slid in. */
    @Test fun the_rom_folders_reading_makes_way_for_the_frontend() {
        assertFalse("nothing is going out", FrontendLaunch.makesWay(uncoveredAt = 0L, now = 5_000L))
        assertTrue(FrontendLaunch.makesWay(uncoveredAt = 5_000L, now = 5_300L))
        assertFalse("never for long", FrontendLaunch.makesWay(uncoveredAt = 5_000L, now = 6_500L))
        assertTrue(source("java/fyi/slot/konkr/MainLibrary.kt").contains("shouldContinue = { FrontendLaunch.makeWay();"))
    }

    /** KONKR Pocket Advance, Siham 2027-01-01: Cocoon's page came back for
     *  half a second before the game, whose screen lit up under it. */
    @Test fun the_frontend_goes_at_once_when_the_game_comes() {
        val style = source("res/values/slot_transitions.xml").substringAfter("name=\"SlotTaskAnimation\"").substringBefore("</style>")
        val animations = Regex("(task|wallpaper)\\w+Animation\">([^<]+)<").findAll(style).map { it.groupValues[2] }.toList()
        assertEquals(16, animations.size)
        assertEquals(setOf("@anim/slot_none"), animations.toSet())
        assertTrue(source("res/anim/slot_none.xml").contains("android:duration=\"0\""))
    }

    /** KONKR Pocket Advance and Retroid Pocket Classic, 2027-01-02: dark for
     *  the game, Cocoon lit its page again until slot. was on screen. With
     *  slot. closed after each game, Android 14 had no black again. */
    @Test fun the_frontends_page_does_not_come_back_before_the_game() {
        val create = source("java/fyi/slot/konkr/PlayActivity.kt").substringAfter("fun onCreate").substringBefore("\n    }")
        assertTrue(create.contains("setContentView(View(this))"))
        assertFalse("open or closed, on every Android", create.contains("return"))
    }

    /** Retroid Pocket Classic, 2027-01-02: Cocoon draws its list again 0.4 s
     *  after it is in front, whatever app was left (RetroArch, Android's
     *  Settings). Staying longer over it first hid nothing. */
    @Test fun leaving_a_game_for_cocoon_takes_no_longer_than_for_the_others() {
        val wait = source("java/fyi/slot/konkr/MainFrontend.kt").substringAfter("fun drawnAgainMs").substringBefore("\n")
        assertFalse(wait.contains("COCOON"))
    }

    /** The same with slot. closed: Android slid its start screen in. */
    @Test fun a_closed_slot_starts_from_black_over_the_frontend() {
        val theme = source("res/values/slot_launch_theme.xml").substringAfter("name=\"Theme.Slot.Play\"").substringBefore("</style>")
        assertTrue("no start screen for a translucent one", theme.contains("windowIsTranslucent\">true"))
        assertTrue("black until slot. covers it", source("java/fyi/slot/konkr/PlayActivity.kt")
            .substringAfter("fun onStop()").contains("finishAndRemoveTask()"))
    }

    /** Retroid Pocket Nova, 2027-01-02: closed by Android, PlayActivity left
     *  its task behind, one for each game. */
    @Test fun the_recent_apps_keep_one_slot_however_many_games_were_started() {
        assertFalse(source("AndroidManifest.xml").contains("noHistory"))
    }

    /** Retroid Pocket Nova, 2026-12-31: chosen as the Home app, Cocoon and
     *  ES-DE slid in after each game; after Home, leaving a game opened a
     *  second ES-DE, white, and ended on slot.'s shelf. */
    @Test fun the_home_app_comes_back_as_its_home_button_brings_it() {
        val back = java.io.File("src/main/java/fyi/slot/konkr/MainFrontend.kt").readText()
            .substringAfter("fun MainActivity.bringFrontendBack()").substringBefore("\n}")
        assertTrue("its Home screen, not its icon's",
            back.contains("if (SlotHome.defaultPackage(this) == pkg) SlotHome.homeOf(pkg)"))
    }

    /** RG Rotate, 2026-12-31: slot. being the Home app, ES-DE slid away to
     *  the left before the game's screen lit up. */
    @Test fun a_frontend_never_slides_away_when_slot_is_the_home_app() {
        assertTrue("a frontend's game", SlotHome.crossesStill(frontend = true, androidGame = false))
        assertTrue("back from an Android game", SlotHome.crossesStill(frontend = false, androidGame = true))
        assertFalse("slot.'s icon opens as any app", SlotHome.crossesStill(frontend = false, androidGame = false))
        val home = java.io.File("src/main/java/fyi/slot/konkr/SlotHome.kt").readText()
        val forward = home.substringAfter("private fun forward(").substringBefore("return true")
        assertTrue(forward.contains("if (still) to.addFlags(stillFlag("))
        assertTrue(forward.contains("if (still) AndroidGames.noTransition(activity)"))
    }

    /** Odin 3 (Android 15), 2027-01-01: with slot. closed, Cocoon slid away
     *  with a white edge before the game's screen. */
    @Test fun cocoon_never_slides_away_when_its_game_opens_slot() {
        val still = android.content.Intent.FLAG_ACTIVITY_NO_ANIMATION
        for (sdk in 30..36) assertEquals("Android API $sdk, slot. closed", still, SlotHome.stillFlag(sdk, opens = true))
        assertEquals("Android 13, slot. open", still, SlotHome.stillFlag(33, opens = false))
        assertEquals("Android 14 keeps the scale-up only without it", 0, SlotHome.stillFlag(34, opens = false))
    }

    /** The RG Rotate, slot. as its Home app: Android's recent apps came up
     *  after a game started by something with no screen of its own. */
    @Test fun with_no_app_to_go_back_to_the_home_app_shows_its_shelf() {
        assertTrue(FrontendLaunch.staysOnShelf(home = true, broughtBack = false))
        assertFalse(FrontendLaunch.staysOnShelf(home = true, broughtBack = true))
        assertFalse("an app is under slot. there", FrontendLaunch.staysOnShelf(home = false, broughtBack = false))
    }

    /** Siham 2026-12-31: the logo came between the frontend and the game when
     *  slot. had been closed, and hid the game's first 0.8 s. */
    @Test fun a_frontends_game_starts_without_slots_logo() {
        assertFalse(StartSplash.showsLogo(frontendGame = true, broughtBack = false))
        assertEquals("nothing over the game", 0L, StartSplash.staysFor(logo = false))
        assertTrue("from its icon, or as Home", StartSplash.showsLogo(frontendGame = false, broughtBack = false))
        assertTrue("back on its shelf", StartSplash.showsLogo(frontendGame = true, broughtBack = true))
        val theme = java.io.File("src/main/res/values/slot_launch_theme.xml").readText()
        assertTrue("Android's own start screen, as dark",
            theme.contains(Regex("windowSplashScreenBackground\"[^>]*>@color/slot_start_background<")))
    }

    /** Siham 2027-01-01: with slot. closed, the game was sometimes just there,
     *  its screen not seen coming on: Android's start screen was still over it. */
    @Test fun the_screen_of_a_game_is_seen_coming_on_with_slot_closed_before() {
        assertTrue(StartSplash.gameWaits(frontendGame = true, broughtBack = false))
        assertFalse("from its icon, nothing waits", StartSplash.gameWaits(frontendGame = false, broughtBack = false))
        assertTrue("Android 12 showed slot. 0.1 s after the game's screen came on",
            source("java/fyi/slot/konkr/MainActivity.kt").substringAfter("fun onEnterAnimationComplete()")
                .substringBefore("override").contains("slotIsSeen()"))
        val bare = { folder: String -> java.io.File("src/main/res/$folder/slot_launch_theme.xml").readText()
            .substringAfter("name=\"slot_opens_bare\">").substringBefore("<") }
        assertEquals("Android 11 has none", listOf("false", "true"), listOf("values", "values-v31").map(bare))
        val theme = java.io.File("src/main/res/values/slot_launch_theme.xml").readText()
            .substringAfter("name=\"Theme.Slot\"").substringBefore("</style>")
        assertTrue(theme.contains("windowDisablePreview\">@bool/slot_opens_bare<"))
        assertTrue("no grey as it goes", theme.contains("windowBackground\">@color/slot_start_background<"))
        val splash = source("java/fyi/slot/konkr/MainSplash.kt")
        assertTrue("the game waits for slot. to be seen", splash.contains("nativeStartScreen(true)") &&
            splash.substringAfter("fun MainActivity.slotIsSeen()").substringBefore("\n\n").contains("nativeStartScreen(false)"))
    }

    /** Retroid Pocket Classic and Odin 3 (Android 14 and 15), 2027-01-02:
     *  Android's start screen brought its status bar, half a second before
     *  each game. */
    @Test fun androids_status_bar_never_shows_before_a_frontends_game() {
        val folders = java.io.File("src/main/res").listFiles { f -> java.io.File(f, "slot_launch_theme.xml").exists() }!!
        assertEquals("no later Android has its start screen back", setOf("values", "values-v31"), folders.map { it.name }.toSet())
    }

    /** Closed while a game was open, slot. is made again as it was, then
     *  asked for the next game: the logo stayed over it. */
    @Test fun a_game_started_after_slot_was_closed_mid_game_has_no_logo_either() {
        assertTrue(StartSplash.dropsLogo(frontendGame = true, logo = true))
        assertFalse("back on its shelf", StartSplash.dropsLogo(frontendGame = false, logo = true))
        assertFalse("none to take away", StartSplash.dropsLogo(frontendGame = true, logo = false))
        val main = java.io.File("src/main/java/fyi/slot/konkr/MainActivity.kt").readText()
        assertTrue("as the game's ask comes", main.substringAfter("override fun onNewIntent")
            .substringBefore("override fun").contains("splashForNewIntent(FrontendLaunch.asked(intent))"))
    }

    /** Retroid Pocket Nova, Siham 2026-12-31: Android's own start screen put
     *  slot.'s logo before a frontend's game, sometimes only. */
    @Test fun androids_start_screen_has_no_logo_either() {
        val themes = java.io.File("src/main/res/values/slot_launch_theme.xml").readText()
        val icons = Regex("windowSplashScreenAnimatedIcon\"[^>]*>([^<]*)<").findAll(themes).map { it.groupValues[1] }.toList()
        assertEquals(listOf("@android:color/transparent"), icons)
    }

    /** Cocoon, Siham 2026-12-31: slot. started again for a game chosen a few
     *  seconds after the last one. */
    @Test fun cocoon_leaves_slot_open_between_two_games() {
        val manifest = java.io.File("src/main/AndroidManifest.xml").readText()
        val play = manifest.substringAfter("android:name=\".PlayActivity\"").substringBefore("/>")
        assertTrue("alone in its task: Cocoon empties that one", play.contains("android:taskAffinity=\"\""))
        assertTrue("other apps start it", play.contains("android:exported=\"true\""))
        assertTrue("never seen", play.contains("Theme.Slot.Play") && play.contains("excludeFromRecents=\"true\""))
        assertTrue("slot. is the Home app, running or not",
            SlotHome.playsAsHome(isHome = true, running = true, runningAsHome = true) &&
                SlotHome.playsAsHome(isHome = true, running = false, runningAsHome = false))
        assertFalse("slot. runs in an ordinary task: that one",
            SlotHome.playsAsHome(isHome = true, running = true, runningAsHome = false))
        assertFalse(SlotHome.playsAsHome(isHome = false, running = true, runningAsHome = false))
    }

    /** Home then another game chosen in Cocoon: the old game's picture came
     *  back for 0.3 s before the new one (Retroid Pocket Nova, Siham
     *  2026-12-31). Android shows it to an app opened by its icon only. */
    @Test fun the_old_game_is_not_seen_before_the_next_one() {
        val home = java.io.File("src/main/java/fyi/slot/konkr/SlotHome.kt").readText()
        val forward = home.substringAfter("private fun forward(").substringBefore("activity.startActivity(to")
        assertTrue("a frontend's game isn't asked for as the icon does",
            forward.contains("if (FrontendLaunch.asked(activity.intent)) forAGame(to)"))
        val asked = home.substringAfter("internal fun forAGame(").substringBefore("\n    }")
        assertTrue(asked.contains("removeCategory(Intent.CATEGORY_LAUNCHER)") && asked.contains("to.action = Intent.ACTION_VIEW"))
    }

    /** slot. closed, a frontend's game waited 0.2 s behind the whole ROM
     *  folder being read again (Retroid Pocket Nova 2026-12-31). */
    @Test fun a_frontends_game_does_not_wait_for_the_rom_folder_to_be_read_again() {
        val main = java.io.File("src/main/java/fyi/slot/konkr/MainActivity.kt").readText()
        val start = main.substringAfter("if (restoreCachedLibrary(uri)) {").substringBefore("} else scanFolder(uri)")
        assertTrue(start.contains("FrontendLaunch.asked(intent)) scanAfterFrontendGame(uri)"))
        val later = java.io.File("src/main/java/fyi/slot/konkr/MainFrontend.kt").readText()
        assertTrue("read at once for a game the library lacks", later.substringAfter("fun MainActivity.pollFrontendLook")
            .substringBefore("\n}").contains("if (scansRunning.get() == 0) scanFolder(root"))
    }

    /** A frontend's game waited for slot. to be on screen before its saves
     *  were looked for in the slot. folder (Retroid Pocket Nova 2026-12-31). */
    @Test fun the_slot_folder_is_read_once_when_a_frontends_game_starts_slot() {
        assertTrue(FrontendLaunch.folderJustAsked(1_000L, 1_030L))
        assertFalse("not asked by the start", FrontendLaunch.folderJustAsked(0L, 1_030L))
        assertFalse("the handheld slept in between", FrontendLaunch.folderJustAsked(1_000L, 90_000L))
    }

    @Test fun onlySlotsOwnCoreIsReadiedBeforeTheEngineAsks() {
        for (own in listOf("", " ", "auto", "AUTO")) assertTrue(own, FrontendLaunch.ownCore(own))
        for (named in listOf("mgba", "gpsp")) assertFalse(named, FrontendLaunch.ownCore(named))
    }

    @Test
    fun cocoon_sees_a_game_left_as_closed() {
        val cocoon = FrontendLaunch.COCOON
        assertTrue(FrontendLaunch.closes(cocoon, home = false, copying = false))
        // The save's copy goes on: slot. waits behind, as for the others.
        assertFalse(FrontendLaunch.closes(cocoon, home = false, copying = true))
        assertFalse(FrontendLaunch.closes(cocoon, home = true, copying = false))
        assertFalse(FrontendLaunch.closes("org.es_de.frontend", home = false, copying = false))
        assertFalse(FrontendLaunch.closes(null, home = false, copying = false))
    }
}
