//! Exercise the production GameSession, not a second Run-Ahead algorithm.
use super::*;
use slot_retro::{AvInfo, CoreError};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Failure {
    None,
    Snapshot,
    AudioCapture,
    StateRestore,
    AudioRestore,
}
#[derive(Default)]
struct Calls {
    real: usize,
    predicted: Vec<u16>,
    battery: usize,
    // Port 2 as each real / predicted frame saw it.
    port2_real: Vec<u16>,
    // Port 2's sticks as the core was last given them.
    analog2: [i16; 4],
    // The fourth player's sticks, and players 3 and 4's buttons.
    analog4: [i16; 4],
    ports34: [u16; 2],
    port2_predicted: Vec<u16>,
    // Whether each frame, real or predicted, was drawn for nobody.
    hidden: bool,
    drawn: Vec<bool>,
    // The game ended itself (libretro's SHUTDOWN).
    shut_down: bool,
    // The core was told its GL context was lost.
    graphics_lost: usize,
    // Its options as last set, and the codes it was last given.
    options: std::collections::BTreeMap<String, String>,
    codes: Vec<String>,
    // An arcade machine's switches, and how often it was restarted.
    dips: Vec<(String, String, Vec<String>)>,
    resets: usize,
    // How many frames each of the game's pictures stays, 0: untold.
    picture_stays: u32,
}
struct CoreFixture {
    frame: u32,
    // Deliberately omitted from serialize(): rollback requires the sidecar.
    mixer: i16,
    captured_mixer: i16,
    pcm: Vec<i16>,
    pixels: Vec<u8>,
    failure: Failure,
    calls: Arc<Mutex<Calls>>,
    port2: u16,
    // What the controls do, told from the first frame on.
    names: Vec<slot_retro::InputName>,
    // The cartridge's save, left out of serialize() as an N64's is.
    cartridge: Vec<u8>,
}
impl CoreFixture {
    fn step(&mut self) {
        self.frame += 1;
        self.mixer += 1;
        self.cartridge = vec![self.frame as u8];
        self.pcm.extend_from_slice(&[self.mixer, self.mixer]);
        self.pixels = self.frame.to_le_bytes().to_vec();
    }
}
impl RetroCore for CoreFixture {
    fn load(&mut self, _: &Path) -> Result<(), CoreError> {
        Ok(())
    }
    fn run_frame(&mut self, _: ButtonMask) {
        let mut calls = self.calls.lock().unwrap();
        calls.real += 1;
        let shown = !calls.hidden;
        calls.drawn.push(shown);
        calls.port2_real.push(self.port2);
        drop(calls);
        self.step();
    }
    fn set_hidden(&mut self, hidden: bool) { self.calls.lock().unwrap().hidden = hidden; }
    fn run_speculative_frame(&mut self, input: ButtonMask) {
        let mut calls = self.calls.lock().unwrap();
        calls.predicted.push(input.0);
        calls.port2_predicted.push(self.port2);
        drop(calls);
        self.step();
    }
    fn set_port2(&mut self, input: ButtonMask) {
        self.port2 = input.0;
    }
    fn set_analog(&mut self, port: usize, axes: [i16; 4]) {
        if port == 1 { self.calls.lock().unwrap().analog2 = axes; }
        if port == 3 { self.calls.lock().unwrap().analog4 = axes; }
    }
    fn set_ports34(&mut self, input: [ButtonMask; 2]) {
        self.calls.lock().unwrap().ports34 = input.map(|mask| mask.0);
    }
    fn set_option(&mut self, key: &str, value: &str) {
        self.calls.lock().unwrap().options.insert(key.into(), value.into());
    }
    fn set_cheats(&mut self, codes: &[String]) { self.calls.lock().unwrap().codes = codes.to_vec(); }
    fn input_names(&self) -> &[slot_retro::InputName] { if self.frame == 0 { &[] } else { &self.names } }
    fn dip_switches(&self) -> Vec<(String, String, Vec<String>)> { self.calls.lock().unwrap().dips.clone() }
    fn reset(&mut self) {
        self.calls.lock().unwrap().resets += 1;
        self.frame = 0;
    }
    fn graphics_lost(&mut self) -> bool {
        self.calls.lock().unwrap().graphics_lost += 1;
        true
    }
    fn shut_down(&self) -> bool {
        self.calls.lock().unwrap().shut_down
    }
    fn shown_picture(&self) -> Option<(u32, u32)> {
        let stays = self.calls.lock().unwrap().picture_stays;
        (stays > 0).then(|| (0x38FA80 + self.frame / stays % 3 * 0x25800, 640))
    }
    fn video_xrgb8888(&self) -> &[u8] {
        &self.pixels
    }
    fn take_audio(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.pcm)
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        if self.failure == Failure::Snapshot {
            return Err(CoreError::State("snapshot".into()));
        }
        Ok(self.frame.to_le_bytes().to_vec())
    }
    fn unserialize(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        if self.failure == Failure::StateRestore {
            return Err(CoreError::State("rollback".into()));
        }
        self.frame = u32::from_le_bytes(bytes.try_into().unwrap());
        Ok(())
    }
    fn capture_speculative_audio(&mut self) -> Result<(), CoreError> {
        if self.failure == Failure::AudioCapture {
            return Err(CoreError::State("audio capture".into()));
        }
        self.captured_mixer = self.mixer;
        Ok(())
    }
    fn restore_speculative_audio(&mut self) -> Result<(), CoreError> {
        if self.failure == Failure::AudioRestore {
            return Err(CoreError::State("audio rollback".into()));
        }
        self.mixer = self.captured_mixer;
        Ok(())
    }
    // As gpSP's ring: the mixer kept beside each Preemptive Frames state.
    fn capture_audio_sidecar(&mut self, out: &mut Vec<u8>) -> Result<bool, CoreError> {
        out.clear();
        out.extend_from_slice(&self.mixer.to_le_bytes());
        Ok(true)
    }
    fn restore_audio_sidecar(&mut self, from: &[u8]) -> Result<(), CoreError> {
        self.mixer = i16::from_le_bytes(from.try_into().unwrap());
        Ok(())
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        panic!("must use verified battery accessor")
    }
    fn whole_battery(&self) -> Option<Vec<u8>> { Some(self.cartridge.clone()) }
    fn load_whole_battery(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.cartridge = data.to_vec();
        Ok(())
    }
    fn save_ram_verified(&self) -> Result<Option<Vec<u8>>, CoreError> {
        self.calls.lock().unwrap().battery += 1;
        Ok(Some(self.frame.to_le_bytes().to_vec()))
    }
    fn save_rtc(&self) -> Option<Vec<u8>> {
        Some((self.frame * 2).to_le_bytes().to_vec())
    }
    fn load_save_ram(&mut self, _: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }
    fn av_info(&self) -> AvInfo {
        AvInfo {
            fps: 59.728,
            sample_rate: 65536.0,
        }
    }
}

