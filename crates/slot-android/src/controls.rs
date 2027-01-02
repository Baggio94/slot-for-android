//! Settings > Controls: which controller plays on each port, and what each
//! of its keys is to slot.
//!
//! Every controller Android reports is known by a fingerprint: "builtin" for
//! the handheld's own controls (all of its internal input devices are one
//! controller), otherwise Android's input-device descriptor, which stays the
//! same when a Bluetooth controller reconnects. A controller's bindings
//! belong to it, not to its port: they follow it from Port 2 to Port 1.
//!
//! slot. itself only ever sees its own eighteen buttons (BUTTONS, as the
//! Android key codes it reads) plus the slot. button (MODE), which
//! can't be remapped, so a remapped controller drives the games, the menus
//! and every shortcut alike. Pure: no Android, no GL.
#![allow(unexpected_cfgs)]
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const BUILTIN: &str = "builtin";
/// The slot. button (KONKR top key, Retroid centre key): never remapped.
pub const MODE: i32 = 110;
pub const PORTS: usize = 2;
/// How long a Map or Detect waits for a button.
pub const LISTEN_MS: u64 = 5_000;
pub const FILE: &str = "slot-konkr-controls.json";

/// slot.'s own buttons, in the Port page's order, with the Android key code
/// each is read as. C and Z (BUTTON_C, BUTTON_Z) are the extra face buttons
/// of six-button pads (Retroid Pocket Classic 6-button, Mega Drive style
/// controllers); they come last so the older buttons keep their places.
pub const BUTTONS: [(&str, i32); 18] = [
    ("Up", 19), ("Down", 20), ("Left", 21), ("Right", 22),
    ("A", 96), ("B", 97), ("X", 99), ("Y", 100),
    ("L1", 102), ("R1", 103), ("L2", 104), ("R2", 105),
    ("L3", 106), ("R3", 107), ("SELECT", 109), ("START", 108),
    ("C", 98), ("Z", 101),
];

/// A stick's eight directions, as a controller's keys: the left stick's up,
/// down, left and right, then the right one's. Android has no key for them:
/// slot. reads the sticks itself (runtime/controls_ui.rs pad_sticks).
pub const STICKS: [&str; 8] = [
    "LS Up", "LS Down", "LS Left", "LS Right",
    "RS Up", "RS Down", "RS Left", "RS Right",
];
/// The key code of the first of them, past every one of Android's.
pub const STICK_CODE: i32 = 1001;
/// The right stick's up among STICKS.
pub const RIGHT_STICK: u8 = 4;

/// Which of STICKS a key code is.
pub fn stick_way(code: i32) -> Option<u8> {
    (STICK_CODE..STICK_CODE + STICKS.len() as i32).contains(&code).then(|| (code - STICK_CODE) as u8)
}

/// The directions two sticks (left x, y, right x, y; down and right are
/// plus) are pushed in, a bit each as STICKS: past half way, and until they
/// are back under 40 %, so a stick held at the edge doesn't tap.
pub fn stick_ways(axes: [i32; 4], before: u8) -> u8 {
    const PUSHED: i32 = 16_384;
    const BACK: i32 = 13_107;
    let [x, y, rx, ry] = axes;
    [-y, y, -x, x, -ry, ry, -rx, rx].into_iter().enumerate().fold(0, |ways, (way, push)| {
        let least = if before & 1 << way != 0 { BACK } else { PUSHED };
        if push >= least { ways | 1 << way } else { ways }
    })
}

/// The sticks without those of their directions (a bit each, as STICKS)
/// that play something else.
pub fn without_ways<T: Copy + Default + PartialOrd>(axes: [T; 4], ways: u8) -> [T; 4] {
    let [x, y, rx, ry] = axes;
    let rest = |axis: T, minus: u8, plus: u8| {
        let gone = if axis < T::default() { minus } else { plus };
        if ways & 1 << gone != 0 { T::default() } else { axis }
    };
    [rest(x, 2, 3), rest(y, 0, 1), rest(rx, 6, 7), rest(ry, 4, 5)]
}

/// slot.'s own menus can't be used without these (BUTTONS' Up, Down, A): A
/// selects, Up and Down move. They always keep a key, or a cleared A locks
/// the player out of the very page that would give it back: Clear refuses
/// them, a mapping that would leave one keyless is refused, and a saved
/// controller that has lost one gets its own key back on load.
pub const ESSENTIAL: [usize; 3] = [0, 1, 4];

/// A controller's own settings. Only what differs from the defaults is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    /// Last name Android gave it, to show it while it's off.
    pub name: String,
    /// slot. button name -> the controller's key code; 0 = no key.
    pub binds: BTreeMap<String, i32>,
    /// The left stick drives the D-pad (true by default).
    pub stick_off: bool,
}

impl Pad {
    pub fn bind(&self, button: usize) -> Option<i32> {
        let (name, default) = BUTTONS[button];
        match self.binds.get(name).copied() {
            Some(0) => None,
            Some(code) => Some(code),
            // Its own key, unless another button has it: a controller saved
            // before C and Z existed may have given BUTTON_C or BUTTON_Z to
            // another button, which keeps it. (Mapping always swaps, so for
            // the older buttons this never happens.)
            None if self.binds.values().any(|&code| code == default) => None,
            None => Some(default),
        }
    }

    fn set(&mut self, button: usize, code: Option<i32>) {
        let (name, default) = BUTTONS[button];
        let code = code.unwrap_or(0);
        if code == default { self.binds.remove(name); }
        else { self.binds.insert(name.to_owned(), code); }
    }

    /// The slot. button this controller key is, if any.
    pub fn button_for(&self, code: i32) -> Option<usize> {
        (0..BUTTONS.len()).find(|&button| self.bind(button) == Some(code))
    }

    pub fn essential(button: usize) -> bool { ESSENTIAL.contains(&button) }

    /// Bind `code` to `button`. A key already bound elsewhere swaps with it,
    /// so no key ever does two things. False, changing nothing, when the key
    /// is an essential button's and `button` has none to give it in return,
    /// or when an essential button would be left on a stick: Android's own
    /// pages (slot.'s dialogs) only know keys.
    pub fn map(&mut self, button: usize, code: i32) -> bool {
        let old = self.bind(button);
        let stick = |code: i32| stick_way(code).is_some();
        if Self::essential(button) && stick(code)
            || old.is_some_and(stick) && self.button_for(code).is_some_and(Self::essential) { return false; }
        if let Some(other) = self.button_for(code).filter(|&other| other != button) {
            if old.is_none() && Self::essential(other) { return false; }
            self.set(other, old);
        }
        self.set(button, Some(code));
        true
    }

    /// Leave `button` without a key. False, changing nothing, for an
    /// essential button.
    pub fn clear(&mut self, button: usize) -> bool {
        if Self::essential(button) { return false; }
        self.set(button, None);
        true
    }

    /// Give every essential button that has no key its own key back. That
    /// key goes with it: a button that took it since is left without one,
    /// unless it is essential too. True when anything changed.
    pub fn keep_essentials(&mut self) -> bool {
        let mut changed = false;
        for button in ESSENTIAL {
            if self.bind(button).is_some() { continue; }
            let own = BUTTONS[button].1;
            match self.button_for(own) {
                Some(other) if Self::essential(other) => continue,
                Some(other) => self.set(other, None),
                None => {}
            }
            self.set(button, Some(own));
            changed = true;
        }
        changed
    }

    /// The stick directions (a bit each, as STICKS) that play a button of
    /// slot.'s by themselves.
    pub fn stick_keys(&self) -> u8 {
        self.binds.values().filter_map(|&code| stick_way(code)).fold(0, |ways, way| ways | 1 << way)
    }

    pub fn is_default(&self) -> bool { self.binds.is_empty() && !self.stick_off }

    pub fn reset(&mut self) {
        self.binds.clear();
        self.stick_off = false;
    }
}

/// A controller Android reports right now.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Device {
    pub id: i32,
    pub name: String,
    pub fp: String,
    /// Android's own descriptor, for the handheld's own controls too.
    #[serde(default)]
    pub own: String,
    /// Android says it has L3 and R3.
    #[serde(default)]
    pub sticks: bool,
    /// Android says it has C and Z: a six-button pad. Not believed for the
    /// handheld's own controls (the 4-button Retroid Pocket Classic says
    /// so too, Siham 2026-12-11): SIX_BUTTON_PADS there.
    #[serde(default)]
    pub cz: bool,
    /// Its USB vendor:product, "2022:3002".
    #[serde(default)]
    pub vp: String,
}

/// Handhelds' own controllers known to have C and Z, by vendor:product:
/// the Retroid Pocket Classic 6-button's (saiyupunch/rpclassic-remap).
pub const SIX_BUTTON_PADS: [&str; 1] = ["2022:3002"];

impl Device {
    /// It has C and Z: a known six-button handheld, or an external pad
    /// that Android says has them.
    pub fn six_buttons(&self) -> bool {
        SIX_BUTTON_PADS.contains(&self.vp.as_str()) || (self.cz && self.fp != BUILTIN)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Controls {
    /// Fingerprint of the controller on each port; "" = none.
    pub ports: [String; PORTS],
    pub pads: BTreeMap<String, Pad>,
    /// Systems > [system] > Controls, by system ("gba", "nes"...).
    pub systems: BTreeMap<String, Layout>,
    /// The in-game Controls, by game (its ROM's library key).
    pub games: BTreeMap<String, Layout>,
    pub hotkeys: Hotkeys,
    pub menu_swap_ab: bool,
    /// The handheld's own controls sent L3 or R3 once: they exist.
    pub builtin_sticks: bool,
    /// The controllers that sent C or Z once: they have them, whatever
    /// Android says.
    pub cz_pads: BTreeSet<String>,
    /// The controllers whose right stick was pushed once: it plays the
    /// N64's C buttons, and R2 is Fast Forward there too.
    pub right_sticks: BTreeSet<String>,
    /// The handheld's own controls are a six-button pad (Device::six_buttons):
    /// the Mega Drive's six play by name. Android's word now, never saved.
    #[serde(skip)]
    pub builtin_six: bool,
    /// The panel of the arcade game being played.
    #[serde(skip)]
    pub panel: Panel,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            ports: [BUILTIN.to_owned(), String::new()], pads: BTreeMap::new(),
            systems: BTreeMap::new(), games: BTreeMap::new(), hotkeys: Hotkeys::default(),
            builtin_sticks: false, menu_swap_ab: false, cz_pads: BTreeSet::new(), right_sticks: BTreeSet::new(),
            builtin_six: false, panel: Panel::default(),
        }
    }
}

pub fn menu_action(code: i32, swap: bool) -> i32 {
    match (swap, code) { (true, 96) => 97, (true, 97) => 96, _ => code }
}
pub fn menu_keycap(key: &str, swap: bool) -> &str {
    match (swap, key) { (true, "A") => "B", (true, "B") => "A", _ => key }
}

impl Controls {
    pub fn port_of(&self, fp: &str) -> Option<usize> {
        (!fp.is_empty()).then(|| self.ports.iter().position(|p| p == fp)).flatten()
    }

    pub fn on_port(&self, port: usize) -> Option<&str> {
        self.ports.get(port).map(String::as_str).filter(|fp| !fp.is_empty())
    }

    /// The port `fp` plays on now. While Port 1's controller is off
    /// (`port1_here`: it is connected), the handheld's own controls play
    /// there: the handheld is never left without a player 1. The choice in
    /// Settings > Controls stays, for when that controller comes back.
    pub fn playing_port(&self, fp: &str, port1_here: bool) -> Option<usize> {
        if fp == BUILTIN && !port1_here { Some(0) } else { self.port_of(fp) }
    }

    /// Who plays on `port` now (playing_port), "" for nobody.
    pub fn playing_on(&self, port: usize, port1_here: bool) -> &str {
        match self.on_port(port).unwrap_or("") {
            _ if port == 0 && !port1_here => BUILTIN,
            BUILTIN if !port1_here => "",
            fp => fp,
        }
    }

    pub fn pad(&self, fp: &str) -> Pad {
        self.pads.get(fp).cloned().unwrap_or_default()
    }

    pub fn pad_mut(&mut self, fp: &str) -> &mut Pad {
        self.pads.entry(fp.to_owned()).or_default()
    }

    /// What a controller key is to slot.: one of BUTTONS' codes, MODE for the
    /// slot. button, or nothing. A stick direction is the D-pad's unless the
    /// stick is off or that way has a button of its own, whatever the D-pad
    /// keys are bound to.
    pub fn slot_code(&self, fp: &str, code: i32, stick: bool) -> Option<i32> {
        let pad = self.pads.get(fp);
        if stick {
            let off = pad.is_some_and(|p| p.stick_off
                || (19..=22).contains(&code) && p.stick_keys() & 1 << (code - 19) != 0);
            return (!off && (19..=22).contains(&code)).then_some(code);
        }
        if code == MODE { return Some(MODE); }
        let button = match pad {
            Some(pad) => pad.button_for(code),
            None => BUTTONS.iter().position(|(_, default)| *default == code),
        }?;
        Some(BUTTONS[button].1)
    }

    /// Put `fp` on `port`. A controller already on the other port swaps
    /// with this one; Port 1 is never left empty.
    pub fn assign(&mut self, port: usize, fp: &str) {
        if port >= PORTS { return; }
        let old = std::mem::take(&mut self.ports[port]);
        if let Some(other) = self.port_of(fp) {
            self.ports[other] = if other == 0 && old.is_empty() { BUILTIN.to_owned() } else { old };
        }
        self.ports[port] = fp.to_owned();
        self.know(fp);
        if self.ports[0].is_empty() { self.ports[0] = BUILTIN.to_owned(); }
        if self.ports[1] == self.ports[0] { self.ports[1].clear(); }
    }

    /// slot. has met this controller: it never takes a port by itself again.
    fn know(&mut self, fp: &str) {
        if fp != BUILTIN && !fp.is_empty() { self.pads.entry(fp.to_owned()).or_default(); }
    }

    /// A controller slot. has never met pressed a button: it takes Port 2 if
    /// nobody has it. Only once: a controller the player then moved or set
    /// aside stays where they put it. True when it took Port 2.
    pub fn claim_free_port(&mut self, fp: &str) -> bool {
        if fp == BUILTIN || fp.is_empty() || self.pads.contains_key(fp)
            || self.port_of(fp).is_some() || self.on_port(1).is_some()
        {
            return false;
        }
        self.ports[1] = fp.to_owned();
        self.know(fp);
        true
    }

    /// The handheld's own controls, met under their descriptor before slot.
    /// knew them (the Odin 3's, until 3.5.0): the port they had, their keys
    /// and what was learned of them are the handheld's. True when any was.
    pub fn adopt_own(&mut self, was: &str) -> bool {
        if was.is_empty() || was == BUILTIN { return false; }
        let port = self.port_of(was);
        let pad = self.pads.remove(was);
        let (cz, right) = (self.cz_pads.remove(was), self.right_sticks.remove(was));
        if port.is_none() && pad.is_none() && !cz && !right { return false; }
        if let Some(port) = port {
            for other in &mut self.ports { if other == BUILTIN { other.clear(); } }
            self.ports[port] = BUILTIN.to_owned();
            if self.ports[0].is_empty() { self.ports.swap(0, 1); }
        }
        if let Some(pad) = pad.filter(|pad| !pad.is_default()) {
            if self.pad(BUILTIN).is_default() { self.pads.insert(BUILTIN.to_owned(), Pad { name: String::new(), ..pad }); }
        }
        if cz { self.cz_pads.insert(BUILTIN.to_owned()); }
        if right { self.right_sticks.insert(BUILTIN.to_owned()); }
        true
    }

    /// The controllers ◀▶ goes through on `port`, in order. `connected` is
    /// every connected controller's fingerprint (built-in included).
    /// The same order whatever is chosen now, so ◀▶ always goes round the
    /// same stops: Port 1 starts with the handheld's own controls, Port 2
    /// with None and ends with them.
    pub fn candidates(&self, port: usize, connected: &[String]) -> Vec<String> {
        let mut list: Vec<String> = Vec::new();
        let mut push = |fp: &str| if !list.iter().any(|f| f == fp) { list.push(fp.to_owned()); };
        if port == 1 { push(""); } else { push(BUILTIN); }
        for fp in connected.iter().filter(|fp| fp.as_str() != BUILTIN) { push(fp); }
        // A controller that is off stays a stop while it holds this port.
        if let Some(fp) = self.on_port(port) { push(fp); }
        push(BUILTIN);
        list
    }

    /// ◀▶ on a port's Controller row. A stop that would leave Port 1 with
    /// nothing is passed over.
    pub fn cycle(&mut self, port: usize, right: bool, connected: &[String]) {
        let list = self.candidates(port, connected);
        let n = list.len();
        let current = self.ports[port].clone();
        let at = list.iter().position(|fp| *fp == current).unwrap_or(0);
        for step in 1..=n {
            let fp = list[if right { (at + step) % n } else { (at + n - step % n) % n }].clone();
            if fp == current { return; }
            if fp.is_empty() { self.ports[port].clear(); return; }
            // Port 2 taking Port 1's controller while Port 2 had none: Port 1
            // takes another connected controller, or this stop is skipped.
            if port == 1 && current.is_empty() && self.port_of(&fp) == Some(0) {
                let other = connected.iter()
                    .find(|c| **c != fp && self.port_of(c).is_none()).cloned();
                let Some(other) = other else { continue };
                self.ports[0] = other.clone();
                self.ports[1] = fp.clone();
                self.know(&other);
                self.know(&fp);
                return;
            }
            self.assign(port, &fp);
            return;
        }
    }

