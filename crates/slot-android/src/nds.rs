//! The Nintendo DS (Core::MelonDsDs, scripts/build-melondsds-android.sh):
//! the options melonDS DS starts with. The screen layout is the player's
//! (settings::NDS_LAYOUTS, through CoreExtras).

use std::path::Path;

/// The DS's own system files, as melonDS DS names them in its system
/// folder (slot.'s private BIOS folder, staged by BiosLibrary.kt).
pub const SYSTEM_FILES: [&str; 3] = ["bios7.bin", "bios9.bin", "firmware.bin"];

/// melonDS DS's options for a handheld with a touch screen and no GL
/// context for cores (the core is built without OpenGL, so it renders in
/// software): its ARM64 JIT, the game booted directly, the touch screen
/// read from the pointer, no Wi-Fi. Native BIOS and firmware are used
/// when they are in the BIOS folder (see firmware_option); without them
/// melonDS falls back to its own, which boots decrypted dumps only.
pub fn options() -> &'static [(&'static str, &'static str)] {
    &[
        ("melonds_console_mode", "ds"),
        ("melonds_boot_mode", "direct"),
        ("melonds_sysfile_mode", "native"),
        ("melonds_threaded_renderer", "enabled"),
        ("melonds_jit_enable", "enabled"),
        ("melonds_touch_mode", "touch"),
        ("melonds_show_cursor", "touching"),
        ("melonds_number_of_screen_layouts", "1"),
        ("melonds_mic_input", "silence"),
        ("melonds_network_mode", "disabled"),
        // The player's firmware keeps the language it was set to on their
        // DS; slot. is in English, as is melonDS's built-in firmware.
        ("melonds_firmware_language", "en"),
    ]
}

/// melonDS DS loads the native BIOS only with a native firmware, and it
/// takes the firmware from its "DS Firmware" option alone: a frontend
/// that doesn't answer it gets the built-in firmware, then FreeBIOS. So
/// name firmware.bin when the BIOS folder has it.
pub fn firmware_option(bios: &Path) -> Option<(&'static str, &'static str)> {
    bios.join("firmware.bin")
        .is_file()
        .then_some(("melonds_firmware_nds_path", "firmware.bin"))
}

/// The system files an encrypted card needs that the BIOS folder lacks.
pub fn missing_system_files(bios: &Path) -> Vec<&'static str> {
    SYSTEM_FILES
        .into_iter()
        .filter(|name| !bios.join(name).is_file())
        .collect()
}

/// What the shelf says when a DS card won't start: an encrypted card is
/// the usual reason when a system file is missing.
pub fn launch_error(bios: &Path) -> String {
    let missing = missing_system_files(bios);
    if missing.is_empty() {
        "DS launch failed. Check the ROM.".into()
    } else {
        // Short enough for the shelf's message line with all three named;
        // "needs" gives it the warning sign (shelf_feedback_glyph).
        format!("BIOS folder needs {}.", missing.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in files {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        dir
    }

    #[test]
    fn the_real_firmware_is_named_only_when_the_bios_folder_has_it() {
        assert_eq!(firmware_option(folder(&[]).path()), None);
        assert_eq!(
            firmware_option(folder(&["bios7.bin", "bios9.bin"]).path()),
            None
        );
        assert_eq!(
            firmware_option(folder(&["firmware.bin"]).path()),
            Some(("melonds_firmware_nds_path", "firmware.bin"))
        );
    }

    #[test]
    fn a_failed_ds_card_names_the_system_files_it_lacks() {
        assert_eq!(
            launch_error(folder(&[]).path()),
            "BIOS folder needs bios7.bin, bios9.bin, firmware.bin."
        );
        assert_eq!(
            launch_error(folder(&["bios7.bin", "bios9.bin"]).path()),
            "BIOS folder needs firmware.bin."
        );
        assert_eq!(
            launch_error(folder(&SYSTEM_FILES).path()),
            "DS launch failed. Check the ROM."
        );
    }
}