/// A game of `core` that does nothing, for the runtime's tests.
pub(crate) fn idle_game(root: &Path, core: Core) -> GameSession {
    let mut game = session(root, Failure::None).0;
    game.core_kind = core;
    game
}

/// The same with an arcade machine's settings, solo.
pub(crate) fn idle_machine(root: &Path) -> GameSession {
    let (mut game, calls) = session(root, Failure::None);
    game.core_kind = Core::FbNeo;
    game.cheat_file = Some(root.join("cheats.json"));
    calls.lock().unwrap().dips = machine_dips();
    game
}

fn machine_dips() -> Vec<(String, String, Vec<String>)> {
    [("Difficulty", ["Normal", "Easy", "Hard"]), ("Lives", ["3", "1", "5"])].into_iter()
        .map(|(name, values)| (format!("fbneo-dipswitch-1943-{name}"), name.into(), values.map(String::from).to_vec()))
        .collect()
}

fn session(root: &Path, failure: Failure) -> (GameSession, Arc<Mutex<Calls>>) {
    let calls = Arc::new(Mutex::new(Calls::default()));
    let core = Box::new(CoreFixture {
        frame: 0,
        mixer: 0,
        captured_mixer: 0,
        pcm: vec![],
        pixels: vec![0; 4],
        failure,
        calls: calls.clone(),
        port2: 0,
        names: [(13, "Accelerator"), (12, "Brake"), (11, "Gear Shift")].map(|(id, name)|
            slot_retro::InputName { stick: false, index: 0, id, name: name.into() }).into(),
        cartridge: vec![0],
    });
    let session = GameSession {
            steady: None, ff_music: None,
        resume_refused: false,
        core,
        link: None,
        game_link: None,
        link_touched: false,
        home_netplay: None,
        link_peer_bios: false,
        linked_boot: None,
        gpsp_serial: "auto",
        rom_path: root.join("test.gba"),
        rom_stem: "test".into(),
        save: root.join("test.srm"),
        rtc: root.join("test.rtc"),
        manual_export_prefix: root.join("manual"),
        state: root.join("test.state"),
        retroarch_export: root.join("test.export"),
        stale_state: None,
        opening_battery: None,
        gambatte_legacy_export: false,
        ring: StateRing::new(root, Platform::Gba, Core::Mgba, "test"),
        rewind: RewindThread::spawn(REWIND_BYTES),
        rewind_frames: 0,
        frame_count: 0,
        full_pad: false,
        upright: false, square_listed: false, colour: false,
        second_player: false, ports34: [0; 2], n64_dpads: Default::default(), stick_ways: Default::default(), n64_netplay: false, speed: Default::default(),
        port2: 0,
        arcade_pad: None, arcade: false,
        layouts: [None, None],
        blending: None,
        slot_blending: crate::frame_blend::Mode::Off, jumped: false, hide_next: false,
        runahead_video: vec![],
        runahead_size: (0, 0),
        runahead_whole: (0, 0),
        shape_seen: PictureShape::default(),
        runahead_state: vec![],
        runahead_unavailable: false,
        runahead_rollback_failed: false,
        runahead_discard_confirm: false,
        runahead_probe: RunaheadProbe::default(),
        runahead_secondary_spec: None,
        runahead_secondary: None,
        runahead_secondary_unavailable: false,
        preempt: crate::preemptive::Preempt::default(),
        last_step_timings: FrameStepTimings::default(),
        mgba_flash_runahead_guard: false,
        kept_flash_save: false,
        sma4_runahead_guard: false,
        solar: None,
        motion: false,
        sun_luminance: None,
        sun_auto_minutes: None,
        palette_live: false,
        core_kind: Core::Mgba, core_runahead: 0,
        pending_undo: None, manual_write: None, machine_file: root.join("test.machine.json"), machine: Default::default(), machine_changed: false, cheat_file: None, cheats: Vec::new(), built_in_codes: Vec::new(),
        n64_known: slot_store::n64::Widescreen::None, n64_wide_while: None, n64_scenery: None, n64_sixty_fps: None, n64_sixty_on: false, n64_texture_pack: None, n64_textures_on: false, n64_wide: false, n64_wide_hint: None, transfer_pak: None, n64_rumbles: false, n64_paks: None,
        last_sram: Instant::now(),
        battery_writer: None,
        sample_rate: 65536,
        fps: 59.728,
        _pico8_saves: None,
        save_parts: String::new(),
    };
    (session, calls)
}

#[test]
fn a_paused_n64_game_shows_its_new_picture_and_has_not_moved() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.core_kind = Core::Mupen64PlusNext;
    // As game/open.rs opens it: no Run-Ahead, which kept the old picture
    // under the menu (3.5.0-textures31, Odin 3).
    game.runahead_unavailable = true;
    for _ in 0..3 { game.core.run_frame(ButtonMask(0)); }
    let mut mixed = 0;
    assert!(game.redraw_paused(|_, _| mixed += 1));
    // Long enough for a game at 20 pictures a second, only the last shown.
    assert_eq!(calls.lock().unwrap().predicted, [0; PAUSED_REDRAW_FRAMES_N64]);
    assert_eq!(mixed, 1);
    assert_eq!(game.frame(), 11u32.to_le_bytes(), "the new picture stays in view");
    // The game, its sound and the cartridge's save are where they were.
    assert_eq!(game.core.serialize().unwrap(), 3u32.to_le_bytes());
    assert_eq!(game.core.whole_battery(), Some(vec![3]));
}

