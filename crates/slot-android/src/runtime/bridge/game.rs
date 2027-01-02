//! A game: its launch, its end, the lid, sleep and the hand-over to other apps.
use super::*;

/// A frontend handed slot. a game (MainActivity.acceptFrontendLaunch): its
/// address, its file name, a library key and the core it asks for. Gives the
/// address of the ROM to copy meanwhile (frontend::rom_to_copy), else "".
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFrontendLaunch(
    mut env: JNIEnv<'_>, _activity: JObject<'_>,
    uri: JString<'_>, name: JString<'_>, key: JString<'_>, core: JString<'_>, no_folder: jboolean,
) -> jstring {
    let mut text = |value: &JString<'_>| env.get_string(value).ok()
        .map(|value| value.to_string_lossy().trim().chars().filter(|c| !c.is_control()).take(4096).collect::<String>())
        .unwrap_or_default();
    let ask = crate::runtime::frontend::FrontendAsk {
        uri: text(&uri), name: text(&name), key: text(&key), core: text(&core),
    };
    let mut rom = None;
    if !ask.uri.is_empty() || !ask.key.is_empty() {
        crate::runtime::frontend::no_folder(no_folder != 0);
        rom = {
            let library = crate::library::LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
            library.entries.as_ref()
                .and_then(|entries| crate::runtime::frontend::rom_to_copy(entries, &library.keys, &ask))
        };
        push(Input::FrontendLaunch(ask));
    }
    env.new_string(rom.unwrap_or_default()).map_or(std::ptr::null_mut(), |rom| rom.into_raw())
}

/// The game just handed over is being prepared (MainActivity.startLaunch):
/// its cart won't ask for it (nativePollLaunchUri).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLaunchEarly(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, uri: JString<'_>,
) {
    if let Ok(uri) = env.get_string(&uri) { crate::runtime::frontend::set_early(uri.to_string_lossy().into_owned()); }
}

/// Whether slot. is to go back to the frontend, read after each frame
/// (MainActivity's renderer): the way back taken at once, not at the next
/// 100 ms pulse.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFrontendLeaveWaiting(
    _env: *mut c_void, _activity: *mut c_void,
) -> jni::sys::jboolean {
    u8::from(crate::runtime::frontend::LEAVE.load(Ordering::Acquire))
}

/// Whether a frontend's game is going out, read after each frame: the
/// frontend is uncovered behind slot. while its screen goes dark.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFrontendGoing(
    _env: *mut c_void, _activity: *mut c_void,
) -> jni::sys::jboolean {
    u8::from(crate::runtime::frontend::GOING.load(Ordering::Acquire))
}

/// Android's start screen is over slot., opened for a frontend's game, or it
/// just went: the game's screen comes on after it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeStartScreen(
    _env: *mut c_void, _activity: *mut c_void, up: jni::sys::jboolean,
) {
    crate::runtime::frontend::START_SCREEN.lock().unwrap_or_else(|e| e.into_inner()).set(up != 0);
}

/// A frontend's game isn't in the library (once: taken): 1 the ROM folder is
/// to be read again, 2 the frontend's file itself, 0 nothing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTakeFrontendLook(
    _env: *mut c_void, _activity: *mut c_void,
) -> jint {
    crate::runtime::frontend::take_look()
}

/// The frontend's file was read: its cart as the ROM folder's scan makes
/// them, or "". `window`: slot. asks for the ROM folder.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFrontendFile(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, cart: JString<'_>, window: jboolean,
) {
    let cart = env.get_string(&cart).ok().and_then(|cart| serde_json::from_str(&cart.to_string_lossy()).ok());
    crate::runtime::frontend::file_read(cart, window != 0);
}

/// Back to the frontend, from the window asking for the ROM folder.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFrontendWindowBack(
    _env: *mut c_void, _activity: *mut c_void,
) {
    crate::runtime::frontend::window_back();
}

/// The ROM folder was read again, or chosen. `waiting`: the game is in it, for the
/// shelves to take once no game plays.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFrontendLooked(
    _env: *mut c_void, _activity: *mut c_void, waiting: jboolean,
) {
    crate::runtime::frontend::looked(waiting != 0);
}

/// The frontend's game is ejected and saved: slot. goes back to the
/// frontend (once: taken).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTakeFrontendLeave(
    _env: *mut c_void, _activity: *mut c_void,
) -> jni::sys::jboolean {
    u8::from(crate::runtime::frontend::LEAVE.swap(false, Ordering::AcqRel))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeExternalReturn(
    _env: *mut c_void, _activity: *mut c_void,
) {
    push(Input::ExternalReturn);
}

/// The Android game slot. handed over is gone (MainAndroidGames).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAndroidReturn(
    _env: *mut c_void, _activity: *mut c_void,
) {
    push(Input::AndroidReturn);
}

