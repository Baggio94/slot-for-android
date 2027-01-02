//! The N64 pad on a handheld without a stick (3.5.0): the D-pad moves the
//! control stick; R2 held (slot.'s Z bit, runtime n64_trigger) turns A, Y,
//! B and X into the C buttons (right, left, down, up) and gives the D-pad
//! back to the N64's own D-pad. A player with a stick has the N64's own
//! D-pad all the time, unless the D-Pad row of its Controls says
//! otherwise ([Dpad]); its C buttons go where its Controls put them
//! (Resolved::c). Mupen64Plus-Next reads the stick and the C
//! buttons from libretro's left and right sticks.

use crate::controls::{bit, without_ways, Resolved, RIGHT_STICK};

/// A full push of a stick on one axis.
const FULL: i16 = 0x7fff;
/// Each axis of a diagonal: about 66 of the N64 stick's 80 on both, as far
/// as its octagonal gate lets a real stick go.
const DIAGONAL: i16 = 0x6999;

/// slot.'s buttons for an N64 game, before Controls: the face buttons that
/// play C buttons while R2 is held taken out, and the right stick they
/// push (right X, right Y). None for the stick when R2 is not held.
pub(super) fn c_buttons(slot: u16) -> (u16, Option<[i16; 2]>) {
    if slot & bit::Z == 0 {
        return (slot, None);
    }
    let axis = |plus: bool, minus: bool| match (plus, minus) {
        (true, false) => FULL,
        (false, true) => -FULL,
        _ => 0,
    };
    let x = axis(slot & bit::A != 0, slot & bit::Y != 0);
    let y = axis(slot & bit::B != 0, slot & bit::X != 0);
    (
        slot & !(bit::A | bit::B | bit::X | bit::Y | bit::Z),
        Some([x, y]),
    )
}

/// The sticks with the C buttons pressed by themselves (a bit each: up,
/// down, left, right), the right stick's or R2's others beside them.
pub(super) fn with_c([x, y, cx, cy]: [i16; 4], held: u8) -> [i16; 4] {
    let axis = |minus: u8, plus: u8, rest: i16| match (held & 1 << minus != 0, held & 1 << plus != 0) {
        (true, false) => -FULL,
        (false, true) => FULL,
        (true, true) => 0,
        (false, false) => rest,
    };
    [x, y, axis(2, 3, cx), axis(0, 1, cy)]
}

/// A player's buttons and sticks for a frame, from slot.'s buttons `held`
/// and the sticks' directions `ways`: what Controls gives the C buttons,
/// then the right stick and R2 for the others.
pub(super) struct Pad {
    /// slot.'s buttons, without the ones R2 held turns into C buttons.
    pub buttons: u16,
    /// The C buttons R2 held presses.
    r2: Option<[i16; 2]>,
    /// The C buttons pressed by themselves.
    alone: u8,
    /// The sticks' directions that no longer are a stick's.
    taken: u8,
}

impl Pad {
    pub(super) fn new(layout: Option<&Resolved>, held: u16, ways: u8) -> Self {
        // Z of a six-button pad (R2's bit) given a button is only that.
        let (buttons, r2) = if layout.is_some_and(|l| l.plays(bit::Z)) { (held, None) } else { c_buttons(held) };
        let Some(layout) = layout else { return Self { buttons, r2, alone: 0, taken: 0 } };
        let (right, up) = layout.c_right_up(buttons);
        let taken = layout.stick_ways() | layout.c_chosen() << RIGHT_STICK;
        Self {
            buttons,
            r2: r2.map(|[x, y]| { let [_, _, x, y] = without_ways([0, 0, x, y], taken); [x, y] }),
            alone: layout.c_held(buttons, ways) | u8::from(up) | u8::from(right) << 3,
            taken,
        }
    }

    /// The core's buttons and sticks, `mapped` being Controls' of [buttons].
    pub(super) fn play(&self, mapped: u16, real: [i16; 4], dpad: &mut Dpad) -> (u16, [i16; 4]) {
        let (core, axes) = sticks_with(mapped, self.r2, without_ways(real, self.taken), dpad);
        (core, with_c(axes, self.alone))
    }
}

/// The core's buttons and sticks (left X, left Y, right X, right Y) for
/// a frame: the D-pad becomes the stick unless R2 holds the C buttons.
#[cfg(test)]
fn sticks(core: u16, c: Option<[i16; 2]>) -> (u16, [i16; 4]) {
    sticks_with(core, c, [0; 4], &mut Dpad::default())
}

/// A player's D-pad.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Dpad {
    /// The N64's own D-pad, not its stick.
    pub own: bool,
    /// Left, right, up, down: for how many more frames that button is the
    /// stick's. Android sends D-pad keys for a pushed stick, and lets them
    /// go just after it.
    stick: [u8; 4],
}

impl Dpad {
    const AFTER: u8 = 4;

    /// The buttons in `core` without the D-pad's Android sends for a
    /// pushed stick (left x, y).
    pub(super) fn without_stick(&mut self, mut core: u16, [x, y]: [i16; 2]) -> u16 {
        let (x, y) = (i32::from(x), i32::from(y));
        let toward = [(-x, bit::LEFT), (x, bit::RIGHT), (-y, bit::UP), (y, bit::DOWN)];
        for (left, (push, button)) in self.stick.iter_mut().zip(toward) {
            *left = if push >= STICK_AWAKE { Self::AFTER } else { left.saturating_sub(1) };
            if *left > 0 { core &= !button; }
        }
        core
    }
}

