//! SAF ROM library metadata. SAF content URIs are *not* POSIX file paths.
//! This module only converts metadata and never attempts filesystem I/O on URIs.
use serde::Deserialize;
use slot_store::{sort_key, Cart, Outline, Platform, ShellChoice, ShellFinish};
use slot_store::gb::{Class, Header};
use std::path::{Path, PathBuf};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// RomLibrary.MAX_ROMS: the most carts a shelf holds (issue #122).
const MAX_ROMS: usize = 10_000;

/// Language variants grouped into one cartridge (issue #168): the player's
/// choice (`Config/language_variants.ini`), its selected member per cart,
/// and the carts they asked to ungroup. Off by default.
pub const LANGUAGE_VARIANTS_FILE: &str = "Config/language_variants.ini";
static LANGUAGE_VARIANTS: AtomicBool = AtomicBool::new(false);

pub fn language_variants_enabled() -> bool {
    LANGUAGE_VARIANTS.load(Ordering::Acquire)
}

/// The root of slot.'s folder, when the runtime configured it. library.rs
/// also builds without the runtime module (host tests).
fn configured_root() -> Option<PathBuf> {
    #[cfg(any(target_os = "android", all(test, feature = "runtime-tests")))]
    { crate::runtime::library_root() }
    #[cfg(not(any(target_os = "android", all(test, feature = "runtime-tests"))))]
    { None }
}

#[derive(Clone, Debug, Deserialize)]
pub struct RomEntry {
    pub title: String,
    /// The file's name with its extension, as the scan found it.
    #[serde(default)]
    pub filename: String,
    pub platform: String,
    pub uri: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub color_only: bool,
    #[serde(default)]
    pub shell_override: Option<String>,
    // Nintendo GB/GBC header fields are read once by the Android SAF scanner,
    // including from ZIPs, instead of trying to open a content URI as a file.
    #[serde(default)]
    pub gb_title: String,
    #[serde(default)]
    pub gb_code: String,
    #[serde(default)]
    pub gb_japan: bool,
    #[serde(default)]
    pub gb_cgb_flag: Option<i32>,
    // NES / SNES / Mega Drive header facts from the same scan: the
    // region (J, U, E or empty) and battery-backed save.
    #[serde(default)]
    pub home_region: String,
    #[serde(default)]
    pub home_battery: bool,
    /// The Mega Drive header's copyright field: "(C)T-50" is Electronic Arts.
    #[serde(default)]
    pub home_maker: String,
    /// The ROM's own extension inside a ZIP (the scan's rom_ext).
    #[serde(default)]
    pub rom_ext: String,
    /// The shelf name when it isn't the file's: a Neo Geo set's real title
    /// ("Metal Slug" for mslug.zip), its file keeping the set's name.
    #[serde(default)]
    pub display_title: String,
    /// A Neo Geo game found both as a set (.zip, this cart) and as a .neo:
    /// the .neo's address, which Geolith plays (pair_neo_geo_twins).
    #[serde(default)]
    pub twin_uri: String,
    /// A Neo Geo file's set, read by the scan from its name: "stakwin2" for
    /// "Stakes Winner 2 (stakwin2).neo" too (NeoGeoSets.setOf).
    #[serde(default)]
    pub neo_set: String,
    /// A language variant hidden behind its group's primary cart: the
    /// primary cart's URI. Empty on visible carts.
    #[serde(default)]
    pub variant_of: String,
    /// The visible cart's language group, primary first (its own URI). Empty
    /// when the cart has no grouped variants, and on hidden variants.
    #[serde(default)]
    pub variants: Vec<String>,
    /// The cart's own language label from its file name tags: "EN", "EN/FR/DE",
    /// or "ORIG" when it has no explicit language tag.
    #[serde(default)]
    pub language: String,
}

/// One choice of a grouped cartridge's language picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantOption {
    pub uri: String,
    pub label: String,
}

/// A Neo Geo game both as a .zip set and as a .neo is one cart, its .zip's
/// (FinalBurn Neo by default, Geolith on its .neo by SELECT: Siham
/// 2026-11-28). The .neo leaves the list and its address goes with the
/// .zip's entry. Games are paired by their set (the scan's neo_set, else the
/// file name), wherever their folders.
pub fn pair_neo_geo_twins(entries: &mut Vec<RomEntry>) {
    use std::collections::HashMap;
    let ext_of = |entry: &RomEntry| {
        let name = if entry.filename.trim().is_empty() { file_name_of(&entry.uri) } else { entry.filename.clone() };
        name.rsplit_once('.').map(|(stem, ext)| {
            let set = entry.neo_set.trim();
            let key = if set.is_empty() { stem.trim().to_lowercase() } else { set.to_lowercase() };
            (key, ext.to_ascii_lowercase())
        })
    };
    let mut zips: HashMap<String, usize> = HashMap::new();
    for (i, entry) in entries.iter().enumerate() {
        if Platform::parse(&entry.platform) != Some(Platform::NeoGeo) { continue; }
        if let Some((stem, ext)) = ext_of(entry) {
            if ext == "zip" { zips.entry(stem).or_insert(i); }
        }
    }
    if zips.is_empty() { return; }
    let mut twins: Vec<(usize, String)> = Vec::new();
    let mut paired = std::collections::HashSet::new();
    let mut drop = vec![false; entries.len()];
    for (i, entry) in entries.iter().enumerate() {
        if Platform::parse(&entry.platform) != Some(Platform::NeoGeo) { continue; }
        let Some((stem, ext)) = ext_of(entry) else { continue };
        if ext != "neo" { continue; }
        let Some(&zip) = zips.get(&stem) else { continue };
        if !paired.insert(zip) { continue; }
        twins.push((zip, entry.uri.clone()));
        drop[i] = true;
    }
    for (zip, uri) in twins { entries[zip].twin_uri = uri; }
    let mut i = 0;
    entries.retain(|_| { let keep = !drop[i]; i += 1; keep });
}

/// The .neo Geolith plays for this Neo Geo cart, when it has one.
pub fn twin_of(uri: &str) -> Option<String> {
    let library = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    library.entries.as_ref()?.iter()
        .find(|entry| entry.uri == uri && !entry.twin_uri.is_empty())
        .map(|entry| entry.twin_uri.clone())
}

// ---------------------------------------------------------------------------
// Language variants (issue #168): conservative grouping by file name tags.

fn parse_region(token: &str) -> Option<&'static str> {
    Some(match token {
        "usa" | "us" | "u" => "usa",
        "europe" | "eur" | "e" => "europe",
        "world" | "w" => "world",
        "japan" | "jp" | "j" => "japan",
        "korea" => "korea",
        "china" | "hongkong" => "china",
        "asia" => "asia",
        "taiwan" => "taiwan",
        "australia" => "australia",
        _ => return None,
    })
}

fn parse_language(token: &str) -> Option<&'static str> {
    Some(match token {
        "en" | "eng" | "english" => "EN",
        "es" | "esp" | "spa" | "spanish" | "spain" => "ES",
        "fr" | "fra" | "fre" | "french" | "france" => "FR",
        "de" | "deu" | "ger" | "german" | "germany" | "deutsch" => "DE",
        "it" | "ita" | "italian" | "italy" => "IT",
        "pt" | "por" | "portuguese" | "portugal" | "brazil" | "brazilian" => "PT",
        "nl" | "nld" | "dut" | "dutch" | "netherlands" => "NL",
        "sv" | "swe" | "swedish" | "sweden" => "SV",
        "no" | "nor" | "norwegian" | "norway" => "NO",
        "da" | "dan" | "danish" | "denmark" => "DA",
        "fi" | "fin" | "finnish" | "finland" => "FI",
        "pl" | "pol" | "polish" | "poland" => "PL",
        "ru" | "rus" | "russian" | "russia" => "RU",
        "ko" | "kor" | "korean" => "KO",
        "zh" | "chi" | "zho" | "chinese" => "ZH",
        "ja" | "jpn" | "japanese" => "JA",
        "cs" | "cze" | "ces" | "czech" => "CS",
        "hu" | "hun" | "hungarian" => "HU",
        "el" | "gre" | "ell" | "greek" => "EL",
        "tr" | "tur" | "turkish" => "TR",
        "ar" | "ara" | "arabic" => "AR",
        "he" | "heb" | "hebrew" => "HE",
        "ro" | "rum" | "ron" | "romanian" => "RO",
        "uk" | "ukr" | "ukrainian" => "UK",
        "sk" | "slk" | "slovak" => "SK",
        "hr" | "hrv" | "croatian" => "HR",
        "sr" | "srp" | "serbian" => "SR",
        "bg" | "bul" | "bulgarian" => "BG",
        "ca" | "cat" | "catalan" => "CA",
        "eu" | "eus" | "basque" => "EU",
        "gl" | "glg" | "galician" => "GL",
        _ => return None,
    })
}

