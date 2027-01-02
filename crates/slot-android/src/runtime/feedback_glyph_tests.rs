use super::shelf_feedback_glyph as glyph;
use slot_ui::FeedbackGlyph as G;

#[test]
fn each_message_shows_what_it_is() {
    for (words, want) in [
        ("Cart shared.", G::Check), ("Controls reset to default.", G::Check), ("Game shown", G::Check),
        ("Cartridge saved.", G::Check), ("Label updated.", G::Check), ("Code copied. Send it to your friend.", G::Check),
        ("Couldn't share this cart.", G::Warning), ("Insert the SD card", G::Warning),
        ("Choose your ROM folder first.", G::Warning), ("Controller 2 disconnected.", G::Warning),
        ("Multiplayer needs the Snes9x core.", G::Warning), ("Not available during Multiplayer.", G::Warning),
        ("Reinsert the cartridge to link again.", G::Link), ("Press A, then reinsert to play solo.", G::Link), ("Controller 2 is off during Multiplayer.", G::Link),
        ("Run-Ahead off to protect saves.", G::Speed), ("Save protected. Eject again to quit.", G::Save),
        ("This shader already corrects color.", G::Palette), ("System order saved", G::Move),
        ("Added to Favorites", G::Star), ("No states yet. SELECT + R1 saves one.", G::Info),
        ("Cancelled.", G::Info), ("Already on your shelf.", G::Info), ("BIOS ready. Used from your next game.", G::Check),
    ] {
        assert_eq!(glyph(words, false), want, "{words}");
    }
    assert_eq!(glyph("Anything", true), G::Warning);
}

#[test]
fn a_long_message_of_something_done_wears_no_warning() {
    for done in ["BIOS ready. Used from your next game.", "slot. folder ready.",
        "slot. folder ready: your saves and settings are back.", "Code copied. Send it to your friend.",
        "Game saved. The copy for the other core will be made later.", "Signed out of RA. Unlocks kept.",
        "Signed in as Player."] {
        assert_eq!(glyph(done, true), G::Check, "{done}");
    }
    for wrong in ["Too many games: 40 ready, rest skipped.", "Now choose your BIOS folder.",
        "BIOS folder unavailable. BIOS kept.", "ROM folder too big: some games skipped.",
        "Couldn't import BIOS. Check the folder.", "Sign-out unfinished. Unlocks kept."] {
        assert_eq!(glyph(wrong, true), G::Warning, "{wrong}");
    }
}
