use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

use slot_retro::{AvInfo, ButtonMask, CoreError, Link, RetroCore, Rumble};

use crate::{network, wake_evaluator, Control, Frame, InPlace, Service, QUEUE_SIZE, RAM_SIZE, COVERAGE_SIZE};

static NEXT_GAME: AtomicU64 = AtomicU64::new(1);

pub(crate) struct Tracked {
    core: Box<dyn RetroCore>,
    controls: mpsc::Sender<Control>,
    frames: mpsc::SyncSender<Frame>,
    wake: mpsc::SyncSender<()>,
    recycled: mpsc::Receiver<Vec<u8>>,
    recycle: mpsc::SyncSender<Vec<u8>>,
    enabled: Arc<AtomicBool>,
    current: Arc<AtomicU64>,
    generation: u64,
    sequence: u64,
    console: u32,
    timeline: u64,
    allocated: usize,
    in_place: InPlace,
    /// The last frame evaluated in place (sequence, timeline).
    in_place_last: Option<(u64, u64)>,
}

impl Tracked {
    pub fn new(core: Box<dyn RetroCore>, service: &Service, console: u32) -> Self {
        let (recycle, recycled) = mpsc::sync_channel(QUEUE_SIZE + 1);
        Self {
            core,
            controls: service.controls.clone(),
            frames: service.frames.clone(),
            wake: service.wake.clone(),
            recycled,
            recycle,
            enabled: service.enabled.clone(),
            current: service.current.clone(),
            generation: 0,
            sequence: 0,
            console,
            timeline: 0,
            allocated: 0,
            in_place: service.status.in_place.clone(),
            in_place_last: None,
        }
    }

    /// The N64's frame, evaluated here against the core's own RDRAM, as
    /// RetroArch and NX Redux do: no 8 MB copy, nothing queued. Only the
    /// achievements it earned go to the worker, which records them.
    fn evaluate_in_place(&mut self) {
        let slot = self.in_place.lock().unwrap();
        let Some(runtime) = slot.as_ref()
            .filter(|(generation, _)| *generation == self.generation)
            .map(|(_, runtime)| runtime.clone())
        else {
            // The set is still loading: tracking starts at a live frame.
            self.in_place_last = None;
            return;
        };
        drop(slot);
        // Mupen64Plus-Next sets up its RDRAM in its first frame.
        let ram = self.core.achievement_ram();
        if ram.is_empty() {
            self.in_place_last = None;
            return;
        }
        let mut runtime = runtime.lock().unwrap();
        // A loaded state, a rewind or a reset starts the hits over, as a
        // gap does for a copied console.
        if self.in_place_last.is_some_and(|(sequence, timeline)| {
            timeline != self.timeline || sequence + 1 != self.sequence
        }) {
            runtime.reset();
        }
        self.in_place_last = Some((self.sequence, self.timeline));
        let earned = runtime.frame_in_place(ram, self.console).to_vec();
        for id in &earned {
            runtime.deactivate(*id);
        }
        drop(runtime);
        if !earned.is_empty()
            && self.controls.send(Control::Earned(self.generation, earned, network::now())).is_ok()
        {
            wake_evaluator(&self.wake);
        }
    }

    fn snapshot(&mut self) {
        self.sequence += 1;
        if !self.enabled.load(Ordering::Acquire) {
            return;
        }
        if crate::evaluated_in_place(self.console) {
            return self.evaluate_in_place();
        }
        let mut ram = match self.recycled.try_recv() {
            Ok(ram) => ram,
            Err(_) if self.allocated < QUEUE_SIZE + 1 => {
                self.allocated += 1;
                vec![0; RAM_SIZE + COVERAGE_SIZE]
            }
            Err(_) => return,
        };
        let (snapshot, coverage) = ram.split_at_mut(RAM_SIZE);
        let valid = self.core.achievement_memory_for_console(snapshot, coverage, self.console);
        let frame = Frame {
            generation: self.generation,
            sequence: self.sequence,
            timeline: self.timeline,
            earned_at: network::now(),
            ram,
            valid,
            console: self.console,
            recycle: self.recycle.clone(),
        };
        // In particular, never use send(): HTTPS, fsync, or evaluation must not backpressure
        // gameplay. Sequence gaps reset the worker's hit/delta state before it proceeds.
        match self.frames.try_send(frame) {
            Ok(()) => wake_evaluator(&self.wake),
            Err(error) => {
                let (mpsc::TrySendError::Full(frame) | mpsc::TrySendError::Disconnected(frame)) = error;
                let _ = self.recycle.try_send(frame.ram);
            }
        }
    }
}

