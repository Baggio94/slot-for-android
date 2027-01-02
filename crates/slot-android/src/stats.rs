//! Show Stats' line over the game: `FPS 30/30 | SPEED 100%`.
//!
//! The second FPS is the game's own: the new pictures it makes for each
//! second of its console. An N64 game chooses it (20, 30, 60) and its core
//! tells which picture is shown; on the other systems every frame of the
//! console counts as one. The first is what the player sees: the new
//! pictures that reached the screen in the last second. They part when the
//! handheld is late, or in Fast Forward.

/// What happened over a second or so of play.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Window {
    steps: u32,
    pictures: u32,
    shown: u32,
    span: f64,
}

#[derive(Default)]
pub struct Stats {
    now: Window,
    /// The second before: both make the numbers, or a game at 20 pictures a
    /// second would read 20, 21, 20...
    before: Option<Window>,
    /// Where the picture shown is in the console's memory.
    picture: Option<u32>,
    /// Where the last frames' pictures were, for the log.
    trail: std::collections::VecDeque<(u32, u32)>,
    /// A new picture since the last one drawn.
    fresh: bool,
    /// Screens drawn in a row without a frame of the console: a menu is open.
    still: u32,
    /// The game stood still in this second.
    stopped: bool,
}

/// This many screens without a frame of the console is a pause, not a late one.
const STILL: u32 = 10;

/// Frames kept for the log: enough to see a game's own rhythm.
const TRAIL: usize = 8;

impl Stats {
    /// One frame of the console ran. `shown` is its core's word on the
    /// picture it shows (Core::shown_picture), None where every frame is one.
    pub fn stepped(&mut self, shown: Option<(u32, u32)>) {
        self.now.steps += 1;
        self.still = 0;
        let new = match shown {
            None => true,
            // An interlaced picture moves by a line at every field.
            Some((at, line)) => self.picture.is_none_or(|before| at.abs_diff(before) > line * 2),
        };
        if let Some(shown) = shown {
            if self.trail.len() == TRAIL { self.trail.pop_front(); }
            self.trail.push_back(shown);
        }
        if new {
            self.picture = shown.map(|(at, _)| at);
            self.now.pictures += 1;
            self.fresh = true;
        }
    }

    /// The last frames' pictures, by their places in the console's memory
    /// (nothing on a system whose core doesn't tell): a count that looks
    /// wrong on a player's console is explained by its log.
    pub fn trail(&self) -> String {
        let Some((_, line)) = self.trail.back() else { return String::new() };
        let places: Vec<String> = self.trail.iter().map(|(at, _)| format!("{at:06X}")).collect();
        format!(", shown at {} ({line} a line)", places.join(" "))
    }

    /// The screen was drawn.
    pub fn drawn(&mut self) {
        if std::mem::take(&mut self.fresh) { self.now.shown += 1; }
        self.still = self.still.saturating_add(1);
        self.stopped |= self.still >= STILL;
    }

    /// The line for the `span` seconds that end now, on a console of `fps`
    /// frames a second. None when the game stood still in them (a menu was
    /// open): part of a second would read as a slow game.
    pub fn line(&mut self, span: f64, fps: f64) -> Option<String> {
        let now = Window { span, ..std::mem::take(&mut self.now) };
        if std::mem::take(&mut self.stopped) || now.steps == 0 {
            self.before = None;
            return None;
        }
        let both = match self.before.replace(now) {
            Some(b) => Window { steps: now.steps + b.steps, pictures: now.pictures + b.pictures,
                shown: now.shown + b.shown, span: now.span + b.span },
            None => now,
        };
        let speed = f64::from(now.steps) / (fps * now.span);
        let game = f64::from(both.pictures) * fps / f64::from(both.steps);
        let seen = f64::from(both.shown) / f64::from(both.pictures.max(1))
            * game * f64::from(both.steps) / (fps * both.span);
        Some(format!("FPS {seen:.0}/{game:.0} | SPEED {:.0}%", speed * 100.0))
    }

