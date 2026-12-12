//! APPS, slot.'s own page (apps_page.rs): Kotlin's list and icons in, the
//! page's requests out (AppsCatalog).
use super::*;
use crate::runtime::apps_page::{parse_apps, straight_icon, AppIcon, APPS_COMMANDS, APPS_LIST, APP_ICONS, APP_ICON_SERIAL};

/// The launcher's apps, as JSON: [{"l": name, "p": package, "g": game}].
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAppsList(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, json: JString<'_>,
) {
    let Ok(json) = env.get_string(&json).map(|s| s.to_string_lossy().into_owned()) else { return };
    if let Some(list) = parse_apps(&json) {
        *APPS_LIST.lock().unwrap_or_else(|e| e.into_inner()) = Some(list);
    }
}

/// An app's icon: Android's premultiplied RGBA rows; `stamp`, the app's
/// last update.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAppIcon(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, package: JString<'_>, stamp: jni::sys::jlong,
    rgba: jni::objects::JByteArray<'_>, width: jint, height: jint,
) {
    let Ok(package) = env.get_string(&package).map(|s| s.to_string_lossy().into_owned()) else { return };
    let Some((rgba, w, h)) = env.convert_byte_array(&rgba).ok().and_then(|rgba| straight_icon(rgba, width, height))
        else { return };
    let serial = APP_ICON_SERIAL.fetch_add(1, Ordering::AcqRel) + 1;
    APP_ICONS.lock().unwrap_or_else(|e| e.into_inner()).insert(package, AppIcon { stamp, rgba, w, h, serial });
}

/// The stamp of the icon slot. has for `package`, or -1: Kotlin draws only
/// the icons slot. lacks or that changed.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAppIconStamp(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, package: JString<'_>,
) -> jni::sys::jlong {
    let Ok(package) = env.get_string(&package).map(|s| s.to_string_lossy().into_owned()) else { return -1 };
    APP_ICONS.lock().unwrap_or_else(|e| e.into_inner()).get(&package).map_or(-1, |icon| icon.stamp)
}

/// The page's next request, or null (UI action 104).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAppsCommand(
    mut env: JNIEnv<'_>, _activity: JObject<'_>,
) -> jstring {
    match APPS_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).pop_front() {
        Some(command) => jstring_of(&mut env, &command),
        None => std::ptr::null_mut(),
    }
}
