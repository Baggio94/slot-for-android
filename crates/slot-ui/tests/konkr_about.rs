use slot_ui::{sticker_face, sticker_face_handheld, sticker_face_konkr, StickerFields, STICKER_W, STICKER_H};

#[test]
fn about_reuses_the_real_slot_barcode_while_crediting_the_android_port() {
    let fields = StickerFields {
        battery: Some(85), serial: "0000130", dirty_digit: '0',
    };
    let android = sticker_face_konkr(&fields);
    let original = sticker_face(&fields);
    assert_eq!((android.w, android.h), (STICKER_W, STICKER_H));
    assert_eq!(android.rgba.len(), (STICKER_W * STICKER_H * 4) as usize);
    assert_eq!(original.rgba.len(), android.rgba.len());
    assert_ne!(android.rgba, original.rgba, "KONKR credits must not misrepresent the original's OS");
    assert!(android.rgba.chunks_exact(4).any(|p| p[3] > 0));
}

#[test]
fn other_handhelds_get_their_own_name_on_the_same_label() {
    let fields = StickerFields {
        battery: Some(58), serial: "0000130", dirty_digit: '0',
    };
    let konkr = sticker_face_konkr(&fields);
    let rpc = sticker_face_handheld(&fields, "Moorechip", "Retroid Pocket Classic", "Retroid Pocket Classic", STICKER_W);
    let other = sticker_face_handheld(&fields, "Google", "Pixel 9", "Pixel 9", STICKER_W);
    assert_eq!((rpc.w, rpc.h), (STICKER_W, STICKER_H));
    assert_eq!(rpc.rgba.len(), konkr.rgba.len());
    assert_ne!(rpc.rgba, konkr.rgba, "no KONKR logo on another handheld");
    assert_ne!(rpc.rgba, other.rgba, "each handheld shows its own name");
    // No name at all still makes a label.
    let unnamed = sticker_face_handheld(&fields, "", "", "", STICKER_W);
    assert!(unnamed.rgba.chunks_exact(4).any(|p| p[3] > 0));
}

#[test]
fn a_narrow_screen_gets_a_narrower_label_at_full_size() {
    use slot_ui::STICKER_MIN_W;
    let fields = StickerFields { battery: Some(76), serial: "0000130", dirty_digit: '0' };
    let rotate = sticker_face_handheld(&fields, "Anbernic", "RG ROTATE", "RG Rotate", 456);
    assert_eq!((rotate.w, rotate.h), (456, STICKER_H));
    assert_eq!(rotate.rgba.len(), (456 * STICKER_H * 4) as usize);
    // A plain rectangle: its bottom row is printed all along (no notch).
    let w = rotate.w as usize;
    let bottom = (STICKER_H as usize - 3) * w;
    assert!((20..w - 20).all(|x| rotate.rgba[(bottom + x) * 4 + 3] > 200));
    // Never narrower than the credits and the serial need.
    assert_eq!(sticker_face_handheld(&fields, "", "X", "X", 100).w, STICKER_MIN_W);
    assert_eq!(sticker_face_handheld(&fields, "", "X", "X", 900).w, STICKER_W);
}

/// Every handheld of the approved preview, and names as long as Android
/// allows, on every width a screen can give the label.
const HANDHELDS: [(&str, &str); 44] = [
    ("KONKR", "Pocket Advance"), ("KONKR", "Pocket BLOCK"), ("KONKR", "Pocket FIT"),
    ("Moorechip", "Retroid Pocket Classic"), ("Moorechip", "Retroid Pocket 6"), ("Moorechip", "Retroid Pocket 5"),
    ("Moorechip", "Retroid Pocket Flip 2"), ("Moorechip", "Retroid Pocket Flip 3"), ("Moorechip", "Retroid Pocket Nova"),
    ("AYANEO", "Pocket ACE"), ("AYANEO", "Pocket AIR Mini"), ("AYANEO", "Pocket DMG"), ("AYANEO", "Pocket DS"),
    ("AYANEO", "Pocket EVO"), ("AYANEO", "Pocket MICRO"), ("AYANEO", "Pocket MICRO 2"),
    ("AYANEO", "Pocket MICRO Classic"), ("AYANEO", "Pocket PLAY"), ("AYANEO", "Pocket S"),
    ("AYANEO", "Pocket S2"), ("AYANEO", "Pocket S Mini"), ("AYANEO", "Pocket VERT"),
    ("Anbernic", "RG Rotate"), ("Anbernic", "RG 477M"), ("Anbernic", "RG 47G1"), ("Anbernic", "RG DS Plus"),
    ("Anbernic", "RG Cube"), ("AYN", "Thor"), ("AYN", "Odin3"), ("AYN", "Odin2 Portal"),
    ("MANGMI", "AIR X"), ("MANGMI", "AIR Y Pro"), ("MANGMI", "Pocket Max"),
    ("Moorechip", "Retroid Pocket Duo"), ("Moorechip", "Retroid Pocket 4 Pro"), ("Moorechip", "Retroid Pocket Mini"),
    ("Moorechip", "Retroid Pocket Flip"), ("Moorechip", "Retroid Pocket"),
    ("AYANEO", "AYANEO Pocket AIR"), ("GPD", "GPD XP Plus"), ("Powkiddy", "X28"), ("abxylute", "abxylute One Pro"),
    ("abxylute", "A MODEL NAME AS LONG AS THE SIXTY-FOUR CHARACTERS ANDROID MAY GIVE"),
    ("Anbernic", "RG A MODEL NAME AS LONG AS THE SIXTY-FOUR CHARACTERS IT MAY HAVE"),
];

