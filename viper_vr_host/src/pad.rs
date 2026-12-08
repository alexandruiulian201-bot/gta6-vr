//! The Touch controllers as the game's pad: hooks on the program's `XInputGetState` and
//! `XInputSetState` imports (Darner polls XInput through them: `darner-hle`, `gameinput.rs`).
//!
//! The headset thread writes the pad it made of the controllers ([`set`]); the hooks add it to
//! slot 0. With an Xbox pad plugged in both work at once (buttons of either, the deeper trigger,
//! the stick pushed further); without one, slot 0 reads as a pad that is plugged in while the
//! controllers are in use. The game's rumble on slot 0 is kept for the headset thread, which
//! passes it on to the controllers ([`rumble`]).
//!
//! The hook also holds the left trigger (the aim) while the mod asks for it in the shared game
//! block (`GAME_STRAFE`): aiming is the game's only way of walking back and sideways with the
//! body facing the view. That needs a pad in slot 0, the controllers' or a real one.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::padmap::Pad;
use crate::{guarded, log};

const ERROR_SUCCESS: u32 = 0;

/// The mod's wish to strafe counts while its hook calls go on: one that stopped (a menu, a
/// load, the mod cut off) must not leave the trigger held.
const STRAFE_STALE: Duration = Duration::from_millis(300);

/// `XINPUT_GAMEPAD`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Gamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}

/// `XINPUT_STATE`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct State {
    packet: u32,
    pad: Gamepad,
}

/// `XINPUT_VIBRATION`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Vibration {
    low: u16,
    high: u16,
}

type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;
type SetState = unsafe extern "system" fn(u32, *const Vibration) -> u32;

static ORIG_GET: AtomicUsize = AtomicUsize::new(0);
static ORIG_SET: AtomicUsize = AtomicUsize::new(0);

/// The game's rumble on slot 0: low-frequency (left) motor in the high half, high-frequency
/// (right) in the low half.
static RUMBLE: AtomicU32 = AtomicU32::new(0);

struct Shared {
    /// The controllers are in use (the headset session runs and they have been seen).
    active: bool,
    pad: Pad,
    /// What slot 0 last read as, and its packet number (bumped when it changes).
    last: Option<Pad>,
    packet: u32,
    /// For the log: whether the game has asked yet.
    polled: bool,
    /// The mod's count of hook calls as last seen, and when it last moved.
    game_calls: u32,
    game_at: Option<Instant>,
    /// A real pad alone had the trigger added once: its packet numbers are ours from then on.
    own_packets: bool,
    /// For the log: the trigger was held for the mod.
    strafed: bool,
}

impl Shared {
    /// Whether the mod asks, now, for the aim that keeps the body facing the view.
    fn strafe_now(&mut self) -> bool {
        let Some(g) = crate::shm::game_state() else {
            return false;
        };
        let now = Instant::now();
        if g.calls != self.game_calls {
            self.game_calls = g.calls;
            self.game_at = Some(now);
        }
        g.flags & crate::shm::GAME_STRAFE != 0
            && self
                .game_at
                .is_some_and(|t| now.duration_since(t) < STRAFE_STALE)
    }
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    active: false,
    pad: Pad {
        buttons: 0,
        lt: 0,
        rt: 0,
        lx: 0,
        ly: 0,
        rx: 0,
        ry: 0,
    },
    last: None,
    packet: 0,
    polled: false,
    game_calls: 0,
    game_at: None,
    own_packets: false,
    strafed: false,
});

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pad of the controllers now; `None`: they are not in use (slot 0 is the real pad's alone).
pub(crate) fn set(pad: Option<Pad>) {
    let mut s = shared();
    s.active = pad.is_some();
    s.pad = pad.unwrap_or_default();
}

/// The game's rumble on slot 0 now, 0 to 1: (left motor, right motor).
pub(crate) fn rumble() -> (f32, f32) {
    let r = RUMBLE.load(Ordering::Relaxed);
    ((r >> 16) as f32 / 65535.0, (r & 0xFFFF) as f32 / 65535.0)
}

/// Whether the game reads the pad through the hooks (both imports were found).
pub(crate) fn hooked() -> bool {
    ORIG_GET.load(Ordering::Relaxed) != 0
}

pub(crate) fn install() {
    // SAFETY: the program's own import table, as in `hooks::install`.
    unsafe {
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let Some(get) = crate::hooks::patch_import(
                dll,
                "XInputGetState",
                hook_get_state as *const () as usize,
            ) else {
                continue;
            };
            ORIG_GET.store(get, Ordering::SeqCst);
            match crate::hooks::patch_import(dll, "XInputSetState", hook_set_state as *const () as usize) {
                Some(set) => ORIG_SET.store(set, Ordering::SeqCst),
                None => log!("pad: the program does not import {dll}!XInputSetState: no rumble in the controllers"),
            }
            log!("hook: the program's import {dll}!XInputGetState (the Quest controllers become pad 1)");
            return;
        }
        log!("pad: the program imports no XInputGetState: the Quest controllers cannot act as the pad");
    }
}

