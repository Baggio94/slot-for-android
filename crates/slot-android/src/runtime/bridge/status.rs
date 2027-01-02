//! What the shelf shows around the carts: the status bar, messages, toasts, the task pill and updates.
use super::*;

/// Metadata is delivered from Android through the existing render-thread queue.
/// No JNI thread may create a texture or mutate the GL-owned Engine directly.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeUpdateStatus(
    mut env: JNIEnv<'_>, _this: JObject<'_>,
    status: jint, installed: JString<'_>, available: JString<'_>, automatic: jboolean,
) {
    let Ok(current) = env.get_string(&installed) else {return;};
    let Ok(candidate) = env.get_string(&available) else {return;};
    let current = current.to_string_lossy().into_owned();
    let candidate = candidate.to_string_lossy().into_owned();
    if current.is_empty() || current.len() > 48 || !current.is_ascii() ||
        candidate.len() > 48 || !candidate.is_ascii() {return;}
    push(Input::UpdateStatus(status.clamp(0,5) as u8,current,candidate,automatic != 0));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollUiAction(
    _env: *mut c_void, _this: *mut c_void,
) -> jint {
    UI_ACTION.lock().unwrap_or_else(|e| e.into_inner()).pop_front().unwrap_or(0)
}

/// Android provides the local clock and device battery to the original Slot footer.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSystemStatus(
    mut env: JNIEnv<'_>, _this: JObject<'_>, clock: JString<'_>,
    percent: jint, charging: jboolean,
) {
    let Ok(clock) = env.get_string(&clock) else { return; };
    let clock = clock.to_string_lossy().into_owned();
    if clock.len() > 16 || !clock.chars().all(|c| c.is_ascii_digit() || c == ':') { return; }
    crate::emulation::set_local_clock(&clock);
    let battery = if (0..=100).contains(&percent) {
        Some(Battery { percent: percent as u8,
            charge: if charging != 0 { Charge::Charging } else { Charge::Discharging } })
    } else { None };
    {
        let mut status = SYSTEM_STATUS.lock().unwrap_or_else(|p| p.into_inner());
        status.clock = clock;
        status.battery = battery;
    }
    SYSTEM_STATUS_REV.fetch_add(1, Ordering::Release);
}

/// Today's date in Android's language, sent just before nativeSystemStatus
/// (which bumps the revision): the closed RG Rotate's clocks show it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSystemDate(
    mut env: JNIEnv<'_>, _this: JObject<'_>, date: JString<'_>,
) {
    let Ok(date) = env.get_string(&date) else { return; };
    let date = date.to_string_lossy().chars().take(32).collect::<String>();
    SYSTEM_STATUS.lock().unwrap_or_else(|p| p.into_inner()).date = date;
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTryShelfToast(
    mut env: JNIEnv<'_>, _this: JObject<'_>, text: JString<'_>, long: jboolean,
) -> jboolean {
    if !SHELF_TOAST_ALLOWED.load(Ordering::Acquire) { return 0; }
    let Ok(value) = env.get_string(&text) else { return 0; };
    let words: String = value.to_string_lossy().chars()
        .map(|c| if c.is_control() { ' ' } else { c }).take(180).collect();
    if words.trim().is_empty() { return 0; }
    let Ok(mut request) = SHELF_TOAST_REQUEST.try_lock() else { return 0; };
    *request = Some((words, long != 0, Instant::now()));
    // A paused menu at rest draws again at once to show it.
    PAUSE_QUIET.store(false, Ordering::Release);
    1
}

/// A message asked while an Android window was closing (beta16.1): slot.
/// shows it in its own place once its page is back (within 8 s), as a
/// collection's confirmation, never as Android's toast at the bottom.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeQueueShelfToast(
    mut env: JNIEnv<'_>, _this: JObject<'_>, text: JString<'_>, long: jboolean,
) {
    let Ok(value) = env.get_string(&text) else { return };
    let words: String = value.to_string_lossy().chars().map(|c| if c.is_control() { ' ' } else { c }).take(180).collect();
    if words.trim().is_empty() { return; }
    *SHELF_TOAST_REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = Some((words, long != 0, Instant::now()));
}

// Collection confirmation can arrive before the first carousel frame
// after an external dialog. Queue it explicitly instead of falling back
// to an Android toast at the physical screen bottom.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeQueueCollectionToast(
    mut env: JNIEnv<'_>, _this: JObject<'_>, text: JString<'_>,
) {
    let Ok(value)=env.get_string(&text) else{return;};
    let words:String=value.to_string_lossy().chars().map(|c|if c.is_control(){' '}else{c}).take(180).collect();
    if words.trim().is_empty(){return;}
    *SHELF_TOAST_REQUEST.lock().unwrap_or_else(|e|e.into_inner())=Some((words,false,Instant::now()));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollMessage(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    match MESSAGE.lock().unwrap_or_else(|e| e.into_inner()).take().and_then(|v| env.new_string(v).ok()) {
        Some(v) => v.into_raw(), None => std::ptr::null_mut(),
    }
}

/// The update's download, 0 to 100 % (About shows DOWNLOADING 42%).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeUpdateProgress(
    _env: *mut c_void, _this: *mut c_void, percent: i32,
) {
    push(Input::UpdateProgress(percent.clamp(0, 100) as u8));
}

/// The task pill's tasks (beta39), most important first: a line each,
/// "kind<TAB>progress<TAB>words"; empty when nothing runs. Sent only when
/// it changes.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetTaskPill(
    mut env: JNIEnv<'_>, _this: JObject<'_>, spec: JString<'_>,
) {
    let Ok(spec) = env.get_string(&spec) else { return };
    *TASK_PILL.lock().unwrap_or_else(|e| e.into_inner()) = spec.to_string_lossy().into_owned();
    TASK_PILL_REV.fetch_add(1, Ordering::AcqRel);
}

/// Wi-Fi and Bluetooth's width on the status line (canvas pixels): the task
/// pill sits before them (Siham 2026-11-19).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetStatusIconsWidth(
    _env: *mut c_void, _this: *mut c_void, width: jint,
) { STATUS_ICONS_W.store(width.clamp(0, 400) as u32, Ordering::Release); }
