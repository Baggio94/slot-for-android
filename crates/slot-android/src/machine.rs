//! An arcade machine's own settings (its DIP switches: Difficulty, Lives,
//! Coin A...), as FinalBurn Neo declares them for the game it plays, and the
//! player's choices for that game (Game Menu > Settings > Machine).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The player's choices, by the core's own key; a switch left as the machine
/// came isn't in it.
pub type Choices = BTreeMap<String, String>;

/// One switch: what the page says, its values in the machine's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switch {
    pub key: String,
    pub name: String,
    pub values: Vec<String>,
    /// The value the machine comes with.
    pub factory: String,
}

impl Switch {
    /// The value after (or before) this one, round the list.
    pub fn next(&self, now: &str, right: bool) -> &str {
        let count = self.values.len();
        let at = self.values.iter().position(|value| value == now).unwrap_or(0);
        &self.values[(at + if right { 1 } else { count - 1 }) % count]
    }
}

/// Beside the game's other settings, which travel with the slot. folder.
pub fn path(storage: &Path, id: &str) -> PathBuf {
    storage.join("GameEmulation").join(format!("{id}.machine.json"))
}

pub fn load(path: &Path) -> Choices {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub fn save(path: &Path, choices: &Choices) -> Result<(), String> {
    if choices.is_empty() {
        return match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    if let Some(folder) = path.parent() { std::fs::create_dir_all(folder).map_err(|e| e.to_string())?; }
    let data = serde_json::to_vec_pretty(choices).map_err(|e| e.to_string())?;
    slot_store::atomic_write(path, &data).map_err(|e| e.to_string())
}

/// The page's switches out of the core's: those it can't name, and Flip
/// Screen (the picture upside down), are left out. The core gives the
/// factory value first, then the others.
pub fn switches(declared: Vec<(String, String, Vec<String>)>) -> Vec<Switch> {
    declared.into_iter().filter_map(|(key, name, values)| {
        let plain = name.to_lowercase();
        if ["unused", "unknown", "flip screen", "dipswitch "].iter().any(|word| plain.starts_with(word))
            || plain == "flip" { return None; }
        let factory = values.first()?.clone();
        let mut own: Vec<String> = Vec::new();
        for value in values { if !own.contains(&value) { own.push(value); } }
        if own.len() < 2 { return None; }
        Some(Switch { key, name: name.replace('_', " "), values: in_order(own), factory })
    }).collect()
}

/// A switch's words as the page says them: some come with two spaces
/// ("1 Coin  1 Credit").
pub fn said(words: &str) -> String { words.split_whitespace().collect::<Vec<_>>().join(" ") }

/// The values in their natural order where they have one (Easy to Hardest,
/// 1 to 16, Off then On), else as the core gives them.
fn in_order(values: Vec<String>) -> Vec<String> {
    let sorted = |rank: fn(&str) -> Option<u32>| -> Option<Vec<String>> {
        let mut ranked = values.iter().map(|value| rank(value).map(|r| (r, value.clone())))
            .collect::<Option<Vec<_>>>()?;
        ranked.sort_by_key(|(rank, _)| *rank);
        ranked.windows(2).all(|pair| pair[0].0 != pair[1].0)
            .then(|| ranked.into_iter().map(|(_, value)| value).collect())
    };
    sorted(word_rank).or_else(|| sorted(number_rank)).unwrap_or(values)
}

fn word_rank(value: &str) -> Option<u32> {
    let word = value.to_lowercase().replace('_', " ");
    Some(match word.trim() {
        "off" | "no" | "easiest" => 0,
        "very easy" => 1,
        "easy" => 2,
        "easier" => 3,
        "normal" | "medium" | "moderate" => 4,
        "medium hard" => 5,
        "hard" | "difficult" => 6,
        "harder" => 7,
        "very hard" | "very difficult" => 8,
        "hardest" | "on" | "yes" => 9,
        _ => return None,
    })
}

/// "3", "Level 3", "8 (Normal)": the one number they are told by.
fn number_rank(value: &str) -> Option<u32> {
    let text = value.trim();
    let text = text.strip_prefix("Level ").unwrap_or(text);
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = text[digits..].trim();
    if !rest.is_empty() && !rest.starts_with('(') { return None; }
    text[..digits].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared(name: &str, values: &[&str]) -> (String, String, Vec<String>) {
        (format!("fbneo-dipswitch-1943-{name}"), name.into(), values.iter().map(|v| v.to_string()).collect())
    }

    #[test]
    fn a_machines_settings_have_one_space_between_words() {
        assert_eq!(said("1 Coin  1 Credit"), "1 Coin 1 Credit");
        assert_eq!(said(" Free Play "), "Free Play");
    }

    #[test]
    fn a_machines_settings_read_from_easy_to_hard_whatever_it_came_with() {
        let read = |name, values: &[&str]| switches(vec![declared(name, values)]).remove(0);
        let difficulty = read("Difficulty", &["8 (Normal)", "1 (Easy)", "2", "10", "9", "16 (Difficult)"]);
        assert_eq!(difficulty.values, ["1 (Easy)", "2", "8 (Normal)", "9", "10", "16 (Difficult)"]);
        assert_eq!(difficulty.factory, "8 (Normal)");
        assert_eq!((difficulty.next("8 (Normal)", true), difficulty.next("8 (Normal)", false)), ("9", "2"));
        assert_eq!(difficulty.next("16 (Difficult)", true), "1 (Easy)");
        assert_eq!(read("Difficulty", &["Normal", "Easy", "Hard", "Hardest"]).values, ["Easy", "Normal", "Hard", "Hardest"]);
        assert_eq!(read("Free_Play", &["On", "Off"]).values, ["Off", "On"]);
        assert_eq!(read("Free_Play", &["On", "Off"]).name, "Free Play");
        // Coins have no such order: the machine's own, a value said twice once.
        assert_eq!(read("Coin A", &["1 Coin 1 Play", "4 Coins 1 Play", "4 Coins 1 Play", "2 Coins 1 Play"]).values,
            ["1 Coin 1 Play", "4 Coins 1 Play", "2 Coins 1 Play"]);
        assert_eq!(read("Lives", &["3", "2", "5", "Infinite"]).values, ["3", "2", "5", "Infinite"]);
    }

    #[test]
    fn the_page_leaves_out_what_means_nothing_to_a_player() {
        let page = switches(vec![declared("Flip Screen", &["Off", "On"]), declared("Unused", &["Off", "On"]),
            declared("Unknown 2", &["Off", "On"]), declared("Region", &["World"]), declared("Lives", &["3", "5"])]);
        assert_eq!(page.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Lives"]);
    }

    #[test]
    fn a_game_keeps_its_machine_settings_and_forgets_them_once_back_to_the_factorys() {
        let root = tempfile::tempdir().unwrap();
        let file = path(root.path(), "0123456789abcdef");
        assert!(load(&file).is_empty());
        let choices = Choices::from([("fbneo-dipswitch-1943-Lives".to_string(), "5".to_string())]);
        save(&file, &choices).unwrap();
        assert_eq!(load(&file), choices);
        save(&file, &Choices::new()).unwrap();
        assert!(!file.exists());
        save(&file, &Choices::new()).unwrap();
    }
}
