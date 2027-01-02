//! The task pill (2.5.0-beta39, Siham 2026-11-19): what slot. is busy with,
//! by the battery or at the top right of a menu. A soft pill, a ring that
//! fills as the delete ring does, the task's words in slot.'s label type,
//! "+1" softer when another task runs too. Drawn in white: the engine inks
//! it as the line it sits on (dark over a light wallpaper, the menus'
//! colours). A problem is a red pill, shown a few seconds.
use crate::density::{self, Canvas};
use crate::plate::UndoFace;
use crate::text;

/// The pill's height, in slot.'s logical pixels.
pub const TASK_PILL_H: u32 = 20;
/// One size for every feedback pill: shelf messages, collection editing
/// and the in-game toasts (3.2.3-beta14). The task rail keeps its own,
/// smaller status style.
pub const FEEDBACK_PILL_H: u32 = 26;
pub const FEEDBACK_TEXT_PX: f32 = 15.0;
const FEEDBACK_MIN_PX: f32 = 11.0;
/// What a message's second line adds to its pill.
const MESSAGE_LINE_H: u32 = 14;
const RING: u32 = 12;
const LEFT: u32 = 5;
const GAP: u32 = 6;
const RIGHT: u32 = 9;
const SIZE: f32 = 12.0;
const WHITE: [u8; 3] = [255, 255, 255];
const PROBLEM: [u8; 3] = [214, 58, 58];

/// `progress` 0 to 1 fills the ring; None (a task without a count) leaves
/// it a faint circle. `more`: the other tasks running ("+1").
pub fn task_pill_face(words: &str, more: usize, progress: Option<f32>, problem: bool) -> UndoFace {
    task_face(words, more, progress, problem, None)
}

/// Completion uses the same rail, with a green check instead of the ring.
/// Bake the current ink into this one face so the palette shader cannot
/// turn the green check monochrome on a light wallpaper.
pub fn task_pill_success_face(words: &str, more: usize, ink: [u8; 3]) -> UndoFace {
    task_face(words, more, None, false, Some(ink))
}

fn task_face(words: &str, more: usize, progress: Option<f32>, problem: bool, success_ink: Option<[u8; 3]>) -> UndoFace {
    let Some(font) = text::label_font() else { return Canvas::new(1, TASK_PILL_H).into_undo() };
    let measure = |t: &str| {
        let layout = text::fit(font, t, 600.0, 1, SIZE, SIZE);
        let w = layout.lines.first()
            .map_or(0.0, |line| text::line_width(font, line, layout.px, layout.tracking)).ceil() as u32 + 2;
        (layout, w)
    };
    let (main, main_w) = measure(words);
    let extra = (more > 0).then(|| measure(format!("+{more}").as_str()));
    let extra_w = extra.as_ref().map_or(0, |(_, w)| 6 + *w);
    let ring_w = if problem { 0 } else { RING + GAP };
    let w = LEFT + ring_w + main_w + extra_w + RIGHT;
    let mut c = Canvas::new(w, TASK_PILL_H);
    let s = density::scale();
    let (tw, th) = (c.tw, c.th);
    let r = th as f32 / 2.0;
    let ink = success_ink.unwrap_or(WHITE);
    let (ground, ground_a) = if problem { (PROBLEM, 0.92) } else { (ink, 0.14) };
    for y in 0..th {
        for x in 0..tw {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cx = fx.clamp(r, tw as f32 - r);
            let d = ((fx - cx).powi(2) + (fy - r).powi(2)).sqrt();
            over(&mut c.rgba, tw, x, y, ground, (r - d + 0.5).clamp(0.0, 1.0) * ground_a);
        }
    }
    if success_ink.is_some() {
        let light = ink.iter().map(|&v| u32::from(v)).sum::<u32>() < 384;
        let green = if light { [38, 126, 67] } else { [139, 218, 158] };
        draw_glyph(&mut c, FeedbackGlyph::Check, LEFT as f32 + RING as f32 / 2.0, green);
    } else if !problem {
        let (rx, ry) = ((LEFT as f32 + RING as f32 / 2.0) * s, r);
        let outer = RING as f32 * s / 2.0;
        let inner = outer - 2.2 * s;
        let done = progress.map_or(0.0, |p| p.clamp(0.0, 1.0)) * std::f32::consts::TAU;
        for y in 0..th {
            for x in 0..tw {
                let (dx, dy) = (x as f32 + 0.5 - rx, y as f32 + 0.5 - ry);
                let d = (dx * dx + dy * dy).sqrt();
                let band = ((outer - d + 0.5).clamp(0.0, 1.0)).min((d - inner + 0.5).clamp(0.0, 1.0));
                if band <= 0.0 { continue; }
                let angle = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
                over(&mut c.rgba, tw, x, y, WHITE, band * if angle <= done { 1.0 } else { 0.3 });
            }
        }
    }
    let at = LEFT + ring_w;
    lay(&mut c.rgba, tw, th, &main, main_w, at, 1.0, ink);
    if let Some((layout, lw)) = &extra {
        lay(&mut c.rgba, tw, th, layout, *lw, at + main_w + 6, 0.7, ink);
    }
    c.into_undo()
}

