//! Library > RomM: the server's catalogue, downloads and save sync.
use super::*;

// ---------------------------------------------------------------------------
// Library > RomM (runtime/romm.rs, RommPage.kt).

/// The page's next request to Android, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollRommRequest(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let request = romm::ROMM_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
    request.and_then(|s| env.new_string(s).ok())
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// The server's games: [{id, platform, title, label}].
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRommCatalog(
    mut env: JNIEnv<'_>, _this: JObject<'_>, json: JString<'_>,
) {
    let Ok(text) = env.get_string(&json).map(|s| s.to_string_lossy().into_owned()) else { return };
    match serde_json::from_str::<Vec<romm::RommEntry>>(&text) {
        Ok(entries) => push(Input::RommCatalog(entries)),
        Err(error) => push(Input::RommStatus(1, format!("RomM's list wasn't understood ({error}).")
            .chars().take(100).collect())),
    }
}

/// One game again, with its header read from the server: {id, platform,
/// title, label, code, gb_title, gb_code, gb_japan, gb_cgb_flag}.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRommHeader(
    mut env: JNIEnv<'_>, _this: JObject<'_>, json: JString<'_>,
) {
    let Ok(text) = env.get_string(&json).map(|s| s.to_string_lossy().into_owned()) else { return };
    if let Ok(entry) = serde_json::from_str::<romm::RommEntry>(&text) {
        push(Input::RommHeader(entry));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRommStatus(
    mut env: JNIEnv<'_>, _this: JObject<'_>, kind: jint, text: JString<'_>,
) {
    let text = env.get_string(&text).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    push(Input::RommStatus(kind, text));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRommLabel(
    _env: *mut c_void, _this: *mut c_void, id: jni::sys::jlong,
) {
    push(Input::RommLabel(id));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRommProgress(
    _env: *mut c_void, _this: *mut c_void, done: jint, total: jint, percent: jint,
) {
    push(Input::RommProgress(done, total, percent));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRommDownloaded(
    _env: *mut c_void, _this: *mut c_void, id: jni::sys::jlong, ok: jboolean,
) {
    push(Input::RommDownloaded(id, ok != 0));
}

/// Library > RomM's filters: {search, region, official, hide_shelf, favorites}.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRommFilter(
    mut env: JNIEnv<'_>, _this: JObject<'_>, json: JString<'_>,
) {
    let Ok(text) = env.get_string(&json).map(|s| s.to_string_lossy().into_owned()) else { return };
    if let Ok(filter) = serde_json::from_str::<romm::RommFilter>(&text) {
        push(Input::RommFilter(filter));
    }
}

/// Sync Saves with RomM: 0 RomM not connected, 1 off, 2 on.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetRommSync(
    _env: *mut c_void, _this: *mut c_void, state: i32,
) {
    ROMM_SYNC.store(state.clamp(0, 2) as u8, Ordering::Release);
}

/// Sync States with RomM (3.0): 0 RomM not connected, 1 off, 2 on, 3 off
/// and idle (Sync Saves with RomM is off).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetRommStates(
    _env: *mut c_void, _this: *mut c_void, state: i32,
) {
    ROMM_STATES.store(state.clamp(0, 3) as u8, Ordering::Release);
}
