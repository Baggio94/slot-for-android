//! Sound: Android's AudioTrack reads the game's samples from here.
use super::*;

/// slot.'s own volume (#157), 0..=100 %.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeVolumePercent(
    _env: *mut c_void, _this: *mut c_void,
) -> jint { VOLUME_PERCENT.load(Ordering::Acquire) }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAudioSpeedPermille(
    _env: *mut c_void, _this: *mut c_void,
) -> jint { AUDIO_SPEED_PERMILLE.load(Ordering::Acquire) }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeFastAudioSupported(
    _env: *mut c_void, _this: *mut c_void, supported: jboolean,
) {
    FF_AUDIO_SUPPORTED.store(supported != 0, Ordering::Release);
    if supported == 0 { AUDIO.lock().unwrap_or_else(|e| e.into_inner()).clear(); }
}

/// Diagnostic-only cumulative counters, in this stable order: PCM FIFO
/// overflow events and discarded-old PCM shorts. The GL thread owns
/// libretro; the Android audio thread only reads atomics.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAudioClockCounters(
    env: JNIEnv<'_>, _this: JObject<'_>,
) -> jlongArray {
    let values: [i64; 2] = [
        AUDIO_FIFO_OVERFLOW_EVENTS.load(Ordering::Relaxed) as i64,
        AUDIO_FIFO_DROPPED_SHORTS.load(Ordering::Relaxed) as i64,
    ];
    let Ok(result) = env.new_long_array(values.len() as i32) else {
        return std::ptr::null_mut();
    };
    let _ = env.set_long_array_region(&result, 0, &values);
    result.into_raw()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAudioQueuedShorts(
    _env: *mut c_void, _this: *mut c_void,
) -> jint {
    AUDIO.lock().unwrap_or_else(|e| e.into_inner())
        .len().min(i32::MAX as usize) as jint
}

/// Frame Pacing NATIVE: the running solo game wants the swap-paced loop.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeRaSwapLoop(
    _env: *mut c_void, _this: *mut c_void,
) -> jboolean { if RA_SWAP_LOOP.load(Ordering::Acquire) { 1 } else { 0 } }

/// RETROARCH pacing: AudioTrack frames waiting to play and the size of its
/// buffer, sampled by the audio worker before each write. Read-only for
/// every other mode.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeSetAudioOutputDepth(
    _env: *mut c_void, _this: *mut c_void, queued_frames: jint, capacity_frames: jint,
) {
    AUDIO_OUT_QUEUED_FRAMES.store(queued_frames.max(0), Ordering::Release);
    AUDIO_OUT_CAPACITY_FRAMES.store(capacity_frames.max(0), Ordering::Release);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAudioSampleRate(
    _env: *mut c_void, _this: *mut c_void,
) -> jint { SAMPLE_RATE.load(Ordering::Acquire) }

#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeAudioReserveMs(
    _env: *mut c_void, _this: *mut c_void,
) -> jint { AUDIO_RESERVE_MS.load(Ordering::Acquire) }

/// F9: Kotlin owns a single reused PCM16 buffer for the lifetime of each
/// AudioTrack worker. Copy <=4096 interleaved shorts from the FIFO into a
/// fixed stack array, release AUDIO's mutex, then fill that same Java array.
/// Returning the valid count avoids replaying the unused tail of a short read.
/// No Vec/ShortArray allocation occurs on the normal per-chunk JNI path.
#[unsafe(no_mangle)]
pub extern "system" fn Java_fyi_slot_konkr_MainActivity_nativeReadAudioInto(
    env: JNIEnv<'_>, _this: JObject<'_>, out: JShortArray<'_>,
) -> jint {
    let capacity = match env.get_array_length(&out) {
        Ok(length) if length >= 0 => length as usize,
        _ => return -1,
    };
    let mut chunk = [0i16; crate::audio_pcm::PCM_READ_MAX_SHORTS];
    let count = {
        let mut audio = AUDIO.lock().unwrap_or_else(|e| e.into_inner());
        let available = capacity.min(chunk.len());
        crate::audio_pcm::drain_pcm_into(&mut audio, &mut chunk[..available])
    };
    if count > 0 && env.set_short_array_region(&out, 0, &chunk[..count]).is_err() {
        return -1;
    }
    count as jint
}
