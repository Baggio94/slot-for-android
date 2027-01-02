//! The RetroAchievements popup drawn by slot. in the frame (3.2.3-beta16),
//! as RetroArch draws its own (gfx_widget_achievement_popup.c): Android
//! decides what to show (launch, unlock, sync) and hands it over; slot.
//! queues it, draws it over the game or the shelf and plays its motion.
use super::*;
use std::collections::VecDeque;

/// What Android hands over, oldest first; drained by the frame.
pub(crate) static RA_POPUP_IN: Mutex<VecDeque<PopupMsg>> = Mutex::new(VecDeque::new());

pub(crate) enum PopupMsg { Show(Notice), Ack(i64), DismissLaunch }

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Notice {
    pub title: String,
    pub detail: String,
    pub earned: bool,
    pub badge: String,
    /// A game's start: Android's validated internet then.
    pub online: Option<bool>,
    pub award_id: i64,
    pub offline_earned: bool,
    pub sync_summary: bool,
    /// Every achievement of the game unlocked: its completion card.
    pub completed: bool,
}

struct Showing {
    notice: Notice,
    /// Taken from the queue; it starts once its picture is in, or after
    /// PICTURE_WAIT without it (RetroArch waits for the badge too).
    taken: Instant,
    started: Option<Instant>,
    /// When it folds, in ms from its start: later while an unlock is still
    /// being sent and nothing waits (beta16), at most MAX_SHOW in all.
    fold_at: u64,
    synced_seen: bool,
    /// Faded out early: a game's start notice once the game is ejected.
    ending: Option<Instant>,
    picture: Option<(Vec<u8>, u32, u32)>,
    tries: u8,
    next_try: Instant,
}

#[derive(Default)]
pub(super) struct Popups {
    queue: VecDeque<Notice>,
    acked: VecDeque<i64>,
    now: Option<Showing>,
    face: Option<(slot_gfx::TexId, u32, u32)>,
    dot: Option<(slot_gfx::TexId, u32, u32)>,
    key: String,
    /// The progress tracker and challenges, at the bottom right.
    pub(super) indicators: Indicators,
}

impl Popups {
    /// What shows and waits, for a new Engine after a library rebuild: its
    /// textures belonged to the old one, so they are made again.
    pub(super) fn carried(&mut self) -> Popups {
        let mut kept = std::mem::take(self);
        kept.face = None;
        kept.dot = None;
        kept.key.clear();
        kept.indicators.badges.clear();
        kept.indicators.tracker = None;
        kept.indicators.tracker_key.clear();
        kept
    }
}

const QUEUE: usize = 12;
const LEAVE_MS: u64 = 130;
const PICTURE_WAIT: Duration = Duration::from_millis(1000);
const PICTURE_RETRY: Duration = Duration::from_millis(100);
/// An unlock being sent stays open until it is synced, up to this long
/// from its start, slide-out included.
const MAX_SHOW: u64 = 10_000;
/// The check stays this long once it comes, before the card folds.
const CHECK_SHOWN: u64 = 900;

/// "You have 3 of 16 achievements unlocked" -> (3, 16).
pub(crate) fn launch_progress(detail: &str) -> Option<(u32, u32)> {
    let words: Vec<&str> = detail.split_whitespace().collect();
    words.windows(4).find_map(|w| {
        (w[1].eq_ignore_ascii_case("of") && w[3].to_ascii_lowercase().starts_with("achievement")).then_some(())?;
        let done: u32 = w[0].parse().ok()?;
        let all: u32 = w[2].parse().ok()?;
        (all > 0 && done <= all).then_some((done, all))
    })
}

/// Only RA's own cached badges: Saves/RetroAchievements/.../badges/NAME.png,
/// small and at most 256 square, as Android checked them.
fn badge_picture(path: &str) -> Option<(Vec<u8>, u32, u32)> {
    let path = std::path::Path::new(path).canonicalize().ok()?;
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".png")?;
    if stem.is_empty() || stem.len() > 64 || !stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return None; }
    if path.parent()?.file_name()?.to_str()? != "badges" { return None; }
    if !path.to_str()?.contains("/Saves/RetroAchievements/") { return None; }
    let len = std::fs::metadata(&path).ok()?.len();
    if !(1..=128 * 1024).contains(&len) { return None; }
    let (rgba, w, h) = slot_ui::decode_png(&std::fs::read(&path).ok()?)?;
    (w <= 256 && h <= 256).then_some((rgba, w, h))
}