/// 3.5.0-textures32 on the Odin 3: Super Mario 64's title, 20 pictures a
/// second, kept its backdrop short of both sides under the menu when
/// Widescreen was turned on: 8 frames were too few of its pictures.
#[test]
fn a_slow_n64_screen_has_its_whole_new_picture_under_the_menu() {
    for (stays, frames) in [(1, 8), (2, 9), (3, 14), (4, 15), (1000, PAUSED_REDRAW_LONGEST)] {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), Failure::None);
        game.core_kind = Core::Mupen64PlusNext;
        calls.lock().unwrap().picture_stays = stays;
        for _ in 0..3 { game.core.run_frame(ButtonMask(0)); }
        let mut mixed = 0;
        assert!(game.redraw_paused(|_, _| mixed += 1));
        let ran = calls.lock().unwrap().predicted.len();
        assert_eq!(ran, frames, "a new picture every {stays} frames");
        assert!(stays > 4 || (3 + ran as u32) / stays - 3 / stays >= 4, "the fourth new picture is in view");
        assert_eq!(mixed, 1);
        assert_eq!(game.core.serialize().unwrap(), 3u32.to_le_bytes(), "the game has not moved");
    }
}

#[test]
fn outrun_accelerates_with_r2_from_its_first_frame_on() {
    // FinalBurn Neo names a game's controls in its first frame: asked as the
    // game opened, OutRun had no pedals and R2 was Fast Forward (2026-12-31).
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    let controls = crate::controls::Controls::default();
    game.set_layouts([0, 1].map(|port| controls.resolve("arcade", None, port, crate::controls::XyRole::BA)));
    game.arcade = true;
    assert!(!game.pedals());
    assert!(game.advance(0, false, false));
    assert!(game.pedals());
    assert!(game.plays_trigger(crate::controls::bit::R2) && game.plays_trigger(crate::controls::bit::L2));
    // Any other system's game keeps R2 for Fast Forward.
    let (mut game, _) = session(root.path(), Failure::None);
    assert!(game.advance(0, false, false));
    assert!(!game.pedals());
}

#[test]
fn an_arcade_machine_plays_harder_once_told_and_restarted() {
    let root = tempfile::tempdir().unwrap();
    let mut game = idle_machine(root.path());
    let difficulty = game.machine_switches().remove(0);
    assert_eq!(game.machine_value(&difficulty), "Normal");
    assert!(!game.machine_changed() && !game.machine_chosen());
    game.step_machine(&difficulty, true).unwrap();
    assert_eq!(game.machine_value(&difficulty), "Hard");
    assert_eq!(crate::machine::load(&game.machine_file)[&difficulty.key], "Hard", "kept for its next start");
    game.core.run_frame(ButtonMask(0));
    assert!(game.machine_changed());
    game.restart_machine().unwrap();
    assert!(!game.machine_changed() && game.machine_chosen());
    assert_eq!(game.core.serialize().unwrap(), 0u32.to_le_bytes(), "the game starts over");
    // The moment left comes back with Undo.
    game.undo_manual().unwrap();
    assert_eq!(game.core.serialize().unwrap(), 1u32.to_le_bytes());
    // Back to how it came: nothing kept.
    game.step_machine(&difficulty, false).unwrap();
    assert!(!game.machine_chosen() && !game.machine_file.exists());
}

#[test]
fn two_arcade_machines_played_together_are_as_they_came() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.cheat_file = Some(root.path().join("cheats.json"));
    calls.lock().unwrap().dips = machine_dips();
    let lives = game.machine_switches().remove(1);
    game.step_machine(&lives, true).unwrap();
    let on = || calls.lock().unwrap().options[&lives.key].clone();
    assert_eq!(on(), "5");
    game.set_machine_switches(false);
    assert_eq!(on(), "3");
    game.set_machine_switches(true);
    assert_eq!(on(), "5");
    // The page itself is solo's.
    game.cheat_file = None;
    assert!(game.machine_switches().is_empty());
}

#[test]
fn widescreen_60_fps_and_resolution_change_in_a_running_n64_game() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.core_kind = Core::Mupen64PlusNext;
    game.cheat_file = Some(root.path().join("cheats.json"));
    game.n64_known = slot_store::n64::Widescreen::Code("81000000 3FE3");
    game.n64_sixty_fps = Some("80000001 0001");
    let own = |code: &str| format!("{}{code}", slot_retro::OWN_CODE);
    let option = |key: &str| calls.lock().unwrap().options.get(&format!("mupen64plus-{key}")).cloned().unwrap();
    let mut extras = crate::settings::CoreExtras { n64_widescreen: true, n64_sixty_fps: true,
        n64_resolution: Some(1), ..Default::default() };
    assert!(game.apply_n64_picture(extras));
    assert!(game.n64_wide);
    assert_ne!(option("aspect"), "4:3");
    assert_eq!(option("CountPerOp"), "1");
    assert_eq!(calls.lock().unwrap().codes.len(), 2);
    // Overclock changed meanwhile: the picture stays wide, 60 FPS keeps its speed.
    extras.overclock = Some(200);
    game.apply_core_extras(extras, Platform::N64);
    assert_ne!(option("aspect"), "4:3", "not back to 4:3 by another setting");
    assert_eq!((option("CountPerOp"), option("CountPerOpDenomPot")), ("1".into(), "0".into()));
    extras.n64_widescreen = false;
    extras.n64_resolution = Some(2);
    assert!(game.apply_n64_picture(extras));
    assert!(!game.n64_wide);
    assert_eq!((option("aspect"), option("43screensize")), ("4:3".into(), "960x720".into()));
    assert_eq!(calls.lock().unwrap().codes, [own("80000001 0001")], "60 FPS alone");
    extras.n64_sixty_fps = false;
    assert!(game.apply_n64_picture(extras));
    assert!(calls.lock().unwrap().codes.is_empty());
    assert_eq!((option("CountPerOp"), option("CountPerOpDenomPot")), ("0".into(), "1".into()), "Overclock's again");
    // Its HD texture pack, off then on.
    game.n64_texture_pack = Some(super::n64::TexturePack { streamed: true, other_palettes: false });
    game.n64_textures_on = true;
    extras.n64_textures = false;
    assert!(game.apply_n64_picture(extras));
    assert_eq!(option("txHiresEnable"), "False");
    extras.n64_textures = true;
    assert!(game.apply_n64_picture(extras));
    assert_eq!((option("txHiresEnable"), option("EnableEnhancedHighResStorage")), ("True".into(), "True".into()));
    // ParaLLEl N64's picture too.
    game.core_kind = Core::ParallelN64;
    extras.n64_widescreen = true;
    let hack = || calls.lock().unwrap().options.get("parallel-n64-gliden64-viewport-hack").cloned().unwrap();
    assert!(game.apply_n64_picture(extras));
    assert!(hack().starts_with("stretched "));
    extras.n64_widescreen = false;
    assert!(game.apply_n64_picture(extras));
    assert_eq!(hack(), "disabled");
}

