//! Every feedback pill, icon and in-game toast from the real renderer, on the
//! grounds they are shown on (dark and light shelves, a game picture).
//! cargo run -p slot-ui --example feedback_preview -- OUT_DIR [DENSITY]
use std::path::{Path, PathBuf};

use slot_ui::{density, feedback_pill_face, task_pill_face, task_pill_success_face, toast_face,
    ra_card_face, ra_card_motion, ra_card_width, FeedbackGlyph as G, FeedbackTone as T, RaBadge, RaCard,
    RaSync, Toast, FEEDBACK_PILL_H, RA_BADGE};

struct Sheet { w: u32, h: u32, rgba: Vec<u8> }

impl Sheet {
    fn new(w: u32, h: u32) -> Self { Sheet { w, h, rgba: vec![0; (w * h * 4) as usize] } }
    fn fill(&mut self, y0: u32, h: u32, rgb: [u8; 3]) {
        for y in y0..(y0 + h).min(self.h) {
            for x in 0..self.w {
                let i = ((y * self.w + x) * 4) as usize;
                self.rgba[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
    }
    /// Straight alpha over, at texel resolution.
    fn blit(&mut self, x0: u32, y0: u32, rgba: &[u8], w: u32, h: u32) {
        let (tw, th) = density::texels(w, h, rgba.len());
        for y in 0..th {
            for x in 0..tw {
                let (dx, dy) = (x0 + x, y0 + y);
                if dx >= self.w || dy >= self.h { continue; }
                let s = ((y * tw + x) * 4) as usize;
                let d = ((dy * self.w + dx) * 4) as usize;
                let a = rgba[s + 3] as u32;
                for c in 0..3 {
                    self.rgba[d + c] = ((rgba[s + c] as u32 * a + self.rgba[d + c] as u32 * (255 - a)) / 255) as u8;
                }
            }
        }
    }
    /// As blit, for texels already cut to `tw` x `th`.
    fn blit_texels(&mut self, x0: u32, y0: u32, rgba: &[u8], tw: u32, th: u32) {
        for y in 0..th {
            for x in 0..tw {
                let (dx, dy) = (x0 + x, y0 + y);
                if dx >= self.w || dy >= self.h { continue; }
                let s = ((y * tw + x) * 4) as usize;
                let d = ((dy * self.w + dx) * 4) as usize;
                let a = rgba[s + 3] as u32;
                for c in 0..3 {
                    self.rgba[d + c] = ((rgba[s + c] as u32 * a + self.rgba[d + c] as u32 * (255 - a)) / 255) as u8;
                }
            }
        }
    }
    fn save(&self, dir: &Path, name: &str) {
        let file = std::io::BufWriter::new(std::fs::File::create(dir.join(name)).unwrap());
        let mut png = png::Encoder::new(file, self.w, self.h);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.write_header().unwrap().write_image_data(&self.rgba).unwrap();
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("OUT_DIR"));
    density::set_scale(args.next().map_or(1.0, |v| v.parse().unwrap()));
    std::fs::create_dir_all(&dir).unwrap();
    let px = |v: u32| density::px(v);

    // Shelf and collection messages, each with its icon, on a dark then a
    // light shelf.
    let shelf: [(&str, G); 12] = [
        ("1 GAME SELECTED", G::Check), ("3 GAMES SELECTED", G::Check),
        ("ADD TO COLLECTION", G::Add), ("REMOVE FROM COLLECTION", G::Remove),
        ("HIDE GAME", G::Hidden), ("MOVE GAMES   2 / 7", G::Move),
        ("ADD TO FAVORITES", G::Star), ("Added to Favorites", G::Star),
        ("Removed from Pokemon", G::Remove), ("12 collections already. Remove one to make another.", G::Warning),
        ("Achievement unlocked", G::Trophy), ("Library updated", G::Info),
    ];
    let row = px(FEEDBACK_PILL_H + 12);
    let width = px(720);
    for (tone, ground, name) in [(T::ShelfDark, [34, 38, 44], "feedback_shelf_dark.png"),
                                 (T::ShelfLight, [226, 224, 218], "feedback_shelf_light.png")] {
        let mut sheet = Sheet::new(width, row * shelf.len() as u32 + px(12));
        sheet.fill(0, sheet.h, ground);
        for (i, (words, glyph)) in shelf.iter().enumerate() {
            let f = feedback_pill_face(words, 620, FEEDBACK_PILL_H, tone, *glyph);
            let x = (width - px(f.w)) / 2;
            sheet.blit(x, px(12) + row * i as u32, &f.rgba, f.w, f.h);
        }
        sheet.save(&dir, name);
    }

    // Every in-game toast, over a mid-grey game picture.
    let toasts = Toast::all();
    let cols = 3u32;
    let (cw, ch) = slot_ui::toast_box();
    let rows = (toasts.len() as u32).div_ceil(cols);
    let mut sheet = Sheet::new(px(cw) * cols + px(16) * (cols + 1), (px(ch) + px(10)) * rows + px(10));
    sheet.fill(0, sheet.h, [92, 120, 96]);
    for (i, t) in toasts.into_iter().enumerate() {
        let f = toast_face(t);
        let (c, r) = (i as u32 % cols, i as u32 / cols);
        sheet.blit(px(16) + c * (px(cw) + px(16)), px(10) + r * (px(ch) + px(10)), &f.rgba, f.w, f.h);
    }
    sheet.save(&dir, "toasts_in_game.png");

    // The task rail beside them, for its smaller status style.
    let mut sheet = Sheet::new(px(400), px(90));
    sheet.fill(0, sheet.h, [34, 38, 44]);
    for (i, f) in [task_pill_face("LIBRARY 3/12", 1, Some(0.25), false),
                   task_pill_face("RomM unreachable", 0, None, true),
                   task_pill_success_face("LIBRARY UPDATED", 0, [245, 242, 239])].iter().enumerate() {
        sheet.blit(px(12), px(8) + px(28) * i as u32, &f.rgba, f.w, f.h);
    }
    sheet.save(&dir, "task_rail.png");
    ra_popups(&dir);
    println!("feedback pills, icons, in-game toasts and task rail exported");
}

/// A plain game-like picture (sky, hills, ground, a few blocks), drawn
/// here so the sheets need no game's art.
fn game_scene(sheet: &mut Sheet, x0: u32, y0: u32, w: u32, h: u32) {
    for y in 0..h {
        for x in 0..w {
            let fy = y as f32 / h as f32;
            let fx = x as f32 / w as f32;
            let hill = 0.62 + 0.06 * (fx * 9.0).sin() + 0.03 * (fx * 23.0).cos();
            let rgb = if fy > 0.86 { if (x / 12 + y / 12) % 2 == 0 { [176, 104, 52] } else { [150, 86, 40] } }
                else if fy > hill { [84, 164, 72] }
                else { let t = fy / hill; [(92.0 + 60.0 * t) as u8, (148.0 + 50.0 * t) as u8, (236.0 - 10.0 * t) as u8] };
            let block = (0.30..0.36).contains(&fy) && ((0.48..0.54).contains(&fx) || (0.58..0.64).contains(&fx) || (0.68..0.74).contains(&fx));
            let rgb = if block { if (x + y) % 9 == 0 { [120, 60, 20] } else { [214, 150, 60] } } else { rgb };
            let i = (((y0 + y) * sheet.w + x0 + x) * 4) as usize;
            if i + 4 <= sheet.rgba.len() { sheet.rgba[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]); }
        }
    }
}

/// The RetroAchievements popup (3.2.3-beta16) on a game screen of the
/// KONKR's shape, in each state, then its motion frame by frame.
fn ra_popups(dir: &Path) {
    let px = |v: u32| density::px(v);
    let screen = (720u32, 480u32);
    let max_w = screen.0 * 85 / 100;
    // A badge picture: a plain square with a mark, as RA badges are 64x64.
    let mut badge = vec![0u8; 64 * 64 * 4];
    for y in 0..64u32 { for x in 0..64u32 {
        let ring = ((x as f32 - 31.5).hypot(y as f32 - 31.5) - 20.0).abs() < 5.0;
        let c: [u8; 4] = if ring { [250, 214, 90, 255] } else { [40 + x as u8, 90, 170 - x as u8, 255] };
        badge[((y * 64 + x) * 4) as usize..((y * 64 + x) * 4 + 4) as usize].copy_from_slice(&c);
    }}
    let image = RaBadge::Image(&badge, 64, 64);
    let cards: [(RaCard, &str); 8] = [
        (RaCard { heading: "RETROACHIEVEMENTS", online: Some(true), title: "After Burner", subtitle: "3 of 34 unlocked",
            bar: Some(3.0 / 34.0), sync: None, badge: image }, "game start, online"),
        (RaCard { heading: "RETROACHIEVEMENTS", online: Some(false), title: "Balloon Kid", subtitle: "1 of 16 unlocked",
            bar: Some(1.0 / 16.0), sync: None, badge: RaBadge::Ra }, "game start, offline, its picture not there yet"),
        (RaCard { heading: "ACHIEVEMENT EARNED", online: None, title: "Sky High", subtitle: "Reach stage 4 without losing a balloon",
            bar: Some(1.0), sync: Some(RaSync::Sending), badge: image }, "unlock, sending"),
        (RaCard { heading: "ACHIEVEMENT EARNED", online: None, title: "Pop Star", subtitle: "Pop 50 balloons in one flight",
            bar: Some(1.0), sync: Some(RaSync::Waiting), badge: RaBadge::Star }, "unlock offline, sent once online"),
        (RaCard { heading: "ACHIEVEMENT EARNED", online: None, title: "Sky High", subtitle: "Reach stage 4 without losing a balloon",
            bar: Some(1.0), sync: Some(RaSync::Synced), badge: image }, "unlock, synced"),
        (RaCard { heading: "ACHIEVEMENT EARNED", online: None, title: "A very long achievement name to check the ellipsis",
            subtitle: "A long description, to see how the card behaves at its widest on this screen",
            bar: Some(1.0), sync: Some(RaSync::Synced), badge: image }, "longest"),
        (RaCard { heading: "GAME COMPLETED", online: None, title: "After Burner", subtitle: "All 34 achievements unlocked",
            bar: Some(1.0), sync: None, badge: image }, "every achievement unlocked"),
        (RaCard { heading: "RETROACHIEVEMENTS", online: None, title: "3 achievements synced", subtitle: "",
            bar: None, sync: Some(RaSync::Synced), badge: RaBadge::None }, "plain line"),
    ];
    let (sw, sh) = (px(screen.0), px(screen.1));
    let gap = px(16);
    let mut sheet = Sheet::new(sw * 2 + gap * 3, (sh + gap) * 4 + gap);
    sheet.fill(0, sheet.h, [24, 24, 26]);
    for (i, (card, _)) in cards.iter().enumerate() {
        let (c, r) = (i as u32 % 2, i as u32 / 2);
        let (x0, y0) = (gap + c * (sw + gap), gap + r * (sh + gap));
        game_scene(&mut sheet, x0, y0, sw, sh);
        let f = ra_card_face(card, ra_card_width(card, max_w));
        sheet.blit(x0 + px(12), y0 + px(12), &f.rgba, f.w, f.h);
    }
    sheet.save(dir, "ra_popup_states.png");

    // Its motion: the badge slides down, the card unfolds, holds, folds back
    // and slides up (RetroArch's phases), cut where the frame is.
    let card = cards[2].0;
    let w = ra_card_width(&card, max_w);
    let f = ra_card_face(&card, w);
    let (fw, fh) = density::texels(f.w, f.h, f.rgba.len());
    let frame = (px(w + 40), px(100));
    let times = [80u64, 200, 330, 420, 560, 700, 2500, 4800, 4990, 5150, 5260];
    let mut sheet = Sheet::new(frame.0 + gap * 2, (frame.1 + gap) * times.len() as u32 + gap);
    sheet.fill(0, sheet.h, [24, 24, 26]);
    for (i, ms) in times.iter().enumerate() {
        let y0 = gap + i as u32 * (frame.1 + gap);
        game_scene(&mut sheet, gap, y0, frame.0, frame.1);
        let (slide, unfold) = ra_card_motion(*ms, slot_ui::RA_FOLD_MS);
        let top = 12.0 - (f.h as f32 + 14.0) * (1.0 - slide);
        let visible = RA_BADGE as f32 + (w - RA_BADGE) as f32 * unfold;
        let cut = ((visible * density::scale()).round() as u32).min(fw);
        let skip = (-top * density::scale()).max(0.0) as u32;
        if skip >= fh { continue; }
        let rows = fh - skip;
        let mut part = vec![0u8; (cut * rows * 4) as usize];
        for y in 0..rows { for x in 0..cut {
            let s = (((y + skip) * fw + x) * 4) as usize;
            let d = ((y * cut + x) * 4) as usize;
            part[d..d + 4].copy_from_slice(&f.rgba[s..s + 4]);
        }}
        let dy = (top.max(0.0) * density::scale()) as u32;
        sheet.blit_texels(gap + px(12), y0 + dy, &part, cut, rows);
    }
    sheet.save(dir, "ra_popup_motion.png");

    // The bottom-right indicators, as RetroArch places them: the challenges'
    // badges in a row, the progress tracker above them.
    let mut sheet = Sheet::new(sw + gap * 2, sh + gap * 2);
    sheet.fill(0, sheet.h, [24, 24, 26]);
    game_scene(&mut sheet, gap, gap, sw, sh);
    let s = slot_ui::RA_SPACING;
    let side = slot_ui::RA_INDICATOR as f32;
    let mut y = screen.1 as f32 - side - s;
    let mut x = screen.0 as f32;
    for i in 0..3 {
        x -= side + s;
        let f = slot_ui::ra_indicator_badge(if i == 1 { None } else { Some((&badge, 64, 64)) }, false);
        sheet.blit(gap + px(x as u32), gap + px(y as u32), &f.rgba, f.w, f.h);
    }
    let f = slot_ui::ra_progress_face("45/100", Some((&badge, 64, 64)));
    y -= f.h as f32 + s;
    sheet.blit(gap + px((screen.0 as f32 - f.w as f32 - s) as u32), gap + px(y as u32), &f.rgba, f.w, f.h);
    sheet.save(dir, "ra_indicators.png");
}
