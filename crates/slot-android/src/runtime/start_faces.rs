//! The words and small pictures slot. starts with (the shelves' names, the
//! menus' rows, values and legends, Multiplayer's, the chips, the toasts):
//! about 700 textures. They were drawn one after the other on the GL thread,
//! 0.3 s of every start, a frontend's game waiting behind them (Retroid Pocket
//! Nova 2026-12-31). Drawn here on five threads while GL starts, the three
//! long lists shared among more, they go to the GPU when first shown.
use super::*;
use slot_gfx::{TexId, TextureBatch};
use std::thread::JoinHandle;

/// Room for each thread's textures: its lists, and some for the pictures
/// made one by one. The values' depends on the themes too, the parts' on the
/// toasts.
const NAMES: usize = Platform::ALL.len() + 8;
const WORDS: usize = MENU_TEXT.len() + 40;
const LINK: usize = 64;

/// The start's faces, being drawn.
pub(super) struct StartFaces {
    names: JoinHandle<(TextureBatch, Names)>,
    words: JoinHandle<(TextureBatch, Words)>,
    link: JoinHandle<(TextureBatch, LinkWords)>,
    values: JoinHandle<(TextureBatch, Values)>,
    parts: JoinHandle<(TextureBatch, Parts)>,
}

/// The start's faces, their places kept, not being drawn yet.
#[derive(Clone, Copy)]
pub(super) struct FacesToDraw {
    oled: bool,
    rooms: [usize; 5],
}

impl FacesToDraw {
    /// Once the canvas, the panel's scale and the player's themes are known.
    pub(super) fn new(oled: bool) -> Self {
        let values = SETTING_VALUE_NAMES.len() + slot_ui::themes::all().len()
            + slot_store::GbPalette::all().count() + crate::wallpaper::SHELF_KEYS.len() + Core::ALL.len() + 40;
        let parts_room = 3 * Core::ALL.len() + Toast::all().into_iter().count() + Icon::ALL.len()
            + LinkBadge::FACES.len() + 40;
        FacesToDraw { oled, rooms: [NAMES, WORDS, LINK, values, parts_room] }
    }

    /// How many ids they take, the first the renderer gives.
    pub(super) fn room(&self) -> usize { self.rooms.iter().sum() }

    /// Drawn from now on, on threads as urgent as this one; `behind` a game,
    /// on five and no more.
    pub(super) fn draw(self, behind: bool) -> StartFaces {
        let (scale, oled) = (slot_ui::density::scale(), self.oled);
        let [a, b, c, d, e] = TextureBatch::split(self.rooms);
        StartFaces {
            names: drawing(scale, oled, behind, a, names),
            words: drawing(scale, oled, behind, b, words),
            link: drawing(scale, oled, behind, c, link),
            values: drawing(scale, oled, behind, d, values_),
            parts: drawing(scale, oled, behind, e, parts),
        }
    }
}

impl StartFaces {
    /// Whether [Self::place] would wait for nothing.
    pub(super) fn ready(&self) -> bool {
        self.names.is_finished() && self.words.is_finished() && self.link.is_finished()
            && self.values.is_finished() && self.parts.is_finished()
    }

    /// All drawn, and known to the renderer.
    pub(super) fn place(self, gpu: &mut Compositor) -> (Names, Words, LinkWords, Values, Parts) {
        fn drawn<T>(gpu: &mut Compositor, faces: JoinHandle<(TextureBatch, T)>) -> T {
            let (batch, made) = faces.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            gpu.place(batch);
            made
        }
        (drawn(gpu, self.names), drawn(gpu, self.words), drawn(gpu, self.link),
            drawn(gpu, self.values), drawn(gpu, self.parts))
    }
}

/// A face the start hasn't drawn yet: `none`, an empty texture, or no face at
/// all in a list. The engine is made with these; Engine::wear_start puts the
/// real ones in their place before anything shows them.
pub(super) trait Undrawn: Sized { fn undrawn(none: TexId) -> Self; }

