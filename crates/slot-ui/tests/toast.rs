use slot_store::GbPalette;
use slot_ui::{toast_face, toast_rect, Draw, Hud, HudKind, Toast, out_w, PLATE_H};

#[test]
fn saving_and_loading_say_which_one_happened() {
    assert_eq!(Toast::StateSaved.text(), "State Saved");
    assert_eq!(Toast::StateLoaded.text(), "State Loaded");
}

#[test]
fn the_link_shortcut_on_the_wrong_core_says_to_switch() {
    assert_eq!(Toast::NeedsGpsp.text(), "Use gpSP to link");
    let f = toast_face(Toast::NeedsGpsp);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn a_cart_gpsp_cannot_link_says_there_is_no_link() {
    assert_eq!(Toast::NoLink.text(), "Can't link this game");
    let f = toast_face(Toast::NoLink);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn the_banner_says_what_happened_and_never_what_is_on_screen() {
    let all = Toast::all();
    assert_eq!(
        all[..14],
        [
            Toast::StateSaved,
            Toast::StateLoaded,
            Toast::NeedsGpsp,
            Toast::NoLink,
            Toast::LinkEnded,
            Toast::PeerEnded,
            Toast::BiosMismatch,
            Toast::ColourOn,
            Toast::ColourOff,
            Toast::ShaderOff,
            Toast::ShaderLcd3x,
            Toast::ShaderGrid,
            Toast::ShaderDot,
            Toast::ShaderSimpletex,
        ],
        "a banner was added or dropped: every face is uploaded by its place in this list"
    );
    let palettes = Toast::Palette(GbPalette::all().next().unwrap()).index();
    let suns = Toast::Sun(0).index();
    let motions = Toast::Motion(1).index();
    assert_eq!(
        all[palettes..suns],
        GbPalette::all().map(Toast::Palette).collect::<Vec<_>>()[..],
        "the palette banners do not follow the fixed ones in palette order"
    );
    assert_eq!(
        all[suns..motions],
        (0..=10).map(Toast::Sun).collect::<Vec<_>>()[..],
        "the sun banners follow the palettes, 0 to 10"
    );
    assert_eq!(
        all[motions..motions + 10],
        (1..=10).map(Toast::Motion).collect::<Vec<_>>()[..],
        "the sensitivity banners close the list, 1 to 10"
    );
    for (i, t) in all.iter().enumerate() {
        assert_eq!(t.index(), i, "{t:?} does not answer to its own place");
        let f = toast_face(*t);
        assert!(
            f.rgba.chunks(4).any(|p| p[3] > 0),
            "{t:?} rastered to a blank banner"
        );
    }
}

#[test]
fn every_toast_is_vertically_centred_in_its_atlas_cell() {
    let rows = |t: Toast| {
        let f = toast_face(t);
        let inked: Vec<usize> = (0..f.h as usize)
            .filter(|y| (0..f.w as usize).any(|x| f.rgba[(y * f.w as usize + x) * 4 + 3] > 0))
            .collect();
        let first = *inked.first().expect("the banner is blank");
        let last = *inked.last().expect("the banner is blank");
        (first, last)
    };
    let (top, bottom) = rows(Toast::StateSaved);
    for t in Toast::all() {
        let (a, b) = rows(t);
        assert!(
            a.abs_diff(top) <= 1 && b.abs_diff(bottom) <= 1,
            "{t:?} sits on rows {a}..{b} where the others sit on {top}..{bottom}, so it was shrunk to fit"
        );
    }
}

#[test]
fn a_toast_fades_on_the_same_curve_as_the_bar() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    assert!(h.toast_visible(2_499));
    assert!(!h.toast_visible(2_500));
}

#[test]
fn a_link_end_in_two_sentences_stays_long_enough_to_be_read() {
    let mut h = Hud::new();
    h.toast(Toast::LinkLostOwnGameBack, 1_000);
    assert!(h.toast_visible(3_999));
    assert!(!h.toast_visible(4_000));
}

#[test]
fn saying_the_same_thing_twice_re_shows_it_rather_than_stacking() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    h.toast(Toast::StateSaved, 2_400);
    assert_eq!(h.said(3_400), Some(Toast::StateSaved), "it did not re-show");
    assert_eq!(h.said(3_900), None, "it never faded");
}

#[test]
fn a_second_banner_replaces_the_first() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    h.toast(Toast::LinkEnded, 1_100);
    assert_eq!(h.said(1_200), Some(Toast::LinkEnded));
}

#[test]
fn a_toast_is_centred() {
    let (x, _, w, _) = toast_rect();
    assert_eq!(x + w / 2.0, out_w() as f32 / 2.0);
}

#[test]
fn a_toast_carries_its_own_translucent_pill() {
    let f = toast_face(Toast::StateSaved);
    let dark = f
        .rgba
        .chunks(4)
        .any(|p| p[3] > 0 && p[0] < 0x40 && p[1] < 0x40 && p[2] < 0x40);
    assert!(dark, "there is nothing dark behind the type");
    assert_eq!(f.rgba[3], 0, "outside the pill must remain transparent");
}

#[test]
fn a_toast_stays_in_the_top_band_without_a_full_width_plate() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 0);
    let mut out = Vec::new();
    h.draw(0, &mut out);
    assert!(!out.iter().any(|d| matches!(d, Draw::Rect { w, .. } if *w == out_w() as f32)));
    let (_, y, _, th) = toast_rect();
    assert!(y >= 0.0 && y + th <= PLATE_H);
}

#[test]
fn a_toast_takes_the_band_from_the_bar() {
    let mut h = Hud::new();
    h.show(HudKind::Volume, 50, false, 0);
    let mut bar_only = Vec::new();
    h.draw(0, &mut bar_only);
    let bars = bar_only.len();

    h.toast(Toast::StateSaved, 0);
    let mut both = Vec::new();
    h.draw(0, &mut both);
    assert!(
        both.len() < bars,
        "the bar is still drawn underneath the toast"
    );
}

#[test]
fn a_palette_banner_names_the_palette_without_its_boot_combo() {
    let p = GbPalette::parse("GBC Dark Green →A").unwrap();
    assert_eq!(Toast::Palette(p).text(), "GBC Dark Green");
}