    /// Another game, or back from Android: nothing counted so far holds.
    pub fn reset(&mut self) { *self = Self::default(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: u32 = 640;

    #[test]
    fn the_log_tells_where_the_last_pictures_were() {
        let mut stats = Stats::default();
        stats.stepped(None);
        assert_eq!(stats.trail(), "", "a Game Boy");
        for n in 0..20 { stats.stepped(at(n / 2)); }
        assert_eq!(stats.trail(),
            ", shown at 100000 100000 125800 125800 100000 100000 125800 125800 (640 a line)");
    }
    /// Two pictures in turn, as a game draws them.
    fn at(n: u32) -> Option<(u32, u32)> { Some((0x10_0000 + (n % 2) * 0x2_5800, LINE)) }

    /// `seconds` of a 60 Hz screen, `steps` console frames for each refresh,
    /// a new picture every `every` of them: the last line shown.
    fn play(seconds: u32, steps: u32, every: u32, refresh: f64) -> String {
        let mut stats = Stats::default();
        let (mut frame, mut line) = (0, None);
        for _ in 0..seconds {
            let refreshes = (1.0 / refresh).round() as u32;
            for _ in 0..refreshes {
                for _ in 0..steps { stats.stepped(at(frame / every)); frame += 1; }
                stats.drawn();
            }
            line = stats.line(f64::from(refreshes) * refresh, 60.0);
        }
        line.unwrap()
    }

    #[test]
    fn a_game_at_its_own_speed_shows_the_same_number_twice() {
        assert_eq!(play(3, 1, 2, 1.0 / 60.0), "FPS 30/30 | SPEED 100%", "Donkey Kong 64");
        assert_eq!(play(3, 1, 3, 1.0 / 60.0), "FPS 20/20 | SPEED 100%", "Majora's Mask");
        assert_eq!(play(3, 1, 1, 1.0 / 60.0), "FPS 60/60 | SPEED 100%");
    }

    #[test]
    fn a_late_handheld_shows_fewer_pictures_than_the_game_makes() {
        assert_eq!(play(3, 1, 2, 1.0 / 48.0), "FPS 24/30 | SPEED 80%");
    }

    #[test]
    fn fast_forward_shows_its_speed_and_the_pictures_seen() {
        assert_eq!(play(3, 4, 2, 1.0 / 60.0), "FPS 60/30 | SPEED 400%");
        assert_eq!(play(3, 4, 2, 1.0 / 45.0), "FPS 45/30 | SPEED 300%");
    }

    #[test]
    fn a_2d_console_counts_every_frame() {
        let mut stats = Stats::default();
        for _ in 0..60 { stats.stepped(None); stats.drawn(); }
        assert_eq!(stats.line(1.0, 59.7275).unwrap(), "FPS 60/60 | SPEED 100%", "a Game Boy");
        stats.reset();
        // On a 60 Hz screen: one screen in six shows no new frame.
        for n in 0..60 { if n % 6 != 5 { stats.stepped(None); } stats.drawn(); }
        assert_eq!(stats.line(1.0, 50.0).unwrap(), "FPS 50/50 | SPEED 100%", "a European game");
    }

    #[test]
    fn an_interlaced_picture_is_not_a_new_one_at_every_field() {
        let mut stats = Stats::default();
        for n in 0..60 {
            stats.stepped(Some((0x10_0000 + (n / 2 % 2) * 0x9_6000 + n % 2 * LINE, LINE)));
            stats.drawn();
        }
        assert_eq!(stats.line(1.0, 60.0).unwrap(), "FPS 30/30 | SPEED 100%");
    }

    #[test]
    fn a_paused_game_has_no_numbers() {
        let mut stats = Stats::default();
        stats.drawn();
        assert_eq!(stats.line(1.0, 60.0), None);
    }

    #[test]
    fn opening_the_menu_does_not_read_as_a_slow_game() {
        let mut stats = Stats::default();
        for _ in 0..60 { stats.stepped(None); stats.drawn(); }
        assert!(stats.line(1.0, 60.0).is_some());
        for _ in 0..30 { stats.stepped(None); stats.drawn(); }
        for _ in 0..30 { stats.drawn(); }
        assert_eq!(stats.line(1.0, 60.0), None, "opened in this second");
        for _ in 0..60 { stats.stepped(None); stats.drawn(); }
        assert_eq!(stats.line(1.0, 60.0).unwrap(), "FPS 60/60 | SPEED 100%");
    }
}
