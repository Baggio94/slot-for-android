//! The engine's start: what slot. builds before its first frame (settings,
//! shelves, faces, the textures of the theme on screen) and the pictures
//! made off the GL thread for it (start_pixels). The other themes' console
//! bars follow a few per frame once the first frames are out.
use super::*;

/// What this handheld's first-install defaults depend on. The model is read
/// once, its lock let go: asked twice in one expression, slot. waited for
/// itself and never started (3.5.0-arcade15).
fn this_device(size: (u32, u32)) -> crate::settings::Device {
    let model = DEVICE_NAME.lock().unwrap_or_else(|e| e.into_inner()).1.clone();
    crate::settings::Device {
        konkr: is_konkr(),
        retroid_pocket_classic: RPC_DEFAULT_RESPONSIVE.load(Ordering::Acquire),
        retroid_pocket_nova: crate::settings::Device::is_nova(&model),
        three_two: crate::settings::Device::is_three_two(size),
    }
}

impl Engine {
    pub(super) fn new(library_version: u64, library: Option<&[RomEntry]>) -> Result<Self, String> {
        Self::start(library_version, library, super::frontend::asked_at_start())
    }

    /// `asked`: slot. is opened for a frontend's game, which starts first.
    pub(super) fn start(library_version: u64, library: Option<&[RomEntry]>, asked: bool) -> Result<Self, String> {
        let mut steps = crate::frame_watch::Steps::new();
        let size = panel_size();
        // The canvas stays 480 high and takes the panel's shape (720 wide on
        // the KONKR's 3:2). Text, glyphs and vector art are drawn for the
        // panel, not stretched. Set both before the first face is built.
        slot_gfx::set_canvas_for_panel(size);
        slot_ui::density::set_scale(size.1 as f32 / OUT_H as f32);
        let device = this_device(size);
        // The player's themes before the settings, which may name one.
        let theme_root = PATHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(root, _)| root.clone());
        let theme_problems = theme_root.as_deref().map(themes_ui::load_player_themes).unwrap_or_default();
        if let Some(first) = theme_problems.first() { set_message(format!("Theme {first}")); }
        let mut settings = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .as_ref().map(|(root, _)| Settings::load_for_device(root, device))
            .unwrap_or_else(|| Settings::first_install_defaults_for_device(device));
        settings.own_bezels_by_room(size);
        settings.bezels_3_2_by_room(size);
        settings.bezels_3_2_2_by_room(size);
        settings.bezels_3_5_by_room(size);
        // The slot bars and bezels decode on worker threads while GL starts.
        let bar_theme = settings.appearance.bar_theme();
        // The menus' and shelves' words are drawn beside it too. A frontend's
        // game starts behind a dark screen, and before all of them.
        let dark = !settings.frontend_animation && asked;
        let start_faces = start_faces::FacesToDraw::new(settings.appearance.def().black);
        let start_room = start_faces.room();
        let mut start_left = StartLeft::Waiting {
            faces: start_faces, bar_theme, empty: library.is_none_or(<[_]>::is_empty), seen: None };
        if !dark { start_left.begin(Beside::Nothing); }
        crate::settings::CoreExtras::store(&settings);
        ANDROID_OPTIONS.store(crate::settings::android_options(&settings, slot_cap_device(), slot_cap_centre()), Ordering::Release);
        // General's wallpaper too (a blur takes a moment): Default's mosaic
        // follows the shelf on screen, not known yet, and is made once the
        // engine is (with_shelf_wallpapers).
        let visuals_root = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .as_ref().map(|(root, _)| root.clone());
        let general_wallpaper = {
            let (root, pick, look) = (visuals_root.clone(), settings.wallpaper.clone(), settings.wallpaper_look);
            let theme = settings.appearance.def();
            let make = move || wallpaper_pixels(root.as_deref(), &pick, look, None, theme);
            std::thread::Builder::new().name("slot-wallpaper-start".into()).spawn(make.clone())
                .map_err(|_| make)
        };
        let mut gpu = Compositor::new(&AndroidSurface { size }).map_err(|e| e.to_string())?;
        steps.mark("gl");
        let mut controls = PATHS.lock().unwrap_or_else(|e| e.into_inner())
            .as_ref().map(|(root, _)| crate::controls::Controls::load(root))
            .unwrap_or_default();
        // Until Android lists the controllers: L3/R3 only if seen before.
        controls.hotkeys.sticks = controls.builtin_sticks;
        // Upstream Slot delegates colour correction to libretro core options.
        // Disable the dev13 approximate GPU grade to avoid double correction.
        gpu.enable_context_recovery();
        gpu.keep_room(start_room);
        // Nothing is on screen yet: a picture goes to the GPU once it is, or
        // a few a frame after (prepare_visible). A frontend's game starts
        // first.
        gpu.defer_uploads(true);
        // Bind the palette to this renderer's thread before the first draw.
        // A matching global fallback must not leave the local palette unset.
        menu_style::set_palette(None);
        menu_style::set_oled(settings.appearance.def().black);
        gpu.set_colour_correction(false);
        FF_AUDIO_ENABLED.store(settings.ff_sound, Ordering::Release);
        let custom_wallpaper_present = visuals_root.as_deref()
            .is_some_and(|root| root.join("Wallpapers/user.png").is_file());
        let user_wallpaper_stamp = visuals_root.as_deref().and_then(user_wallpaper_stamp);
        let (wallpaper_pixels, wallpaper_personal) = match general_wallpaper {
            Ok(worker) => worker.join().unwrap_or((None, false)),
            Err(make) => make(),
        };
        steps.mark("settings and wallpaper read");
        let wallpaper_top_luma = wallpaper_pixels.as_deref()
            .map(|rgba| slot_ui::top_line_luma(rgba, slot_ui::native_w()));
        let wallpaper_texture = wallpaper_pixels.map(|rgba|
            gpu.create_texture(slot_ui::native_w(), slot_ui::native_h(), &rgba));
        steps.mark("wallpaper upload");
        let (pictures, later_pictures) = match &mut start_left {
            StartLeft::Coming { pictures, .. } if !dark =>
                pictures.take().map(start_pictures).expect("the start pictures"),
            _ => (StartJob::all().iter().map(|_| None).collect(), std::sync::mpsc::channel().1),
        };
        steps.mark("start pictures");
        // A picture that follows gets an empty texture now, its pixels once
        // the first frames are out (upload_pending_bars).
        let mut pixels = pictures.into_iter().enumerate();
        let mut pending_bars = Vec::new();
        let mut next = |gpu: &mut Compositor| match pixels.next().expect("every start picture") {
            (_, Some(picture)) => upload_start_picture(gpu, picture),
            (job, None) => {
                let tex = gpu.create_texture(1, 1, &[0; 4]);
                pending_bars.push((tex, job));
                tex
            }
        };
        // Both official themes are cached once. Toggling doesn't allocate
        // textures on the GL thread or shift the original Slot animation.
        let slot_dark_faces = (next(&mut gpu), next(&mut gpu));
        let slot_light_faces = (next(&mut gpu), next(&mut gpu));
        let footer_inked_dark_at_start = settings.appearance.def().light;
        // The console bars of the theme on screen now; the other two themes'
        // (two thirds of them) follow after the first frames, a few at a
        // time (3.3.2: faster start). Their textures exist already.
        let home_slot_themes = [(); slot_ui::bitmaps::BAR_THEMES].map(|_|
            [(); slot_ui::bitmaps::CONSOLE_SLOTS].map(|_| (next(&mut gpu), next(&mut gpu))));
        steps.mark("slot bars");
        let home_slot_faces = home_slot_themes[bar_theme];
        // The home consoles' bars are open recesses like the GB/GBA bar
        // (Siham 2026-11-02): no flap or doors close them any more.
        let home_closers: [Option<slot_ui::SlotCloser>; 4] = [None; 4];
        let slot_faces = Some(if settings.appearance.def().light { slot_light_faces } else { slot_dark_faces });
        // Official 720x480 GB/GBC screen bezels, sampled once for KONKR.
        let gb_bezel_tex = next(&mut gpu);
        let gbc_bezel_tex = next(&mut gpu);

