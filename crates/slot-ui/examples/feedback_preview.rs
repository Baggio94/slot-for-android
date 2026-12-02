//! Every feedback pill, icon and in-game toast from the real renderer, on the
//! grounds they are shown on (dark and light shelves, a game picture).
//! cargo run -p slot-ui --example feedback_preview -- OUT_DIR [DENSITY]
use std::path::{Path, PathBuf};

use slot_ui::{density, feedback_pill_face, task_pill_face, task_pill_success_face, toast_face,
    FeedbackGlyph as G, FeedbackTone as T, Toast, FEEDBACK_PILL_H};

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
    println!("feedback pills, icons, in-game toasts and task rail exported");
}
