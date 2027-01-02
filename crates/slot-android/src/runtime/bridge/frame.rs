//! The frame and the GL surface: Android's surface callbacks, each frame (nativeDrawFrame) and the shared start-up state.
use super::*;

/// The same page and selected-row colours for Android-owned forms and Apps.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeMenuPalette(
    _env: *mut c_void, _activity: *mut c_void,
) -> jni::sys::jlong {
    let rgb = |c: [u8; 3]| (u64::from(c[0]) << 16) | (u64::from(c[1]) << 8) | u64::from(c[2]);
    ((rgb(menu_style::menu_ground_rgb()) << 24) | rgb(menu_style::pill_rgb())) as i64
}

/// The menus' dark text in Light and Original (RGB), or -1 for white.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeMenuDarkInk(
    _env: *mut c_void, _activity: *mut c_void,
) -> jni::sys::jint {
    menu_style::palette().and_then(|p| p.ink)
        .map_or(-1, |c| (i32::from(c[0]) << 16) | (i32::from(c[1]) << 8) | i32::from(c[2]))
}

// The primitive JNI ABI is sufficient for this stage; no Java objects are touched.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSurfaceCreated(
    _env: *mut c_void,
    _activity: *mut c_void,
) -> u8 {
    ENGINE.with(|holder| {
        let started = Instant::now();
        FIRST_FRAME_SINCE.store(uptime_ms(), Ordering::Release);
        LIBRARY_UPDATE_SAFE.store(false, Ordering::Release);
        if let Some(engine) = holder.borrow_mut().as_mut() {
            // GLSurfaceView calls this on its existing owner thread after EGL
            // context recreation. Do not reload a core, auto-state or settings.
            AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
            // The N64's core first, while the new context is empty: it
            // deletes its objects by their old names, and slot.'s would
            // have them by then.
            if engine.game.as_mut().is_some_and(|game| !game.graphics_lost()) {
                crate::log_warn("the game's own graphics were not made again");
            }
            let result = engine.gpu.restore_after_context_loss(&AndroidSurface { size: engine.size });
            if let Err(error) = result {
                crate::log_warn(&format!("graphics recovery failed; session retained: {error}"));
                return 0;
            }
            // The game's last frame at its own size (a home console's, or
            // PokeDaisy's canvas): not read as the 240x160 GBA canvas.
            // One left on the GPU went with the lost context.
            if let Some(session) = engine.game.as_ref().filter(|game| game.gpu_frame().is_none()) {
                let size = session.frame_size();
                if size == (slot_retro::GBA_W, slot_retro::GBA_H) && session.display_aspect() <= 0.0 {
                    engine.gpu.upload_game(session.frame());
                } else {
                    engine.gpu.upload_game_sized(session.frame(), size);
                }
            }
            engine.last = Instant::now();
            engine.game_accum = 0.0;
            engine.ra_clock.reset();
            engine.ra_sync_steps.reset();
            crate::game::log_launch_timing(&format!(
                "Graphics recovered in {}ms; retained UI pixels={} bytes",
                started.elapsed().as_millis(), engine.gpu.recovery_bytes()));
            return 1;
        }
        RA_STATUS_KEY.store(u64::MAX, Ordering::Release);
    *RA_STATUS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        RA_NOTICES.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *RA_INDICATORS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        RA_SURFACE_VISIBLE.store(false, Ordering::Release);
        SHELF_TOAST_ALLOWED.store(false, Ordering::Release);
        *SHELF_TOAST_REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = None;
        PLAYING.store(false, Ordering::Release);
        CAROUSEL_QUIET.store(false, Ordering::Release);
        PAUSE_QUIET.store(false, Ordering::Release);
        GAME_FPS_MILLIHZ.store(0, Ordering::Release);
        *WARM_ROM_URI.lock().unwrap_or_else(|e|e.into_inner()) = None;
        SAMPLE_RATE.store(0, Ordering::Release);
        let (version, snapshot) = {
            let state = LIBRARY.lock().unwrap_or_else(|err| err.into_inner());
            (state.version, state.entries.clone())
        };
        match Engine::new(version, snapshot.as_deref().map(|v| v.as_slice())) {
            Ok(engine) => {
                *holder.borrow_mut() = Some(engine);
                crate::ahead::GAME.engine_made();
                LIBRARY_UPDATE_SAFE.store(true, Ordering::Release);
                crate::game::log_launch_timing(&format!(
                    "Cold renderer ready in {}ms", started.elapsed().as_millis()));
                1
            }
            Err(error) => {
                crate::log_warn(&format!("OpenGL renderer initialization failed: {error}"));
                0
            }
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePresentationResume(
    _env: *mut c_void, _activity: *mut c_void,
) {
    ENGINE.with(|holder| {
        if let Some(engine) = holder.borrow_mut().as_mut() {
            engine.last = Instant::now();
            engine.game_accum = 0.0;
            engine.ra_clock.reset();
            engine.ra_sync_steps.reset();
            engine.perf_last = Instant::now();
            engine.stats.reset();
            engine.perf_rendered = 0;
            engine.perf_emulated = 0;
            engine.perf_catchup = 0;
            engine.perf_step0 = 0;
            engine.perf_step1 = 0;
            engine.perf_step_multi = 0;
        }
    });
    AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSurfaceChanged(
    _env: *mut c_void,
    _activity: *mut c_void,
    width: i32,
    height: i32,
) {
    ENGINE.with(|holder| {
        if let Some(engine) = holder.borrow_mut().as_mut() {
            engine.size = (width.max(1) as u32, height.max(1) as u32);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeReloadVisualAssets(
    _env: *mut c_void,
    _activity: *mut c_void,
) {
    INPUT.lock().unwrap_or_else(|e| e.into_inner()).push_back(Input::ReloadVisuals);
}

/// A library update being read on a worker (Engine::prepare_library).
pub(super) struct LibraryJob {
    version: u64,
    /// REFRESH_SHELF's value taken with it: 2, labels came in.
    refresh: u8,
    rx: std::sync::mpsc::Receiver<PreparedLibrary>,
}

pub(super) static LIBRARY_JOB: Mutex<Option<LibraryJob>> = Mutex::new(None);

/// The worker's library, once ready, taken by the shelves in place; if
/// they cannot (or the worker failed), the whole library is built again.
pub(super) fn finish_library_job(holder: &std::cell::RefCell<Option<Engine>>) {
    let mut job = LIBRARY_JOB.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pending) = job.as_ref() else { return };
    let prepared = match pending.rx.try_recv() {
        Ok(prepared) => Some(prepared),
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
    };
    let Some(LibraryJob { version, refresh, .. }) = job.take() else { return };
    drop(job);
    let Some(prepared) = prepared else { RELOAD_ALL.store(true, Ordering::Release); return };
    crate::frame_watch::did(crate::frame_watch::WORK_LIBRARY);
    let mut engine = holder.borrow_mut();
    let Some(engine) = engine.as_mut() else { return };
    if engine.game.is_some() { RELOAD_ALL.store(true, Ordering::Release); return; }
    if engine.update_library_prepared(version, prepared) {
        if refresh == 2 { engine.redraw_faces(); }
    } else {
        RELOAD_ALL.store(true, Ordering::Release);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeDrawFrame(
    env: JNIEnv<'_>,
    activity: JObject<'_>,
    vsync_frame_ns: jni::sys::jlong,
) {
    // A panic must not leave the frame across the JNI boundary (the whole
    // app would stop at once, the game unsaved): the game in play is saved
    // first, what happened is logged, then slot. stops.
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        draw_frame(env, activity, vsync_frame_ns)
    }));
    if let Err(panic) = run {
        let what = panic.downcast_ref::<&str>().map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown".into());
        crate::log_warn(&format!("slot. stopped after an error in a frame: {what}"));
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ENGINE.with(|holder| {
                if let Ok(mut engine) = holder.try_borrow_mut() {
                    if let Some(session) = engine.as_mut().and_then(|e| e.game.as_mut()) {
                        let saved = session.save(false);
                        crate::log_warn(&format!("game saved before stopping: {saved}"));
                    }
                }
            });
        }));
        std::process::abort();
    }
}

pub(super) fn draw_frame(
    mut env: JNIEnv<'_>,
    activity: JObject<'_>,
    vsync_frame_ns: jni::sys::jlong,
) {
    let frame_at = Instant::now();
    ENGINE.with(|holder| {
        // Even a direct JNI draw must not advance or save while recovery failed.
        if holder.borrow().as_ref().is_some_and(|e| !e.gpu.graphics_ready()) { return; }
        let safe = holder.borrow().as_ref().is_some_and(|e|
            may_apply_library_update(e.game.is_some(), e.inserted, e.awaiting_game)
                // Library > RomM's page waits: a rebuild of an empty shelf
                // would close it under the player (ROM folder chosen there).
                && !matches!(e.overlay, ShelfOverlay::Romm));
        LIBRARY_UPDATE_SAFE.store(safe, Ordering::Release);
        let current = holder.borrow().as_ref().map(|engine| engine.library_version);
        // A library made ready on a worker: the shelf takes it now.
        if safe { finish_library_job(holder); }
        // While a worker reads, the next change waits for it.
        let busy = LIBRARY_JOB.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        let ready = safe && !busy && current.is_some();
        // The slot. folder brought settings, favourites or labels in: the
        // shelf is built again from them (SlotFolder.kt, 2.5).
        let reload = ready && RELOAD_ALL.swap(false, Ordering::AcqRel);
        // The edit mode on or off: the same library, its hidden games kept or not.
        let reshelve = ready && RESHELVE.swap(false, Ordering::AcqRel);
        // The slot. folder brought only labels, favourites, recents or
        // collections: the shelves take them in place (no flash, beta19).
        let refresh = if ready { REFRESH_SHELF.swap(0, Ordering::AcqRel) } else { 0 };
        let updated = if !ready { None } else {
            let state = LIBRARY.lock().unwrap_or_else(|err| err.into_inner());
            if safe && current.is_some_and(|version| version != state.version || reload || reshelve || refresh != 0) {
                Some((state.version, state.entries.clone()))
            } else {
                None
            }
        };
        // The shelves on hand take the update in place: what it reads from
        // the disk is read on a worker, the shelf takes it a frame later
        // (beta21.2: 50 to 80 ms frames at each Shared/Local switch or each
        // collection's Games page left, on the KPA).
        let updated = match updated {
            Some((version, snapshot)) if !reload && holder.borrow().as_ref().is_some_and(|engine|
                engine.game.is_none() && engine.shelves.len() > VIDEO_RACK
                    && (engine.has_library || engine.shelves.iter().any(|s| !s.carts.is_empty()))) => {
                let (tx, rx) = std::sync::mpsc::channel();
                match std::thread::Builder::new().name("slot-library".into())
                    .spawn(move || { let _ = tx.send(Engine::prepare_library(snapshot.as_deref().map(|v| v.as_slice()))); }) {
                    Ok(_) => *LIBRARY_JOB.lock().unwrap_or_else(|e| e.into_inner()) = Some(LibraryJob { version, refresh, rx }),
                    // No worker: the whole library built again next frame.
                    Err(_) => RELOAD_ALL.store(true, Ordering::Release),
                }
                None
            }
            other => other,
        };
        if let Some((version, snapshot)) = updated {
            crate::frame_watch::did(crate::frame_watch::WORK_LIBRARY);
            // Saving an in-progress game on library replacement is mandatory.
            if let Some(engine) = holder.borrow_mut().as_mut() {
                if let Some(mut session) = engine.game.take() { session.save(true); }
            }
            PLAYING.store(false, Ordering::Release);
            SAMPLE_RATE.store(0, Ordering::Release);
            // Preserve each system's selected URI before the Library update
            // destroys the old shelf. Cart Studio changes artwork, not focus.
            // On cold Android launch, the engine may be created before the
            // cached SAF library arrives. Do not overwrite the restored
            // on-disk U2 shelf position with that empty placeholder engine.
            let selected_uris = holder.borrow().as_ref()
                .filter(|engine|engine.shelves.iter().any(|s|!s.carts.is_empty()))
                .map(|engine| (
                    engine.active,
                    engine.shelves.iter().map(|shelf|
                        shelf.carts.get(shelf.index).map(|cart| cart.rom.clone())
                    ).collect::<Vec<_>>(),
                ));
            // Other ROMs: the shelves take them in place, their faces kept.
            let in_place = !reload && holder.borrow_mut().as_mut()
                // An empty list on the cold start's placeholder: nothing to
                // show, so nothing to rebuild (5 s: 2.4.1-beta16 log).
                .is_some_and(|engine| (engine.has_library || engine.shelves.iter().any(|s| !s.carts.is_empty())
                        || snapshot.as_deref().map(|v| v.as_slice()).is_some_and(|games| games.is_empty()))
                    && engine.update_library(version, snapshot.as_deref().map(|v| v.as_slice())));
            // Labels came in: each face on hand drawn again over the old one.
            if in_place && refresh == 2 {
                if let Some(engine) = holder.borrow_mut().as_mut() { engine.redraw_faces(); }
            }
            if !in_place {
                // The page open stays open across a rebuild, Library's own
                // pages (slot. Folder…) included, with its message and the RA
                // card (beta17: the slot. folder's copy ends on its page).
                let library_page = holder.borrow_mut().as_mut().and_then(|engine| {
                    matches!(engine.overlay, ShelfOverlay::Library { .. } | ShelfOverlay::SavesStates { .. }
                        | ShelfOverlay::Menu { .. } | ShelfOverlay::Organizer { .. })
                        .then(|| super::KeptPage::take(engine))
                });
                let kept_card = holder.borrow_mut().as_mut()
                    .map(|engine| (engine.ra_popup.carried(), engine.shelf_toast.take()));
                // What a frontend asked for is still to do.
                let frontend = holder.borrow_mut().as_mut().map(|engine| std::mem::take(&mut engine.frontend));
                // Destruct old GL resources on the GL thread before recreating them.
                let size = holder.borrow().as_ref().map(|engine| engine.size).unwrap_or_else(panel_size);
                *holder.borrow_mut() = None;
                crate::ahead::GAME.engine_made();
                match Engine::new(version, snapshot.as_deref().map(|v| v.as_slice())) {
                    Ok(mut engine) => {
                        engine.size = size;
                        if let Some(page) = library_page { page.restore(&mut engine); }
                        if let Some(frontend) = frontend { engine.frontend = frontend.carried(); }
                        if let Some((popups, toast)) = kept_card {
                            engine.ra_popup = popups;
                            engine.shelf_toast = toast;
                        }
                        if let Some((active, uris)) = selected_uris {
                            let active = restore_shelf_focus(&mut engine.shelves, active, &uris);
                            engine.active = super::gba_before_video(&engine.shelves, active);
                        }
                        *holder.borrow_mut() = Some(engine);
                    }
                    Err(error) => crate::log_warn(&format!("could not reload library: {error}")),
                }
            }
        }
        if let Some(engine) = holder.borrow_mut().as_mut() {
            engine.draw(vsync_frame_ns, || {
                // One callback per committed core frame maximum. Never
                // invoke Java while holding the native PCM queue mutex.
                if env.call_method(&activity, "onNativePcmReady", "()V", &[]).is_err() {
                    let _ = env.exception_clear();
                }
            });
            super::super::publish_pause_rest(engine.pause_rests);
            engine.observe_frame_delay(vsync_frame_ns);
            let moment = crate::frame_watch::Moment {
                playing: engine.game.is_some(),
                scrolling: engine.shelves.get(engine.active).is_some_and(|s| s.is_scrolling()),
                menu: !matches!(engine.overlay, ShelfOverlay::None),
                inserting: engine.inserted && engine.game.is_none(),
                ejecting: engine.exiting_screen || (!engine.inserted && engine.progress > 0.0),
            };
            let took = frame_at.elapsed();
            // Which page a slow menu frame showed: named only then, never
            // each frame (beta21.2).
            if moment.menu && took > std::time::Duration::from_millis(17) {
                let name = format!("{:?}", engine.overlay);
                let end = name.find(|c: char| c == ' ' || c == '{' || c == '(').unwrap_or(name.len());
                crate::frame_watch::page(name[..end].to_owned());
            }
            crate::frame_watch::frame(took, moment);
            let now = uptime_ms();
            let since = FIRST_FRAME_SINCE.swap(0, Ordering::AcqRel);
            if since != 0 {
                crate::game::log_launch_timing(&format!(
                    "[{now}] first frame {} ms after the surface came", now - since));
            }
            let last = LAST_FRAME_AT.swap(now, Ordering::AcqRel);
            if last != 0 && now - last > 1_500 {
                crate::game::log_launch_timing(&format!(
                    "[{now}] a frame again after {} ms without any", now - last));
            }
        }
        let now_safe = holder.borrow().as_ref().is_some_and(|e|
            may_apply_library_update(e.game.is_some(), e.inserted, e.awaiting_game)
                // Library > RomM's page waits: a rebuild of an empty shelf
                // would close it under the player (ROM folder chosen there).
                && !matches!(e.overlay, ShelfOverlay::Romm));
        LIBRARY_UPDATE_SAFE.store(now_safe, Ordering::Release);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeDisplaySyncEnabled(
    _env: JNIEnv<'_>, _this: JObject<'_>,
) -> jboolean {
    if DISPLAY_SYNC.load(Ordering::Acquire) { 1 } else { 0 }
}

/// Read-only libretro FPS and speculative timing, irrespective of on-screen FPS settings.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeEmulationDiagnostics(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    EMULATION_DIAGNOSTICS.lock().unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|line| env.new_string(line).ok())
        .map_or(std::ptr::null_mut(), |text| text.into_raw())
}

/// Null when show-FPS is OFF, the game is not running or measurement isn't ready.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePerformanceStats(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    PERF_STATUS.lock().unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|text| env.new_string(text).ok())
        .map_or(std::ptr::null_mut(), |text| text.into_raw())
}

/// Show Stats' place: 0 OFF, 1 bottom right, 2 bottom left, 3 top left, 4 top right.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeStatsPlace(
    _env: *mut c_void, _this: *mut c_void,
) -> jint {
    jint::from(PERF_PLACE.load(Ordering::Acquire))
}

/// The display size, before the first surface: the canvas follows its shape.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetPanelSize(
    _env: *mut c_void, _this: *mut c_void, width: jint, height: jint,
) {
    let (w, h) = (width.max(0) as u64, height.max(0) as u64);
    PANEL_SIZE.store(w << 32 | h, Ordering::Release);
}

/// App-private files directory and nativeLibraryDir (where mGBA is packaged).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeConfigure(
    mut env: JNIEnv<'_>, _this: JObject<'_>, root: JString<'_>, libraries: JString<'_>,
    is_retroid_pocket_classic: jboolean,
) {
    RPC_DEFAULT_RESPONSIVE.store(is_retroid_pocket_classic != 0, Ordering::Release);
    // Android interrupts an app that has a file open on the SD card taken
    // out, the only time it does: slot. lets the file go instead of ending
    // with the game (CardPulled.kt), in the five seconds that are left.
    unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN); }
    if let (Ok(root), Ok(libraries)) = (env.get_string(&root), env.get_string(&libraries)) {
        let root = PathBuf::from(root.to_string_lossy().as_ref());
        slot_gfx::set_program_cache(root.join("Cache").join("shader-programs"));
        *PATHS.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((root, PathBuf::from(libraries.to_string_lossy().as_ref())));
    }
}

