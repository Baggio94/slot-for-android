//! What belongs to this handheld only (never copied by the slot. folder).
use super::*;

/// The settings that belong to one handheld: its screen (overlays), its
/// chip (Frame Pacing, Run-Ahead, the N64's Resolution), its buttons and lid (Touchscreen, the RG
/// Rotate's page). Kept apart in a file the slot. folder never copies, so
/// another handheld's never replace them (Siham 2026-11-16, slot. 2.5).
/// Screen Size has its own file, Config/video_mode.ini, kept likewise.
pub(super) const DEVICE_NAME: &str = "slot-konkr-device.json";

const N64_RESOLUTION: &str = "n64_resolution";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct DeviceSettings {
    bezel_gba: Bezel, bezel_gbc: Bezel, bezel_gb: Bezel,
    bezel_nes: Bezel, bezel_snes: Bezel, bezel_md: Bezel,
    #[serde(default="bezel_sms_default")] bezel_sms: Bezel,
    #[serde(default="bezel_gg_default")] bezel_gg: Bezel,
    #[serde(default="bezel_ngp_default")] bezel_ngp: Bezel,
    #[serde(default="bezel_ws_default")] bezel_ws: Bezel,
    #[serde(default="bezel_lynx_default")] bezel_lynx: Bezel,
    #[serde(default="bezel_pokemini_default")] bezel_pokemini: Bezel,
    #[serde(default="bezel_neogeo_default")] bezel_neogeo: Bezel,
    #[serde(default="bezel_pce_default")] bezel_pce: Bezel,
    #[serde(default="bezel_pico8_default")] bezel_pico8: Bezel,
    #[serde(default="bezel_32x_default")] bezel_32x: Bezel,
    #[serde(default="bezel_n64_default")] bezel_n64: Bezel,
    #[serde(default="bezel_arcade_default")] bezel_arcade: Bezel,
    #[serde(default)] own_bezels_room: bool,
    #[serde(default)] bezels_3_2: bool,
    #[serde(default)] bezels_3_2_2: bool,
    #[serde(default)] bezels_3_5: bool,
    #[serde(default)] custom_overlays: std::collections::BTreeMap<String, String>,
    home_bezel_three_two: bool,
    responsive_loop: bool, run_ahead_frames: u8,
    rotate_game_cover: u8, rotate_shelf_cover: u8, rotate_dim: u8, rotate_sleep: u8,
    rotate_animations: bool,
    #[serde(default = "super::rotate_game_info_default")] rotate_game_info: u8,
    touchscreen: bool,
    #[serde(default)] n64_resolution: Option<u8>,
}

