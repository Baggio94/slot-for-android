//! The Nintendo DS (Core::MelonDsDs, scripts/build-melondsds-android.sh):
//! the options melonDS DS starts with. The screen layout is the player's
//! (settings::NDS_LAYOUTS, through CoreExtras).

/// melonDS DS's options for a handheld with a touch screen and no GL
/// context for cores (the core is built without OpenGL, so it renders in
/// software): its ARM64 JIT, the game booted directly, the touch screen
/// read from the pointer, no Wi-Fi. Native BIOS and firmware are used
/// when they are in the BIOS folder; without them melonDS falls back to
/// its own (which boots decrypted dumps only).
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
    ]
}