/// How the handheld names itself, its Android model, then its Android
/// manufacturer and brand, for the About sticker.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetDevice(
    mut env: JNIEnv<'_>, _this: JObject<'_>, name: JString<'_>, model: JString<'_>, maker: JString<'_>,
) {
    let read = |env: &mut JNIEnv<'_>, value: &JString<'_>| env.get_string(value)
        .map(|s| s.to_string_lossy().chars().take(64).collect::<String>())
        .unwrap_or_default();
    let device = (read(&mut env, &name), read(&mut env, &model), read(&mut env, &maker));
    *DEVICE_NAME.lock().unwrap_or_else(|e| e.into_inner()) = device;
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSuspend(
    _env: *mut c_void, _this: *mut c_void,
) {
    ENGINE.with(|holder| {
        if let Some(engine) = holder.borrow_mut().as_mut() { engine.handle(Input::Suspend); }
    });
}

/// RETROARCH pacing: the panel refresh rate, in mHz (0 = unknown).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetDisplayRefresh(
    _env: *mut c_void, _this: *mut c_void, millihz: jint,
) { DISPLAY_REFRESH_MILLIHZ.store(millihz.max(0), Ordering::Release); }

/// The running game's frames per second, in mHz (0: no game).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeGameFps(
    _env: *mut c_void, _this: *mut c_void,
) -> jint { GAME_FPS_MILLIHZ.load(Ordering::Acquire) }