    /// Settings > Controls > Reset to Default: every controller's keys back
    /// to the defaults, and the hotkeys too. Who is on which port stays.
    pub fn reset_all(&mut self) {
        self.menu_swap_ab = false;
        for pad in self.pads.values_mut() { pad.reset(); }
        self.hotkeys = Hotkeys::default();
    }

    /// Remember the name Android gives a controller, for when it's off.
    /// True when something changed.
    pub fn remember(&mut self, device: &Device) -> bool {
        if device.fp == BUILTIN || self.pads.get(&device.fp).is_some_and(|p| p.name == device.name) {
            return false;
        }
        if !self.pads.contains_key(&device.fp) { return false; }
        self.pad_mut(&device.fp).name = device.name.clone();
        true
    }
}

/// Up, down, left and right, the D-pad's keys and bits in their order.
const WAYS: [&str; 4] = ["Up", "Down", "Left", "Right"];

/// key_name on a controller whose only direction is its D-pad's (`stickless`):
/// Up there, D-Pad Up beside a stick.
pub fn key_name_on(code: i32, stickless: bool) -> String {
    match code { 19..=22 if stickless => WAYS[(code - 19) as usize].into(), _ => key_name(code) }
}

/// The name shown for a key of a controller.
pub fn key_name(code: i32) -> String {
    if let Some(way) = stick_way(code) { return STICKS[way as usize].into(); }
    match code {
        19 => "D-Pad Up".into(), 20 => "D-Pad Down".into(),
        21 => "D-Pad Left".into(), 22 => "D-Pad Right".into(),
        96 => "A".into(), 97 => "B".into(), 98 => "C".into(),
        99 => "X".into(), 100 => "Y".into(), 101 => "Z".into(),
        102 => "L1".into(), 103 => "R1".into(), 104 => "L2".into(), 105 => "R2".into(),
        106 => "L3".into(), 107 => "R3".into(),
        108 => "START".into(), 109 => "SELECT".into(), 110 => "MODE".into(),
        // KEYCODE_BUTTON_1..16, sent by generic (DirectInput) controllers.
        188..=203 => format!("Button {}", code - 187),
        4 => "Back".into(), 23 => "D-Pad Center".into(), 66 => "Enter".into(),
        62 => "Space".into(),
        _ => format!("Key {code}"),
    }
}

/// Where a pressed controller key went, so its release goes there too even
/// if a menu opened (or a game started) in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sink {
    /// slot.'s Port 1 input: games, menus, shortcuts.
    Slot(i32),
    /// The second player's buttons in a NES, SNES or Mega Drive game.
    Port2(i32),
    /// The N64's third (0) or fourth (1) player's buttons.
    Player34(usize, i32),
    /// Consumed (a Map or Detect), or ignored.
    Nowhere,
}

/// What the engine is doing when a key arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// A game is on screen with no menu over it.
    pub playing: bool,
    /// That game takes a second player here: a NES, SNES or Mega Drive game
    /// outside Multiplayer.
    pub second_player: bool,
}

/// Where a key pressed on `port` (None: on no port) goes. `code` is already
/// slot.'s (Controls::slot_code).
pub fn sink(port: Option<usize>, code: i32, moment: Moment) -> Sink {
    match port {
        Some(0) => Sink::Slot(code),
        // Port 2's slot. button would let the second player eject.
        Some(_) if code == MODE => Sink::Nowhere,
        Some(_) if moment.playing =>
            if moment.second_player { Sink::Port2(code) } else { Sink::Nowhere },
        // The menus answer every controller.
        Some(_) => Sink::Slot(code),
        // A controller on no port (the handheld, when two Bluetooth
        // controllers play) keeps the slot. button and the menus.
        None if code == MODE => Sink::Slot(code),
        None if moment.playing => Sink::Nowhere,
        None => Sink::Slot(code),
    }
}

/// Presses not yet released, by (Android device id, key code).
#[derive(Debug, Default)]
pub struct Held {
    keys: BTreeMap<(i32, i32), Sink>,
}

impl Held {
    pub fn press(&mut self, device: i32, code: i32, sink: Sink) {
        self.keys.insert((device, code), sink);
    }

    /// The sink of a press, forgotten now. None when the press was never
    /// seen (it began before slot. was in front): ignore the release.
    pub fn release(&mut self, device: i32, code: i32) -> Option<Sink> {
        self.keys.remove(&(device, code))
    }

    /// Every key a device still holds, released: it was disconnected.
    pub fn drop_device(&mut self, device: i32) -> Vec<Sink> {
        let keys: Vec<(i32, i32)> = self.keys.keys().copied().filter(|(d, _)| *d == device).collect();
        keys.into_iter().filter_map(|key| self.keys.remove(&key)).collect()
    }

    pub fn holds(&self, device: i32, code: i32) -> bool { self.keys.contains_key(&(device, code)) }
}

/// A Map (one slot. button of a port's controller) or a Detect (whichever
/// controller presses a button takes the port) waiting for its button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listen {
    Key { port: usize, button: usize, until: u64 },
    Controller { port: usize, until: u64 },
    /// A console button of a system's or a game's Port page.
    Console { port: usize, button: usize, until: u64 },
    /// A hotkey: the Hotkey Button (optional) then a key.
    Hotkey { action: Action, until: u64 },
    /// The Hotkey Button itself (#158): whichever button is pressed next.
    HotkeyButton { until: u64 },
}

impl Listen {
    pub fn until(self) -> u64 {
        match self {
            Listen::Key { until, .. } | Listen::Controller { until, .. }
            | Listen::Console { until, .. } | Listen::Hotkey { until, .. }
            | Listen::HotkeyButton { until } => until,
        }
    }
    #[cfg(test)]
    pub fn port(self) -> usize {
        match self {
            Listen::Key { port, .. } | Listen::Controller { port, .. }
            | Listen::Console { port, .. } => port,
            Listen::Hotkey { .. } | Listen::HotkeyButton { .. } => 0,
        }
    }
    /// Whole seconds left, for the countdown: 5 .. 1.
    pub fn seconds_left(self, now: u64) -> u64 {
        self.until().saturating_sub(now).div_ceil(1000).max(1)
    }
}

/// A row of a Port page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortRow { Controller, Button(usize), Stick, Reset }

/// A port with no controller only offers its Controller row. C and Z only
/// for a controller that has them (`cz`: Android says so, or the player
/// gave them a key): a four-button handheld has nothing to play them
/// (Siham 2026-12-11).
pub fn port_rows(has_controller: bool, cz: bool) -> Vec<PortRow> {
    let mut rows = vec![PortRow::Controller];
    if has_controller {
        rows.extend((0..BUTTONS.len()).filter(|&i| cz || !matches!(BUTTONS[i].0, "C" | "Z"))
            .map(PortRow::Button));
        rows.push(PortRow::Stick);
        rows.push(PortRow::Reset);
    }
    rows
}

/// Rows a scrolling page shows at once.
pub const VISIBLE_ROWS: usize = 6;

/// First row shown on a page of `rows` whose first row shown was `top`: the
/// list stays put while the selected row moves inside the six, and follows
/// it once it comes within a row of an edge, so the next row always shows.
/// The list never scrolls past its end.
#[cfg(test)]
pub fn scroll_follow(top: usize, selected: usize, rows: usize) -> usize {
    scroll_follow_in(top, selected, rows, VISIBLE_ROWS)
}

/// scroll_follow with `visible` rows on screen (3 on the in-game Screen
/// page).
pub fn scroll_follow_in(top: usize, selected: usize, rows: usize, visible: usize) -> usize {
    let visible = visible.max(3);
    let max = rows.saturating_sub(visible);
    let mut top = top.min(max);
    if selected + 2 > top + visible { top = selected + 2 - visible; }
    if selected < top + 1 { top = selected.saturating_sub(1); }
    top.min(max)
}

// ---------------------------------------------------------------------------
// Systems > [system] > Controls, and the in-game Controls (one game): which
// slot. button plays each of the console's buttons, and what X/Y and L1/R1
// do where the console has no such buttons.

/// The libretro joypad bits (slot_retro::ButtonMask), which are also the
/// bits of slot.'s own buttons.
pub mod bit {
    pub const B: u16 = 1 << 0;
    pub const Y: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const START: u16 = 1 << 3;
    pub const UP: u16 = 1 << 4;
    pub const DOWN: u16 = 1 << 5;
    pub const LEFT: u16 = 1 << 6;
    pub const RIGHT: u16 = 1 << 7;
    pub const A: u16 = 1 << 8;
    pub const X: u16 = 1 << 9;
    pub const L: u16 = 1 << 10;
    pub const R: u16 = 1 << 11;
    /// C and Z: slot.'s own, never a core's. A console button reads them
    /// only where Controls maps it to them (Mega Drive C and Z).
    pub const C: u16 = 1 << 12;
    pub const Z: u16 = 1 << 13;
    /// L2 and R2, only in an arcade game whose panel has a use for them
    /// (runtime n64_trigger): elsewhere they are Rewind and Fast Forward.
    pub const L2: u16 = 1 << 14;
    pub const R2: u16 = 1 << 15;
}

/// The name of one of slot.'s buttons, by its bit; "None" for no button.
pub fn slot_button_name(slot: u16) -> &'static str {
    match slot {
        bit::UP => "Up", bit::DOWN => "Down", bit::LEFT => "Left", bit::RIGHT => "Right",
        bit::A => "A", bit::B => "B", bit::X => "X", bit::Y => "Y",
        bit::L => "L1", bit::R => "R1", bit::SELECT => "SELECT", bit::START => "START",
        bit::C => "C", bit::Z => "Z",
        bit::L2 => "L2", bit::R2 => "R2",
        _ => "None",
    }
}

/// What plays a console button: one of slot.'s buttons (its bit, 0 for
/// none) or a stick's direction (one of STICKS).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Button(u16), Stick(u8) }

impl From<u16> for Source {
    fn from(slot: u16) -> Self { Source::Button(slot) }
}

/// What the direction of the D-pad `slot` is called on a controller with a
/// stick: D-Pad Up, or D-Pad / LS Up where the left stick plays it too
/// (`left`, a bit each as STICKS). None for any other button.
pub fn dpad_name(slot: u16, left: u8) -> Option<&'static str> {
    const ALONE: [&str; 4] = ["D-Pad Up", "D-Pad Down", "D-Pad Left", "D-Pad Right"];
    const BOTH: [&str; 4] = ["D-Pad / LS Up", "D-Pad / LS Down", "D-Pad / LS Left", "D-Pad / LS Right"];
    let way = [bit::UP, bit::DOWN, bit::LEFT, bit::RIGHT].iter().position(|&up| up == slot)?;
    Some(if left & 1 << way != 0 { BOTH[way] } else { ALONE[way] })
}

/// The name a console's button is shown by. Its own, but for the N64's
/// directions: that pad has a stick beside its D-pad, and the row D-Pad says
/// which of the two they are.
pub fn row_name(system: &str, index: usize, own_dpad: bool) -> &'static str {
    const STICK: [&str; 4] = ["Stick Up", "Stick Down", "Stick Left", "Stick Right"];
    const CROSS: [&str; 4] = ["D-Pad Up", "D-Pad Down", "D-Pad Left", "D-Pad Right"];
    match index {
        0..=3 if system == "n64" => if own_dpad { CROSS[index] } else { STICK[index] },
        _ => console_buttons(system)[index].name,
    }
}

/// The name of what plays a console button. The N64's Z is on L2, whose
/// key slot. gives the game as its C (runtime n64_trigger).
pub fn source_name(system: &str, source: Source) -> &'static str {
    match source {
        Source::Button(bit::C) if system == "n64" => "L2",
        Source::Button(slot) => slot_button_name(slot),
        Source::Stick(way) => STICKS.get(way as usize).copied().unwrap_or("None"),
    }
}

/// A button of the console. `core` is the joypad bit the core reads it
/// from; slot.'s button with that same bit plays it by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsoleButton {
    pub name: &'static str,
    pub core: u16,
    /// The slot. button playing it by default: its core bit, unless that
    /// is a key slot. keeps (L2 and R2 are Rewind and Fast Forward).
    pub slot: u16,
}

const fn cb(name: &'static str, core: u16) -> ConsoleButton { ConsoleButton { name, core, slot: core } }
const fn cb_on(name: &'static str, core: u16, slot: u16) -> ConsoleButton { ConsoleButton { name, core, slot } }
const DPAD: [ConsoleButton; 4] =
    [cb("Up", bit::UP), cb("Down", bit::DOWN), cb("Left", bit::LEFT), cb("Right", bit::RIGHT)];
const GBA: [ConsoleButton; 10] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::A), cb("B", bit::B), cb("L", bit::L), cb("R", bit::R),
    cb("SELECT", bit::SELECT), cb("START", bit::START)];
const TWO_BUTTONS: [ConsoleButton; 8] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::A), cb("B", bit::B), cb("SELECT", bit::SELECT), cb("START", bit::START)];
const SNES: [ConsoleButton; 12] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::A), cb("B", bit::B), cb("X", bit::X), cb("Y", bit::Y),
    cb("L", bit::L), cb("R", bit::R), cb("SELECT", bit::SELECT), cb("START", bit::START)];
/// Genesis Plus GX and PicoDrive read the Mega Drive pad as RetroArch does:
/// A from Y, B from B, C from A, X from L, Y from X, Z from R, Mode from SELECT.
const MD: [ConsoleButton; 12] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::Y), cb("B", bit::B), cb("C", bit::A),
    cb("X", bit::L), cb("Y", bit::X), cb("Z", bit::R),
    cb("Mode", bit::SELECT), cb("START", bit::START)];

/// Genesis Plus GX and Gearsystem read the Master System pad as RetroArch
/// does: Button 1 from B, Button 2 from A, Pause from START.
const SMS: [ConsoleButton; 7] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("1", bit::B), cb("2", bit::A), cb("Pause", bit::START)];
/// The Game Gear's: Button 1 from B, Button 2 from A, START.
const GG: [ConsoleButton; 7] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("1", bit::B), cb("2", bit::A), cb("START", bit::START)];
/// NeoPop and RACE read the Neo Geo Pocket as RetroArch does: A from B,
/// B from A, Option from START.
const NGP: [ConsoleButton; 7] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::B), cb("B", bit::A), cb("Option", bit::START)];
/// Beetle Cygne's WonderSwan held sideways: the X pad from the D-pad, the
/// Y pad from R2, R1, L2 and L1 (core bits Z, R, C, L). slot. keeps L2 and
/// R2, so Y1 and Y3 come from X and Y; Y2 and Y4 stay on R1 and L1.
const WS: [ConsoleButton; 11] = [
    cb("X1 (Up)", bit::UP), cb("X2 (Right)", bit::RIGHT),
    cb("X3 (Down)", bit::DOWN), cb("X4 (Left)", bit::LEFT),
    cb_on("Y1", bit::Z, bit::X), cb("Y2", bit::R), cb_on("Y3", bit::C, bit::Y), cb("Y4", bit::L),
    cb("A", bit::A), cb("B", bit::B), cb("START", bit::START)];
/// A game held upright: Beetle Cygne's Auto mapping turns the buttons with
/// the picture (the Y pad from the D-pad, the X pad from the four face
/// buttons, A and B from L1 and R1), as in RetroArch.
const WS_UPRIGHT: [ConsoleButton; 11] = [
    cb("Y1", bit::LEFT), cb("Y2", bit::UP), cb("Y3", bit::RIGHT), cb("Y4", bit::DOWN),
    cb("X1", bit::Y), cb("X2", bit::X), cb("X3", bit::A), cb("X4", bit::B),
    cb("A", bit::L), cb("B", bit::R), cb("START", bit::START)];

/// Handy and Beetle Lynx read the Lynx as RetroArch does: A, B, Option 1
/// from L1, Option 2 from R1, Pause from START. Both cores turn the buttons
/// with an upright game themselves; SELECT (Beetle Lynx's manual turn) is
/// left out.
const LYNX: [ConsoleButton; 9] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::A), cb("B", bit::B), cb("Option 1", bit::L), cb("Option 2", bit::R),
    cb("Pause", bit::START)];
/// PokeMini reads the Pokemon mini as RetroArch does: A, B, C from R1,
/// Shake from L1, Power from SELECT. Power has no slot. button until the
/// player gives it one: it wakes a console a state left asleep.
const POKEMINI: [ConsoleButton; 9] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::A), cb("B", bit::B), cb("C", bit::R), cb("Shake", bit::L),
    cb_on("Power", bit::SELECT, 0)];
/// fake-08 reads PICO-8's O from B, X from A and Pause from START.
const PICO8: [ConsoleButton; 7] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("O", bit::B), cb("X", bit::A), cb("Pause", bit::START)];

/// FinalBurn Neo and Geolith read the Neo Geo pad as RetroArch does: A
/// from B, B from A, C from Y, D from X, Coin from SELECT.
const NEOGEO: [ConsoleButton; 10] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::B), cb("B", bit::A), cb("C", bit::Y), cb("D", bit::X),
    cb("Coin", bit::SELECT), cb("START", bit::START)];