/// Straight-alpha "over" of `colour` at `a`.
pub(crate) fn over(rgba: &mut [u8], tw: u32, x: u32, y: u32, colour: [u8; 3], a: f32) {
    if a <= 0.0 { return; }
    let o = ((y * tw + x) * 4) as usize;
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    let under = rgba[o + 3] as u32 * (255 - a) / 255;
    let out = a + under;
    if out == 0 { return; }
    for i in 0..3 {
        rgba[o + i] = ((colour[i] as u32 * a + rgba[o + i] as u32 * under + out / 2) / out) as u8;
    }
    rgba[o + 3] = out as u8;
}

/// Words in white, `lw` wide, at logical `at` across the pill.
fn lay(rgba: &mut [u8], tw: u32, th: u32, layout: &text::Layout, lw: u32, at: u32, alpha: f32, ink: [u8; 3]) {
    let mut cell = Canvas::new(lw, TASK_PILL_H);
    cell.text(layout, ink);
    let ox = (at as f32 * density::scale()).round() as u32;
    for y in 0..cell.th.min(th) {
        for x in 0..cell.tw {
            if ox + x >= tw { break; }
            let a = cell.rgba[((y * cell.tw + x) * 4 + 3) as usize] as f32 / 255.0;
            over(rgba, tw, ox + x, y, ink, a * alpha);
        }
    }
}

/// Small monochrome pictograms; no new font or asset dependencies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeedbackGlyph { Info, Check, Warning, Grid, Screen, Palette, Sun, Speed, Link, Star, Hidden, Add, Remove, Move, Save, Load, Trophy, Volume, Muted }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FeedbackTone { Game, ShelfLight, ShelfDark }

pub(crate) fn segment_distance(x: f32, y: f32, a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(0.001)).clamp(0.0, 1.0);
    ((x - a[0] - t * dx).powi(2) + (y - a[1] - t * dy).powi(2)).sqrt()
}