impl Popups {
    fn take(&mut self) {
        let msgs: Vec<PopupMsg> = RA_POPUP_IN.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect();
        for msg in msgs {
            match msg {
                PopupMsg::Show(notice) => {
                    // Keep real unlocks over ordinary status lines if busy.
                    if self.queue.len() >= QUEUE {
                        match self.queue.iter().position(|n| !n.earned) {
                            Some(at) => { self.queue.remove(at); }
                            None => { self.queue.pop_front(); }
                        }
                    }
                    self.queue.push_back(notice);
                }
                PopupMsg::Ack(id) => {
                    if !self.acked.contains(&id) {
                        self.acked.push_back(id);
                        if self.acked.len() > 256 { self.acked.pop_front(); }
                    }
                }
                PopupMsg::DismissLaunch => self.dismiss_launch(),
            }
        }
    }

    /// The game is going: its start notice leaves (queued or showing);
    /// unlocks stay, as RetroArch keeps them.
    pub(super) fn dismiss_launch(&mut self) {
        self.take();
        self.queue.retain(|n| n.online.is_none());
        if let Some(now) = self.now.as_mut().filter(|s| s.notice.online.is_some() && s.ending.is_none()) {
            now.ending = Some(Instant::now());
        }
    }

    fn with_badge(n: &Notice) -> bool { n.earned || n.completed || !n.badge.is_empty() }

    fn sync(&self, n: &Notice) -> Option<slot_ui::RaSync> {
        if !n.earned && !n.sync_summary { return None; }
        Some(if n.sync_summary || self.acked.contains(&n.award_id) { slot_ui::RaSync::Synced }
            else if n.offline_earned { slot_ui::RaSync::Waiting }
            else { slot_ui::RaSync::Sending })
    }
}

impl Engine {
    /// The popup over whatever the frame shows, last, so nothing covers it.
    pub(super) fn draw_ra_popup(&mut self, out: &mut Vec<Draw>) {
        self.ra_popup.draw(&mut self.gpu, out);
    }
}

impl Popups {
    /// A popup on screen, or waiting for its turn.
    pub(super) fn busy(&self) -> bool { self.now.is_some() || !self.queue.is_empty() }