#[test]
fn a_game_that_sets_its_sound_rate_once_it_plays_is_heard_whole() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    // ParaLLEl N64 opens every game at 32040 Hz until the game says its own.
    game.sample_rate = 32_040;
    game.follow_sample_rate();
    assert_eq!(game.sample_rate, 65_536, "the core's rate, the sound resampled from it");
}

#[test]
fn runahead_0_1_2_preserve_real_state_audio_and_battery_while_showing_future_video() {
    for frames in 0..=2 {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), Failure::None);
        for real in 1..=90u32 {
            assert!(game.advance(ButtonMask::X, true, false));
            assert_eq!(
                game.take_audio(),
                vec![real as i16; 2],
                "only real audio at RA={frames}"
            );
            game.prepare_runahead(ButtonMask::X, true, frames);
            assert_eq!(game.frame(), (real + u32::from(frames)).to_le_bytes());
            assert_eq!(game.core.serialize().unwrap(), real.to_le_bytes());
            assert!(
                game.take_audio().is_empty(),
                "predicted PCM must not escape"
            );
            let battery = game.periodic_battery_snapshot().unwrap();
            assert_eq!(battery.ram.unwrap(), real.to_le_bytes());
            assert_eq!(battery.rtc.unwrap(), (real * 2).to_le_bytes());
        }
        let calls = calls.lock().unwrap();
        assert_eq!(calls.real, 90);
        assert_eq!(calls.predicted.len(), 90 * usize::from(frames));
    }
}

#[test]
fn runahead_predicts_each_future_turbo_phase_across_the_three_frame_boundary() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    for _ in 0..2 {
        game.advance(ButtonMask::X, true, false);
        game.take_audio();
    }
    game.prepare_runahead(ButtonMask::X, true, 2);
    assert_eq!(calls.lock().unwrap().predicted, vec![ButtonMask::A, 0]);
    game.prepare_runahead(ButtonMask::X | ButtonMask::Y, false, 2);
    assert_eq!(
        &calls.lock().unwrap().predicted[2..],
        &[ButtonMask::A | ButtonMask::B; 2]
    );
}

#[test]
fn runahead_rollback_failure_freezes_session_and_preserves_every_disk_checkpoint() {
    for failure in [Failure::StateRestore, Failure::AudioRestore] {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), failure);
        let checkpoints = [
            game.save.clone(),
            game.rtc.clone(),
            game.state.clone(),
            game.retroarch_export.clone(),
        ];
        for path in &checkpoints {
            std::fs::write(path, b"previous valid checkpoint").unwrap();
        }
        game.advance(0, true, false);
        game.take_audio();
        game.prepare_runahead(0, true, 2);
        assert!(game.runahead_rollback_failed());
        assert!(game.runahead_video.is_empty());
        assert!(!game.advance(0, true, false));
        assert!(!game.rewind_step());
        assert!(game.periodic_battery_snapshot().is_err());
        assert!(game.save_for_eject(true).is_err());
        assert!(!game.save(true));
        assert!(game.save_manual(|_| {}).is_err());
        assert!(!game.confirm_rollback_discard());
        assert!(game.confirm_rollback_discard());
        assert_eq!(calls.lock().unwrap().real, 1);
        assert_eq!(calls.lock().unwrap().battery, 0);
        drop(game);
        for path in checkpoints {
            assert_eq!(std::fs::read(path).unwrap(), b"previous valid checkpoint");
        }
    }
}

#[test]
fn runahead_snapshot_failure_disables_prediction_but_keeps_real_gameplay() {
    for failure in [Failure::Snapshot, Failure::AudioCapture] {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), failure);
        game.prepare_runahead(0, true, 2);
        assert!(!game.runahead_supported());
        assert!(!game.runahead_rollback_failed());
        assert!(calls.lock().unwrap().predicted.is_empty());
        assert!(game.advance(0, true, false));
        assert_eq!(game.take_audio(), vec![1; 2]);
    }
}

