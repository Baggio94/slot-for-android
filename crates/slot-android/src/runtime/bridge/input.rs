//! Controls: keys, controllers, touch, sensors and rumble.
use super::*;

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeKey(
    _env: *mut c_void,
    _activity: *mut c_void,
    key: i32,
    pressed: u8,
) {
    push(Input::Key(key, pressed != 0));
}

/// A controller's sticks, -32767..32767 (left x, y, right x, y), for the
/// N64's analog stick and C buttons (3.6.0) of the player on its port, and
/// for the directions Controls made buttons.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSticks(
    _env: *mut c_void,
    _activity: *mut c_void,
    device: i32,
    left_x: i32,
    left_y: i32,
    right_x: i32,
    right_y: i32,
) {
    /// The directions pushed at the last call.
    static WAYS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    let axes = [left_x, left_y, right_x, right_y];
    let before = WAYS.load(Ordering::Relaxed);
    let now = crate::controls::stick_ways(axes, before);
    let sticks = Input::Sticks { device, axes };
    // One more direction, or one less, may be a button: a menu at rest
    // answers it at once. A stick on its way is no key.
    if now != before {
        WAYS.store(now, Ordering::Relaxed);
        push(sticks);
    } else {
        INPUT.lock().unwrap_or_else(|poison| poison.into_inner()).push_back(sticks);
    }
}

/// A Retroid's centre key pressed twice (Android's Home) during a game.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRetroidHome(
    _env: *mut c_void,
    _activity: *mut c_void,
) {
    push(Input::RetroidHome);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeResetInput(
    _env: *mut c_void,
    _activity: *mut c_void,
) {
    // A stick held when the input is reset (slot. leaving the screen)
    // must not stay pushed.
    crate::game::clear_sticks();
    let mut input = INPUT.lock().unwrap_or_else(|poison| poison.into_inner());
    forget_presses(&mut input);
}

/// What the player was pressing goes; what Android found meanwhile stays: a
/// game ready to start just as slot. left the screen was never heard of, its
/// cart in the slot for good and every other game waiting behind it (Nova
/// 2026-12-30).
fn forget_presses(input: &mut VecDeque<Input>) {
    input.retain(|waiting| !matches!(waiting, Input::Key(..) | Input::PadKey { .. }
        | Input::Touch(..) | Input::Sticks { .. } | Input::SlotButtonReleased { .. }
        | Input::RetroidHome | Input::Exit | Input::Suspend | Input::Reset
        | Input::LidCover(..) | Input::LidStep));
    input.push_front(Input::Reset);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_ready_as_slot_leaves_the_screen_still_starts() {
        let mut input = VecDeque::from([
            Input::Key(96, true),
            Input::GameReady { uri: "content://a".into(), path: "/a".into() },
            Input::Touch(0, 0.5, 0.5, 1),
            Input::GameError { uri: "content://b".into(), message: "quiet:".into() },
            Input::Exit,
        ]);
        forget_presses(&mut input);
        assert!(matches!(input.pop_front(), Some(Input::Reset)), "the held buttons are let go first");
        assert!(matches!(input.pop_front(), Some(Input::GameReady { .. })));
        assert!(matches!(input.pop_front(), Some(Input::GameError { .. })));
        assert!(input.is_empty(), "nothing the player pressed is played later");
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePollRumbleStrength(
    _env: *mut c_void, _this: *mut c_void,
) -> jint {
    if !GAME_UNPAUSED.load(Ordering::Acquire) {
        clear_rumble();
        return 0;
    }
    // Low 16 bits: current motor. High 16: strongest transient since poll.
    let peak = RUMBLE_PEAK.swap(0, Ordering::AcqRel);
    let current = RUMBLE_STRENGTH.load(Ordering::Acquire);
    (peak << 16) | current
}

/// Device sensors as a mask: 1 accelerometer, 2 gyroscope, 4 light.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSensorsAvailable(
    _env: *mut c_void, _this: *mut c_void, mask: jint,
) {
    slot_retro::sensors::set_available(mask as u8);
}

/// Sensors the running game switched on, in the same mask.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSensorsWanted(
    _env: *mut c_void, _this: *mut c_void,
) -> jint {
    jint::from(slot_retro::sensors::wanted())
}

/// One Android SensorEvent, raw: m/s², rad/s or lux in `x`, with its
/// monotonic measurement timestamp (nanoseconds since boot).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSensorEvent(
    _env: *mut c_void, _this: *mut c_void, sensor: jint, x: f32, y: f32, z: f32,
    timestamp_ns: jni::sys::jlong,
) {
    use slot_retro::sensors;
    match sensor as u8 {
        sensors::ACCELEROMETER => sensors::push_accelerometer(x, y, z, timestamp_ns.max(0) as u64),
        sensors::GYROSCOPE => sensors::push_gyroscope(x, y, z),
        sensors::ILLUMINANCE => sensors::push_illuminance(x),
        _ => {}
    }
}