/// A right stick this far off its centre is being pushed (about 20 %), and
/// a left one is far enough for Android to send D-pad keys for it too.
const STICK_AWAKE: i32 = 6_500;

/// Each port's controller sticks (left x, y, right x, y), as Android last
/// gave them (nativeSticks): the N64 stick follows the left one as far as
/// it is pushed, the right one plays the C buttons (3.5.0, NX Redux's
/// finding: a D-pad alone only gives a full push).
pub(crate) static PORT_STICKS: [[std::sync::atomic::AtomicI32; 4]; PLAYERS] =
    [const { [const { std::sync::atomic::AtomicI32::new(0) }; 4] }; PLAYERS];

/// The N64's four controller ports.
pub(crate) const PLAYERS: usize = 4;

pub(super) fn port_sticks(port: usize) -> [i16; 4] {
    use std::sync::atomic::Ordering::Relaxed;
    let [x, y, right_x, right_y] = PORT_STICKS.get(port).map_or([0; 4], |sticks| sticks.each_ref().map(|axis| {
        axis.load(Relaxed).clamp(-FULL as i32, FULL as i32) as i16
    }));
    let [x, y] = tuned([x, y], STICK_ZONE.load(Relaxed), STICK_RANGE.load(Relaxed));
    [x, y, right_x, right_y]
}

/// The directions a port's sticks are pushed in (controls::STICKS, a bit
/// each), for the ones Controls made buttons.
pub(super) fn port_ways(port: usize, before: u8) -> u8 {
    use std::sync::atomic::Ordering::Relaxed;
    PORT_STICKS.get(port).map_or(0, |sticks|
        crate::controls::stick_ways(sticks.each_ref().map(|axis| axis.load(Relaxed)), before))
}

/// Settings > Systems > Nintendo 64 > Stick Dead Zone and Stick Range, in
/// percent.
static STICK_ZONE: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(crate::settings::N64_STICK_ZONE_DEFAULT);
static STICK_RANGE: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(crate::settings::N64_STICK_RANGE_DEFAULT);

/// The player's Stick Dead Zone and Stick Range, from the next frame on.
pub(crate) fn tune_sticks(zone: u8, range: u8) {
    use std::sync::atomic::Ordering::Relaxed;
    STICK_ZONE.store(zone, Relaxed);
    STICK_RANGE.store(range, Relaxed);
}

/// The dead zone the cores keep (their astick-deadzone's default): a push
/// is sent past it, so the first step out of the player's zone is a small one.
const CORE_ZONE: f32 = 0.15;

/// A controller's left stick with the player's dead zone and range: at rest
/// inside the zone, then from nothing to a full push, reached sooner over
/// 100 %, never going further than the stick itself would.
fn tuned([x, y]: [i16; 2], zone: u8, range: u8) -> [i16; 2] {
    let (full, x, y) = (f32::from(FULL), f32::from(x), f32::from(y));
    let (push, zone) = (x.hypot(y) / full, f32::from(zone.min(90)) / 100.0);
    if push <= zone { return [0, 0]; }
    let out = (push - zone) / (1.0 - zone);
    let out = (out * f32::from(range) / 100.0).min(out.max(1.0));
    let scale = (CORE_ZONE + out * (1.0 - CORE_ZONE)) / push;
    [x, y].map(|axis| (axis * scale).round().clamp(-full, full) as i16)
}

/// What a finger on the picture plays (runtime/touch_stick.rs): the stick
/// pushed this far (x, y), or these D-pad buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Touch { Lifted, Stick([i16; 2]), Dpad(u16) }

static TOUCH: std::sync::Mutex<Touch> = std::sync::Mutex::new(Touch::Lifted);

/// The finger moves the first player's stick, or presses their D-pad.
pub(crate) fn set_touch(touch: Touch) {
    *TOUCH.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = touch;
}

