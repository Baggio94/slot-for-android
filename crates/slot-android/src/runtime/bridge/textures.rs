//! Nintendo 64 > HD Textures (textures_page.rs): Kotlin's rows in, the
//! page's requests out, and each game's own switch (MainTextures).
use super::*;
use crate::runtime::textures_page::{game_textures, set_game_textures, TEXTURES_COMMANDS, TEXTURES_LIST};

/// The page's rows, as JSON: [{"id": the pack's game, "title", "value"}].
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTexturesList(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, json: JString<'_>,
) {
    let Ok(json) = env.get_string(&json).map(|s| s.to_string_lossy().into_owned()) else { return };
    if let Ok(rows) = serde_json::from_str(&json) {
        *TEXTURES_LIST.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows);
    }
}

/// The page's next request, or null (UI action 105).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTexturesCommand(
    mut env: JNIEnv<'_>, _activity: JObject<'_>,
) -> jstring {
    match TEXTURES_COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).pop_front() {
        Some(command) => jstring_of(&mut env, &command),
        None => std::ptr::null_mut(),
    }
}

/// An N64 game's own HD Textures. Read on the page's thread, never GL's.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTexturesOn(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, uri: JString<'_>,
) -> jni::sys::jboolean {
    let Ok(uri) = env.get_string(&uri).map(|s| s.to_string_lossy().into_owned()) else { return 1 };
    let root = PATHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(root, _)| root.clone());
    root.is_none_or(|root| game_textures(&root, &uri)) as jni::sys::jboolean
}

/// The same, turned on or off.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetTexturesOn(
    mut env: JNIEnv<'_>, _activity: JObject<'_>, uri: JString<'_>, on: jni::sys::jboolean,
) {
    let Ok(uri) = env.get_string(&uri).map(|s| s.to_string_lossy().into_owned()) else { return };
    let root = PATHS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(root, _)| root.clone());
    if let Some(Err(error)) = root.map(|root| set_game_textures(&root, &uri, on != 0)) {
        set_error_message("Couldn't save this game's settings.", &error);
    }
}