/// Real-context fixture used by the session tests. Runs the production JNI
/// surface-created callback, including a failed reconstruction and retry.
#[cfg(all(test, target_os = "linux"))]
pub(crate) fn exercise_session_graphics_recovery(game: GameSession) -> GameSession {
    let surface = slot_gfx::TestEgl::new();
    let mut engine = Engine::new(0, None).unwrap();
    engine.game = Some(game);
    engine.inserted = true;
    engine.game_accum = 42.0;
    let session_address = engine.game.as_ref().unwrap().frame().as_ptr();
    let retained_bytes = engine.gpu.recovery_bytes();
    assert!(retained_bytes > 0);
    let retained = engine.gpu.recovery_fingerprint().unwrap();
    eprintln!("bundled UI recovery pixels: {retained_bytes} bytes");
    ENGINE.with(|holder| *holder.borrow_mut() = Some(engine));
    // The GL context is lost under the engine.
    ENGINE.with(|holder| {
        if let Some(engine) = holder.borrow_mut().as_mut() { engine.gpu.abandon_context(); }
    });
    assert!(!ENGINE.with(|holder| holder.borrow().as_ref().is_some_and(|e| e.gpu.graphics_ready())));
    drop(surface);
    let replacement = slot_gfx::TestEgl::new();
    let enable: unsafe extern "system" fn(u32) = unsafe {
        std::mem::transmute(replacement.proc_address("glEnable"))
    };
    unsafe { enable(0xffff_ffff) };
    let create = || Java_fyi_slot_konkr_MainActivity_nativeSurfaceCreated(
        std::ptr::null_mut(), std::ptr::null_mut());
    assert_eq!(create(), 0);
    ENGINE.with(|holder| {
        let mut guard = holder.borrow_mut();
        let e = guard.as_mut().unwrap();
        assert!(!e.gpu.graphics_ready());
        assert_eq!(e.gpu.recovery_fingerprint().unwrap(), retained);
        e.draw(0, || panic!("audio must not advance during failed recovery"));
        assert_eq!(e.game_accum, 42.0);
        assert_eq!(e.game.as_ref().unwrap().frame().as_ptr(), session_address);
    });
    assert_eq!(create(), 1);
    Java_fyi_slot_konkr_MainActivity_nativePresentationResume(std::ptr::null_mut(), std::ptr::null_mut());
    let game = ENGINE.with(|holder| {
        let mut guard = holder.borrow_mut();
        let engine = guard.as_mut().unwrap();
        assert!(engine.gpu.graphics_ready());
        assert_eq!(engine.game_accum, 0.0);
        assert_eq!(engine.gpu.recovery_fingerprint().unwrap(), retained);
        assert_eq!(engine.game.as_ref().unwrap().frame().as_ptr(), session_address);
        engine.game.take().unwrap()
    });
    ENGINE.with(|holder| drop(holder.borrow_mut().take()));
    assert!(!ENGINE.with(|holder| holder.borrow().as_ref().is_some_and(|e| e.gpu.graphics_ready())));
    game
}

