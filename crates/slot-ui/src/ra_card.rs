//! The RetroAchievements popup, drawn by slot. itself into the frame, as
//! RetroArch draws its own (gfx_widget_achievement_popup.c), not an Android
//! view laid over the game, which Android did not always repaint over the
//! running picture (3.2.3-beta16). A rectangle like the square badge it
//! carries: the in-game pill's ground, the badge flush with its left edge,
//! a thin bar along its bottom (the game's progress, gold for an unlock) and
//! an unlock's sync mark at its right.
use crate::density::{self, Canvas};
use crate::task_pill::{over, segment_distance};
use crate::text;
use crate::CartFace;

/// The badge's side, the bar's height and the card's, in canvas pixels.
pub const RA_BADGE: u32 = 58;
pub const RA_BAR: u32 = 3;
pub const RA_CARD_H: u32 = RA_BADGE + RA_BAR;
const GAP: u32 = 12;
const EDGE: u32 = 14;
const SYNC: u32 = 20;
const SYNC_GAP: u32 = 10;
const RADIUS: f32 = 4.0;
const DOT_R: f32 = 2.3;
/// The three dots' centres from the mark's centre, and their still
/// opacity (the pulse's resting look, for the previews).
const RA_DOTS: [(f32, f32); 3] = [(-6.0, 0.0), (0.0, 0.0), (6.0, 0.0)];
const RA_DOT_STILL: [f32; 3] = [1.0, 0.7, 0.4];

/// Where the sync mark's dots go on a card `w` wide, from its left and top.
pub fn ra_dots(w: u32) -> [(f32, f32); 3] {
    let (cx, cy) = ((w - EDGE - SYNC / 2) as f32, RA_BADGE as f32 / 2.0);
    RA_DOTS.map(|(dx, dy)| (cx + dx, cy + dy))
}

/// One dot of the sending mark, to draw pulsing: a disc 2*DOT_R across
/// centred in an 8 x 8 face.
pub fn ra_dot_face() -> CartFace {
    let mut c = Canvas::new(8, 8);
    let s = density::scale();
    for y in 0..c.th {
        for x in 0..c.tw {
            let d = ((x as f32 + 0.5) / s - 4.0).hypot((y as f32 + 0.5) / s - 4.0) - DOT_R;
            over(&mut c.rgba, c.tw, x, y, MUTED, (0.5 - d).clamp(0.0, 1.0));
        }
    }
    c.into_cart()
}

/// Dot `i`'s opacity `ms` into sending: each brightens in turn (0.9 s).
pub fn ra_dot_alpha(i: usize, ms: u64) -> f32 {
    let t = ((ms % 900) as f32 / 900.0 - i as f32 / 3.0).rem_euclid(1.0);
    0.3 + 0.7 * (1.0 - (t * 3.0 - 0.5).abs().min(1.0))
}

const GROUND: [u8; 3] = [20, 22, 24];
const GROUND_ALPHA: f32 = 0.88;
const INK: [u8; 3] = [246, 244, 239];
const MUTED: [u8; 3] = [174, 171, 180];
const GOLD: [u8; 3] = [210, 188, 134];
const GREEN: [u8; 3] = [147, 205, 162];
const BADGE_GROUND: [u8; 3] = [47, 43, 40];

/// Where an unlock is on its way to RetroAchievements: sending (three
/// dots), waiting to be online (a clock), synced (a check). Pulsing keeps
/// the dots' room empty for the caller to draw them pulsing (ra_dot_face).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum RaSync { Sending, Pulsing, Waiting, Synced }

/// The badge square: the game's or the achievement's image (straight RGBA
/// texels), else a star (an unlock) or RA (a game) until it arrives; None
/// for a plain status line.
#[derive(Clone, Copy, Debug)]
pub enum RaBadge<'a> { Image(&'a [u8], u32, u32), Star, Ra, None }