fn draw_glyph(c: &mut Canvas, glyph: FeedbackGlyph, cx: f32, colour: [u8; 3]) {
    let s = density::scale();
    let cy = c.h as f32 / 2.0;
    for y in 0..c.th {
        for x in 0..c.tw {
            let px = (x as f32 + 0.5) / s - cx;
            let py = (y as f32 + 0.5) / s - cy;
            if px.abs() > 7.0 || py.abs() > 7.0 { continue; }
            let seg = |a, b| segment_distance(px, py, a, b);
            let d = px.hypot(py);
            let distance = match glyph {
                FeedbackGlyph::Check => seg([-4.4, 0.0], [-1.4, 3.0]).min(seg([-1.4, 3.0], [5.0, -3.8])),
                FeedbackGlyph::Warning => seg([-5.0, 4.5], [0.0, -5.0])
                    .min(seg([0.0, -5.0], [5.0, 4.5])).min(seg([-5.0, 4.5], [5.0, 4.5]))
                    .min(seg([0.0, -1.3], [0.0, 0.8])).min(px.hypot(py - 2.6)),
                FeedbackGlyph::Grid => {
                    let gx = (px / 4.0).round().clamp(-1.0, 1.0) * 4.0;
                    let gy = (py / 4.0).round().clamp(-1.0, 1.0) * 4.0;
                    (px - gx).hypot(py - gy)
                }
                FeedbackGlyph::Screen => seg([-5.0, -3.5], [5.0, -3.5])
                    .min(seg([5.0, -3.5], [5.0, 3.5])).min(seg([5.0, 3.5], [-5.0, 3.5]))
                    .min(seg([-5.0, 3.5], [-5.0, -3.5])),
                FeedbackGlyph::Palette => (d - 4.8).abs().min((px + 1.5).hypot(py + 1.8))
                    .min((px - 2.0).hypot(py + 1.0)).min((px + 1.0).hypot(py - 2.0)),
                FeedbackGlyph::Sun => {
                    let ray = ((px.atan2(py) * 4.0 / std::f32::consts::PI).round() * std::f32::consts::PI / 4.0).sin_cos();
                    (d - 2.5).abs().min(seg([ray.0 * 4.3, ray.1 * 4.3], [ray.0 * 5.7, ray.1 * 5.7]))
                }
                FeedbackGlyph::Speed => seg([-5.0, -4.0], [-0.5, 0.0]).min(seg([-0.5, 0.0], [-5.0, 4.0]))
                    .min(seg([0.0, -4.0], [4.5, 0.0])).min(seg([4.5, 0.0], [0.0, 4.0])),
                FeedbackGlyph::Link => ((px + 2.6).hypot(py) - 3.2).abs().min(((px - 2.6).hypot(py) - 3.2).abs()),
                FeedbackGlyph::Info => (d - 4.8).abs().min(seg([0.0, -0.5], [0.0, 2.8])).min(px.hypot(py + 2.4)),
                FeedbackGlyph::Star => {
                    // Five points, outline only, like the other strokes.
                    let p = |i: usize| {
                        let r = if i % 2 == 0 { 5.6 } else { 2.4 };
                        let a = std::f32::consts::PI * (i as f32 / 5.0) - std::f32::consts::FRAC_PI_2;
                        [r * a.cos(), r * a.sin() + 0.4]
                    };
                    (0..10).map(|i| seg(p(i), p((i + 1) % 10))).fold(f32::MAX, f32::min)
                }
                FeedbackGlyph::Hidden => {
                    let eye = ((px / 5.6).powi(2) + (py / 3.2).powi(2)).sqrt();
                    ((eye - 1.0).abs() * 3.2).min((d - 1.2).abs()).min(seg([-4.6, 4.6], [4.6, -4.6]))
                }
                FeedbackGlyph::Add => (d - 5.4).abs().min(seg([-2.6, 0.0], [2.6, 0.0])).min(seg([0.0, -2.6], [0.0, 2.6])),
                FeedbackGlyph::Remove => (d - 5.4).abs().min(seg([-2.6, 0.0], [2.6, 0.0])),
                FeedbackGlyph::Move => seg([-5.4, 0.0], [5.4, 0.0])
                    .min(seg([-5.4, 0.0], [-2.8, -2.6])).min(seg([-5.4, 0.0], [-2.8, 2.6]))
                    .min(seg([5.4, 0.0], [2.8, -2.6])).min(seg([5.4, 0.0], [2.8, 2.6])),
                FeedbackGlyph::Save => seg([0.0, -5.0], [0.0, 1.6]).min(seg([0.0, 1.6], [-2.8, -1.2]))
                    .min(seg([0.0, 1.6], [2.8, -1.2])).min(seg([-5.0, 4.6], [5.0, 4.6])),
                FeedbackGlyph::Load => seg([0.0, 4.6], [0.0, -2.0]).min(seg([0.0, -2.0], [-2.8, 0.8]))
                    .min(seg([0.0, -2.0], [2.8, 0.8])).min(seg([-5.0, -4.8], [5.0, -4.8])),
                FeedbackGlyph::Trophy => seg([-3.8, -4.6], [3.8, -4.6])
                    .min(seg([-3.8, -4.6], [-2.6, 0.2])).min(seg([-2.6, 0.2], [0.0, 1.6]))
                    .min(seg([3.8, -4.6], [2.6, 0.2])).min(seg([2.6, 0.2], [0.0, 1.6]))
                    .min(seg([0.0, 1.6], [0.0, 3.8])).min(seg([-2.8, 4.6], [2.8, 4.6])),
                // A speaker and two waves; Muted: the speaker crossed out (#157).
                FeedbackGlyph::Volume => {
                    let body = seg([-5.2, -1.6], [-5.2, 1.6]).min(seg([-5.2, -1.6], [-3.0, -1.6]))
                        .min(seg([-5.2, 1.6], [-3.0, 1.6])).min(seg([-3.0, -1.6], [0.0, -4.4]))
                        .min(seg([-3.0, 1.6], [0.0, 4.4])).min(seg([0.0, -4.4], [0.0, 4.4]));
                    let arc = |r: f32| if px > 0.6 && (py / (px - 0.6).max(0.01)).abs() < 1.2 {
                        ((px - 0.6).hypot(py) - r).abs() } else { f32::MAX };
                    body.min(arc(2.6)).min(arc(5.2))
                }
                FeedbackGlyph::Muted => seg([-5.2, -1.6], [-5.2, 1.6]).min(seg([-5.2, -1.6], [-3.0, -1.6]))
                    .min(seg([-5.2, 1.6], [-3.0, 1.6])).min(seg([-3.0, -1.6], [0.0, -4.4]))
                    .min(seg([-3.0, 1.6], [0.0, 4.4])).min(seg([0.0, -4.4], [0.0, 4.4]))
                    .min(seg([2.0, -2.2], [5.6, 2.2])).min(seg([2.0, 2.2], [5.6, -2.2])),
            };
            let a = ((0.8 - distance) * s + 0.5).clamp(0.0, 1.0);
            over(&mut c.rgba, c.tw, x, y, colour, a);
        }
    }
}