fn to_pad(g: &Gamepad) -> Pad {
    Pad {
        buttons: g.buttons,
        lt: g.left_trigger,
        rt: g.right_trigger,
        lx: g.lx,
        ly: g.ly,
        rx: g.rx,
        ry: g.ry,
    }
}

fn to_gamepad(p: &Pad) -> Gamepad {
    Gamepad {
        buttons: p.buttons,
        left_trigger: p.lt,
        right_trigger: p.rt,
        lx: p.lx,
        ly: p.ly,
        rx: p.rx,
        ry: p.ry,
    }
}

unsafe extern "system" fn hook_get_state(slot: u32, state: *mut State) -> u32 {
    let orig = ORIG_GET.load(Ordering::SeqCst);
    if orig == 0 {
        return 1167; // ERROR_DEVICE_NOT_CONNECTED: cannot happen (stored before the patch)
    }
    let orig: GetState = std::mem::transmute(orig);
    let r = orig(slot, state);
    if slot != 0 || state.is_null() || crate::DISABLED.load(Ordering::Relaxed) {
        return r;
    }
    let mut out = r;
    guarded("the pad hook", || {
        let mut s = shared();
        let strafe = s.strafe_now();
        let real_pad = r == ERROR_SUCCESS;
        if !s.active {
            // No controllers: a real pad stays as it is, but for the aim the mod asks for.
            if !(real_pad && (strafe || s.own_packets)) {
                s.last = None;
                return;
            }
            s.own_packets = true;
        }
        if strafe && !s.strafed {
            s.strafed = true;
            log!("pad: the left trigger is held while the mod asks for it (walking back or sideways facing the view)");
        }
        if s.active && !s.polled {
            s.polled = true;
            log!(
                "pad: the game reads the Quest controllers as pad 1 (a real pad in slot 1: {})",
                if r == ERROR_SUCCESS {
                    "yes, both work"
                } else {
                    "none"
                }
            );
        }
        let real = if real_pad {
            to_pad(&(*state).pad)
        } else {
            Pad::default()
        };
        let mut merged = if s.active { real.merged(s.pad) } else { real };
        if strafe {
            merged.lt = u8::MAX;
        }
        if s.last != Some(merged) {
            s.last = Some(merged);
            s.packet = s.packet.wrapping_add(1);
        }
        *state = State {
            packet: s.packet,
            pad: to_gamepad(&merged),
        };
        out = ERROR_SUCCESS;
    });
    out
}

unsafe extern "system" fn hook_set_state(slot: u32, vibration: *const Vibration) -> u32 {
    let orig = ORIG_SET.load(Ordering::SeqCst);
    if slot == 0 && !vibration.is_null() {
        let v = *vibration;
        RUMBLE.store(
            u32::from(v.low) << 16 | u32::from(v.high),
            Ordering::Relaxed,
        );
    }
    let r = if orig == 0 {
        1167
    } else {
        let orig: SetState = std::mem::transmute(orig);
        orig(slot, vibration)
    };
    // Without a real pad the rumble still went somewhere: the controllers.
    if slot == 0 && r != ERROR_SUCCESS && shared().active {
        return ERROR_SUCCESS;
    }
    r
}
