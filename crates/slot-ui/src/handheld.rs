//! Which maker a handheld is from and how that maker writes its name, for
//! the About label: the logo, then the model in the maker's own lettering
//! (Siham 2026-12-28). A handheld nobody here knows is `None`: the label
//! keeps slot.'s wordmark and the name Android gives.

use std::fmt::Write;

macro_rules! logo {
    ($name:literal) => { include_str!(concat!("../assets/brands/", $name, ".svg")) };
}
macro_rules! drawn {
    ($name:literal) => { include_str!(concat!("../assets/brands/names/", $name, ".svg")) };
}

/// The model's name, under or beside the logo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelName {
    /// The maker's own drawing or lettering, as SVG.
    Svg(String),
    /// Nothing drawn by the maker was found: slot.'s own type.
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handheld {
    pub brand: Brand,
    pub name: ModelName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brand { Konkr, Retroid, Ayaneo, Anbernic, Ayn, Mangmi, Gpd, Powkiddy, Abxylute }

impl Brand {
    pub const ALL: [Brand; 9] = [Brand::Konkr, Brand::Retroid, Brand::Ayaneo, Brand::Anbernic,
        Brand::Ayn, Brand::Mangmi, Brand::Gpd, Brand::Powkiddy, Brand::Abxylute];

    pub fn logo(self) -> &'static str {
        match self {
            Brand::Konkr => logo!("konkr"),
            Brand::Retroid => logo!("retroid"),
            Brand::Ayaneo => logo!("ayaneo"),
            Brand::Anbernic => logo!("anbernic"),
            Brand::Ayn => logo!("ayn"),
            Brand::Mangmi => logo!("mangmi"),
            Brand::Gpd => logo!("gpd"),
            Brand::Powkiddy => logo!("powkiddy"),
            Brand::Abxylute => logo!("abxylute"),
        }
    }

    /// Words of the model that the logo already says.
    fn said_by_the_logo(self, word: &str) -> bool {
        match self {
            Brand::Konkr => matches!(word, "konkr" | "ayaneo"),
            Brand::Retroid => matches!(word, "retroid" | "moorechip" | "pocket"),
            Brand::Ayaneo => word == "ayaneo",
            Brand::Anbernic => word == "anbernic",
            Brand::Ayn => word == "ayn",
            Brand::Mangmi => word == "mangmi",
            Brand::Gpd => word == "gpd",
            Brand::Powkiddy => word == "powkiddy",
            Brand::Abxylute => word == "abxylute",
        }
    }

    /// The letters this maker writes all its models with, where a free font
    /// matches them: a model that comes out later is written the same way.
    fn letters(self) -> Option<&'static str> {
        match self {
            Brand::Anbernic => Some(include_str!("../assets/brands/letters/anbernic.tsv")),
            Brand::Ayn => Some(include_str!("../assets/brands/letters/ayn.tsv")),
            Brand::Mangmi => Some(include_str!("../assets/brands/letters/mangmi.tsv")),
            Brand::Retroid => Some(include_str!("../assets/brands/letters/retroid.tsv")),
            _ => None,
        }
    }
}

/// The KONKR Pocket Advance, which gives Android another name than its own
/// (maker ARBOR, model GT78-VN).
pub fn konkr_pocket_advance() -> Handheld {
    Handheld { brand: Brand::Konkr, name: ModelName::Svg(drawn!("konkr-pocket-advance").into()) }
}

