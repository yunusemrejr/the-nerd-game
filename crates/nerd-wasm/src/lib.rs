//! The C ABI of `nerd_game.wasm`, exactly as `docs/ABI.md` describes it. Every function is a thin forward to
//! [`nerd_game::Game`]; this is the only crate allowed to hold the `unsafe` that raw pointers and a global need.
//!
//! The module is single-threaded, so one global game guarded by nothing but this file's discipline is enough:
//! each export takes the game for the length of its call and never calls another export.

use nerd_game::Game;
use std::cell::UnsafeCell;

/// Largest buffer JS may request through `nerd_alloc` (a command or a save blob), so a bad length cannot abort.
const MAX_ALLOC: u32 = 16 << 20;
const MAX_COMMAND: usize = 1 << 20;

struct Global(UnsafeCell<Option<Game>>);
// SAFETY: wasm32-unknown-unknown without the threads proposal has exactly one thread; the type is never
// shared across threads on any target this crate is built for, and tests do not touch it.
unsafe impl Sync for Global {}
static GAME: Global = Global(UnsafeCell::new(None));

/// Run `f` on the game, or return `none` before `nerd_init`.
fn with_game<R>(none: R, f: impl FnOnce(&mut Game) -> R) -> R {
    // SAFETY: single thread, and no export re-enters another export while holding this reference.
    match unsafe { &mut *GAME.0.get() } {
        Some(g) => f(g),
        None => none,
    }
}

fn memory_mb() -> f32 {
    #[cfg(target_arch = "wasm32")]
    {
        (core::arch::wasm32::memory_size(0) * 65536) as f32 / (1024.0 * 1024.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

/// Queue the panic text for the page. The instance aborts right after, but its memory stays readable, so the host
/// can still call `nerd_ui_poll` and show the message.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let text = info.to_string();
        // SAFETY: the process is about to abort; nothing else runs, so aliasing the game here is harmless.
        if let Some(g) = unsafe { &mut *GAME.0.get() } {
            g.report_error(&text);
        }
    }));
}

/// Create the game. Returns 0 on success.
#[no_mangle]
pub extern "C" fn nerd_init(seed_lo: u32, seed_hi: u32, quality: u32) -> u32 {
    install_panic_hook();
    let seed = (seed_hi as u64) << 32 | seed_lo as u64;
    // SAFETY: see `with_game`.
    unsafe { *GAME.0.get() = Some(Game::new(seed, quality)) };
    0
}

/// Framebuffer size in device pixels; `dpr_milli` is the device pixel ratio times 1000.
#[no_mangle]
pub extern "C" fn nerd_resize(w: u32, h: u32, dpr_milli: u32) {
    with_game((), |g| g.resize(w, h, dpr_milli));
}

/// One input event.
#[no_mangle]
pub extern "C" fn nerd_input(kind: u32, a: f32, b: f32, c: f32) {
    with_game((), |g| g.input(kind, a, b, c));
}

/// Simulate one step and rebuild the packet.
#[no_mangle]
pub extern "C" fn nerd_frame(now_ms: f64, dt_ms: f32) {
    with_game((), |g| {
        g.set_memory_mb(memory_mb());
        g.frame(now_ms, dt_ms);
    });
}

/// Address of the packet header.
#[no_mangle]
pub extern "C" fn nerd_packet_ptr() -> u32 {
    with_game(0, |g| g.packet_ptr())
}

/// The host copied mesh `key` to the GPU.
#[no_mangle]
pub extern "C" fn nerd_mesh_ack(key: u32) {
    with_game((), |g| g.mesh_ack(key));
}

/// Scratch memory for JS to write strings into. Returns 0 when `len` is 0 or too large.
#[no_mangle]
pub extern "C" fn nerd_alloc(len: u32) -> u32 {
    if len == 0 || len > MAX_ALLOC {
        return 0;
    }
    let mut v = Vec::<u8>::with_capacity(len as usize);
    let ptr = v.as_mut_ptr();
    std::mem::forget(v);
    ptr as usize as u32
}

/// Release memory from `nerd_alloc`; `len` must be the length it was allocated with.
#[no_mangle]
pub extern "C" fn nerd_dealloc(ptr: u32, len: u32) {
    if ptr == 0 || len == 0 || len > MAX_ALLOC {
        return;
    }
    // SAFETY: the host passes back a pointer and length from `nerd_alloc`, which built exactly this Vec.
    drop(unsafe { Vec::from_raw_parts(ptr as usize as *mut u8, 0, len as usize) });
}

/// Length of the next outbound UI message, 0 when none.
#[no_mangle]
pub extern "C" fn nerd_ui_poll() -> u32 {
    with_game(0, |g| g.ui_poll())
}

/// Address of the message that `nerd_ui_poll` just returned.
#[no_mangle]
pub extern "C" fn nerd_ui_msg_ptr() -> u32 {
    with_game(0, |g| g.ui_msg_ptr())
}

/// Borrow `len` bytes at `ptr` that the host wrote, refusing absurd lengths.
fn host_bytes<'a>(ptr: u32, len: u32) -> Option<&'a [u8]> {
    if ptr == 0 || len == 0 || len as usize > MAX_COMMAND {
        return None;
    }
    // SAFETY: the host wrote `len` bytes at `ptr` (from `nerd_alloc`) and does not touch them during this call.
    Some(unsafe { std::slice::from_raw_parts(ptr as usize as *const u8, len as usize) })
}

/// Inbound UI command (JSON, UTF-8).
#[no_mangle]
pub extern "C" fn nerd_ui_send(ptr: u32, len: u32) {
    if let Some(bytes) = host_bytes(ptr, len) {
        with_game((), |g| g.ui_command(bytes));
    }
}

/// Build the save blob and return its address.
#[no_mangle]
pub extern "C" fn nerd_save_ptr() -> u32 {
    with_game(0, |g| g.save_bytes().as_ptr() as usize as u32)
}

/// Length of the blob `nerd_save_ptr` just built.
#[no_mangle]
pub extern "C" fn nerd_save_len() -> u32 {
    with_game(0, |g| g.save_len())
}

/// Restore a save blob: 0 ok, 1 not JSON, 2 invalid contents, 3 bad arguments or no game.
#[no_mangle]
pub extern "C" fn nerd_save_load(ptr: u32, len: u32) -> u32 {
    match host_bytes(ptr, len) {
        Some(bytes) => with_game(3, |g| g.load_blob(bytes)),
        None => 3,
    }
}
