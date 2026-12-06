//! Input state machine fed by `nerd_input` events (ids in docs/ABI.md).

/// Key ids as sent by the JS side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Key {
    W = 1,
    A = 2,
    S = 3,
    D = 4,
    Shift = 5,
    Space = 6,
    E = 7,
    Q = 8,
    M = 9,
    Esc = 10,
    Tab = 11,
    F3 = 12,
    Up = 13,
    Down = 14,
    Left = 15,
    Right = 16,
    Enter = 17,
    Ctrl = 18,
}

const KEY_SLOTS: usize = 32;
const MAX_DELTA: f32 = 500.0;

/// Held keys, per-frame edges and accumulated pointer motion.
#[derive(Clone, Debug, Default)]
pub struct Input {
    down: u32,
    pressed: u32,
    mouse_dx: f32,
    mouse_dy: f32,
    wheel: f32,
    buttons: u8,
    pointer: (f32, f32),
    pad_axes: [f32; 4],
    pad_buttons: u32,
    locked: bool,
}

impl Input {
    /// Apply one `nerd_input` event. Unknown kinds, out-of-range ids and non-finite numbers are ignored.
    pub fn event(&mut self, kind: u32, a: f32, b: f32, _c: f32) {
        if !(a.is_finite() && b.is_finite()) {
            return;
        }
        match kind {
            1 | 2 => {
                if a < 1.0 || a >= KEY_SLOTS as f32 {
                    return;
                }
                let bit = 1u32 << (a as u32);
                if kind == 1 {
                    if self.down & bit == 0 {
                        self.pressed |= bit;
                    }
                    self.down |= bit;
                } else {
                    self.down &= !bit;
                }
            }
            3 => {
                self.mouse_dx += a.clamp(-MAX_DELTA, MAX_DELTA);
                self.mouse_dy += b.clamp(-MAX_DELTA, MAX_DELTA);
            }
            4 => {
                if (0.0..8.0).contains(&a) {
                    let bit = 1u8 << (a as u32);
                    if b != 0.0 {
                        self.buttons |= bit;
                    } else {
                        self.buttons &= !bit;
                    }
                }
            }
            5 => self.wheel += a.clamp(-MAX_DELTA, MAX_DELTA),
            6 => self.pointer = (a, b),
            7 => {
                if (0.0..4.0).contains(&a) {
                    self.pad_axes[a as usize] = b.clamp(-1.0, 1.0);
                }
            }
            8 => {
                if (0.0..32.0).contains(&a) {
                    let bit = 1u32 << (a as u32);
                    if b != 0.0 {
                        self.pad_buttons |= bit;
                    } else {
                        self.pad_buttons &= !bit;
                    }
                }
            }
            9 => self.release_all(),
            10 => {
                self.locked = a != 0.0;
                if !self.locked {
                    self.mouse_dx = 0.0;
                    self.mouse_dy = 0.0;
                }
            }
            _ => {}
        }
    }

    fn release_all(&mut self) {
        self.down = 0;
        self.buttons = 0;
        self.pad_buttons = 0;
        self.pad_axes = [0.0; 4];
    }

    /// True while the key is held.
    pub fn held(&self, k: Key) -> bool {
        self.down & (1 << k as u32) != 0
    }

    /// True on the frame the key went down.
    pub fn just_pressed(&self, k: Key) -> bool {
        self.pressed & (1 << k as u32) != 0
    }

    /// Movement intent in `[-1, 1]`: (forward, strafe right), from WASD or the left stick, length at most 1.
    pub fn move_axes(&self) -> (f32, f32) {
        let k = |p: Key, n: Key| self.held(p) as i32 as f32 - self.held(n) as i32 as f32;
        let mut f = k(Key::W, Key::S);
        let mut s = k(Key::D, Key::A);
        f += -self.pad_axes[1];
        s += self.pad_axes[0];
        let len = (f * f + s * s).sqrt();
        if len > 1.0 {
            (f / len, s / len)
        } else {
            (f, s)
        }
    }