#[test]
fn runahead_respects_flash_sma4_and_multiplayer_guards() {
    for guard in 0..4 {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), Failure::None);
        match guard {
            0 => game.mgba_flash_runahead_guard = true,
            1 => game.sma4_runahead_guard = true,
            2 => game.link_touched = true,
            _ => game.linked_boot = Some(Role::Host),
        }
        assert!(!game.runahead_supported());
        game.prepare_runahead(ButtonMask::A, true, 2);
        assert!(calls.lock().unwrap().predicted.is_empty());
        assert_eq!(game.core.serialize().unwrap(), 0u32.to_le_bytes());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn real_egl_recovery_keeps_runahead_session_and_rollback_quarantine() {
    for failure in [Failure::None, Failure::StateRestore] {
        for frames in 0..=2 {
            let root = tempfile::tempdir().unwrap();
            let (mut game, calls) = session(root.path(), failure);
            game.advance(ButtonMask::A, false, false);
            game.take_audio();
            game.prepare_runahead(ButtonMask::A, false, frames);
            let state = game.core.serialize().unwrap();
            let video = game.frame().to_vec();
            let quarantined = game.runahead_rollback_failed;
            let core_address = &*game.core as *const dyn RetroCore as *const ();
            let real = calls.lock().unwrap().real;
            let predicted = calls.lock().unwrap().predicted.len();
            let battery = calls.lock().unwrap().battery;
            // Safety gates must survive independently of context recreation.
            game.mgba_flash_runahead_guard = true;
            game.sma4_runahead_guard = true;
            let mut game = crate::runtime::exercise_session_graphics_recovery(game);
            assert_eq!(&*game.core as *const dyn RetroCore as *const (), core_address);
            // The recovery that failed, then the one that worked.
            assert_eq!(calls.lock().unwrap().graphics_lost, 2);
            assert_eq!(game.core.serialize().unwrap(), state);
            assert_eq!(game.frame(), video);
            assert_eq!(game.runahead_rollback_failed, quarantined);
            assert!(game.mgba_flash_runahead_guard && game.sma4_runahead_guard);
            assert_eq!(calls.lock().unwrap().real, real);
            assert_eq!(calls.lock().unwrap().predicted.len(), predicted);
            assert_eq!(calls.lock().unwrap().battery, battery);
            if quarantined {
                assert!(!game.advance(ButtonMask::A, false, false));
                assert!(!game.save(true));
                assert!(!game.save.exists());
            }
        }
    }
}

fn prediction_copy(failure: Failure) -> (Box<dyn RetroCore>, Arc<Mutex<Calls>>) {
    let calls = Arc::new(Mutex::new(Calls::default()));
    (Box::new(CoreFixture {
        frame: 0, mixer: 0, captured_mixer: 0, pcm: vec![], pixels: vec![0; 4],
        failure, calls: calls.clone(), port2: 0, names: vec![], cartridge: vec![0],
    }), calls)
}

#[test]
fn second_instance_predicts_on_the_copy_and_never_rewinds_the_real_core() {
    for frames in 1..=2u8 {
        let root = tempfile::tempdir().unwrap();
        // The real core cannot even capture speculative audio: the
        // single-instance path would refuse, second instance does not need it.
        let (mut game, real_calls) = session(root.path(), Failure::AudioCapture);
        let (copy, copy_calls) = prediction_copy(Failure::None);
        game.runahead_secondary = Some(copy);
        for real in 1..=90u32 {
            assert!(game.advance(ButtonMask::A, false, false));
            // The real mixer is never rolled back: audio stays continuous.
            assert_eq!(game.take_audio(), vec![real as i16; 2]);
            game.prepare_runahead(ButtonMask::A, false, frames);
            assert_eq!(game.frame(), (real + u32::from(frames)).to_le_bytes());
            assert_eq!(game.core.serialize().unwrap(), real.to_le_bytes());
            assert!(game.take_audio().is_empty());
        }
        assert!(real_calls.lock().unwrap().predicted.is_empty());
        assert_eq!(real_calls.lock().unwrap().real, 90);
        assert_eq!(copy_calls.lock().unwrap().predicted.len(), 90 * usize::from(frames));
        assert_eq!(copy_calls.lock().unwrap().real, 0);
        let probe = game.take_runahead_probe();
        assert_eq!(probe.second_instance_calls, 90);
        assert_eq!(probe.failures, 0);
        assert!(!game.runahead_rollback_failed);
    }
}

#[test]
fn second_instance_failure_drops_only_the_copy_and_falls_back_to_single_instance() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, real_calls) = session(root.path(), Failure::None);
    let (copy, _) = prediction_copy(Failure::StateRestore);
    game.runahead_secondary = Some(copy);
    assert!(game.advance(ButtonMask::A, false, false));
    game.take_audio();
    game.prepare_runahead(ButtonMask::A, false, 1);
    assert!(game.runahead_secondary.is_none());
    assert!(game.runahead_secondary_unavailable);
    assert!(!game.runahead_rollback_failed);
    // Same call fell back to the single-instance prediction on the real core.
    assert_eq!(real_calls.lock().unwrap().predicted.len(), 1);
    assert_eq!(game.frame(), 2u32.to_le_bytes());
    assert_eq!(game.core.serialize().unwrap(), 1u32.to_le_bytes());
    assert!(game.advance(ButtonMask::A, false, false));
    assert_eq!(game.take_audio(), vec![2; 2]);
}

#[test]
fn second_instance_respects_existing_guards_and_never_boots_without_a_spec() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    let (copy, copy_calls) = prediction_copy(Failure::None);
    game.runahead_secondary = Some(copy);
    game.sma4_runahead_guard = true;
    game.advance(ButtonMask::A, false, false);
    game.prepare_runahead(ButtonMask::A, false, 2);
    assert!(copy_calls.lock().unwrap().predicted.is_empty());
    // No spec (tests, linked boots): the copy is never booted.
    let (mut solo, calls) = session(root.path(), Failure::None);
    solo.advance(ButtonMask::A, false, false);
    solo.prepare_runahead(ButtonMask::A, false, 1);
    assert!(solo.runahead_secondary.is_none() && solo.runahead_secondary_unavailable);
    assert_eq!(calls.lock().unwrap().predicted.len(), 1);
}