/// The first player's buttons and sticks ([Pad::play]) with a finger's: on
/// the touch stick it moves the stick however little it is pushed (the
/// D-pad then plays only if it is the N64's own), on the touch D-pad it
/// presses the N64's own.
pub(super) fn with_touch(played: (u16, [i16; 4])) -> (u16, [i16; 4]) {
    touched(played, *TOUCH.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

fn touched((core, [x, y, cx, cy]): (u16, [i16; 4]), touch: Touch) -> (u16, [i16; 4]) {
    match touch {
        Touch::Lifted => (core, [x, y, cx, cy]),
        Touch::Stick([x, y]) => (core, [x, y, cx, cy]),
        Touch::Dpad(buttons) => (core | buttons, [x, y, cx, cy]),
    }
}

/// [sticks], with the handheld's own sticks: a pushed left stick wins
/// over the D-pad (whose keys Android also sends for it), the right stick
/// gives the C buttons unless R2 holds them on the face buttons.
pub(super) fn sticks_with(core: u16, c: Option<[i16; 2]>, real: [i16; 4], own: &mut Dpad) -> (u16, [i16; 4]) {
    let awake = |x: i16, y: i16| i32::from(x).abs().max(i32::from(y).abs()) >= STICK_AWAKE;
    // Outside the player's dead zone (port_sticks); in it, the D-pad (or
    // Android's own stick-to-D-pad keys) moves the N64 stick.
    let left_real = [real[0], real[1]] != [0, 0];
    let right = if awake(real[2], real[3]) { [real[2], real[3]] } else { [0, 0] };
    if c.is_some() || own.own {
        let stick = if left_real { [real[0], real[1]] } else { [0, 0] };
        let [cx, cy] = c.unwrap_or(right);
        return (own.without_stick(core, [real[0], real[1]]), [stick[0], stick[1], cx, cy]);
    }
    let dpad = bit::UP | bit::DOWN | bit::LEFT | bit::RIGHT;
    if left_real {
        return (core & !dpad, [real[0], real[1], right[0], right[1]]);
    }
    let x = i16::from(core & bit::RIGHT != 0) - i16::from(core & bit::LEFT != 0);
    let y = i16::from(core & bit::DOWN != 0) - i16::from(core & bit::UP != 0);
    let push = if x != 0 && y != 0 { DIAGONAL } else { FULL };
    (core & !dpad, [x * push, y * push, right[0], right[1]])
}

/// A game's HD texture pack: a streamed .hts or a whole .htc, and whether it
/// was made with the other way of counting 16-colour palettes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TexturePack {
    pub(super) streamed: bool,
    pub(super) other_palettes: bool,
}

/// The packs made that way (GLideN64's "alternative CRC", which has no sign
/// of its own in the pack). Without it Star Fox 64's letters come out as
/// others. It can't be on for all: the rest would lose textures so.
const OTHER_PALETTE_PACKS: [&str; 2] = ["starfox64", "castlevania2"];

/// The HD texture pack Android linked for this game (3.5.0): its link in
/// GLideN64's cache folder, <system>/Mupen64plus/cache, to the pack read
/// where the player put it (N64Textures.kt). None when the game has none.
pub(super) fn texture_pack(system_dir: &std::path::Path) -> Option<TexturePack> {
    let entries = std::fs::read_dir(system_dir.join("Mupen64plus").join("cache")).ok()?;
    let mut found = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        // A link whose pack can't be read any more is left out.
        if !std::fs::metadata(entry.path()).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let game = |end| name.strip_suffix(end).map(|game| OTHER_PALETTE_PACKS.contains(&game));
        if let Some(other_palettes) = game("_hirestextures.hts") {
            return Some(TexturePack { streamed: true, other_palettes });
        }
        if let Some(other_palettes) = game("_hirestextures.htc") {
            found = Some(TexturePack { streamed: false, other_palettes });
        }
    }
    found
}

/// Mupen64Plus-Next's and Joey64's options for that pack: GLideN64's HD
/// textures, its cache read (.htc, gzip) or streamed (.hts, file storage).
/// The pack is loaded whatever its build options (no texture folder
/// beside it: TxHiResCache loads it forced).
pub(super) fn texture_options(pack: TexturePack) -> [(&'static str, &'static str); 5] {
    let on = |on| if on { "True" } else { "False" };
    [
        ("mupen64plus-txHiresEnable", "True"),
        ("mupen64plus-EnableTextureCache", "True"),
        ("mupen64plus-txCacheCompression", "True"),
        ("mupen64plus-EnableEnhancedHighResStorage", on(pack.streamed)),
        ("mupen64plus-EnableHiResAltCRC", on(pack.other_palettes)),
    ]
}

/// The shape of a wide game's picture: the screen's, or 16:9 in a game's own
/// 16:9 mode, which knows no other.
fn picture_shape(wide: slot_store::n64::Widescreen, panel: (u32, u32)) -> f32 {
    use slot_store::n64::Widescreen;
    match wide {
        Widescreen::Own(_) => 16.0 / 9.0,
        _ => crate::video_mode::wide_shape(panel, wide != Widescreen::Adjusted),
    }
}

