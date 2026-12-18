//! The N64 pad on a handheld without a stick (3.6.0): the D-pad moves the
//! control stick; R2 held (slot.'s Z bit, runtime n64_trigger) turns A, Y,
//! B and X into the C buttons (right, left, down, up) and gives the D-pad
//! back to the N64's own D-pad. Mupen64Plus-Next reads the stick and the C
//! buttons from libretro's left and right sticks.

use crate::controls::bit;

/// A full push of a stick on one axis.
const FULL: i16 = 0x7fff;
/// Each axis of a diagonal: about 66 of the N64 stick's 80 on both, as far
/// as its octagonal gate lets a real stick go.
const DIAGONAL: i16 = 0x6999;

/// slot.'s buttons for an N64 game, before Controls: the face buttons that
/// play C buttons while R2 is held taken out, and the right stick they
/// push (right X, right Y). None for the stick when R2 is not held.
pub(super) fn c_buttons(slot: u16) -> (u16, Option<[i16; 2]>) {
    if slot & bit::Z == 0 {
        return (slot, None);
    }
    let axis = |plus: bool, minus: bool| match (plus, minus) {
        (true, false) => FULL,
        (false, true) => -FULL,
        _ => 0,
    };
    let x = axis(slot & bit::A != 0, slot & bit::Y != 0);
    let y = axis(slot & bit::B != 0, slot & bit::X != 0);
    (
        slot & !(bit::A | bit::B | bit::X | bit::Y | bit::Z),
        Some([x, y]),
    )
}

/// The core's buttons and sticks (left X, left Y, right X, right Y) for
/// a frame: the D-pad becomes the stick unless R2 holds the C buttons.
pub(super) fn sticks(core: u16, c: Option<[i16; 2]>) -> (u16, [i16; 4]) {
    if let Some([cx, cy]) = c {
        return (core, [0, 0, cx, cy]);
    }
    let dpad = bit::UP | bit::DOWN | bit::LEFT | bit::RIGHT;
    let x = i16::from(core & bit::RIGHT != 0) - i16::from(core & bit::LEFT != 0);
    let y = i16::from(core & bit::DOWN != 0) - i16::from(core & bit::UP != 0);
    let push = if x != 0 && y != 0 { DIAGONAL } else { FULL };
    (core & !dpad, [x * push, y * push, 0, 0])
}

/// The HD texture pack Android linked for this game (3.6.0): its link in
/// GLideN64's cache folder, <system>/Mupen64plus/cache, to the pack read
/// where the player put it (N64Textures.kt). Some(true) for a streamed
/// .hts, Some(false) for a whole .htc, None when the game has none.
pub(super) fn texture_pack(system_dir: &std::path::Path) -> Option<bool> {
    let entries = std::fs::read_dir(system_dir.join("Mupen64plus").join("cache")).ok()?;
    let mut found = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        // A link whose pack can't be read any more is left out.
        if !std::fs::metadata(entry.path()).is_ok_and(|m| m.is_file()) {
            continue;
        }
        if name.ends_with("_hirestextures.hts") {
            return Some(true);
        }
        if name.ends_with("_hirestextures.htc") {
            found = Some(false);
        }
    }
    found
}

/// Mupen64Plus-Next's and Joey64's options for that pack: GLideN64's HD
/// textures, its cache read (.htc, gzip) or streamed (.hts, file storage).
/// The pack is loaded whatever its build options (no texture folder
/// beside it: TxHiResCache loads it forced).
pub(super) fn texture_options(streamed: bool) -> [(&'static str, &'static str); 4] {
    [
        ("mupen64plus-txHiresEnable", "True"),
        ("mupen64plus-EnableTextureCache", "True"),
        ("mupen64plus-txCacheCompression", "True"),
        ("mupen64plus-EnableEnhancedHighResStorage", if streamed { "True" } else { "False" }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_d_pad_pushes_the_stick_and_leaves_the_n64_d_pad_alone() {
        assert_eq!(sticks(bit::RIGHT | bit::B, None), (bit::B, [FULL, 0, 0, 0]));
        assert_eq!(sticks(bit::UP, None), (0, [0, -FULL, 0, 0]));
        assert_eq!(
            sticks(bit::UP | bit::LEFT, None),
            (0, [-DIAGONAL, -DIAGONAL, 0, 0])
        );
        assert_eq!(sticks(bit::LEFT | bit::RIGHT, None), (0, [0, 0, 0, 0]));
    }

    #[test]
    fn r2_held_makes_the_face_buttons_c_buttons_and_the_d_pad_the_n64_s() {
        let (slot, c) = c_buttons(bit::Z | bit::A | bit::X | bit::UP | bit::START);
        assert_eq!(
            slot,
            bit::UP | bit::START,
            "A and X play C buttons, not A and B"
        );
        assert_eq!(c, Some([FULL, -FULL]), "C right and C up");
        assert_eq!(
            sticks(bit::UP | bit::START, c),
            (bit::UP | bit::START, [0, 0, FULL, -FULL])
        );
        let (slot, c) = c_buttons(bit::Y | bit::B);
        assert_eq!(
            (slot, c),
            (bit::Y | bit::B, None),
            "without R2 they are B and A"
        );
    }

    #[test]
    fn a_linked_texture_pack_turns_hd_textures_on() {
        let dir = std::env::temp_dir().join(format!("slot-n64-tex-{}", std::process::id()));
        let cache = dir.join("Mupen64plus").join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        assert_eq!(super::texture_pack(&dir), None);
        std::fs::write(cache.join("SUPER MARIO 64_HIRESTEXTURES.htc"), b"x").unwrap();
        assert_eq!(super::texture_pack(&dir), Some(false));
        std::fs::write(cache.join("SUPER MARIO 64_HIRESTEXTURES.hts"), b"x").unwrap();
        assert_eq!(super::texture_pack(&dir), Some(true));
        assert!(super::texture_options(true).contains(&("mupen64plus-EnableEnhancedHighResStorage", "True")));
        assert!(super::texture_options(false).contains(&("mupen64plus-txHiresEnable", "True")));
        // A link to a pack that's gone counts for nothing.
        std::fs::remove_file(cache.join("SUPER MARIO 64_HIRESTEXTURES.hts")).unwrap();
        std::fs::remove_file(cache.join("SUPER MARIO 64_HIRESTEXTURES.htc")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("gone"), cache.join("ZELDA_HIRESTEXTURES.hts")).unwrap();
            assert_eq!(super::texture_pack(&dir), None);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