    /// Camera look intent this frame in CSS pixels (mouse, only while locked or a button is held) plus the right stick and arrow keys scaled by `dt`.
    pub fn look_delta(&self, dt: f32) -> (f32, f32) {
        let (mut dx, mut dy) = (0.0, 0.0);
        if self.locked || self.buttons != 0 {
            dx += self.mouse_dx;
            dy += self.mouse_dy;
        }
        let rate = 420.0 * dt;
        dx += (self.held(Key::Right) as i32 - self.held(Key::Left) as i32) as f32 * rate;
        dy += (self.held(Key::Down) as i32 - self.held(Key::Up) as i32) as f32 * rate * 0.6;
        dx += self.pad_axes[2] * rate * 1.8;
        dy += self.pad_axes[3] * rate * 1.2;
        (dx, dy)
    }

    /// Wheel motion accumulated this frame.
    pub fn wheel(&self) -> f32 {
        self.wheel
    }

    /// Last absolute pointer position in CSS pixels of the canvas.
    pub fn pointer(&self) -> (f32, f32) {
        self.pointer
    }

    /// True when run (Shift or gamepad button 0 held) is wanted.
    pub fn run(&self) -> bool {
        self.held(Key::Shift) || self.pad_buttons & 1 != 0
    }

    /// True on the frame jump was pressed (Space or gamepad button 1).
    pub fn jump_pressed(&self) -> bool {
        self.just_pressed(Key::Space) || self.pad_buttons & 2 != 0
    }

    /// Clear per-frame edges and accumulated motion; call once at the end of every frame.
    pub fn end_frame(&mut self) {
        self.pressed = 0;
        self.mouse_dx = 0.0;
        self.mouse_dy = 0.0;
        self.wheel = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_edges_and_hold() {
        let mut i = Input::default();
        i.event(1, Key::W as u32 as f32, 0.0, 0.0);
        assert!(i.held(Key::W) && i.just_pressed(Key::W));
        i.end_frame();
        assert!(i.held(Key::W) && !i.just_pressed(Key::W));
        // Key repeat must not re-trigger the edge.
        i.event(1, 1.0, 0.0, 0.0);
        assert!(!i.just_pressed(Key::W));
        i.event(2, 1.0, 0.0, 0.0);
        assert!(!i.held(Key::W));
    }

    #[test]
    fn axes_normalise_diagonals_and_cancel_opposites() {
        let mut i = Input::default();
        i.event(1, Key::W as u32 as f32, 0.0, 0.0);
        i.event(1, Key::D as u32 as f32, 0.0, 0.0);
        let (f, s) = i.move_axes();
        assert!((f * f + s * s - 1.0).abs() < 1e-5);
        i.event(1, Key::S as u32 as f32, 0.0, 0.0);
        assert_eq!(i.move_axes().0, 0.0);
    }

    #[test]
    fn focus_loss_releases_everything_and_junk_is_ignored() {
        let mut i = Input::default();
        i.event(1, 5.0, 0.0, 0.0);
        i.event(4, 0.0, 1.0, 0.0);
        i.event(9, 0.0, 0.0, 0.0);
        assert!(!i.held(Key::Shift) && i.look_delta(0.016) == (0.0, 0.0));
        i.event(1, f32::NAN, 0.0, 0.0);
        i.event(1, 99.0, 0.0, 0.0);
        i.event(1, 0.0, 0.0, 0.0);
        i.event(77, 1.0, 1.0, 1.0);
        assert_eq!(i.move_axes(), (0.0, 0.0));
    }

    #[test]
    fn mouse_only_looks_when_locked_or_dragging() {
        let mut i = Input::default();
        i.event(3, 10.0, 5.0, 0.0);
        assert_eq!(i.look_delta(0.016), (0.0, 0.0));
        i.end_frame();
        i.event(10, 1.0, 0.0, 0.0);
        i.event(3, 10.0, 5.0, 0.0);
        assert_eq!(i.look_delta(0.016), (10.0, 5.0));
        i.event(3, 1.0e9, 0.0, 0.0);
        assert!(i.look_delta(0.016).0 <= 10.0 + MAX_DELTA + 1e-3);
    }
}