/// FinalBurn Neo reads an arcade panel as RetroArch's classic pad does:
/// buttons 1 to 4 from B, A, Y and X, 5 and 6 from R1 and L1, the coin from
/// SELECT, a racing game's pedals from R2 and L2. A Street Fighter's punches
/// are its top row (Y, X, L1), its kicks the bottom one (B, A, R1).
const ARCADE: [ConsoleButton; 14] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("1", bit::B), cb("2", bit::A), cb("3", bit::Y), cb("4", bit::X),
    cb("5", bit::R), cb("6", bit::L),
    cb_on("Gas", bit::Z, bit::R2), cb_on("Brake", bit::C, bit::L2),
    cb("Coin", bit::SELECT), cb("START", bit::START)];

/// How an arcade game's buttons sit, for a six-button handheld.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    /// Punches over kicks, already on the core's top and bottom rows.
    #[default]
    Fighter,
    /// Four buttons or fewer, in a row.
    Row,
    /// Five or six: 1, 2, 3 over 4, 5, 6.
    Six,
}
/// Beetle PCE Fast and Beetle PCE read the PC Engine pad as RetroArch
/// does: I from A, II from B, Run from START.
const PCE: [ConsoleButton; 8] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("I", bit::A), cb("II", bit::B), cb("SELECT", bit::SELECT), cb("Run", bit::START)];
/// The 6-button Avenue Pad 6 (Settings > Systems > PC Engine > Pad), as
/// RetroArch reads it: III from Y, IV from X, V from L1, VI from R1.
const PCE6: [ConsoleButton; 12] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("I", bit::A), cb("II", bit::B), cb("III", bit::Y), cb("IV", bit::X),
    cb("V", bit::L), cb("VI", bit::R), cb("SELECT", bit::SELECT), cb("Run", bit::START)];
/// The PC Engine's controls with the 6-button pad.
pub const PCE6_SYSTEM: &str = "pce6";
/// Mupen64Plus-Next reads the N64 pad as RetroArch does: A from B, B from
/// Y, Z from L2 (slot.'s C: L2 plays it, game/n64.rs), L and R from L1
/// and R1. The D-pad moves the stick, or is the N64's own (game/n64.rs
/// Dpad); R2 held makes A, Y, B and X the C buttons. The core reads those
/// from the right stick, so they have no bit: Resolved::c has them.
const N64: [ConsoleButton; 14] = [DPAD[0], DPAD[1], DPAD[2], DPAD[3],
    cb("A", bit::B), cb("B", bit::Y), cb("Z", bit::C),
    cb("L", bit::L), cb("R", bit::R), cb("START", bit::START),
    cb("C Up", 0), cb("C Down", 0), cb("C Left", 0), cb("C Right", 0)];

/// Which C button (up, down, left, right) a button of the N64's is.
pub fn n64_c(system: &str, index: usize) -> Option<usize> {
    if system == "n64" { index.checked_sub(10).filter(|&c| c < 4) } else { None }
}

/// What plays a C button on a controller without a right stick.
pub fn n64_c_held(c: usize) -> &'static str { ["R2 + X", "R2 + B", "R2 + Y", "R2 + A"][c.min(3)] }

/// A six-button pad's own button for a console button, where it differs
/// from the four-button default: the pad's top row is X, Y, Z, its bottom
/// one A, B, C.
pub fn six_button_slot(system: &str, name: &str, panel: Panel) -> Option<u16> {
    if system == "arcade" {
        // The core reads 1 to 6 from B, A, Y, X, R1 and L1 (see ARCADE).
        let slots = match panel {
            Panel::Fighter => [bit::A, bit::B, bit::X, bit::Y, bit::C, bit::Z],
            Panel::Row => [bit::A, bit::B, bit::C, bit::X, bit::Y, bit::Z],
            Panel::Six => [bit::X, bit::Y, bit::Z, bit::A, bit::B, bit::C],
        };
        let button = name.parse::<usize>().ok()?;
        return slots.get(button.checked_sub(1)?).copied();
    }
    match (system, name) {
        // The Neo Geo's A, B and C in a row, D above A.
        ("neogeo", "A") | ("ngp", "A") => Some(bit::A),
        ("neogeo", "B") | ("ngp", "B") => Some(bit::B),
        ("neogeo", "C") => Some(bit::C),
        ("neogeo", "D") => Some(bit::X),
        // The PC Engine's II is left of its I. The Avenue Pad 6 has IV, V
        // and VI over III, II and I.
        ("pce", "II") => Some(bit::A),
        ("pce", "I") => Some(bit::B),
        ("pce6", "III") => Some(bit::A),
        ("pce6", "II") => Some(bit::B),
        ("pce6", "I") => Some(bit::C),
        ("pce6", "IV") => Some(bit::X),
        ("pce6", "V") => Some(bit::Y),
        ("pce6", "VI") => Some(bit::Z),
        ("md" | "32x", "A") => Some(bit::A),
        ("md" | "32x", "B") => Some(bit::B),
        ("md" | "32x", "C") => Some(bit::C),
        ("md" | "32x", "X") => Some(bit::X),
        ("md" | "32x", "Y") => Some(bit::Y),
        ("md" | "32x", "Z") => Some(bit::Z),
        ("sms" | "gg", "1") => Some(bit::A),
        ("sms" | "gg", "2") => Some(bit::B),
        _ => None,
    }
}

/// A system whose own buttons are on a six-button handheld's C or Z: its
/// Controls have no C / Z row there.
pub fn six_buttons_play_cz(system: &str) -> bool {
    console_buttons(system).iter().any(|button|
        six_button_slot(system, button.name, Panel::default()).is_some_and(|slot| slot & (bit::C | bit::Z) != 0))
}

/// Systems, by the names slot. files their controls under.
#[cfg(test)]
pub const SYSTEMS: [&str; 20] = ["gba", "gbc", "gb", "nes", "snes", "md", "sms", "gg", "ngp", "ws", "wsv",
    "lynx", "pokemini", "pico8", "neogeo", "pce", "pce6", "32x", "n64", "arcade"];

/// Controls of a WonderSwan game made to be held upright.
pub const WS_UPRIGHT_SYSTEM: &str = "wsv";

pub fn console_buttons(system: &str) -> &'static [ConsoleButton] {
    match system {
        "gba" => &GBA,
        "snes" => &SNES,
        // The 32X plays with the Mega Drive's pad (3.5.0).
        "md" | "32x" => &MD,
        "sms" => &SMS,
        "gg" => &GG,
        "ngp" => &NGP,
        "ws" => &WS,
        "wsv" => &WS_UPRIGHT,
        "lynx" => &LYNX,
        "pokemini" => &POKEMINI,
        "pico8" => &PICO8,
        "neogeo" => &NEOGEO,
        "arcade" => &ARCADE,
        "pce" => &PCE,
        "pce6" => &PCE6,
        "n64" => &N64,
        _ => &TWO_BUTTONS,
    }
}

/// A role's label in the console's own button names: PICO-8's A and B
/// are its X and O (fake-08 reads O from B, X from A).
pub fn role_label(system: &str, label: &'static str) -> &'static str {
    if system != "pico8" { return label; }
    match label {
        "Turbo A / B" => "Turbo X / O",
        "B / A" => "O / X",
        "A / B" => "X / O",
        other => other,
    }
}

/// Only NES, SNES, Mega Drive, 32X, Master System, Neo Geo, PC Engine,
/// N64 and the arcade take a second player.
pub fn takes_port2(system: &str) -> bool {
    matches!(system, "nes" | "snes" | "md" | "32x" | "sms" | "neogeo" | "pce" | "pce6" | "n64" | "arcade")
}

/// What X and Y do on a console without them (Game Boys, NES).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum XyRole {
    /// Original slot.: X is turbo A, Y turbo B.
    TurboAB,
    /// Y is a second A, X a second B.
    BA,
    Off,
    /// GBA only: Y is L, X is R (Siham 2026-11-16).
    LR,
}

impl XyRole {
    pub const ALL: [XyRole; 3] = [XyRole::TurboAB, XyRole::BA, XyRole::Off];
    pub fn label(self) -> &'static str {
        match self {
            XyRole::TurboAB => "Turbo A / B", XyRole::BA => "B / A", XyRole::Off => "None",
            XyRole::LR => "L / R",
        }
    }
    /// The X / Y row's values on a system: L / R where the console has them.
    pub fn choices(system: &str) -> &'static [XyRole] {
        use XyRole::*;
        if system == "gba" { &[TurboAB, BA, LR, Off] } else { &XyRole::ALL }
    }
}

/// What the handheld's A and X do in an N64 game, whose A and B are on B
/// and Y: nothing until a page chooses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxRole {
    #[default]
    Off,
    /// A is turbo A, X turbo B.
    TurboAB,
    /// A is a second A, X a second B.
    AB,
    /// A is C right, X C up, as they are while R2 is held.
    CButtons,
}

impl AxRole {
    pub const ALL: [AxRole; 4] = [AxRole::Off, AxRole::TurboAB, AxRole::AB, AxRole::CButtons];
    pub fn label(self) -> &'static str {
        match self {
            AxRole::Off => "None", AxRole::TurboAB => "Turbo A / B",
            AxRole::AB => "A / B", AxRole::CButtons => "C Right / Up",
        }
    }
}

/// What L1 and R1 do on a console without them (Game Boy, Color, NES),
/// and C and Z on one without them (every one but the Mega Drive). The
/// first half is L1's (C's), the second R1's (Z's), except Load / Save:
/// C saves and Z loads (see `cz_label`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShoulderRole { ScreenSize, States, TurboAB, AB, Palette, Shader, Off,
    /// C is a second R, Z a second L: a SNES pad's six buttons on the face
    /// (the SNES and the GBA, whose L1 and R1 are the game's).
    LR,
}

impl ShoulderRole {
    pub fn label(self) -> &'static str {
        match self {
            ShoulderRole::ScreenSize => "Screen Ratio",
            ShoulderRole::States => "Load / Save",
            ShoulderRole::TurboAB => "Turbo A / B",
            ShoulderRole::AB => "A / B",
            ShoulderRole::Palette => "Palette - / +",
            ShoulderRole::Shader => "Shader - / +",
            ShoulderRole::Off => "None",
            ShoulderRole::LR => "L / R",
        }
    }

    /// The C / Z row's label: C saves and Z loads, so Load / Save reads
    /// Save / Load there. The first half is still C's.
    pub fn cz_label(self) -> &'static str {
        match self {
            ShoulderRole::States => "Save / Load",
            ShoulderRole::LR => "R / L",
            other => other.label(),
        }
    }

    /// slot.'s own shortcuts are Port 1's: the second player only gets buttons.
    pub fn choices(system: &str, port: usize) -> &'static [ShoulderRole] {
        use ShoulderRole::*;
        if matches!(system, "snes" | "gba") {
            return if port > 0 { &[TurboAB, AB, LR, Off] }
                else { &[ScreenSize, States, TurboAB, AB, LR, Shader, Off] };
        }
        if port > 0 { return &[TurboAB, AB, Off]; }
        if system == "gb" { &[ScreenSize, States, TurboAB, AB, Palette, Shader, Off] }
        else { &[ScreenSize, States, TurboAB, AB, Shader, Off] }
    }
}

/// X / Y and L1 / R1 rows: on which systems they are spare.
pub fn spare_xy(system: &str) -> bool {
    matches!(system, "gba" | "gb" | "gbc" | "nes" | "sms" | "gg" | "ngp" | "lynx" | "pokemini" | "pico8" | "pce")
}
pub fn spare_shoulders(system: &str) -> bool {
    matches!(system, "gb" | "gbc" | "nes" | "sms" | "gg" | "ngp" | "neogeo" | "pce" | "pico8")
}
/// C / Z row: every system but the Mega Drive and the 32X, whose pad has
/// them, and the N64, whose Z trigger and C buttons take them.
pub fn spare_cz(system: &str) -> bool { !matches!(system, "md" | "32x" | "n64") }

/// One port's choices at one level. Only what was changed there is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PortLayout {
    /// Console button name -> slot.'s button bit; 0 = none.
    pub binds: BTreeMap<String, u16>,
    /// Console button name -> the stick direction playing it (its code,
    /// STICK_CODE on), before `binds`. Apart from them, and only where one
    /// was chosen: the slot. folder takes this file to handhelds whose
    /// slot. knows no such code (3.4.0), which would lose the whole file.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sticks: BTreeMap<String, i32>,
    pub xy: Option<XyRole>,
    pub shoulders: Option<ShoulderRole>,
    pub cz: Option<ShoulderRole>,
    /// The N64's D-Pad row (3.5.0): the N64's own D-pad, or its stick.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_dpad: Option<bool>,
    /// The N64's A / X row (3.5.0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ax: Option<AxRole>,
}

impl PortLayout {
    /// What this level chose for a console button, if anything.
    fn source(&self, name: &str) -> Option<Source> {
        self.sticks.get(name).and_then(|&code| stick_way(code)).map(Source::Stick)
            .or_else(|| self.binds.get(name).copied().map(Source::Button))
    }

    fn put(&mut self, name: &str, source: Source) {
        self.sticks.remove(name);
        self.binds.remove(name);
        match source {
            Source::Button(slot) => { self.binds.insert(name.to_owned(), slot); }
            Source::Stick(way) => { self.sticks.insert(name.to_owned(), STICK_CODE + i32::from(way)); }
        }
    }

    fn is_empty(&self) -> bool {
        self.binds.is_empty() && self.sticks.is_empty() && self.xy.is_none() && self.shoulders.is_none() && self.cz.is_none()
            && self.own_dpad.is_none() && self.ax.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout { pub ports: [PortLayout; PORTS] }

impl Layout {
    fn is_empty(&self) -> bool { self.ports.iter().all(PortLayout::is_empty) }
}

/// Where a Controls page edits: a whole system, or one game of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope { System(&'static str), Game { system: &'static str, game: String } }

impl Scope {
    pub fn system(&self) -> &'static str {
        match self { Scope::System(s) | Scope::Game { system: s, .. } => s }
    }
}

/// A port's controls as a game plays them: game, then system, then defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// (slot.'s button bit, console button's core bit) for every bound button.
    pub pairs: Vec<(u16, u16)>,
    /// (a stick's direction, console button's core bit) for every button a
    /// stick plays.
    pub sticks: Vec<(u8, u16)>,
    /// The N64's C buttons up, down, left and right where Controls chose
    /// what plays them: elsewhere the right stick, or R2 held.
    pub c: [Option<Source>; 4],
    /// None where X and Y are console buttons, or play one.
    pub xy: Option<XyRole>,
    /// None where L1 and R1 are console buttons, or play one.
    pub shoulders: Option<ShoulderRole>,
    /// None where C and Z are console buttons, or play one.
    pub cz: Option<ShoulderRole>,
    /// The N64's: the D-pad plays its own D-pad, or its stick. None until a
    /// page chooses: its own beside a stick, the stick where there is none.
    pub own_dpad: Option<bool>,
    /// The N64's: what A and X do where they play none of its buttons.
    pub ax: AxRole,
}

impl Resolved {
    /// The joypad the core reads from slot.'s buttons held on `frame`.
    pub fn apply(&self, slot: u16, frame: u32) -> u16 {
        let mut out = 0;
        for &(from, to) in &self.pairs {
            if slot & from != 0 { out |= to; }
        }
        // GBA's X / Y as L / R: Y is L, X is R.
        if self.xy == Some(XyRole::LR) {
            if slot & bit::Y != 0 { out |= bit::L; }
            if slot & bit::X != 0 { out |= bit::R; }
        }
        if self.cz == Some(ShoulderRole::LR) {
            if slot & bit::C != 0 { out |= bit::R; }
            if slot & bit::Z != 0 { out |= bit::L; }
        }
        // Original slot. turbo: on for three frames, off for three.
        let turbo_on = (frame / 3) % 2 == 0;
        // The N64's A and B are the core's B and Y.
        if self.ax == AxRole::AB || (self.ax == AxRole::TurboAB && turbo_on) {
            if slot & bit::A != 0 { out |= bit::B; }
            if slot & bit::X != 0 { out |= bit::Y; }
        }
        let mut second = |held: u16, a: u16, b: u16, turbo: bool| {
            if turbo && !turbo_on { return; }
            if slot & held & a != 0 { out |= bit::A; }
            if slot & held & b != 0 { out |= bit::B; }
        };
        match self.xy {
            Some(XyRole::TurboAB) => second(bit::X | bit::Y, bit::X, bit::Y, true),
            Some(XyRole::BA) => second(bit::X | bit::Y, bit::Y, bit::X, false),
            _ => {}
        }
        match self.shoulders {
            Some(ShoulderRole::TurboAB) => second(bit::L | bit::R, bit::L, bit::R, true),
            Some(ShoulderRole::AB) => second(bit::L | bit::R, bit::L, bit::R, false),
            _ => {}
        }
        match self.cz {
            Some(ShoulderRole::TurboAB) => second(bit::C | bit::Z, bit::C, bit::Z, true),
            Some(ShoulderRole::AB) => second(bit::C | bit::Z, bit::C, bit::Z, false),
            _ => {}
        }
        out
    }

    /// The core's buttons the sticks' directions `ways` (a bit each) press.
    pub fn apply_sticks(&self, ways: u8) -> u16 {
        self.sticks.iter().filter(|(way, _)| ways & 1 << way != 0).fold(0, |out, (_, core)| out | core)
    }

    /// The directions of the sticks that play a button here: the D-pad, the
    /// N64's stick and its C buttons no longer have them.
    pub fn stick_ways(&self) -> u8 {
        let c = self.c.iter().filter_map(|source| match source { Some(Source::Stick(way)) => Some(*way), _ => None });
        self.sticks.iter().map(|(way, _)| *way).chain(c).fold(0, |ways, way| ways | 1 << way)
    }