#[test]
fn preemptive_frames_replay_the_window_only_when_the_buttons_change() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.set_preemptive_frames(2);
    for real in 1..=10u32 {
        assert!(game.advance(0, false, false));
        assert_eq!(game.take_audio(), vec![real as i16; 2]);
    }
    assert!(calls.lock().unwrap().predicted.is_empty(), "steady buttons never roll back");
    // A pressed on frame 11: frames 9 and 10 are replayed with A first.
    assert!(game.advance(ButtonMask::A, false, false));
    assert_eq!(calls.lock().unwrap().predicted, vec![ButtonMask::A; 2]);
    assert_eq!(game.core.serialize().unwrap(), 11u32.to_le_bytes());
    assert_eq!(game.frame(), 11u32.to_le_bytes(), "the real picture is shown");
    // Only the real frame's audio comes out, from the new timeline's mixer:
    // the one kept with frame 9's state, then frames 9 and 10 replayed. The
    // sound goes on where it was (gpSP lost its ring here: a cut).
    assert_eq!(game.take_audio(), vec![11; 2], "replayed audio is dropped, the mixer goes on");
    for _ in 0..5 {
        assert!(game.advance(ButtonMask::A, false, false));
        game.take_audio();
    }
    assert_eq!(calls.lock().unwrap().predicted.len(), 2, "holding A replays nothing");
    let probe = game.take_runahead_probe();
    assert_eq!(probe.preemptive_rollbacks, 1);
    assert_eq!(probe.calls, 16, "one snapshot per real frame");
    assert_eq!(calls.lock().unwrap().real, 16);
}

#[test]
fn preemptive_frames_replay_each_frame_with_its_own_turbo_phase() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.set_preemptive_frames(2);
    for _ in 0..4 {
        game.advance(0, false, false);
        game.take_audio();
    }
    game.advance(ButtonMask::X, true, false);
    let expected: Vec<u16> = (2..4u32)
        .map(|frame| xy_buttons(ButtonMask(ButtonMask::X), true, frame).0)
        .collect();
    assert_eq!(calls.lock().unwrap().predicted, expected);
}

#[test]
fn preemptive_frames_fail_closed_on_a_broken_rollback_and_stop_on_snapshot_errors() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::StateRestore);
    game.set_preemptive_frames(1);
    assert!(game.advance(0, false, false));
    assert!(!game.advance(ButtonMask::A, false, false));
    assert!(game.runahead_rollback_failed());
    assert!(!game.advance(ButtonMask::A, false, false));
    assert!(!game.save(true));
    assert_eq!(calls.lock().unwrap().real, 1);

    {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), Failure::Snapshot);
        game.set_preemptive_frames(2);
        for buttons in [0, 0, 0, ButtonMask::A, 0, ButtonMask::B] {
            assert!(game.advance(buttons, false, false));
        }
        assert!(!game.runahead_rollback_failed());
        assert!(!game.runahead_supported());
        assert!(calls.lock().unwrap().predicted.is_empty());
        assert_eq!(calls.lock().unwrap().real, 6);
    }
}

#[test]
fn preemptive_frames_respect_the_runahead_guards() {
    for guard in 0..3 {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), Failure::None);
        match guard {
            0 => game.mgba_flash_runahead_guard = true,
            1 => game.sma4_runahead_guard = true,
            _ => game.link_touched = true,
        }
        game.set_preemptive_frames(2);
        for buttons in [0, 0, 0, ButtonMask::A] { game.advance(buttons, false, false); }
        assert!(calls.lock().unwrap().predicted.is_empty());
    }
}

#[test]
fn pokemon_flash_guard_saves_a_new_game_but_protects_a_complete_save() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    game.mgba_flash_runahead_guard = true;
    // Never saved in-game: nothing on disk to protect, Save & Eject works.
    assert_eq!(game.save_for_eject(false), Ok(true));
    let mut complete = vec![0u8; 128 * 1024];
    for i in 0..14usize {
        let s = &mut complete[i * 4096..(i + 1) * 4096];
        s[0xFF4..0xFF6].copy_from_slice(&(i as u16).to_le_bytes());
        s[0xFF8..0xFFC].copy_from_slice(&0x0801_2025u32.to_le_bytes());
        s[0xFFC..0x1000].copy_from_slice(&7u32.to_le_bytes());
    }
    std::fs::write(&game.save, &complete).unwrap();
    // An incomplete image must never replace a complete in-game save,
    // and the cart still ejects (issue #103).
    assert!(game.save_for_eject(false).is_ok());
    assert_eq!(std::fs::read(&game.save).unwrap(), complete);
}

#[test]
fn ejecting_without_a_state_after_saving_in_game_retires_the_older_auto_state() {
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("test.mgba.state-stale.once");
    let (mut game, _) = session(root.path(), Failure::None);
    game.stale_state = Some(marker.clone());
    game.opening_battery = Some(battery_hash(&0u32.to_le_bytes()));
    // Played without saving in-game: the auto-state is still the newest.
    assert_eq!(game.save_for_eject(false), Ok(true));
    assert!(!marker.exists());
    // Saved in-game (the battery moved on), ejected without a state.
    assert!(game.advance(ButtonMask::X, true, false));
    assert_eq!(game.save_for_eject(false), Ok(true));
    assert!(marker.exists());
}

#[test]
fn a_game_that_shut_itself_down_starts_afresh_next_time() {
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("test.mgba.state-stale.once");
    let (mut game, calls) = session(root.path(), Failure::None);
    game.stale_state = Some(marker.clone());
    assert!(game.advance(ButtonMask::A, false, false));
    assert!(!game.shut_down());
    calls.lock().unwrap().shut_down = true;
    assert!(game.shut_down());
    // No state of it is taken, even with Auto Save on Eject.
    assert_eq!(game.save_for_eject(true), Ok(true));
    assert!(marker.exists());
    assert!(!game.state.exists());
}

#[test]
fn a_save_state_on_eject_keeps_the_auto_state_current() {
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("test.mgba.state-stale.once");
    let (mut game, _) = session(root.path(), Failure::None);
    game.stale_state = Some(marker.clone());
    game.opening_battery = Some(battery_hash(&0u32.to_le_bytes()));
    assert!(game.advance(ButtonMask::X, true, false));
    // A state written with this battery: nothing is stale afterwards.
    assert_eq!(game.save_for_eject(true), Ok(true));
    assert_eq!(game.save_for_eject(false), Ok(true));
    assert!(!marker.exists());
}