        steps.mark("bezels");
        let mut shelves = Vec::new();

        // First-run empty shelf: never synthesize fake demo cartridges.
        let organization = crate::organizer::load(visuals_root.as_deref());
        let (systems, video_carts) = library_carts(library, visuals_root.as_deref(), &organization);
        for carts in systems { shelves.push(Shelf::new_by_title(carts)); }
        // The rack following all supported systems mirrors ten recent ROMs.
        // Do not modify the system shelves or their ROM roots.
        let recent_ids=visuals_root.as_deref().map(crate::recents::load)
            .unwrap_or_default();
        let system_carts: Vec<&[slot_store::Cart]> = shelves.iter()
            .take(Platform::ALL.len()).map(|shelf| shelf.carts.as_slice())
            .chain(std::iter::once(video_carts.as_slice())).collect();
        let recent_carts=crate::recents::carts(&recent_ids, &system_carts);
        shelves.push(Shelf::new(if settings.show_recents {
            recent_carts
        } else { Vec::new() }));
        // The Favorites rack contains cartridges from every supported system.
        // URI identity keeps identical ROM filenames in distinct folders separate.
        let favorite_ids=visuals_root.as_deref().map(crate::favorites::load)
            .unwrap_or_default();
        let system_carts: Vec<&[slot_store::Cart]> = shelves.iter()
            .take(Platform::ALL.len()).map(|shelf| shelf.carts.as_slice())
            .chain(std::iter::once(video_carts.as_slice())).collect();
        let favorite_carts=crate::favorites::carts(&favorite_ids, &system_carts);
        shelves.push(Shelf::new_by_title(favorite_carts));
        debug_assert_eq!(shelves.len(), VIDEO_RACK);
        shelves.push(Shelf::new_by_title(video_carts));
        // Library > RomM's page has its rack but no shelf: an empty one
        // keeps the 3.0 test shelf at its own rack (3.0.0-cartes1).
        shelves.push(Shelf::new(Vec::new()));
        debug_assert_eq!(shelves.len(), TEST_RACK);
        shelves.push(Shelf::new(if settings.test_shelf { test_carts() } else { Vec::new() }));
        debug_assert_eq!(shelves.len(), COLLECTION_BASE);
        let sources: Vec<&[slot_store::Cart]> = shelves.iter().take(Platform::ALL.len())
            .chain(shelves.get(VIDEO_RACK)).map(|s| s.carts.as_slice()).collect();
        let collections = organization.racks(&sources);
        for carts in collections { shelves.push(Shelf::new_by_title(carts)); }

        // Original Slot names, not abbreviations: Game Boy Advance,
        // Game Boy, Game Boy Color. Keep the existing 3x antialiased 16px
        // font, centered placement and official 200/1200/800ms fade.
        // Cache textures once rather than rebuilding on every L1/R1.
        steps.mark("library");
        let collection_faces = (0..COLLECTION_COUNT).map(|slot| {
            let collection = organization.collection(slot)?;
            let name = platform_name_face(&collection.name);
            let platform = Printed::new(gpu.create_face(&name), name.w);
            let tile = quick_value_face(&collection.name, true);
            Some((collection.name.clone(), platform, (gpu.create_face(&tile), tile.w, tile.h)))
        }).collect();

        steps.mark("collections");
        let gba = next(&mut gpu);
        let gb = next(&mut gpu);
        let gbc = next(&mut gpu);
        let home_shadows = slot_ui::HomeMould::ALL.map(|m| (m, next(&mut gpu)));
        steps.mark("shadows");
        for shelf in &mut shelves {
            shelf.set_shadow(gba);
            shelf.set_gb_shadow(GbShell::Notched, gb);
            shelf.set_gb_shadow(GbShell::Rounded, gbc);
            for (m, tex) in home_shadows { shelf.set_home_shadow(m, tex); }
            shelf.mark_starred(|cart|crate::favorites::holds(&favorite_ids,
                cart.rom.to_string_lossy().as_ref()));
        }