#[derive(Clone, Copy, Debug)]
pub struct RaCard<'a> {
    /// ACHIEVEMENT EARNED, RETROACHIEVEMENTS...
    pub heading: &'a str,
    /// A game's start: a dot and ONLINE in gold, OFFLINE in grey.
    pub online: Option<bool>,
    pub title: &'a str,
    pub subtitle: &'a str,
    /// The bottom bar's gold share, None for no bar.
    pub bar: Option<f32>,
    pub sync: Option<RaSync>,
    pub badge: RaBadge<'a>,
}

const HEADING_PX: f32 = 12.0;
/// The round dot between RETROACHIEVEMENTS and ONLINE/OFFLINE, drawn
/// (a glyph sat glued to the word): its width and the gap either side.
const MODE_DOT: f32 = 3.0;
const MODE_GAP: f32 = 6.0;
const TITLE_PX: f32 = 15.0;
const SUBTITLE_PX: f32 = 12.0;

fn natural(words: &str, px: f32) -> f32 {
    let Some(font) = text::label_font() else { return 0.0 };
    let layout = text::fit(font, words, f32::MAX / 4.0, 1, px, px);
    layout.lines.first().map_or(0.0, |line| text::line_width(font, line, layout.px, layout.tracking))
}

/// The card as wide as its words want, at most `max_w`.
pub fn ra_card_width(card: &RaCard, max_w: u32) -> u32 {
    let mode = card.online.map_or(0.0, |on|
        2.0 * MODE_GAP + MODE_DOT + natural(if on { "ONLINE" } else { "OFFLINE" }, HEADING_PX));
    let words = (natural(card.heading, HEADING_PX) + mode)
        .max(natural(card.title, TITLE_PX))
        .max(natural(card.subtitle, SUBTITLE_PX)).ceil() as u32 + 2;
    (lead(card) + words + trail(card)).clamp(120.min(max_w), max_w)
}

fn lead(card: &RaCard) -> u32 { if matches!(card.badge, RaBadge::None) { EDGE } else { RA_BADGE + GAP } }
fn trail(card: &RaCard) -> u32 { EDGE + if card.sync.is_some() { SYNC + SYNC_GAP } else { 0 } }

/// One line of words, left-aligned at `x`, its line box `h` high at `y`,
/// no wider than `room` (ellipsized past it).
fn words(c: &mut Canvas, line: &str, px: f32, x: u32, y: u32, h: u32, room: u32, ink: [u8; 3]) -> u32 {
    words_ink(c, line, px, x, y, h, room, ink).0
}

/// words(), with the logical height of its ink's middle (the caps' middle
/// for a line in capitals).
fn words_ink(c: &mut Canvas, line: &str, px: f32, x: u32, y: u32, h: u32, room: u32, ink: [u8; 3]) -> (u32, f32) {
    let Some(font) = text::label_font() else { return (0, y as f32 + h as f32 / 2.0) };
    let layout = text::fit(font, line, room as f32, 1, px, (px - 2.0).max(9.0));
    let w = layout.lines.first().map_or(0.0, |l| text::line_width(font, l, layout.px, layout.tracking))
        .ceil() as u32 + 2;
    let w = w.min(room.max(1));
    let mut cell = Canvas::new(w, h);
    cell.text(&layout, ink);
    let (ox, oy) = (density::px(x), density::px(y));
    for yy in 0..cell.th {
        for xx in 0..cell.tw {
            if ox + xx >= c.tw || oy + yy >= c.th { continue; }
            let a = cell.rgba[((yy * cell.tw + xx) * 4 + 3) as usize] as f32 / 255.0;
            over(&mut c.rgba, c.tw, ox + xx, oy + yy, ink, a);
        }
    }
    let inked = |yy: u32| (0..cell.tw).any(|xx| cell.rgba[((yy * cell.tw + xx) * 4 + 3) as usize] > 96);
    let rows: Vec<u32> = (0..cell.th).filter(|&yy| inked(yy)).collect();
    let middle = match (rows.first(), rows.last()) {
        (Some(&top), Some(&bottom)) => (top + bottom + 1) as f32 / 2.0 / density::scale(),
        _ => h as f32 / 2.0,
    };
    (w, y as f32 + middle)
}