fn is_number_like(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn is_version_token(token: &str) -> bool {
    let t = token.trim_matches('.');
    t.strip_prefix('v')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()) && is_number_like(rest))
}

fn is_metadata_token(token: &str) -> bool {
    let t = token.trim_matches('.');
    if t.is_empty() { return false; }
    if matches!(t, "rev" | "revision" | "disc" | "disk" | "ver" | "version" | "beta" | "proto"
        | "prototype" | "unl" | "unlicensed" | "demo" | "sample" | "alt" | "aftermarket"
        | "pirate" | "hack" | "v" | "!") {
        return true;
    }
    if is_number_like(t) { return true; }
    if is_version_token(t) { return true; }
    ["rev", "revision", "disc", "disk", "ver", "version"].iter().any(|prefix| {
        t.strip_prefix(prefix).is_some_and(|rest| !rest.is_empty() && is_number_like(rest))
    })
}

fn tag_tokens(content: &str) -> Vec<String> {
    content.split(|c: char| c.is_whitespace()
        || matches!(c, ',' | '/' | '+' | '&' | '|' | '-' | ';' | ':'))
        .filter(|token| !token.is_empty())
        .map(|token| token.to_lowercase())
        .collect()
}

fn file_stem(filename: &str) -> &str {
    match filename.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => stem,
        _ => filename,
    }
}

fn effective_extension(filename: &str, rom_ext: &str) -> String {
    let inner = rom_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if !inner.is_empty() { return inner; }
    filename.rsplit_once('.')
        .map(|(_, ext)| ext.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

/// The name without its removable tags, plus the languages, region rank and
/// tag signature those tags carried. A parenthesised group is only removed
/// when every token in it is a known region, language or metadata tag, so
/// "(Special Edition)" stays part of the title.
fn parse_stem_tags(stem: &str) -> (String, Vec<String>, u8, Vec<String>) {
    let chars: Vec<char> = stem.chars().collect();
    let mut base = String::new();
    let mut languages: Vec<String> = Vec::new();
    let mut regions: Vec<String> = Vec::new();
    let mut signature: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '(' || c == '[' {
            let close = if c == '(' { ')' } else { ']' };
            if let Some(at) = chars[i + 1..].iter().position(|&x| x == close) {
                let end = i + 1 + at;
                let content: String = chars[i + 1..end].iter().collect();
                let tokens = tag_tokens(&content);
                if !tokens.is_empty() && tokens.iter().all(|t| {
                    parse_region(t).is_some() || parse_language(t).is_some() || is_metadata_token(t)
                }) {
                    for token in &tokens {
                        if let Some(code) = parse_language(token) {
                            if !languages.iter().any(|known| known == code) {
                                languages.push(code.to_owned());
                            }
                        }
                        if let Some(region) = parse_region(token) {
                            regions.push(region.to_owned());
                        }
                        signature.push(token.clone());
                    }
                    i = end + 1;
                    continue;
                }
                for &ch in &chars[i..=end] { base.push(ch); }
                i = end + 1;
                continue;
            }
        }
        base.push(c);
        i += 1;
    }
    // Trailing tags outside brackets ("Game Rev 1", "Game v1.1").
    loop {
        let trimmed = base.trim_end_matches(char::is_whitespace);
        let Some((before_last, last_raw)) = trimmed.rsplit_once(char::is_whitespace) else { break };
        let last = last_raw.to_lowercase();
        let mut stripped = false;
        let mut added: Vec<String> = Vec::new();
        if is_version_token(&last) {
            added.push(last.clone());
            base = before_last.to_owned();
            stripped = true;
        } else if is_number_like(last.trim_matches('.')) {
            let before = before_last.trim_end_matches(char::is_whitespace);
            if let Some((head, prev_raw)) = before.rsplit_once(char::is_whitespace) {
                let prev = prev_raw.to_lowercase();
                if matches!(prev.as_str(), "rev" | "revision" | "disc" | "disk" | "ver" | "version" | "v") {
                    added.push(prev);
                    added.push(last.clone());
                    base = head.to_owned();
                    stripped = true;
                }
            }
        }
        if !stripped { break; }
        signature.extend(added);
        base = base.trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == ':').to_owned();
    }
    base = base.replace('_', " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let base = base.trim_matches(|c: char| c == '-' || c == '_' || c == ':' || c == ' ').to_owned();
    let region_rank = if regions.iter().any(|r| r == "usa") { 0 }
        else if regions.iter().any(|r| r == "europe") { 1 }
        else if regions.iter().any(|r| r == "world") { 2 }
        else { 3 };
    signature.sort();
    signature.dedup();
    (base, languages, region_rank, signature)
}

struct VariantMember {
    index: usize,
    key: String,
    languages: Vec<String>,
    region_rank: u8,
    language_rank: u8,
    signature: Vec<String>,
}

/// Group language variants of the same game into their primary cart
/// (issue #168). Conservative: same platform, same base name once known
/// tags are removed, same effective extension, at least two members, at
/// least one explicit language tag, at least two distinct tag signatures
/// and two distinct language sets. Region-only differences never group.
pub fn group_language_variants_with(raw: &[RomEntry], root: Option<&Path>, enabled: bool) -> Vec<RomEntry> {
    if !enabled { return raw.to_vec(); }
    let keys = game_keys(raw);
    let stored = root
        .map(|root| slot_store::ini::read(root, LANGUAGE_VARIANTS_FILE))
        .unwrap_or_default();
    let mut groups: BTreeMap<(usize, String, String), Vec<VariantMember>> = BTreeMap::new();
    for (index, entry) in raw.iter().enumerate() {
        let Some(platform) = Platform::parse(&entry.platform) else { continue };
        if platform == Platform::Android { continue; }
        if !entry.twin_uri.is_empty() || !entry.variant_of.is_empty() { continue; }
        let filename = if entry.filename.trim().is_empty() { file_name_of(&entry.uri) }
            else { entry.filename.trim().to_owned() };
        if filename.is_empty() { continue; }
        let ext = effective_extension(&filename, &entry.rom_ext);
        if ext.is_empty() { continue; }
        let (base, languages, region_rank, signature) = parse_stem_tags(file_stem(&filename));
        if base.is_empty() { continue; }
        let key = keys.get(&entry.uri).cloned().unwrap_or_else(|| entry.uri.clone());
        let language_rank = if languages.is_empty() { 0 }
            else if languages.iter().any(|code| code == "EN") { 1 } else { 2 };
        groups.entry((platform as usize, base, ext)).or_default().push(VariantMember {
            index, key, languages, region_rank, language_rank, signature,
        });
    }
    let mut out = raw.to_vec();
    for members in groups.into_values() {
        if members.len() < 2 { continue; }
        if !members.iter().any(|member| !member.languages.is_empty()) { continue; }
        let signatures: HashSet<&Vec<String>> = members.iter().map(|member| &member.signature).collect();
        if signatures.len() < 2 { continue; }
        let language_sets: HashSet<&Vec<String>> = members.iter().map(|member| &member.languages).collect();
        if language_sets.len() < 2 { continue; }
        let primary = members.iter()
            .min_by_key(|member| (member.region_rank, member.language_rank,
                member.key.to_lowercase(), raw[member.index].uri.clone()))
            .expect("group has members").index;
        let primary_uri = raw[primary].uri.clone();
        let primary_key = keys.get(&primary_uri).cloned().unwrap_or_else(|| primary_uri.clone());
        let ungrouped = format!("off:{}", crate::core_selection::key_of_name(&primary_key));
        if stored.contains_key(&ungrouped) { continue; }
        let label_of = |member: &VariantMember| {
            if member.languages.is_empty() { "ORIG".to_owned() } else { member.languages.join("/") }
        };
        let mut ordered: Vec<&VariantMember> = members.iter().collect();
        ordered.sort_by_key(|member| (label_of(member), member.key.to_lowercase(), raw[member.index].uri.clone()));
        ordered.retain(|member| member.index != primary);
        let primary_member = members.iter().find(|member| member.index == primary).expect("primary is in the group");
        let primary_label = label_of(primary_member);
        ordered.insert(0, primary_member);
        let variants: Vec<String> = ordered.iter().map(|member| raw[member.index].uri.clone()).collect();
        for (at, member) in ordered.iter().enumerate() {
            let index = member.index;
            if at == 0 {
                out[index].variants = variants.clone();
                out[index].language = primary_label.clone();
                out[index].variant_of.clear();
            } else {
                out[index].variant_of = primary_uri.clone();
                out[index].variants.clear();
                out[index].language = label_of(member);
            }
        }
    }
    out
}

/// Turn the language variants setting on or off and rebuild the shelves from
/// the ungrouped scan. Persisted selection is kept for when it is turned on
/// again.
pub fn set_language_variants_enabled(enabled: bool, root: Option<&Path>) {
    LANGUAGE_VARIANTS.store(enabled, Ordering::Release);
    regroup_library(root);
}

/// Only the flag (Engine::new and nativeConfigure sync it with Settings).
pub fn set_language_variants_flag(enabled: bool) {
    LANGUAGE_VARIANTS.store(enabled, Ordering::Release);
}

fn regroup_library(root: Option<&Path>) {
    let mut state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(raw) = state.raw.clone() else { return };
    let entries = group_language_variants_with(&raw, root, language_variants_enabled());
    state.keys = game_keys(&entries);
    state.entries = Some(Arc::new(entries));
    state.version = state.version.wrapping_add(1);
}

fn variant_selection_key(primary_key: &str) -> String {
    format!("sel:{}", crate::core_selection::key_of_name(primary_key))
}

fn variant_ungrouped_key(primary_key: &str) -> String {
    format!("off:{}", crate::core_selection::key_of_name(primary_key))
}

/// The language choices of a grouped cart, primary first. Empty when the
/// cart has no grouped variants.
pub fn variant_options(primary_uri: &str) -> Vec<VariantOption> {
    let state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(entries) = state.entries.as_ref() else { return Vec::new() };
    let Some(primary) = entries.iter().find(|entry| entry.uri == primary_uri
        && entry.variant_of.is_empty() && entry.variants.len() >= 2) else { return Vec::new() };
    primary.variants.iter().filter_map(|uri| {
        entries.iter().find(|entry| &entry.uri == uri).map(|entry| VariantOption {
            uri: uri.clone(),
            label: if entry.language.is_empty() { "ORIG".to_owned() } else { entry.language.clone() },
        })
    }).collect()
}

/// The variant the player chose for this cart, when it isn't the primary.
pub fn selected_variant_uri(primary_uri: &str, root: Option<&Path>) -> Option<String> {
    let root = root?;
    let (primary_key, variants, keys) = {
        let state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let entries = state.entries.as_ref()?;
        let primary = entries.iter().find(|entry| entry.uri == primary_uri
            && entry.variant_of.is_empty() && entry.variants.len() >= 2)?;
        (state.keys.get(primary_uri).cloned().unwrap_or_else(|| primary_uri.to_owned()),
            primary.variants.clone(), state.keys.clone())
    };
    let chosen = slot_store::ini::value(root, LANGUAGE_VARIANTS_FILE, &variant_selection_key(&primary_key))?;
    if chosen.is_empty() { return None; }
    variants.into_iter().find(|uri| uri != primary_uri
        && (chosen == *uri || keys.get(uri).is_some_and(|key| *key == chosen)))
}

/// Save (or clear, with the primary) the chosen language variant for a cart.
pub fn choose_variant(primary_uri: &str, variant_uri: &str, root: Option<&Path>) -> std::io::Result<bool> {
    let (primary_key, variant_key) = {
        let state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entries) = state.entries.as_ref() else { return Ok(false) };
        let Some(primary) = entries.iter().find(|entry| entry.uri == primary_uri
            && entry.variant_of.is_empty() && entry.variants.len() >= 2) else { return Ok(false) };
        if !primary.variants.iter().any(|uri| uri == variant_uri) { return Ok(false); }
        let key_of = |uri: &str| state.keys.get(uri).cloned().unwrap_or_else(|| uri.to_owned());
        (key_of(primary_uri), key_of(variant_uri))
    };
    let Some(root) = root else { return Ok(true) };
    let key = variant_selection_key(&primary_key);
    if variant_uri == primary_uri {
        slot_store::ini::write_entry(root, LANGUAGE_VARIANTS_FILE, &key, None)?;
    } else {
        slot_store::ini::write_entry(root, LANGUAGE_VARIANTS_FILE, &key, Some(&variant_key))?;
    }
    Ok(true)
}

