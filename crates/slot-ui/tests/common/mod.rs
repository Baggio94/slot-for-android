//! Shared by the cart tests.
#![allow(dead_code)]

use slot_store::{Cart, Platform};

/// The carts of a test card, as the library would list them: the ROMs under
/// Games/<system>, each with its Labels/<system>/<stem>.png when there is one
/// and, for the GBA, the header title and game code.
pub fn scan(root: &std::path::Path) -> std::io::Result<Vec<Cart>> {
    let mut carts = Vec::new();
    for platform in Platform::ALL {
        let Ok(entries) = std::fs::read_dir(root.join("Games").join(platform.dir_name())) else { continue };
        let mut roms: Vec<_> = entries.flatten().map(|e| e.path())
            .filter(|p| p.is_file() && platform.accepts(p)).collect();
        roms.sort();
        for rom in roms {
            let stem = slot_store::cart_stem(rom.file_name().unwrap().to_str().unwrap()).to_string();
            let label = root.join("Labels").join(platform.dir_name()).join(format!("{stem}.png"));
            let field = |at: std::ops::Range<usize>| std::fs::read(&rom).ok()
                .and_then(|b| b.get(at).map(|t| String::from_utf8_lossy(t)
                    .trim_end_matches('\0').trim().to_string()))
                .unwrap_or_default();
            let (title, code) = match platform {
                Platform::Gba => (field(0xa0..0xac), field(0xac..0xb0)),
                _ => (slot_store::gb::title(&rom).unwrap_or_default(), String::new()),
            };
            carts.push(Cart { platform, stem, rom, label: label.is_file().then_some(label), title,
                code, shell: None, battery: false });
        }
    }
    Ok(carts)
}
