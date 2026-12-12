//! Two players: the link cable over the network and home-console netplay.
use super::*;

/// Kotlin resolves the connected Wi-Fi interface and takes a MulticastLock
/// before handing its IPv4 address to the independent Rust discovery worker.
/// Android's user-visible confirmation for sharing a complete ROM with
/// a trusted KMLB/4 mixed-cartridge peer. AGL never shows dialogs or blocks.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLinkPeerRomDecision(
    _env: *mut c_void, _activity: *mut c_void, choice: i32,
) {
    INPUT.lock().unwrap_or_else(|e| e.into_inner())
        .push_back(Input::LinkPeerRomConsent(choice));
}

/// Safe short fingerprint derived from an authenticated Ed25519 public key;
/// no peer strings or ROM data reach the Android dialog.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLinkPeerLabel(
    env: JNIEnv<'_>, _activity: JObject<'_>,
) -> jstring {
    LINK_PEER_LABEL.lock().unwrap_or_else(|e| e.into_inner())
        .as_ref().and_then(|value| env.new_string(value).ok())
        .map_or(std::ptr::null_mut(), |value| value.into_raw())
}

/// Internet Multiplayer: the room-code message the host's share sheet sends.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLinkShareText(
    env: JNIEnv<'_>, _activity: JObject<'_>,
) -> jstring {
    LINK_SHARE_TEXT.lock().unwrap_or_else(|e| e.into_inner())
        .as_ref().and_then(|value| env.new_string(value).ok())
        .map_or(std::ptr::null_mut(), |value| value.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLinkNetworkReady(
    mut env: JNIEnv<'_>, _this: JObject<'_>, ipv4: JString<'_>,
) {
    if let Ok(value) = env.get_string(&ipv4) {
        INPUT.lock().unwrap_or_else(|e| e.into_inner())
            .push_back(Input::LinkNetworkReady(value.to_string_lossy().into_owned()));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLinkNetworkError(
    mut env: JNIEnv<'_>, _this: JObject<'_>, reason: JString<'_>,
) {
    if let Ok(value) = env.get_string(&reason) {
        INPUT.lock().unwrap_or_else(|e| e.into_inner())
            .push_back(Input::LinkNetworkError(value.to_string_lossy().into_owned()));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLinkNeedsMulticast(
    _env: *mut c_void, _this: *mut c_void,
) -> jboolean {
    LINK_NEEDS_MULTICAST.load(Ordering::Acquire) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeLinkActive(
    _env: *mut c_void, _this: *mut c_void,
) -> jboolean {
    LINK_ACTIVE.load(Ordering::Acquire) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeHomeNetplayActive(
    _env: *mut c_void, _this: *mut c_void,
) -> jboolean {
    HOME_NETPLAY_ACTIVE.load(Ordering::Acquire) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetMgbaLinkRecoveryEnabled(
    _env: *mut c_void, _this: *mut c_void, enabled: jboolean,
) {
    MGBA_CABLE_RECOVERY.store(enabled != 0, Ordering::Release);
    crate::game::log_launch_timing(if enabled != 0 {
        "A12 Link recovery setting: a11"
    } else {
        "A12 Link recovery setting: legacy"
    });
}