    /// The N64's C buttons Controls gave a button or a stick's direction,
    /// a bit each (up, down, left, right).
    pub fn c_chosen(&self) -> u8 {
        self.c.iter().enumerate().fold(0, |c, (i, source)| c | u8::from(source.is_some()) << i)
    }

    /// Those held now.
    pub fn c_held(&self, slot: u16, ways: u8) -> u8 {
        self.c.iter().enumerate().fold(0, |held, (i, source)| held | u8::from(match source {
            Some(Source::Button(button)) => slot & button != 0,
            Some(Source::Stick(way)) => ways & 1 << way != 0,
            None => false,
        }) << i)
    }

    /// One of the console's buttons is on slot.'s `button`.
    pub fn plays(&self, button: u16) -> bool {
        self.pairs.iter().any(|&(slot, _)| slot & button != 0)
            || self.c.iter().any(|source| matches!(source, Some(Source::Button(slot)) if slot & button != 0))
    }

    /// The N64's C buttons A and X press by themselves: (C right, C up).
    pub fn c_right_up(&self, slot: u16) -> (bool, bool) {
        let plays = self.ax == AxRole::CButtons;
        (plays && slot & bit::A != 0, plays && slot & bit::X != 0)
    }
}

impl Controls {
    fn layout(&self, scope: &Scope) -> Option<&Layout> {
        match scope {
            Scope::System(system) => self.systems.get(*system),
            Scope::Game { game, .. } => self.games.get(game),
        }
    }

    fn layout_mut(&mut self, scope: &Scope) -> &mut Layout {
        match scope {
            Scope::System(system) => self.systems.entry((*system).to_owned()).or_default(),
            Scope::Game { game, .. } => self.games.entry(game.clone()).or_default(),
        }
    }

    fn tidy(&mut self) {
        self.systems.retain(|_, layout| !layout.is_empty());
        self.games.retain(|_, layout| !layout.is_empty());
    }

    /// The levels under `scope`, most precise first: a game's page shows
    /// what the system gives it.
    fn levels(&self, scope: &Scope, port: usize) -> Vec<&PortLayout> {
        let mut levels = Vec::new();
        if let Scope::Game { game, .. } = scope {
            if let Some(layout) = self.games.get(game) { levels.push(&layout.ports[port]); }
        }
        if let Some(layout) = self.systems.get(scope.system()) { levels.push(&layout.ports[port]); }
        levels
    }

    /// source, where a slot. button plays it (0: none does).
    #[cfg(test)]
    pub fn bind(&self, scope: &Scope, port: usize, index: usize) -> (u16, bool) {
        match self.source(scope, port, index) {
            (Source::Button(slot), own) => (slot, own),
            (Source::Stick(_), own) => (0, own),
        }
    }

    /// What plays console button `index`, and whether this very level chose
    /// it. The right stick plays the N64's C buttons until a page says so.
    pub fn source(&self, scope: &Scope, port: usize, index: usize) -> (Source, bool) {
        let button = console_buttons(scope.system())[index];
        let own = self.layout(scope).and_then(|l| l.ports[port].source(button.name));
        if let Some(source) = own { return (source, true); }
        let below = self.levels(scope, port).into_iter().find_map(|level| level.source(button.name));
        (below.unwrap_or_else(|| match n64_c(scope.system(), index) {
            Some(c) => Source::Stick(RIGHT_STICK + c as u8),
            None => Source::Button(self.default_slot(scope.system(), port, button)),
        }), false)
    }

    /// A port played with the handheld's own six-button controls.
    pub fn six_button_port(&self, port: usize) -> bool {
        self.builtin_six && self.ports.get(port).is_some_and(|fp| fp == BUILTIN)
    }

    /// The slot. button a console button has before the player maps it:
    /// with the handheld's own six-button controls, the Mega Drive's six
    /// face buttons are the ones of the same name, and the Master System's
    /// and Game Gear's 1 and 2 are A and B, the first two of the bottom row
    /// (Reddit, Siham 2026-12-11); the arcade's follow the game's panel.
    /// Four-button controls keep RetroArch's.
    fn default_slot(&self, system: &str, port: usize, button: ConsoleButton) -> u16 {
        if !self.six_button_port(port) { return button.slot; }
        six_button_slot(system, button.name, self.panel).unwrap_or(button.slot)
    }

    /// Console button `index` <- one of slot.'s buttons or a stick's
    /// direction. A console button it already plays takes this one's old
    /// one: nothing plays two console buttons.
    pub fn map_console(&mut self, scope: &Scope, port: usize, index: usize, source: impl Into<Source>) {
        let source = source.into();
        let buttons = console_buttons(scope.system());
        let (mut old, _) = self.source(scope, port, index);
        // The N64's C buttons are on the right stick, or on R2 held where
        // there is none: a button taking their place gives no stick back.
        let chosen = self.levels(scope, port).iter().any(|level| level.source(buttons[index].name).is_some());
        if matches!((old, source), (Source::Stick(_), Source::Button(_))) && !chosen { old = Source::Button(0); }
        let other = (0..buttons.len())
            .find(|&i| i != index && self.source(scope, port, i).0 == source);
        let layout = &mut self.layout_mut(scope).ports[port];
        if let Some(other) = other { layout.put(buttons[other].name, old); }
        layout.put(buttons[index].name, source);
        self.tidy();
    }

    pub fn clear_console(&mut self, scope: &Scope, port: usize, index: usize) {
        let name = console_buttons(scope.system())[index].name;
        self.layout_mut(scope).ports[port].put(name, Source::Button(0));
        self.tidy();
    }

    /// X / Y and L1 / R1 at this level: (role, chosen here). `default_xy`
    /// is the old X/Y Buttons setting, which still decides until changed.
    pub fn xy(&self, scope: &Scope, port: usize, default_xy: XyRole) -> (XyRole, bool) {
        if let Some(role) = self.layout(scope).and_then(|l| l.ports[port].xy) { return (role, true); }
        let below = self.levels(scope, port).into_iter().find_map(|level| level.xy);
        (below.unwrap_or(default_xy), false)
    }

    pub fn shoulders(&self, scope: &Scope, port: usize) -> (ShoulderRole, bool) {
        if let Some(role) = self.layout(scope).and_then(|l| l.ports[port].shoulders) { return (role, true); }
        let below = self.levels(scope, port).into_iter().find_map(|level| level.shoulders);
        let default = if port == 0 { ShoulderRole::ScreenSize } else { ShoulderRole::Off };
        let role = below.unwrap_or(default);
        // A role the port can't have (Palette on Port 2): back to the default.
        let fits = ShoulderRole::choices(scope.system(), port).contains(&role);
        (if fits { role } else { default }, false)
    }

    /// The N64's D-Pad: (its own D-pad, chosen here). None until a page
    /// chooses (Resolved::own_dpad).
    pub fn own_dpad(&self, scope: &Scope, port: usize) -> (Option<bool>, bool) {
        if let Some(own) = self.layout(scope).and_then(|l| l.ports[port].own_dpad) { return (Some(own), true); }
        (self.levels(scope, port).into_iter().find_map(|level| level.own_dpad), false)
    }

    /// C / Z: L1 / R1's choices, but None until a page chooses; on a
    /// six-button handheld a SNES game's R and L, beside L1 and R1.
    pub fn cz(&self, scope: &Scope, port: usize) -> (ShoulderRole, bool) {
        if let Some(role) = self.layout(scope).and_then(|l| l.ports[port].cz) { return (role, true); }
        let below = self.levels(scope, port).into_iter().find_map(|level| level.cz);
        let default = if scope.system() == "snes" && self.six_button_port(port) { ShoulderRole::LR }
            else { ShoulderRole::Off };
        let role = below.unwrap_or(default);
        let fits = ShoulderRole::choices(scope.system(), port).contains(&role);
        (if fits { role } else { default }, false)
    }

    pub fn cycle_cz(&mut self, scope: &Scope, port: usize, right: bool) {
        let (now, _) = self.cz(scope, port);
        let all = ShoulderRole::choices(scope.system(), port);
        let at = all.iter().position(|r| *r == now).unwrap_or(0);
        let next = all[if right { (at + 1) % all.len() } else { (at + all.len() - 1) % all.len() }];
        self.layout_mut(scope).ports[port].cz = Some(next);
        self.tidy();
    }

    pub fn cycle_xy(&mut self, scope: &Scope, port: usize, right: bool, default_xy: XyRole) {
        let (now, _) = self.xy(scope, port, default_xy);
        let all = XyRole::choices(scope.system());
        let at = all.iter().position(|r| *r == now).unwrap_or(0);
        let next = all[if right { (at + 1) % all.len() } else { (at + all.len() - 1) % all.len() }];
        self.layout_mut(scope).ports[port].xy = Some(next);
        self.tidy();
    }

    pub fn cycle_shoulders(&mut self, scope: &Scope, port: usize, right: bool) {
        let (now, _) = self.shoulders(scope, port);
        let all = ShoulderRole::choices(scope.system(), port);
        let at = all.iter().position(|r| *r == now).unwrap_or(0);
        let next = all[if right { (at + 1) % all.len() } else { (at + all.len() - 1) % all.len() }];
        self.layout_mut(scope).ports[port].shoulders = Some(next);
        self.tidy();
    }

    /// `stick`: the port's controller has one.
    pub fn toggle_dpad(&mut self, scope: &Scope, port: usize, stick: bool) {
        let now = self.own_dpad(scope, port).0.unwrap_or(stick);
        self.layout_mut(scope).ports[port].own_dpad = Some(!now);
        self.tidy();
    }

    /// The N64's A / X at this level: (role, chosen here).
    pub fn ax(&self, scope: &Scope, port: usize) -> (AxRole, bool) {
        if let Some(role) = self.layout(scope).and_then(|l| l.ports[port].ax) { return (role, true); }
        let below = self.levels(scope, port).into_iter().find_map(|level| level.ax);
        (below.unwrap_or_default(), false)
    }

    pub fn cycle_ax(&mut self, scope: &Scope, port: usize, right: bool) {
        let (now, _) = self.ax(scope, port);
        let all = AxRole::ALL;
        let at = all.iter().position(|r| *r == now).unwrap_or(0);
        let next = all[if right { (at + 1) % all.len() } else { (at + all.len() - 1) % all.len() }];
        self.layout_mut(scope).ports[port].ax = Some(next);
        self.tidy();
    }

    /// A port of this level back to what the level below gives it.
    pub fn reset_layout(&mut self, scope: &Scope, port: usize) {
        self.layout_mut(scope).ports[port] = PortLayout::default();
        self.tidy();
    }

    /// Every level of a game removed (in-game Controls > Reset to Default).
    pub fn reset_game(&mut self, game: &str) { self.games.remove(game); }

    /// Moves a game's Controls from its old name (its Android address, slot.
    /// 2.4) to its portable one. True when something moved.
    pub fn carry_game(&mut self, old: &str, new: &str) -> bool {
        if old == new || self.games.contains_key(new) { return false; }
        match self.games.remove(old) {
            Some(layout) => { self.games.insert(new.to_owned(), layout); true }
            None => false,
        }
    }

    /// What a port plays in a game of `system` (`game`: its key, if any).
    pub fn resolve(&self, system: &'static str, game: Option<&str>, port: usize,
                   default_xy: XyRole) -> Resolved {
        let scope = match game {
            Some(game) => Scope::Game { system, game: game.to_owned() },
            None => Scope::System(system),
        };
        let buttons = console_buttons(system);
        let (mut pairs, mut sticks, mut c) = (Vec::new(), Vec::new(), [None; 4]);
        for (i, button) in buttons.iter().enumerate() {
            match (self.source(&scope, port, i).0, n64_c(system, i)) {
                // Its own direction is no choice: the right stick plays it
                // as far as it is pushed, and so does R2 held.
                (source, Some(at)) => c[at] = Some(source).filter(|s| *s != Source::Stick(RIGHT_STICK + at as u8)),
                (Source::Button(0), None) => {}
                (Source::Button(slot), None) => pairs.push((slot, button.core)),
                (Source::Stick(way), None) => sticks.push((way, button.core)),
            }
        }
        let used = |b: u16| pairs.iter().any(|&(slot, _)| slot & b != 0)
            || c.iter().any(|source| matches!(source, Some(Source::Button(slot)) if slot & b != 0));
        let xy = (spare_xy(system) && !used(bit::X | bit::Y))
            .then(|| self.xy(&scope, port, default_xy).0);
        let shoulders = (spare_shoulders(system) && !used(bit::L | bit::R))
            .then(|| self.shoulders(&scope, port).0);
        let cz = (spare_cz(system) && !used(bit::C | bit::Z))
            .then(|| self.cz(&scope, port).0)
            .filter(|role| *role != ShoulderRole::Off);
        let own_dpad = if system == "n64" { self.own_dpad(&scope, port).0 } else { None };
        let ax = if system == "n64" && !used(bit::A | bit::X) { self.ax(&scope, port).0 }
            else { AxRole::Off };
        Resolved { pairs, sticks, c, xy, shoulders, cz, own_dpad, ax }
    }
}

/// A row of a system's (or a game's) Port page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutRow {
    Button(usize), Xy, Cz, Shoulders,
    /// The handheld's A and X, spare in an N64 game.
    Ax,
    Dpad,
    /// An N64 game's Touch Control: a finger on the picture plays Port 1's
    /// stick or D-pad.
    Touch,
    Reset,
}

/// `six_buttons`: a controller with C and Z is connected.
pub fn layout_rows(system: &str, six_buttons: bool) -> Vec<LayoutRow> {
    let mut rows: Vec<LayoutRow> = (0..console_buttons(system).len()).map(LayoutRow::Button).collect();
    if spare_xy(system) { rows.push(LayoutRow::Xy); }
    if six_buttons && spare_cz(system) { rows.push(LayoutRow::Cz); }
    if spare_shoulders(system) { rows.push(LayoutRow::Shoulders); }
    if system == "n64" { rows.extend([LayoutRow::Dpad, LayoutRow::Ax]); }
    rows.push(LayoutRow::Reset);
    rows
}

// ---------------------------------------------------------------------------
// Settings > Controls > Hotkeys: slot.'s shortcuts, Port 1's only. A hotkey
// is the Hotkey Button + a key, or a key alone. Global, never per game.

/// What a hotkey does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Action {
    GameMenu, Screen, SaveEject, Multiplayer, SaveState, LoadState, FastForward, Rewind,
    ShaderPrev, ShaderNext, Color, PalettePrev, PaletteNext,
    Bigger, Smaller, RunAheadDown, RunAheadUp, SunDown, SunUp,
    /// The screen as shown, into Pictures/Screenshots (Siham 2026-11-09).
    Screenshot,
    /// slot.'s own volume, 5 % down / up (#157). None until given one.
    VolumeDown, VolumeUp,
}

impl Action {
    pub const ALL: [Action; 22] = [
        Action::GameMenu, Action::Screen, Action::SaveEject, Action::Multiplayer, Action::SaveState,
        Action::LoadState, Action::Screenshot, Action::VolumeDown, Action::VolumeUp, Action::FastForward, Action::Rewind, Action::ShaderPrev,
        Action::ShaderNext, Action::Color, Action::PalettePrev, Action::PaletteNext,
        Action::Bigger, Action::Smaller, Action::RunAheadDown, Action::RunAheadUp,
        Action::SunDown, Action::SunUp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::GameMenu => "Game Menu", Action::Screen => "Screen",
            Action::SaveEject => "Save and Eject",
            Action::Multiplayer => "Multiplayer", Action::SaveState => "Save State",
            Action::LoadState => "Load State", Action::FastForward => "Fast Forward",
            Action::Rewind => "Rewind", Action::ShaderPrev => "Previous Shader",
            Action::ShaderNext => "Next Shader", Action::Color => "Color Correction",
            Action::PalettePrev => "Previous Palette", Action::PaletteNext => "Next Palette",
            Action::Bigger => "Bigger Screen", Action::Smaller => "Smaller Screen",
            Action::RunAheadDown => "Run-Ahead -", Action::RunAheadUp => "Run-Ahead +",
            Action::SunDown => "Less Sun", Action::SunUp => "More Sun",
            Action::Screenshot => "Screenshot",
            Action::VolumeDown => "Volume -", Action::VolumeUp => "Volume +",
        }
    }

    /// slot.'s shortcuts until now, which stay the defaults; the Screen page
    /// took Hotkey + Y from Color Correction, which that page shows live
    /// (Siham 2026-11-06), so Color Correction has none until given one.
    pub fn default_combo(self) -> Option<Combo> {
        let with = |key| Combo { modifier: true, key };
        let alone = |key| Combo { modifier: false, key };
        Some(match self {
            Action::Color | Action::Screenshot | Action::VolumeDown | Action::VolumeUp => return None,
            Action::GameMenu => with(99), Action::Screen => with(100),
            Action::SaveEject => with(108),
            Action::Multiplayer => with(MODE), Action::SaveState => with(103),
            Action::LoadState => with(102), Action::FastForward => alone(105),
            Action::Rewind => alone(104), Action::ShaderPrev => with(97),
            Action::ShaderNext => with(96),
            Action::PalettePrev => with(104), Action::PaletteNext => with(105),
            Action::Bigger => with(19), Action::Smaller => with(20),
            Action::RunAheadDown => with(21), Action::RunAheadUp => with(22),
            Action::SunDown => alone(106), Action::SunUp => alone(107),
        })
    }

    /// Held down rather than pressed once: its release matters too.
    pub fn held(self) -> bool { matches!(self, Action::FastForward | Action::Rewind) }

    /// Fast Forward (R2), Rewind (L2) and the sun keep their keys.
    pub fn fixed(self) -> bool {
        matches!(self, Action::FastForward | Action::Rewind | Action::SunDown | Action::SunUp)
    }
}