/// The handheld behind Android's `maker` (manufacturer and brand) and
/// `model`. Many report a factory or a chip maker instead of their own name
/// ("Moorechip", "QUALCOMM"), so the model counts as much as the maker.
pub fn handheld(maker: &str, model: &str) -> Option<Handheld> {
    let said: Vec<String> = words(maker).chain(words(model)).map(|w| w.to_lowercase()).collect();
    let is = |name: &str| said.iter().any(|w| w == name);
    let first = words(model).next().unwrap_or_default().to_lowercase();
    let code = |prefix: &str| first.strip_prefix(prefix)
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    let brand = if is("konkr") { Brand::Konkr }
        else if is("ayaneo") { Brand::Ayaneo }
        else if is("retroid") || is("moorechip") { Brand::Retroid }
        else if is("anbernic") || code("rg") || matches!(first.as_str(), "rg" | "rgds" | "rgcube") { Brand::Anbernic }
        else if is("ayn") || first == "odin" || code("odin") { Brand::Ayn }
        else if is("mangmi") { Brand::Mangmi }
        else if is("gpd") { Brand::Gpd }
        else if is("powkiddy") { Brand::Powkiddy }
        else if is("abxylute") { Brand::Abxylute }
        else { return None };
    let rest: Vec<&str> = words(model).filter(|w| !brand.said_by_the_logo(&w.to_lowercase())).collect();
    let key: String = rest.concat().to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    // KONKR is AYANEO's: some of its handhelds may only name AYANEO.
    let konkr = match key.as_str() {
        "pocketadvance" => Some(drawn!("konkr-pocket-advance")),
        "pocketblock" => Some(drawn!("konkr-pocket-block")),
        // One name on the box whatever the chip inside (Elite, G3...).
        k if k.starts_with("pocketfit") => Some(drawn!("konkr-pocket-fit")),
        _ => None,
    };
    if let (Brand::Konkr | Brand::Ayaneo, Some(svg)) = (brand, konkr) {
        return Some(Handheld { brand: Brand::Konkr, name: ModelName::Svg(svg.into()) });
    }
    let drawn = match brand {
        Brand::Retroid => match key.strip_prefix("rp").unwrap_or(&key) {
            "5" => Some(drawn!("retroid-5")),
            "6" => Some(drawn!("retroid-6")),
            "classic" => Some(drawn!("retroid-classic")),
            "flip2" => Some(drawn!("retroid-flip-2")),
            "flip3" => Some(drawn!("retroid-flip-3")),
            "nova" => Some(drawn!("retroid-nova")),
            _ => None,
        },
        Brand::Ayaneo => match key.as_str() {
            "pocketace" => Some(drawn!("ayaneo-pocket-ace")),
            "pocketairmini" => Some(drawn!("ayaneo-pocket-air-mini")),
            "pocketdmg" => Some(drawn!("ayaneo-pocket-dmg")),
            "pocketds" => Some(drawn!("ayaneo-pocket-ds")),
            "pocketevo" => Some(drawn!("ayaneo-pocket-evo")),
            "pocketmicro" => Some(drawn!("ayaneo-pocket-micro")),
            "pocketmicro2" => Some(drawn!("ayaneo-pocket-micro-2")),
            "pocketmicroclassic" => Some(drawn!("ayaneo-pocket-micro-classic")),
            "pocketplay" => Some(drawn!("ayaneo-pocket-play")),
            "pockets" => Some(drawn!("ayaneo-pocket-s")),
            "pockets2" => Some(drawn!("ayaneo-pocket-s2")),
            "pocketsmini" => Some(drawn!("ayaneo-pocket-s-mini")),
            "pocketvert" => Some(drawn!("ayaneo-pocket-vert")),
            _ => None,
        },
        _ => None,
    };
    let name = if let Some(svg) = drawn {
        ModelName::Svg(svg.into())
    } else if let Some(letters) = brand.letters() {
        let name = written(brand, &rest);
        match lettering(letters, &name) {
            Some(svg) => ModelName::Svg(svg),
            None => ModelName::Text(name),
        }
    } else {
        ModelName::Text(rest.join(" "))
    };
    Some(Handheld { brand, name })
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| c.is_whitespace() || c == '_').filter(|w| !w.is_empty())
}

/// The model as its maker writes it: "RG405M" is "RG 405M" on Anbernic's
/// boxes, "Odin 2" is "ODIN2" on AYN's.
fn written(brand: Brand, words: &[&str]) -> String {
    let mut out: Vec<String> = Vec::new();
    for word in words {
        let lower = word.to_lowercase();
        if brand == Brand::Anbernic && lower.len() > 2 && lower.starts_with("rg") && word.is_ascii() {
            out.push("RG".into());
            out.push(cased(&word[2..]));
        } else if brand == Brand::Ayn && out.last().is_some_and(|w| w == "ODIN")
            && word.chars().all(|c| c.is_ascii_digit()) {
            out.last_mut().unwrap().push_str(word);
        } else {
            out.push(cased(word));
        }
    }
    out.join(" ")
}