impl Undrawn for TexId { fn undrawn(none: TexId) -> Self { none } }
impl Undrawn for u32 { fn undrawn(_: TexId) -> Self { 0 } }
impl Undrawn for Printed { fn undrawn(_: TexId) -> Self { Printed::default() } }
impl Undrawn for Sprite { fn undrawn(tex: TexId) -> Self { Sprite { tex, w: 0, h: 0 } } }
impl<T> Undrawn for Vec<T> { fn undrawn(_: TexId) -> Self { Vec::new() } }
impl<A: Undrawn, B: Undrawn> Undrawn for (A, B) {
    fn undrawn(none: TexId) -> Self { (A::undrawn(none), B::undrawn(none)) }
}
impl<A: Undrawn, B: Undrawn, C: Undrawn> Undrawn for (A, B, C) {
    fn undrawn(none: TexId) -> Self { (A::undrawn(none), B::undrawn(none), C::undrawn(none)) }
}
impl<T: Undrawn, const N: usize> Undrawn for [T; N] {
    fn undrawn(none: TexId) -> Self { std::array::from_fn(|_| T::undrawn(none)) }
}

macro_rules! undrawn {
    ($($faces:ident { $($field:ident),* $(,)? })*) => {
        $(impl Undrawn for $faces {
            fn undrawn(none: TexId) -> Self { $faces { $($field: Undrawn::undrawn(none)),* } }
        })*
    };
}
undrawn! {
    Marks { arcs_right, arcs_left, clicks, arrow_left, arrow_right }
    Names { platform_faces, recents_platform_face, favorites_platform_face, video_platform_face, test_platform_face, marquee_off, star }
    Words { link_marks, menu_textures, menu_hints, about_logs_hint, first_run_hint, shelf_no_games_hint, onboarding_note, shelf_status_faces, shelf_status_start, all_hidden_hint, game_menu_hints }
    LinkWords { link_role_faces, link_step_faces, link_fail_faces, link_connected_face, link_switch_hints, link_hints, link_connected_hints, link_failed_hints, link_inet_hints, net_switch_faces, link_swap_icon }
    Values { setting_values, library_values, short_values, slot_copy_face, palette_values, shelf_name_faces, emulation_core_labels, menu_pill, menu_opens, update_badge, setting_carets, settings_hints, android_home_hints, screen_size_hint, screen_dark_hints, screen_key_hints }
    Parts { socket_textures, chip_textures, chip_blank, pak_chip_textures, pak_chip_blank, home_chip_blanks, chip_shadow, core_legend_faces, low_battery_badge, core_legend_dark, toasts, icons, link_faces, bolt_texture, bolt_light_texture }
}

/// `draw` on its own thread, at this renderer's scale, in the menus' own
/// colours (its palette and OLED are kept per thread).
fn drawing<T: Send + 'static>(scale: f32, oled: bool, behind: bool, mut batch: TextureBatch,
                              draw: fn(&mut TextureBatch) -> T) -> JoinHandle<(TextureBatch, T)> {
    std::thread::spawn(move || {
        menu_style::set_palette(None);
        menu_style::set_oled(oled);
        BEHIND.set(behind);
        let made = slot_ui::density::with_scale(scale, || draw(&mut batch));
        (batch, made)
    })
}

std::thread_local! {
    /// This thread draws behind a game: a long list isn't shared.
    static BEHIND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How many threads share each long list.
const SHARED: usize = 3;

/// A long list being drawn on its own threads, in the colours and at the
/// scale of the thread that asks: the start waited 0.1 s for the longest
/// (Retroid Pocket Nova 2026-12-31).
enum Shared<F> { Coming(Vec<JoinHandle<Vec<F>>>), Drawn(Vec<F>) }

impl<F: Send + 'static> Shared<F> {
    fn draw<I: Send + 'static>(items: Vec<I>, draw: fn(&I) -> F) -> Self {
        if BEHIND.get() { return Shared::Drawn(items.iter().map(draw).collect()); }
        let (scale, oled) = (slot_ui::density::scale(), menu_style::oled());
        let each = items.len().div_ceil(SHARED).max(1);
        let mut left = items.into_iter();
        Shared::Coming((0..SHARED).map(|_| {
            let part: Vec<I> = left.by_ref().take(each).collect();
            std::thread::spawn(move || {
                menu_style::set_palette(None);
                menu_style::set_oled(oled);
                slot_ui::density::with_scale(scale, || part.iter().map(draw).collect())
            })
        }).collect())
    }

    /// All of them, in the list's order.
    fn faces(self) -> impl Iterator<Item = F> {
        let (coming, drawn) = match self { Shared::Coming(parts) => (parts, Vec::new()), Shared::Drawn(faces) => (Vec::new(), faces) };
        drawn.into_iter().chain(coming.into_iter()
            .flat_map(|part| part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))))
    }
}

