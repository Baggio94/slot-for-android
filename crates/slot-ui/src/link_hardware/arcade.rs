//! The Arcade coin door. These are independent of cable and home bar indices.
use crate::{density, native_assets, CartFace};

macro_rules! asset {
    ($file:literal) => {
        include_bytes!(concat!("../../assets/link/arcade/", $file, ".png")) as &[u8]
    };
}

const BARS: [[&[u8]; 3]; 2] = [
    [
        asset!("bar_original"),
        asset!("bar_dark"),
        asset!("bar_light"),
    ],
    [
        asset!("bar_original_square"),
        asset!("bar_dark_square"),
        asset!("bar_light_square"),
    ],
];

const LIGHTS: [[&[u8]; 4]; 2] = [
    [
        asset!("lamp_1_off"),
        asset!("lamp_1_in"),
        asset!("lamp_1_on"),
        asset!("lamp_1_pulse"),
    ],
    [
        asset!("lamp_2_off"),
        asset!("lamp_2_in"),
        asset!("lamp_2_on"),
        asset!("lamp_2_pulse"),
    ],
];

fn face(px: &[u8], w: u32, h: u32) -> CartFace {
    let (lw, lh) = (w / 3, h / 3);
    CartFace {
        w: lw,
        h: lh,
        rgba: native_assets::resample(px, w, h, density::px(lw), density::px(lh)),
    }
}

fn read(bytes: &[u8]) -> CartFace {
    let (px, w, h) = crate::decode_png(bytes).expect("bundled Arcade link artwork");
    face(&px, w, h)
}

/// Preserve both screws and the middle section. Only crop the two flat wings.
/// Do this in master pixels before filtering to avoid fractional seams.
pub fn cabinet(width: u32, theme: usize) -> CartFace {
    let bytes = BARS[usize::from(width == 480)][theme];
    let (px, w, h) = crate::decode_png(bytes).expect("bundled Arcade coin door");
    let target = width * 3;
    assert!((480 * 3..=w).contains(&target));
    if target == w {
        return face(&px, w, h);
    }
    let start = ((w - target) / 2 * 4) as usize;
    let edge = 46 * 3 * 4;
    let mut fitted = Vec::with_capacity((target * h * 4) as usize);
    for row in px.chunks_exact((w * 4) as usize) {
        fitted.extend_from_slice(&row[..edge]);
        fitted.extend_from_slice(&row[start + edge..start + (target * 4) as usize - edge]);
        fitted.extend_from_slice(&row[row.len() - edge..]);
    }
    face(&fitted, target, h)
}

/// The brass disc is 128 units across inside a 180-unit square with a shadow.
pub fn token() -> CartFace {
    read(asset!("token"))
}

/// Player one and two. Off, deposited, connected, peak of the shared pulse.
pub fn lamps() -> [[CartFace; 4]; 2] {
    LIGHTS.map(|row| row.map(read))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Face;
    #[test]
    fn arcade_masters_keep_their_size_on_the_panel() {
        for scale in [1.0, 4.0 / 3.0, 2.0, 3.0] {
            density::with_scale(scale, || {
                let face = token();
                assert_eq!((face.w, face.h), (180, 180));
                assert_eq!(face.texels(), (density::px(180), density::px(180)));
                assert_eq!(face.rgba[3], 0);
                for light in lamps().into_iter().flatten() {
                    assert_eq!((light.w, light.h), (136, 54));
                    assert_eq!(light.texels(), (density::px(136), density::px(54)));
                }
            });
        }
    }

    #[test]
    fn arcade_wings_never_move_the_lips_or_the_screws() {
        density::with_scale(3., || {
            for theme in 0..3 {
                let reference = cabinet(1120, theme);
                for w in [480, 512, 640, 720, 854, 1120] {
                    let actual = cabinet(w, theme);
                    assert_eq!((actual.w, actual.h), (w, 80));
                    let pixel = |f: &CartFace, x: u32, y: u32| {
                        let i = ((y * f.w * 3 + x) * 3 * 4) as usize;
                        <[u8; 4]>::try_from(&f.rgba[i..i + 4]).unwrap()
                    };
                    for x in [25, w - 25] {
                        let reference_x = if x == 25 { 25 } else { 1120 - 25 };
                        assert_eq!(pixel(&actual, x, 44), pixel(&reference, reference_x, 44));
                    }
                    for x in [w / 2 - 62, w / 2 + 62] {
                        let throat = pixel(&actual, x, 21);
                        assert_eq!(throat[3], 255);
                        assert!(throat[0] < 20);
                    }
                }
            }
        });
    }
}