fn cased(word: &str) -> String {
    match word.to_lowercase().as_str() {
        "rotate" => "Rotate", "cube" => "Cube", "slide" => "Slide", "arc" => "Arc",
        "plus" => "Plus", "pro" => "Pro", "max" => "Max", "mini" => "Mini", "lite" => "Lite",
        "ultra" => "Ultra", "portal" => "Portal", "thor" => "Thor", "pocket" => "Pocket",
        "duo" => "Duo", "flip" => "Flip",
        "rg" => "RG", "ds" => "DS", "air" => "AIR", "odin" => "ODIN",
        _ if word.contains(|c: char| c.is_ascii_digit()) => return word.to_uppercase(),
        _ => return word.to_string(),
    }.to_string()
}

/// `name` set in a maker's letters, as one drawing cut to its ink. None
/// when there is nothing to write or a character is missing.
fn lettering(letters: &str, name: &str) -> Option<String> {
    let (mut pen, mut paths) = (0.0f32, String::new());
    let mut ink = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for ch in name.chars() {
        let line = letters.lines().find(|l| l.starts_with(ch))?;
        let mut cells = line.split('\t').skip(1);
        let mut number = || cells.next()?.parse::<f32>().ok();
        let (advance, x0, y0, x1, y1) = (number()?, number()?, number()?, number()?, number()?);
        let path = cells.next()?;
        if !path.is_empty() {
            ink = [ink[0].min(pen + x0), ink[1].min(y0), ink[2].max(pen + x1), ink[3].max(y1)];
            write!(paths, r##"<path transform="translate({pen} 0)" d="{path}"/>"##).ok()?;
        }
        pen += advance;
    }
    if paths.is_empty() { return None; }
    let (w, h) = (ink[2] - ink[0], ink[3] - ink[1]);
    Some(format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {w} {h}"><g fill="#fff">{paths}</g></svg>"##,
        ink[0], ink[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(maker: &str, model: &str) -> (Brand, String) {
        let found = handheld(maker, model).unwrap_or_else(|| panic!("{maker} {model} is not known"));
        let svg = |s: &str| matches!(&found.name, ModelName::Svg(have) if have == s);
        let rest: Vec<&str> = words(model).filter(|w| !found.brand.said_by_the_logo(&w.to_lowercase())).collect();
        let text = match &found.name {
            ModelName::Text(t) => format!("text {t}"),
            ModelName::Svg(_) => {
                let set = written(found.brand, &rest);
                match found.brand.letters().and_then(|l| lettering(l, &set)) {
                    Some(s) if svg(&s) => set,
                    _ => "drawn".into(),
                }
            }
        };
        (found.brand, text)
    }

    #[test]
    fn a_handheld_is_known_even_when_android_names_its_factory() {
        for (maker, model, brand) in [
            ("Moorechip Retroid", "Retroid Pocket Classic", Brand::Retroid),
            ("Moorechip", "Retroid Pocket 6", Brand::Retroid),
            ("QUALCOMM qti", "AYANEO Pocket MICRO 2", Brand::Ayaneo),
            ("AYANEO AYANEO", "Pocket ACE", Brand::Ayaneo),
            ("alps alps", "RG405M", Brand::Anbernic),
            ("unknown", "RG Rotate", Brand::Anbernic),
            ("KONKR KONKR", "Pocket FIT", Brand::Konkr),
            ("AYANEO AYANEO", "KONKR Pocket BLOCK", Brand::Konkr),
            ("AYANEO KONKR", "Pocket FIT Elite", Brand::Konkr),
            ("ayn AYN", "Odin3", Brand::Ayn),
            ("MANGMI MANGMI", "AIR X", Brand::Mangmi),
            ("GPD GPD", "XP Plus", Brand::Gpd),
            ("Powkiddy", "X28", Brand::Powkiddy),
            ("abxylute", "One Pro", Brand::Abxylute),
        ] {
            assert_eq!(handheld(maker, model).map(|h| h.brand), Some(brand), "{maker} {model}");
        }
    }

    /// Phones, tablets and boxes keep slot.'s wordmark: no maker's logo on
    /// a device that is not theirs.
    #[test]
    fn another_device_never_gets_a_handheld_makers_logo() {
        for (maker, model) in [("Google google", "Pixel 9"), ("samsung samsung", "SM-S921B"),
            ("Xiaomi Xiaomi", "Thor"), ("Lenovo Lenovo", "Pocket Nova"), ("HUAWEI", "nova 5"),
            ("unknown", "Regal"), ("unknown", "RGB lamp"), ("Orange", "Rogue 6"), ("", "")] {
            assert_eq!(handheld(maker, model), None, "{maker} {model}");
        }
    }

    #[test]
    fn a_model_is_written_as_its_maker_writes_it() {
        for (maker, model, shown) in [
            ("Anbernic", "RG Rotate", "RG Rotate"), ("Anbernic", "RG477M", "RG 477M"),
            ("Anbernic", "RG 47G1", "RG 47G1"), ("Anbernic", "RG DS PLUS", "RG DS Plus"),
            ("Anbernic", "RGcube", "RG Cube"), ("Anbernic", "RG 477M", "RG 477M"),
            ("AYN", "Thor", "Thor"), ("AYN", "AYN Thor Max", "Thor Max"),
            ("AYN", "Odin3", "ODIN3"), ("AYN", "Odin2 Portal", "ODIN2 Portal"), ("AYN", "Odin 2 Mini", "ODIN2 Mini"),
            ("MANGMI", "AIR X", "AIR X"), ("MANGMI", "Air Y Pro", "AIR Y Pro"), ("MANGMI", "Pocket Max", "Pocket Max"),
            ("Moorechip", "Retroid Pocket Duo", "Duo"), ("Moorechip", "Retroid Pocket 4 Pro", "4 Pro"),
            ("Moorechip", "Retroid Pocket Mini", "Mini"), ("Moorechip", "Retroid Pocket 3+", "3+"),
            ("AYANEO", "AYANEO Pocket AIR", "text Pocket AIR"), ("Powkiddy", "POWKIDDY X28", "text X28"),
            ("abxylute", "abxylute E1", "text E1"),
        ] {
            assert_eq!(name(maker, model).1, shown, "{maker} {model}");
        }
    }

    #[test]
    fn every_drawn_name_is_on_its_own_handheld_only() {
        let models = [
            ("KONKR", "Pocket Advance"), ("KONKR", "Pocket BLOCK"), ("KONKR", "Pocket FIT"),
            ("Moorechip", "Retroid Pocket Classic"), ("Moorechip", "Retroid Pocket 5"),
            ("Moorechip", "Retroid Pocket 6"), ("Moorechip", "Retroid Pocket Flip 2"),
            ("Moorechip", "Retroid Pocket Flip 3"), ("Moorechip", "Retroid Pocket Nova"),
            ("AYANEO", "Pocket ACE"), ("AYANEO", "Pocket AIR Mini"), ("AYANEO", "Pocket DMG"),
            ("AYANEO", "Pocket DS"), ("AYANEO", "Pocket EVO"), ("AYANEO", "Pocket MICRO"),
            ("AYANEO", "Pocket MICRO 2"), ("AYANEO", "Pocket MICRO Classic"), ("AYANEO", "Pocket PLAY"),
            ("AYANEO", "Pocket S"), ("AYANEO", "Pocket S2"), ("AYANEO", "Pocket S Mini"), ("AYANEO", "Pocket VERT"),
        ];
        let mut seen = std::collections::HashSet::new();
        for (maker, model) in models {
            assert_eq!(name(maker, model).1, "drawn", "{model}");
            let Some(Handheld { name: ModelName::Svg(svg), .. }) = handheld(maker, model) else { unreachable!() };
            assert!(seen.insert(svg), "{model} shows another handheld's name");
        }
        assert_eq!(handheld("KONKR", "Pocket Advance"), Some(konkr_pocket_advance()));
    }

    #[test]
    fn a_makers_letters_cover_every_model_name() {
        for brand in Brand::ALL {
            let Some(letters) = brand.letters() else { continue };
            for ch in ('A'..='Z').chain('a'..='z').chain('0'..='9').chain(" -+.".chars()) {
                assert!(letters.lines().any(|l| l.starts_with(ch)), "{brand:?} has no {ch:?}");
            }
        }
        // Nothing left to write, or another alphabet: never a broken drawing.
        assert_eq!(name("Moorechip", "Retroid Pocket").1, "text ");
        assert_eq!(name("Anbernic", "RG 掌机").1, "text RG 掌机");
    }
}
