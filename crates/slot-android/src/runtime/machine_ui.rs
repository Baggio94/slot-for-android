//! Game menu > Settings > Machine: an arcade machine's own settings
//! (crate::machine), kept for the game.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MachineRow {
    Switch(crate::machine::Switch),
    /// Every switch as the machine came, once one is not.
    Factory,
    /// Many games read their switches only as they start.
    Restart,
}

impl Engine {
    pub(super) fn machine_rows(&self) -> Vec<MachineRow> {
        let Some(game) = self.game.as_ref() else { return Vec::new() };
        game.machine_switches().into_iter().map(MachineRow::Switch)
            .chain(game.machine_changed().then_some(MachineRow::Restart))
            .chain(game.machine_chosen().then_some(MachineRow::Factory)).collect()
    }

    /// Where a page of the paused game's Settings is on that list.
    pub(super) fn pause_settings_row(&self, label: usize) -> usize {
        self.pause_settings_rows().iter().position(|row| *row == label).unwrap_or(0)
    }

    pub(super) fn machine_menu_key(&mut self, code: i32) {
        let ShelfOverlay::PauseMachineSettings { row } = self.overlay else { return };
        let rows = self.machine_rows();
        match (code, rows.get(row)) {
            (19 | 20 | 102 | 103, _) => self.overlay = ShelfOverlay::PauseMachineSettings {
                row: move_menu_row(row, code, rows.len(), self.menu_repeat_dispatch) },
            (21 | 22, Some(MachineRow::Switch(switch))) => {
                if let Some(Err(error)) = self.game.as_mut().map(|game| game.step_machine(switch, code == 22)) {
                    set_error_message("Couldn't change this setting.", &error);
                }
            }
            (96, Some(MachineRow::Factory)) => {
                if let Some(Err(error)) = self.game.as_mut().map(GameSession::reset_machine_settings) {
                    set_error_message("Couldn't reset these settings.", &error);
                }
                let last = self.machine_rows().len().saturating_sub(1);
                self.overlay = ShelfOverlay::PauseMachineSettings { row: row.min(last) };
            }
            (96, Some(MachineRow::Restart)) => match self.game.as_mut().map(GameSession::restart_machine) {
                Some(Err(error)) => set_error_message("Couldn't restart the game.", &error),
                _ => self.overlay = ShelfOverlay::None,
            },
            (97, _) => self.overlay = ShelfOverlay::PauseSettings { row: self.pause_settings_row(MACHINE_ROW) },
            _ => {}
        }
    }
}