/// Ungroup one cart for good: its variants come back as their own carts and
/// the group stays apart on future scans.
pub fn ungroup_variants(primary_uri: &str, root: Option<&Path>) -> std::io::Result<bool> {
    let primary_key = {
        let state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entries) = state.entries.as_ref() else { return Ok(false) };
        let Some(primary) = entries.iter().find(|entry| entry.uri == primary_uri
            && entry.variant_of.is_empty() && entry.variants.len() >= 2) else { return Ok(false) };
        state.keys.get(primary_uri).cloned().unwrap_or_else(|| primary.uri.clone())
    };
    let Some(root) = root else { return Ok(false) };
    slot_store::ini::write_entry(root, LANGUAGE_VARIANTS_FILE, &variant_selection_key(&primary_key), None)?;
    slot_store::ini::write_entry(root, LANGUAGE_VARIANTS_FILE, &variant_ungrouped_key(&primary_key), Some("1"))?;
    regroup_library(Some(root));
    Ok(true)
}

/// Remove a cart from the in-memory library (and its raw list) after Android
/// deleted it. A primary cart takes its hidden variants with it.
pub fn forget_entry(uri: &str) {
    let mut state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    let group: HashSet<String> = state.entries.as_ref().and_then(|entries| {
        let entry = entries.iter().find(|entry| entry.uri == uri)?;
        Some(if entry.variant_of.is_empty() && !entry.variants.is_empty() {
            entry.variants.iter().cloned().collect()
        } else {
            std::iter::once(entry.uri.clone()).collect()
        })
    }).unwrap_or_else(|| std::iter::once(uri.to_owned()).collect());
    if let Some(entries) = state.entries.as_mut() {
        Arc::make_mut(entries).retain(|entry| !group.contains(&entry.uri));
    }
    if let Some(raw) = state.raw.as_mut() {
        Arc::make_mut(raw).retain(|entry| !group.contains(&entry.uri));
    }
    if let Some(entries) = state.entries.clone() {
        state.keys = game_keys(&entries);
    }
}

/// Every visible cart's hidden language variants, keyed by the primary cart's
/// URI: (hidden URI, hidden portable name) pairs. Favourites, collections
/// and hidden-games lists saved before the group was made resolve through it.
pub fn hidden_variants_map() -> HashMap<String, Vec<(String, String)>> {
    let state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(entries) = state.entries.as_ref() else { return HashMap::new() };
    let mut out: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for entry in entries.iter() {
        if entry.variant_of.is_empty() { continue; }
        let key = state.keys.get(&entry.uri).cloned().unwrap_or_else(|| entry.uri.clone());
        out.entry(entry.variant_of.clone()).or_default().push((entry.uri.clone(), key));
    }
    out
}

/// The hidden language variants behind `uri` (its own group's primary URI):
/// (hidden URI, hidden portable name) pairs. Empty when it has none.
pub fn hidden_variants_of(uri: &str) -> Vec<(String, String)> {
    hidden_variants_map().remove(uri).unwrap_or_default()
}