        steps.mark("shelf faces");
        let wallpaper_name_face = match &settings.wallpaper {
            crate::settings::WallpaperPick::File(_) => {
                let name = settings.wallpaper.label();
                let short: String = name.chars().take(18).collect();
                let face = quick_value_face(&short, true);
                Some((gpu.create_face(&face), face.w, face.h))
            }
            _ => None,
        };
        // Rasterize the detailed barcode About label only when opened.
        // Creating SVG / fonts during every cold boot needlessly delays shelf.
        let about_texture = None;
        // Both shadow algorithms share the existing raster workers.
        for shelf in &mut shelves {
            shelf.set_cart_shadow_level(settings.cart_shadow);
        }
        // Use the original Slot toast faces and HUD, not Android text banners.
        let hud = Hud::new();
        let none = gpu.create_texture(1, 1, &[0; 4]);
        // Drawn beside GL: put in place by wear_start.
        let start_faces::Names { platform_faces, recents_platform_face, favorites_platform_face, video_platform_face, test_platform_face, .. } = start_faces::Undrawn::undrawn(none);
        let start_faces::Words { link_marks, menu_textures, menu_hints, about_logs_hint, first_run_hint, shelf_no_games_hint, onboarding_note, shelf_status_faces, shelf_status_start, all_hidden_hint, game_menu_hints } = start_faces::Undrawn::undrawn(none);
        let start_faces::LinkWords { link_role_faces, link_step_faces, link_fail_faces, link_connected_face, link_switch_hints, link_hints, link_connected_hints, link_failed_hints, link_inet_hints, net_switch_faces, link_swap_icon } = start_faces::Undrawn::undrawn(none);
        let start_faces::Values { setting_values, library_values, short_values, slot_copy_face, palette_values, shelf_name_faces, emulation_core_labels, menu_pill, menu_opens, update_badge, setting_carets, settings_hints, android_home_hints, screen_size_hint, screen_dark_hints, screen_key_hints } = start_faces::Undrawn::undrawn(none);
        let start_faces::Parts { socket_textures, chip_textures, chip_blank, pak_chip_textures, pak_chip_blank, home_chip_blanks, chip_shadow, core_legend_faces, low_battery_badge, core_legend_dark, bolt_texture, bolt_light_texture, .. } = start_faces::Undrawn::undrawn(none);
        // On a GBA-only library do not begin on an empty GB or GBC shelf.
        steps.mark("faces");
        let saved_focus=visuals_root.as_deref().and_then(crate::selection::load);
        let active=saved_focus.as_ref().and_then(|focus|restore_saved_focus(&mut shelves,focus))
            .unwrap_or_else(||shelves.iter().position(|s|!s.carts.is_empty()).unwrap_or(0));
        let now = Instant::now();
        let has_multiple_systems = shelves.iter().filter(|s| !s.carts.is_empty()).count() > 1;
        steps.mark("rest");
        crate::game::log_launch_timing(&steps.line());
        // All themes stay preloaded. Pack only the static CPU recovery copies
        // after startup uploads, not on the GL thread or for live cart faces.
        if let Some(tex) = wallpaper_texture { gpu.pack_static_recovery(tex); }
        for (back, front) in std::iter::once(slot_dark_faces)
            .chain(std::iter::once(slot_light_faces))
            .chain(home_slot_themes.iter().flatten().copied()) {
            gpu.pack_static_recovery(back);
            gpu.pack_static_recovery(front);
        }
        gpu.defer_uploads(false);
        let mut engine = Self {
            gpu,
            size,
            shelves,
            organization,
            collection_faces,
            collection_return: if active < COLLECTION_BASE { active } else { 0 },
            last_collection_rack: (active>=COLLECTION_BASE).then_some(active),
            shelves_back_hold: None,
            menu_back_hold: None,
            organizer_hold: None,
            organizer_hold_fired: None,
            tab_strip_start: std::cell::Cell::new(0),
            shelf_toast_y: None,
            org_page: organizer_ui::OrgPage::Folder,
            org_stack: Vec::new(),
            org_return: ShelfOverlay::None,
            system_settings_return: None,
            org_scopes: None,
            ra_popup: Default::default(),
            shelves_back_fired: false,
            collection_picker: None,
            collection_edit:None,
            collection_edit_fan:Vec::new(),
            ghosts: Default::default(),
            leaving: Vec::new(),
            label_scene: None,
            scene_textures: Default::default(),
            label_arrivals: Vec::new(),
            label_fetch: None,
            share_out: None,
            share_in: None,
            share_tex: None,
            hidden_badge: None,
            share: Default::default(),
            group_slide: None,
            last_swipe_hidden: None,
            two_finger_lift: None,
            edit_touch: None,
            edit_move_dx: 0.0,
            edit_move_settle: None,
            studio_tap: None,
            collection_edit_started:Instant::now(),
            collection_edit_faces:None,
            collection_picker_faces: None,
            last_collection_target: None,
            active,
            inserted: false,
            progress: 0.0,
            refusal: None,
            insert_started: None,
            screen_power: 0.0,
            exiting_screen: false,
            eject_hold_remaining: 0.0,
            select_down_at: None,
            select_home_consumed: false,
            select_chorded: false,
            select_forwarded: false,
            select_tap_frames: 0,
            chord_releases: 0,
            right_centred: Default::default(),
            stick_ways: Default::default(),
            ff_chord: false,
            c_mode_at: None,
            born: now,
            last: now,
            library_version,
            has_library: library.is_some(),
            library_has_games: library.is_some_and(|entries| !entries.is_empty()),
            texture_cache: VecDeque::new(),
            cast_shadows: std::collections::HashMap::new(),
            relabel: VecDeque::new(),
            relabelled: Vec::new(),
            last_cart_navigation: now,
            cart_render: CartRender::start(visuals_root.as_deref(), settings.cart_shadow)?,
            clear_material: None,
            game: None,
            pending_game: None,
            link_identity: None,
            link_role: LinkRow::Host,
            link_mode: LinkKind::Cable,
            link_mode_override: None,
            link_phase: LinkMenu::Pick(LinkRow::Host),
            link_entry: LinkEntry::GameMenu,
            link_end_toast: None,
            link_worked_at: 0,
            link_starter: None,
            link_inet: Default::default(),
            link_inet_face: None,
            link_inet_face_text: String::new(),
            link_art: None,
            arcade_link: Default::default(),
            arcade_board: (String::new(), crate::settings::Bezel::ArcadeClassics),
            link_marks,
            ra_service: None,
            ra_signing_out: false,
            buttons: 0,
            controls,
            pad_devices: Vec::new(),
            pad_held: Default::default(),
            buttons2: 0,
            unseen2: 0,
            held_releases2: 0,
            more_players: Default::default(),
            controls_listen: None,
            controls_faces: Default::default(),
            controls_spare_faces: Vec::new(),
            controls_hint_faces: Default::default(),
            ink_hints: Vec::new(),
            hint_ink: None,
            hint_swap_ab: false,
            controls_view: Default::default(),
            cheat_sources: Vec::new(),
            cheat_source: 0,
            port2_remote_noticed: false,
            builtin_seen: false,
            controls_rev: 0,
            layouts_for: None,
            hk_mod_down: false,
            hk_chorded: false,
            hk_forwarded: false,
            hk_releases: Default::default(),
            hk_listen_mod: false,
            menu_reveal_at: None,
            states_from_menu: false,
            mode_double_press: false,
            footer: 0.0,
            screen_closing: false,
            screen_direct: false,
            screen_ratio_row: None,
            screen_hotkey_held: false,
            frame_blend: Default::default(),
            big_cores: Default::default(),
            dither_blend: Default::default(),
            tilt: Default::default(),
            tilt_on: false,
            unseen_presses: 0,
            held_releases: 0,
            ff_held: false,
            ff_latched: false,
            ff_last_release: None,
            rewind_held: false,
            rewind_accum: 0.0,
            awaiting_game: false,
            android_handed: false,
            android_powering: false,
            android_back_at: None,
            android_lid: false,
            android_since: None,
            requested_uri: None,
            prepared_rom: None,
            ahead_rom: None,
            ahead_open: false,
            game_accum: 0.0,
            ra_clock: crate::ra_clock::Clock::default(),
            ra_sync_steps: crate::ra_sync::VsyncSteps::default(),
            ra_resampler: crate::ra_sync::Resampler::default(),
            ra_resampled: Vec::with_capacity(4096),
            gap_fill: Default::default(),
            gap_filled: Vec::new(),
            ff_music: Default::default(),
            ff_log: Default::default(),
            ff_sound_speed: Default::default(),
            home_pcm_resampler: crate::ra_sync::Resampler::default(),
            link_audio_tail: Vec::new(),
            link_waits: 0,
            home_pcm_active: false,
            ra_adjust: 1.0,
            frame_delay: crate::ra_sync::FrameDelay::default(),
            frame_delay_used_ns: None,
            perf_last: now,
            stats: Default::default(),
            perf_rendered: 0,
            perf_emulated: 0,
            perf_catchup: 0,
            perf_step0: 0,
            perf_step1: 0,
            perf_step_multi: 0,
            external_pending: false,
            overlay: ShelfOverlay::None,
            studio: None,
            cart_library: None,
            apps: Default::default(),
            romm: None,
            triggers: Default::default(),
            touch: None,
            shelves_grid: Default::default(),
            studio_flight: None,
            studio_when_settled: false,
            gba_video: false,
            studio_pool: Vec::new(),
            settings,
            game_emulation: None,
            emulation_core_labels,
            video_mode: VideoMode::Actual,
            pokedaisy_view: crate::pokedaisy_view::View::Expand,
            pokedaisy_intro: true,
            screen_ready: None,
            disk_fill: (0, 0, 0, 0),
            pokedaisy_hud: Default::default(),
            touch_stick: Default::default(),
            frontend: Default::default(),
            pokedaisy_menu: false,
            wallpaper_texture,
            wallpaper_personal,
            wallpaper_top_luma,
            shelf_wallpaper_texs: Vec::new(),
            shelf_wallpaper_ready: Vec::new(),
            shelf_wallpaper_luma: Vec::new(),
            shelf_wallpaper_personal: Vec::new(),
            shelf_wallpaper_rx: None,
            wallpaper_rx: None,
            wallpaper_name_face,
            wallpaper_edit: None,
            wallpaper_import: None,
            wallpaper_edit_face: None,
            collection_name_face: None,
            shelf_name_faces,
            slot_faces,
            slot_dark_faces,
            home_slot_faces,
            home_slot_themes,
            pending_bars,
            later_pictures,
            start_left: Some(start_left),
            footer_inked_dark: footer_inked_dark_at_start,
            home_closers,
            slot_light_faces,
            gb_bezel_tex,
            gbc_bezel_tex,
            fitted_bezels: Vec::new(),
            launch_shape: None,
            picture_top: false,
            custom_shown: None,
            custom_failed: None,
            theme_problems,
            custom_overlay_faces: std::collections::HashMap::new(),
            custom_shader_faces: std::collections::HashMap::new(),
            android_home_face: None,
            android_home_seen: String::new(),
            android_home_hints,
            custom_shader_on: None,
            custom_shader_trying: false,
            custom_wallpaper_present,
            user_wallpaper_stamp,
            screenshot_requested: false,
            setting_values,
            default_cores: Platform::ALL.map(|platform| core_selection::default_choices(platform)[0]),
            system_video_modes: Platform::ALL.map(|platform| video_mode::default_mode(platform, panel_size())),
            palette_values,
            setting_carets,
            caret_mid: slot_ui::quick_caret_mid(),
            settings_hints,
            screen_size_hint,
            screen_dark_hints,
            screen_key_hints,
            about_texture,
            update_status: 0,
            update_auto: true,
            update_installed_face: None,
            update_version_face: None,
            menu_seen: 0,
            menu_opened: now,
            pause_rests: false,
            marquee: std::cell::Cell::new(None),
            title_marquee: std::cell::Cell::new(None),
            menu_cursor_y: 0.0,
            menu_scroll_top: 0,
            menu_scroll_y: 0.0,
            menu_pill,
            pill_band: std::cell::Cell::new(None),
            menu_opens,
            update_badge,
            library_values,
            slot_copy_face,
            slot_copy_shown: -1,
            task_pill_rev: 0,
            task_pill: Vec::new(),
            task_pill_face: None,
            task_pill_key: String::new(),
            shelf_toast: None,
            shelf_toast_face: None,
            shelf_toast_key: String::new(),
            missing_mix: if ROMS_MISSING.load(Ordering::Acquire) { 1.0 } else { 0.0 },
            missing_at: Instant::now(),
            menu_paths: Default::default(),
            menu_side: None,
            menu_textures,
            short_values,
            menu_hints,
            about_logs_hint,
            first_run_hint,
            onboarding_note,
            shelf_no_games_hint,
            shelf_status: 0,
            scan_progress: (0, 0),
            scan_count: None,
            scan_count_text: String::new(),
            shelf_status_faces,
            shelf_status_start,
            all_hidden_hint,
            game_menu_hints,
            link_role_faces,
            link_step_faces,
            link_fail_faces,
            link_connected_face,
            link_hints,
            link_switch_hints,
            link_swap_icon,
            net_switch_faces,
            net_switch_t: 0.0,
            link_connected_hints,
            link_failed_hints,
            link_inet_hints,
            board_texture: None,
            picker_three: None,
            pak_three_textures: None,
            picker_mould_chips: None,
            picker_mould_cores: None,
            picker_mould_cache: None,
            picker_board_ready: None,
            picker_board_rx: None,
            picker_lid: (None, false),
            picker_clear_shadows: std::collections::HashMap::new(),
            picker: None,
            picker_auto_seat: None,
            socket_textures,
            chip_textures,
            chip_blank,
            pak_chip_textures,
            pak_chip_blank,
            home_chip_blanks,
            chip_shadow,
            core_legend_faces,
            core_legend_dark,
            a_down_at: None,
            home_launch_held: false,
            fresh_launch: false,
            launch_tip: None,
            mode_down_at: None,
            lid_covered: false,
            lid_shelf_index: None,
            lid_t: 0.0,
            lid_shelves: None,
            lid_ticks: 0,
            lid_faces: Default::default(),
            lid_clock_faces: Default::default(),
            lid_title_started: None,
            play_time: 0.0,
            select_physical: false,
            combo_releases: 0,
            eject_sound_armed: false,
            mode_last_tap: None,
            polaroids: None,
            photo_textures: Vec::new(),
            states_legend: None,
            polaroid_title_texture: None,
            hud,
            clock_text: String::new(),
            date_text: String::new(),
            last_system_status_rev: 0,
            clock_texture: None,
            clock_face: Printed::default(),
            battery_percent: None,
            battery_low_shown: false,
            low_battery_badge,
            battery_texture: None,
            battery_face: Printed::default(),
            battery: None,
            bolt_texture,
            bolt_light_texture,
            letter_texture: None,
            letter_face: Printed::default(),
            letter_shown_at: None,
            platform_faces,
            recents_platform_face,
            favorites_platform_face,
            video_platform_face,
            test_platform_face,
            focus_seen: None,
            focus_dirty_since: None,
            menu_held: None,
            menu_repeat_dispatch: false,
            platform_shown_at: has_multiple_systems.then_some(now),
            selected_title_name: String::new(),
            selected_title_face: Printed::default(),
            selected_title_texture: None,
        };
        if !dark { engine.wear_start(); }
        Ok(engine.with_shelf_wallpapers(visuals_root.as_deref()))
    }

    /// The shelf's pictures and the menus' words in their place, waited for
    /// if they aren't all drawn. Once: the engine is made without them.
    pub(super) fn wear_start(&mut self) {
        let Some(mut left) = self.start_left.take() else { return };
        let asked_at = Instant::now();
        left.begin(Beside::Nothing);
        let StartLeft::Coming { faces, pictures } = left else { return };
        if let Some(pictures) = pictures {
            let (made, later) = start_pictures(pictures);
            self.later_pictures = later;
            for (job, picture) in made.into_iter().enumerate() {
                let Some(picture) = picture else { continue };
                let Some(at) = self.pending_bars.iter().position(|(_, pending)| *pending == job) else { continue };
                let (tex, _) = self.pending_bars.swap_remove(at);
                let (rgba, w, h) = match picture {
                    StartPicture::Texture(rgba, w, h) => (rgba, w, h),
                    StartPicture::Face(face) => { let (w, h) = slot_ui::Face::texels(&face); (face.rgba, w, h) }
                };
                self.gpu.update_texture_owned(tex, w, h, rgba);
                if matches!(StartJob::all()[job], StartJob::Band(_) | StartJob::ConsoleBand(..)) {
                    self.gpu.pack_static_recovery(tex);
                }
            }
        }
        let (names, words, link, values, parts) = faces.place(&mut self.gpu);
        let start_faces::Names { platform_faces, recents_platform_face, favorites_platform_face, video_platform_face, test_platform_face, marquee_off, star } = names;
        self.platform_faces = platform_faces;
        self.recents_platform_face = recents_platform_face;
        self.favorites_platform_face = favorites_platform_face;
        self.video_platform_face = video_platform_face;
        self.test_platform_face = test_platform_face;
        let start_faces::Words { link_marks, menu_textures, menu_hints, about_logs_hint, first_run_hint, shelf_no_games_hint, onboarding_note, shelf_status_faces, shelf_status_start, all_hidden_hint, game_menu_hints } = words;
        self.link_marks = link_marks;
        self.menu_textures = menu_textures;
        self.menu_hints = menu_hints;
        self.about_logs_hint = about_logs_hint;
        self.first_run_hint = first_run_hint;
        self.shelf_no_games_hint = shelf_no_games_hint;
        self.onboarding_note = onboarding_note;
        self.shelf_status_faces = shelf_status_faces;
        self.shelf_status_start = shelf_status_start;
        self.all_hidden_hint = all_hidden_hint;
        self.game_menu_hints = game_menu_hints;
        let start_faces::LinkWords { link_role_faces, link_step_faces, link_fail_faces, link_connected_face, link_switch_hints, link_hints, link_connected_hints, link_failed_hints, link_inet_hints, net_switch_faces, link_swap_icon } = link;
        self.link_role_faces = link_role_faces;
        self.link_step_faces = link_step_faces;
        self.link_fail_faces = link_fail_faces;
        self.link_connected_face = link_connected_face;
        self.link_switch_hints = link_switch_hints;
        self.link_hints = link_hints;
        self.link_connected_hints = link_connected_hints;
        self.link_failed_hints = link_failed_hints;
        self.link_inet_hints = link_inet_hints;
        self.net_switch_faces = net_switch_faces;
        self.link_swap_icon = link_swap_icon;
        let start_faces::Values { setting_values, library_values, short_values, slot_copy_face, palette_values, shelf_name_faces, emulation_core_labels, menu_pill, menu_opens, update_badge, setting_carets, settings_hints, android_home_hints, screen_size_hint, screen_dark_hints, screen_key_hints } = values;
        self.setting_values = setting_values;
        self.library_values = library_values;
        self.short_values = short_values;
        self.slot_copy_face = slot_copy_face;
        self.palette_values = palette_values;
        self.shelf_name_faces = shelf_name_faces;
        self.emulation_core_labels = emulation_core_labels;
        self.menu_pill = menu_pill;
        self.menu_opens = menu_opens;
        self.update_badge = update_badge;
        self.setting_carets = setting_carets;
        self.settings_hints = settings_hints;
        self.android_home_hints = android_home_hints;
        self.screen_size_hint = screen_size_hint;
        self.screen_dark_hints = screen_dark_hints;
        self.screen_key_hints = screen_key_hints;
        let start_faces::Parts { socket_textures, chip_textures, chip_blank, pak_chip_textures, pak_chip_blank, home_chip_blanks, chip_shadow, core_legend_faces, low_battery_badge, core_legend_dark, toasts, icons, link_faces, bolt_texture, bolt_light_texture } = parts;
        self.socket_textures = socket_textures;
        self.chip_textures = chip_textures;
        self.chip_blank = chip_blank;
        self.pak_chip_textures = pak_chip_textures;
        self.pak_chip_blank = pak_chip_blank;
        self.home_chip_blanks = home_chip_blanks;
        self.chip_shadow = chip_shadow;
        self.core_legend_faces = core_legend_faces;
        self.low_battery_badge = low_battery_badge;
        self.core_legend_dark = core_legend_dark;
        self.bolt_texture = bolt_texture;
        self.bolt_light_texture = bolt_light_texture;
        for shelf in &mut self.shelves {
            shelf.set_marquee_off(marquee_off);
            shelf.set_star(star.0, star.1, star.2);
        }
        self.hud.set_toasts(toasts);
        self.hud.set_icons(icons);
        // Exact upstream slot. Link badge glyphs, colour and 24px halo.
        // The HUD already places these in the top-right of the game image,
        // but Android previously never populated its link texture atlas.
        self.hud.set_link_faces(link_faces);
        crate::log_info(&format!("Shelf and menus drawn {} ms after the start, waited for {} ms",
            self.born.elapsed().as_millis(), asked_at.elapsed().as_millis()));
    }

    /// A frontend's game behind its dark screen: asked of Android and opened
    /// without the shelf nobody sees (0.1 s of the launch, Retroid Pocket
    /// Nova 2026-12-31). True while it is all there is to do; the shelf and
    /// the menus are whole before anything else is done or shown. They are
    /// only begun once the game has been seen a moment (begins_behind): two
    /// dozen threads beside its core's slowed it by half (Mario 64, 140 ms
    /// instead of 62 there).
    pub(super) fn step_dark_start(&mut self) -> bool {
        const GAME_FIRST: Duration = Duration::from_millis(1000);
        let playing = self.plays_before_the_menus();
        let hotkey = self.controls.hotkeys.hotkey_button();
        let Some(left) = &mut self.start_left else { return false };
        if playing {
            if self.screen_power > 0.0 {
                let wanted = super::frontend::asks_for_a_menu(
                    &INPUT.lock().unwrap_or_else(|e| e.into_inner()), hotkey);
                // A menu wanted now has every processor.
                if wanted { left.begin(Beside::Nothing); }
                else if left.begins_behind(Instant::now()) { left.begin(Beside::Game); }
            }
        // A game long to read (a big one, a question) leaves them the time.
        } else if self.born.elapsed() >= GAME_FIRST { left.begin(Beside::Reading); }
        let ready = left.ready();
        if playing {
            if ready { self.wear_start(); }
            return false;
        }
        let alone = {
            let mut input = INPUT.lock().unwrap_or_else(|e| e.into_inner());
            let asked = self.frontend_dark() || input.iter().any(|i| matches!(i, Input::FrontendLaunch(_)));
            let alone = !ready && asked && self.overlay == ShelfOverlay::None && self.game.is_none()
                && !self.exiting_screen && !self.lid_covered && self.lid_t == 0.0;
            alone.then(|| super::frontend::ahead_of_the_shelf(&mut input))
        };
        let Some(events) = alone else { self.wear_start(); return false };
        self.last = Instant::now();
        for event in events { self.handle(event); }
        self.step_frontend();
        self.open_core_during_insert();
        if self.game.is_some() || !self.frontend_dark() {
            self.menus_if_needed();
            return false;
        }
        self.draw_hold_scene();
        true
    }

    /// A frontend's game is all there is on screen: it plays, and nothing of
    /// the shelf or the menus shows.
    fn plays_before_the_menus(&self) -> bool {
        self.game.is_some() && self.frontend_dark() && self.overlay == ShelfOverlay::None
            && !self.exiting_screen && !self.lid_covered && self.lid_t == 0.0
    }

    /// The shelf and the menus at once if something of them may show now.
    pub(super) fn menus_if_needed(&mut self) {
        if self.start_left.is_some() && !self.plays_before_the_menus() { self.wear_start(); }
    }

    /// What came in since the last frame. While the shelf and the menus are
    /// being drawn behind a game just started, only what the game needs, its
    /// buttons too: the rest follows, in its order, within the second.
    pub(super) fn waiting_inputs(&mut self) -> Vec<Input> {
        let hotkey = self.controls.hotkeys.hotkey_button();
        let mut input = INPUT.lock().unwrap_or_else(|poison| poison.into_inner());
        // slot. left, or put away: the game is saved now, not later.
        let leaves = input.iter().any(|i| matches!(i, Input::Exit | Input::Suspend | Input::Reset));
        if self.start_left.is_none() || leaves { return input.drain(..).collect(); }
        super::frontend::ahead_of_the_menus(&mut input, hotkey)
    }

    pub(super) fn with_shelf_wallpapers(mut self, root: Option<&Path>) -> Self {
        if self.settings.wallpaper.is_mosaic() {
            self.reload_wallpaper(root);
        } else {
            self.reload_shelf_wallpapers(root);
        }
        self
    }

    /// Up to `limit` of the start pictures that follow (the other bar
    /// themes' console bars) to the GPU, those ready now; `usize::MAX`
    /// waits for them all.
    pub(super) fn upload_pending_bars(&mut self, limit: usize) {
        use std::sync::mpsc::TryRecvError;
        // Behind a frontend's game their worker has not begun, or is not
        // listened to yet: it was taken for a dead one, and every picture
        // made here, on the game's thread (Mario 64 stood still for 0.25 s
        // as it came on, Retroid Pocket Nova 2027-01-01).
        if self.start_left.is_some() {
            if limit != usize::MAX { return; }
            self.wear_start();
        }
        for _ in 0..limit.min(self.pending_bars.len()) {
            let ready = if limit == usize::MAX {
                self.later_pictures.recv().map_err(|_| TryRecvError::Disconnected)
            } else { self.later_pictures.try_recv() };
            let (job, picture) = match ready {
                Ok(ready) => ready,
                Err(TryRecvError::Empty) => return,
                // Its worker is gone: made here, so no bar stays empty.
                Err(TryRecvError::Disconnected) => {
                    let Some(&(_, job)) = self.pending_bars.first() else { return };
                    (job, StartJob::all()[job].make())
                }
            };
            let Some(at) = self.pending_bars.iter().position(|(_, pending)| *pending == job) else { continue };
            let (tex, _) = self.pending_bars.swap_remove(at);
            match picture {
                StartPicture::Texture(rgba, w, h) => self.gpu.update_texture(tex, w, h, &rgba),
                StartPicture::Face(face) => self.gpu.update_face(tex, &face),
            }
            self.gpu.pack_static_recovery(tex);
        }
    }
}