/// Keys no game uses (L2, R2, L3, R3): the only ones a hotkey may have alone.
pub fn spare_key(key: i32) -> bool { matches!(key, 104..=107) }

/// The Hotkey Button (or none) + one key, as slot. reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combo { pub modifier: bool, pub key: i32 }

/// The buttons Left / Right step through as the Hotkey Button: every one
/// it can be, so none is hidden behind Map (Siham, 3.3.0-rc2). L3 and R3
/// only where the handheld has them; Map (A) still takes C or Z.
pub const HOTKEY_BUTTONS: [i32; 9] = [109, 108, 106, 107, 102, 103, 99, 100, 97];

/// The buttons that can be the Hotkey Button (#158): not the D-pad, A
/// (they go with it, and menus need them), L2 / R2 (Rewind and Fast
/// Forward are theirs alone) or the slot. button. In a game, a tap of the
/// Hotkey Button that makes no hotkey still reaches the game.
pub fn hotkey_button_allowed(key: i32) -> bool {
    matches!(key, 97..=103 | 106..=109)
}

fn yes() -> bool { true }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    /// The Hotkey Button's key code (see hotkey_button()).
    pub button: i32,
    /// Changed hotkeys only; None = no hotkey for that action.
    pub binds: BTreeMap<Action, Option<Combo>>,
    /// The handheld has L3 and R3 (not saved: the runtime tells).
    #[serde(skip, default = "yes")]
    pub sticks: bool,
}

impl Default for Hotkeys {
    fn default() -> Self { Self { button: 109, binds: BTreeMap::new(), sticks: true } }
}

/// A key's name in a hotkey: slot.'s own button names, the D-pad's as the
/// Controls call them on a handheld with sticks.
pub fn hotkey_key_name(key: i32, sticks: bool) -> &'static str {
    match key {
        MODE => "slot.",
        19..=22 if sticks => ["D-Pad Up", "D-Pad Down", "D-Pad Left", "D-Pad Right"][(key - 19) as usize],
        19..=22 => WAYS[(key - 19) as usize],
        _ => BUTTONS.iter().find(|(_, code)| *code == key).map_or("?", |(name, _)| name),
    }
}

impl Hotkeys {
    /// Nothing changed: slot.'s shortcuts run exactly as they always have.
    pub fn is_default(&self) -> bool { self.hotkey_button() == 109 && self.binds.is_empty() }

    /// The Hotkey Button in use: SELECT unless another allowed button was
    /// chosen (L3 and R3 only where the handheld has them).
    pub fn hotkey_button(&self) -> i32 {
        let present = self.sticks || !matches!(self.button, 106 | 107);
        if present && hotkey_button_allowed(self.button) { self.button } else { 109 }
    }

    /// The Hotkey Button <- `key`, pressed while mapping it. False: that
    /// button can't be the Hotkey Button.
    pub fn set_button(&mut self, key: i32) -> bool {
        if !hotkey_button_allowed(key) { return false; }
        self.button = key;
        true
    }

    /// L3 and R3 set the sun alone (unless one is the Hotkey Button).
    fn sun_alone(&self) -> bool {
        self.sticks && !matches!(self.hotkey_button(), 106 | 107)
    }

    /// Every way a fixed action is pressed. The sun is always also the
    /// Hotkey Button + L2 / R2, which only Boktai reads that way.
    fn fixed_combos(&self, action: Action) -> Vec<Combo> {
        let with = |key| Combo { modifier: true, key };
        let alone = |key| Combo { modifier: false, key };
        match action {
            Action::FastForward => vec![alone(105)],
            Action::Rewind => vec![alone(104)],
            Action::SunDown if self.sun_alone() => vec![alone(106), with(104)],
            Action::SunUp if self.sun_alone() => vec![alone(107), with(105)],
            Action::SunDown => vec![with(104)],
            Action::SunUp => vec![with(105)],
            _ => Vec::new(),
        }
    }

    /// The hotkey of an action that can be changed, if it has one now.
    pub fn combo(&self, action: Action) -> Option<Combo> {
        if action.fixed() { return self.fixed_combos(action).first().copied(); }
        let combo = self.binds.get(&action).copied().unwrap_or(self.default_combo(action))?;
        let usable = combo.key != self.hotkey_button()
            && (combo.modifier || (spare_key(combo.key) && self.fixed_alone(combo.key).is_none()));
        usable.then_some(combo)
    }

    /// The fixed action a key alone belongs to (R2, L2, and L3 / R3).
    fn fixed_alone(&self, key: i32) -> Option<Action> {
        [Action::FastForward, Action::Rewind, Action::SunDown, Action::SunUp].into_iter()
            .find(|a| self.fixed_combos(*a).contains(&Combo { modifier: false, key }))
    }

    /// The action a key starts. In Boktai the sun comes first; elsewhere a
    /// hotkey that shares the sun's Hotkey Button + L2 / R2 wins.
    pub fn action_for(&self, modifier_held: bool, key: i32, boktai: bool) -> Option<Action> {
        let pressed = Combo { modifier: modifier_held, key };
        let fixed = |a: &Action| a.fixed() && self.fixed_combos(*a).contains(&pressed);
        let sun = |a: &Action| matches!(a, Action::SunDown | Action::SunUp);
        let all = Action::ALL;
        all.iter().find(|a| boktai && sun(a) && fixed(a))
            .or_else(|| all.iter().find(|a| !sun(a) && fixed(a)))
            .or_else(|| all.iter().find(|a| !a.fixed() && self.combo(**a) == Some(pressed)))
            .or_else(|| all.iter().find(|a| fixed(a)))
            .copied()
    }

    /// The hotkey for a key pressed while mapping. Game buttons always go
    /// with the Hotkey Button; L2, R2, L3 and R3 only if it was held.
    pub fn combo_for_key(&self, modifier_held: bool, key: i32) -> Combo {
        Combo { modifier: modifier_held || !spare_key(key), key }
    }

    /// `action` <- `combo`. Err: a fixed action owns that key alone.
    /// Ok(Some): another action lost it.
    pub fn set(&mut self, action: Action, combo: Combo) -> Result<Option<Action>, Action> {
        if action.fixed() { return Err(action); }
        if !combo.modifier {
            if let Some(owner) = self.fixed_alone(combo.key) { return Err(owner); }
        }
        let other = Action::ALL.into_iter()
            .find(|a| *a != action && !a.fixed() && self.combo(*a) == Some(combo));
        if let Some(other) = other { self.put(other, None); }
        self.put(action, Some(combo));
        Ok(other)
    }

    pub fn clear(&mut self, action: Action) {
        if !action.fixed() { self.put(action, None); }
    }

    /// An action's default with this Hotkey Button (#158): the one whose
    /// key the Hotkey Button took gets SELECT, free now, in its place
    /// (START as the Hotkey Button: Save and Eject is START + SELECT).
    fn default_combo(&self, action: Action) -> Option<Combo> {
        let button = self.hotkey_button();
        action.default_combo().map(|c| match c {
            Combo { modifier: true, key } if button != 109 && key == button =>
                Combo { modifier: true, key: 109 },
            c => c,
        })
    }

    fn put(&mut self, action: Action, combo: Option<Combo>) {
        if combo == self.default_combo(action) { self.binds.remove(&action); }
        else { self.binds.insert(action, combo); }
    }

    pub fn cycle_button(&mut self, right: bool) {
        let all: Vec<i32> = HOTKEY_BUTTONS.into_iter()
            .filter(|b| self.sticks || !matches!(b, 106 | 107)).collect();
        let at = all.iter().position(|b| *b == self.hotkey_button()).unwrap_or(0);
        self.button = all[if right { (at + 1) % all.len() } else { (at + all.len() - 1) % all.len() }];
    }

    pub fn button_name(&self) -> &'static str { hotkey_key_name(self.hotkey_button(), self.sticks) }

    fn combo_text(&self, combo: Combo) -> String {
        let key = hotkey_key_name(combo.key, self.sticks);
        if combo.modifier { format!("{} + {key}", self.button_name()) } else { key.to_owned() }
    }

    /// "SELECT + R1", "R2 (hold)", "L3 or SELECT + L2", "None".
    pub fn label(&self, action: Action) -> String {
        if action.fixed() {
            let combos: Vec<String> = self.fixed_combos(action).into_iter()
                .map(|c| self.combo_text(c)).collect();
            let text = combos.join(" or ");
            return if action.held() { format!("{text} (hold)") } else { text };
        }
        self.combo(action).map_or_else(|| "None".into(), |c| self.combo_text(c))
    }

    /// Fast Forward for a controller without a right stick, whose R2 holds
    /// the N64's C buttons (runtime/controls_ui.rs n64_trigger).
    pub fn n64_fast_forward(&self) -> String {
        format!("{}, N64: {}", self.label(Action::FastForward),
            self.combo_text(Combo { modifier: true, key: 105 }))
    }
}

/// Rows of the Hotkeys page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyRow { Button, Action(Action), Reset }

pub fn hotkey_rows() -> Vec<HotkeyRow> {
    let mut rows = vec![HotkeyRow::Button];
    rows.extend(Action::ALL.map(HotkeyRow::Action));
    rows.push(HotkeyRow::Reset);
    rows
}

#[cfg(not(slot_harness))]
mod file {
    use std::path::Path;
    use super::*;

    impl Controls {
        /// A missing or unreadable file is the defaults: controls must never
        /// keep a player out of slot.
        pub fn load(dir: &Path) -> Self {
            std::fs::read(dir.join(FILE)).ok()
                .and_then(|bytes| serde_json::from_slice::<Controls>(&bytes).ok())
                .map(Controls::sanitized)
                .unwrap_or_default()
        }

        pub fn save(&self, dir: &Path) -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
            slot_store::atomic_write(&dir.join(FILE), &bytes)
        }
    }

    pub fn devices(json: &str) -> Vec<Device> {
        serde_json::from_str(json).unwrap_or_default()
    }
}
#[cfg(not(slot_harness))]
pub use file::devices;