/// The slot. folder's copy brought the player's overlays and shaders in
/// (after a launch's copy, or Refresh Library's): the menus list them now.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLooksArrived(
    _env: *mut c_void, _this: *mut c_void,
) {
    LOOKS_ARRIVED.store(true, Ordering::Release);
}

/// Everything slot. read at start (settings, favourites, labels, controls)
/// changed on disk: build the shelf again from it when no game is on.
pub(super) static RELOAD_ALL: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeReloadAll(
    _env: *mut c_void, _this: *mut c_void,
) {
    RELOAD_ALL.store(true, Ordering::Release);
}

/// Only labels (2) or favourites, recents and collections (1) changed on
/// disk: the shelves take them in place, every face kept until drawn again.
pub(super) static REFRESH_SHELF: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRefreshShelf(
    _env: *mut c_void, _this: *mut c_void, labels: u8,
) {
    REFRESH_SHELF.fetch_max(if labels != 0 { 2 } else { 1 }, Ordering::AcqRel);
}

/// The bench's end (SlotBench): the shelf's frames since the last line.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFrameWatchFlush(
    _env: *mut c_void,
    _activity: *mut c_void,
) {
    crate::frame_watch::flush("bench");
}

/// slot.'s native journal for About's X Logs (SlotLog), "epoch-ms|line" each.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeJournal(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    env.new_string(crate::journal_text()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}