/// A picture the cold renderer starts with, made off the GL thread (beta41): the slot bars in both themes, every console's bars in
/// the three bar themes, the GB and GBC bezels, the carts' shadows. In
/// upload order.
pub(super) enum StartJob { Band(&'static [u8]), ConsoleBand(&'static [u8],usize,bool), Bezel(bool), Shadow(Option<GbShell>), HomeShadow(slot_ui::HomeMould) }

/// A StartJob's result, ready for the GPU.
pub(super) enum StartPicture { Texture(Vec<u8>, u32, u32), Face(slot_ui::CartFace) }

impl StartJob {
    /// The bar theme a console's bar belongs to, by its place in all().
    fn bar_theme(job: usize) -> Option<usize> {
        let bars = 2 * slot_ui::bitmaps::CONSOLE_SLOTS;
        job.checked_sub(4).map(|at| at / bars).filter(|theme| *theme < slot_ui::bitmaps::BAR_THEMES)
    }

    /// The jobs the first frame shows, then those that can follow it, the
    /// soonest seen first: the other themes' bars. On the first start of
    /// all, the shelf is empty: only slot.'s own bar and the bezels wait.
    fn first_and_later(bar_theme: usize, first_start: bool) -> (Vec<usize>, Vec<usize>) {
        let jobs = StartJob::all();
        let (first, mut later): (Vec<usize>, Vec<usize>) = (0..jobs.len()).partition(|&job|
            match (&jobs[job], first_start) {
                (StartJob::Band(_) | StartJob::Bezel(_), _) => true,
                (_, true) => false,
                (_, false) => StartJob::bar_theme(job).is_none_or(|theme| theme == bar_theme),
            });
        later.sort_by_key(|&job| StartJob::bar_theme(job).is_some_and(|theme| theme != bar_theme));
        (first, later)
    }

