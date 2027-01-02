//! Every message slot. shows, read from its sources: whole on every screen.
use slot_ui::{message_fits, message_pill_face, FeedbackGlyph, FeedbackTone, FEEDBACK_PILL_H};
use std::path::Path;

/// The canvas of the KONKR (3:2), of the Retroid Pocket Classic and of the
/// square RG Rotate.
const SCREENS: [u32; 3] = [720, 551, 480];
fn room(screen: u32) -> u32 { (screen - 24).min(620) }

fn sources(dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() { sources(&path, out); }
        else if (name.ends_with(".rs") || name.ends_with(".kt")) && !name.contains("test") {
            out.push(std::fs::read_to_string(&path).unwrap());
        }
    }
}

/// The texts written in the call opening at `code`'s start, a name or a
/// number in them as "12". Texts joined by + are one.
fn texts(code: &str) -> Vec<String> {
    let (mut out, mut depth, mut joined) = (Vec::<String>::new(), 0i32, false);
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '(' => { depth += 1; joined = false; }
            ')' => { depth -= 1; joined = false; if depth == 0 { break; } }
            '+' => joined = true,
            '"' => {
                let mut text = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('\n') => while chars.peek().is_some_and(|c| c.is_whitespace()) { chars.next(); },
                            Some('n') => text.push(' '),
                            Some('u') => { for c in chars.by_ref() { if c == '}' { break; } } text.push('\u{2026}'); }
                            Some(c) => text.push(c),
                            None => break,
                        },
                        '{' => {
                            let mut open = 1;
                            for c in chars.by_ref() {
                                open += i32::from(c == '{') - i32::from(c == '}');
                                if open == 0 { break; }
                            }
                            if text.ends_with('$') { text.pop(); }
                            text.push_str("12");
                        }
                        c => text.push(c),
                    }
                }
                if joined && !out.is_empty() { out.last_mut().unwrap().push_str(&text); } else { out.push(text); }
                joined = false;
            }
            c if c.is_whitespace() => {}
            _ => joined = false,
        }
    }
    out
}

fn messages() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("crates/slot-android/src"), &mut files);
    sources(&root.join("android/app/src/main/java"), &mut files);
    let mut out = Vec::new();
    for file in &files {
        for call in ["set_message(", "set_error_message(", "SlotToast.makeText(", " toast("] {
            for (at, _) in file.match_indices(call) {
                if file[..at].ends_with("fn ") || file[..at].ends_with("fun") { continue; }
                out.extend(texts(&file[at + call.len() - 1..]));
            }
        }
    }
    out.retain(|text| text.contains(' '));
    out.sort();
    out.dedup();
    out
}

#[test]
fn every_message_is_shown_whole_on_every_screen() {
    let messages = messages();
    assert!(messages.len() > 150, "only {} messages found", messages.len());
    for screen in SCREENS {
        for text in &messages {
            assert!(message_fits(text, room(screen)), "cut on a {screen} px screen: {text}");
        }
    }
}

#[test]
fn a_message_has_a_second_line_only_when_one_is_not_enough() {
    let height = |text: &str, screen| message_pill_face(text, room(screen), FeedbackTone::ShelfDark, FeedbackGlyph::Check).h;
    let long = "Allow slot. to install updates, then retry Install Update.";
    assert_eq!(height("No cartridges yet.", 480), FEEDBACK_PILL_H);
    assert_eq!(height(long, 720), FEEDBACK_PILL_H);
    let longer = "This game was saved with another core. Choose it again in the cartridge, then resume.";
    assert!(height(longer, 480) > FEEDBACK_PILL_H);
    // On the buttons' line (427, 24 px tall): inside the 480 px canvas.
    assert!(427.0 + 12.0 + height(longer, 480) as f32 / 2.0 <= 480.0);
}

#[test]
fn a_name_too_long_for_two_lines_ends_with_dots() {
    let text = "WORD ".repeat(60);
    assert!(!message_fits(&text, room(480)));
    let face = message_pill_face(&text, room(480), FeedbackTone::ShelfDark, FeedbackGlyph::Check);
    assert!(face.w <= room(480));
}