impl RetroCore for Tracked {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
        self.core.load(rom)?;
        self.generation = NEXT_GAME.fetch_add(1, Ordering::Relaxed);
        self.current.store(self.generation, Ordering::Release);
        if self.controls.send(Control::Load(network::Load {
            generation: self.generation,
            path: rom.to_path_buf(),
            console: self.console,
            core: self.core.identity()
                .and_then(|(name, version)| network::core_clause(&name, &version)),
        })).is_ok() {
            wake_evaluator(&self.wake);
        }
        Ok(())
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.core.run_frame(input);
        self.snapshot();
    }
    fn run_speculative_frame(&mut self, input: ButtonMask) {
        // Run-Ahead must never earn speculative RetroAchievements awards,
        // enqueue frames, or advance the persistent award journal.
        self.core.run_speculative_frame(input);
    }
    fn set_port2(&mut self, input: ButtonMask) {
        self.core.set_port2(input);
    }
    fn set_ports34(&mut self, input: [ButtonMask; 2]) {
        self.core.set_ports34(input);
    }
    fn set_analog(&mut self, port: usize, axes: [i16; 4]) {
        self.core.set_analog(port, axes);
    }
    fn input_names(&self) -> &[slot_retro::InputName] {
        self.core.input_names()
    }
    fn set_auto_crop(&mut self, on: bool) {
        self.core.set_auto_crop(on);
    }
    fn black_bars(&self) -> [u32; 4] {
        self.core.black_bars()
    }
    fn identity(&self) -> Option<(String, String)> {
        self.core.identity()
    }
    fn set_screen_fill(&mut self, shape: f32, stretched: bool) {
        self.core.set_screen_fill(shape, stretched);
    }
    fn set_border(&mut self, border: Option<[f32; 4]>, squashed: Option<f32>) {
        self.core.set_border(border, squashed);
    }
    fn set_gpu_video(&mut self, on: bool) {
        self.core.set_gpu_video(on);
    }
    fn gpu_video(&self) -> Option<slot_retro::hw_render::GpuPicture> {
        self.core.gpu_video()
    }
    fn graphics_lost(&mut self) -> bool {
        self.core.graphics_lost()
    }
    fn settle_video(&mut self) {
        self.core.settle_video();
    }
    fn shown_picture(&self) -> Option<(u32, u32)> {
        self.core.shown_picture()
    }
    fn link_step_fault(&self) -> bool {
        self.core.link_step_fault()
    }
    fn shut_down(&self) -> bool {
        self.core.shut_down()
    }
    fn whole_video_size(&self) -> (u32, u32) {
        self.core.whole_video_size()
    }
    fn set_pointer(&mut self, x: i16, y: i16, pressed: bool) {
        self.core.set_pointer(x, y, pressed);
    }
    fn set_throttle(&mut self, throttle: slot_retro::Throttle) {
        self.core.set_throttle(throttle);
    }
    fn read_memory(&self, address: u32, out: &mut [u8]) -> bool {
        self.core.read_memory(address, out)
    }
    fn audio_realtime(&self) -> bool {
        self.core.audio_realtime()
    }
    fn set_hold(&mut self, hold: bool) {
        self.core.set_hold(hold);
    }
    fn take_pd_view(&mut self) -> Option<String> {
        self.core.take_pd_view()
    }
    fn pd_menu(&self) -> bool {
        self.core.pd_menu()
    }
    fn take_pd_hud(&mut self) -> Option<slot_retro::PdHud> {
        self.core.take_pd_hud()
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        self.core.run_frame_linked(p1, p2);
        self.timeline += 1;
    }
    fn set_option(&mut self, key: &str, value: &str) {
        self.core.set_option(key, value);
    }
    fn set_cheats(&mut self, codes: &[String]) {
        self.core.set_cheats(codes);
    }
    fn option_cheats(&self) -> Vec<(String, String, Vec<String>)> {
        self.core.option_cheats()
    }
    fn dip_switches(&self) -> Vec<(String, String, Vec<String>)> {
        self.core.dip_switches()
    }
    fn reset(&mut self) {
        self.core.reset();
        self.timeline += 1;
    }
    fn set_sun(&mut self, luminance: u8) {
        self.core.set_sun(luminance);
    }
    fn set_frame_skip(&mut self, skip: bool) {
        self.core.set_frame_skip(skip);
    }
    fn set_hidden(&mut self, hidden: bool) {
        self.core.set_hidden(hidden);
    }
    fn video_xrgb8888(&self) -> &[u8] {
        self.core.video_xrgb8888()
    }
    fn video_size(&self) -> (u32, u32) {
        self.core.video_size()
    }
    fn display_aspect(&self) -> f32 {
        self.core.display_aspect()
    }
    fn take_audio(&mut self) -> Vec<i16> {
        self.core.take_audio()
    }
    fn discard_audio(&mut self) {
        self.core.discard_audio();
    }
    fn recycle_audio(&mut self, buf: Vec<i16>) {
        self.core.recycle_audio(buf);
    }
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        self.core.serialize()
    }
    fn serialize_into(&mut self, output: &mut Vec<u8>) -> Result<(), CoreError> {
        // Forward directly to the underlying core. Speculative snapshots
        // never notify the RetroAchievements evaluator.
        self.core.serialize_into(output)
    }
    fn serialize_for_copy(&mut self, output: &mut Vec<u8>) -> Result<(), CoreError> {
        self.core.serialize_for_copy(output)
    }
    fn set_netplay_states(&mut self, on: bool) {
        self.core.set_netplay_states(on);
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.unserialize(data)?;
        self.timeline += 1;
        Ok(())
    }
    fn restore_speculative_state(&mut self, data: &[u8]) -> Result<(), CoreError> {
        // Unlike manual load/rewind, this rollback is invisible to the
        // achievement evaluator: exactly one tracked frame per real frame.
        self.core.restore_speculative_state(data)
    }
    fn speculative_audio_supported(&self) -> bool {
        self.core.speculative_audio_supported()
    }
    fn capture_speculative_audio(&mut self) -> Result<(), CoreError> {
        self.core.capture_speculative_audio()
    }
    fn restore_speculative_audio(&mut self) -> Result<(), CoreError> {
        self.core.restore_speculative_audio()
    }
    fn capture_audio_sidecar(&mut self, out: &mut Vec<u8>) -> Result<bool, CoreError> {
        self.core.capture_audio_sidecar(out)
    }
    fn restore_audio_sidecar(&mut self, from: &[u8]) -> Result<(), CoreError> {
        self.core.restore_audio_sidecar(from)
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        self.core.save_ram()
    }
    fn save_ram_verified(&self) -> Result<Option<Vec<u8>>, CoreError> {
        // Preserve the active-timeline SRAM accessor AND its failure. The
        // trait fallback calls save_ram(), which may expose mGBA's stale
        // libretro mirror after rollback. Tracking must not weaken F5.
        self.core.save_ram_verified()
    }
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.load_save_ram(data)
    }
    fn whole_battery(&self) -> Option<Vec<u8>> { self.core.whole_battery() }
    fn load_whole_battery(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.load_whole_battery(data)
    }
    // KONKR 2026-10-11: preserve the Android port's independently mapped
    // Game Boy/Color battery-backed RTC; the Linux fork did not expose it.
    fn save_rtc(&self) -> Option<Vec<u8>> {
        self.core.save_rtc()
    }
    fn load_rtc(&mut self, data: &[u8]) -> Result<(), CoreError> {
        self.core.load_rtc(data)
    }
    fn av_info(&self) -> AvInfo {
        self.core.av_info()
    }
    fn rumble(&self) -> Rumble {
        self.core.rumble()
    }
    fn net(&self) -> Link {
        self.core.net()
    }
    fn supports_netpacket(&self) -> bool {
        self.core.supports_netpacket()
    }
    fn start_link(&mut self, client_id: u16) {
        self.timeline += 1;
        self.core.start_link(client_id);
    }
    fn try_start_link(&mut self, client_id: u16) -> bool {
        self.timeline += 1;
        self.core.try_start_link(client_id)
    }
    fn pump_link(&mut self) {
        self.core.pump_link();
    }
    fn stop_link(&mut self) {
        self.core.stop_link();
        self.timeline += 1;
    }
    fn achievement_memory(&self, ram: &mut [u8]) -> [usize; 3] {
        self.core.achievement_memory(ram)
    }

    fn achievement_ram(&self) -> &[u8] {
        self.core.achievement_ram()
    }
    fn achievement_memory_for_console(&self, ram: &mut [u8], cover: &mut [u8], console: u32) -> [usize; 3] {
        self.core.achievement_memory_for_console(ram, cover, console)
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        if self.controls.send(Control::Unload(self.generation)).is_ok() {
            wake_evaluator(&self.wake);
        }
        let _ =
            self.current
                .compare_exchange(self.generation, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    /// Signed in to RetroAchievements, a game plays as it does without: a
    /// function left out here falls back on the trait's own, which does
    /// nothing (3.5.0: DK64 read 60 FPS for its 30, and the N64's pictures
    /// went through the processor).
    #[test]
    fn a_game_is_the_same_signed_in_or_not() {
        let functions = |source: &str, start: &str| -> Vec<String> {
            let source = &source[source.find(start).expect(start)..];
            let body = &source[..source.find("\n}").expect("its end")];
            body.lines().filter_map(|line| line.strip_prefix("    fn "))
                .map(|line| line.split(['(', '<']).next().unwrap().to_owned()).collect()
        };
        let forwarded = functions(include_str!("core.rs"), "impl RetroCore for Tracked {");
        let every = functions(include_str!("../../slot-retro/src/core.rs"), "pub trait RetroCore");
        assert!(every.len() > 50, "the trait is read whole");
        let left_out: Vec<_> = every.iter().filter(|name| !forwarded.contains(name)).collect();
        assert!(left_out.is_empty(), "not handed to the game's core: {left_out:?}");
    }
}