/// The Android game's last picture, before nativeAndroidReturn: RGBA rows
/// as Android's Bitmap gives them, kept as the B,G,R,X a game's frame is.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAndroidPicture(
    env: JNIEnv<'_>, _activity: JObject<'_>, rgba: jni::objects::JByteArray<'_>, width: jint, height: jint,
) {
    let picture = android_picture(env.convert_byte_array(&rgba).ok(), width, height);
    *ANDROID_PICTURE.lock().unwrap_or_else(|e| e.into_inner()) = picture;
}

/// RGBA rows to a game frame's B,G,R,X; none when the size doesn't add up.
pub(in crate::runtime) fn android_picture(rgba: Option<Vec<u8>>, width: jint, height: jint)
    -> Option<(Vec<u8>, u32, u32)>
{
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    if width == 0 || height == 0 || width > 4096 || height > 4096 { return None; }
    let mut pixels = rgba?;
    if pixels.len() != (width * height * 4) as usize { return None; }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Some((pixels, width, height))
}

/// The Android game handed over starts afresh (A or the slot. button held
/// at the insert); read once.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAndroidFresh(
    _env: *mut c_void, _activity: *mut c_void,
) -> jboolean {
    u8::from(ANDROID_FRESH.swap(false, Ordering::AcqRel))
}

/// Settings > Systems > Android's options (settings::android_options).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAndroidOptions(
    _env: *mut c_void, _activity: *mut c_void,
) -> jint {
    ANDROID_OPTIONS.load(Ordering::Acquire)
}

/// Android's version (Build.VERSION.SDK_INT), once at the start.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetAndroidSdk(
    _env: *mut c_void, _activity: *mut c_void, sdk: jint,
) {
    ANDROID_SDK.store(u32::try_from(sdk).unwrap_or(0), Ordering::Release);
}

/// What Android says of the slot. button's service and of the Home app,
/// shown on Settings > Systems > Android.
/// `name`: the Home app's when it isn't slot. ("" none chosen).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetAndroidStatus(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, mode: jboolean, home: jboolean, name: JString<'_>,
) {
    ANDROID_STATUS.store(u8::from(mode != 0) | u8::from(home != 0) << 1, Ordering::Release);
    let name = env.get_string(&name).map(|s| s.to_string_lossy().trim().to_owned()).unwrap_or_default();
    let mut shown = ANDROID_HOME_NAME.lock().unwrap_or_else(|e| e.into_inner());
    if *shown != name { *shown = name; }
}

/// An Android page opens over a slot. page that must stay behind it (the
/// ROM folder picker over Library > RomM). A flag, not an Input: onPause's
/// nativeResetInput empties the queue before the renderer could read it.
pub(in crate::runtime) static EXTERNAL_BEGIN: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeExternalBegin(
    _env: *mut c_void, _activity: *mut c_void,
) {
    EXTERNAL_BEGIN.store(true, Ordering::Release);
}

/// A ROM, BIOS or slot. folder was chosen from Library.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeExternalClose(
    _env: *mut c_void, _activity: *mut c_void,
) {
    push(Input::ExternalClose);
}

/// Set only after Android's destination-core Save State dialogue has been
/// answered, and consume exactly once at the matching ROM load.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetNextResumeMode(
    _env: *mut c_void, _this: *mut c_void, mode: jint,
) {
    NEXT_RESUME_MODE.store(if matches!(mode, -1..=1) {mode} else {-1},
        Ordering::Release);
}

