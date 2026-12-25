//! The N64's third and fourth local players (3.6.0). Settings > Controls
//! keeps Port 1 and Port 2; in an N64 game a controller on neither takes
//! the first free of players 3 and 4 with its first press, as NX Redux's
//! PlayerSlots do, and keeps it while slot. runs, even switched off (it
//! finds its player again when it comes back). It plays with Port 2's
//! Controls and its own stick.

/// Players 3 and 4: their controllers and buttons.
#[derive(Debug, Default)]
pub(super) struct MorePlayers {
    /// Each one's controller fingerprint, "" for nobody.
    fps: [String; 2],
    /// The buttons each holds, as Port 2's (buttons2).
    pub(super) buttons: [u16; 2],
    /// Presses no frame has read yet, and their releases held back for it.
    unseen: [u16; 2],
    held_releases: [u16; 2],
}

impl MorePlayers {
    /// The player (0 for the third, 1 for the fourth) `fp` plays, taking
    /// the first free one if it has none: Some((player, newly)).
    pub(super) fn player_for(&mut self, fp: &str) -> Option<(usize, bool)> {
        if fp.is_empty() { return None; }
        if let Some(player) = self.fps.iter().position(|held| held == fp) {
            return Some((player, false));
        }
        let free = self.fps.iter().position(String::is_empty)?;
        self.fps[free] = fp.to_owned();
        Some((free, true))
    }

    /// A controller now on Port 1 or Port 2 gives its player back.
    pub(super) fn release(&mut self, fp: &str) {
        for (player, held) in self.fps.iter_mut().enumerate() {
            if held == fp {
                held.clear();
                self.buttons[player] = 0;
                self.unseen[player] = 0;
                self.held_releases[player] = 0;
            }
        }
    }

    pub(super) fn press(&mut self, player: usize, mask: u16) {
        self.buttons[player] |= mask;
        self.unseen[player] |= mask;
        self.held_releases[player] &= !mask;
    }

    pub(super) fn let_go(&mut self, player: usize, mask: u16) {
        if self.unseen[player] & mask != 0 { self.held_releases[player] |= mask; }
        else { self.buttons[player] &= !mask; }
    }

    /// A frame read every pending press: the held releases apply.
    pub(super) fn frame_read(&mut self) {
        for player in 0..2 {
            self.unseen[player] = 0;
            self.buttons[player] &= !self.held_releases[player];
            self.held_releases[player] = 0;
        }
    }

    /// Nobody holds anything (slot. left the screen, a controller went).
    pub(super) fn let_go_all(&mut self) {
        self.buttons = [0; 2];
        self.unseen = [0; 2];
        self.held_releases = [0; 2];
    }

    /// The third (0) or fourth (1) player's controller, "" for nobody.
    pub(super) fn controller(&self, player: usize) -> &str { &self.fps[player] }

    /// The port (2 or 3, from 0) a controller plays the N64 on, if any.
    pub(super) fn port_of(&self, fp: &str) -> Option<usize> {
        if fp.is_empty() { return None; }
        self.fps.iter().position(|held| held == fp).map(|player| 2 + player)
    }
}

#[cfg(test)]
mod tests {
    use super::MorePlayers;

    #[test]
    fn a_third_and_fourth_controller_play_players_3_and_4_and_keep_them() {
        let mut more = MorePlayers::default();
        assert_eq!(more.player_for("pad-a"), Some((0, true)));
        assert_eq!(more.player_for("pad-b"), Some((1, true)));
        assert_eq!(more.player_for("pad-c"), None, "four players at most");
        assert_eq!(more.player_for("pad-a"), Some((0, false)));
        assert_eq!(more.port_of("pad-b"), Some(3));
        // Moved to Port 2 in Controls: player 3 is free again.
        more.release("pad-a");
        assert_eq!(more.player_for("pad-c"), Some((0, true)));
    }

    #[test]
    fn a_tap_between_two_frames_still_reaches_the_game() {
        let mut more = MorePlayers::default();
        more.press(1, 0b100);
        more.let_go(1, 0b100);
        assert_eq!(more.buttons[1], 0b100, "the next frame sees it");
        more.frame_read();
        assert_eq!(more.buttons[1], 0);
    }
}
