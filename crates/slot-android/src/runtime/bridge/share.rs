//! Sending a cart to another handheld (runtime/cart_share.rs).
use super::*;

/// Readable from the GL renderer without consulting Android preferences.
/// Android persists the opt-in first and then updates this display flag.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetShareSaves(
    _env: *mut c_void, _this: *mut c_void, enabled: jboolean,
) {
    SHARE_SAVES_ENABLED.store(enabled != 0, Ordering::Release);
    crate::gb_core_switch::set_sharing(enabled != 0);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareNeedsMulticast(
    _env: *mut c_void, _this: *mut c_void,
) -> jboolean {
    cart_share::SHARE_NEEDS_MULTICAST.load(Ordering::Acquire) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareNetworkReady(
    mut env: JNIEnv<'_>, _this: JObject<'_>, ipv4: JString<'_>, name: JString<'_>,
) {
    let ip = env.get_string(&ipv4).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    let name = env.get_string(&name).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    push(Input::ShareNetwork(ip, name));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareNetworkError(
    mut env: JNIEnv<'_>, _this: JObject<'_>, reason: JString<'_>,
) {
    let reason = env.get_string(&reason).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    push(Input::ShareNetworkError(reason));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareRomUri(
    mut env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let uri = cart_share::SHARE_ROM_URI.lock().unwrap_or_else(|e| e.into_inner()).clone();
    jstring_of(&mut env, &uri)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareRomReady(
    mut env: JNIEnv<'_>, _this: JObject<'_>, path: JString<'_>,
) {
    let path = env.get_string(&path).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    push(Input::ShareRomReady(path));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareImportInfo(
    mut env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let info = cart_share::SHARE_IMPORT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    jstring_of(&mut env, &info)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareImported(
    mut env: JNIEnv<'_>, _this: JObject<'_>, uri: JString<'_>,
) {
    let uri = env.get_string(&uri).map(|v| v.to_string_lossy().into_owned()).unwrap_or_default();
    push(Input::ShareImported(uri));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareChoiceText(
    mut env: JNIEnv<'_>, _this: JObject<'_>,
) -> jstring {
    let text = cart_share::SHARE_CHOICE_TEXT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    jstring_of(&mut env, &text)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeShareSaveChoice(
    _env: *mut c_void, _this: *mut c_void, choice: jint,
) {
    push(Input::ShareSaveChoice(choice));
}