#[test]
fn a_second_local_player_reaches_real_predicted_and_replayed_frames() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    // A Super Nintendo game: full pad, a second player.
    game.full_pad = true;
    game.second_player = true;
    game.set_port2(ButtonMask::B);
    assert!(game.advance(ButtonMask::A, false, false));
    game.prepare_runahead(ButtonMask::A, false, 2);
    {
        let calls = calls.lock().unwrap();
        assert_eq!(calls.port2_real, vec![ButtonMask::B]);
        assert_eq!(calls.port2_predicted, vec![ButtonMask::B; 2]);
    }
    // Preemptive Frames replays the window when only port 2 changed.
    game.set_preemptive_frames(2);
    for _ in 0..3 { assert!(game.advance(ButtonMask::A, false, false)); }
    let replays_before = calls.lock().unwrap().port2_predicted.len();
    game.set_port2(ButtonMask::Y);
    assert!(game.advance(ButtonMask::A, false, false));
    let calls = calls.lock().unwrap();
    assert_eq!(&calls.port2_predicted[replays_before..], &[ButtonMask::Y; 2],
        "the window was replayed with the new port 2");
    assert_eq!(calls.port2_real.last(), Some(&ButtonMask::Y));
}

#[test]
fn a_game_boy_game_never_sees_port_2() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.set_port2(ButtonMask::B);
    assert!(game.advance(ButtonMask::A, false, false));
    assert_eq!(calls.lock().unwrap().port2_real, vec![0]);
}

#[test]
fn a_pokemon_game_never_saved_in_asks_for_a_save_before_a_link() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    game.core_kind = Core::Mgba;
    assert!(!game.needs_a_first_save_to_link(), "other games link without a save");
    game.mgba_flash_runahead_guard = true;
    assert!(game.needs_a_first_save_to_link());
    assert!(game.preserve_solo_for_link().is_err(), "the link itself still refuses it");
}

#[test]
fn empty_pokemon_flash_never_blocks_save_and_eject() {
    // Issue #103: a save state from before the first in-game save holds an
    // empty Flash. Save & Eject must still eject, keeping the save on disk.
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    game.mgba_flash_runahead_guard = true;
    let mut disk = vec![0u8; 128 * 1024];
    for i in 0..14usize {
        let s = &mut disk[i * 4096..(i + 1) * 4096];
        s[0xFF4..0xFF6].copy_from_slice(&(i as u16).to_le_bytes());
        s[0xFF8..0xFFC].copy_from_slice(&0x0801_2025u32.to_le_bytes());
        s[0xFFC..0x1000].copy_from_slice(&7u32.to_le_bytes());
    }
    assert_eq!(pokemon_flash_complete_bank_count(&disk), 1);
    std::fs::write(&game.save, &disk).unwrap();
    assert!(game.save_for_eject(true).is_ok());
    assert_eq!(std::fs::read(&game.save).unwrap(), disk, "the in-game save on disk is kept");
    assert!(game.state.exists(), "the auto-state is still written");
    assert!(game.take_kept_flash_save());
    assert!(!game.take_kept_flash_save());
}

#[test]
fn an_n64_second_player_moves_the_stick_and_plays_c_buttons_with_their_pad() {
    use crate::controls::bit;
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.core_kind = Core::Mupen64PlusNext;
    game.full_pad = true;
    game.second_player = true;
    // Their D-pad pushes their stick, not the N64's D-pad.
    game.set_port2(bit::RIGHT | bit::START);
    assert!(game.advance(0, false, false));
    {
        let calls = calls.lock().unwrap();
        assert_eq!(calls.port2_real.last(), Some(&bit::START));
        assert_eq!(calls.analog2, [0x7fff, 0, 0, 0]);
    }
    // R2 held: A is C right.
    game.set_port2(bit::Z | bit::A);
    assert!(game.advance(0, false, false));
    let calls = calls.lock().unwrap();
    assert_eq!(calls.port2_real.last(), Some(&0));
    assert_eq!(calls.analog2, [0, 0, 0x7fff, 0]);
}

#[test]
fn an_n64_player_plays_c_right_and_c_up_with_a_and_x_once_chosen() {
    use crate::controls::bit;
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.core_kind = Core::Mupen64PlusNext;
    game.full_pad = true;
    game.second_player = true;
    let mut controls = crate::controls::Controls::default();
    controls.cycle_ax(&crate::controls::Scope::System("n64"), 1, false);
    game.set_layouts([0, 1].map(|port| controls.resolve("n64", None, port, crate::controls::XyRole::BA)));
    // A while the D-pad pushes the stick: both reach the game.
    game.set_port2(bit::A | bit::RIGHT);
    assert!(game.advance(0, false, false));
    assert_eq!(calls.lock().unwrap().analog2, [0x7fff, 0, 0x7fff, 0]);
    game.set_port2(bit::X);
    assert!(game.advance(0, false, false));
    let calls = calls.lock().unwrap();
    assert_eq!(calls.analog2, [0, 0, 0, -0x7fff]);
    assert_eq!(calls.port2_real.last(), Some(&0), "no A nor B with them");
}

#[test]
fn a_stick_pushed_plays_the_button_controls_gave_it_and_preemptive_frames_see_it() {
    use crate::controls::{bit, Controls, Scope, Source, XyRole, RIGHT_STICK};
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.second_player = true;
    let mut controls = Controls::default();
    controls.map_console(&Scope::System("nes"), 1, 4, Source::Stick(RIGHT_STICK));
    game.set_layouts([0, 1].map(|port| controls.resolve("nes", None, port, XyRole::Off)));
    let still = game.both_ports(0);
    game.stick_ways[1] = 1 << RIGHT_STICK;
    assert_ne!(game.both_ports(0), still, "a button pressed");
    assert!(game.stick_plays(1, RIGHT_STICK) && !game.stick_plays(1, 0));
    assert!(game.advance(0, false, false));
    assert_eq!(calls.lock().unwrap().port2_real.last(), Some(&bit::A));
    // Its other directions play nothing: no button changed.
    game.stick_ways[1] = 1 << (RIGHT_STICK + 1);
    assert_eq!(game.both_ports(0), still);
    assert!(game.advance(0, false, false));
    assert_eq!(calls.lock().unwrap().port2_real.last(), Some(&0));
}