pub(super) struct Names {
    pub(super) platform_faces: [Printed; Platform::ALL.len()],
    pub(super) recents_platform_face: Printed,
    pub(super) favorites_platform_face: Printed,
    pub(super) video_platform_face: Printed,
    pub(super) test_platform_face: Printed,
    pub(super) marquee_off: TexId,
    pub(super) star: (TexId, u32, u32),
}

fn names(gpu: &mut TextureBatch) -> Names {
    let platform_faces = Platform::ALL.map(|platform| {
        let face = platform_name_face(platform.name());
        let tex = gpu.create_face(&face);
        Printed::new(tex, face.w)
    });

    let recent_label = platform_name_face("RECENTS");
    let recents_platform_face=Printed::new(
        gpu.create_face(&recent_label),
        recent_label.w);
    let favorites_label=platform_name_face("FAVORITES");
    let favorites_platform_face=Printed::new(
        gpu.create_face(&favorites_label),
        favorites_label.w);
    let video_label=platform_name_face("Game Boy Advance Video");
    let video_platform_face=Printed::new(gpu.create_face(&video_label), video_label.w);
    let test_label=platform_name_face("3.0 TEST");
    let test_platform_face=Printed::new(gpu.create_face(&test_label), test_label.w);
    let marquee_off = gpu.create_face(&slot_ui::marquee::veil());
    // The exact original Slot 9x9 pixel star, bright yellow with dark rim.
    let face = slot_ui::star_face(2, [0xf6, 0xc3, 0x2c]);
    let star = (gpu.create_face(&face), face.w, face.h);
    Names { platform_faces, recents_platform_face, favorites_platform_face, video_platform_face, test_platform_face, marquee_off, star }
}

pub(super) struct Words {
    pub(super) link_marks: Marks,
    pub(super) menu_textures: Vec<(TexId, u32, u32)>,
    pub(super) menu_hints: [(TexId, u32); 2],
    pub(super) about_logs_hint: (TexId, u32),
    pub(super) first_run_hint: (TexId, u32),
    pub(super) shelf_no_games_hint: (TexId, u32),
    pub(super) onboarding_note: (TexId, u32),
    pub(super) shelf_status_faces: [(TexId, u32, u32); 10],
    pub(super) shelf_status_start: (TexId, u32),
    pub(super) all_hidden_hint: (TexId, u32),
    pub(super) game_menu_hints: [(TexId, u32); 3],
}

fn words(gpu: &mut TextureBatch) -> Words {
    let menu = Shared::draw(MENU_TEXT.to_vec(), |label| quick_value_face(narrow_label(label), true));
    let art = slot_ui::link_marks();
    let mut sprite = |face: slot_ui::CartFace| Sprite {
        tex: gpu.create_face(&face), w: face.w, h: face.h,
    };
    let link_marks = Marks {
        arcs_right: art.arcs_right.map(&mut sprite),
        arcs_left: art.arcs_left.map(&mut sprite),
        clicks: sprite(art.clicks),
        arrow_left: sprite(art.arrow_left),
        arrow_right: sprite(art.arrow_right),
    };
    let menu_textures = menu.faces().map(|face| {
        let tex = gpu.create_face(&face);
        (tex, face.w, face.h)
    }).collect();
    let menu_hints = [("A", "Select"), ("B", "Back")].map(|(key, label)| {
        let face = hint_face(key, label);
        let tex = gpu.create_face(&face);
        (tex, face.w)
    });
    let about_logs_hint = {
        let face = hint_face("X", "Logs");
        (gpu.create_face(&face), face.w)
    };
    // Authentic Slot raster/keycap for a clean library. Render it in the
    // GL scene rather than above it in an Android TextView.
    let first_run_hint = {
        let face = onboarding_instruction_face(
            "PRESS", "START", ", THEN SELECT LIBRARY TO ADD GAMES");
        (gpu.create_face(&face), face.w)
    };
    let shelf_no_games_hint = {
        let face = onboarding_instruction_face(
            "PRESS", "START", "TO SELECT YOUR ROM FOLDER");
        (gpu.create_face(&face), face.w)
    };
    let onboarding_note = {
        let face = onboarding_note_face("(ZIP ROMS SUPPORTED)");
        (gpu.create_face(&face), face.w)
    };
    let shelf_status_faces = SHELF_STATUS_TEXT.map(|label| {
        let face = quick_value_face(label, true);
        (gpu.create_face(&face), face.w, face.h)
    });
    let shelf_status_start = {
        let face = hint_face("START", "Open Library");
        (gpu.create_face(&face), face.w)
    };
    let all_hidden_hint = {
        let face = hint_face("SELECT", "Hold to Show Hidden Games");
        (gpu.create_face(&face), face.w)
    };
    // Original Slot keycap typography also describes the actual in-game
    // shortcuts, so users need not guess physical controller buttons.
    let game_menu_hints = [
        ("B", "Back"), ("SEL+R1", "Save"), ("SEL+L1", "Load"),
    ].map(|(key, label)| {
        let face = hint_face(key, label);
        let tex = gpu.create_face(&face);
        (tex, face.w)
    });
    Words { link_marks, menu_textures, menu_hints, about_logs_hint, first_run_hint, shelf_no_games_hint, onboarding_note, shelf_status_faces, shelf_status_start, all_hidden_hint, game_menu_hints }
}