/// The mark on a hidden game's ghost while editing: a round badge with a
/// crossed eye, opaque so it reads over the see-through cart. Light disc on
/// dark shelves, dark disc on light ones.
pub fn hidden_badge_face(light: bool) -> UndoFace {
    const SIZE: u32 = 20;
    let mut c = Canvas::new(SIZE, SIZE);
    let (disc, ink) = if light { ([36, 37, 41], [245, 242, 239]) } else { ([242, 240, 236], [28, 28, 32]) };
    let r = c.tw as f32 / 2.0;
    for y in 0..c.th {
        for x in 0..c.tw {
            let d = (x as f32 + 0.5 - r).hypot(y as f32 + 0.5 - r);
            over(&mut c.rgba, c.tw, x, y, disc, (r - d + 0.5).clamp(0.0, 1.0));
        }
    }
    draw_glyph(&mut c, FeedbackGlyph::Hidden, SIZE as f32 / 2.0, ink);
    c.into_undo()
}

/// A compact, content-sized pill for game and shelf feedback. Its only
/// transparent pixels are outside the rounded silhouette. No full-width
/// band, launcher artwork, outline or halo.
pub fn feedback_pill_face(words: &str, max_w: u32, height: u32, tone: FeedbackTone, glyph: FeedbackGlyph) -> UndoFace {
    let Some(font) = text::label_font() else { return Canvas::new(1, height).into_undo() };
    let max_w = max_w.max(44);
    pill_of(font, &text::fit(font, words, (max_w - 32) as f32, 1, FEEDBACK_TEXT_PX, FEEDBACK_MIN_PX),
        max_w, height, tone, glyph)
}

/// A message of the shelf or of a menu: one line, smaller when it is long,
/// and a second line at that smaller size when it still doesn't fit (Siham
/// 2026-12-28: on narrow screens the end of the longest was cut off).
pub fn message_pill_face(words: &str, max_w: u32, tone: FeedbackTone, glyph: FeedbackGlyph) -> UndoFace {
    let Some(font) = text::label_font() else { return Canvas::new(1, FEEDBACK_PILL_H).into_undo() };
    let max_w = max_w.max(44);
    let layout = message_layout(font, words, max_w);
    let height = FEEDBACK_PILL_H + MESSAGE_LINE_H * (layout.lines.len().max(1) as u32 - 1);
    pill_of(font, &layout, max_w, height, tone, glyph)
}

fn message_layout(font: &fontdue::Font, words: &str, max_w: u32) -> text::Layout {
    let room = (max_w - 32) as f32;
    let one = text::fit(font, words, room, 1, FEEDBACK_TEXT_PX, FEEDBACK_MIN_PX);
    if holds(&one, words) { return one; }
    let mut two = text::fit(font, words, room, 2, FEEDBACK_MIN_PX, FEEDBACK_MIN_PX);
    // Longer still (a file's long name in it): it says so.
    if !holds(&two, words) {
        if let Some(last) = two.lines.last_mut() {
            last.push('…');
            while last.chars().count() > 1 && text::line_width(font, last, two.px, two.tracking) > room {
                let mut kept: Vec<char> = last.chars().collect();
                kept.remove(kept.len() - 2);
                *last = kept.into_iter().collect();
            }
        }
    }
    two
}

/// Whether the lines hold all of `words`.
fn holds(layout: &text::Layout, words: &str) -> bool {
    let letters = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    letters(&layout.lines.concat()) == letters(&words.to_uppercase())
}

/// Whether a message is shown whole at this width.
pub fn message_fits(words: &str, max_w: u32) -> bool {
    text::label_font().is_none_or(|font| holds(&message_layout(font, words, max_w), words))
}