impl Controls {
    /// A hand-edited file can't leave Port 1 empty or one controller on both.
    pub fn sanitized(mut self) -> Self {
        if self.ports[0].is_empty() { self.ports[0] = BUILTIN.to_owned(); }
        if self.ports[1] == self.ports[0] { self.ports[1].clear(); }
        // 2.1.0 let A be cleared, which locked its players out of the menus.
        for pad in self.pads.values_mut() { pad.keep_essentials(); }
        // Every other controller stays known, even with default keys: a
        // known controller never takes Port 2 by itself again.
        if self.pads.get(BUILTIN).is_some_and(Pad::is_default) { self.pads.remove(BUILTIN); }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAD: &str = "8bitdo";

    #[test]
    fn pokemini_power_waits_for_a_button() {
        let mut controls = Controls::default();
        let power = console_buttons("pokemini").iter().position(|b| b.name == "Power").unwrap();
        let scope = Scope::System("pokemini");
        assert_eq!(controls.bind(&scope, 0, power), (0, false), "no slot. button by default");
        let played = controls.resolve("pokemini", None, 0, XyRole::TurboAB);
        assert_eq!(played.apply(bit::SELECT, 0) & bit::SELECT, 0, "SELECT doesn't press Power");
        controls.map_console(&scope, 0, power, bit::SELECT);
        let played = controls.resolve("pokemini", None, 0, XyRole::TurboAB);
        assert_eq!(played.apply(bit::SELECT, 0), bit::SELECT, "now SELECT is Power");
    }

    #[test]
    fn a_new_install_plays_exactly_as_before() {
        let controls = Controls::default();
        assert_eq!(controls.on_port(0), Some(BUILTIN));
        assert_eq!(controls.on_port(1), None);
        for (_, code) in BUTTONS {
            assert_eq!(controls.slot_code(BUILTIN, code, false), Some(code));
        }
        assert_eq!(controls.slot_code(BUILTIN, MODE, false), Some(MODE));
        assert_eq!(controls.slot_code(BUILTIN, 98, false), Some(98), "BUTTON_C is slot.'s C");
        assert_eq!(controls.slot_code(BUILTIN, 101, false), Some(101), "BUTTON_Z is slot.'s Z");
        assert_eq!(controls.slot_code(BUILTIN, 188, false), None, "Button 1 isn't a slot. button");
    }

    #[test]
    fn a_controller_saved_with_c_on_another_button_keeps_it_there() {
        // Before C and Z were slot. buttons, the C key could only be used
        // by mapping it to one: L1 here.
        let mut pad = Pad::default();
        pad.binds.insert("L1".into(), 98);
        let c = BUTTONS.iter().position(|(name, _)| *name == "C").unwrap();
        let z = BUTTONS.iter().position(|(name, _)| *name == "Z").unwrap();
        assert_eq!(pad.bind(8), Some(98));
        assert_eq!(pad.bind(c), None, "C has no key: L1 has it");
        assert_eq!(pad.button_for(98), Some(8));
        assert_eq!(pad.bind(z), Some(101));
        assert!(pad.map(c, 98), "giving it back swaps with L1");
        assert_eq!((pad.bind(c), pad.bind(8)), (Some(98), None));
    }

    #[test]
    fn only_the_six_button_retroid_pocket_classic_has_its_own_c_and_z() {
        let pad = |fp: &str, vp: &str, cz: bool| Device { id: 1, name: "Retroid Pocket Controller".into(),
            own: String::new(), fp: fp.into(), sticks: true, cz, vp: vp.into() };
        // The 4-button one says it has C and Z: not believed (Siham 2026-12-11).
        assert!(!pad(BUILTIN, "2022:3001", true).six_buttons());
        assert!(pad(BUILTIN, "2022:3002", true).six_buttons());
        assert!(pad(BUILTIN, "2022:3002", false).six_buttons());
        // An external pad: Android's word.
        assert!(pad("pad", "2dc8:5006", true).six_buttons());
        assert!(!pad("pad", "2dc8:5006", false).six_buttons());
    }

    #[test]
    fn the_handheld_s_own_six_buttons_play_their_namesakes() {
        let mut controls = Controls::default();
        let index = |system: &str, name: &str| console_buttons(system).iter().position(|b| b.name == name).unwrap();
        let md = Scope::System("md");
        // Four buttons: RetroArch's layout, as before.
        assert_eq!(controls.bind(&md, 0, index("md", "A")), (bit::Y, false));
        controls.builtin_six = true;
        for (name, slot) in [("A", bit::A), ("B", bit::B), ("C", bit::C), ("X", bit::X), ("Y", bit::Y), ("Z", bit::Z)] {
            assert_eq!(controls.bind(&md, 0, index("md", name)), (slot, false), "{name}");
        }
        let resolved = controls.resolve("md", None, 0, XyRole::BA);
        assert_eq!(resolved.apply(bit::A, 0), bit::Y, "A plays the core's A (its Y)");
        assert_eq!(resolved.apply(bit::C, 0), bit::A, "C plays the core's C (its A)");
        assert_eq!(resolved.apply(bit::Z, 0), bit::R, "Z plays the core's Z (its R)");
        for system in ["sms", "gg"] {
            let scope = Scope::System(system);
            assert_eq!(controls.bind(&scope, 0, index(system, "1")), (bit::A, false), "{system} 1");
            assert_eq!(controls.bind(&scope, 0, index(system, "2")), (bit::B, false), "{system} 2");
        }
        // Not on Port 2's controller, nor over what the player mapped.
        assert_eq!(controls.bind(&md, 1, index("md", "A")), (bit::Y, false));
        controls.map_console(&md, 0, index("md", "A"), bit::B);
        assert_eq!(controls.bind(&md, 0, index("md", "A")), (bit::B, true));
        // NES and the rest keep theirs.
        assert_eq!(controls.bind(&Scope::System("nes"), 0, 4), (console_buttons("nes")[4].slot, false));
    }

    /// What the core reads for each of the six face buttons, bottom row
    /// (A, B, C) then top row (X, Y, Z), on a six-button handheld.
    fn six_faces(system: &'static str, panel: Panel) -> [u16; 6] {
        let controls = Controls { builtin_six: true, panel, ..Controls::default() };
        let resolved = controls.resolve(system, None, 0, XyRole::Off);
        [bit::A, bit::B, bit::C, bit::X, bit::Y, bit::Z].map(|face| resolved.apply(face, 0))
    }

    #[test]
    fn a_street_fighter_has_its_punches_over_its_kicks_on_a_six_button_handheld() {
        // FinalBurn Neo: punches on Y, X, L1, kicks on B, A, R1.
        assert_eq!(six_faces("arcade", Panel::Fighter), [bit::B, bit::A, bit::R, bit::Y, bit::X, bit::L]);
        // Three buttons are A, B and C, as on the cabinet.
        assert_eq!(six_faces("arcade", Panel::Row)[..4], [bit::B, bit::A, bit::Y, bit::X]);
        // 1, 2, 3 over 4, 5, 6 (FinalBurn Neo reads 5 from R1, 6 from L1).
        assert_eq!(six_faces("arcade", Panel::Six), [bit::X, bit::R, bit::L, bit::B, bit::A, bit::Y]);
    }

    #[test]
    fn every_console_with_a_row_of_buttons_has_it_on_a_six_button_handheld() {
        let row = |system| six_faces(system, Panel::default());
        // The Neo Geo's A, B, C from the core's B, A, Y; D from its X.
        assert_eq!(row("neogeo")[..4], [bit::B, bit::A, bit::Y, bit::X]);
        assert_eq!(row("ngp")[..2], [bit::B, bit::A], "A left of B");
        assert_eq!(row("pce")[..2], [bit::B, bit::A], "II left of I");
        // The Avenue Pad 6: III, II, I under IV, V, VI.
        assert_eq!(row("pce6"), [bit::Y, bit::B, bit::A, bit::X, bit::L, bit::R]);
        // The SNES's L and R beside its four, L1 and R1 still theirs.
        assert_eq!(row("snes"), [bit::A, bit::B, bit::R, bit::X, bit::Y, bit::L]);
        let snes = Controls { builtin_six: true, ..Controls::default() }.resolve("snes", None, 0, XyRole::Off);
        assert_eq!(snes.apply(bit::L | bit::R, 0), bit::L | bit::R);
        // Four buttons: as before.
        for system in SYSTEMS.into_iter().filter(|s| *s != "n64") {
            let four = Controls::default().resolve(system, None, 0, XyRole::Off);
            assert_eq!(four.apply(bit::C | bit::Z, 0), 0, "{system}");
            for (from, to) in &four.pairs {
                assert!(from == to || matches!(system, "ws" | "arcade"), "{system}");
            }
        }
        assert!(six_buttons_play_cz("arcade") && six_buttons_play_cz("neogeo") && six_buttons_play_cz("pce6"));
        assert!(!six_buttons_play_cz("snes") && !six_buttons_play_cz("nes") && !six_buttons_play_cz("ngp"));
    }

    #[test]
    fn an_arcade_racing_game_has_its_pedals_on_l2_and_r2() {
        let arcade = Controls::default().resolve("arcade", None, 0, XyRole::Off);
        // libretro's L2 and R2.
        assert_eq!(arcade.apply(bit::R2, 0), 1 << 13);
        assert_eq!(arcade.apply(bit::L2, 0), 1 << 12);
        assert_eq!((slot_button_name(bit::L2), slot_button_name(bit::R2)), ("L2", "R2"));
        for system in SYSTEMS.into_iter().filter(|s| *s != "arcade") {
            assert_eq!(Controls::default().resolve(system, None, 0, XyRole::Off).apply(bit::L2 | bit::R2, 0), 0, "{system}");
        }
    }

    #[test]
    fn mega_drive_c_and_z_can_be_the_six_button_pad_s_own() {
        let mut controls = Controls::default();
        let scope = Scope::System("md");
        let index = |name: &str| console_buttons("md").iter().position(|b| b.name == name).unwrap();
        // Defaults unchanged: C is played by A, Z by R1.
        assert_eq!(controls.bind(&scope, 0, index("C")), (bit::A, false));
        assert_eq!(controls.bind(&scope, 0, index("Z")), (bit::R, false));
        controls.map_console(&scope, 0, index("C"), bit::C);
        controls.map_console(&scope, 0, index("Z"), bit::Z);
        controls.map_console(&scope, 0, index("A"), bit::A);
        controls.map_console(&scope, 0, index("X"), bit::X);
        controls.map_console(&scope, 0, index("Y"), bit::Y);
        let resolved = controls.resolve("md", None, 0, XyRole::BA);
        // Each of the pad's six face buttons plays the Mega Drive button of
        // the same name, read by the core as RetroArch does.
        assert_eq!(resolved.apply(bit::A, 0), bit::Y, "A");
        assert_eq!(resolved.apply(bit::B, 0), bit::B, "B");
        assert_eq!(resolved.apply(bit::C, 0), bit::A, "C");
        assert_eq!(resolved.apply(bit::X, 0), bit::L, "X");
        assert_eq!(resolved.apply(bit::Y, 0), bit::X, "Y");
        assert_eq!(resolved.apply(bit::Z, 0), bit::R, "Z");
        assert_eq!(slot_button_name(bit::C), "C");
        assert_eq!(slot_button_name(bit::Z), "Z");
    }

    #[test]
    fn the_pc_engine_six_button_pad_plays_iii_to_vi_on_y_x_l_r() {
        let controls = Controls::default();
        let six = controls.resolve(PCE6_SYSTEM, None, 0, XyRole::TurboAB);
        assert_eq!(six.xy, None, "X and Y are III and IV, not turbo");
        assert_eq!(six.apply(bit::Y | bit::X | bit::L | bit::R, 0), bit::Y | bit::X | bit::L | bit::R);
        assert!(takes_port2(PCE6_SYSTEM));
        // The 2-button pad keeps X / Y as Turbo I / II.
        let two = controls.resolve("pce", None, 0, XyRole::TurboAB);
        assert_eq!(two.xy, Some(XyRole::TurboAB));
        assert_eq!(two.apply(bit::X, 0), bit::A);
    }

    #[test]
    fn c_and_z_play_nothing_unless_controls_map_them() {
        let controls = Controls::default();
        for system in SYSTEMS.into_iter().filter(|s| *s != "n64") {
            let resolved = controls.resolve(system, None, 0, XyRole::BA);
            assert_eq!(resolved.apply(bit::C | bit::Z, 0), 0, "{system}");
        }
        // The N64's Z trigger is slot.'s C (L2 plays it); Z (R2) holds the
        // C buttons before Controls and never reaches the core.
        let n64 = controls.resolve("n64", None, 0, XyRole::BA);
        assert_eq!(n64.apply(bit::C | bit::Z, 0), bit::C);
        assert_eq!(n64.apply(bit::B | bit::Y, 0), bit::B | bit::Y, "N64 A and B");
    }

    #[test]
    fn mapping_a_key_already_used_swaps_the_two_buttons() {
        let mut pad = Pad::default();
        pad.map(4, 97); // A <- the B key
        assert_eq!(pad.bind(4), Some(97));
        assert_eq!(pad.bind(5), Some(96), "B takes A's old key");
        assert_eq!(pad.button_for(96), Some(5));
        pad.map(4, 96);
        pad.map(5, 97);
        assert!(pad.is_default(), "mapping back to the defaults keeps nothing");
    }

    #[test]
    fn a_cleared_button_has_no_key_and_mapping_it_elsewhere_frees_nothing() {
        let mut pad = Pad::default();
        pad.clear(6);
        assert_eq!(pad.bind(6), None);
        assert_eq!(pad.button_for(99), None, "the X key does nothing now");
        pad.map(7, 99); // Y <- the X key: X had no key, so it stays empty
        assert_eq!(pad.bind(7), Some(99));
        assert_eq!(pad.bind(6), None);
    }

    #[test]
    fn a_up_and_down_can_never_be_left_without_a_key() {
        let mut pad = Pad::default();
        for button in ESSENTIAL {
            assert!(!pad.clear(button), "{} can't be cleared", BUTTONS[button].0);
            assert!(pad.bind(button).is_some());
        }
        assert!(pad.clear(7), "Y can");
        assert!(!pad.map(7, 96), "Y has no key to give A for its own");
        assert_eq!((pad.bind(4), pad.bind(7)), (Some(96), None));
        assert!(pad.map(7, 100));
        assert!(pad.map(7, 96), "with a key of its own Y swaps with A");
        assert_eq!((pad.bind(4), pad.bind(7)), (Some(100), Some(96)));
        assert!(pad.map(4, 96) && pad.map(4, 103), "A itself can move to any key");
        assert_eq!(pad.bind(4), Some(103));
    }

    #[test]
    fn a_saved_controller_without_a_gets_it_back_on_load() {
        // What 2.1.0 could save: A cleared, and then the A key given to X.
        let json = r#"{"pads":{"builtin":{"binds":{"A":0,"X":96,"Down":0}}}}"#;
        let controls = serde_json::from_str::<Controls>(json).unwrap().sanitized();
        let pad = controls.pad(BUILTIN);
        assert_eq!(pad.bind(4), Some(96), "A has its key again");
        assert_eq!(pad.bind(6), None, "X gave it back");
        assert_eq!(pad.bind(1), Some(20), "Down too");
        assert_eq!(controls.slot_code(BUILTIN, 96, false), Some(96));
        let fine = Controls::default().sanitized();
        assert_eq!(fine, Controls::default(), "nothing changes for everyone else");
    }

    #[test]
    fn mapping_follows_the_controller_not_the_port() {
        let mut controls = Controls::default();
        controls.assign(1, PAD);
        controls.pad_mut(PAD).map(4, 97);
        controls.assign(0, PAD);
        assert_eq!(controls.on_port(0), Some(PAD));
        assert_eq!(controls.on_port(1), Some(BUILTIN), "the two controllers swapped");
        assert_eq!(controls.slot_code(PAD, 97, false), Some(96));
        assert_eq!(controls.slot_code(BUILTIN, 97, false), Some(97));
    }

    #[test]
    fn port_one_is_never_left_empty() {
        let mut controls = Controls::default();
        controls.assign(1, BUILTIN);
        assert_eq!(controls.on_port(0), Some(BUILTIN));
        assert_eq!(controls.on_port(1), None);
        let mut hand_edited = Controls::default();
        hand_edited.ports = [String::new(), PAD.into()];
        let fixed = hand_edited.sanitized();
        assert_eq!(fixed.on_port(0), Some(BUILTIN));
        assert_eq!(fixed.on_port(1), Some(PAD));
    }

    #[test]
    fn cycling_port_two_goes_round_the_same_stops_both_ways() {
        let mut controls = Controls::default();
        let connected = vec![BUILTIN.to_owned(), PAD.to_owned(), "pro".to_owned()];
        assert_eq!(controls.candidates(1, &connected),
            vec!["".to_owned(), PAD.into(), "pro".into(), BUILTIN.into()]);
        controls.cycle(1, true, &connected);
        assert_eq!(controls.on_port(1), Some(PAD));
        controls.cycle(1, true, &connected);
        assert_eq!(controls.on_port(1), Some("pro"));
        controls.cycle(1, true, &connected);
        assert_eq!(controls.on_port(1), Some(BUILTIN), "taken from Port 1 by swapping");
        assert_eq!(controls.on_port(0), Some("pro"));
        controls.cycle(1, true, &connected);
        assert_eq!(controls.on_port(1), None, "then None, never a short loop");
        assert_eq!(controls.candidates(0, &connected)[0], BUILTIN, "Port 1 lists the handheld first");
    }

    #[test]
    fn port_two_takes_the_handhelds_controls_only_if_port_one_has_another() {
        let mut alone = Controls::default();
        alone.cycle(1, false, &[BUILTIN.into()]);
        assert_eq!(alone.on_port(0), Some(BUILTIN));
        assert_eq!(alone.on_port(1), None, "nothing else could take Port 1");
        let mut two = Controls::default();
        two.cycle(1, false, &[BUILTIN.into(), PAD.into()]);
        assert_eq!(two.on_port(1), Some(BUILTIN));
        assert_eq!(two.on_port(0), Some(PAD));
    }

    #[test]
    fn a_controller_that_is_off_stays_on_its_port() {
        let mut controls = Controls::default();
        controls.assign(1, PAD);
        assert!(controls.candidates(1, &[BUILTIN.into()]).contains(&PAD.to_owned()));
        controls.cycle(1, false, &[BUILTIN.into()]);
        assert_eq!(controls.on_port(1), None);
    }

    #[test]
    fn the_handheld_plays_while_port_ones_controller_is_off() {
        let mut controls = Controls::default();
        controls.assign(1, PAD);
        controls.assign(0, PAD);
        assert_eq!(controls.playing_port(BUILTIN, true), Some(1), "two players");
        assert_eq!(controls.playing_port(PAD, true), Some(0));
        // The controller is switched off: the handheld plays the game alone.
        assert_eq!(controls.playing_port(BUILTIN, false), Some(0));
        assert_eq!(controls.playing_on(0, false), BUILTIN);
        assert_eq!(controls.playing_on(1, false), "");
        // The handheld on no port at all too.
        controls.cycle(1, true, &[BUILTIN.into()]);
        assert_eq!(controls.port_of(BUILTIN), None);
        assert_eq!(controls.playing_port(BUILTIN, false), Some(0));
        assert_eq!(controls.on_port(0), Some(PAD), "its port waits for it");
    }

    #[test]
    fn the_first_bluetooth_controller_takes_a_free_port_two() {
        let mut controls = Controls::default();
        assert!(!controls.claim_free_port(BUILTIN));
        assert!(controls.claim_free_port(PAD));
        assert_eq!(controls.on_port(1), Some(PAD));
        assert!(!controls.claim_free_port("pro"), "Port 2 is taken");
    }

    #[test]
    fn a_controller_set_aside_never_takes_port_two_again() {
        let mut controls = Controls::default();
        assert!(controls.claim_free_port(PAD));
        controls.cycle(1, false, &[BUILTIN.into(), PAD.into()]);
        assert_eq!(controls.on_port(1), None, "the player chose None");
        assert!(!controls.claim_free_port(PAD), "its next button doesn't undo that");
        // Nor after slot. restarts.
        let mut reloaded = controls.clone().sanitized();
        assert!(!reloaded.claim_free_port(PAD));
        // A controller only ever picked by hand is known too.
        let mut picked = Controls::default();
        picked.assign(1, "pro");
        picked.cycle(1, false, &[BUILTIN.into(), "pro".into()]);
        assert!(!picked.claim_free_port("pro"));
    }

    #[test]
    fn port_two_plays_only_in_games_that_take_a_second_player() {
        let menus = Moment { playing: false, second_player: false };
        let nes = Moment { playing: true, second_player: true };
        let gba = Moment { playing: true, second_player: false };
        assert_eq!(sink(Some(1), 96, nes), Sink::Port2(96));
        assert_eq!(sink(Some(1), 96, gba), Sink::Nowhere);
        assert_eq!(sink(Some(1), 96, menus), Sink::Slot(96), "menus answer Port 2");
        assert_eq!(sink(Some(1), MODE, menus), Sink::Nowhere, "Port 2 can't eject");
        assert_eq!(sink(Some(0), 96, nes), Sink::Slot(96));
        assert_eq!(sink(None, MODE, nes), Sink::Slot(MODE), "the handheld keeps its slot. button");
        assert_eq!(sink(None, 96, nes), Sink::Nowhere);
        assert_eq!(sink(None, 96, menus), Sink::Slot(96));
    }

    #[test]
    fn a_release_goes_where_its_press_went() {
        let mut held = Held::default();
        held.press(7, 96, Sink::Port2(96));
        assert_eq!(held.release(7, 96), Some(Sink::Port2(96)));
        assert_eq!(held.release(7, 96), None, "an unseen press is ignored");
        held.press(7, 96, Sink::Slot(96));
        held.press(7, 97, Sink::Port2(97));
        held.press(8, 96, Sink::Slot(96));
        let mut dropped = held.drop_device(7);
        dropped.sort_by_key(|s| format!("{s:?}"));
        assert_eq!(dropped, vec![Sink::Port2(97), Sink::Slot(96)]);
        assert!(held.holds(8, 96));
    }

    #[test]
    fn the_stick_follows_the_d_pad_unless_it_is_off() {
        let mut controls = Controls::default();
        controls.pad_mut(PAD).map(0, 96); // Up <- the A key
        assert_eq!(controls.slot_code(PAD, 19, true), Some(19), "the stick's up is still Up");
        assert_eq!(controls.slot_code(PAD, 19, false), Some(96), "the D-pad's up key is now A");
        controls.pad_mut(PAD).stick_off = true;
        assert_eq!(controls.slot_code(PAD, 19, true), None);
    }

    #[test]
    fn reset_to_default_keeps_the_ports() {
        let mut controls = Controls::default();
        controls.assign(1, PAD);
        controls.pad_mut(PAD).map(4, 97);
        controls.pad_mut(BUILTIN).stick_off = true;
        controls.reset_all();
        assert_eq!(controls.on_port(1), Some(PAD));
        assert!(controls.pad(PAD).is_default());
        assert!(controls.pad(BUILTIN).is_default());
    }

    #[test]
    fn names_are_remembered_only_for_controllers_slot_keeps() {
        let mut controls = Controls::default();
        let device = Device { id: 9, name: "8BitDo SN30 Pro".into(), fp: PAD.into(), own: String::new(), sticks: true, cz: false, vp: String::new() };
        assert!(!controls.remember(&device), "a controller on no port leaves no trace");
        controls.assign(1, PAD);
        assert!(controls.remember(&device));
        assert_eq!(controls.pad(PAD).name, "8BitDo SN30 Pro");
        assert!(!controls.remember(&device), "unchanged");
    }

    #[test]
    fn port_pages_scroll_with_the_selection() {
        assert_eq!(port_rows(false, true), vec![PortRow::Controller]);
        let rows = port_rows(true, true).len();
        // C and Z (six-button pads) after the twelve: 21 rows.
        assert_eq!(rows, 21);
        // A four-button controller has no C and Z rows.
        let four = port_rows(true, false);
        assert_eq!(four.len(), 19);
        assert!(!four.iter().any(|row| matches!(row, PortRow::Button(b) if matches!(BUTTONS[*b].0, "C" | "Z"))));
        // Going down, the list waits until the next row would hide.
        let mut top = 0;
        for (selected, want) in [(0, 0), (4, 0), (5, 1), (6, 2), (19, 15), (20, 15)] {
            top = scroll_follow(top, selected, rows);
            assert_eq!(top, want, "down to row {selected}");
        }
        // Going back up, it waits again.
        for (selected, want) in [(19, 15), (16, 15), (15, 14), (1, 0), (0, 0)] {
            top = scroll_follow(top, selected, rows);
            assert_eq!(top, want, "up to row {selected}");
        }
        assert_eq!(scroll_follow(0, 20, rows), rows - VISIBLE_ROWS, "from the first row to the last");
        assert_eq!(scroll_follow(15, 0, rows), 0, "and back");
        assert_eq!(scroll_follow(0, 3, 4), 0, "a short page never scrolls");
        assert_eq!(scroll_follow(9, 2, 7), 1, "a shorter list pulls its first row back");
    }

    #[test]
    fn countdown_shows_whole_seconds() {
        let listen = Listen::Key { port: 0, button: 4, until: 10_000 };
        assert_eq!(listen.seconds_left(5_000), 5);
        assert_eq!(listen.seconds_left(5_001), 5);
        assert_eq!(listen.seconds_left(9_999), 1);
        assert_eq!(listen.seconds_left(12_000), 1);
    }

    #[test]
    fn a_direction_says_whether_it_is_the_d_pads_or_a_sticks() {
        assert_eq!(key_name_on(19, true), "Up", "nothing else to mistake it for");
        assert_eq!(key_name_on(22, false), "D-Pad Right");
        assert_eq!(key_name_on(96, true), "A");
        assert_eq!(dpad_name(bit::UP, 0b1111), Some("D-Pad / LS Up"));
        assert_eq!(dpad_name(bit::RIGHT, 0b0111), Some("D-Pad Right"), "LS Right plays something else");
        assert_eq!(dpad_name(bit::A, 0b1111), None);
        assert_eq!(row_name("snes", 0, false), "Up");
        assert_eq!(row_name("n64", 0, false), "Stick Up");
        assert_eq!(row_name("n64", 3, true), "D-Pad Right");
        assert_eq!(row_name("n64", 10, true), "C Up");
        let bigger = |sticks| Hotkeys { sticks, ..Hotkeys::default() }.label(Action::Bigger);
        assert_eq!([bigger(true), bigger(false)], ["SELECT + D-Pad Up", "SELECT + Up"]);
    }

    #[test]
    fn key_names_read_like_the_buttons() {
        assert_eq!(key_name(96), "A");
        assert_eq!(key_name(19), "D-Pad Up");
        assert_eq!(key_name(188), "Button 1");
        assert_eq!(key_name(203), "Button 16");
        assert_eq!(key_name(1234), "Key 1234");
    }

    // ---- Systems > Controls and the in-game Controls ----

    const NES: Scope = Scope::System("nes");
    fn game() -> Scope { Scope::Game { system: "nes", game: "mario".into() } }

    #[test]
    fn pico8_roles_read_its_own_button_names() {
        assert_eq!(role_label("pico8", XyRole::TurboAB.label()), "Turbo X / O");
        assert_eq!(role_label("pico8", XyRole::BA.label()), "O / X");
        assert_eq!(role_label("pico8", ShoulderRole::AB.label()), "X / O");
        assert_eq!(role_label("pico8", ShoulderRole::States.label()), "Load / Save");
        assert_eq!(role_label("nes", XyRole::BA.label()), "B / A");
    }

    #[test]
    fn pico8_plays_o_x_and_pause_from_b_a_and_start() {
        let resolved = Controls::default().resolve("pico8", None, 0, XyRole::BA);
        let dpad = bit::UP | bit::DOWN | bit::LEFT | bit::RIGHT;
        assert_eq!(resolved.apply(dpad, 0), dpad);
        assert_eq!(resolved.apply(bit::B, 0), bit::B, "O");
        assert_eq!(resolved.apply(bit::A, 0), bit::A, "X");
        assert_eq!(resolved.apply(bit::START, 0), bit::START, "Pause");
        let names: Vec<_> = console_buttons("pico8").iter().map(|b| b.name).collect();
        assert_eq!(names, ["Up", "Down", "Left", "Right", "O", "X", "Pause"]);
    }

    #[test]
    fn untouched_systems_play_exactly_as_before() {
        let controls = Controls::default();
        for system in &SYSTEMS[..6] {
            for turbo in [true, false] {
                let default_xy = if turbo { XyRole::TurboAB } else { XyRole::BA };
                let layout = controls.resolve(system, None, 0, default_xy);
                for frame in 0..12u32 {
                    for slot in 0..(1u16 << 12) {
                        assert_eq!(layout.apply(slot, frame), old_pad(system, slot, turbo, frame),
                            "{system} {slot:#x} turbo={turbo} frame={frame}");
                    }
                }
            }
        }
    }

    /// game.rs's pad_buttons before Controls, for the comparison above.
    fn old_pad(system: &str, slot: u16, turbo: bool, frame: u32) -> u16 {
        if matches!(system, "snes" | "md") { return slot; }
        let mut mapped = slot & !(bit::X | bit::Y);
        if turbo {
            if (frame / 3) % 2 == 0 {
                if slot & bit::X != 0 { mapped |= bit::A; }
                if slot & bit::Y != 0 { mapped |= bit::B; }
            }
        } else {
            if slot & bit::Y != 0 { mapped |= bit::A; }
            if slot & bit::X != 0 { mapped |= bit::B; }
        }
        // L1/R1 resized the screen and never reached Game Boy or NES cores.
        if system != "gba" { mapped &= !(bit::L | bit::R); }
        mapped
    }

    #[test]
    fn mapping_a_console_button_swaps_and_shows_where_it_was_chosen() {
        let mut controls = Controls::default();
        let a = 4; // NES A
        controls.map_console(&NES, 0, a, bit::B);
        assert_eq!(controls.bind(&NES, 0, a), (bit::B, true));
        assert_eq!(controls.bind(&NES, 0, 5), (bit::A, true), "B took A's old button");
        let layout = controls.resolve("nes", None, 0, XyRole::TurboAB);
        assert_eq!(layout.apply(bit::B, 0), bit::A);
        // A game sees the system's choice, not as its own.
        assert_eq!(controls.bind(&game(), 0, a), (bit::B, false));
        controls.map_console(&game(), 0, a, bit::A);
        assert_eq!(controls.bind(&game(), 0, a), (bit::A, true));
        assert_eq!(controls.resolve("nes", Some("mario"), 0, XyRole::TurboAB).apply(bit::A, 0), bit::A);
        controls.reset_game("mario");
        assert_eq!(controls.bind(&game(), 0, a), (bit::B, false));
        controls.reset_layout(&NES, 0);
        assert!(controls.systems.is_empty(), "nothing left to keep");
    }

    #[test]
    fn x_y_roles_cycle_and_follow_the_old_setting_until_changed() {
        let mut controls = Controls::default();
        assert_eq!(controls.xy(&NES, 0, XyRole::BA), (XyRole::BA, false));
        // L / R is the GBA's alone.
        assert!(!XyRole::choices("nes").contains(&XyRole::LR));
        assert!(XyRole::choices("gba").contains(&XyRole::LR));
        controls.cycle_xy(&NES, 0, true, XyRole::BA);
        assert_eq!(controls.xy(&NES, 0, XyRole::BA), (XyRole::Off, true));
        let layout = controls.resolve("nes", None, 0, XyRole::BA);
        assert_eq!(layout.apply(bit::X | bit::Y, 0), 0, "X and Y do nothing now");
    }

    #[test]
    fn pico8_shoulders_are_screen_ratio_shortcuts() {
        let controls = Controls::default();
        let layout = controls.resolve("pico8", None, 0, XyRole::TurboAB);
        assert_eq!(layout.shoulders, Some(ShoulderRole::ScreenSize));
        assert!(layout_rows("pico8", false).contains(&LayoutRow::Shoulders));
        assert!(!spare_shoulders("pce6"));
    }

    #[test]
    fn shoulder_roles_are_port_one_shortcuts_or_buttons() {
        let mut controls = Controls::default();
        assert_eq!(controls.shoulders(&NES, 0), (ShoulderRole::ScreenSize, false));
        assert_eq!(controls.shoulders(&NES, 1), (ShoulderRole::Off, false));
        assert!(!ShoulderRole::choices("nes", 1).contains(&ShoulderRole::States));
        assert!(ShoulderRole::choices("gb", 0).contains(&ShoulderRole::Palette));
        assert!(!ShoulderRole::choices("nes", 0).contains(&ShoulderRole::Palette));
        controls.cycle_shoulders(&NES, 0, true);
        controls.cycle_shoulders(&NES, 0, true);
        assert_eq!(controls.shoulders(&NES, 0).0, ShoulderRole::TurboAB);
        let layout = controls.resolve("nes", None, 0, XyRole::TurboAB);
        assert_eq!(layout.apply(bit::L, 0), bit::A);
        assert_eq!(layout.apply(bit::R, 3), 0, "turbo is off on frames 3-5");
        // L1 playing a console button: the role steps aside.
        controls.map_console(&NES, 0, 4, bit::L);
        assert_eq!(controls.resolve("nes", None, 0, XyRole::TurboAB).shoulders, None);
    }

    #[test]
    fn mega_drive_buttons_have_their_own_names() {
        let names: Vec<&str> = console_buttons("md").iter().map(|b| b.name).collect();
        assert_eq!(&names[4..], &["A", "B", "C", "X", "Y", "Z", "Mode", "START"]);
        assert!(layout_rows("md", true).iter()
            .all(|r| !matches!(r, LayoutRow::Xy | LayoutRow::Cz | LayoutRow::Shoulders)));
        assert!(layout_rows("gba", false).contains(&LayoutRow::Xy));
        assert!(!layout_rows("gba", false).contains(&LayoutRow::Shoulders));
        assert!(takes_port2("nes") && takes_port2("n64") && !takes_port2("gbc"));
    }

    #[test]
    fn an_odin_3s_own_controls_keep_their_port_and_keys() {
        let odin = "0a1b2c";
        let mut controls = Controls::default();
        controls.assign(0, odin);
        controls.pad_mut(odin).map(4, 97);
        controls.right_sticks.insert(odin.into());
        assert!(controls.adopt_own(odin));
        assert_eq!(controls.ports, [BUILTIN.to_owned(), String::new()]);
        assert_eq!(controls.pad(BUILTIN).bind(4), Some(97), "A stays on the key it had");
        assert!(controls.right_sticks.contains(BUILTIN) && !controls.pads.contains_key(odin));
        assert!(!controls.adopt_own(odin), "only once");
        // Port 2, as a controller slot. had never met: the handheld plays Port 1.
        let mut controls = Controls::default();
        assert!(controls.claim_free_port(odin) && controls.adopt_own(odin));
        assert_eq!(controls.ports, [BUILTIN.to_owned(), String::new()]);
        // A Bluetooth controller on Port 1 keeps it.
        let mut controls = Controls::default();
        controls.ports = ["bt".into(), odin.into()];
        assert!(controls.adopt_own(odin));
        assert_eq!(controls.ports, ["bt".to_owned(), BUILTIN.to_owned()]);
        assert!(!Controls::default().adopt_own("bt"), "nothing known of it");
    }

    #[test]
    fn a_and_x_do_what_an_n64_games_controls_say() {
        let mario = Scope::Game { system: "n64", game: "mario".into() };
        let played = |c: &Controls| c.resolve("n64", Some("mario"), 0, XyRole::TurboAB);
        let mut controls = Controls::default();
        assert_eq!(played(&controls).apply(bit::A | bit::X, 0), 0, "nothing until chosen");
        assert_eq!(controls.ax(&mario, 0), (AxRole::Off, false));
        // Turbo A / B: on for three frames, off for three.
        controls.cycle_ax(&mario, 0, true);
        assert_eq!(controls.ax(&mario, 0), (AxRole::TurboAB, true));
        assert_eq!(played(&controls).apply(bit::A, 0), bit::B, "the N64's A");
        assert_eq!(played(&controls).apply(bit::X, 0), bit::Y, "the N64's B");
        assert_eq!(played(&controls).apply(bit::A | bit::X, 3), 0);
        // A / B: held.
        controls.cycle_ax(&mario, 0, true);
        assert_eq!(played(&controls).apply(bit::A | bit::X, 3), bit::B | bit::Y);
        assert_eq!(played(&controls).c_right_up(bit::A | bit::X), (false, false));
        // C buttons: no A nor B.
        controls.cycle_ax(&mario, 0, true);
        assert_eq!(played(&controls).apply(bit::A | bit::X, 0), 0);
        assert_eq!(played(&controls).c_right_up(bit::A), (true, false));
        assert_eq!(played(&controls).c_right_up(bit::X), (false, true));
        let kept: Controls = serde_json::from_str(&serde_json::to_string(&controls).unwrap()).unwrap();
        assert_eq!(kept, controls);
        // One of the console's buttons on A: A and X are that game's again.
        controls.map_console(&mario, 0, 4, bit::A);
        assert_eq!(played(&controls).c_right_up(bit::A | bit::X), (false, false));
        assert_eq!(played(&controls).apply(bit::A, 0), bit::B);
        controls.reset_layout(&mario, 0);
        assert_eq!(controls.ax(&mario, 0), (AxRole::Off, false), "Reset to Default");
        // The whole system's, but no other console's.
        controls.cycle_ax(&Scope::System("n64"), 0, false);
        assert_eq!(controls.ax(&mario, 0), (AxRole::CButtons, false));
        assert!(!layout_rows("snes", false).contains(&LayoutRow::Ax));
    }

    #[test]
    fn the_n64_d_pad_plays_the_stick_until_its_controls_say_otherwise() {
        let rows = layout_rows("n64", false);
        assert_eq!(&rows[rows.len() - 3..], &[LayoutRow::Dpad, LayoutRow::Ax, LayoutRow::Reset]);
        assert!(!layout_rows("snes", false).contains(&LayoutRow::Dpad));
        let own = |c: &Controls, game| c.resolve("n64", game, 0, XyRole::BA).own_dpad;
        let mut controls = Controls::default();
        assert_eq!(own(&controls, None), None, "as its controller has a stick or not");
        // One game's (Kirby 64), then the whole system's.
        let kirby = Scope::Game { system: "n64", game: "kirby".into() };
        controls.toggle_dpad(&kirby, 0, false);
        assert_eq!((own(&controls, Some("kirby")), own(&controls, Some("mario"))), (Some(true), None));
        controls.reset_game("kirby");
        controls.toggle_dpad(&Scope::System("n64"), 0, false);
        assert_eq!(own(&controls, Some("mario")), Some(true));
        let kept: Controls = serde_json::from_str(&serde_json::to_string(&controls).unwrap()).unwrap();
        assert_eq!(kept, controls);
        controls.reset_layout(&Scope::System("n64"), 0);
        assert_eq!(own(&controls, None), None, "Reset to Default");
        // Beside a stick the D-pad is the N64's own: Left / Right gives it
        // the stick's work.
        controls.toggle_dpad(&kirby, 0, true);
        assert_eq!(own(&controls, Some("kirby")), Some(false));
    }

    #[test]
    fn a_sticks_direction_plays_any_button_of_any_system() {
        let up = Source::Stick(RIGHT_STICK);
        for system in SYSTEMS {
            for (i, button) in console_buttons(system).iter().enumerate().filter(|(i, _)| n64_c(system, *i).is_none()) {
                let mut controls = Controls::default();
                let scope = Scope::System(system);
                controls.map_console(&scope, 0, i, up);
                assert_eq!(controls.source(&scope, 0, i), (up, true));
                let played = controls.resolve(system, Some("game"), 0, XyRole::Off);
                assert_eq!(played.apply_sticks(1 << RIGHT_STICK), button.core, "{system} {}", button.name);
                assert_eq!(played.apply_sticks(!(1 << RIGHT_STICK)), 0, "no other direction does");
                let kept: Controls = serde_json::from_str(&serde_json::to_string(&controls).unwrap()).unwrap();
                assert_eq!(kept, controls);
                controls.clear_console(&scope, 0, i);
                assert_eq!(controls.source(&scope, 0, i), (Source::Button(0), true));
            }
        }
        let names: Vec<_> = (0..8).map(|way| source_name("gba", Source::Stick(way))).collect();
        assert_eq!(names, STICKS);
        assert_eq!(key_name(STICK_CODE + 7), "RS Right");
    }

    #[test]
    fn a_games_stick_direction_wins_over_the_systems_button_and_swaps() {
        let mut controls = Controls::default();
        let (a, b) = (4, 5);
        controls.map_console(&NES, 0, a, bit::X);
        controls.map_console(&game(), 0, a, Source::Stick(5));
        assert_eq!(controls.source(&game(), 0, a), (Source::Stick(5), true));
        assert_eq!(controls.source(&NES, 0, a), (Source::Button(bit::X), true), "the other games keep theirs");
        // B takes that direction: A gets B's button.
        controls.map_console(&game(), 0, b, Source::Stick(5));
        assert_eq!((controls.source(&game(), 0, a).0, controls.source(&game(), 0, b).0),
            (Source::Button(bit::B), Source::Stick(5)));
    }

    #[test]
    fn an_older_slot_still_reads_the_controls_with_a_stick_in_them() {
        // 3.4.0's button map: numbers up to 65535, or the file is lost.
        #[derive(Deserialize)]
        struct Old { systems: BTreeMap<String, OldLayout> }
        #[derive(Deserialize)]
        struct OldLayout { ports: [OldPort; 2] }
        #[derive(Deserialize)]
        struct OldPort { binds: BTreeMap<String, u16> }
        let mut controls = Controls::default();
        controls.map_console(&NES, 0, 4, Source::Stick(6));
        controls.map_console(&NES, 0, 5, bit::L);
        let old: Old = serde_json::from_str(&serde_json::to_string(&controls).unwrap()).unwrap();
        assert_eq!(old.systems["nes"].ports[0].binds, BTreeMap::from([("B".to_owned(), bit::L)]));
    }

    #[test]
    fn a_stick_direction_given_a_key_of_slot_is_no_longer_the_d_pad() {
        let mut controls = Controls::default();
        let l1 = 8;
        assert!(controls.pad_mut(PAD).map(l1, STICK_CODE + 3));
        assert_eq!(controls.slot_code(PAD, STICK_CODE + 3, false), Some(102), "LS Right is L1");
        assert_eq!(controls.slot_code(PAD, 22, true), None, "and not Right too");
        assert_eq!(controls.slot_code(PAD, 21, true), Some(21), "LS Left still is");
        assert_eq!(controls.slot_code(PAD, STICK_CODE + 4, false), None);
        // slot.'s dialogs only know keys: A, Up and Down keep one.
        assert!(!controls.pad_mut(PAD).map(4, STICK_CODE + 4));
        assert!(!controls.pad_mut(PAD).map(l1, 96), "nor by a swap");
        assert_eq!(controls.pad(PAD).bind(4), Some(96));
    }

    #[test]
    fn a_stick_presses_past_half_way_and_lets_go_a_little_before() {
        assert_eq!(stick_ways([0, -16_000, 0, 0], 0), 0);
        assert_eq!(stick_ways([0, -20_000, 0, 0], 0), 1, "LS Up");
        assert_eq!(stick_ways([0, -14_000, 0, 0], 1), 1, "held on its way back");
        assert_eq!(stick_ways([0, -12_000, 0, 0], 1), 0);
        assert_eq!(stick_ways([20_000, 20_000, -20_000, 20_000], 0), 0b0110_1010, "diagonals");
        assert_eq!(without_ways([5, -6, 7, 8], 0b1000_0001), [5, 0, 0, 8]);
    }

    #[test]
    fn the_n64s_c_buttons_go_where_its_controls_say() {
        let mario = Scope::Game { system: "n64", game: "mario".into() };
        let played = |c: &Controls| c.resolve("n64", Some("mario"), 0, XyRole::Off);
        let mut controls = Controls::default();
        let names: Vec<_> = (10..14).map(|i| (console_buttons("n64")[i].name,
            source_name("n64", controls.source(&mario, 0, i).0))).collect();
        assert_eq!(names, [("C Up", "RS Up"), ("C Down", "RS Down"), ("C Left", "RS Left"), ("C Right", "RS Right")]);
        assert_eq!(source_name("n64", controls.source(&mario, 0, 6).0), "L2", "Z is on L2");
        assert_eq!((played(&controls).c_chosen(), played(&controls).stick_ways()), (0, 0), "as before until chosen");
        controls.map_console(&mario, 0, 10, bit::X);
        controls.map_console(&mario, 0, 13, Source::Stick(3));
        let layout = played(&controls);
        assert_eq!(layout.c_held(bit::X, 0), 0b0001);
        assert_eq!(layout.c_held(0, 1 << 3), 0b1000);
        assert_eq!(layout.apply(bit::X, 0), 0, "none of its other buttons");
        // Two directions swapped.
        controls.reset_game("mario");
        controls.map_console(&mario, 0, 10, Source::Stick(RIGHT_STICK + 1));
        assert_eq!(controls.source(&mario, 0, 11).0, Source::Stick(RIGHT_STICK), "C Down on the stick's up");
        // A button's place taken gives no stick back to a pad without one.
        controls.reset_game("mario");
        controls.map_console(&mario, 0, 10, bit::C);
        assert_eq!(controls.source(&mario, 0, 6).0, Source::Button(0));
        controls.clear_console(&mario, 0, 11);
        assert_eq!((played(&controls).c_chosen(), played(&controls).c_held(u16::MAX, u8::MAX)), (0b0011, 0b0001));
    }

    #[test]
    fn the_c_z_row_shows_only_with_a_six_button_pad() {
        for system in ["gba", "gbc", "gb", "nes", "snes"] {
            assert!(layout_rows(system, true).contains(&LayoutRow::Cz), "{system}");
            assert!(!layout_rows(system, false).contains(&LayoutRow::Cz), "{system}");
        }
        assert!(!layout_rows("md", true).contains(&LayoutRow::Cz));
        // Just above Reset, after X / Y: SNES gets it after its buttons.
        let gb = layout_rows("gb", true);
        assert_eq!(&gb[gb.len() - 4..], &[LayoutRow::Xy, LayoutRow::Cz, LayoutRow::Shoulders, LayoutRow::Reset]);
        let snes = layout_rows("snes", true);
        assert_eq!(&snes[snes.len() - 2..], &[LayoutRow::Cz, LayoutRow::Reset]);
    }

    #[test]
    fn c_and_z_take_a_role_where_the_console_lacks_them() {
        use ShoulderRole::*;
        let mut controls = Controls::default();
        let snes = Scope::System("snes");
        assert_eq!(controls.cz(&snes, 0), (Off, false));
        assert_eq!(controls.resolve("snes", None, 0, XyRole::BA).cz, None);
        // L1 / R1's choices, starting from None: Palette only on the Game Boy.
        let mut seen = Vec::new();
        for _ in 0..ShoulderRole::choices("snes", 0).len() {
            controls.cycle_cz(&snes, 0, true);
            seen.push(controls.cz(&snes, 0).0);
        }
        assert_eq!(seen, [ScreenSize, States, TurboAB, AB, LR, Shader, Off]);
        let gb = Scope::System("gb");
        controls.cycle_cz(&gb, 0, false);
        controls.cycle_cz(&gb, 0, false);
        assert_eq!(controls.cz(&gb, 0), (Palette, true));
        // Turbo A / B and A / B play the console's A and B.
        controls.layout_mut(&snes).ports[0].cz = Some(TurboAB);
        let layout = controls.resolve("snes", None, 0, XyRole::BA);
        assert_eq!((layout.apply(bit::C, 0), layout.apply(bit::Z, 0)), (bit::A, bit::B));
        assert_eq!(layout.apply(bit::C, 3), 0, "turbo is off on frames 3-5");
        controls.layout_mut(&snes).ports[0].cz = Some(AB);
        let layout = controls.resolve("snes", None, 0, XyRole::BA);
        assert_eq!((layout.apply(bit::C, 3), layout.apply(bit::Z, 3)), (bit::A, bit::B));
        // A shortcut reaches slot., not the game.
        controls.layout_mut(&snes).ports[0].cz = Some(States);
        let layout = controls.resolve("snes", None, 0, XyRole::BA);
        assert_eq!(layout.cz, Some(States));
        assert_eq!(layout.apply(bit::C | bit::Z, 0), 0);
        // C saves and Z loads, and the row says so in that order.
        assert_eq!((States.label(), States.cz_label()), ("Load / Save", "Save / Load"));
        assert_eq!(Shader.cz_label(), Shader.label());
        // A game's page starts from its system's; port 2 only gets buttons.
        let game = Scope::Game { system: "snes", game: "mario".into() };
        assert_eq!(controls.cz(&game, 0), (States, false));
        assert_eq!(controls.cz(&snes, 1), (Off, false));
        controls.cycle_cz(&snes, 1, true);
        assert_eq!(controls.cz(&snes, 1).0, TurboAB);
        // C playing a console button: the role steps aside.
        controls.map_console(&snes, 0, 4, bit::C);
        assert_eq!(controls.resolve("snes", None, 0, XyRole::BA).cz, None);
        // The Mega Drive's C and Z are its own buttons.
        let mut md = Controls::default();
        md.layout_mut(&Scope::System("md")).ports[0].cz = Some(AB);
        assert_eq!(md.resolve("md", None, 0, XyRole::BA).cz, None);
    }

    // ---- Hotkeys ----

    #[test]
    fn default_hotkeys_are_slots_shortcuts() {
        let hk = Hotkeys::default();
        assert!(hk.is_default());
        assert_eq!(hk.action_for(true, 103, false), Some(Action::SaveState));
        assert_eq!(hk.action_for(false, 105, false), Some(Action::FastForward));
        assert_eq!(hk.action_for(true, MODE, false), Some(Action::Multiplayer));
        assert_eq!(hk.action_for(false, 96, false), None, "A alone is the game's");
        assert_eq!(hk.label(Action::SaveState), "SELECT + R1");
        assert_eq!(hk.label(Action::FastForward), "R2 (hold)");
        assert_eq!(hk.n64_fast_forward(), "R2 (hold), N64: SELECT + R2");
        assert_eq!(hk.label(Action::Multiplayer), "SELECT + slot.");
        assert_eq!(hk.label(Action::SunDown), "L3 or SELECT + L2");
    }

    #[test]
    fn select_l2_is_the_palette_but_the_sun_in_boktai() {
        let hk = Hotkeys::default();
        assert_eq!(hk.action_for(true, 104, false), Some(Action::PalettePrev));
        assert_eq!(hk.action_for(true, 104, true), Some(Action::SunDown));
        assert_eq!(hk.action_for(false, 106, false), Some(Action::SunDown));
    }

    #[test]
    fn game_buttons_always_go_with_the_hotkey_button() {
        let hk = Hotkeys::default();
        assert_eq!(hk.combo_for_key(false, 100), Combo { modifier: true, key: 100 });
        assert_eq!(hk.combo_for_key(false, 105), Combo { modifier: false, key: 105 });
        assert_eq!(hk.combo_for_key(true, 105), Combo { modifier: true, key: 105 });
    }

    #[test]
    fn a_taken_hotkey_moves_and_fixed_keys_stay_fixed() {
        let mut hk = Hotkeys::default();
        let lost = hk.set(Action::LoadState, Combo { modifier: true, key: 103 });
        assert_eq!(lost, Ok(Some(Action::SaveState)));
        assert_eq!(hk.label(Action::SaveState), "None");
        assert_eq!(hk.action_for(true, 103, false), Some(Action::LoadState));
        assert_eq!(hk.action_for(true, 102, false), None, "SELECT + L1 is free now");
        assert_eq!(hk.set(Action::SaveState, Combo { modifier: false, key: 105 }),
            Err(Action::FastForward), "R2 alone is Fast Forward's");
        assert_eq!(hk.set(Action::SaveState, Combo { modifier: false, key: 107 }),
            Err(Action::SunUp));
        assert_eq!(hk.set(Action::FastForward, Combo { modifier: true, key: 99 }),
            Err(Action::FastForward), "Fast Forward can't change");
        assert!(!hk.is_default());
    }

    #[test]
    fn without_l3_r3_left_right_skip_them_and_the_sun_moves() {
        let mut hk = Hotkeys { sticks: false, ..Hotkeys::default() };
        let mut seen = Vec::new();
        for _ in 0..7 { hk.cycle_button(true); seen.push(hk.hotkey_button()); }
        assert_eq!(seen, [108, 102, 103, 99, 100, 97, 109], "no L3 or R3 here");
        hk.cycle_button(false);
        assert_eq!(hk.hotkey_button(), 97, "Left goes back");
        hk.cycle_button(true);
        assert_eq!(hk.label(Action::SunDown), "SELECT + L2");
        assert_eq!(hk.action_for(false, 106, true), None, "no L3 here");
        // A file made where L3 existed falls back to SELECT.
        let moved = Hotkeys { button: 106, sticks: false, ..Hotkeys::default() };
        assert_eq!(moved.hotkey_button(), 109);
    }

    #[test]
    fn the_hotkey_button_changes_every_combo_and_never_is_a_hotkey_itself() {
        let mut hk = Hotkeys::default();
        hk.cycle_button(true);
        assert_eq!(hk.hotkey_button(), 108, "START comes after SELECT");
        hk.cycle_button(true);
        assert_eq!(hk.hotkey_button(), 106);
        assert_eq!(hk.label(Action::SaveState), "L3 + R1");
        assert_eq!(hk.label(Action::SunDown), "L3 + L2", "L3 is the Hotkey Button now");
        assert_eq!(hk.action_for(true, 103, false), Some(Action::SaveState));
        // Every button it can be, in turn, then SELECT again.
        let mut seen = vec![109, 108, 106];
        for _ in 0..7 {
            hk.cycle_button(true);
            assert!(hotkey_button_allowed(hk.hotkey_button()));
            seen.push(hk.hotkey_button());
        }
        assert_eq!(seen, [109, 108, 106, 107, 102, 103, 99, 100, 97, 109]);
        assert!(hk.is_default(), "back to SELECT");
    }

    #[test]
    fn any_allowed_button_can_be_the_hotkey_button() {
        // #158: the Hotkey Button is mapped from the button pressed.
        let mut hk = Hotkeys::default();
        assert!(hk.set_button(108), "START");
        assert_eq!(hk.hotkey_button(), 108);
        assert!(!hk.is_default());
        assert_eq!(hk.label(Action::GameMenu), "START + X");
        assert_eq!(hk.action_for(true, 99, false), Some(Action::GameMenu));
        // START's own hotkey takes SELECT, free now.
        assert_eq!(hk.label(Action::SaveEject), "START + SELECT");
        assert_eq!(hk.action_for(true, 109, false), Some(Action::SaveEject));
        assert!(hk.set_button(100), "Y");
        assert_eq!(hk.label(Action::SaveEject), "Y + START");
        assert_eq!(hk.label(Action::Screen), "Y + SELECT");
        assert!(hk.set_button(102), "L1");
        assert_eq!(hk.label(Action::SaveState), "L1 + R1");
        assert_eq!(hk.label(Action::LoadState), "L1 + SELECT");
        for key in [19, 20, 21, 22, 96, 104, 105, MODE, 0, 42] {
            assert!(!hk.set_button(key), "{key} can't be the Hotkey Button");
            assert_eq!(hk.hotkey_button(), 102);
        }
        // Left / Right go on from the mapped button (L1, then R1).
        hk.cycle_button(true);
        assert_eq!(hk.hotkey_button(), 103);
        // From C, mapped only, they start again at SELECT's neighbour.
        assert!(hk.set_button(98));
        hk.cycle_button(true);
        assert_eq!(hk.hotkey_button(), 108);
    }

    #[test]
    fn a_hotkey_mapped_to_select_with_another_hotkey_button_is_kept() {
        let mut hk = Hotkeys::default();
        assert!(hk.set_button(108));
        hk.clear(Action::SaveEject);
        assert_eq!(hk.label(Action::SaveEject), "None");
        // Recorded again as START + SELECT: the default, so no bind is kept.
        assert_eq!(hk.set(Action::SaveEject, Combo { modifier: true, key: 109 }), Ok(None));
        assert_eq!(hk.label(Action::SaveEject), "START + SELECT");
        assert!(!hk.binds.contains_key(&Action::SaveEject));
        // Back to SELECT: Save and Eject is SELECT + START again.
        assert!(hk.set_button(109));
        assert_eq!(hk.label(Action::SaveEject), "SELECT + START");
        assert!(hk.is_default());
    }

    #[test]
    fn a_saved_hotkey_button_that_is_not_allowed_falls_back_to_select() {
        for button in [96, 105, MODE, 19, -1] {
            let hk = Hotkeys { button, ..Hotkeys::default() };
            assert_eq!(hk.hotkey_button(), 109, "{button}");
        }
        let json = r#"{"button":108,"binds":{}}"#;
        let hk: Hotkeys = serde_json::from_str(json).unwrap();
        assert_eq!(hk.hotkey_button(), 108, "a mapped Hotkey Button is kept");
    }

    #[test]
    fn hotkey_y_opens_the_screen_page_and_color_correction_has_none() {
        let mut hk = Hotkeys::default();
        assert_eq!(hk.action_for(true, 100, false), Some(Action::Screen));
        assert_eq!(hk.label(Action::Screen), "SELECT + Y");
        assert_eq!(hk.label(Action::Color), "None");
        assert!(hk.is_default());
        assert_eq!(hk.set(Action::Color, Combo { modifier: true, key: 100 }), Ok(Some(Action::Screen)));
        assert_eq!(hk.action_for(true, 100, false), Some(Action::Color));
        assert_eq!(hk.label(Action::Screen), "None");
    }

    #[test]
    fn hotkeys_page_lists_every_action() {
        assert_eq!(hotkey_rows().len(), Action::ALL.len() + 2);
        let mut controls = Controls::default();
        controls.hotkeys.clear(Action::ShaderNext);
        controls.reset_all();
        assert!(controls.hotkeys.is_default(), "Reset to Default resets the hotkeys too");
    }

    #[test]
    fn gba_x_and_y_can_be_l_and_r() {
        let mut controls = Controls::default();
        let gba = Scope::System("gba");
        controls.cycle_xy(&gba, 0, true, XyRole::BA);
        assert_eq!(controls.xy(&gba, 0, XyRole::BA), (XyRole::LR, true));
        let layout = controls.resolve("gba", None, 0, XyRole::BA);
        assert_eq!(layout.apply(bit::Y, 0) & bit::L, bit::L);
        assert_eq!(layout.apply(bit::X, 0) & bit::R, bit::R);
        assert_eq!(layout.apply(bit::X, 0) & (bit::A | bit::B), 0);
    }
}