    fn all() -> Vec<StartJob> {
        use slot_ui::bitmaps::{home_slot_png, slot_bar_png};
        let mut jobs = Vec::new();
        for light in [false, true] {
            let (back, front) = slot_bar_png(light);
            jobs.extend([StartJob::Band(back), StartJob::Band(front)]);
        }
        for theme in 0..3 {
            for family in 0..slot_ui::bitmaps::CONSOLE_SLOTS {
                let (back, front) = home_slot_png(family, theme);
                jobs.extend([StartJob::ConsoleBand(back,family,false), StartJob::ConsoleBand(front,family,true)]);
            }
        }
        jobs.extend([StartJob::Bezel(false), StartJob::Bezel(true)]);
        jobs.extend([StartJob::Shadow(None), StartJob::Shadow(Some(GbShell::Notched)),
            StartJob::Shadow(Some(GbShell::Rounded))]);
        jobs.extend(slot_ui::HomeMould::ALL.map(StartJob::HomeShadow));
        jobs
    }

    fn make(&self) -> StartPicture {
        match *self {
            StartJob::Band(png) | StartJob::ConsoleBand(png,_,_) => {
                let (rgba, w, h) = slot_ui::native_png(
                    png, slot_ui::bitmaps::SLOT_W, slot_ui::bitmaps::SLOT_H);
                let rgba=match *self {
                    StartJob::ConsoleBand(_,family,_) if matches!(family,15|16) =>
                        slot_ui::solid_slot_housing(&rgba,w,h,family),
                    _=>rgba,
                };
                let rgba=match *self {
                    StartJob::ConsoleBand(_,16,_) => slot_ui::refit_console_mouth(&rgba,w,h,16),
                    _=>rgba,
                };
                let rgba=match *self {
                    StartJob::ConsoleBand(_,family,true) if matches!(family,15|16) =>
                        slot_ui::seal_slot_front(&rgba,w,h,family),
                    _=>rgba,
                };
                let wide = (w as f32 * out_w() as f32 / slot_ui::bitmaps::SLOT_W as f32)
                    .round() as u32;
                StartPicture::Texture(slot_ui::refit_band(&rgba, w, h, wide), wide, h)
            }
            StartJob::Bezel(gbc) => {
                let (rgba, w, h) = slot_ui::native_png(slot_ui::bitmaps::bezel_master(gbc), 720, 480);
                StartPicture::Texture(rgba, w, h)
            }
            StartJob::Shadow(None) => StartPicture::Face(cart_shadow()),
            StartJob::Shadow(Some(shell)) => StartPicture::Face(gb_cart_shadow(shell)),
            StartJob::HomeShadow(mould) => StartPicture::Face(slot_ui::home_cart_shadow(mould)),
        }
    }
}