    /// As Engine::draw_ra_popup, for a frame that holds the game session.
    pub(super) fn draw(&mut self, gpu: &mut Compositor, out: &mut Vec<Draw>) {
        self.take();
        let now = Instant::now();
        let waiting = !self.queue.is_empty();
        // Done (or faded out early): the next one is taken at once.
        loop {
            let done = self.now.as_ref().is_some_and(|s| {
                let Some(started) = s.started else { return false };
                let ms = started.elapsed().as_millis() as u64;
                let end = if Popups::with_badge(&s.notice) { s.fold_at + 2 * slot_ui::RA_PHASE_MS }
                    else { slot_ui::RA_LINE_TOTAL_MS };
                ms >= end || s.ending.is_some_and(|at| at.elapsed().as_millis() as u64 >= LEAVE_MS)
            });
            if done { self.now = None; }
            if self.now.is_some() { break; }
            let Some(notice) = self.queue.pop_front() else { return };
            self.now = Some(Showing { notice, taken: now, started: None, fold_at: slot_ui::RA_FOLD_MS,
                synced_seen: false, ending: None, picture: None, tries: 0, next_try: now });
        }
        let sync = self.now.as_ref().and_then(|s| self.sync(&s.notice));
        let Some(s) = self.now.as_mut() else { return };
        // Its picture: RA may still be downloading it. Before the start,
        // every 100 ms for up to a second; after, a few spaced tries.
        if s.picture.is_none() && !s.notice.badge.is_empty() && now >= s.next_try
            && (s.started.is_none() || s.tries < 12) {
            s.tries += 1;
            s.next_try = now + if s.started.is_none() { PICTURE_RETRY } else { Duration::from_millis(350) };
            s.picture = badge_picture(&s.notice.badge);
        }
        if s.started.is_none() {
            if s.picture.is_some() || s.notice.badge.is_empty() || now >= s.taken + PICTURE_WAIT {
                s.started = Some(now);
            } else { return; }
        }
        let ms = s.started.map_or(0, |at| at.elapsed().as_millis() as u64);
        // Sending and nothing waiting: hold it open for the check; once it
        // comes, keep it a moment, then fold.
        let open_end = |fold_at: u64| fold_at + 2 * slot_ui::RA_PHASE_MS;
        if sync == Some(slot_ui::RaSync::Synced) && !s.synced_seen {
            s.synced_seen = true;
            // Synced late in its hold (or while held open): the check
            // still shows a moment before it folds.
            if ms <= s.fold_at && ms + CHECK_SHOWN > s.fold_at {
                s.fold_at = (ms + CHECK_SHOWN).min(MAX_SHOW - 2 * slot_ui::RA_PHASE_MS).max(s.fold_at);
            }
        }
        if sync == Some(slot_ui::RaSync::Sending) && !waiting && ms >= s.fold_at
            && open_end(ms) <= MAX_SHOW && s.ending.is_none() {
            s.fold_at = ms;
        }
        let n = &s.notice;
        let progress = n.online.and(launch_progress(&n.detail));
        let subtitle = match progress {
            Some((done, all)) if !n.earned => format!("{done} of {all} unlocked"),
            _ => n.detail.clone(),
        };
        let badge = match (&s.picture, n.earned, Popups::with_badge(n)) {
            (Some((rgba, w, h)), _, _) => slot_ui::RaBadge::Image(rgba, *w, *h),
            (None, true, _) => slot_ui::RaBadge::Star,
            (None, false, true) => slot_ui::RaBadge::Ra,
            _ => slot_ui::RaBadge::None,
        };
        // The sending dots pulse: drawn apart, their room left in the card.
        let drawn_sync = sync.map(|v| if v == slot_ui::RaSync::Sending { slot_ui::RaSync::Pulsing } else { v });
        let card = slot_ui::RaCard {
            heading: if n.completed { "GAME COMPLETED" } else if n.earned { "ACHIEVEMENT EARNED" } else { "RETROACHIEVEMENTS" },
            online: if n.earned || n.completed { None } else { n.online },
            title: &n.title,
            subtitle: &subtitle,
            bar: if n.earned || n.completed { Some(1.0) } else { progress.map(|(d, a)| d as f32 / a as f32) },
            sync: drawn_sync,
            badge,
        };
        let max_w = (out_w() as f32 * 0.85) as u32;
        let key = format!("{}|{}|{}|{}|{:?}|{:?}|{}|{}", n.title, subtitle, n.earned, n.completed, n.online,
            drawn_sync, s.picture.is_some(), max_w);
        let card_w = slot_ui::ra_card_width(&card, max_w);
        if key != self.key || self.face.is_none() {
            let face = slot_ui::ra_card_face(&card, card_w);
            let tex = match self.face {
                Some((tex, _, _)) => { gpu.update_face(tex, &face); tex }
                None => gpu.create_face(&face),
            };
            self.face = Some((tex, face.w, face.h));
            self.key = key;
        }
        if self.dot.is_none() {
            let face = slot_ui::ra_dot_face();
            self.dot = Some((gpu.create_face(&face), face.w, face.h));
        }
        let Some((tex, w, h)) = self.face else { return };
        let Some(s) = self.now.as_ref() else { return };
        let (w, h) = (w as f32, h as f32);
        let leave = s.ending.map_or(1.0, |at| 1.0 - (at.elapsed().as_millis() as f32 / LEAVE_MS as f32).min(1.0));
        let (x, margin) = (12.0, 12.0);
        out.push(Draw::Ink(None));
        if Popups::with_badge(&s.notice) {
            // RetroArch's motion: down, unfold, hold, fold, up.
            let (slide, unfold) = slot_ui::ra_card_motion(ms, s.fold_at);
            let y = (margin - (h + margin + 2.0) * (1.0 - slide)).round();
            let visible = slot_ui::RA_BADGE as f32 + (w - slot_ui::RA_BADGE as f32) * unfold;
            out.push(Draw::Span(Some(slot_gfx::Span { left: x, right: x + visible, feather_left: 0.0, feather_right: 0.0 })));
            out.push(Draw::Tex { x, y, w, h, tex, alpha: leave });
            if sync == Some(slot_ui::RaSync::Sending) {
                if let Some((dot, dw, dh)) = self.dot {
                    let (dw, dh) = (dw as f32, dh as f32);
                    for (i, (cx, cy)) in slot_ui::ra_dots(card_w).into_iter().enumerate() {
                        out.push(Draw::Tex { x: x + cx - dw / 2.0, y: y + cy - dh / 2.0, w: dw, h: dh, tex: dot,
                            alpha: slot_ui::ra_dot_alpha(i, ms) * leave });
                    }
                }
            }
            out.push(Draw::Span(None));
        } else {
            out.push(Draw::Tex { x, y: margin, w, h, tex, alpha: slot_ui::ra_line_alpha(ms) * leave });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_launch_notices_count() {
        assert_eq!(launch_progress("You have 1 of 16 achievements unlocked"), Some((1, 16)));
        assert_eq!(launch_progress("You have 0 of 42 achievements unlocked."), Some((0, 42)));
        assert_eq!(launch_progress("You have 0 of 0 achievements unlocked"), None);
        assert_eq!(launch_progress("This game has no achievements"), None);
        assert_eq!(launch_progress("You have 5 of 3 achievements unlocked"), None);
    }

    #[test]
    fn android_hands_over_its_notice_as_json() {
        let n: Notice = serde_json::from_str(r#"{"title":"Sky High","detail":"Reach stage 4","earned":true,
            "badge":"","awardId":7,"offlineEarned":true,"syncSummary":false}"#).unwrap();
        assert!(n.earned && n.offline_earned && n.award_id == 7 && n.online.is_none());
        let mut p = Popups::default();
        assert_eq!(p.sync(&n), Some(slot_ui::RaSync::Waiting));
        p.acked.push_back(7);
        assert_eq!(p.sync(&n), Some(slot_ui::RaSync::Synced));
        let start: Notice = serde_json::from_str(r#"{"title":"After Burner","detail":"","online":true}"#).unwrap();
        assert_eq!(start.online, Some(true));
        assert_eq!(p.sync(&start), None);
    }
}

/// Menu > RetroAchievements' Progress and Challenges switches, as Android
/// keeps them (pushRaPage).
pub(crate) static RA_SHOW_PROGRESS: AtomicBool = AtomicBool::new(true);
pub(crate) static RA_SHOW_CHALLENGES: AtomicBool = AtomicBool::new(true);

type Tex = (slot_gfx::TexId, u32, u32);

/// The bottom-right indicators, drawn by slot. as RetroArch draws them
/// (gfx_widget_leaderboard_display.c, beta16): the challenges' badges in a
/// row at the bottom right, the progress tracker above them for 2 s after
/// each change, its badge locked.
#[derive(Default)]
pub(super) struct Indicators {
    progress: Option<(u32, String, String)>,
    progress_since: Option<Instant>,
    progress_until: Option<Instant>,
    challenges: Vec<(u32, String, Instant)>,
    pictures: std::collections::HashMap<String, (Option<(Vec<u8>, u32, u32)>, Instant, u8)>,
    /// One texture per place in the row (six at most), redrawn only when
    /// what it shows changes: slot. never frees a texture, so none is made
    /// per frame.
    badges: Vec<(Tex, String)>,
    tracker: Option<Tex>,
    tracker_key: String,
}

const FADE_MS: f32 = 160.0;

impl Indicators {
    pub(super) fn set(&mut self, snapshot: &slot_achievements::IndicatorSnapshot) {
        let now = Instant::now();
        let path = |b: &Option<std::path::PathBuf>| b.as_ref().map_or(String::new(), |p| p.to_string_lossy().into_owned());
        let next = snapshot.progress.as_ref().map(|p| (p.id, path(&p.badge), p.text.clone()));
        if next.is_some() && next != self.progress {
            if self.progress_until.is_none_or(|until| now >= until)
                || self.progress.as_ref().map(|p| p.0) != next.as_ref().map(|p| p.0) {
                self.progress_since = Some(now);
            }
            self.progress = next;
            self.progress_until = Some(now + Duration::from_millis(slot_ui::RA_PROGRESS_MS));
        }
        let old = std::mem::take(&mut self.challenges);
        let mut seen = std::collections::HashSet::new();
        for c in snapshot.challenges.iter().take(6) {
            if !seen.insert(c.id) { continue; }
            let since = old.iter().find(|o| o.0 == c.id).map_or(now, |o| o.2);
            self.challenges.push((c.id, path(&c.badge), since));
        }
    }

    /// Its picture, read at most every 400 ms until it is there (RA may
    /// still be downloading it), a dozen times at most.
    fn picture(&mut self, path: &str) -> Option<&(Vec<u8>, u32, u32)> {
        if path.is_empty() { return None; }
        let now = Instant::now();
        let entry = self.pictures.entry(path.to_owned()).or_insert((None, now, 0));
        if entry.0.is_none() && entry.2 < 12 && now >= entry.1 {
            entry.0 = badge_picture(path);
            entry.1 = now + Duration::from_millis(400);
            entry.2 += 1;
        }
        entry.0.as_ref()
    }

    pub(super) fn draw(&mut self, gpu: &mut Compositor, out: &mut Vec<Draw>) {
        let now = Instant::now();
        let s = slot_ui::RA_SPACING;
        let side = slot_ui::RA_INDICATOR as f32;
        let mut y = OUT_H as f32;
        let fade = |since: Instant| (since.elapsed().as_millis() as f32 / FADE_MS).min(1.0);
        if self.pictures.len() > 64 { self.pictures.clear(); }
        out.push(Draw::Ink(None));
        out.push(Draw::Span(None));
        if RA_SHOW_CHALLENGES.load(Ordering::Acquire) && !self.challenges.is_empty() {
            y -= side + s;
            let mut x = out_w() as f32;
            for (i, (_, path, since)) in self.challenges.clone().into_iter().enumerate() {
                x -= side + s;
                let has = self.picture(&path).is_some();
                // Its place is kept while its picture comes (RetroArch).
                if !has && !path.is_empty() && since.elapsed() < Duration::from_millis(600) { continue; }
                let key = format!("{path}|{has}");
                while self.badges.len() <= i {
                    let face = slot_ui::ra_indicator_badge(None, false);
                    self.badges.push(((gpu.create_face(&face), face.w, face.h), String::new()));
                }
                if self.badges[i].1 != key {
                    let face = slot_ui::ra_indicator_badge(self.picture(&path).map(|(rgba, w, h)| (&rgba[..], *w, *h)), false);
                    gpu.update_face(self.badges[i].0 .0, &face);
                    self.badges[i].1 = key;
                }
                let (tex, w, h) = self.badges[i].0;
                out.push(Draw::Tex { x, y, w: w as f32, h: h as f32, tex, alpha: fade(since) });
            }
        }
        let showing = self.progress_until.is_some_and(|until| now < until);
        if RA_SHOW_PROGRESS.load(Ordering::Acquire) && showing {
            if let Some((_, path, text)) = self.progress.clone() {
                let key = format!("{text}|{path}|{}", self.picture(&path).is_some());
                if key != self.tracker_key || self.tracker.is_none() {
                    let face = slot_ui::ra_progress_face(&text, self.picture(&path).map(|(rgba, w, h)| (&rgba[..], *w, *h)));
                    let tex = match self.tracker {
                        Some((tex, _, _)) => { gpu.update_face(tex, &face); tex }
                        None => gpu.create_face(&face),
                    };
                    self.tracker = Some((tex, face.w, face.h));
                    self.tracker_key = key;
                }
                if let Some((tex, w, h)) = self.tracker {
                    let (w, h) = (w as f32, h as f32);
                    y -= h + s;
                    let left = self.progress_until.map_or(0.0, |until| until.saturating_duration_since(now).as_millis() as f32);
                    let alpha = self.progress_since.map_or(1.0, fade).min((left / FADE_MS).min(1.0));
                    out.push(Draw::Tex { x: out_w() as f32 - w - s, y, w, h, tex, alpha });
                }
            }
        }
    }
}
