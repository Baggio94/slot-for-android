//! JNI entry points: every native function MainActivity (and SlotKeys,
//! GameKeys) calls, one file per subject. Each one only hands its values
//! to the engine or reads them back; the work happens in runtime.rs and
//! its modules.
use super::*;

mod frame;
mod library;
mod input;
mod game;
mod audio;
mod status;
mod link;
mod share;
mod ra;
mod romm_server;
mod apps;
mod textures;

// The input queue, shared by the files that queue a key or a request.
use input::push;
pub(super) use game::EXTERNAL_BEGIN;
pub(super) use ra::RA_WORK;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use frame::exercise_session_graphics_recovery;
pub(super) fn jstring_of(env: &mut JNIEnv<'_>, text: &str) -> jstring {
    env.new_string(text).map_or(std::ptr::null_mut(), |v| v.into_raw())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    /// `Class.nativeName` for every `external fun native…` of the Kotlin
    /// classes, and for every `Java_fyi_slot_konkr_<Class>_native…` here.
    fn kotlin_externals() -> BTreeSet<String> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../android/app/src/main/java/fyi/slot/konkr");
        let mut out = BTreeSet::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let class = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text.lines().filter(|l| l.contains("external fun ")) {
                let name = line.split("external fun ").nth(1).unwrap().split('(').next().unwrap().trim();
                out.insert(format!("{class}.{name}"));
            }
        }
        out
    }

    /// Most live here; a few sit next to what they serve (library.rs,
    /// egl_presentation.rs), so the whole crate is read.
    fn rust_exports() -> BTreeSet<String> {
        fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { files(&path, out) } else if path.extension().is_some_and(|e| e == "rs") { out.push(path) }
            }
        }
        let mut paths = Vec::new();
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut paths);
        let mut out = BTreeSet::new();
        for path in paths {
            let text = std::fs::read_to_string(path).unwrap();
            for part in text.split("fn Java_fyi_slot_konkr_").skip(1) {
                let symbol: String = part.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if let Some((class, name)) = symbol.split_once('_') {
                    out.insert(format!("{class}.{name}"));
                }
            }
        }
        out
    }

    /// Kotlin draws a paused menu at rest less often until PAUSE_QUIET
    /// goes: every way a key comes in must say it.
    #[test]
    fn any_key_wakes_a_paused_menu_at_rest() {
        use super::super::{Ordering, LAST_INPUT_AT, PAUSE_QUIET};
        use std::ptr::null_mut;
        let keys: [fn(); 2] = [
            || super::input::Java_fyi_slot_konkr_MainActivity_nativeKey(null_mut(), null_mut(), 0, 0),
            || super::input::Java_fyi_slot_konkr_MainActivity_nativePadKey(null_mut(), null_mut(), 0, 0, 0, 0),
        ];
        for key in keys {
            PAUSE_QUIET.store(true, Ordering::Release);
            LAST_INPUT_AT.store(0, Ordering::Release);
            key();
            assert!(!PAUSE_QUIET.load(Ordering::Acquire));
            assert!(LAST_INPUT_AT.load(Ordering::Acquire) > 0);
            // The frame being drawn when the key came still counted it as rest.
            super::super::publish_pause_rest(true);
            assert!(!PAUSE_QUIET.load(Ordering::Acquire));
        }
        LAST_INPUT_AT.store(super::super::uptime_ms() - 1_000, Ordering::Release);
        super::super::publish_pause_rest(true);
        assert!(PAUSE_QUIET.load(Ordering::Acquire));
        super::super::publish_pause_rest(false);
        assert!(!PAUSE_QUIET.load(Ordering::Acquire));
    }

    #[test]
    fn every_kotlin_native_function_has_its_rust_side_and_back() {
        let (kotlin, rust) = (kotlin_externals(), rust_exports());
        assert!(kotlin.len() > 100, "{} Kotlin externals found", kotlin.len());
        let missing: Vec<_> = kotlin.difference(&rust).collect();
        let unused: Vec<_> = rust.difference(&kotlin).collect();
        assert!(missing.is_empty(), "Kotlin declares these, Rust lacks them: {missing:?}");
        assert!(unused.is_empty(), "Rust exports these, Kotlin never declares them: {unused:?}");
    }

    /// Kotlin gives an `internal` function another JVM name in each build
    /// ("nativeTryShelfToast$app_release"), which Java_… no longer matches:
    /// 3.4.0-beta2 crashed at the first label toast. A native, or a Kotlin
    /// function Rust calls by name, is never internal.
    #[test]
    fn no_native_function_or_rust_callback_is_internal() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../android/app/src/main/java/fyi/slot/konkr");
        let mut wrong = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text.lines() {
                let callback = line.contains("fun onNativePcmReady(");
                if (line.contains("external fun ") || callback) && line.trim_start().starts_with("internal ") {
                    wrong.push(format!("{}: {}", path.file_name().unwrap().to_string_lossy(), line.trim()));
                }
            }
        }
        assert!(wrong.is_empty(), "internal, so renamed by Kotlin: {wrong:?}");
    }
}