#[test]
fn an_n64_player_with_a_stick_has_the_n64_s_own_d_pad() {
    use crate::controls::bit;
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.core_kind = Core::Mupen64PlusNext;
    game.full_pad = true;
    game.second_player = true;
    game.set_stick_pads([false, true, false, false]);
    game.set_port2(bit::RIGHT | bit::START);
    assert!(game.advance(0, false, false));
    let calls = calls.lock().unwrap();
    assert_eq!(calls.port2_real.last(), Some(&(bit::RIGHT | bit::START)));
    assert_eq!(calls.analog2, [0; 4]);
    drop(calls);
    // Without a stick, as their Controls say: players 3 and 4 have Port 2's.
    let mut controls = crate::controls::Controls::default();
    controls.toggle_dpad(&crate::controls::Scope::System("n64"), 1, false);
    game.set_layouts([0, 1].map(|port| controls.resolve("n64", None, port, crate::controls::XyRole::BA)));
    game.set_stick_pads([false; 4]);
    assert_eq!(game.n64_dpads.map(|dpad| dpad.own), [false, true, true, true]);
    // With one, their Controls can give the D-pad the stick's work: the
    // left stick beside it still moves (the Nova's D-pad did nothing in
    // most games, Siham 2026-12-31).
    controls.toggle_dpad(&crate::controls::Scope::System("n64"), 0, true);
    game.set_layouts([0, 1].map(|port| controls.resolve("n64", None, port, crate::controls::XyRole::BA)));
    game.set_stick_pads([true; 4]);
    assert_eq!(game.n64_dpads.map(|dpad| dpad.own), [false, true, true, true]);
}

#[test]
fn n64_players_3_and_4_play_with_their_own_pads_but_not_in_other_games() {
    use crate::controls::bit;
    let root = tempfile::tempdir().unwrap();
    let (mut game, calls) = session(root.path(), Failure::None);
    game.full_pad = true;
    game.second_player = true;
    // Not an N64 game: nobody plays 3 and 4.
    game.set_ports34([bit::A, bit::B]);
    assert_eq!(game.ports34, [0; 2]);
    game.core_kind = Core::Mupen64PlusNext;
    game.set_ports34([bit::A, bit::DOWN | bit::START]);
    assert!(game.advance(0, false, false));
    let calls = calls.lock().unwrap();
    assert_eq!(calls.ports34, [bit::A, bit::START]);
    assert_eq!(calls.analog4, [0, 0x7fff, 0, 0], "player 4's D-pad pushes their stick");
}

#[test]
fn a_loaded_state_and_its_undo_start_frame_blending_afresh() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    assert!(game.advance(0, false, false));
    let stamp = game.save_manual(|_| {}).unwrap();
    assert!(!game.take_jump(), "saving leaves the picture where it is");
    assert!(game.advance(0, false, false));
    game.load_manual(&stamp).unwrap();
    assert!(game.take_jump());
    assert!(!game.take_jump(), "only the first picture after the jump");
    game.undo_manual().unwrap();
    assert!(game.take_jump());
}

/// The Nintendo 64 froze while its state was written (3.5.0). The storage is
/// held up here for as long as the game plays on.
#[test]
fn saving_a_state_never_stops_the_game_while_it_is_written() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    assert!(game.advance(0, false, false));
    let (hold, held) = std::sync::mpsc::channel::<()>();
    let (tell, told) = std::sync::mpsc::channel();
    let stamp = game.save_manual(move |written| {
        held.recv().unwrap();
        tell.send(written.map(str::to_owned).map_err(str::to_owned)).unwrap();
    }).unwrap();
    for _ in 0..30 { assert!(game.advance(0, false, false)); }
    assert!(told.try_recv().is_err(), "still being written");
    hold.send(()).unwrap();
    // What reads the states waits for it: the one just saved is there.
    assert_eq!(game.history().iter().map(|e| e.stamp.clone()).collect::<Vec<_>>(), [stamp.clone()]);
    assert_eq!(told.recv().unwrap(), Ok(stamp.clone()), "told once, with the files whole");
    assert!(root.path().join(format!("manual.{stamp}.rastate")).is_file(), "RetroArch's copy too");
    game.load_latest().unwrap();
}

/// Ten states are kept: undoing the eleventh brings the first one back,
/// even right after it was saved.
#[test]
fn undoing_a_save_at_once_brings_back_the_oldest_state() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    let mut stamps = Vec::new();
    for _ in 0..slot_store::RING_MAX {
        assert!(game.advance(0, false, false));
        stamps.push(game.save_manual(|_| {}).unwrap());
    }
    let last = game.save_manual(|_| {}).unwrap();
    assert_eq!(game.undo_manual().unwrap(), Some(last));
    let mut left: Vec<String> = game.history().into_iter().map(|e| e.stamp).collect();
    left.reverse();
    assert_eq!(left, stamps);
}

#[test]
fn a_state_that_could_not_be_written_is_said() {
    let root = tempfile::tempdir().unwrap();
    let (mut game, _) = session(root.path(), Failure::None);
    assert!(game.advance(0, false, false));
    // A folder where RetroArch's copy goes: nothing can be written there.
    game.manual_export_prefix = root.path().join("missing").join("manual");
    let (tell, told) = std::sync::mpsc::channel();
    game.save_manual(move |written| tell.send(written.is_err()).unwrap()).unwrap();
    assert!(told.recv().unwrap());
    assert_eq!(game.history().len(), 1, "slot.'s own is there all the same");
}

#[test]
fn only_cores_that_draw_apart_leave_out_the_frames_nobody_sees() {
    for (core, drawn) in [(Core::Snes9x, vec![false, true]), (Core::FbNeo, vec![false, true]),
        // Its games read flags set by the drawing.
        (Core::GenesisPlusGx, vec![true, true])] {
        let root = tempfile::tempdir().unwrap();
        let (mut game, calls) = session(root.path(), Failure::None);
        game.core_kind = core;
        game.hide_next(true);
        assert!(game.advance(0, false, false));
        // Hidden once: the next frame shows unless told otherwise.
        assert!(game.advance(0, false, false));
        assert_eq!(calls.lock().unwrap().drawn, drawn, "{core:?}");
    }
}