pub(super) struct LinkWords {
    pub(super) link_role_faces: [(TexId, u32, u32); 2],
    pub(super) link_step_faces: [(TexId, u32, u32); 2],
    pub(super) link_fail_faces: [(TexId, u32, u32); 4],
    pub(super) link_connected_face: (TexId, u32, u32),
    pub(super) link_switch_hints: [[(TexId, u32); 4]; 2],
    pub(super) link_hints: [[(TexId, u32); 3]; 2],
    pub(super) link_connected_hints: [[(TexId, u32); 2]; 2],
    pub(super) link_failed_hints: [[(TexId, u32); 1]; 2],
    pub(super) link_inet_hints: [[(TexId, u32); 6]; 2],
    pub(super) net_switch_faces: [(TexId, u32, u32); 4],
    pub(super) link_swap_icon: [(TexId, u32); 2],
}

fn link(gpu: &mut TextureBatch) -> LinkWords {
    let make_link_text = |gpu: &mut TextureBatch, label: &str| {
        // Identical font, 30px scale, ink, centering and side padding
        // to original slot/src/frontend.rs menu_faces(), not our
        // Android Settings quick_value_face fallback.
        let face = menu_face(label);
        (gpu.create_face(&face), face.w, face.h)
    };
    let link_role_faces = LinkRow::ALL
        .map(|role| make_link_text(gpu, role.text()));
    let link_step_faces = LinkStep::ALL
        .map(|step| make_link_text(gpu, step.line()));
    let link_fail_faces = LinkFail::SHOWN
        .map(|failure| make_link_text(gpu, failure.line()));
    let link_connected_face = make_link_text(gpu, "Linked");
    let mut link_hint = |key, label, ink| {
        let face = if key == "SWAP" { slot_ui::arrows_hint_face_ink(label, ink) }
            else { slot_ui::hint_face_ink(key, label, ink) };
        (gpu.create_face(&face), face.w)
    };
    let inks = [[246,244,239], [23,23,25]];
    let link_switch_hints = inks.map(|ink| [("B","Cancel"), ("SELECT","Mode"),
        ("SWAP","Swap"), ("A","Link")].map(|(k,v)| link_hint(k,v,ink)));
    let link_hints = link_switch_hints.map(|[cancel, _, swap, link]| [cancel, swap, link]);
    let link_connected_hints = inks.map(|ink| [("B","Back"), ("A","End Link")]
        .map(|(k,v)| link_hint(k,v,ink)));
    let link_failed_hints = inks.map(|ink| [link_hint("A","OK",ink)]);
    let link_inet_hints = inks.map(|ink| [("R1","WAN"), ("L1","LAN"),
        ("Y","Share"), ("UP","Digit"), ("SWAP","Move"), ("A","Join")]
        .map(|(k,v)| link_hint(k,v,ink)));
    let net_switch_faces = [slot_ui::NetPart::Track, slot_ui::NetPart::Knob,
        slot_ui::NetPart::House, slot_ui::NetPart::Globe].map(|part| {
        let face = slot_ui::net_switch_face(part);
        (gpu.create_face(&face), face.w, face.h)
    });
    // The arrows alone, for a legend too wide for a narrow screen.
    let link_swap_icon = inks.map(|ink| {
        let face = slot_ui::arrows_hint_face_ink("", ink);
        (gpu.create_face(&face), face.w)
    });
    LinkWords { link_role_faces, link_step_faces, link_fail_faces, link_connected_face, link_switch_hints, link_hints, link_connected_hints, link_failed_hints, link_inet_hints, net_switch_faces, link_swap_icon }
}