/// The cores' options for a game shown wider than 4:3 (Widescreen), the
/// picture in the screen's shape: GLideN64 draws the 3D wider and keeps the
/// menus' proportions (adjusted), or the picture is stretched, as a code or
/// the game's own mode expect.
pub(super) fn wide_options(core: slot_store::Core, wide: slot_store::n64::Widescreen, resolution: u8,
    panel: (u32, u32)) -> Vec<(&'static str, String)>
{
    use slot_store::{n64::Widescreen, Core};
    if wide == Widescreen::None { return Vec::new(); }
    let stretched = wide != Widescreen::Adjusted;
    let (w, h) = crate::video_mode::wide_size(resolution, picture_shape(wide, panel));
    match core {
        Core::Mupen64PlusNext | Core::Joey64 => {
            let mut options = vec![
                ("mupen64plus-169screensize", format!("{w}x{h}")),
                ("mupen64plus-aspect", if stretched { "16:9" } else { "16:9 adjusted" }.into()),
            ];
            // Native draws the N64's own pixels: the core does it by itself
            // at 320x240 only (our patch 0033: it did at 640x360 too, 2x on
            // a 16:9 screen, and Star Fox 64's letters lost one column in four).
            if resolution == 0 { options.push(("mupen64plus-EnableNativeResFactor", "1".into())); }
            options
        }
        // Our patch 0002 gives its GLideN64 a picture of any shape.
        Core::ParallelN64 => vec![("parallel-n64-gliden64-viewport-hack",
            format!("{} {w}:{h}", if stretched { "stretched" } else { "adjusted" }))],
        _ => Vec::new(),
    }
}

/// The screen shape an N64 picture fills once its black bars are cut, and
/// whether its menus are as wide as it is: the Widescreen's, or 4:3 on a
/// 4:3 screen. None where the picture has bands beside it anyway.
pub(super) fn screen_fill(wide: slot_store::n64::Widescreen, panel: (u32, u32)) -> Option<(f32, bool)> {
    use slot_store::n64::Widescreen;
    let shape = panel.0.max(panel.1) as f32 / panel.0.min(panel.1).max(1) as f32;
    match wide {
        Widescreen::None => ((shape * 0.75 - 1.0).abs() < 0.02).then_some((4.0 / 3.0, true)),
        // A code that narrows the 2D too keeps the scores in the middle.
        Widescreen::Code(code) if slot_store::n64::moves_2d(code) => Some((picture_shape(wide, panel), false)),
        _ => Some((picture_shape(wide, panel), wide != Widescreen::Adjusted)),
    }
}

/// The launches of a game that say where its own 16:9 mode is.
const OWN_WIDESCREEN_TELLS: usize = 3;

/// Is this launch one of the first that say where the game turns its own
/// 16:9 mode on? Counts it. The list (a line per launch told) stays on the
/// handheld: another one may have another screen.
pub(super) fn tell_own_widescreen(storage: &std::path::Path, game: &str) -> bool {
    let list = storage.join("n64-widescreen-told.txt");
    let mut told = std::fs::read_to_string(&list).unwrap_or_default();
    if told.lines().filter(|line| *line == game).count() >= OWN_WIDESCREEN_TELLS { return false; }
    told.push_str(game);
    told.push('\n');
    if let Err(error) = slot_store::atomic_write(&list, told.as_bytes()) {
        super::log_launch_timing(&format!("N64 Widescreen message not counted: {error}"));
    }
    true
}

/// What the cart header says about the N64 game's 16:9 and 60 fps.
pub(super) struct Extras {
    pub widescreen: slot_store::n64::Widescreen,
    /// What its widescreen code waits for (GoldenEye: a mission).
    pub wide_while: Option<&'static str>,
    /// What makes it draw the scenery past a 4:3 picture's sides, for the
    /// two cores that can write it (a code of words).
    pub scenery: Option<String>,
    /// Joey64's 60 fps code, for the cores that run it (Mupen64Plus-Next
    /// and Joey64: ParaLLEl N64 has no CountPerOp).
    pub sixty_fps: Option<&'static str>,
    /// Its black border, for Crop Black Bars.
    pub border: Option<[f32; 4]>,
    /// The share of the lines its picture is squashed in (European games).
    pub squashed: Option<f32>,
    /// The paks it uses, None where no list says.
    pub paks: Option<slot_store::n64::Paks>,
}

impl Extras {
    pub fn of(rom: &std::path::Path, core: slot_store::Core) -> Self {
        use std::io::Read as _;
        let mut head = [0u8; 0x40];
        let read = core.n64()
            && std::fs::File::open(rom).and_then(|mut file| file.read_exact(&mut head)).is_ok();
        if !read {
            return Extras {
                widescreen: slot_store::n64::Widescreen::None, wide_while: None, scenery: None, sixty_fps: None, border: None, squashed: None, paks: None,
            };
        }
        let sixty = matches!(core, slot_store::Core::Mupen64PlusNext | slot_store::Core::Joey64);
        Extras {
            widescreen: match slot_store::n64::widescreen(&head) {
                // The two cores that know a 3D picture from a flat one, and a
                // camera already 16:9 (cores' WideShape.c).
                known if sixty => known.automatic(&head),
                known => known,
            },
            wide_while: slot_store::n64::wide_while(&head),
            scenery: sixty.then(|| slot_store::n64::scenery_code(&head)).flatten(),
            sixty_fps: sixty.then(|| slot_store::n64::sixty_fps_code(&head)).flatten(),
            border: slot_store::n64::border(&head),
            squashed: slot_store::n64::squashed(&head),
            paks: slot_store::n64::paks(&head),
        }
    }
}

/// The paks the paused game's Pak row offers (settings::PAK_*), the Game Boy
/// cart's only where one is in. None: fewer than two, nothing to choose. A
/// game no list knows (a hack) may use either.
pub(super) fn paks_offered(known: Option<slot_store::n64::Paks>, transfer: bool) -> Option<Vec<u8>> {
    use crate::settings::{PAK_CONTROLLER, PAK_RUMBLE, PAK_TRANSFER};
    let paks: Vec<u8> = [
        (known.is_none_or(|paks| paks.controller), PAK_CONTROLLER),
        (known.is_none_or(|paks| paks.rumble), PAK_RUMBLE),
        (transfer, PAK_TRANSFER),
    ].into_iter().filter_map(|(uses, pak)| uses.then_some(pak)).collect();
    (paks.len() > 1).then_some(paks)
}

/// What an N64 core needs before a game comes back from its state. All three
/// refuse one until their emulation has started, at their first frame
/// (Mupen64Plus' own `initializing`): one runs, silent. Then slot.'s own
/// codes: Mupen64Plus-Next already draws a picture as it loads the state, and
/// what that one showed without Widescreen's code stayed beside the picture
/// wherever the game paints nothing (F-Zero X's machines).
pub(super) fn before_resuming(core: &mut dyn slot_retro::RetroCore, own_codes: &[String]) {
    core.run_frame(slot_retro::ButtonMask(0));
    drop(core.take_audio());
    if !own_codes.is_empty() { core.set_cheats(own_codes); }
}

/// The CPU's speed for a game at 60 FPS: counted twice as fast as Joey64
/// runs it, so the game has the time to draw every frame.
pub(super) const SIXTY_FPS_SPEED: [(&str, &str); 2] =
    [("mupen64plus-CountPerOp", "1"), ("mupen64plus-CountPerOpDenomPot", "0")];

/// Widescreen's code for this game, made for the screen's shape.
pub(super) fn wide_code(wide: slot_store::n64::Widescreen, panel: (u32, u32)) -> Option<String> {
    let slot_store::n64::Widescreen::Code(code) = wide else { return None };
    Some(slot_store::n64::code_at(code, crate::video_mode::wide_shape(panel, true)))
}

/// Where the game's own 16:9 mode is turned on, for one shown by it.
pub(super) fn own_mode(wide: slot_store::n64::Widescreen) -> Option<&'static str> {
    match wide {
        slot_store::n64::Widescreen::Own(place) => Some(place),
        _ => None,
    }
}

