//! Slot v1.7 ten-entry Recents rack, isolated in private Android storage.
//! Preserve actual ROM/SRAM/RTC locations; only remember stable ROM URIs.
use std::path::Path;
use slot_store::Cart;
const FILE: &str = "konkr-recents.json";
const MAX: usize = 10;

/// A list handed to the background writer and not written yet: what Recents
/// holds meanwhile (a second launch right after the first kept both).
static PENDING: std::sync::Mutex<Option<(std::path::PathBuf, Vec<String>)>> = std::sync::Mutex::new(None);

/// Writes `list` on the background writer; `load` gives it until then.
pub fn store_later(root: &Path, list: Vec<String>) {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some((root.to_path_buf(), list.clone()));
    let at = root.to_path_buf();
    crate::later_write::write(root.join(FILE), move || {
        if let Err(err) = store(&at, &list) {
            crate::log_warn(&format!("unable to update recents rack: {err}"));
        }
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if pending.as_ref().is_some_and(|(root, waiting)| *root == at && *waiting == list) {
            *pending = None;
        }
    });
}

pub fn load(root: &Path) -> Vec<String> {
    if let Some((_, list)) = PENDING.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        .filter(|(at, _)| at == root) {
        return list.clone();
    }
    std::fs::read(root.join(FILE)).ok()
        .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
        .unwrap_or_default().into_iter().filter(|v| !v.is_empty())
        .take(MAX).collect()
}
/// The list with this game first, by its portable name (2.5).
pub fn append(previous: &[String], uri: &str) -> Vec<String> {
    let named = crate::favorites::named(previous.to_vec());
    append_previous(&named, &crate::library::game_key(uri))
}
pub fn append_previous(previous: &[String], uri: &str) -> Vec<String> {
    let mut output=Vec::with_capacity(MAX);
    if !uri.is_empty() { output.push(uri.to_owned()); }
    for item in previous {
        if output.len()==MAX { break; }
        if !item.is_empty() && !output.contains(item) {
            output.push(item.clone());
        }
    }
    output
}
pub fn store(root: &Path, list: &[String]) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    let bytes=serde_json::to_vec_pretty(list).map_err(std::io::Error::other)?;
    slot_store::atomic_write(&root.join(FILE),&bytes)
}
/// Ignore missing library entries rather than reintroducing ghost cartridges;
/// duplicate ROM URIs always select the same existing source cart.
pub fn carts(ids: &[String], base: &[&[Cart]]) -> Vec<Cart> {
    let carts = crate::favorites::by_uri(base);
    ids.iter().filter_map(|uri| carts.get(uri.as_str()).map(|cart| (*cart).clone())).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_launch_written_later_is_in_recents_at_once() {
        let dir = std::env::temp_dir().join(format!("slot-recents-later-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        store_later(&dir, vec!["b".into(), "a".into()]);
        assert_eq!(load(&dir), ["b", "a"]);
        let next = append_previous(&load(&dir), "c");
        store_later(&dir, next);
        assert_eq!(load(&dir), ["c", "b", "a"]);
        assert!(PENDING.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn actual_launch_is_most_recent_and_never_duplicates_or_exceeds_ten() {
        let mut recent=vec![];
        for i in 0..15 { recent=append_previous(&recent,&format!("content://game/{i}")); }
        assert_eq!(recent.len(),10);
        assert_eq!(recent[0],"content://game/14");
        assert_eq!(recent[9],"content://game/5");
        let again=append_previous(&recent,"content://game/9");
        assert_eq!(again.len(),10);
        assert_eq!(again[0],"content://game/9");
        assert_eq!(again.iter().filter(|s|s.ends_with("/9")).count(),1);
    }
    #[test]
    fn state_persists_and_hiding_rack_does_not_erase_play_history() {
        let path=std::env::temp_dir().join(format!("konkr-recents-{}",std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        store(&path,&["content://game/a".into()]).unwrap();
        assert_eq!(load(&path),vec!["content://game/a".to_string()]);
        std::fs::remove_dir_all(path).unwrap();
    }
}
