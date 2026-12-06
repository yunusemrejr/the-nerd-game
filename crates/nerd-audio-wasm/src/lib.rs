//! C ABI over `nerd-audio` for the AudioWorklet (docs/ABI.md, "Audio module"). No wasm-bindgen.
//!
//! The module is single-threaded and owns one engine and one static output buffer. The only `unsafe` in the audio
//! stack lives here: access to those statics, which is sound because the worklet calls these exports from one thread.

#![allow(static_mut_refs)]

use nerd_audio::Engine;

/// Largest block `audio_render` accepts, in frames. The worklet quantum is 128; the main-thread fallback renders 2048.
const MAX_FRAMES: usize = 4096;

static mut ENGINE: Option<Engine> = None;
static mut OUT: [f32; MAX_FRAMES * 2] = [0.0; MAX_FRAMES * 2];
static mut SAMPLE_RATE: f32 = 48_000.0;
static mut SEED: u64 = 0x4E45_5244_4155_4449;

/// Create (or recreate) the engine at `sample_rate` Hz with the current seed.
#[no_mangle]
pub extern "C" fn audio_init(sample_rate: f32) {
    unsafe {
        SAMPLE_RATE = sample_rate;
        ENGINE = Some(Engine::new(SAMPLE_RATE, SEED));
    }
}

/// Reseed and restart the engine; the same seed gives the same sound for the same events.
#[no_mangle]
pub extern "C" fn audio_set_seed(lo: u32, hi: u32) {
    unsafe {
        SEED = (hi as u64) << 32 | lo as u64;
        ENGINE = Some(Engine::new(SAMPLE_RATE, SEED));
    }
}

/// Queue one event (kinds in docs/ABI.md). Ignored before `audio_init`.
#[no_mangle]
pub extern "C" fn audio_event(kind: u32, a: f32, b: f32, c: f32) {
    unsafe {
        if let Some(e) = ENGINE.as_mut() {
            e.event(kind, a, b, c);
        }
    }
}

/// Address of the interleaved stereo f32 output of the last `audio_render`.
#[no_mangle]
pub extern "C" fn audio_out_ptr() -> u32 {
    unsafe { OUT.as_ptr() as usize as u32 }
}

/// Render `frames` (1..=4096) stereo frames into the output buffer. Silence before `audio_init`.
#[no_mangle]
pub extern "C" fn audio_render(frames: u32) {
    let n = (frames as usize).min(MAX_FRAMES);
    unsafe {
        let out = &mut OUT[..n * 2];
        match ENGINE.as_mut() {
            Some(e) => e.render(out),
            None => out.iter_mut().for_each(|s| *s = 0.0),
        }
    }
}
