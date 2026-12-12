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