/// A filled round dot `d` across, centred at logical `cx`, `cy`.
fn round_dot(c: &mut Canvas, cx: f32, cy: f32, d: f32, colour: [u8; 3]) {
    let s = density::scale();
    let r = d / 2.0;
    let (x0, x1) = (((cx - r - 1.0) * s).max(0.0) as u32, ((cx + r + 1.0) * s).ceil() as u32);
    let (y0, y1) = (((cy - r - 1.0) * s).max(0.0) as u32, ((cy + r + 1.0) * s).ceil() as u32);
    for y in y0..y1.min(c.th) {
        for x in x0..x1.min(c.tw) {
            let dist = ((x as f32 + 0.5) / s - cx).hypot((y as f32 + 0.5) / s - cy);
            over(&mut c.rgba, c.tw, x, y, colour, ((r - dist) * s + 0.5).clamp(0.0, 1.0));
        }
    }
}

/// The sync mark in line strokes, centred at logical `cx`, `cy`.
fn sync_mark(c: &mut Canvas, sync: RaSync, cx: f32, cy: f32) {
    let s = density::scale();
    let r = SYNC as f32 * 0.4;
    let stroke = SYNC as f32 * 0.09;
    let colour = if sync == RaSync::Synced { GREEN } else { MUTED };
    let (x0, x1) = (((cx - r - 2.0) * s) as u32, ((cx + r + 2.0) * s).ceil() as u32);
    let (y0, y1) = (((cy - r - 2.0) * s) as u32, ((cy + r + 2.0) * s).ceil() as u32);
    for y in y0..y1.min(c.th) {
        for x in x0..x1.min(c.tw) {
            let px = (x as f32 + 0.5) / s - cx;
            let py = (y as f32 + 0.5) / s - cy;
            let ring = (px.hypot(py) - r).abs();
            let d = match sync {
                RaSync::Pulsing => f32::MAX,
                RaSync::Sending => {
                    // Three dots across, fading towards the last.
                    let a = RA_DOTS.iter().zip(RA_DOT_STILL).map(|((dx, dy), still)|
                        (0.5 - ((px - dx).hypot(py - dy) - DOT_R)).clamp(0.0, 1.0) * still)
                        .fold(0.0f32, f32::max);
                    over(&mut c.rgba, c.tw, x, y, colour, a);
                    continue;
                }
                RaSync::Synced => ring
                    .min(segment_distance(px, py, [-0.45 * r, 0.02 * r], [-0.12 * r, 0.35 * r]))
                    .min(segment_distance(px, py, [-0.12 * r, 0.35 * r], [0.48 * r, -0.3 * r])),
                RaSync::Waiting => ring
                    .min(segment_distance(px, py, [0.0, 0.0], [0.0, -0.55 * r]))
                    .min(segment_distance(px, py, [0.0, 0.0], [0.4 * r, 0.0])),
            };
            over(&mut c.rgba, c.tw, x, y, colour, (stroke / 2.0 - d + 0.5).clamp(0.0, 1.0));
        }
    }
}