/// Maps each hidden variant's URI and portable name to its group's primary
/// cart URI. Empty when no cart is grouped.
pub fn variant_aliases() -> HashMap<String, String> {
    let state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(entries) = state.entries.as_ref() else { return HashMap::new() };
    let mut map = HashMap::new();
    for entry in entries.iter() {
        if entry.variant_of.is_empty() || entry.variant_of == entry.uri { continue; }
        map.insert(entry.uri.clone(), entry.variant_of.clone());
        if let Some(key) = state.keys.get(&entry.uri) {
            map.insert(key.clone(), entry.variant_of.clone());
        }
    }
    map
}

pub struct LibraryState {
    pub version: u64,
    /// None: no folder selected yet, show empty shelf and onboarding.
    /// Some([]): scanned folder has no supported games; show empty shelf.
    /// Shared: the frame takes a snapshot without copying every entry.
    pub entries: Option<std::sync::Arc<Vec<RomEntry>>>,
    /// The entries before language variants are grouped: re-derived when
    /// the setting changes or a cart is ungrouped.
    pub raw: Option<std::sync::Arc<Vec<RomEntry>>>,
    /// Each cart's portable name (see `game_key`), by its Android address.
    pub keys: BTreeMap<String, String>,
    /// The Android games (MainAndroidGames), told apart from the ROM
    /// folder's scan and joined to it on the shelves.
    pub android: Vec<RomEntry>,
}

pub static LIBRARY: Mutex<LibraryState> = Mutex::new(LibraryState {
    version: 0,
    entries: None,
    raw: None,
    keys: BTreeMap::new(),
    android: Vec::new(),
});

/// A game's name that stays the same on another handheld: its system and
/// its file name, in lower case (`gba/pokemon emerald (usa).gba`), where
/// the Android address of the file changes with each device and card
/// (Siham 2026-11-16, slot. 2.5 portability). Two games of a system with
/// the same file name in different folders take their path in the ROM
/// folder instead. A cart outside the library keeps its address.
pub fn game_key(uri: &str) -> String {
    let library = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    library.keys.get(uri).cloned().unwrap_or_else(|| uri.to_owned())
}

/// Every cart's portable name (see `game_key`).
pub fn game_keys(entries: &[RomEntry]) -> BTreeMap<String, String> {
    let named: Vec<(String, String)> = entries.iter().map(|entry| {
        let name = if entry.filename.trim().is_empty() { file_name_of(&entry.uri) }
            else { entry.filename.trim().to_owned() };
        (entry.uri.clone(), format!("{}/{}", entry.platform.to_lowercase(), name.to_lowercase()))
    }).collect();
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (_, key) in &named { *seen.entry(key.as_str()).or_default() += 1; }
    let mut keys = BTreeMap::new();
    for ((uri, key), entry) in named.iter().zip(entries) {
        let key = if seen[key.as_str()] > 1 {
            match path_in_tree(uri) {
                Some(path) => format!("{}/{}", entry.platform.to_lowercase(), path.to_lowercase()),
                None => uri.clone(),
            }
        } else { key.clone() };
        keys.insert(uri.clone(), key);
    }
    keys
}

/// The file's path inside the folder chosen in Android's picker, from a
/// tree document address (`.../tree/primary%3ARoms/document/primary%3ARoms%2FGBA%2Fx.gba`
/// gives `GBA/x.gba`).
pub fn path_in_tree(uri: &str) -> Option<String> {
    let rest = uri.split_once("/tree/")?.1;
    let (tree, document) = rest.split_once("/document/")?;
    let (tree, document) = (percent_decode(tree)?, percent_decode(document)?);
    let path = document.strip_prefix(&tree)?.strip_prefix('/')?;
    (!path.is_empty()).then(|| path.to_owned())
}

