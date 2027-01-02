//! The library, the folders and the shelves: what Android scanned and where slot. keeps its files.
use super::*;

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollCartLabelUri(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let uri = LABEL_PICK_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).take();
    uri.and_then(|s| env.new_string(s).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeWallpaperTarget(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let target = WALLPAPER_TARGET.lock().unwrap_or_else(|e| e.into_inner()).clone();
    target.and_then(|s| env.new_string(s).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// The Screenshot hotkey's PNG, once (null when none is waiting).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTakeScreenshot(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jni::sys::jbyteArray {
    let png = SCREENSHOT.lock().unwrap_or_else(|e| e.into_inner()).take();
    png.and_then(|bytes| env.byte_array_from_slice(&bytes).ok())
        .map_or(std::ptr::null_mut(), |array| array.into_raw())
}

/// Cart Studio's pictures for the cart it edits: the real label PNG and the
/// logo PNG, either null when Android found none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeStudioArt(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>,
    real: jni::objects::JByteArray<'_>, logo: jni::objects::JByteArray<'_>, kind: jint, name: JString<'_>,
) {
    let Ok(uri) = env.get_string(&uri).map(|s| s.to_string_lossy().into_owned()) else { return };
    let name = env.get_string(&name).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let bytes = |array: &jni::objects::JByteArray<'_>| -> Option<Vec<u8>> {
        if array.is_null() { return None; }
        env.convert_byte_array(array).ok().filter(|b| b.len() <= 16 * 1024 * 1024)
    };
    let real = bytes(&real);
    let logo = bytes(&logo);
    INPUT.lock().unwrap_or_else(|e| e.into_inner())
        .push_back(Input::StudioArt { uri, real, logo, kind, name });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeReloadCartLabel(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>,
) {
    if let Ok(uri) = env.get_string(&uri) {
        INPUT.lock().unwrap_or_else(|e| e.into_inner())
            .push_back(Input::ReloadCartLabel {
                uri: uri.to_string_lossy().into_owned()
            });
    }
}

/// The UI only stages library updates while the renderer is idle; the
/// renderer itself independently enforces that invariant before rebuilding.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeCanRefreshLibrary(
    _env: *mut c_void, _activity: *mut c_void,
) -> jboolean {
    if LIBRARY_UPDATE_SAFE.load(Ordering::Acquire) { 1 } else { 0 }
}

/// Kotlin reports a compact, predefined library status. The renderer alone
/// owns the typography and START keycap; no Android TextView is overlaid.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetShelfStatus(
    _env: *mut c_void, _activity: *mut c_void, status: i32,
) {
    let safe = if (0..SHELF_STATUS_TEXT.len() as i32).contains(&status) {
        status as u8
    } else { 0 };
    INPUT.lock().unwrap_or_else(|poison| poison.into_inner())
        .push_back(Input::ShelfStatus(safe));
}

/// The scan's progress, at most ten times a second: carts read of how many,
/// or carts found so far with a total of 0 while the folders are listed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetScanProgress(
    _env: *mut c_void, _activity: *mut c_void, done: i32, total: i32,
) {
    INPUT.lock().unwrap_or_else(|poison| poison.into_inner())
        .push_back(Input::ScanProgress(done.max(0) as u32, total.max(0) as u32));
}

/// Choreographer pacing experiment: this is only a render-request policy.
/// The underlying libretro emulation budget remains RESPONSIVE (one frame).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeWarmRomCandidate(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    WARM_ROM_URI.lock().unwrap_or_else(|e|e.into_inner())
        .clone()
        .and_then(|path|env.new_string(path).ok())
        .map_or(std::ptr::null_mut(),|value|value.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeCarouselQuiet(
    _env: *mut c_void, _activity: *mut c_void,
) -> u8 {
    u8::from(CAROUSEL_QUIET.load(Ordering::Acquire))
}

/// A paused game's menu where nothing moves (runtime::PAUSE_QUIET).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePauseQuiet(
    _env: *mut c_void, _activity: *mut c_void,
) -> jboolean { jboolean::from(PAUSE_QUIET.load(Ordering::Acquire)) }