#[test]
fn a_makers_logo_and_model_fit_the_label_on_every_screen() {
    // The label under the barcode panel, in its own pixels.
    const PANEL_X: usize = 199;
    const PANEL_BOTTOM: usize = 127;
    let fields = StickerFields { battery: Some(85), serial: "0000130", dirty_digit: '0' };
    let mut wrong = Vec::new();
    for (maker, model) in HANDHELDS {
        for w in [440, 456, 480, 527, 599, 600, 616, 640, 660] {
            let face = sticker_face_handheld(&fields, maker, model, model, w);
            let stride = w as usize;
            let ink = |x: usize, y: usize| face.rgba[(y * stride + x) * 4] > 0x60;
            let row = |y: usize| (PANEL_X..stride - 14).filter(|x| ink(*x, y)).count();
            let (left, right) = (PANEL_X, stride - 11 - 14);
            // Printed: the logo and the name are there, ending on one edge.
            let last = (PANEL_BOTTOM..195).flat_map(|y| (left..stride - 14).filter(move |x| ink(*x, y))).max();
            if last.is_none_or(|x| x + 3 < right || x > right) { wrong.push(format!("{model} at {w}: ends at {last:?}, not {right}")); }
            // Nothing over the credits on the left.
            if (PANEL_BOTTOM..STICKER_H as usize - 4).any(|y| (left - 6..left).any(|x| ink(x, y))) {
                wrong.push(format!("{model} at {w}: over the credits"));
            }
            // A clear line before the copyright, and between the logo and
            // the name (above it, or beside it on a narrow label).
            let clear = |rows: std::ops::Range<usize>| rows.into_iter().any(|y| row(y) == 0);
            if !clear(if w < 600 { 160..176 } else { 192..204 }) { wrong.push(format!("{model} at {w}: touches the copyright")); }
            let above = w >= 600 && clear(171..176);
            if !above && model != "Retroid Pocket" {
                let blank = |x: usize| (133..if w < 600 { 168 } else { 192 }).all(|y| !ink(x, y));
                let first = (left..right).find(|x| !blank(*x)).unwrap_or(left);
                let mut run = 0;
                if !(first..right).any(|x| { run = if blank(x) { run + 1 } else { 0 }; run >= 10 }) {
                    wrong.push(format!("{model} at {w}: the logo touches the name"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// On a wide label too the name reads on from the logo (the Pocket Nova,
/// Siham 2026-12-31), at its own size; under it only when too long there.
#[test]
fn the_model_stands_beside_its_makers_logo_where_it_fits() {
    let fields = StickerFields { battery: Some(85), serial: "0000130", dirty_digit: '0' };
    // Under its logo, the name leaves clear lines between them.
    let beside = |maker: &str, model: &str, w: u32| {
        let face = sticker_face_handheld(&fields, maker, model, model, w);
        let ink = |x: usize, y: usize| face.rgba[(y * w as usize + x) * 4] > 0x60;
        !(171..176).any(|y| !(199..w as usize - 14).any(|x| ink(x, y)))
    };
    for (maker, model, w) in [("Moorechip", "Retroid Pocket Nova", 616), ("Moorechip", "Retroid Pocket 6", 660),
        ("AYN", "Odin3", 660), ("Anbernic", "RG 477M", 616), ("AYANEO", "Pocket ACE", 660),
        ("GPD", "GPD XP Plus", 660)] {
        assert!(beside(maker, model, w), "{model} at {w} is under its logo");
    }
    assert!(!beside("KONKR", "Pocket Advance", 660), "original Slot's layout");
    assert!(!beside("abxylute", "A MODEL NAME AS LONG AS THE SIXTY-FOUR CHARACTERS ANDROID MAY GIVE", 660));
}

/// Black or white only, whatever colour a maker gives its logo.
#[test]
fn a_makers_logo_never_brings_its_colour() {
    let fields = StickerFields { battery: Some(85), serial: "0000130", dirty_digit: '0' };
    for (maker, model) in HANDHELDS {
        let face = sticker_face_handheld(&fields, maker, model, model, STICKER_W);
        for p in face.rgba.chunks_exact(4).filter(|p| p[3] == 255) {
            let (low, high) = (p[..3].iter().min().unwrap(), p[..3].iter().max().unwrap());
            assert!(high - low <= 5, "{model}: a coloured pixel {p:?}");
        }
    }
}

/// $SCRATCH_LABELS: every label, to look at.
#[test]
fn render_labels() {
    let Ok(dir) = std::env::var("SCRATCH_LABELS") else { return };
    slot_ui::density::set_scale(2.0);
    let fields = StickerFields { battery: Some(85), serial: "0000130", dirty_digit: '0' };
    for (n, (maker, model)) in HANDHELDS.iter().enumerate() {
        for w in [456, 527, 660] {
            let face = if n == 0 && w == 660 { sticker_face_konkr(&fields) }
                else { sticker_face_handheld(&fields, maker, model, model, w) };
            std::fs::write(format!("{dir}/{n:02}-{w}-{}x{}.rgba", w * 2, STICKER_H * 2), &face.rgba).unwrap();
        }
    }
}