impl StartJob {
    /// Its cache name: what it is drawn from and at what size. Only the
    /// pictures decoded from a PNG are kept (the shadows are quick).
    fn cache_key(&self, scale: f32) -> Option<String> { self.cache_key_for(scale, START_BUILD) }

    fn cache_key_for(&self, scale: f32, build: Option<&str>) -> Option<String> {
        // The shadows are drawn by code, not from a PNG: kept per build, so
        // a changed shadow is never read from an old cache.
        let build = build.unwrap_or("dev");
        let shadow = match *self {
            StartJob::Shadow(shell) => format!("shadow {shell:?} {build}"),
            StartJob::HomeShadow(mould) => format!("home shadow {mould:?} {build}"),
            _ => String::new(),
        };
        let (png, what): (&[u8], &str) = match *self {
            StartJob::ConsoleBand(png,16,true) => (png, "band-pce-clearance-r1-seam-r1-solid-r2"),
            StartJob::ConsoleBand(png,16,false) => (png, "band-pce-clearance-r1-solid-r2"),
            StartJob::ConsoleBand(png,15,true) => (png, "band-neogeo-seam-r1-solid-r2"),
            StartJob::Band(png) | StartJob::ConsoleBand(png,_,_) => (png, "band-r2"),
            StartJob::Bezel(gbc) => (slot_ui::bitmaps::bezel_master(gbc), "bezel"),
            StartJob::Shadow(_) | StartJob::HomeShadow(_) => (&[], shadow.as_str()),
        };
        if build == "dev" && png.is_empty() { return None; }
        let mut input = format!("slot-start-v1:{what}:{}:{}:", scale.to_bits(), out_w()).into_bytes();
        input.extend_from_slice(png);
        let hash = ring::digest::digest(&ring::digest::SHA256, &input);
        Some(hash.as_ref().iter().map(|b| format!("{b:02x}")).collect())
    }