fn pill_of(font: &fontdue::Font, layout: &text::Layout, max_w: u32, height: u32,
           tone: FeedbackTone, glyph: FeedbackGlyph) -> UndoFace {
    let words_w = layout.lines.iter().map(|line|
        text::line_width(font, line, layout.px, layout.tracking)).fold(0.0f32, f32::max).ceil() as u32 + 2;
    let w = (words_w + 30).clamp(height.max(44), max_w);
    let mut c = Canvas::new(w, height);
    let (ground, ink, opacity) = match tone {
        FeedbackTone::Game => ([20, 22, 24], [245, 242, 239], 0.88),
        FeedbackTone::ShelfLight => ([24, 26, 30], [31, 33, 37], 0.12),
        FeedbackTone::ShelfDark => ([255, 255, 255], [245, 242, 239], 0.10),
    };
    // Rounded as a one-line pill, however many lines it holds.
    let radius = c.th.min(density::px(FEEDBACK_PILL_H)) as f32 / 2.0;
    for y in 0..c.th {
        for x in 0..c.tw {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let distance = (fx - fx.clamp(radius, c.tw as f32 - radius))
                .hypot(fy - fy.clamp(radius, c.th as f32 - radius));
            over(&mut c.rgba, c.tw, x, y, ground, (radius - distance + 0.5).clamp(0.0, 1.0) * opacity);
        }
    }
    draw_glyph(&mut c, glyph, 12.0, ink);
    // Straight alpha composite of text over the translucent ground.
    let mut cell = Canvas::new(w - 30, height);
    cell.text(layout, ink);
    let ox = density::px(23);
    for y in 0..cell.th.min(c.th) {
        for x in 0..cell.tw {
            if ox + x >= c.tw { break; }
            let a = cell.rgba[((y * cell.tw + x) * 4 + 3) as usize] as f32 / 255.0;
            over(&mut c.rgba, c.tw, ox + x, y, ink, a);
        }
    }
    c.into_undo()
}

/// The title fades out, the pill enters, holds, leaves, then the current
/// title returns. Absolute elapsed time makes this independent of frame rate.
pub fn shelf_feedback_mix(elapsed_ms: u64, hold_ms: u64) -> (f32, f32) {
    let hold_end = 280 + hold_ms;
    match elapsed_ms {
        0..=99 => (1.0 - elapsed_ms as f32 / 100.0, 0.0),
        100..=279 => (0.0, (elapsed_ms - 100) as f32 / 180.0),
        t if t < hold_end => (0.0, 1.0),
        t if t < hold_end + 180 => (0.0, 1.0 - (t - hold_end) as f32 / 180.0),
        t => (((t - hold_end - 180) as f32 / 150.0).min(1.0), 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_and_temporary_feedback_keep_their_ink_and_bounds() {
        let running = task_pill_face("LIBRARY UPDATED", 0, Some(0.9), false);
        let done = task_pill_success_face("LIBRARY UPDATED", 0, [30, 30, 30]);
        assert_eq!((running.w, running.h), (done.w, done.h));
        assert!(done.rgba.chunks_exact(4).any(|p| p[3] > 100 && p[1] > p[0] + 30 && p[1] > p[2] + 30));
        for tone in [FeedbackTone::Game, FeedbackTone::ShelfLight, FeedbackTone::ShelfDark] {
            let a = feedback_pill_face("SAVED", 300, 24, tone, FeedbackGlyph::Check);
            let b = feedback_pill_face("NOT ENOUGH STORAGE", 300, 24, tone, FeedbackGlyph::Warning);
            assert!(a.w < b.w && b.w <= 300 && a.h == b.h);
            assert_eq!(a.rgba[3], 0, "rounded corner stays transparent");
        }
        assert_eq!(shelf_feedback_mix(0, 2000), (1.0, 0.0));
        assert_eq!(shelf_feedback_mix(280, 2000), (0.0, 1.0));
        assert_eq!(shelf_feedback_mix(2610, 2000), (1.0, 0.0));
        for t in 0..2800 {
            let (title, pill) = shelf_feedback_mix(t, 2000);
            assert!(title >= 0.0 && pill >= 0.0 && title + pill <= 1.0);
        }
    }

    #[test]
    fn a_pill_holds_its_words_and_grows_with_them() {
        let short = task_pill_face("LABELS 4/8", 0, Some(0.5), false);
        let long = task_pill_face("DOWNLOADING 3/15", 1, Some(0.2), false);
        assert_eq!(short.h, TASK_PILL_H);
        assert!(long.w > short.w);
        // A problem has no ring: narrower than the same words with one.
        let problem = task_pill_face("LABELS 4/8", 0, None, true);
        assert!(problem.w < short.w);
        // Something drawn, nothing outside the pill's height.
        assert!(short.rgba.chunks_exact(4).any(|p| p[3] > 0));
    }
}