/// The whole card, unfolded, `w` wide (ra_card_width) and RA_CARD_H high
/// (RA_BADGE without a bar).
pub fn ra_card_face(card: &RaCard, w: u32) -> CartFace {
    let h = if card.bar.is_some() { RA_CARD_H } else { RA_BADGE };
    let mut c = Canvas::new(w, h);
    let s = density::scale();
    for y in 0..c.th {
        for x in 0..c.tw {
            over(&mut c.rgba, c.tw, x, y, GROUND, GROUND_ALPHA);
        }
    }
    let side = density::px(RA_BADGE);
    match card.badge {
        RaBadge::Image(rgba, iw, ih) if rgba.len() >= (iw * ih * 4) as usize && iw > 0 && ih > 0 => {
            let fitted = crate::native_assets::resample(rgba, iw, ih, side, side);
            for y in 0..side.min(c.th) {
                for x in 0..side.min(c.tw) {
                    let o = ((y * side + x) * 4) as usize;
                    let a = fitted[o + 3] as f32 / 255.0;
                    over(&mut c.rgba, c.tw, x, y, [fitted[o], fitted[o + 1], fitted[o + 2]], a);
                }
            }
        }
        RaBadge::Star | RaBadge::Ra | RaBadge::Image(..) => {
            for y in 0..side.min(c.th) {
                for x in 0..side.min(c.tw) { over(&mut c.rgba, c.tw, x, y, BADGE_GROUND, 1.0); }
            }
            if matches!(card.badge, RaBadge::Ra) {
                let x = (RA_BADGE as f32 - natural("RA", 15.0)).max(0.0) as u32 / 2;
                words(&mut c, "RA", 15.0, x, 0, RA_BADGE, RA_BADGE, GOLD);
            }
            if matches!(card.badge, RaBadge::Star) {
                star(&mut c, RA_BADGE as f32 / 2.0, RA_BADGE as f32 / 2.0, 11.0);
            }
        }
        RaBadge::None => {}
    }
    // The words, three lines (two without a subtitle), centred in the badge's height.
    let x = lead(card);
    let room = w.saturating_sub(x + trail(card));
    let two = card.subtitle.trim().is_empty();
    // Heading 12 (beta17), the card's height unchanged: lines re-spaced.
    let (hy, ty, sy) = if two { (12, 27, 0) } else { (6, 21, 40) };
    let (used, caps) = words_ink(&mut c, card.heading, HEADING_PX, x, hy, 15, room, GOLD);
    if let Some(on) = card.online {
        let colour = if on { GOLD } else { MUTED };
        // `used` ends 2 past the ink.
        let end = (x + used) as f32 - 2.0;
        round_dot(&mut c, end + MODE_GAP + MODE_DOT / 2.0, caps, MODE_DOT, colour);
        let at = (end + 2.0 * MODE_GAP + MODE_DOT).round() as u32;
        let tail = if on { "ONLINE" } else { "OFFLINE" };
        words(&mut c, tail, HEADING_PX, at, hy, 15, room.saturating_sub(at - x), colour);
    }
    words(&mut c, card.title, TITLE_PX, x, ty, 19, room, INK);
    if !two { words(&mut c, card.subtitle, SUBTITLE_PX, x, sy, 15, room, MUTED); }
    if let Some(sync) = card.sync {
        sync_mark(&mut c, sync, (w - EDGE - SYNC / 2) as f32, RA_BADGE as f32 / 2.0);
    }
    if let Some(share) = card.bar {
        let top = density::px(RA_BADGE);
        let gold = (c.tw as f32 * share.clamp(0.0, 1.0)).round() as u32;
        for y in top..c.th {
            for x in 0..c.tw {
                if x < gold { over(&mut c.rgba, c.tw, x, y, GOLD, 1.0); }
                else { over(&mut c.rgba, c.tw, x, y, [255, 255, 255], 0.12); }
            }
        }
    }
    // Small round corners for the whole card, badge and bar included.
    let (cw, ch) = (c.tw as f32 / s, c.th as f32 / s);
    for y in 0..c.th {
        for x in 0..c.tw {
            let fx = (x as f32 + 0.5) / s;
            let fy = (y as f32 + 0.5) / s;
            let dx = fx - fx.clamp(RADIUS, cw - RADIUS);
            let dy = fy - fy.clamp(RADIUS, ch - RADIUS);
            let cover = (RADIUS - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            if cover < 1.0 {
                let o = ((y * c.tw + x) * 4 + 3) as usize;
                c.rgba[o] = (c.rgba[o] as f32 * cover).round() as u8;
            }
        }
    }
    c.into_cart()
}

/// RetroArch's bottom-right indicators (gfx_widget_leaderboard_display.c):
/// a badge 4 spacings square, a spacing being 1/64 of the screen's short
/// side; here at slot.'s 480-high canvas.
pub const RA_SPACING: f32 = 480.0 / 64.0;
pub const RA_INDICATOR: u32 = 30;
/// RetroArch keeps the progress tracker 2 s after each update.
pub const RA_PROGRESS_MS: u64 = 2000;

fn put_picture(c: &mut Canvas, rgba: &[u8], iw: u32, ih: u32, side: u32, grey: bool) {
    if rgba.len() < (iw * ih * 4) as usize || iw == 0 || ih == 0 { return; }
    let side = density::px(side);
    let fitted = crate::native_assets::resample(rgba, iw, ih, side, side);
    for y in 0..side.min(c.th) {
        for x in 0..side.min(c.tw) {
            let o = ((y * side + x) * 4) as usize;
            let mut rgb = [fitted[o], fitted[o + 1], fitted[o + 2]];
            if grey {
                // Locked, as RetroArch shows a badge not yet earned.
                let l = (0.30 * rgb[0] as f32 + 0.59 * rgb[1] as f32 + 0.11 * rgb[2] as f32) * 0.75;
                rgb = [l as u8; 3];
            }
            over(&mut c.rgba, c.tw, x, y, rgb, fitted[o + 3] as f32 / 255.0);
        }
    }
}

fn round_corners(c: &mut Canvas) {
    let s = density::scale();
    let (cw, ch) = (c.tw as f32 / s, c.th as f32 / s);
    for y in 0..c.th {
        for x in 0..c.tw {
            let fx = (x as f32 + 0.5) / s;
            let fy = (y as f32 + 0.5) / s;
            let dx = fx - fx.clamp(RADIUS, cw - RADIUS);
            let dy = fy - fy.clamp(RADIUS, ch - RADIUS);
            let cover = (RADIUS - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            if cover < 1.0 {
                let o = ((y * c.tw + x) * 4 + 3) as usize;
                c.rgba[o] = (c.rgba[o] as f32 * cover).round() as u8;
            }
        }
    }
}

/// A challenge's badge (or its progress's, `locked`): RA_INDICATOR square,
/// small round corners; a gold star on the badge ground until it arrives.
pub fn ra_indicator_badge(picture: Option<(&[u8], u32, u32)>, locked: bool) -> CartFace {
    let mut c = Canvas::new(RA_INDICATOR, RA_INDICATOR);
    for y in 0..c.th { for x in 0..c.tw { over(&mut c.rgba, c.tw, x, y, BADGE_GROUND, 1.0); } }
    match picture {
        Some((rgba, w, h)) => put_picture(&mut c, rgba, w, h, RA_INDICATOR, locked),
        None => star(&mut c, RA_INDICATOR as f32 / 2.0, RA_INDICATOR as f32 / 2.0, 7.0),
    }
    round_corners(&mut c);
    c.into_cart()
}

/// The progress tracker: its badge, locked, flush left, then "45/100" over
/// a thin gold bar of the share done, on the in-game pill's ground.
pub fn ra_progress_face(text: &str, picture: Option<(&[u8], u32, u32)>) -> CartFace {
    let share = text.split_once('/').and_then(|(a, b)| {
        let (a, b): (f32, f32) = (a.trim().parse().ok()?, b.trim().split_whitespace().next()?.parse().ok()?);
        (b > 0.0).then(|| (a / b).clamp(0.0, 1.0))
    });
    let words_w = natural(text, 13.0).ceil() as u32 + 2;
    let w = RA_INDICATOR + 8 + words_w + 10;
    let mut c = Canvas::new(w, RA_INDICATOR);
    for y in 0..c.th { for x in 0..c.tw { over(&mut c.rgba, c.tw, x, y, GROUND, GROUND_ALPHA); } }
    let badge = ra_indicator_badge(picture, true);
    let (bw, bh) = density::texels(badge.w, badge.h, badge.rgba.len());
    c.blit_texels(&badge.rgba, bw, bh, 0, 0);
    words(&mut c, text, 13.0, RA_INDICATOR + 8, 0, RA_INDICATOR - RA_BAR, words_w + 4, INK);
    if let Some(share) = share {
        let (x0, x1) = (density::px(RA_INDICATOR), c.tw);
        let gold = x0 + ((x1 - x0) as f32 * share).round() as u32;
        for y in density::px(RA_INDICATOR - RA_BAR)..c.th {
            for x in x0..x1 {
                if x < gold { over(&mut c.rgba, c.tw, x, y, GOLD, 1.0); }
                else { over(&mut c.rgba, c.tw, x, y, [255, 255, 255], 0.12); }
            }
        }
    }
    round_corners(&mut c);
    c.into_cart()
}

/// A five-pointed star outline filled in gold, radius `r`, at `cx`, `cy`.
fn star(c: &mut Canvas, cx: f32, cy: f32, r: f32) {
    let s = density::scale();
    let points: Vec<[f32; 2]> = (0..10).map(|i| {
        let a = (i as f32 * 36.0 - 90.0).to_radians();
        let rr = if i % 2 == 0 { r } else { r * 0.45 };
        [cx + rr * a.cos(), cy + rr * a.sin()]
    }).collect();
    let (x0, x1) = (((cx - r - 1.0) * s) as u32, ((cx + r + 1.0) * s).ceil() as u32);
    let (y0, y1) = (((cy - r - 1.0) * s) as u32, ((cy + r + 1.0) * s).ceil() as u32);
    for y in y0..y1.min(c.th) {
        for x in x0..x1.min(c.tw) {
            let (px, py) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            // Even-odd fill, softened over half a pixel at the edge.
            let mut inside = false;
            let mut edge = f32::MAX;
            for i in 0..10 {
                let (a, b) = (points[i], points[(i + 1) % 10]);
                if (a[1] > py) != (b[1] > py) && px < (b[0] - a[0]) * (py - a[1]) / (b[1] - a[1]) + a[0] {
                    inside = !inside;
                }
                edge = edge.min(segment_distance(px, py, a, b));
            }
            let alpha = if inside { 1.0 } else { (0.5 - edge).clamp(0.0, 1.0) };
            over(&mut c.rgba, c.tw, x, y, GOLD, alpha);
        }
    }
}

/// RetroArch's phases (MSG_QUEUE_ANIMATION_DURATION 330 ms, ease-out quad;
/// CHEEVO_NOTIFICATION_DURATION 4000 ms): the badge slides down, the card
/// unfolds from it, holds, folds back and slides up.
pub const RA_PHASE_MS: u64 = 330;
pub const RA_HOLD_MS: u64 = 4000;
pub const RA_TOTAL_MS: u64 = 4 * RA_PHASE_MS + RA_HOLD_MS;
/// A plain status line without a badge only fades (180 ms) for 1.75 s.
pub const RA_LINE_FADE_MS: u64 = 180;
pub const RA_LINE_TOTAL_MS: u64 = 2 * RA_LINE_FADE_MS + 1750;

fn out_quad(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); 1.0 - (1.0 - t) * (1.0 - t) }

/// When a card folds by default: after sliding down, unfolding and its hold.
pub const RA_FOLD_MS: u64 = 2 * RA_PHASE_MS + RA_HOLD_MS;

/// (slide down 0..1, unfold 0..1) `ms` into a badge card's showing, when
/// it folds at `fold_at` (RA_FOLD_MS, or later while an unlock is sent).
/// It is gone at fold_at + 2 phases.
pub fn ra_card_motion(ms: u64, fold_at: u64) -> (f32, f32) {
    let p = RA_PHASE_MS;
    let fold_at = fold_at.max(2 * p);
    let t = |from: u64| out_quad((ms.saturating_sub(from)) as f32 / p as f32);
    if ms < p { (t(0), 0.0) }
    else if ms < 2 * p { (1.0, t(p)) }
    else if ms < fold_at { (1.0, 1.0) }
    else if ms < fold_at + p { (1.0, 1.0 - t(fold_at)) }
    else { (1.0 - t(fold_at + p), 0.0) }
}

/// A plain line's opacity `ms` into its showing.
pub fn ra_line_alpha(ms: u64) -> f32 {
    let f = RA_LINE_FADE_MS as f32;
    if ms < RA_LINE_FADE_MS { ms as f32 / f }
    else if ms + RA_LINE_FADE_MS < RA_LINE_TOTAL_MS { 1.0 }
    else { (RA_LINE_TOTAL_MS.saturating_sub(ms)) as f32 / f }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_runs_retroarchs_five_phases() {
        let f = RA_FOLD_MS;
        assert_eq!(ra_card_motion(0, f), (0.0, 0.0));
        assert_eq!(ra_card_motion(RA_PHASE_MS, f), (1.0, 0.0));
        assert_eq!(ra_card_motion(2 * RA_PHASE_MS + 100, f), (1.0, 1.0));
        assert_eq!(ra_card_motion(3 * RA_PHASE_MS + RA_HOLD_MS, f), (1.0, 0.0));
        assert!(ra_card_motion(RA_TOTAL_MS, f).0 <= 0.001);
        assert_eq!(RA_TOTAL_MS, 5320);
        // Held open while an unlock is sent: still open past the usual fold.
        assert_eq!(ra_card_motion(f + 2000, f + 3000), (1.0, 1.0));
    }

    #[test]
    fn cards_draw_at_their_size_within_the_screen() {
        let card = RaCard { heading: "ACHIEVEMENT EARNED", online: None, title: "Sky High",
            subtitle: "Reach stage 4 without losing a balloon", bar: Some(1.0),
            sync: Some(RaSync::Sending), badge: RaBadge::Star };
        let w = ra_card_width(&card, 500);
        assert!(w > RA_BADGE + 100 && w <= 500);
        let face = ra_card_face(&card, w);
        assert_eq!((face.w, face.h), (w, RA_CARD_H));
        assert!(face.rgba.chunks(4).any(|p| p[3] > 200));
        for sync in [RaSync::Pulsing, RaSync::Waiting, RaSync::Synced] {
            let face = ra_card_face(&RaCard { sync: Some(sync), ..card }, w);
            assert_eq!(face.w, w);
        }
        assert!(ra_dot_alpha(0, 150) > ra_dot_alpha(2, 150));
        assert!(ra_dots(w)[2].0 < w as f32);
        let tracker = ra_progress_face("45/100", None);
        assert_eq!(tracker.h, RA_INDICATOR);
        assert!(tracker.w > RA_INDICATOR + 30);
        assert_eq!(ra_indicator_badge(None, false).w, RA_INDICATOR);
        let long = RaCard { title: "A very long achievement name to see the card at its widest on a screen", ..card };
        assert_eq!(ra_card_width(&long, 400), 400);
    }

    #[test]
    fn the_start_card_keeps_its_height_with_the_drawn_dot() {
        for online in [true, false] {
            let card = RaCard { heading: "RETROACHIEVEMENTS", online: Some(online), title: "After Burner",
                subtitle: "You have 3 of 16 achievements unlocked", bar: Some(3.0 / 16.0),
                sync: None, badge: RaBadge::Star };
            let w = ra_card_width(&card, 600);
            // The dot and both gaps are counted: the mode word is never cut.
            let line = natural("RETROACHIEVEMENTS", HEADING_PX) + 2.0 * MODE_GAP + MODE_DOT
                + natural(if online { "ONLINE" } else { "OFFLINE" }, HEADING_PX);
            assert!(w as f32 >= lead(&card) as f32 + line + trail(&card) as f32);
            let face = ra_card_face(&card, w);
            assert_eq!((face.w, face.h), (w, RA_CARD_H));
        }
    }
}