/// A key, a finger or a button: a menu at rest draws every frame again
/// (pause_rests).
pub(super) fn push(input: Input) {
    LAST_INPUT_AT.store(uptime_ms(), Ordering::Release);
    PAUSE_QUIET.store(false, Ordering::Release);
    INPUT.lock().unwrap_or_else(|e| e.into_inner()).push_back(input);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSlotButtonReleased(
    _env: *mut c_void, _this: *mut c_void, held: jboolean,
) { push(Input::SlotButtonReleased { held: held != 0 }); }

/// A key of an Android input device (a controller). Settings > Controls
/// decides which port it plays on and which slot. button it is. `stick`: a
/// D-pad direction Android made from the left stick.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativePadKey(
    _env: *mut c_void, _activity: *mut c_void,
    device: i32, key: i32, pressed: u8, stick: u8,
) {
    push(Input::PadKey { device, code: key, pressed: pressed != 0, stick: stick != 0 });
}

/// A controller key as slot.'s menus read it (Settings > Controls), for
/// Android's own pages: Apps, slot.'s dialogs, the RetroAchievements account.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_SlotKeys_nativeMenuKey(
    _env: *mut c_void, _class: *mut c_void, device: i32, key: i32,
) -> i32 {
    super::controls_ui::menu_key(device, key)
}

/// Every controller connected now, as JSON: [{"id","name","fp"}].
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeControllers(
    mut env: JNIEnv<'_>, _this: JObject<'_>, json: JString<'_>,
) {
    if let Ok(value) = env.get_string(&json) {
        let devices = crate::controls::devices(&value.to_string_lossy());
        INPUT.lock().unwrap_or_else(|e| e.into_inner()).push_back(Input::Controllers(devices));
    }
}

/// A finger on the screen (runtime/touch.rs): `action` 0 down, 1 move,
/// 2 up, 3 cancel; `x` and `y` from 0 to 1 across the view; Android's event
/// time in milliseconds.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTouch(
    _env: *mut c_void, _this: *mut c_void, action: i32, x: f32, y: f32, ms: i64,
) {
    if !(0..=3).contains(&action) || !x.is_finite() || !y.is_finite() { return; }
    push(Input::Touch(action as u8, x.clamp(0.0, 1.0), y.clamp(0.0, 1.0), ms));
}

/// Whether the handheld has a touchscreen (beta41).
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetHasTouchscreen(
    _env: *mut c_void, _this: *mut c_void, has: u8,
) {
    HAS_TOUCHSCREEN.store(has != 0, Ordering::Release);
}

/// Two fingers on the carousel (beta17): 1 held still, 2 swiped down, 3 up.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeTwoFingers(
    _env: *mut c_void, _this: *mut c_void, gesture: i32,
) {
    TWO_FINGERS.store(gesture.clamp(0, 5) as u8, Ordering::Release);
}