pub(super) struct Values {
    pub(super) setting_values: Vec<(TexId, u32, u32)>,
    pub(super) library_values: [(TexId, u32, u32); 3],
    pub(super) short_values: Vec<(TexId, (TexId, u32, u32))>,
    pub(super) slot_copy_face: (TexId, u32, u32),
    pub(super) palette_values: Vec<(TexId, u32, u32)>,
    pub(super) shelf_name_faces: Vec<(TexId, u32, u32)>,
    pub(super) emulation_core_labels: [(TexId, u32, u32); Core::ALL.len()],
    pub(super) menu_pill: [(TexId, u32, u32); 3],
    pub(super) menu_opens: (TexId, u32, u32),
    pub(super) update_badge: (TexId, u32, u32),
    pub(super) setting_carets: [(TexId, u32, u32); 2],
    pub(super) settings_hints: [(TexId, u32); 2],
    pub(super) android_home_hints: [(TexId, u32); 2],
    pub(super) screen_size_hint: (TexId, u32),
    pub(super) screen_dark_hints: [(TexId, u32); 3],
    pub(super) screen_key_hints: [(TexId, u32); 3],
}

fn values_(gpu: &mut TextureBatch) -> Values {
    let theme_names = slot_ui::themes::all().iter().map(|theme| theme.name.as_str());
    let setting_values = Shared::draw(SETTING_VALUE_NAMES.into_iter().chain(theme_names).collect(),
        |value: &&str| quick_value_face(value, true))
        .faces().map(|face| {
            let tex = gpu.create_face(&face);
            (tex, face.w, face.h)
        }).collect::<Vec<_>>();
    // Library's own values (2.5): the slot. folder's place, RomM's sync.
    let library_values = LIBRARY_VALUE_NAMES.map(|value| {
        let face = quick_value_face(value, true);
        (gpu.create_face(&face), face.w, face.h)
    });
    let short_values = SHORT_VALUES.iter().filter_map(|&(whole, short)| {
        let full = SETTING_VALUE_NAMES.iter().position(|v| *v == whole)
            .and_then(|at| setting_values.get(at))
            .or_else(|| LIBRARY_VALUE_NAMES.iter().position(|v| *v == whole).map(|at| &library_values[at]))?;
        let face = quick_value_face(short, true);
        Some((full.0, (gpu.create_face(&face), face.w, face.h)))
    }).collect::<Vec<_>>();
    let slot_copy_face = {
        let face = quick_value_face("COPYING...", true);
        (gpu.create_face(&face), face.w, face.h)
    };
    let palette_values = slot_store::GbPalette::all().map(|palette| {
        let face = quick_value_face(palette.label(), true);
        (gpu.create_face(&face), face.w, face.h)
    }).collect();
    let shelf_name_faces = crate::wallpaper::SHELF_KEYS.iter().map(|key| {
        let face = quick_value_face(key, true);
        (gpu.create_face(&face), face.w, face.h)
    }).collect();
    let emulation_core_labels = Core::ALL.map(|core| {
        let face = quick_value_face(core.text(), true);
        (gpu.create_face(&face), face.w, face.h)
    });
    let menu_pill = menu_style::pill_faces().map(|face| (gpu.create_face(&face), face.w, face.h));
    let menu_opens = {
        let face = menu_style::menu_opens_face();
        (gpu.create_face(&face), face.w, face.h)
    };
    let update_badge = {
        let face = menu_style::update_badge_face();
        (gpu.create_face(&face), face.w, face.h)
    };
    let setting_carets = [false, true].map(|right| {
        let face = quick_caret_face(right);
        let tex = gpu.create_face(&face);
        (tex, face.w, face.h)
    });
    let settings_hints = [
        hint_face("B", "Back"), arrows_hint_face("Change")
    ].map(|face| {
        let tex = gpu.create_face(&face);
        (tex, face.w)
    });
    let android_home_hints = [hint_face("A", "Set as Home"), hint_face("A", "Change")]
        .map(|face| (gpu.create_face(&face), face.w));
    let screen_size_hint = {
        let face = hint_face("L1+R1", "Size");
        (gpu.create_face(&face), face.w)
    };
    let screen_dark_hints = [
        slot_ui::hint_face_ink("B", "Back", menu_style::DARK_INK),
        slot_ui::hint_face_ink("L1+R1", "Size", menu_style::DARK_INK),
        slot_ui::arrows_hint_face_ink("Change", menu_style::DARK_INK),
    ].map(|face| (gpu.create_face(&face), face.w));
    let screen_key_hints = [hint_face("B", ""), hint_face("L1+R1", ""), arrows_hint_face("")]
        .map(|face| (gpu.create_face(&face), face.w));
    Values { setting_values, library_values, short_values, slot_copy_face, palette_values, shelf_name_faces, emulation_core_labels, menu_pill, menu_opens, update_badge, setting_carets, settings_hints, android_home_hints, screen_size_hint, screen_dark_hints, screen_key_hints }
}