    /// From the cache when drawn there before at this size (beta42: the
    /// KONKR spent 2.2 s on these on every start), else made and kept.
    fn make_cached(&self, cache: Option<&crate::cart_disk_cache::DiskCache>, scale: f32,
                   cached: &std::sync::atomic::AtomicUsize) -> StartPicture {
        let key = cache.and(self.cache_key(scale));
        let face_kind = matches!(self, StartJob::Shadow(_) | StartJob::HomeShadow(_));
        if let (Some(cache), Some(key)) = (cache, key.as_deref()) {
            if let Some(face) = cache.read(key) {
                cached.fetch_add(1, Ordering::Relaxed);
                return if face_kind { StartPicture::Face(face) }
                    else { StartPicture::Texture(face.rgba, face.w, face.h) };
            }
        }
        let picture = self.make();
        if let (Some(cache), Some(key)) = (cache, key.as_deref()) {
            let _ = match &picture {
                StartPicture::Texture(rgba, w, h) =>
                    cache.write(key, &slot_ui::CartFace { rgba: rgba.clone(), w: *w, h: *h }),
                StartPicture::Face(face) => cache.write(key, face),
            };
        }
        picture
    }
}

/// The build the shadows in the cache were drawn by: the CI's commit, else
/// the app's version (3.4.0-beta3: the APK's build never saw the commit,
/// and the 29 shadows were drawn again on every start, about 2 s on the
/// KPA). A build with neither keeps no shadow.
const START_BUILD: Option<&str> = match option_env!("GITHUB_SHA") {
    Some(sha) => Some(sha),
    None => option_env!("SLOT_VERSION"),
};

/// How the start pictures came: from the cache or made, and when they were
/// all ready (ms after start_pixels).
#[derive(Default)]
pub(super) struct StartMade { cached: usize, made: usize, later: usize, ready_ms: u128 }

/// The start pictures by their place in StartJob::all(), None for those
/// that follow on the channel.
type StartPictures = (Vec<Option<StartPicture>>, StartMade, std::sync::mpsc::Receiver<(usize, StartPicture)>);

pub(super) fn upload_start_picture(gpu: &mut Compositor, picture: StartPicture) -> slot_gfx::TexId {
    match picture {
        StartPicture::Texture(rgba, w, h) => gpu.create_texture_owned(w, h, rgba),
        StartPicture::Face(face) => {
            let (w, h) = slot_ui::Face::texels(&face);
            gpu.create_texture_owned(w, h, face.rgba)
        }
    }
}

/// What the shelf's pictures and the menus' words are made beside.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Beside {
    /// They are what is waited for.
    Nothing,
    /// A game still being read.
    Reading,
    /// A game on screen.
    Game,
}

impl Beside {
    /// How many threads the pictures get on `cores`. One reads those `kept`
    /// from another start beside a game that plays; to be made (after each
    /// update), they would keep its menu waiting for seconds.
    fn picture_threads(self, cores: usize, kept: impl FnOnce() -> bool) -> usize {
        if self == Beside::Game && kept() { 1 } else { cores.clamp(1, 4) }
    }
}

/// What a frontend's game doesn't wait for: the menus' words being drawn, the
/// shelf's pictures being read.
pub(super) enum StartLeft {
    /// Not begun: the game first.
    Waiting { faces: start_faces::FacesToDraw, bar_theme: usize, empty: bool,
        /// Since when the game has been on screen.
        seen: Option<Instant> },
    Coming { faces: start_faces::StartFaces, pictures: Option<std::thread::JoinHandle<StartPictures>> },
}

impl StartLeft {
    /// Whether [Engine::wear_start] would wait for nothing.
    fn ready(&self) -> bool {
        let StartLeft::Coming { faces, pictures } = self else { return false };
        faces.ready() && pictures.as_ref().is_none_or(|pictures| pictures.is_finished())
    }

    /// Whether they may begin behind a game on screen: a moment after it came
    /// on. A Nintendo 64's first pictures ask the most of its core, and it had
    /// half of its time as they began with it: Mario 64 stood still for 0.3 s
    /// (Retroid Pocket Nova 2027-01-01).
    pub(super) fn begins_behind(&mut self, now: Instant) -> bool {
        const PLAYED: Duration = Duration::from_millis(500);
        let StartLeft::Waiting { seen, .. } = self else { return false };
        now.duration_since(*seen.get_or_insert(now)) >= PLAYED
    }

    /// Their threads start, once. Beside a game, they leave it the processor
    /// (a thread's priority is its children's too), and are few if it plays.
    fn begin(&mut self, beside: Beside) {
        let StartLeft::Waiting { faces, bar_theme, empty, .. } = *self else { return };
        let scale = slot_ui::density::scale();
        let start = move || slot_ui::density::with_scale(scale, || StartLeft::Coming {
            pictures: Some(start_pixels(bar_theme, empty, beside)), faces: faces.draw(beside == Beside::Game) });
        *self = if beside != Beside::Nothing {
            std::thread::scope(|scope| scope.spawn(|| {
                // SAFETY: setpriority on the calling thread (who 0) has no
                // memory effects.
                #[cfg(any(target_os = "android", target_os = "linux"))]
                unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10); }
                start()
            }).join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
        } else { start() };
    }
}

/// The first frame's pictures once read, and where the others come from.
fn start_pictures(reading: std::thread::JoinHandle<StartPictures>)
    -> (Vec<Option<StartPicture>>, std::sync::mpsc::Receiver<(usize, StartPicture)>) {
    let (pictures, made, later) = reading.join().unwrap_or_else(|_| {
        crate::log_warn("start pictures decoded on the GL thread (a worker failed)");
        (StartJob::all().iter().map(|job| Some(job.make())).collect(), StartMade::default(),
            std::sync::mpsc::channel().1)
    });
    crate::log_info(&format!("Start pictures: {} from the cache, {} made, ready {} ms after the start; {} follow",
        made.cached, made.made, made.ready_ms, made.later));
    (pictures, later)
}