/// The file's name from its address, when the scan didn't give one.
pub(crate) fn file_name_of(uri: &str) -> String {
    let last = uri.rsplit('/').next().unwrap_or(uri);
    let decoded = percent_decode(last).unwrap_or_else(|| last.to_owned());
    decoded.rsplit(['/', ':']).next().unwrap_or(&decoded).to_owned()
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Select the next shelf with games in the given direction, skipping empty
/// GB/GBC/GBA systems. Returns the current shelf if no alternative exists.
pub fn next_populated(current: usize, direction: i32, count: &[usize]) -> usize {
    let n = count.len();
    if n == 0 || current >= n { return current; }
    for step in 1..=n {
        let i = (current as i32 + direction * step as i32).rem_euclid(n as i32) as usize;
        if count[i] != 0 { return i; }
    }
    current
}

/// A WonderSwan Color game (.wsc, zipped or not) comes in the Color's clear
/// cart; the WonderSwan shelf's own mould is the black one.
fn colour_swan(shell: ShellChoice, entry: &RomEntry) -> ShellChoice {
    let colour = entry.filename.to_ascii_lowercase().ends_with(".wsc")
        || entry.rom_ext.eq_ignore_ascii_case("wsc");
    if !colour || shell.outline != slot_store::Outline::WonderSwan { return shell; }
    ShellChoice { outline: slot_store::Outline::WonderSwanColor, colour: [145, 148, 148],
        finish: slot_store::ShellFinish::Clear }
}

/// A cart's automatic shell, as the shelf gives it when Cart Studio names none.
fn auto_shell(entry: &RomEntry, platform: Platform) -> Option<ShellChoice> {
    match platform {
        Platform::Gba => None,
        // The region's mould, a publisher's, and the game's colour.
        Platform::Nes | Platform::Snes | Platform::Md | Platform::Sms | Platform::Gg
        | Platform::Ngp | Platform::Ws | Platform::Lynx | Platform::Pokemini | Platform::Pico8
        | Platform::NeoGeo | Platform::Pce | Platform::Android => slot_ui::home_shell(
            platform, entry.title.trim(), &entry.home_region, &entry.home_maker)
            .map(|shell| colour_swan(shell, entry)),
        Platform::Gb | Platform::Gbc => {
            // Cart Studio and the shelf must resolve the same automatic
            // per-game shell, even for SAF content URIs and zipped ROMs.
            // Explicit saved Studio overrides still take precedence below.
            let detected = entry.gb_cgb_flag
                .and_then(|flag| u8::try_from(flag).ok())
                .map(|cgb| {
                    let header = Header {
                        title: entry.gb_title.clone(),
                        code: entry.gb_code.clone(),
                        japan: entry.gb_japan,
                        cgb,
                    };
                    let material = slot_ui::gb_shell_from_header(&header);
                    ShellChoice {
                        outline: if header.class() == Class::ColourOnly {
                            Outline::Rounded
                        } else {
                            Outline::Notched
                        },
                        colour: material.colour,
                        finish: material.finish.stored(),
                    }
                });
            Some(detected.unwrap_or_else(|| {
                // Legacy indexes continue to render until a background
                // scan supplies GB header identity, with no ROM writes.
                let color_only = entry.color_only;
                ShellChoice {
                    outline: if color_only { Outline::Rounded } else { Outline::Notched },
                    colour: match (platform, color_only) {
                        (_, true) => [0x7c, 0x7a, 0x8a],
                        (Platform::Gbc, false) => [0x33, 0x30, 0x31],
                        _ => [0x9a, 0x97, 0x8f],
                    },
                    finish: if color_only { ShellFinish::Clear } else { ShellFinish::Solid },
                }
            }))
        }
    }
}

/// The automatic shell of a cart known only by its name (a RomM game, not
/// downloaded yet): the home systems' region mould and colour; the Game
/// Boys' from their header once slot. read it from the server, their plain
/// grey or dark plastic until then.
pub fn remote_shell(platform: Platform, title: &str, gb: Option<RemoteGbHeader>) -> Option<ShellChoice> {
    let gb = gb.unwrap_or_default();
    let entry = RomEntry {
        title: title.to_owned(), platform: String::new(), uri: String::new(), code: String::new(),
        color_only: gb.cgb_flag == Some(0xc0), shell_override: None, gb_title: gb.title,
        gb_code: gb.code, gb_japan: gb.japan, gb_cgb_flag: gb.cgb_flag,
        home_region: String::new(), home_battery: false, home_maker: String::new(), rom_ext: String::new(), display_title: String::new(), twin_uri: String::new(), neo_set: String::new(), filename: String::new(),
        variant_of: String::new(), variants: Vec::new(), language: String::new(),
    };
    auto_shell(&entry, platform)
}

/// A Game Boy cart's header fields, as RomLibrary reads them (0x134 title,
/// 0x13F code, 0x14A destination, 0x143 CGB flag).
#[derive(Clone, Debug, Default)]
pub struct RemoteGbHeader {
    pub title: String,
    pub code: String,
    pub japan: bool,
    pub cgb_flag: Option<i32>,
}

/// The shell a cart wears with a Cart Studio choice over its automatic one.
pub fn chosen_shell(platform: Platform, auto: Option<ShellChoice>, chosen: Option<ShellChoice>) -> Option<ShellChoice> {
    chosen
        .map(|mut chosen| {
            // A Studio colour on a home cart keeps the automatic mould
            // unless it names one of that system's own.
            if let Some(auto) = auto.filter(|_| {
                !platform.handheld()
                    && chosen.outline.platform() != Some(platform)
            }) {
                chosen.outline = auto.outline;
            }
            chosen
        })
        .or(auto)
}

/// The automatic shell of the cart at `uri` in the current library.
pub fn auto_shell_of(uri: &str) -> Option<ShellChoice> {
    let state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    let entry = state.entries.as_ref()?.iter().find(|e| e.uri == uri)?;
    auto_shell(entry, Platform::parse(&entry.platform)?)
}

/// Shells Cart Studio saved since slot. started, by URI: a library the
/// scanner prepared before the save (published later) keeps them.
static SAVED_SHELLS: std::sync::Mutex<Option<std::collections::HashMap<String, Option<String>>>> =
    std::sync::Mutex::new(None);

/// Over a library coming from Android: the shells saved since it was
/// prepared (bug: a Cart Studio colour went back to the old one).
pub fn keep_saved_shells(entries: &mut [RomEntry]) {
    let saved = SAVED_SHELLS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(saved) = saved.as_ref() else { return };
    for entry in entries.iter_mut() {
        if let Some(shell) = saved.get(&entry.uri) { entry.shell_override = shell.clone(); }
    }
}

/// Cart Studio saved a shell: the library keeps it for the next rebuild.
pub fn remember_shell(uri: &str, chosen: Option<ShellChoice>) {
    SAVED_SHELLS.lock().unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(Default::default)
        .insert(uri.to_owned(), chosen.map(|c| c.to_value()));
    let mut state = LIBRARY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = state.entries.as_mut().and_then(|e| std::sync::Arc::make_mut(e).iter_mut().find(|e| e.uri == uri)) {
        entry.shell_override = chosen.map(|c| c.to_value());
    }
}

/// The profile on disk is authoritative, including after a slot-folder pull.
pub fn load_shell_profiles(root: &std::path::Path, entries: &[RomEntry]) -> Vec<RomEntry> {
    let dir = root.join("Studio");
    let keys = game_keys(entries);
    let present: std::collections::HashSet<_> = std::fs::read_dir(&dir)
        .map(|files| files.flatten().map(|f| f.file_name()).collect()).unwrap_or_default();
    let mut result = entries.to_vec();
    for entry in &mut result {
        let name = keys.get(&entry.uri).map(String::as_str).unwrap_or(&entry.uri);
        let portable = format!("{}.shell", crate::core_selection::key_of_name(name));
        let legacy = format!("{}.shell", crate::core_selection::legacy_key(&entry.uri));
        if !present.contains(std::ffi::OsStr::new(&portable)) &&
            present.contains(std::ffi::OsStr::new(&legacy)) {
            crate::core_selection::carry(&dir.join(&legacy), &dir.join(&portable));
        }
        entry.shell_override = if present.contains(std::ffi::OsStr::new(&portable)) ||
            present.contains(std::ffi::OsStr::new(&legacy)) {
            std::fs::read_to_string(dir.join(portable)).ok()
                .filter(|s| s.len() <= 100 && ShellChoice::parse(s.trim()).is_some())
                .map(|s| s.trim().to_owned())
        } else { None };
    }
    result
}

/// An Android game's address: `android-app:` and its package.
pub const ANDROID_APP: &str = "android-app:";

/// The package of an Android game's address, None for a ROM.
pub fn android_package(uri: &str) -> Option<&str> {
    uri.strip_prefix(ANDROID_APP).filter(|p| !p.is_empty() && !p.contains('/'))
}

pub fn carts_by_platform(entries: &[RomEntry]) -> [Vec<Cart>; Platform::ALL.len()] {
    let mut groups: [Vec<Cart>; Platform::ALL.len()] = std::array::from_fn(|_| Vec::new());
    for entry in entries.iter().take(MAX_ROMS) {
        // A language variant hidden behind its group's primary cart stays in
        // the library (saves, favourites, collections) but takes no cart.
        if !entry.variant_of.is_empty() { continue; }
        let Some(platform) = Platform::parse(&entry.platform) else { continue };
        // A ROM is a document; an Android game is its app, and only that.
        let addressed = if platform.external() { android_package(&entry.uri).is_some() }
            else { entry.uri.starts_with("content://") };
        if entry.title.trim().is_empty() || !addressed {
            continue;
        }
        let group = platform as usize;
        let shell = chosen_shell(platform, auto_shell(entry, platform),
            entry.shell_override.as_deref().and_then(ShellChoice::parse));
        let title = if entry.display_title.trim().is_empty() { entry.title.trim() }
            else { entry.display_title.trim() };
        groups[group].push(Cart {
            platform,
            stem: entry.title.trim().to_owned(),
            title: title.to_owned(),
            code: entry.code.clone(),
            // Kept as opaque URI for the planned Android ContentResolver bridge.
            // Never pass this through std::fs::File or libc open().
            rom: PathBuf::from(&entry.uri),
            label: None,
            shell,
            battery: entry.home_battery,
        });
    }
    for shelf in &mut groups {
        // Unicode casefold keys are allocated once per cart instead of on
        // every comparator call (thousands of extra allocations at startup).
        shelf.sort_by_cached_key(|cart| sort_key(cart.navigation_title()));
    }
    groups
}

/// The ROM folder's games with the Android games: any Android entry the
/// first list holds is replaced by `android`.
pub fn with_android(mut entries: Vec<RomEntry>, android: &[RomEntry]) -> Vec<RomEntry> {
    entries.retain(|entry| Platform::parse(&entry.platform) != Some(Platform::Android));
    entries.extend(android.iter().cloned());
    entries
}

/// The Android games, from MainAndroidGames: only Android entries with a
/// package. The shelves take them at the next safe frame, with the ROM
/// folder's games (none shown until a ROM folder is: its onboarding first).
pub fn set_android_games(mut android: Vec<RomEntry>) -> usize {
    android.retain(|entry| Platform::parse(&entry.platform) == Some(Platform::Android)
        && android_package(&entry.uri).is_some() && !entry.title.trim().is_empty());
    android.truncate(MAX_ROMS / 10);
    keep_saved_shells(&mut android);
    let mut state = LIBRARY.lock().unwrap_or_else(|err| err.into_inner());
    if state.android.len() == android.len() && state.android.iter().zip(&android).all(|(a, b)|
        a.uri == b.uri && a.title == b.title && a.shell_override == b.shell_override) {
        return android.len();
    }
    state.android = android;
    if let Some(raw) = state.raw.clone() {
        let merged = with_android((*raw).clone(), &state.android);
        let root = configured_root();
        let grouped = group_language_variants_with(&merged, root.as_deref(), language_variants_enabled());
        state.keys = game_keys(&grouped);
        state.raw = Some(std::sync::Arc::new(merged));
        state.entries = Some(std::sync::Arc::new(grouped));
        state.version = state.version.wrapping_add(1);
    }
    state.android.len()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetAndroidGames(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    json: jni::objects::JString<'_>,
) -> jni::sys::jint {
    let Ok(input) = env.get_string(&json) else { return -1 };
    let Ok(entries) = serde_json::from_str::<Vec<RomEntry>>(&input.to_string_lossy()) else { return -1 };
    set_android_games(entries) as i32
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetLibrary(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    json: jni::objects::JString<'_>,
) -> jni::sys::jint {
    let started = std::time::Instant::now();
    let Ok(input) = env.get_string(&json) else { return -1 };
    let Ok(entries) = serde_json::from_str::<Vec<RomEntry>>(&input.to_string_lossy()) else { return -1 };
    if entries.len() > MAX_ROMS { return -1; }
    let root = configured_root();
    // The setting may be on from the last session: the engine isn't up yet.
    if let Some(root) = root.as_deref() {
        set_language_variants_flag(crate::settings::group_language_variants_saved(root));
    }
    let android = LIBRARY.lock().unwrap_or_else(|err| err.into_inner()).android.clone();
    let mut entries = with_android(entries, &android);
    entries.truncate(MAX_ROMS);
    keep_saved_shells(&mut entries);
    pair_neo_geo_twins(&mut entries);
    let grouped = group_language_variants_with(&entries, root.as_deref(), language_variants_enabled());
    let count = grouped.iter().filter(|entry| entry.variant_of.is_empty()).count() as i32;
    let keys = game_keys(&grouped);
    let mut state = LIBRARY.lock().unwrap_or_else(|err| err.into_inner());
    state.keys = keys;
    state.raw = Some(std::sync::Arc::new(entries));
    state.entries = Some(std::sync::Arc::new(grouped));
    state.version = state.version.wrapping_add(1);
    crate::game::log_launch_timing(&format!(
        "ROM shelf JSON import: {count} carts in {}ms", started.elapsed().as_millis()));
    count
}

/// Something the shelves read besides the ROMs changed (PICO-8 just
/// staged from the BIOS folder: Splore's cart, 3.2.0): the same library,
/// read again at the next safe frame, its carts kept in place.
pub fn touch_library() -> bool {
    let mut state = LIBRARY.lock().unwrap_or_else(|err| err.into_inner());
    if state.entries.is_none() { return false; }
    state.version = state.version.wrapping_add(1);
    true
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTouchLibrary(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
) -> jni::sys::jboolean {
    jni::sys::jboolean::from(touch_library())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(platform: &str, filename: &str, uri: &str) -> RomEntry {
        RomEntry {
            platform: platform.into(), title: filename.into(), uri: uri.into(),
            code: String::new(), color_only: false, shell_override: None,
            gb_title: String::new(), gb_code: String::new(), gb_japan: false, gb_cgb_flag: None,
            home_region: String::new(), home_battery: false,
            home_maker: String::new(), rom_ext: String::new(), display_title: String::new(), twin_uri: String::new(), neo_set: String::new(), filename: filename.into(),
            variant_of: String::new(), variants: Vec::new(), language: String::new(),
        }
    }

    #[test]
    fn an_android_game_is_its_app_and_joins_the_rom_folders_games() {
        assert_eq!(android_package("android-app:com.example.game"), Some("com.example.game"));
        assert_eq!(android_package("android-app:"), None);
        assert_eq!(android_package("content://t/document/x.gba"), None);
        let roms = vec![named("GBA", "a.gba", "content://t/document/a.gba"),
            named("ANDROID", "old.app", "android-app:old.app")];
        let android = vec![named("ANDROID", "com.example.game", "android-app:com.example.game")];
        let merged = with_android(roms, &android);
        let uris: Vec<&str> = merged.iter().map(|e| e.uri.as_str()).collect();
        assert_eq!(uris, ["content://t/document/a.gba", "android-app:com.example.game"]);
        // Its portable name is its package, the same on every handheld.
        assert_eq!(game_keys(&merged)["android-app:com.example.game"], "android/com.example.game");
        // Only an Android shelf takes an app; no ROM shelf does.
        let carts = carts_by_platform(&[named("ANDROID", "a", "android-app:a"),
            named("ANDROID", "b", "content://t/document/b.gba"), named("GBA", "c", "android-app:c")]);
        assert_eq!(carts[Platform::Android as usize].len(), 1);
        assert!(carts[Platform::Gba as usize].is_empty());
    }

    #[test]
    fn a_neo_geo_game_as_zip_and_neo_is_one_cart_its_zips() {
        let mut entries = vec![
            named("NEOGEO", "mslug.neo", "content://t/document/neogeo%2Fmslug.neo"),
            named("NEOGEO", "mslug.zip", "content://t/document/fbneo%2Fmslug.zip"),
            named("NEOGEO", "kof98.neo", "content://t/document/neogeo%2Fkof98.neo"),
            named("NEOGEO", "garou.zip", "content://t/document/arcade%2Fgarou.zip"),
            named("GBA", "mslug.neo", "content://t/document/gba%2Fmslug.neo"),
        ];
        entries[1].display_title = "Metal Slug - Super Vehicle-001".into();
        pair_neo_geo_twins(&mut entries);
        let uris: Vec<&str> = entries.iter().map(|e| e.uri.as_str()).collect();
        assert_eq!(uris, ["content://t/document/fbneo%2Fmslug.zip", "content://t/document/neogeo%2Fkof98.neo",
            "content://t/document/arcade%2Fgarou.zip", "content://t/document/gba%2Fmslug.neo"]);
        assert_eq!(entries[0].twin_uri, "content://t/document/neogeo%2Fmslug.neo");
        assert!(entries[1..].iter().all(|e| e.twin_uri.is_empty()));
        // Its shelf name is the set's real title; the file keeps its own.
        let carts = carts_by_platform(&entries);
        let neo_geo = &carts[Platform::NeoGeo as usize];
        let mslug = neo_geo.iter().find(|c| c.stem == "mslug.zip").unwrap();
        assert_eq!(slot_ui::label_text(mslug), "Metal Slug Super Vehicle-001");
    }

    #[test]
    fn a_neo_named_after_its_title_pairs_by_its_set() {
        // Siham's .neo files: "Spin Master (spinmast).neo" beside spinmast.zip.
        let mut entries = vec![
            named("NEOGEO", "spinmast.zip", "content://t/document/arcade%2Fspinmast.zip"),
            named("NEOGEO", "Spin Master (spinmast).neo", "content://t/document/neogeo%2Fspin.neo"),
            named("NEOGEO", "Stakes Winner 2 (stakwin2).neo", "content://t/document/neogeo%2Fstak.neo"),
        ];
        entries[0].neo_set = "spinmast".into();
        entries[1].neo_set = "spinmast".into();
        entries[2].neo_set = "stakwin2".into();
        pair_neo_geo_twins(&mut entries);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].twin_uri, "content://t/document/neogeo%2Fspin.neo");
        assert!(entries[1].twin_uri.is_empty());
    }

    #[test]
    fn a_zipped_wonderswan_color_game_takes_the_clear_cart() {
        let black = ShellChoice { outline: slot_store::Outline::WonderSwan, colour: [30, 30, 30],
            finish: slot_store::ShellFinish::Solid };
        let mut zipped = named("WS", "Final Fantasy (Japan).zip", "content://x");
        assert_eq!(colour_swan(black, &zipped).outline, slot_store::Outline::WonderSwan);
        zipped.rom_ext = "wsc".into();
        assert_eq!(colour_swan(black, &zipped).outline, slot_store::Outline::WonderSwanColor);
        let plain = named("WS", "Final Fantasy (Japan).wsc", "content://y");
        assert_eq!(colour_swan(black, &plain).finish, slot_store::ShellFinish::Clear);
    }

    #[test]
    fn shell_profiles_are_loaded_from_the_incoming_keys_and_not_stale_json() {
        let root = std::env::temp_dir().join(format!("slot-shell-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Studio")).unwrap();
        let mut entry = named("GBA", "Emerald.gba", "content://card/Emerald.gba");
        entry.shell_override = Some("auto ff0000 solid".into());
        let name = game_keys(&[entry.clone()])[&entry.uri].clone();
        let file = root.join("Studio").join(format!("{}.shell", crate::core_selection::key_of_name(&name)));
        std::fs::write(&file, "auto 123abc clear").unwrap();
        assert_eq!(load_shell_profiles(&root, &[entry.clone()])[0].shell_override.as_deref(),
            Some("auto 123abc clear"));
        std::fs::remove_file(&file).unwrap();
        assert!(load_shell_profiles(&root, &[entry])[0].shell_override.is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_game_keeps_its_name_on_another_handheld() {
        // The same game on a KPA's card and on a Retroid's internal storage.
        let kpa = "content://com.android.externalstorage.documents/tree/1234-ABCD%3ARoms/document/1234-ABCD%3ARoms%2FGBA%2FPokemon%20Emerald%20(USA).gba";
        let rp = "content://com.android.externalstorage.documents/tree/primary%3AGames/document/primary%3AGames%2FGame%20Boy%20Advance%2FPokemon%20Emerald%20(USA).gba";
        let a = game_keys(&[named("GBA", "Pokemon Emerald (USA).gba", kpa)]);
        let b = game_keys(&[named("GBA", "Pokemon Emerald (USA).gba", rp)]);
        assert_eq!(a[kpa], "gba/pokemon emerald (usa).gba");
        assert_eq!(a[kpa], b[rp]);
    }

    #[test]
    fn two_games_with_one_name_keep_their_folders() {
        let one = "content://com.android.externalstorage.documents/tree/primary%3ARoms/document/primary%3ARoms%2FGBA%2FTetris.gba";
        let two = "content://com.android.externalstorage.documents/tree/primary%3ARoms/document/primary%3ARoms%2FGBA%2FHacks%2FTetris.gba";
        let keys = game_keys(&[named("GBA", "Tetris.gba", one), named("GBA", "Tetris.gba", two)]);
        assert_eq!(keys[one], "gba/gba/tetris.gba");
        assert_eq!(keys[two], "gba/gba/hacks/tetris.gba");
        // Another system's Tetris is a different game already.
        let gb = game_keys(&[named("GBA", "Tetris.gba", one), named("GB", "Tetris.gb", "content://x/Tetris.gb")]);
        assert_eq!(gb[one], "gba/tetris.gba");
    }

    #[test]
    fn an_old_library_without_file_names_reads_them_from_the_address() {
        let uri = "content://com.android.externalstorage.documents/tree/primary%3ARoms/document/primary%3ARoms%2FSNES%2FChrono%20Trigger.sfc";
        let mut entry = named("SNES", "", uri);
        entry.title = "Chrono Trigger".into();
        assert_eq!(game_keys(&[entry])[uri], "snes/chrono trigger.sfc");
    }
    #[test]
    fn shelf_navigation_skips_empty_platforms() {
        assert_eq!(next_populated(0, 1, &[]), 0);
        assert_eq!(next_populated(0, 1, &[2, 0, 0]), 0);
        assert_eq!(next_populated(0, -1, &[2, 0, 0]), 0);
        assert_eq!(next_populated(0, 1, &[2, 0, 3]), 2);
        assert_eq!(next_populated(0, -1, &[2, 0, 3]), 2);
        assert_eq!(next_populated(2, 1, &[2, 0, 3]), 0);
        assert_eq!(next_populated(0, 1, &[0, 0, 0]), 0);
    }

    #[test]
    fn a_shell_saved_in_cart_studio_outlives_an_older_library() {
        SAVED_SHELLS.lock().unwrap().get_or_insert_with(Default::default)
            .insert("content://roms/studio-test".into(), Some("chosen".into()));
        let entry = |uri: &str| RomEntry {
            platform: "GBA".into(), title: "Game".into(), uri: uri.into(),
            code: String::new(), color_only: false, shell_override: Some("old".into()),
            gb_title: String::new(), gb_code: String::new(),
            gb_japan: false, gb_cgb_flag: None,
            home_region: String::new(), home_battery: false, home_maker: String::new(), rom_ext: String::new(), display_title: String::new(), twin_uri: String::new(), neo_set: String::new(), filename: String::new(),
            variant_of: String::new(), variants: Vec::new(), language: String::new(),        };
        let mut entries = vec![entry("content://roms/studio-test"), entry("content://roms/other")];
        keep_saved_shells(&mut entries);
        assert_eq!(entries[0].shell_override.as_deref(), Some("chosen"));
        assert_eq!(entries[1].shell_override.as_deref(), Some("old"));
    }

    #[test]
    fn sorts_and_rejects_non_saf_entries() {
        let example = |platform: &str, title: &str, uri: &str| RomEntry {
            platform: platform.into(), title: title.into(), uri: uri.into(),
            code: String::new(), color_only: false, shell_override: None,
            gb_title: String::new(), gb_code: String::new(),
            gb_japan: false, gb_cgb_flag: None,
            home_region: String::new(), home_battery: false, home_maker: String::new(), rom_ext: String::new(), display_title: String::new(), twin_uri: String::new(), neo_set: String::new(), filename: String::new(),
            variant_of: String::new(), variants: Vec::new(), language: String::new(),        };
        let grouped = carts_by_platform(&[
            example("GBA", "Zelda", "content://roms/z"),
            example("GBA", "Advance Wars", "content://roms/a"),
            example("GBA", "Not a ROM", "/storage/emulated/0/ROMs/foo.gba"),
            example("GBC", "Color Game", "content://roms/c"),
            example("SNES", "Ignored", "content://roms/s"),
        ]);
        assert_eq!(grouped[0].len(), 2);
        assert_eq!(grouped[0][0].stem, "Advance Wars");
        assert_eq!(grouped[1].len(), 0);
        assert_eq!(grouped[2].len(), 1);
    }
    #[test]
    fn all_six_platforms_are_available_to_recents_and_favorites() {
        let entry = |platform: &str, slug: &str| RomEntry {
            platform: platform.into(), title: slug.into(),
            uri: format!("content://roms/{slug}"), code: String::new(),
            color_only: false, shell_override: None,
            gb_title: String::new(), gb_code: String::new(),
            gb_japan: false, gb_cgb_flag: None,
            home_region: String::new(), home_battery: false, home_maker: String::new(), rom_ext: String::new(), display_title: String::new(), twin_uri: String::new(), neo_set: String::new(), filename: String::new(),
            variant_of: String::new(), variants: Vec::new(), language: String::new(),        };
        let grouped = carts_by_platform(&[
            entry("GBA", "gba"), entry("GB", "gb"), entry("GBC", "gbc"),
            entry("NES", "nes"), entry("SNES", "snes"), entry("MD", "md"),
        ]);
        assert_eq!(grouped.len(), slot_store::Platform::ALL.len());
        assert!(grouped[..6].iter().all(|shelf| shelf.len() == 1));
        let sources: Vec<&[Cart]> = grouped.iter().map(|shelf| shelf.as_slice()).collect();
        let recent = crate::recents::carts(&[
            "content://roms/nes".into(), "content://roms/snes".into(),
            "content://roms/md".into(),
        ], &sources);
        assert_eq!(recent.iter().map(|c| c.stem.as_str()).collect::<Vec<_>>(),
            ["nes", "snes", "md"]);
        let favorites = crate::favorites::carts(&[
            "content://roms/nes".into(), "content://roms/snes".into(),
            "content://roms/md".into(),
        ], &sources);
        assert_eq!(favorites.len(), 3);
        assert!(favorites.iter().any(|c| c.platform == Platform::Nes));
        assert!(favorites.iter().any(|c| c.platform == Platform::Snes));
        assert!(favorites.iter().any(|c| c.platform == Platform::Md));
        assert!(grouped[..6].iter().all(|shelf| shelf.len() == 1),
            "special-rack materialization must not overwrite a system shelf");
    }

    #[test]
    fn gb_carts_use_studio_header_colours_and_preserve_overrides() {
        let entry = |platform: &str, name: &str, title: &str, code: &str, flag: i32| {
            RomEntry {
                platform: platform.into(), title: name.into(),
                uri: format!("content://roms/{name}"), code: String::new(),
                color_only: flag == 0xc0, shell_override: None,
                gb_title: title.into(), gb_code: code.into(),
                gb_japan: false, gb_cgb_flag: Some(flag),
                home_region: String::new(), home_battery: false, home_maker: String::new(), rom_ext: String::new(), display_title: String::new(), twin_uri: String::new(), neo_set: String::new(), filename: String::new(),
            variant_of: String::new(), variants: Vec::new(), language: String::new(),            }
        };
        let mut manual = entry("GB", "Manual", "POKEMON RED", "", 0);
        manual.shell_override = Some("rounded 123abc clear".into());
        let grouped = carts_by_platform(&[
            entry("GB", "Blue", "POKEMON BLU", "", 0),
            entry("GB", "Red", "POKEMON RED", "", 0),
            entry("GBC", "Crystal", "", "BYT", 0xc0),
            manual,
        ]);
        let pick = |group: usize, title: &str| grouped[group].iter()
            .find(|cart| cart.title == title).unwrap().shell.unwrap();
        assert_eq!(pick(1, "Blue").colour, [0x2b, 0x3a, 0x88]);
        assert_eq!(pick(1, "Red").colour, [0xc0, 0x28, 0x2c]);
        assert_eq!(pick(2, "Crystal").finish, ShellFinish::Glitter);
        assert_eq!(pick(2, "Crystal").outline, Outline::Rounded);
        assert_eq!(pick(1, "Manual").colour, [0x12, 0x3a, 0xbc]);
        assert_eq!(pick(1, "Manual").finish, ShellFinish::Clear);
        assert_eq!(pick(1, "Manual").outline, Outline::Rounded);
    }

    #[test]
    fn language_variants_group_into_one_cart_with_a_deterministic_primary() {
        assert_eq!(
            parse_stem_tags("Chrono Trigger (USA) (En,Fr,De) (Rev 1)"),
            ("chrono trigger".to_owned(), vec!["EN".to_owned(), "FR".to_owned(), "DE".to_owned()],
                0, vec!["1".to_owned(), "de".to_owned(), "en".to_owned(), "fr".to_owned(),
                    "rev".to_owned(), "usa".to_owned()])
        );
        let entries = vec![
            named("SNES", "Chrono Trigger (Spain).sfc", "content://roms/ct-es.sfc"),
            named("SNES", "Chrono Trigger (USA).sfc", "content://roms/ct-us.sfc"),
        ];
        // Off: nothing is grouped.
        let off = group_language_variants_with(&entries, None, false);
        assert!(off.iter().all(|e| e.variant_of.is_empty() && e.variants.is_empty()));
        let grouped = group_language_variants_with(&entries, None, true);
        let us = grouped.iter().find(|e| e.uri.ends_with("ct-us.sfc")).unwrap();
        let es = grouped.iter().find(|e| e.uri.ends_with("ct-es.sfc")).unwrap();
        // The untagged USA cart at the head; the Spanish file hidden behind it.
        assert!(us.variant_of.is_empty());
        assert_eq!(us.language, "ORIG");
        assert_eq!(us.variants, ["content://roms/ct-us.sfc", "content://roms/ct-es.sfc"]);
        assert_eq!(es.variant_of, "content://roms/ct-us.sfc");
        assert!(es.variants.is_empty());
        assert_eq!(es.language, "ES");
        // Only one cart on the shelf, the primary.
        let carts = carts_by_platform(&grouped);
        let snes = &carts[Platform::Snes as usize];
        assert_eq!(snes.len(), 1);
        assert_eq!(snes[0].rom.to_string_lossy(), "content://roms/ct-us.sfc");
    }

    #[test]
    fn region_only_differences_and_equal_languages_never_group() {
        let regions = vec![
            named("SNES", "Final Fantasy II (USA).sfc", "content://roms/ff2-us.sfc"),
            named("SNES", "Final Fantasy II (Japan).sfc", "content://roms/ff2-jp.sfc"),
        ];
        assert!(group_language_variants_with(&regions, None, true)
            .iter().all(|e| e.variants.is_empty() && e.variant_of.is_empty()));
        let same_language = vec![
            named("SNES", "Secret of Mana (USA) (En).sfc", "content://roms/som-us.sfc"),
            named("SNES", "Secret of Mana (Europe) (En).sfc", "content://roms/som-eu.sfc"),
        ];
        assert!(group_language_variants_with(&same_language, None, true)
            .iter().all(|e| e.variants.is_empty() && e.variant_of.is_empty()));
        let languages = vec![
            named("SNES", "Secret of Mana (USA) (Es).sfc", "content://roms/som-es.sfc"),
            named("SNES", "Secret of Mana (USA) (En).sfc", "content://roms/som-en.sfc"),
        ];
        let grouped = group_language_variants_with(&languages, None, true);
        let en = grouped.iter().find(|e| e.uri.ends_with("som-en.sfc")).unwrap();
        let es = grouped.iter().find(|e| e.uri.ends_with("som-es.sfc")).unwrap();
        // English wins over Spanish on the same region.
        assert!(en.variant_of.is_empty());
        assert_eq!(en.language, "EN");
        assert_eq!(en.variants, ["content://roms/som-en.sfc", "content://roms/som-es.sfc"]);
        assert_eq!(es.variant_of, "content://roms/som-en.sfc");
        assert_eq!(es.language, "ES");
    }

    #[test]
    fn a_spanish_translation_tag_groups_with_its_english_cart() {
        // Translation sets name their language "(ESP)" (issue #168).
        let entries = vec![
            named("NES", "Bomberman (U).nes", "content://roms/bomberman-us.nes"),
            named("NES", "Bomberman (ESP).nes", "content://roms/bomberman-es.nes"),
        ];
        let grouped = group_language_variants_with(&entries, None, true);
        let us = grouped.iter().find(|e| e.uri.ends_with("bomberman-us.nes")).unwrap();
        let es = grouped.iter().find(|e| e.uri.ends_with("bomberman-es.nes")).unwrap();
        assert!(us.variant_of.is_empty());
        assert_eq!(us.language, "ORIG");
        assert_eq!(us.variants, ["content://roms/bomberman-us.nes",
            "content://roms/bomberman-es.nes"]);
        assert_eq!(es.variant_of, "content://roms/bomberman-us.nes");
        assert_eq!(es.language, "ES");
    }

    #[test]
    fn unknown_brackets_stay_in_the_title_and_other_systems_or_extensions_do_not_mix() {
        let mut entries = vec![
            named("SNES", "Game (Special Edition) (USA) (Es).sfc", "content://roms/se-es.sfc"),
            named("SNES", "Game (Special Edition) (USA) (En).sfc", "content://roms/se-en.sfc"),
            named("SNES", "Game (USA) (En).sfc", "content://roms/plain-en.sfc"),
            named("GBA", "Game (Special Edition) (USA) (En).gba", "content://roms/se-en.gba"),
            named("SNES", "Game (Special Edition) (USA) (En).zip", "content://roms/se-zip"),
        ];
        // A ZIP whose inner cartridge is a SNES ROM groups by that extension.
        entries[4].rom_ext = "sfc".into();
        let grouped = group_language_variants_with(&entries, None, true);
        let se_es = grouped.iter().find(|e| e.uri.ends_with("se-es.sfc")).unwrap();
        let se_en = grouped.iter().find(|e| e.uri.ends_with("se-en.sfc")).unwrap();
        let se_zip = grouped.iter().find(|e| e.uri.ends_with("se-zip")).unwrap();
        let plain = grouped.iter().find(|e| e.uri.ends_with("plain-en.sfc")).unwrap();
        // "(Special Edition)" is part of the title: the plain game is another cart.
        assert!(plain.variants.is_empty() && plain.variant_of.is_empty());
        assert!(se_en.variant_of.is_empty());
        assert_eq!(se_en.variants.len(), 3);
        assert_eq!(se_es.variant_of, se_en.uri);
        assert_eq!(se_zip.variant_of, se_en.uri);
        let gba = grouped.iter().find(|e| e.uri.ends_with("se-en.gba")).unwrap();
        assert!(gba.variant_of.is_empty() && gba.variants.is_empty());
    }

    #[test]
    fn an_ungrouped_cart_stays_apart_after_a_rescan() {
        let root = std::env::temp_dir().join(format!("slot-lang-ungroup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let entries = vec![
            named("GBA", "Pokemon Emerald (USA) (En).gba", "content://roms/pe-en.gba"),
            named("GBA", "Pokemon Emerald (Spain).gba", "content://roms/pe-es.gba"),
        ];
        let grouped = group_language_variants_with(&entries, Some(&root), true);
        let primary = grouped.iter().find(|e| e.variants.len() == 2).unwrap();
        assert_eq!(primary.uri, "content://roms/pe-en.gba");
        let key = game_keys(&entries).get(&primary.uri).unwrap().clone();
        slot_store::ini::write_entry(&root, LANGUAGE_VARIANTS_FILE,
            &format!("off:{}", crate::core_selection::key_of_name(&key)), Some("1")).unwrap();
        let again = group_language_variants_with(&entries, Some(&root), true);
        assert!(again.iter().all(|e| e.variant_of.is_empty() && e.variants.is_empty()));
        let _ = std::fs::remove_dir_all(&root);
    }

}