/// Bitmask: bit0 carousel idle, bit1 Wi-Fi, bit2 Bluetooth,
/// bit3 integrations. Never query the GL-only Engine from the UI thread.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShelfIndicatorFlags(
    _env: *mut c_void, _this: *mut c_void,
) -> jint { SHELF_INDICATOR_FLAGS.load(Ordering::Acquire) }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeCoreForUri(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>,
) -> jni::sys::jstring {
    let name = env.get_string(&uri).ok()
        .map(|uri| {
            let uri = uri.to_string_lossy().into_owned();
            let launch = LAUNCH_CORE.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some((_, core)) = launch.filter(|(launched, _)| *launched == uri) {
                return core.as_str();
            }
            let paths=PATHS.lock().unwrap_or_else(|e|e.into_inner()).clone();
            paths.map(|(storage,_)| core_selection::selected(&storage, &uri))
                .unwrap_or(Core::Mgba).as_str()
        }).unwrap_or("mgba");
    env.new_string(name).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// A Neo Geo cart's .neo when its game is also a .zip set (Geolith plays
/// it), else "": MainActivity.loadGameFromSaf.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTwinUri(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>,
) -> jni::sys::jstring {
    let twin = env.get_string(&uri).ok()
        .and_then(|uri| crate::library::twin_of(&uri.to_string_lossy()))
        .unwrap_or_default();
    env.new_string(twin).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// The other ZIPs an arcade game reads (library::arcade_parts): ArcadeParts.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeArcadeParts(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>,
) -> jni::sys::jstring {
    let parts = env.get_string(&uri).ok()
        .map(|uri| crate::library::arcade_parts(&uri.to_string_lossy()))
        .unwrap_or_default();
    env.new_string(parts).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeOrganizerTarget(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let target = ORGANIZER_TARGET.lock().unwrap_or_else(|e| e.into_inner()).take();
    target.and_then(|value| env.new_string(value).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeOrganizerRequest(
    mut env: JNIEnv<'_>, _this: JObject<'_>, raw: JString<'_>,
) -> jstring {
    let result = (|| {
        let raw = env.get_string(&raw).ok()?.to_string_lossy().into_owned();
        let root = Engine::recents_root()?;
        Some(crate::organizer::request(&root, &raw)
            .unwrap_or_else(|error| serde_json::json!({"error":error.to_string()})).to_string())
    })().unwrap_or_else(|| serde_json::json!({"error":"Organizer unavailable"}).to_string());
    env.new_string(result).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

// ---------------------------------------------------------------------------
// L2 + R2 held on the carousel: a game to delete (carousel_delete.rs).

/// The next game's URI to delete, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollDeleteRequest(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let request = carousel_delete::DELETE_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
    request.and_then(|s| env.new_string(s).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Android's answer: the ROM file was deleted, or not.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeGameDeleted(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>, ok: jboolean,
) {
    let uri = env.get_string(&uri).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    push(Input::GameDeleted(uri, ok != 0));
}

/// A game's portable name (library::game_key), for GameKeys.kt.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_GameKeys_nativeGameKey(
    mut env: JNIEnv<'_>, _class: JObject<'_>, uri: JString<'_>,
) -> jni::sys::jstring {
    let Ok(uri) = env.get_string(&uri) else { return std::ptr::null_mut() };
    let name = crate::library::game_key(&uri.to_string_lossy());
    env.new_string(name).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// Where the slot. folder is (Library's first row): 0 none, 1 internal
/// storage, 2 SD card.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetSlotFolder(
    _env: *mut c_void, _this: *mut c_void, place: i32,
) {
    SLOT_FOLDER.store(place.clamp(0, 2) as u8, Ordering::Release);
}

/// The slot. folder's first copy, as Library shows it: 0-100, -1 none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetSlotFolderCopy(
    _env: *mut c_void, _this: *mut c_void, percent: i32,
) {
    SLOT_FOLDER_COPY.store(percent.clamp(-1, 101), Ordering::Release);
}

/// The ROM folder's SD card isn't in: the shelf greys its carts and
/// won't insert one (Siham 2026-11-16).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetRomsMissing(
    _env: *mut c_void, _this: *mut c_void, missing: jboolean,
) {
    ROMS_MISSING.store(missing != 0, Ordering::Release);
}

/// Android brought RetroArch's manual states in (after the launch, beta17.1):
/// they become Polaroids on a low-priority thread.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAdoptManualStates(
    _env: *mut c_void, _this: *mut c_void,
) {
    crate::game::adopt_manual_states_later();
}