impl DeviceSettings {
    pub(super) fn of(s: &Settings) -> Self {
        DeviceSettings {
            bezel_gba: s.bezel_gba, bezel_gbc: s.bezel_gbc, bezel_gb: s.bezel_gb,
            bezel_nes: s.bezel_nes, bezel_snes: s.bezel_snes, bezel_md: s.bezel_md,
            bezel_sms: s.bezel_sms, bezel_gg: s.bezel_gg, bezel_ngp: s.bezel_ngp,
            bezel_ws: s.bezel_ws, bezel_lynx: s.bezel_lynx, bezel_pokemini: s.bezel_pokemini,
            bezel_neogeo: s.bezel_neogeo, bezel_pce: s.bezel_pce, bezel_pico8: s.bezel_pico8,
            bezel_32x: s.bezel_32x, bezel_n64: s.bezel_n64, bezel_arcade: s.bezel_arcade,
            own_bezels_room: s.own_bezels_room, bezels_3_2: s.bezels_3_2, bezels_3_2_2: s.bezels_3_2_2,
            bezels_3_5: s.bezels_3_5,
            custom_overlays: s.custom_overlays.clone(),
            home_bezel_three_two: s.home_bezel_three_two,
            responsive_loop: s.responsive_loop, run_ahead_frames: s.run_ahead_frames,
            rotate_game_cover: s.rotate_game_cover, rotate_shelf_cover: s.rotate_shelf_cover,
            rotate_dim: s.rotate_dim, rotate_sleep: s.rotate_sleep,
            rotate_animations: s.rotate_animations, rotate_game_info: s.rotate_game_info,
            touchscreen: s.touchscreen, n64_resolution: s.n64_resolution,
        }
    }
    pub(super) fn load(dir: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(dir.join(DEVICE_NAME)).ok()?).ok()
    }
    /// Whether this handheld's file has its Resolution, chosen or not. The
    /// 3.5.0 betas kept it in the settings file, 2x written there whether
    /// the player had chosen it or not.
    pub(super) fn keeps_n64_resolution(dir: &Path) -> bool {
        fs::read(dir.join(DEVICE_NAME)).ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .is_some_and(|own| own.get(N64_RESOLUTION).is_some())
    }
    /// The settings file with this handheld's own values in place.
    pub(super) fn merged(dir: &Path, main: Vec<u8>) -> Vec<u8> {
        let Some(own) = fs::read(dir.join(DEVICE_NAME)).ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return main };
        let Ok(mut json) = serde_json::from_slice::<serde_json::Value>(&main) else { return main };
        let (Some(json_map), Some(own_map)) = (json.as_object_mut(), own.as_object()) else { return main };
        // A beta's 2x was nobody's choice: this handheld's default instead.
        if !own_map.contains_key(N64_RESOLUTION)
            && json_map.get(N64_RESOLUTION).and_then(serde_json::Value::as_u64) == Some(u64::from(N64_RESOLUTION_DEFAULT)) {
            json_map.remove(N64_RESOLUTION);
        }
        for (key, value) in own_map { json_map.insert(key.clone(), value.clone()); }
        serde_json::to_vec(&json).unwrap_or(main)
    }
    pub(super) fn save(&self, dir: &Path) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        slot_store::atomic_write(&dir.join(DEVICE_NAME), &data)
    }
}

/// This handheld's Frame Pacing and Run-Ahead (for a game whose own were
/// set on another handheld).
pub fn device_pacing(dir: &Path) -> Option<(bool, u8)> {
    DeviceSettings::load(dir).map(|d| (d.responsive_loop, d.run_ahead_frames))
}

/// What a fresh install's defaults depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device {
    /// The KONKR Pocket Advance's 960x640 panel.
    pub konkr: bool,
    pub retroid_pocket_classic: bool,
    /// The Retroid Pocket Nova.
    pub retroid_pocket_nova: bool,
    /// A 3:2 panel (the KONKR's and others): NES, SNES and Mega Drive start
    /// at Original Ratio there, with no overlay (Siham, 2026-11-04).
    pub three_two: bool,
}

impl Device {
    #[cfg(test)]
    pub const KONKR: Device = Device { konkr: true, retroid_pocket_classic: false,
        retroid_pocket_nova: false, three_two: true };
    #[cfg(test)]
    pub const RPC: Device = Device { konkr: false, retroid_pocket_classic: true,
        retroid_pocket_nova: false, three_two: false };
    #[cfg(test)]
    pub const NOVA: Device = Device { konkr: false, retroid_pocket_classic: false,
        retroid_pocket_nova: true, three_two: false };
    /// Whether Android's model name is the Retroid Pocket Nova's.
    pub fn is_nova(model: &str) -> bool {
        model.to_ascii_lowercase().contains("retroid pocket nova")
    }
    /// Whether Android's model name is the Anbernic RG Rotate's.
    pub fn is_rotate(model: &str) -> bool { model.contains("RG Rotate") }
    /// Whether a panel is 3:2, within 1%.
    pub fn is_three_two(panel: (u32, u32)) -> bool {
        let a = panel.0.max(1) as f32 / panel.1.max(1) as f32;
        (a / 1.5 - 1.0).abs() < 0.01
    }
}