/// slot.'s own codes for this game, as the core takes them: apart from the
/// player's cheats, so its states keep nothing of them.
pub(super) fn own_codes(wide: Option<&str>, wide_while: Option<&str>, scenery: Option<&str>,
    sixty_fps: Option<&str>) -> Vec<String>
{
    let wide = wide.map(|code| match wide_while {
        Some(condition) => format!("{}{condition}+{code}", slot_retro::OWN_CODE_WHILE),
        None if slot_store::n64::moves_2d(code) => format!("{}{code}", slot_retro::OWN_CODE_WIDE),
        None => format!("{}{code}", slot_retro::OWN_CODE),
    });
    wide.into_iter().chain([scenery, sixty_fps].into_iter().flatten().map(|code| format!("{}{code}", slot_retro::OWN_CODE))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pak_row_only_where_there_is_a_choice() {
        let uses = |controller, rumble| Some(slot_store::n64::Paks { controller, rumble, rumble_first: false });
        assert_eq!(paks_offered(uses(true, true), false), Some(vec![1, 2]), "Turok 2");
        assert_eq!(paks_offered(uses(true, true), true), Some(vec![1, 2, 3]), "Perfect Dark with its Game Boy cart");
        assert_eq!(paks_offered(uses(false, true), true), Some(vec![2, 3]), "Mario Tennis with its own");
        assert_eq!(paks_offered(uses(false, true), false), None, "Ocarina of Time");
        assert_eq!(paks_offered(uses(true, false), false), None, "Mario Kart 64");
        assert_eq!(paks_offered(uses(false, false), true), None, "Pokémon Stadium");
        assert_eq!(paks_offered(None, false), Some(vec![1, 2]), "a hack no list knows");
    }

    #[test]
    fn the_touch_dpad_plays_beside_a_dpad_that_is_the_stick() {
        // The handheld's D-pad held right runs; the finger presses the N64's up.
        let held = sticks(bit::RIGHT | bit::A, None);
        let (core, axes) = touched(held, Touch::Dpad(bit::UP));
        assert_eq!(core, bit::A | bit::UP);
        assert_eq!(axes, [FULL, 0, 0, 0]);
        assert_eq!(touched(held, Touch::Stick([0, -100])), (bit::A, [0, -100, 0, 0]));
        assert_eq!(touched(held, Touch::Lifted), held);
    }

    /// What the core is asked, in order.
    #[derive(Default)]
    struct Asked(Vec<String>);
    impl slot_retro::RetroCore for Asked {
        fn load(&mut self, _: &std::path::Path) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn run_frame(&mut self, _: slot_retro::ButtonMask) { self.0.push("frame".into()); }
        fn set_cheats(&mut self, codes: &[String]) { self.0.extend_from_slice(codes); }
        fn video_xrgb8888(&self) -> &[u8] { &[] }
        fn take_audio(&mut self) -> Vec<i16> { Vec::new() }
        fn serialize(&mut self) -> Result<Vec<u8>, slot_retro::CoreError> { Ok(Vec::new()) }
        fn unserialize(&mut self, _: &[u8]) -> Result<(), slot_retro::CoreError> {
            self.0.push("state".into());
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> { None }
        fn load_save_ram(&mut self, _: &[u8]) -> Result<(), slot_retro::CoreError> { Ok(()) }
        fn av_info(&self) -> slot_retro::AvInfo { slot_retro::AvInfo { fps: 60.0, sample_rate: 44100.0 } }
    }

    /// F-Zero X came back to its machines with a second pilot beside the one
    /// chosen: the first picture had been drawn without Widescreen's code.
    #[test]
    fn a_game_comes_back_wide_from_its_first_picture() {
        let resumed = |own: &[String]| {
            let mut core = Asked::default();
            before_resuming(&mut core, own);
            slot_retro::RetroCore::unserialize(&mut core, &[]).unwrap();
            core.0
        };
        assert_eq!(resumed(&own_codes(Some("81000000 3FE3"), None, None, None)), ["frame", "own:81000000 3FE3", "state"]);
        assert_eq!(resumed(&[]), ["frame", "state"]);
    }

    #[test]
    fn goldeneye_is_wide_in_its_missions_and_a_state_keeps_no_code() {
        let mut head = [0u8; 0x40];
        head[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
        head[0x10..0x18].copy_from_slice(&[0xDC, 0xBC, 0x50, 0xD1, 0x09, 0xFD, 0x1A, 0xA3]);
        head[0x3B..0x3F].copy_from_slice(b"NGEE");
        let slot_store::n64::Widescreen::Code(code) = slot_store::n64::widescreen(&head) else {
            panic!("GoldenEye has a widescreen code");
        };
        assert_eq!(own_codes(Some(code), slot_store::n64::wide_while(&head), None, None),
            ["own-while:D002A8C3 000B+81003D84 3C07+81003D86 3FE3"]);
        head[0x3E] = b'P';
        assert_eq!(slot_store::n64::wide_while(&head), None);
        // Europe keeps the menu elsewhere.
        head[0x10..0x18].copy_from_slice(&[0x04, 0x14, 0xCA, 0x61, 0x2E, 0x57, 0xB8, 0xAA]);
        assert_eq!(slot_store::n64::wide_while(&head), Some("D0025E13 000B"));
        assert_eq!(own_codes(Some("81000000 3FE3"), None, Some("5C000000 0+1000 1+1000 2"), Some("80000001 0001")),
            ["own:81000000 3FE3", "own:5C000000 0+1000 1+1000 2", "own:80000001 0001"]);
        assert!(own_codes(None, None, None, None).is_empty());
    }

    #[test]
    fn mario_kart_64s_cups_stay_in_their_boxes() {
        let head = |crc: [u8; 8], game: &[u8; 4]| {
            let mut head = [0u8; 0x40];
            head[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
            head[0x10..0x18].copy_from_slice(&crc);
            head[0x3B..0x3F].copy_from_slice(game);
            head
        };
        // Its code narrows the 2D of the races: on the menus, flat and shown
        // at 4:3, it waits.
        for (crc, game) in [
            ([0x3E, 0x50, 0x55, 0xB6, 0x2E, 0x92, 0xDA, 0x52], b"NKTE"),
            ([0xB3, 0x0E, 0xD9, 0x78, 0x30, 0x03, 0xC9, 0xF9], b"CFZE"),
        ] {
            let head = head(crc, game);
            let slot_store::n64::Widescreen::Code(code) = slot_store::n64::widescreen(&head) else {
                panic!("a widescreen code");
            };
            let codes = own_codes(Some(code), slot_store::n64::wide_while(&head), None, None);
            assert_eq!(codes, [format!("own-wide:{code}")]);
        }
    }

    #[test]
    fn a_games_own_widescreen_is_told_at_its_first_launches_only() {
        let dir = std::env::temp_dir().join(format!("slot-n64-told-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for _ in 0..OWN_WIDESCREEN_TELLS {
            assert!(tell_own_widescreen(&dir, "Donkey Kong 64 (USA)"));
        }
        assert!(!tell_own_widescreen(&dir, "Donkey Kong 64 (USA)"));
        assert!(tell_own_widescreen(&dir, "Perfect Dark (USA)"), "each game has its own count");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_without_its_bands_fills_the_screen_it_was_drawn_for() {
        use slot_store::n64::Widescreen;
        let konkr = (960, 640);
        assert_eq!(screen_fill(Widescreen::Adjusted, konkr), Some((1.5, false)));
        assert_eq!(screen_fill(Widescreen::Code("81000000 3FE3"), (1920, 1080)), Some((16.0 / 9.0, true)));
        assert_eq!(screen_fill(Widescreen::Code("81065A10 3C01+817F0000 8C89"), (1920, 1080)), Some((16.0 / 9.0, false)),
            "its scores stay in the middle: no black above and below");
        assert_eq!(screen_fill(Widescreen::None, (1280, 960)), Some((4.0 / 3.0, true)));
        assert_eq!(screen_fill(Widescreen::None, konkr), None, "4:3 has the screen's height already");
        assert_eq!(screen_fill(Widescreen::None, (720, 720)), None, "bands above and below in any case");
    }

    #[test]
    fn a_wide_picture_has_the_screens_shape() {
        use slot_store::{n64::Widescreen, Core};
        let konkr = (960, 640);
        let own = |list: Vec<(&'static str, String)>| list.into_iter()
            .map(|(key, value)| format!("{key}={value}")).collect::<Vec<_>>();
        assert!(wide_options(Core::Mupen64PlusNext, Widescreen::None, 1, konkr).is_empty(), "4:3 as it was");
        for core in [Core::Mupen64PlusNext, Core::Joey64] {
            assert_eq!(own(wide_options(core, Widescreen::Adjusted, 1, konkr)),
                ["mupen64plus-169screensize=720x480", "mupen64plus-aspect=16:9 adjusted"]);
        }
        assert_eq!(own(wide_options(Core::Mupen64PlusNext, Widescreen::Code(""), 1, (1920, 1080))),
            ["mupen64plus-169screensize=640x360", "mupen64plus-aspect=16:9"]);
        assert_eq!(own(wide_options(Core::Joey64, Widescreen::Adjusted, 0, konkr)).last().unwrap(),
            "mupen64plus-EnableNativeResFactor=1");
        // 2x isn't Native, though it has the same size on a 16:9 screen.
        for core in [Core::Mupen64PlusNext, Core::Joey64] {
            let wide = |resolution| own(wide_options(core, Widescreen::Adjusted, resolution, (1920, 1080)));
            assert_eq!(wide(1), ["mupen64plus-169screensize=640x360", "mupen64plus-aspect=16:9 adjusted"]);
            assert_eq!(wide(0)[2], "mupen64plus-EnableNativeResFactor=1");
        }
        assert_eq!(own(wide_options(Core::ParallelN64, Widescreen::Adjusted, 1, konkr)),
            ["parallel-n64-gliden64-viewport-hack=adjusted 720:480"]);
        assert_eq!(own(wide_options(Core::ParallelN64, Widescreen::Own(""), 1, (1920, 1080))),
            ["parallel-n64-gliden64-viewport-hack=stretched 640:360"]);
        // A game's own mode is 16:9 on a 16:10 screen too.
        assert_eq!(own(wide_options(Core::Mupen64PlusNext, Widescreen::Own(""), 1, (1280, 800))),
            ["mupen64plus-169screensize=640x360", "mupen64plus-aspect=16:9"]);
    }

    #[test]
    fn the_d_pad_pushes_the_stick_and_leaves_the_n64_d_pad_alone() {
        assert_eq!(sticks(bit::RIGHT | bit::B, None), (bit::B, [FULL, 0, 0, 0]));
        assert_eq!(sticks(bit::UP, None), (0, [0, -FULL, 0, 0]));
        assert_eq!(
            sticks(bit::UP | bit::LEFT, None),
            (0, [-DIAGONAL, -DIAGONAL, 0, 0])
        );
        assert_eq!(sticks(bit::LEFT | bit::RIGHT, None), (0, [0, 0, 0, 0]));
    }

    #[test]
    fn r2_held_makes_the_face_buttons_c_buttons_and_the_d_pad_the_n64_s() {
        let (slot, c) = c_buttons(bit::Z | bit::A | bit::X | bit::UP | bit::START);
        assert_eq!(
            slot,
            bit::UP | bit::START,
            "A and X play C buttons, not A and B"
        );
        assert_eq!(c, Some([FULL, -FULL]), "C right and C up");
        assert_eq!(
            sticks(bit::UP | bit::START, c),
            (bit::UP | bit::START, [0, 0, FULL, -FULL])
        );
        let (slot, c) = c_buttons(bit::Y | bit::B);
        assert_eq!(
            (slot, c),
            (bit::Y | bit::B, None),
            "without R2 they are B and A"
        );
    }

    #[test]
    fn a_c_button_given_a_button_or_a_stick_is_only_there() {
        use crate::controls::{Controls, Scope, Source, XyRole};
        let mut controls = Controls::default();
        let half = FULL / 2;
        let play = |controls: &Controls, held: u16, ways: u8, real: [i16; 4]| {
            let layout = controls.resolve("n64", None, 0, XyRole::Off);
            let pad = Pad::new(Some(&layout), held, ways);
            let mapped = layout.apply(pad.buttons, 0) | layout.apply_sticks(ways);
            pad.play(mapped, real, &mut Dpad { own: true, ..Default::default() })
        };
        // Until then, the right stick as far as it is pushed, and R2.
        assert_eq!(play(&controls, 0, 0, [0, 0, half, -half]), (0, [0, 0, half, -half]));
        assert_eq!(play(&controls, bit::Z | bit::X, 0, [0; 4]), (0, [0, 0, 0, -FULL]));
        // C Up on X, C Left on the left stick's left.
        controls.map_console(&Scope::System("n64"), 0, 10, bit::X);
        controls.map_console(&Scope::System("n64"), 0, 12, Source::Stick(2));
        assert_eq!(play(&controls, bit::X, 0, [0; 4]), (0, [0, 0, 0, -FULL]));
        assert_eq!(play(&controls, 0, 1 << 2, [-FULL, 0, 0, 0]), (0, [0, 0, -FULL, 0]), "the stick stays still");
        assert_eq!(play(&controls, 0, 1 << 3, [FULL, 0, 0, 0]), (0, [FULL, 0, 0, 0]), "its right still moves");
        // The right stick's up and left play nothing now, its others do.
        assert_eq!(play(&controls, 0, 0, [0, 0, -FULL, -FULL]), (0, [0; 4]));
        assert_eq!(play(&controls, 0, 0, [0, 0, FULL, FULL]), (0, [0, 0, FULL, FULL]));
        // So with R2: B is still C Down, Y no longer C Left.
        assert_eq!(play(&controls, bit::Z | bit::B | bit::Y, 0, [0; 4]), (0, [0, 0, 0, FULL]));
        // The N64's A on the right stick's up: no C Up with it.
        let mut controls = Controls::default();
        controls.map_console(&Scope::System("n64"), 0, 4, Source::Stick(RIGHT_STICK));
        assert_eq!(play(&controls, 0, 1 << RIGHT_STICK, [0, 0, 0, -FULL]), (bit::B, [0; 4]));
    }

    #[test]
    fn star_fox_64s_hd_letters_spell_its_words() {
        let dir = std::env::temp_dir().join(format!("slot-n64-letters-{}", std::process::id()));
        let cache = dir.join("Mupen64plus").join("cache");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&cache).unwrap();
        let palettes = |game: &str, end: &str| {
            let pack = cache.join(format!("{game}_HIRESTEXTURES.{end}"));
            std::fs::write(&pack, b"x").unwrap();
            let options = super::texture_options(super::texture_pack(&dir).unwrap());
            std::fs::remove_file(pack).unwrap();
            options.into_iter().find(|(key, _)| *key == "mupen64plus-EnableHiResAltCRC").unwrap().1
        };
        assert_eq!(palettes("STARFOX64", "hts"), "True");
        assert_eq!(palettes("STARFOX64", "htc"), "True");
        assert_eq!(palettes("CASTLEVANIA2", "hts"), "True");
        // Resident Evil 2's would lose some of its textures.
        assert_eq!(palettes("Resident Evil II", "hts"), "False");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_linked_texture_pack_turns_hd_textures_on() {
        let dir = std::env::temp_dir().join(format!("slot-n64-tex-{}", std::process::id()));
        let cache = dir.join("Mupen64plus").join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        assert_eq!(super::texture_pack(&dir), None);
        std::fs::write(cache.join("SUPER MARIO 64_HIRESTEXTURES.htc"), b"x").unwrap();
        let pack = |streamed| super::TexturePack { streamed, other_palettes: false };
        assert_eq!(super::texture_pack(&dir), Some(pack(false)));
        std::fs::write(cache.join("SUPER MARIO 64_HIRESTEXTURES.hts"), b"x").unwrap();
        assert_eq!(super::texture_pack(&dir), Some(pack(true)));
        assert!(super::texture_options(pack(true)).contains(&("mupen64plus-EnableEnhancedHighResStorage", "True")));
        assert!(super::texture_options(pack(false)).contains(&("mupen64plus-txHiresEnable", "True")));
        // A link to a pack that's gone counts for nothing.
        std::fs::remove_file(cache.join("SUPER MARIO 64_HIRESTEXTURES.hts")).unwrap();
        std::fs::remove_file(cache.join("SUPER MARIO 64_HIRESTEXTURES.htc")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("gone"), cache.join("ZELDA_HIRESTEXTURES.hts")).unwrap();
            assert_eq!(super::texture_pack(&dir), None);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_handhelds_own_sticks_move_the_n64_stick_as_far_as_pushed() {
        let half = 16_000;
        // A half push walks: the D-pad keys Android sends for it are left out.
        assert_eq!(sticks_with(bit::RIGHT | bit::A, None, [half, 0, 0, 0], &mut Dpad::default()), (bit::A, [half, 0, 0, 0]));
        // A stick at rest lets the D-pad push fully, the right stick plays C.
        assert_eq!(sticks_with(bit::UP, None, [0, 0, 0, -FULL], &mut Dpad::default()), (0, [0, -FULL, 0, -FULL]));
        assert_eq!(sticks_with(0, None, [0, 0, 2_000, 0], &mut Dpad::default()), (0, [0; 4]));
        // R2 held: the face buttons' C wins, the left stick still walks.
        let (core, axes) = sticks_with(bit::START, Some([FULL, 0]), [0, half, 0, -FULL], &mut Dpad::default());
        assert_eq!((core, axes), (bit::START, [0, half, FULL, 0]));
    }
    #[test]
    fn a_worn_stick_rests_and_a_short_one_still_runs() {
        let at = |percent: f32| (f32::from(FULL) * percent / 100.0) as i16;
        // What the core makes of a push, in percent of the N64 stick's.
        let core = |[x, y]: [i16; 2]| {
            let push = f32::from(x).hypot(f32::from(y)) / f32::from(FULL);
            ((push - CORE_ZONE).max(0.0) / (1.0 - CORE_ZONE) * 100.0).round() as i32
        };
        assert_eq!(tuned([at(19.0), 0], 20, 100), [0, 0], "at rest");
        assert_eq!(core(tuned([at(24.0), 0], 20, 100)), 5, "a small step out of the zone");
        assert_eq!(tuned([FULL, 0], 20, 100), [FULL, 0], "a full push");
        assert_eq!(tuned([0, -FULL], 30, 150), [0, -FULL], "never more than full");
        assert_eq!(tuned([at(27.0), 0], 30, 100), [0, 0], "a very worn stick");
        assert_eq!(core(tuned([at(84.0), 0], 20, 100)), 80);
        assert_eq!(core(tuned([at(84.0), 0], 20, 130)), 100, "a stick that stops short");
        assert_eq!(core(tuned([FULL, 0], 20, 80)), 80);
        let [x, y] = tuned([at(60.0), at(-60.0)], 20, 100);
        assert!(x == -y && x > 0, "the same direction");
    }
    #[test]
    fn the_n64_s_own_d_pad_stays_a_d_pad_and_the_stick_a_stick() {
        let mut own = Dpad { own: true, ..Dpad::default() };
        // Without a stick: the D-pad presses the N64's D-pad, the stick rests.
        assert_eq!(sticks_with(bit::UP | bit::A, None, [0; 4], &mut own), (bit::UP | bit::A, [0; 4]));
        // The stick pushed right: its own keys never press the D-pad, a
        // real press up beside it does.
        let (core, axes) = sticks_with(bit::RIGHT | bit::UP, None, [FULL, 0, 0, -FULL], &mut own);
        assert_eq!((core, axes), (bit::UP, [FULL, 0, 0, -FULL]));
        // Let go: Android's key comes up a moment later, never seen.
        assert_eq!(sticks_with(bit::RIGHT, None, [0; 4], &mut own).0, 0);
        for _ in 0..Dpad::AFTER { sticks_with(0, None, [0; 4], &mut own); }
        assert_eq!(sticks_with(bit::RIGHT, None, [0; 4], &mut own).0, bit::RIGHT, "the D-pad again");
        // R2 held: the C buttons, the D-pad still its own.
        assert_eq!(sticks_with(bit::LEFT, Some([0, FULL]), [0; 4], &mut own), (bit::LEFT, [0, 0, 0, FULL]));
    }
}