pub(super) struct Parts {
    pub(super) socket_textures: [TexId; Core::ALL.len()],
    pub(super) chip_textures: [TexId; Core::ALL.len()],
    pub(super) chip_blank: TexId,
    pub(super) pak_chip_textures: [TexId; Core::ALL.len()],
    pub(super) pak_chip_blank: TexId,
    pub(super) home_chip_blanks: [TexId; 10],
    pub(super) chip_shadow: TexId,
    pub(super) core_legend_faces: [(TexId, u32); 3],
    pub(super) low_battery_badge: TexId,
    pub(super) core_legend_dark: [(TexId, u32); 3],
    pub(super) toasts: Vec<TexId>,
    pub(super) icons: Vec<TexId>,
    pub(super) link_faces: Vec<TexId>,
    pub(super) bolt_texture: TexId,
    pub(super) bolt_light_texture: TexId,
}

fn parts(gpu: &mut TextureBatch) -> Parts {
    let toasts = Shared::draw(Toast::all().into_iter().collect(), |toast| toast_face(*toast));
    let chip = chip_face(Some(Core::Mgba));
    let chip_texture = gpu.create_face(&chip);
    let socket_textures = Core::ALL.map(|core| {
        let face = socket_face(core);
        gpu.create_face(&face)
    });
    let chip_textures = Core::ALL.map(|core| {
        if core == Core::Mgba { return chip_texture; }
        let face = chip_face(Some(core));
        gpu.create_face(&face)
    });
    let blank = chip_face(None);
    let chip_blank = gpu.create_face(&blank);
    // GB/GBC boards hop their own big pak chip between two footprints.
    let pak_chip_textures = Core::ALL.map(|core| gpu.create_face(&pak_chip_face(Some(core))));
    let pak_chip_blank = gpu.create_face(&pak_chip_face(None));
    let home_chip_blanks = [Platform::Nes, Platform::Snes, Platform::Md, Platform::Sms, Platform::Gg,
        Platform::Ngp, Platform::Ws, Platform::Lynx, Platform::Pokemini, Platform::Pico8]
        .map(|p| gpu.create_face(&slot_ui::home_chip_face(p, None)));
    let shadow = chip_shadow_face();
    let chip_shadow = gpu.create_face(&shadow);
    // The actual Slot legend is a set of three compact keycaps, not
    // oversized menu labels. These are the original Slot UI generators.
    let core_legend_faces = [
        hint_face("B", "Cancel"),
        arrows_hint_face("Swap"),
        hint_face("A", "Choose"),
    ].map(|face| {
        let texture = gpu.create_face(&face);
        (texture, face.w)
    });
    let low_battery_badge = gpu.create_face(&slot_ui::low_battery_badge());
    let dark_ink = menu_style::DARK_INK;
    let core_legend_dark = [
        slot_ui::hint_face_ink("B", "Cancel", dark_ink),
        slot_ui::arrows_hint_face_ink("Swap", dark_ink),
        slot_ui::hint_face_ink("A", "Choose", dark_ink),
    ].map(|face| {
        let texture = gpu.create_face(&face);
        (texture, face.w)
    });

    let toasts: Vec<TexId> = toasts.faces().map(|face| gpu.create_face(&face)).collect();
    // The upstream glyph subset is already packaged. Enable its exact
    // fast-forward badge and rewind progress icon in the Android HUD.
    let icons: Vec<TexId> = Icon::ALL.into_iter().map(|icon| {
        let face = icon_face(icon, slot_ui::HUD_ICON_PX, HUD_INK);
        gpu.create_face(&face)
    }).collect();
    // Exact upstream slot. Link badge glyphs, colour and 24px halo.
    // The HUD already places these in the top-right of the game image,
    // but Android previously never populated its link texture atlas.
    let link_faces: Vec<TexId> = LinkBadge::FACES.into_iter().map(|badge| {
        let glyph = badge.badge().expect("only visible LinkBadge variants");
        let colour = badge.colour().expect("visible LinkBadge has a colour");
        let face = badge_face(glyph, slot_ui::HUD_ICON_PX, colour);
        gpu.create_face(&face)
    }).collect();
    let bolt = icon_face(Icon::Charging, BOLT_PX, slot_ui::footer_ink(false));
    let bolt_texture = gpu.create_face(&bolt);
    let bolt = icon_face(Icon::Charging, BOLT_PX, slot_ui::footer_ink(true));
    let bolt_light_texture = gpu.create_face(&bolt);
    Parts { socket_textures, chip_textures, chip_blank, pak_chip_textures, pak_chip_blank, home_chip_blanks, chip_shadow, core_legend_faces, low_battery_badge, core_legend_dark, toasts, icons, link_faces, bolt_texture, bolt_light_texture }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shared among threads, each word still comes in its own place, drawn
    /// at the panel's scale.
    #[test]
    fn the_menus_words_shared_among_threads_keep_their_order() {
        slot_ui::density::with_scale(2.0, || {
            let shared: Vec<_> = Shared::draw(MENU_TEXT.to_vec(), |label| quick_value_face(label, true)).faces().collect();
            assert_eq!(shared.len(), MENU_TEXT.len());
            for (label, face) in MENU_TEXT.iter().zip(&shared) {
                let own = quick_value_face(label, true);
                assert!((own.w, own.h) == (face.w, face.h) && own.rgba == face.rgba, "{label}");
            }
        });
        assert_eq!(Shared::draw(vec![1, 2], |n: &i32| *n).faces().collect::<Vec<_>>(), [1, 2], "fewer than threads");
    }

    /// A frontend's game waited 0.4 s for slot.'s menus before it started
    /// (Retroid Pocket Nova 2026-12-31): their words are drawn beside GL.
    #[test]
    fn a_frontends_game_does_not_wait_for_the_menus_words() {
        // Alone, and behind a game (on fewer threads).
        for behind in [false, true] {
            let faces = FacesToDraw::new(false).draw(behind);
            let (names, words) = (faces.names.join().unwrap().1, faces.words.join().unwrap().1);
            let link = faces.link.join().unwrap().1;
            let values = faces.values.join().unwrap().1;
            let parts = faces.parts.join().unwrap().1;
            assert_eq!(words.menu_textures.len(), MENU_TEXT.len());
            assert_eq!(values.setting_values.len(), SETTING_VALUE_NAMES.len() + slot_ui::themes::all().len());
            // Each thread kept to its own room: no word shows in another's place.
            let mut ids: Vec<String> = words.menu_textures.iter().chain(&values.setting_values)
                .chain(&values.shelf_name_faces).chain(&link.link_role_faces).map(|f| format!("{:?}", f.0))
                .chain(names.platform_faces.iter().map(|f| format!("{:?}", f.face.unwrap())))
                .chain(parts.chip_textures.iter().chain(&parts.toasts).map(|t| format!("{t:?}"))).collect();
            let all = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), all);
        }
        // Nothing of the start goes to the GPU before its first draw.
        let start = include_str!("startup.rs");
        let new = &start[start.find("pub(super) fn start(").unwrap()..];
        assert!(new.find("gpu.defer_uploads(true)").unwrap() < new.find("upload_start_picture(").unwrap());
        assert!(new.find("FacesToDraw::new").unwrap() < new.find("gpu.enable_context_recovery()").unwrap());
    }
}