/// The next game's soundtrack files, open: names, then descriptors, which
/// are this side's to close.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSoundtrack(
    mut env: JNIEnv<'_>, _this: JObject<'_>,
    names: jni::objects::JObjectArray<'_>, fds: jni::objects::JIntArray<'_>,
) {
    use std::os::fd::{FromRawFd, OwnedFd};
    let mut raw = vec![-1; env.get_array_length(&fds).unwrap_or(0).max(0) as usize];
    let _ = env.get_int_array_region(&fds, 0, &mut raw);
    // Owned at once: a name that can't be read still closes its file.
    let files: Vec<std::fs::File> = raw.into_iter().filter(|fd| *fd >= 0)
        .map(|fd| unsafe { OwnedFd::from_raw_fd(fd) }.into()).collect();
    let mut companions = slot_retro::Companions::new();
    for (index, file) in files.into_iter().enumerate() {
        let Ok(name) = env.get_object_array_element(&names, index as jint) else { break };
        let name = jni::objects::JString::from(name);
        let text = env.get_string(&name).ok().map(String::from);
        let _ = env.delete_local_ref(name);
        if let Some(text) = text { companions.insert(text, std::sync::Arc::new(file)); }
    }
    slot_retro::set_companions(companions);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollSaveFlush(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jni::sys::jstring {
    let item=SAVE_SYNC.lock().unwrap_or_else(|e|e.into_inner()).pop_front();
    match item.and_then(|s|env.new_string(s).ok()) {
        Some(s)=>s.into_raw(),
        None=>std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollCartSfx(
    _env: *mut c_void, _this: *mut c_void,
) -> jint {
    CART_SFX.lock().unwrap_or_else(|e| e.into_inner()).pop_front().unwrap_or(0)
}

/// A cart Splore saved to the ROM folder (Pico8Favourites): it came from the
/// player's own PICO-8, so it plays there, unless that is the default already.
/// Its file name, as the library will name the game (library::game_keys).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePlayOnPico8(
    mut env: JNIEnv<'_>, _this: JObject<'_>, filename: JString<'_>,
) {
    let Ok(name) = env.get_string(&filename) else { return };
    let name = name.to_string_lossy().trim().to_lowercase();
    if name.is_empty() || name.contains('/') { return; }
    let paths = PATHS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some((storage, _)) = paths else { return };
    let key = core_selection::key_of_name(&format!("pico8/{name}"));
    if let Err(error) = slot_store::choose_core(&storage, &key, Platform::Pico8, Core::Pico8) {
        crate::log_warn(&format!("Splore favourite's core not saved: {error}"));
    }
}

/// A launch request waits for Android (3.2 perf): asked by the GL thread
/// after each frame, so the request is taken at once instead of at the
/// next 100 ms pulse. Nothing is taken here.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLaunchWaiting(
    _env: JNIEnv<'_>, _this: JObject<'_>,
) -> jni::sys::jboolean {
    let waiting = REQUEST.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    if waiting { jni::sys::JNI_TRUE } else { jni::sys::JNI_FALSE }
}

/// Whether the launch of [uri] waits: for its own eject's state still being
/// written ([writing]: that cart, None when unknown), or for its save's
/// copy still queued (SAVE_SYNC events, {"uri": …}).
fn launch_waits(uri: &str, pending: bool, writing: Option<&str>, queued: &[String]) -> bool {
    let theirs = |event: &String| serde_json::from_str::<serde_json::Value>(event).ok()
        .and_then(|v| v.get("uri").and_then(|u| u.as_str()).map(|u| u == uri))
        .unwrap_or(true);
    (pending && writing.is_none_or(|w| w == uri)) || queued.iter().any(theirs)
}

#[cfg(test)]
mod android_picture_tests {
    use super::android_picture;

    #[test]
    fn android_pictures_become_game_frames() {
        // Android's red, green: the game frame's B,G,R,X.
        let rgba = vec![255, 0, 0, 7, 0, 255, 0, 0];
        assert_eq!(android_picture(Some(rgba), 2, 1), Some((vec![0, 0, 255, 255, 0, 255, 0, 255], 2, 1)));
        // A size that doesn't add up, or none: no picture, a black screen.
        assert_eq!(android_picture(Some(vec![0; 8]), 3, 1), None);
        assert_eq!(android_picture(Some(vec![0; 8]), -2, -1), None);
        assert_eq!(android_picture(None, 2, 1), None);
    }
}

#[cfg(test)]
mod launch_wait_tests {
    use super::launch_waits;

    #[test]
    fn only_the_same_cart_waits_for_its_eject() {
        let event = |uri: &str| serde_json::json!({"uri": uri, "core": "pico8"}).to_string();
        // PICO-8's big state still being written: PICO-8 waits, a Neo Geo game doesn't.
        assert!(launch_waits("content://pico", true, Some("content://pico"), &[]));
        assert!(!launch_waits("content://neo", true, Some("content://pico"), &[]));
        // A write for an unknown cart: everyone waits, as before.
        assert!(launch_waits("content://neo", true, None, &[]));
        // Its save's copy still queued: the same cart waits, another doesn't.
        assert!(launch_waits("content://pico", false, None, &[event("content://pico")]));
        assert!(!launch_waits("content://neo", false, None, &[event("content://pico")]));
        // An event that can't be read: wait, as before.
        assert!(launch_waits("content://neo", false, None, &["?".into()]));
        assert!(!launch_waits("content://neo", false, None, &[]));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollLaunchUri(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    // The last eject's state is still being written: its save is copied on
    // first (SAVE_SYNC), then a launch of that cart reads it whole. Another
    // cart starts at once (3.4.0-beta7: after PICO-8's 33 MB state, a Neo
    // Geo game waited up to 1.3 s).
    let mut request = REQUEST.lock().unwrap_or_else(|e| e.into_inner());
    let Some(uri) = request.as_deref() else { return std::ptr::null_mut() };
    let writing = STATE_WRITTEN_FOR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let queued: Vec<String> = SAVE_SYNC.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect();
    if launch_waits(uri, crate::game::state_writes_pending(), writing.as_deref(), &queued) {
        return std::ptr::null_mut();
    }
    let next = request.take();
    drop(request);
    if next.is_some() { crate::frame_watch::handed(); }
    match next.and_then(|v| env.new_string(v).ok()) {
        Some(v) => v.into_raw(), None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeGameReady(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>, path: JString<'_>,
) {
    if let (Ok(uri), Ok(path)) = (env.get_string(&uri), env.get_string(&path)) {
        push(Input::GameReady {
            uri: uri.to_string_lossy().into_owned(),
            path: path.to_string_lossy().into_owned(),
        });
    }
}

/// The game may open now, before its slot. folder is read: nativeGameReady
/// follows, or nativeLetGameGo first. False: it opens then, as ever.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeGameAhead(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>, path: JString<'_>,
) -> jboolean {
    let (Ok(uri), Ok(path)) = (env.get_string(&uri), env.get_string(&path)) else { return 0 };
    if !crate::ahead::GAME.ask() { return 0; }
    push(Input::GameAhead { uri: uri.to_string_lossy().into_owned(), path: path.to_string_lossy().into_owned() });
    1
}

/// Waits until the game opened ahead is closed, at most [ms]: its files are
/// about to change. False when it is still open.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLetGameGo(
    _env: *mut c_void, _this: *mut c_void, ms: jint,
) -> jboolean {
    crate::ahead::GAME.let_go(Duration::from_millis(ms.max(0) as u64)).into()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeGameError(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>, message: JString<'_>,
) {
    if let (Ok(uri), Ok(message)) = (env.get_string(&uri), env.get_string(&message)) {
        push(Input::GameError {
            uri: uri.to_string_lossy().into_owned(),
            message: message.to_string_lossy().into_owned(),
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeBackGesture(
    _env: *mut c_void, _this: *mut c_void,
) { push(Input::BackGesture); }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLidCover(
    _env: *mut c_void, _this: *mut c_void, closed: jboolean,
) { push(Input::LidCover(closed != 0, false)); }

/// The lid with no cover animation: the RG Rotate opened out of sleep.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLidCoverNow(
    _env: *mut c_void, _this: *mut c_void, closed: jboolean,
) { push(Input::LidCover(closed != 0, true)); }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRotateSleepState(
    _env: *mut c_void, _this: *mut c_void, state: jint,
) { ROTATE_SLEEP_STATE.store(state.clamp(0, 2) as u8, Ordering::Release); }

/// Settings > Interface > RG Rotate: [dim after s, sleep after s (0 never),
/// black cover with no game, animations].
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRotateDelays<'a>(
    env: JNIEnv<'a>, _this: JObject<'a>,
) -> jni::sys::jintArray {
    let packed = ROTATE_DELAYS.load(Ordering::Acquire);
    let values = [((packed >> 16) & 0x3fff) as i32, (packed & 0xffff) as i32,
        ((packed >> 30) & 1) as i32, ((packed >> 31) & 1) as i32];
    match env.new_int_array(4) {
        Ok(array) => {
            let _ = env.set_int_array_region(&array, 0, &values);
            array.into_raw()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLidStep(
    _env: *mut c_void, _this: *mut c_void,
) { push(Input::LidStep); }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeIsPlaying(
    _env: *mut c_void, _this: *mut c_void,
) -> jboolean { PLAYING.load(Ordering::Acquire) as jboolean }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeGameUnpaused(
    _env: *mut c_void, _this: *mut c_void,
) -> jboolean { GAME_UNPAUSED.load(Ordering::Acquire) as jboolean }

/// The player answered a window before the game, after `ms` (beta39): the
/// insertion's line leaves it out.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLaunchAsked(
    _env: *mut c_void, _this: *mut c_void, ms: i64,
) {
    crate::frame_watch::asked(ms.max(0) as u128);
    crate::runtime::frontend::launch_asked(ms.max(0) as u64);
}

/// The answer starts the game: no shelf between the window and its screen.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLaunchAnswered(
    _env: *mut c_void, _this: *mut c_void,
) {
    crate::runtime::frontend::launch_answered();
}