/// Makes the first frame's pictures on up to four threads, joined once GL
/// is up; the others follow on two threads, so the logo doesn't wait for
/// pictures it doesn't show (the first start of all: about 3 s on the KPA).
pub(super) fn start_pixels(bar_theme: usize, empty: bool, beside: Beside) -> std::thread::JoinHandle<StartPictures> {
    let scale = slot_ui::density::scale();
    let dir = PATHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        .map(|(root, _)| root.join("Cache").join("start-pictures"));
    let first_start = empty && dir.as_ref().is_some_and(|dir| !dir.is_dir());
    let cache = dir.map(crate::cart_disk_cache::DiskCache::at);
    let started = Instant::now();
    std::thread::spawn(move || {
        let (first, later) = StartJob::first_and_later(bar_theme, first_start);
        let cached = std::sync::atomic::AtomicUsize::new(0);
        let n = beside.picture_threads(std::thread::available_parallelism().map_or(2, |n| n.get()), || {
            let all = StartJob::all();
            cache.as_ref().is_some_and(|cache| first.iter()
                .all(|&job| all[job].cache_key(scale).is_some_and(|key| cache.contains(&key))))
        });
        let (send, receive) = std::sync::mpsc::channel();
        make_start_pictures(&first, n, scale, cache.as_ref(), &cached, &send);
        let mut out: Vec<Option<StartPicture>> = StartJob::all().iter().map(|_| None).collect();
        for _ in &first {
            let (job, picture) = receive.recv().expect("every first picture made");
            out[job] = Some(picture);
        }
        let cached = cached.into_inner();
        let made = StartMade { cached, made: first.len() - cached, later: later.len(),
            ready_ms: started.elapsed().as_millis() };
        std::thread::spawn(move || make_start_pictures(&later, n.min(2), scale, cache.as_ref(),
            &std::sync::atomic::AtomicUsize::new(0), &send));
        (out, made, receive)
    })
}

/// Makes `jobs` (places in StartJob::all()) in their order on `n` threads
/// and sends each once ready; stops when nobody waits for them any more.
fn make_start_pictures(jobs: &[usize], n: usize, scale: f32, cache: Option<&crate::cart_disk_cache::DiskCache>,
                       cached: &std::sync::atomic::AtomicUsize, send: &std::sync::mpsc::Sender<(usize, StartPicture)>) {
    std::thread::scope(|scope| for k in 0..n {
        let send = send.clone();
        scope.spawn(move || slot_ui::density::with_scale(scale, || {
            let all = StartJob::all();
            for &job in jobs.iter().skip(k).step_by(n) {
                if send.send((job, all[job].make_cached(cache, scale, cached))).is_err() { return; }
            }
        }));
    });
}

#[cfg(test)]
mod start_picture_tests {
    use super::*;

    /// Every start picture, the shadows too, comes back from the cache on
    /// the next start, as it was made.
    #[test]
    fn every_start_picture_comes_back_from_the_cache() {
        let dir = std::env::temp_dir().join(format!("slot-start-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = crate::cart_disk_cache::DiskCache::at(dir.clone());
        let scale = 640.0 / 480.0;
        slot_ui::density::with_scale(scale, || {
            for (i, job) in StartJob::all().into_iter().enumerate() {
                let key = job.cache_key_for(scale, Some("test")).expect("every start picture has a key");
                let made = job.make();
                let (rgba, w, h) = match &made {
                    StartPicture::Texture(rgba, w, h) => (rgba.clone(), *w, *h),
                    StartPicture::Face(face) => (face.rgba.clone(), face.w, face.h),
                };
                cache.write(&key, &slot_ui::CartFace { rgba: rgba.clone(), w, h })
                    .unwrap_or_else(|e| panic!("picture {i} ({w}x{h}, {} bytes) not kept: {e}", rgba.len()));
                let back = cache.read(&key).unwrap_or_else(|| panic!("picture {i} not read back"));
                assert_eq!((back.w, back.h), (w, h));
                assert!(back.rgba == rgba);
            }
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The first start of all showed an empty screen for about 4 s on the
    /// KPA: the logo waited for every console's bar in every theme.
    #[test]
    fn the_logo_waits_only_for_the_pictures_on_screen() {
        let all = StartJob::all();
        for theme in 0..slot_ui::bitmaps::BAR_THEMES {
            for first_start in [true, false] {
                let (first, later) = StartJob::first_and_later(theme, first_start);
                let mut both: Vec<usize> = first.iter().chain(&later).copied().collect();
                both.sort_unstable();
                assert_eq!(both, (0..all.len()).collect::<Vec<_>>(), "each picture made once");
                if first_start {
                    assert_eq!(first.len(), 6, "slot.'s own bars and the two bezels");
                } else {
                    // The shelf's bars and shadows are there from its first frame.
                    assert!(first.iter().all(|&job| StartJob::bar_theme(job).is_none_or(|t| t == theme)));
                    assert_eq!(later.len(), 2 * 2 * slot_ui::bitmaps::CONSOLE_SLOTS);
                }
                // This theme's bars and the shadows before the other themes'.
                let other = |&job: &usize| StartJob::bar_theme(job).is_some_and(|t| t != theme);
                assert!(later.is_sorted_by_key(other));
            }
        }
    }

    /// After an update the shadows are drawn again: one thread behind a
    /// frontend's game kept its menu waiting (2027-01-01).
    #[test]
    fn a_menu_opened_just_after_an_update_does_not_wait_for_one_thread() {
        assert_eq!(Beside::Game.picture_threads(8, || true), 1, "read from the cache");
        assert_eq!(Beside::Game.picture_threads(8, || false), 4, "drawn again");
        assert_eq!(Beside::Reading.picture_threads(8, || true), 4);
        assert_eq!(Beside::Nothing.picture_threads(2, || true), 2);
    }

    /// Each picture that follows comes, and no console keeps an empty bar.
    #[test]
    fn every_bar_comes_after_the_first_frame() {
        let _surface = slot_gfx::TestEgl::new();
        let mut engine = Engine::new(1, None).unwrap();
        assert_eq!(engine.pending_bars.len(), 2 * 2 * slot_ui::bitmaps::CONSOLE_SLOTS);
        engine.upload_pending_bars(usize::MAX);
        assert!(engine.pending_bars.is_empty());
        // Its worker gone: the bar is made all the same.
        engine.later_pictures = std::sync::mpsc::channel().1;
        let tex = engine.gpu.create_texture(1, 1, &[0; 4]);
        engine.pending_bars.push((tex, 4));
        engine.upload_pending_bars(4);
        assert!(engine.pending_bars.is_empty());
    }

    #[test]
    fn shadows_are_kept_once_the_build_is_known() {
        let shadow = StartJob::Shadow(None);
        assert!(shadow.cache_key_for(1.0, None).is_none());
        assert_ne!(shadow.cache_key_for(1.0, Some("3.4.0-beta3")), shadow.cache_key_for(1.0, Some("3.4.0-beta4")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3.5.0-arcade15 waited for itself here: a black screen for good.
    #[test]
    fn slot_starts_and_knows_which_handheld_it_is_on() {
        let (told, known) = std::sync::mpsc::channel();
        std::thread::spawn(move || { let _ = told.send(this_device((720, 720))); });
        let device = known.recv_timeout(Duration::from_secs(5)).expect("slot. waits for itself");
        assert!(!device.three_two);
    }
}
