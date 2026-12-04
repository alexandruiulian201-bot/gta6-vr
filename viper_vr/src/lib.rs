//! VIper VR: first-person camera driven by a VR headset (Meta Quest 3 through OpenXR).
//!
//! The headset pose comes from a shared memory block (`Local\ViperVrPose`, see
//! `PROTOCOLO_POSE.md`) written by the VR host (`viper_vr_host.dll`, loaded by Darner). The mod
//! turns the script camera with the head: mouse = body (yaw), head = look. Without a headset, a
//! simulated head (numpad) lets you test the whole path on a monitor.
//!
//! **What the host is told.** Each time the camera is turned, the mod writes what it turned it
//! with to a second block (`Local\ViperVrGame`, made by the host): whether it was the headset's
//! pose, that pose's sequence number, and the field of view set. The host shows each game picture
//! in the headset with the head pose it was drawn with, and falls back to a flat screen while the
//! mod is not turning the camera with the head (VR off here, cutscenes, menus).
//!
//! **When the camera turns.** VIper runs timers only on the hook calls that land on its *home*
//! thread. The game runs the hook as a job on about eight worker threads (about 30 calls a second
//! in all), so a `g.every(1)` timer runs on a minority of frames, unevenly, and stops for at least
//! 0.5 s each time the home thread moves (`HOME_STALE_MS`). A camera turned from there follows the
//! mouse in jerks. So the rotation is written on *every* call of the hook entry, whatever thread
//! runs it (`every_call`, on by default): `viper::register!` evaluates its argument on every call,
//! before VIper's dispatcher, and [`on_hook_call`] runs there. That code has no `Game`: it uses
//! only [`FRAME`] (a lock it shares with the home thread, which it never waits for) and calls the
//! camera commands directly. The timer keeps the rest (cutscenes, death, re-creating and
//! re-attaching the camera, taking the screen back when another script switched script cameras
//! off) and writes a rate report to the log every 30 s while VR is on, and once more when it is
//! turned off (each log line is a synchronous write on a game thread, so not more often).
//!
//! **The body.** The camera sits where the eyes are, inside the head, so the head, the hair and
//! the mouth would fill the view. While VR is on, the player's ped is drawn invisible (alpha 0,
//! `hide_body`, on by default): the only verified way to hide the head, since VIper has no command
//! for the game's own first-person view or for hiding one part of a ped. It hides the whole body,
//! until a later version draws a body of its own. Turning VR off, a cutscene, death, another
//! script's camera on screen (a shop, a mission shot) and unloading the mod show it again. A copy
//! of the mod that finds the player invisible when it starts (one stopped without its unload)
//! shows it again too.
//!
//! **Numpad0 while another script camera has the screen** is refused, with a hint on screen; a
//! second press within 8 s (time to read the hint) switches script cameras off and turns VR on
//! anyway (a way out of a camera left frozen on screen).
//!
//! | Action      | Default        | What it does                                          |
//! |-------------|----------------|-------------------------------------------------------|
//! | `toggle`    | Numpad0        | VR camera on / off                                    |
//! | `recenter`  | Numpad5        | Recenter: the current head direction becomes "ahead"  |
//! | `simulate`  | Ctrl+Numpad5   | Simulated head on / off (Numpad 4/6, 8/2, 7/9 move it) |
//!
//! Settings (`[mod]`): `fov` (deg, without headset), `fov_from_headset` (true), `mouse_pitch`
//! (false), `invert_roll` (false), `foot_height`, `foot_forward`, `veh_height`, `veh_forward`,
//! `near_clip`, `every_call` (true; false = turn the camera from the timer only, as before, for
//! comparison), `diag` (true: the rate report in the log), `hide_body` (true: the player's ped is
//! invisible while VR is on). Booleans take true/false, 1/0, si/no, yes/no, on/off or
//! verdadero/falso, any case; numbers take a decimal point or a decimal comma. The settings in
//! effect are logged when the mod starts.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

use alloc::rc::Rc;
use alloc::string::String;
use core::cell::{RefCell, UnsafeCell};
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use viper::events::GameEvent;
use viper::{Camera, Chord, Error, Flow, Game, Key, Mod, Result, Rotation, ScriptHandle, TaskId, Vec3};
use viper_rt::command::{self as raw, Args};
use viper_rt::layout::game as cmd;
use viper_rt::math::{basis, heading_of, rotation_of};

// The argument is evaluated by the hook entry on every call, on whatever thread the game runs the
// cheat-input job, before VIper's dispatcher (which runs actions and timers on its home thread
// only): that is where the per-call camera update runs.
#[cfg(not(test))]
viper::register!({
    on_hook_call();
    register
});

// --- Defaults --------------------------------------------------------------------------------------

const DEFAULT_FOV: f32 = 90.0;
const MIN_FOV: f32 = 60.0;
const MAX_FOV: f32 = 120.0;
const DEFAULT_FOOT_HEIGHT: f32 = 0.66;
const DEFAULT_FOOT_FORWARD: f32 = 0.15;
const DEFAULT_VEH_HEIGHT: f32 = 0.58;
const DEFAULT_VEH_FORWARD: f32 = 0.20;
const DEFAULT_NEAR_CLIP: f32 = 0.12;
const MIN_FAR_CLIP: f32 = 1000.0;
/// Pose older than this (no new sequence number) counts as "no headset".
const STALE_MS: u64 = 500;
/// How often to try to open the shared block while it isn't there.
const RETRY_OPEN_MS: u64 = 1000;
/// Simulated head speed, radians per second.
const SIM_SPEED: f32 = 1.2;
/// Longest step of the simulated head, in seconds (a pause or a load in between).
const MAX_DT: f32 = 0.25;
/// Rotation order the camera commands use for (pitch, roll, heading), as in `viper::camera`.
const ROT_ORDER: u32 = 2;
/// How often the rate report goes to the log while VR is on (microseconds). Each line costs a
/// synchronous write and flush (a few ms) on the game worker that runs VIper's timer.
const DIAG_US: u64 = 30_000_000;
/// The report written when VR is turned off covers at least this long (microseconds).
const DIAG_FINAL_MIN_US: u64 = 1_000_000;
/// How long the home thread waits for a hook call that holds [`FRAME`] (microseconds). A hook call
/// holds it for a few command calls; a wait this long means that call is stuck behind something
/// the waiting thread itself holds further up its stack, and waiting on would never end.
const LOCK_WAIT_US: u64 = 50_000;
/// A second Numpad0 within this long (milliseconds) of one refused because another script camera
/// had the screen turns VR on anyway. Long enough to read the refusal's hint (about 100 characters)
/// and then press, as it says; a press after that is refused again, as a first one.
const FORCE_WINDOW_MS: u64 = 8_000;
/// After ours is put on screen, how long (game time, ms) `IS_CAM_RENDERING` may still report it
/// not rendering (its report lags a frame or two) before that means another camera has the screen.
const SCREEN_GRACE_MS: u32 = 250;
/// A gameplay-camera angle change smaller than this (radians) counts as "unchanged".
const ROT_EPS: f32 = 1e-5;
/// Distinct hook threads counted per report.
const MAX_THREADS: usize = 16;
/// With `every_call` on, the timer still turns the camera when no hook call did for this long
/// (microseconds): a safety net, counted as `timer_writes` in the report.
const FALLBACK_US: u64 = 250_000;

// --- Shared pose block (PROTOCOLO_POSE.md) ---------------------------------------------------------

const POSE_NAME: &str = "Local\\ViperVrPose";
const POSE_MAGIC: u32 = 0x3150_5256; // "VRP1"
const POSE_SIZE: usize = 128;
const FLAG_ORIENTATION: u32 = 1;
const FLAG_FOV: u32 = 1 << 3;
const FILE_MAP_READ: u32 = 0x0004;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    flags: u32,
    /// OpenXR orientation (x, y, z, w): right-handed, +Y up, -Z ahead.
    orient: [f32; 4],
    /// Left eye fov (angleLeft, angleRight, angleUp, angleDown), radians.
    fov_left: [f32; 4],
}

type OpenFileMappingW = unsafe extern "system" fn(u32, i32, *const u16) -> *mut c_void;
type MapViewOfFile = unsafe extern "system" fn(*mut c_void, u32, u32, u32, usize) -> *mut c_void;

struct PoseLink {
    base: usize,
    next_try_ms: u64,
    last_seq: u32,
    last_change_ms: u64,
    /// Set when the block was just opened (the caller logs it, outside the lock).
    just_opened: bool,
}

impl PoseLink {
    const fn new() -> Self {
        Self {
            base: 0,
            next_try_ms: 0,
            last_seq: 0,
            last_change_ms: 0,
            just_opened: false,
        }
    }

    fn resolve(name: &str) -> Option<*const c_void> {
        unsafe { viper::host::resolve_proc("kernelbase.dll", name).or_else(|| viper::host::resolve_proc("kernel32.dll", name)) }
    }

    fn try_open(&mut self, now: u64) {
        if self.base != 0 || now < self.next_try_ms {
            return;
        }
        self.next_try_ms = now + RETRY_OPEN_MS;
        let (Some(open), Some(map)) = (Self::resolve("OpenFileMappingW"), Self::resolve("MapViewOfFile")) else {
            return;
        };
        let open: OpenFileMappingW = unsafe { core::mem::transmute(open) };
        let map: MapViewOfFile = unsafe { core::mem::transmute(map) };
        let mut name: alloc::vec::Vec<u16> = POSE_NAME.encode_utf16().collect();
        name.push(0);
        let h = unsafe { open(FILE_MAP_READ, 0, name.as_ptr()) };
        if h.is_null() {
            return;
        }
        let v = unsafe { map(h, FILE_MAP_READ, 0, 0, POSE_SIZE) };
        if v.is_null() {
            return;
        }
        self.base = v as usize;
        self.just_opened = true;
    }

    fn rd32(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.base + off) as *const u32) }
    }

    fn rdf(&self, off: usize) -> f32 {
        f32::from_bits(self.rd32(off))
    }

    /// The latest pose, if the host is publishing one. After `Some`, `last_seq` is its sequence
    /// number.
    fn read(&mut self, now: u64) -> Option<Pose> {
        self.try_open(now);
        if self.base == 0 || self.rd32(0) != POSE_MAGIC {
            return None;
        }
        for _ in 0..4 {
            let s1 = self.rd32(8);
            if s1 & 1 == 1 {
                continue;
            }
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            let p = Pose {
                flags: self.rd32(12),
                orient: [self.rdf(24), self.rdf(28), self.rdf(32), self.rdf(36)],
                fov_left: [self.rdf(56), self.rdf(60), self.rdf(64), self.rdf(68)],
            };
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            if self.rd32(8) != s1 {
                continue;
            }
            if s1 != self.last_seq {
                self.last_seq = s1;
                self.last_change_ms = now;
            }
            if now.saturating_sub(self.last_change_ms) > STALE_MS || p.flags & FLAG_ORIENTATION == 0 {
                return None;
            }
            return Some(p);
        }
        None
    }
}

// --- Shared game block (PROTOCOLO_POSE.md) ---------------------------------------------------------

const GAME_NAME: &str = "Local\\ViperVrGame";
const GAME_MAGIC: u32 = 0x3147_5256; // "VRG1"
const GAME_SIZE: usize = 64;
/// The camera is on screen and was turned with a headset pose on this call.
const GAME_HEAD_DRIVEN: u32 = 1;
const FILE_MAP_WRITE: u32 = 0x0002;

/// What this mod did with the pose, for the host (which makes the block): written on every call
/// that turns the camera. One writer at a time: only reached through [`FRAME`].
struct GameLink {
    base: usize,
    next_try_ms: u64,
    calls: u32,
    /// Set when the block was just opened (the caller logs it, outside the lock).
    just_opened: bool,
}

impl GameLink {
    const fn new() -> Self {
        Self {
            base: 0,
            next_try_ms: 0,
            calls: 0,
            just_opened: false,
        }
    }

    fn try_open(&mut self, now: u64) {
        if self.base != 0 || now < self.next_try_ms {
            return;
        }
        self.next_try_ms = now + RETRY_OPEN_MS;
        let (Some(open), Some(map)) = (PoseLink::resolve("OpenFileMappingW"), PoseLink::resolve("MapViewOfFile")) else {
            return;
        };
        let open: OpenFileMappingW = unsafe { core::mem::transmute(open) };
        let map: MapViewOfFile = unsafe { core::mem::transmute(map) };
        let mut name: alloc::vec::Vec<u16> = GAME_NAME.encode_utf16().collect();
        name.push(0);
        let access = FILE_MAP_READ | FILE_MAP_WRITE;
        let h = unsafe { open(access, 0, name.as_ptr()) };
        if h.is_null() {
            return;
        }
        let v = unsafe { map(h, access, 0, 0, GAME_SIZE) };
        if v.is_null() {
            return;
        }
        self.base = v as usize;
        self.just_opened = true;
    }

    fn rd32(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.base + off) as *const u32) }
    }

    fn wr32(&self, off: usize, v: u32) {
        unsafe { core::ptr::write_volatile((self.base + off) as *mut u32, v) }
    }

    fn put(&self, flags: u32, seq: u32, fov: f32) {
        if self.base == 0 || self.rd32(0) != GAME_MAGIC {
            return;
        }
        // Sequence lock: odd while the fields change.
        let s = self.rd32(8).wrapping_add(1) | 1;
        self.wr32(8, s);
        core::sync::atomic::fence(Ordering::SeqCst);
        self.wr32(12, flags);
        self.wr32(16, seq);
        self.wr32(20, self.calls);
        self.wr32(24, fov.to_bits());
        core::sync::atomic::fence(Ordering::SeqCst);
        self.wr32(8, s.wrapping_add(1));
    }

    /// One call turned the camera: with the headset pose `seq` (`driven`) or without it.
    fn turned(&mut self, now: u64, driven: bool, seq: u32, fov: f32) {
        self.try_open(now);
        self.calls = self.calls.wrapping_add(1);
        if driven {
            self.put(GAME_HEAD_DRIVEN, seq, fov);
        } else {
            self.put(0, 0, fov);
        }
    }

    /// The camera is no longer turned from here (VR off, camera gone, mod unloading).
    fn stopped(&mut self) {
        self.put(0, 0, 0.0);
    }
}

// --- Math ------------------------------------------------------------------------------------------

type Quat = [f32; 4]; // x, y, z, w

fn quat_mul(a: Quat, b: Quat) -> Quat {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn axis_quat(axis: usize, angle: f32) -> Quat {
    let (s, c) = (libm::sinf(angle * 0.5), libm::cosf(angle * 0.5));
    let mut q = [0.0, 0.0, 0.0, c];
    q[axis] = s;
    q
}

/// OpenXR (x right, y up, -z ahead) to game (x right, y ahead, z up).
fn xr_to_game(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[0], -v[2], v[1])
}

/// The head's right, forward and up vectors in the game's axes.
fn head_basis(q: Quat) -> Option<[Vec3; 3]> {
    let [x, y, z, w] = q;
    let n = libm::sqrtf(x * x + y * y + z * z + w * w);
    if !n.is_finite() || n < 1e-3 {
        return None;
    }
    let (x, y, z, w) = (x / n, y / n, z / n, w / n);
    let right = [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + w * z), 2.0 * (x * z - w * y)];
    let up = [2.0 * (x * y - w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + w * x)];
    let back = [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)];
    Some([xr_to_game(right), xr_to_game([-back[0], -back[1], -back[2]]), xr_to_game(up)])
}

/// `v` (in a frame turned by `heading`) in world axes.
fn turn(heading: f32, v: Vec3) -> Vec3 {
    let [r, f, u] = basis(heading);
    r * v.x + f * v.y + u * v.z
}

/// Camera rotation: body heading (mouse) + optional mouse pitch + head (recentered).
fn compose(body_yaw: f32, body_pitch: f32, head: [Vec3; 3], center_yaw: f32, invert_roll: bool) -> Rotation {
    let [r, f, u] = head.map(|v| turn(-center_yaw, v));
    let pitched = |v: Vec3| {
        // Rotate about the body's right axis (x) by body_pitch.
        let (s, c) = (libm::sinf(body_pitch), libm::cosf(body_pitch));
        Vec3::new(v.x, v.y * c - v.z * s, v.y * s + v.z * c)
    };
    let [r, f, u] = [r, f, u].map(|v| turn(body_yaw, pitched(v)));
    let mut rot = rotation_of([r, f, u]);
    if invert_roll {
        rot.roll = -rot.roll;
    }
    rot
}

// --- Configuration ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Config {
    fov: f32,
    fov_from_headset: bool,
    mouse_pitch: bool,
    invert_roll: bool,
    foot_height: f32,
    foot_forward: f32,
    veh_height: f32,
    veh_forward: f32,
    near_clip: f32,
    /// Turn the camera on every hook call (any thread) instead of only from the timer.
    every_call: bool,
    /// Write the rate report to the log every 30 s while VR is on, and once when it goes off.
    diag: bool,
    /// Draw the player's ped invisible while VR is on (the camera is inside the head).
    hide_body: bool,
}

fn f32_setting(m: &Mod, key: &str, default: f32, min: f32, max: f32) -> f32 {
    // A decimal comma (`0,30`, as written in Spanish) reads like a point.
    m.setting(key)
        .and_then(|v| v.trim().replace(',', ".").parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map_or(default, |v| v.clamp(min, max))
}

fn bool_setting(m: &Mod, key: &str, default: bool) -> bool {
    // Any case, as VIper's own settings (`hide_body = False` must not fall back to the default).
    match m.setting(key).map(|v| v.trim().trim_matches('"').to_ascii_lowercase()).as_deref() {
        Some("true" | "1" | "si" | "sí" | "yes" | "on" | "verdadero") => true,
        Some("false" | "0" | "no" | "off" | "falso") => false,
        _ => default,
    }
}

impl Config {
    const DEFAULT: Config = Config {
        fov: DEFAULT_FOV,
        fov_from_headset: true,
        mouse_pitch: false,
        invert_roll: false,
        foot_height: DEFAULT_FOOT_HEIGHT,
        foot_forward: DEFAULT_FOOT_FORWARD,
        veh_height: DEFAULT_VEH_HEIGHT,
        veh_forward: DEFAULT_VEH_FORWARD,
        near_clip: DEFAULT_NEAR_CLIP,
        every_call: true,
        diag: true,
        hide_body: true,
    };

    fn from_mod(m: &Mod) -> Self {
        Self {
            fov: f32_setting(m, "fov", DEFAULT_FOV, MIN_FOV, MAX_FOV),
            fov_from_headset: bool_setting(m, "fov_from_headset", true),
            mouse_pitch: bool_setting(m, "mouse_pitch", false),
            invert_roll: bool_setting(m, "invert_roll", false),
            foot_height: f32_setting(m, "foot_height", DEFAULT_FOOT_HEIGHT, 0.2, 1.0),
            foot_forward: f32_setting(m, "foot_forward", DEFAULT_FOOT_FORWARD, 0.0, 0.5),
            veh_height: f32_setting(m, "veh_height", DEFAULT_VEH_HEIGHT, 0.2, 1.0),
            veh_forward: f32_setting(m, "veh_forward", DEFAULT_VEH_FORWARD, 0.0, 0.6),
            near_clip: f32_setting(m, "near_clip", DEFAULT_NEAR_CLIP, 0.05, 0.6),
            every_call: bool_setting(m, "every_call", true),
            diag: bool_setting(m, "diag", true),
            hide_body: bool_setting(m, "hide_body", true),
        }
    }

    fn offset_for(&self, in_vehicle: bool) -> Vec3 {
        if in_vehicle {
            Vec3::new(0.0, self.veh_forward, self.veh_height)
        } else {
            Vec3::new(0.0, self.foot_forward, self.foot_height)
        }
    }
}

// --- State of the home thread (actions, timer) -------------------------------------------------------

struct State {
    config: Config,
    enabled: bool,
    paused_for_cutscene: bool,
    cam: Option<Camera>,
    tick: Option<TaskId>,
    attached: Option<(usize, u32, bool)>,
    /// The ped drawn invisible (`hide_body`), to show again: kept by handle, so a ped the game
    /// switched away from (another character) still gets its alpha back.
    hidden: Option<ScriptHandle>,
    /// The game has reported our camera on screen since we last put it there, in a report taken at
    /// least [`SCREEN_GRACE_MS`] after (`IS_CAM_RENDERING` lags a frame or two behind
    /// `render_cameras`, so a sooner report may still describe the frames before). Then "not
    /// rendering" means that another script's camera took the screen.
    seen_on_screen: bool,
    /// `IS_CAM_RENDERING` has reported one of our cameras on screen at least once (it sees VIper's
    /// cameras): then "not rendering" also means another camera has the screen once
    /// [`SCREEN_GRACE_MS`] have passed since ours was put there, even if no run saw it in between
    /// (a mission shot that starts right after ours took the screen back).
    ever_seen: bool,
    /// Game time (ms) when ours was last put on screen (VR on, re-created, taken back).
    rendered_at: u32,
    /// When (VIper's clock, ms) Numpad0 was last refused because another script camera had the
    /// screen: a second press soon after forces VR on.
    refused_at: Option<u64>,
    /// A [`deactivate`] that could not take [`FRAME`] is queued for the next run: until it has run,
    /// VR is not turned on again (it would turn that new session off and leave its camera behind).
    pending_off: bool,
}

type Shared = Rc<RefCell<State>>;

// --- State of the per-call update (any thread) -------------------------------------------------------

/// A lock around state that VIper's home thread (actions, timer) and every hook call (any thread)
/// share. Each side holds it for a few command calls (microseconds). Not re-entrant: never take it
/// inside its own closure.
struct Locked<T> {
    busy: AtomicBool,
    /// The thread holding it (0: none), so a thread never waits for itself.
    owner: AtomicU32,
    value: UnsafeCell<T>,
}

// SAFETY: `value` is only reached while `busy` is held; its acquire/release order the accesses.
unsafe impl<T: Send> Sync for Locked<T> {}

impl<T> Locked<T> {
    const fn new(value: T) -> Self {
        Self {
            busy: AtomicBool::new(false),
            owner: AtomicU32::new(0),
            value: UnsafeCell::new(value),
        }
    }

    fn run<R>(&self, thread: u32, f: impl FnOnce(&mut T) -> R) -> R {
        self.owner.store(thread, Ordering::Relaxed);
        // SAFETY: `busy` is held by this thread.
        let r = f(unsafe { &mut *self.value.get() });
        self.owner.store(0, Ordering::Relaxed);
        self.busy.store(false, Ordering::Release);
        r
    }

    /// Runs `f`, or returns `None` at once while another thread holds the lock (hook calls: a
    /// game thread never waits for us).
    fn try_with<R>(&self, thread: u32, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        if self.busy.swap(true, Ordering::Acquire) {
            return None;
        }
        Some(self.run(thread, f))
    }

    /// Runs `f`, waiting while a hook call on another thread holds the lock (home thread only:
    /// actions and timer). `None` if this thread holds it further up its stack (a hook call
    /// re-entered from inside a command, never seen), or after [`LOCK_WAIT_US`] (the holder is
    /// stuck behind something this thread holds, such as the game's script lock): waiting would
    /// never end. Every caller copes with `None` (skips, retries later, or reports busy).
    fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let me = viper_rt::sys::thread_id();
        let mut spins = 0u32;
        let mut since_us = 0u64;
        loop {
            if !self.busy.load(Ordering::Relaxed) && !self.busy.swap(true, Ordering::Acquire) {
                return Some(self.run(me, f));
            }
            if self.owner.load(Ordering::Relaxed) == me {
                return None;
            }
            spins = spins.wrapping_add(1);
            if spins & 63 == 0 {
                let now = viper_rt::sys::now_us();
                if since_us == 0 {
                    since_us = now;
                } else if now.saturating_sub(since_us) > LOCK_WAIT_US {
                    return None;
                }
                viper_rt::sys::sleep_ms(0);
            } else {
                core::hint::spin_loop();
            }
        }
    }
}

/// Set while the camera is shown and the per-call update may turn it. Read without the lock, so a
/// hook call costs one load while VR is off; also keeps hook calls away from the game until VIper
/// has set the mod up (it is only set from an action or the timer).
static LIVE: AtomicBool = AtomicBool::new(false);
/// Hook calls skipped because the home thread held [`FRAME`] (for the report).
static SKIPPED: AtomicU32 = AtomicU32::new(0);
/// The per-call update's state.
static FRAME: Locked<Frame> = Locked::new(Frame::new());

// Log lines owed by the per-call update, written once the lock is released.
const EV_POSE_OPENED: u8 = 1;
const EV_HEADSET_LIVE: u8 = 2;
const EV_HEADSET_LOST: u8 = 4;
const EV_CAMERA_GONE: u8 = 8;
const EV_GAME_OPENED: u8 = 16;

fn log_events(ev: u8) {
    if ev & EV_POSE_OPENED != 0 {
        viper::log!("vr: shared pose block opened");
    }
    if ev & EV_HEADSET_LIVE != 0 {
        viper::log!("vr: headset pose live");
    }
    if ev & EV_HEADSET_LOST != 0 {
        viper::log!("vr: headset pose lost");
    }
    if ev & EV_CAMERA_GONE != 0 {
        viper::log!("vr: the camera is gone; the timer makes a new one");
    }
    if ev & EV_GAME_OPENED != 0 {
        viper::log!("vr: shared game block opened (the VR host is listening)");
    }
}

/// How often one path ran over a report window: count, gaps between runs (microseconds) and how
/// many runs saw the gameplay camera turned since the run before.
#[derive(Clone, Copy)]
struct Rate {
    n: u32,
    gaps: u32,
    sum_us: u64,
    min_us: u64,
    max_us: u64,
    last_us: u64,
    gp_seen: u32,
    gp_changed: u32,
    last_gp: Option<Rotation>,
}

impl Rate {
    const fn new() -> Self {
        Self {
            n: 0,
            gaps: 0,
            sum_us: 0,
            min_us: u64::MAX,
            max_us: 0,
            last_us: 0,
            gp_seen: 0,
            gp_changed: 0,
            last_gp: None,
        }
    }

    /// The next window: counts start over, the last run stays (so its gap to the next counts).
    fn carry(&self) -> Self {
        Self {
            last_us: self.last_us,
            last_gp: self.last_gp,
            ..Self::new()
        }
    }

    fn note(&mut self, now_us: u64, gp: Option<Rotation>) {
        self.n += 1;
        if self.last_us != 0 {
            let gap = now_us.saturating_sub(self.last_us);
            self.gaps += 1;
            self.sum_us += gap;
            self.min_us = self.min_us.min(gap);
            self.max_us = self.max_us.max(gap);
        }
        self.last_us = now_us;
        if let Some(gp) = gp {
            if let Some(p) = self.last_gp {
                self.gp_seen += 1;
                if (p.yaw - gp.yaw).abs() > ROT_EPS || (p.pitch - gp.pitch).abs() > ROT_EPS {
                    self.gp_changed += 1;
                }
            }
            self.last_gp = Some(gp);
        }
    }

    fn describe(&self, secs: f32) -> String {
        let per_s = if secs > 0.0 { self.n as f32 / secs } else { 0.0 };
        if self.gaps == 0 {
            return alloc::format!("{per_s:.1}/s n={} gap_us min/avg/max=-/-/- gp_changed={}/{}", self.n, self.gp_changed, self.gp_seen);
        }
        alloc::format!(
            "{per_s:.1}/s n={} gap_us min/avg/max={}/{}/{} gp_changed={}/{}",
            self.n,
            self.min_us,
            self.sum_us / u64::from(self.gaps),
            self.max_us,
            self.gp_changed,
            self.gp_seen
        )
    }
}

/// The rate report's numbers for one window.
struct Diag {
    since_us: u64,
    /// Hook calls that reached the per-call update, and runs of VIper's timer.
    calls: Rate,
    timer: Rate,
    /// The thread the timer last ran on (VIper's home thread then).
    home_thread: u32,
    home_calls: u32,
    threads: [u32; MAX_THREADS],
    nthreads: usize,
    /// Game time at the previous call: calls that see the same value ran in the same game frame.
    last_game_ms: Option<u32>,
    same_frame: u32,
    new_frames: u32,
    game_ms: u64,
    cost_sum_us: u64,
    cost_max_us: u64,
    gone: u32,
    /// Timer runs that turned the camera (all of them with `every_call` off).
    timer_writes: u32,
}

impl Diag {
    const fn new() -> Self {
        Self {
            since_us: 0,
            calls: Rate::new(),
            timer: Rate::new(),
            home_thread: 0,
            home_calls: 0,
            threads: [0; MAX_THREADS],
            nthreads: 0,
            last_game_ms: None,
            same_frame: 0,
            new_frames: 0,
            game_ms: 0,
            cost_sum_us: 0,
            cost_max_us: 0,
            gone: 0,
            timer_writes: 0,
        }
    }

    fn next_window(&mut self, now_us: u64) {
        *self = Self {
            since_us: now_us,
            calls: self.calls.carry(),
            timer: self.timer.carry(),
            home_thread: self.home_thread,
            last_game_ms: self.last_game_ms,
            ..Self::new()
        };
    }
}

/// What the per-call update needs. Only reached through [`FRAME`].
struct Frame {
    config: Config,
    /// The camera to turn while it is shown (`live`).
    cam: Option<Camera>,
    live: bool,
    applied_fov: f32,
    link: PoseLink,
    game: GameLink,
    center_yaw: f32,
    want_recenter: bool,
    simulate: bool,
    sim: [f32; 3], // yaw, pitch, roll
    /// When the head was last updated (microseconds), for the simulated head's step.
    last_us: u64,
    had_headset: bool,
    /// The head the last update used: 0 none, 1 simulated, 2 headset (for the report).
    head_kind: u8,
    /// Log lines owed (`EV_*`).
    events: u8,
    /// "Camera gone" was logged since VR was switched on (later ones only count in the report).
    gone_logged: bool,
    /// The camera the per-call update found destroyed, for the timer: the game may hand its id to
    /// another script's new camera, so the timer must not take that one for ours.
    lost: Option<Camera>,
    diag: Diag,
}

impl Frame {
    const fn new() -> Self {
        Self {
            config: Config::DEFAULT,
            cam: None,
            live: false,
            applied_fov: 0.0,
            link: PoseLink::new(),
            game: GameLink::new(),
            center_yaw: 0.0,
            want_recenter: true,
            simulate: false,
            sim: [0.0; 3],
            last_us: 0,
            had_headset: false,
            head_kind: 0,
            events: 0,
            gone_logged: false,
            lost: None,
            diag: Diag::new(),
        }
    }

    /// VR was switched on: recenter, and start the report afresh.
    fn start(&mut self, now_us: u64) {
        self.want_recenter = true;
        self.last_us = 0;
        self.gone_logged = false;
        self.lost = None;
        self.diag = Diag::new();
        self.diag.since_us = now_us;
        SKIPPED.store(0, Ordering::Relaxed);
    }

    /// Hands the camera to the per-call update (again). `fov` is the one it was made with.
    fn publish(&mut self, cam: Camera, fov: f32) {
        if self.cam != Some(cam) {
            self.cam = Some(cam);
            self.applied_fov = fov;
        }
        self.live = true;
        LIVE.store(true, Ordering::Release);
    }

    /// Takes the camera away from the per-call update: once this returns, no hook call touches it.
    fn unpublish(&mut self) {
        self.live = false;
        self.cam = None;
        LIVE.store(false, Ordering::Release);
        self.game.stopped();
    }

    /// The head now: the headset if it publishes, else the simulated head when on.
    fn head(&mut self, now_us: u64) -> (Option<[Vec3; 3]>, Option<Pose>) {
        let dt = if self.last_us == 0 { 0.0 } else { (now_us.saturating_sub(self.last_us) as f32 / 1_000_000.0).min(MAX_DT) };
        self.last_us = now_us;
        let pose = self.link.read(now_us / 1000);
        if core::mem::take(&mut self.link.just_opened) {
            self.events |= EV_POSE_OPENED;
        }
        if let Some(p) = pose {
            if !self.had_headset {
                self.had_headset = true;
                self.want_recenter = true;
                self.events |= EV_HEADSET_LIVE;
            }
            self.head_kind = 2;
            return (head_basis(p.orient), Some(p));
        }
        if self.had_headset {
            self.had_headset = false;
            self.events |= EV_HEADSET_LOST;
        }
        if !self.simulate {
            self.head_kind = 0;
            return (None, None);
        }
        self.head_kind = 1;
        let held = |vk: i32| viper::host::async_key_down(vk);
        let step = SIM_SPEED * dt;
        if held(0x64) { self.sim[0] += step; } // Numpad4: left
        if held(0x66) { self.sim[0] -= step; } // Numpad6: right
        if held(0x68) { self.sim[1] += step; } // Numpad8: up
        if held(0x62) { self.sim[1] -= step; } // Numpad2: down
        if held(0x67) { self.sim[2] += step; } // Numpad7: roll
        if held(0x69) { self.sim[2] -= step; } // Numpad9: roll
        self.sim[1] = self.sim[1].clamp(-1.4, 1.4);
        // Same order as a real headset: yaw about +Y, then pitch about +X, then roll about +Z.
        let q = quat_mul(quat_mul(axis_quat(1, self.sim[0]), axis_quat(0, self.sim[1])), axis_quat(2, self.sim[2]));
        (head_basis(q), None)
    }

    /// Turns the camera: body from the gameplay camera (`gp`: the mouse), head on top.
    fn update(&mut self, now_us: u64, gp: Rotation) {
        let Some(cam) = self.cam else { return };
        if !self.live {
            return;
        }
        let cfg = self.config;
        let body_pitch = if cfg.mouse_pitch && gp.pitch.is_finite() { gp.pitch.clamp(-1.4, 1.4) } else { 0.0 };
        let body_yaw = if gp.yaw.is_finite() { gp.yaw } else { 0.0 };
        let (head, pose) = self.head(now_us);
        if let Some(h) = head {
            if self.want_recenter {
                self.want_recenter = false;
                self.center_yaw = heading_of(Vec3::new(h[1].x, h[1].y, 0.0));
            }
        }
        let rot = match head {
            Some(h) => compose(body_yaw, body_pitch, h, self.center_yaw, cfg.invert_roll),
            None => Rotation { pitch: if cfg.mouse_pitch { body_pitch } else { gp.pitch.clamp(-1.4, 1.4) }, roll: 0.0, yaw: body_yaw },
        };
        let turned = rot.pitch.is_finite() && rot.yaw.is_finite() && rot.roll.is_finite();
        if turned {
            if let Err(Error::EntityGone) = cam.set_rotation(rot) {
                // Destroyed under us (a load, another script): stop until the timer makes a new one.
                self.unpublish();
                self.lost = Some(cam);
                self.diag.gone += 1;
                if !self.gone_logged {
                    self.gone_logged = true;
                    self.events |= EV_CAMERA_GONE;
                }
                return;
            }
        }
        // Field of view: the headset's vertical fov when it publishes one.
        let fov = match pose {
            Some(p) if cfg.fov_from_headset && p.flags & FLAG_FOV != 0 => {
                let v = (p.fov_left[2] - p.fov_left[3]).to_degrees();
                if v.is_finite() { v.clamp(MIN_FOV, MAX_FOV) } else { cfg.fov }
            }
            _ => cfg.fov,
        };
        if (self.applied_fov - fov).abs() > 0.05 && cam.set_fov(fov).is_ok() {
            self.applied_fov = fov;
        }
        // For the host: what this call turned the camera with.
        let driven = pose.is_some() && head.is_some() && turned;
        self.game.turned(now_us / 1000, driven, self.link.last_seq, self.applied_fov);
        if core::mem::take(&mut self.game.just_opened) {
            self.events |= EV_GAME_OPENED;
        }
    }

    /// One hook call (any thread), with the lock held. Returns the log lines owed.
    fn on_call(&mut self, now_us: u64, thread: u32) -> u8 {
        if !self.live {
            return 0;
        }
        let d = &mut self.diag;
        if d.nthreads < MAX_THREADS && !d.threads[..d.nthreads].contains(&thread) {
            d.threads[d.nthreads] = thread;
            d.nthreads += 1;
        }
        if thread == d.home_thread {
            d.home_calls += 1;
        }
        if !self.config.every_call {
            // The timer turns the camera (as before): only count the calls.
            self.diag.calls.note(now_us, None);
            return 0;
        }
        let gp = gameplay_rotation();
        let diag = self.config.diag;
        if diag {
            // One more command per call, only for the report: calls in the same game frame.
            let game_ms = game_timer();
            let d = &mut self.diag;
            match d.last_game_ms {
                Some(prev) if prev == game_ms => d.same_frame += 1,
                Some(prev) => {
                    d.new_frames += 1;
                    d.game_ms += u64::from(game_ms.wrapping_sub(prev));
                }
                None => {}
            }
            d.last_game_ms = Some(game_ms);
        }
        // Counted with or without the report: the timer's safety net reads the last call's time.
        self.diag.calls.note(now_us, Some(gp));
        self.update(now_us, gp);
        if diag {
            let cost = viper_rt::sys::now_us().saturating_sub(now_us);
            self.diag.cost_sum_us += cost;
            self.diag.cost_max_us = self.diag.cost_max_us.max(cost);
        }
        core::mem::take(&mut self.events)
    }

    /// One run of VIper's timer (home thread), with the lock held: the report when due, and the
    /// log lines owed.
    fn on_timer(&mut self, now_us: u64, thread: u32, gp: Rotation) -> (Option<String>, u8) {
        self.diag.home_thread = thread;
        self.diag.timer.note(now_us, Some(gp));
        // The timer turns the camera when `every_call` is off, and as a safety net when no hook
        // call did lately (none would if `register!` stopped evaluating its argument per call).
        if !self.config.every_call || now_us.saturating_sub(self.diag.calls.last_us) > FALLBACK_US {
            self.diag.timer_writes += 1;
            self.update(now_us, gp);
        }
        (self.report(now_us, false), core::mem::take(&mut self.events))
    }

    /// The rate report, once every [`DIAG_US`] (then a new window); with `last` (VR being turned
    /// off), now, for the window so far if it is at least [`DIAG_FINAL_MIN_US`] long.
    fn report(&mut self, now_us: u64, last: bool) -> Option<String> {
        let span = now_us.saturating_sub(self.diag.since_us);
        if !self.config.diag || span < if last { DIAG_FINAL_MIN_US } else { DIAG_US } {
            return None;
        }
        let secs = span as f32 / 1_000_000.0;
        let d = &self.diag;
        let ms_per_frame = if d.new_frames > 0 { d.game_ms as f32 / d.new_frames as f32 } else { 0.0 };
        let cost_avg = d.cost_sum_us.checked_div(u64::from(d.calls.n)).unwrap_or(0);
        let head = match self.head_kind {
            2 => "headset",
            1 => "simulated",
            _ => "none",
        };
        let line = alloc::format!(
            "vr diag {secs:.1}s{} rotation_by={} | calls {} threads={} on_home={} skipped={} same_frame={} game_ms/frame={ms_per_frame:.1} cost_us avg/max={cost_avg}/{} gone={} | timer {} timer_writes={} | head={head}",
            if last { " (vr off)" } else { "" },
            if self.config.every_call { "every_call" } else { "timer" },
            d.calls.describe(secs),
            d.nthreads,
            d.home_calls,
            SKIPPED.swap(0, Ordering::Relaxed),
            d.same_frame,
            d.cost_max_us,
            d.gone,
            d.timer.describe(secs),
            d.timer_writes,
        );
        self.diag.next_window(now_us);
        Some(line)
    }
}

/// The gameplay camera's rotation (radians), from its command: what `Game::gameplay_camera` reads,
/// without a `Game` (and without its position and fov, which aren't used).
fn gameplay_rotation() -> Rotation {
    let mut a = Args::new();
    a.u32(ROT_ORDER);
    // SAFETY: GET_GAMEPLAY_CAM_ROT is `(i32 order) -> Vec3` (two result slots); called inside the
    // hook, after VIper set the mod up (from the timer, or with LIVE set).
    let v = unsafe { raw::call(&cmd::GET_GAMEPLAY_CAM_ROT, &a, 2) }.vec3();
    Rotation { pitch: v.x, roll: v.y, yaw: v.z }
}

/// Milliseconds of game time (`viper::commands::game_timer` without a `Game`). It moves once per
/// game frame, so two hook calls that read the same value ran in the same frame.
fn game_timer() -> u32 {
    // SAFETY: GET_GAME_TIMER is `() -> i32`; called inside the hook, after VIper set the mod up
    // (from an action or the timer, or with LIVE set).
    unsafe { raw::call(&cmd::GET_GAME_TIMER, &Args::new(), 1) }.u32()
}

/// [`FRAME`] could not be taken in time (a hook call that holds it is stuck): nothing changed. Says
/// so on screen, as the other refusals do (VIper's own text for `Error::Busy` blames another mod).
fn busy(g: &Game<'_>) -> Error {
    let _ = g.notify("VR: ocupado, pulsa otra vez");
    Error::Refused("la camara VR estaba ocupada; nada ha cambiado")
}

/// Runs on every call of VIper's hook entry (see `register!` above), on whatever worker thread the
/// game ran the cheat-input job, before VIper's dispatcher. Never waits: while the home thread
/// holds [`FRAME`], this call is skipped (counted in the report).
fn on_hook_call() {
    if !LIVE.load(Ordering::Acquire) {
        return;
    }
    let now_us = viper_rt::sys::now_us();
    let thread = viper_rt::sys::thread_id();
    match FRAME.try_with(thread, |f| f.on_call(now_us, thread)) {
        Some(events) => log_events(events),
        None => {
            SKIPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

// --- Registration and actions ----------------------------------------------------------------------

#[cfg_attr(test, allow(dead_code))]
fn register(m: &mut Mod) {
    m.author("Axel").description("VR: camara en primera persona que sigue la cabeza (Numpad0)");
    let config = Config::from_mod(m);
    // The settings in effect (viper.toml's `[mod]` wins over viper_vr.toml; a value that doesn't
    // read is the default), so a test log says what was tested.
    viper::log!(
        "vr: settings fov={} fov_from_headset={} mouse_pitch={} invert_roll={} foot={}/{} veh={}/{} near_clip={} every_call={} diag={} hide_body={}",
        config.fov,
        config.fov_from_headset,
        config.mouse_pitch,
        config.invert_roll,
        config.foot_height,
        config.foot_forward,
        config.veh_height,
        config.veh_forward,
        config.near_clip,
        config.every_call,
        config.diag,
        config.hide_body
    );
    let _ = FRAME.with(|f| f.config = config);
    let shared: Shared = Rc::new(RefCell::new(State {
        config,
        enabled: false,
        paused_for_cutscene: false,
        cam: None,
        tick: None,
        attached: None,
        hidden: None,
        seen_on_screen: false,
        ever_seen: false,
        rendered_at: 0,
        refused_at: None,
        pending_off: false,
    }));

    let s = shared.clone();
    m.action("toggle", Key::Numpad0, move |g| toggle(g, &s));
    m.action("recenter", Key::Numpad5, |g| {
        FRAME.with(|f| f.want_recenter = true).ok_or_else(|| busy(g))?;
        g.notify("VR: recentrado")
    });
    m.action("simulate", Chord::new(Key::Numpad5).ctrl(), |g| {
        let on = FRAME
            .with(|f| {
                f.simulate = !f.simulate;
                f.sim = [0.0; 3];
                f.want_recenter = true;
                f.simulate
            })
            .ok_or_else(|| busy(g))?;
        g.notify(if on {
            "VR: cabeza simulada ON (Num 4/6 girar, 8/2 arriba/abajo, 7/9 inclinar)"
        } else {
            "VR: cabeza simulada OFF"
        })
    });

    let s = shared.clone();
    m.on_game_event(move |g, ev| {
        if let GameEvent::PlayerDied = ev {
            if s.borrow().enabled {
                deactivate(g, &s, false);
                viper::log!("vr: player died, camera released");
            }
        }
        Ok(())
    });

    // A copy of this mod stopped without its unload hooks (a hot reload that had to cut it off)
    // may have left the player invisible, and nothing else would ever show it again. (Right after
    // a clean reload the alpha may also still read 0 for a frame: the old copy's reset shows from
    // the next frame. Resetting again is harmless; the log line names no cause.)
    m.on_start(|g| {
        let me = g.player()?;
        let body = me.entity();
        if matches!(body.alpha(), Ok(0)) {
            body.reset_alpha()?;
            viper::log!("vr: the player's alpha read 0 when the mod started; reset");
        }
        Ok(())
    });

    let s = shared.clone();
    m.on_unload(move |g| {
        deactivate(g, &s, true);
        Ok(())
    });
}

fn toggle(g: &Game<'_>, shared: &Shared) -> Result<()> {
    if shared.borrow().enabled {
        deactivate(g, shared, false);
        return g.notify("VR: OFF");
    }
    // Refusals say why on screen too: VIper only logs a failed action.
    if shared.borrow().pending_off {
        let _ = g.notify("VR: apagandose, pulsa otra vez en un momento");
        return Err(Error::Refused("la VR aun se esta apagando"));
    }
    if g.cutscene_active() {
        let _ = g.notify("VR: no se puede durante una cinematica");
        return Err(Error::Refused("no se puede durante una cinematica"));
    }
    if g.player()?.death_state().is_ok_and(|d| d.is_dead()) {
        let _ = g.notify("VR: espera a reaparecer");
        return Err(Error::Refused("el jugador esta muerto"));
    }
    if g.cameras_rendering() {
        let now = g.now_ms();
        let second = {
            let mut st = shared.borrow_mut();
            let second = st.refused_at.is_some_and(|t| now.saturating_sub(t) <= FORCE_WINDOW_MS);
            st.refused_at = if second { None } else { Some(now) };
            second
        };
        if !second {
            // Forcing takes the screen from a mission's or a shop's own shot: the hint says when to.
            let _ = g.notify("VR: hay otra camara activa (escena o tienda). Si no hay ninguna, pulsa Numpad0 otra vez para forzar");
            return Err(Error::Refused("otra camara de script esta activa"));
        }
        // A second press soon after: switch script cameras off (a mission's shot, or a camera left
        // frozen on screen by a copy of this mod stopped without its unload) and turn VR on.
        let _ = g.stop_rendering_cameras(0);
        viper::log!("vr: second Numpad0: script cameras switched off to turn VR on");
    }
    shared.borrow_mut().refused_at = None;
    let cam = create_camera(g, shared)?;
    if let Err(e) = g.render_cameras(&cam, 0) {
        cam.destroy();
        return Err(e);
    }
    let cfg = shared.borrow().config;
    let now_us = viper_rt::sys::now_us();
    let Some(headset) = FRAME.with(|f| {
        f.start(now_us);
        f.publish(cam, cfg.fov);
        f.link.read(now_us / 1000).is_some()
    }) else {
        release(g, cam);
        return Err(busy(g));
    };
    let shown_at = game_timer();
    {
        let mut st = shared.borrow_mut();
        st.enabled = true;
        st.paused_for_cutscene = false;
        st.cam = Some(cam);
        st.seen_on_screen = false;
        st.rendered_at = shown_at;
        if let Some(t) = st.tick.take() {
            g.cancel(t);
        }
    }
    let s = shared.clone();
    let task = g.every(1, move |g| tick(g, &s));
    shared.borrow_mut().tick = Some(task);
    hide_player(g, shared);
    viper::log!(
        "vr: enabled (rotation written {}; rate report {}; body {})",
        if cfg.every_call { "on every hook call, any thread" } else { "by the timer only" },
        if cfg.diag { "every 30 s and when VR goes off" } else { "off" },
        if cfg.hide_body { "hidden" } else { "shown" }
    );
    g.notify(if headset {
        "VR: ON (gafas detectadas). Numpad5 = recentrar"
    } else {
        "VR: ON sin gafas. Ctrl+Numpad5 = cabeza simulada"
    })
}

fn create_camera(g: &Game<'_>, shared: &Shared) -> Result<Camera> {
    let me = g.player()?;
    let cfg = shared.borrow().config;
    let in_vehicle = me.vehicle()?.is_some();
    let offset = cfg.offset_for(in_vehicle);
    let gp = g.gameplay_camera();
    let cam = g.create_camera(me.position()? + Vec3::new(0.0, 0.0, offset.z), Rotation { pitch: 0.0, roll: 0.0, yaw: gp.rotation.yaw }, cfg.fov)?;
    let _ = cam.set_clip(cfg.near_clip, g.rendered_clip().1.max(MIN_FAR_CLIP));
    if let Err(e) = cam.attach_to(&me.entity(), offset) {
        cam.destroy();
        return Err(e);
    }
    shared.borrow_mut().attached = Some((me.entity().address(), me.entity().slot(), in_vehicle));
    Ok(cam)
}

fn release(g: &Game<'_>, cam: Camera) {
    let _ = g.stop_rendering_cameras(0);
    cam.destroy();
}

/// Draws the player's ped invisible (`hide_body`), and keeps it so: the game may reset the alpha
/// (a respawn, a cutscene, another character), so the timer calls this every run. If the player is
/// now another ped, the one hidden before is shown again first.
fn hide_player(g: &Game<'_>, shared: &Shared) {
    if !shared.borrow().config.hide_body {
        return;
    }
    let Ok(me) = g.player() else { return };
    let body = me.entity();
    let Ok(h) = body.handle() else { return };
    let before = shared.borrow().hidden;
    if before != Some(h) {
        if let Some(old) = before {
            show_ped(g, old);
        }
        shared.borrow_mut().hidden = Some(h);
    }
    if !matches!(body.alpha(), Ok(0)) {
        let _ = body.set_alpha(0);
    }
}

/// Shows the ped hidden by [`hide_player`] again, if any.
fn show_player(g: &Game<'_>, shared: &Shared) {
    let hidden = shared.borrow_mut().hidden.take();
    if let Some(h) = hidden {
        show_ped(g, h);
    }
}

fn show_ped(g: &Game<'_>, h: ScriptHandle) {
    if let Some(p) = g.ped_from_handle(h) {
        let _ = p.entity().reset_alpha();
    }
}

/// Turns VR off: the camera goes and the body shows. `unloading`: called from `on_unload`, after
/// which no timer of this copy ever runs, so nothing may be left for later.
fn deactivate(g: &Game<'_>, shared: &Shared, unloading: bool) {
    // From here on no hook call starts turning the camera.
    LIVE.store(false, Ordering::Release);
    // A queued retry (`pending_off`) still owes the session's last report.
    let was_on = {
        let st = shared.borrow();
        st.enabled || st.pending_off
    };
    let now_us = viper_rt::sys::now_us();
    let mut keep_cam = false;
    // Take the camera away from the per-call update (this waits for one in flight on another
    // thread), so no hook call touches it once it is destroyed; and the last rate report.
    match FRAME.with(|f| {
        let line = if was_on { f.report(now_us, true) } else { None };
        f.unpublish();
        (line, f.lost.take())
    }) {
        Some((line, lost)) => {
            if let Some(lost) = lost {
                forget_camera(shared, lost);
            }
            if let Some(line) = line {
                viper::log!("{line}");
            }
        }
        None if !unloading => {
            // A hook call that holds the camera is stuck, or is this thread's own further up the
            // stack: the timer stops, and the camera goes on the next run, once that one is over.
            // Until then VR is not turned on again (`pending_off`).
            {
                let mut st = shared.borrow_mut();
                st.enabled = false;
                st.pending_off = true;
            }
            let s = shared.clone();
            g.after(1, move |g| {
                deactivate(g, &s, false);
                Ok(())
            });
            return;
        }
        None => {
            // No later run would come, and the hook call that holds the camera may be between a
            // command's DOES_CAM_EXIST check and the command itself: switch script cameras off and
            // show the body now, but leave the camera in place rather than destroy it under that
            // call (one camera, not shown, stays in the game).
            viper::log!("vr: unloading while a hook call holds the camera; view switched off, camera left");
            keep_cam = true;
        }
    }
    let (cam, tick) = {
        let mut st = shared.borrow_mut();
        st.enabled = false;
        st.pending_off = false;
        st.paused_for_cutscene = false;
        st.attached = None;
        (st.cam.take(), st.tick.take())
    };
    if let Some(t) = tick {
        g.cancel(t);
    }
    if let Some(cam) = cam {
        if keep_cam {
            let _ = g.stop_rendering_cameras(0);
        } else {
            release(g, cam);
        }
    }
    show_player(g, shared);
}

/// Forgets `lost` if it is our camera: the per-call update found it destroyed, and a camera with
/// its id may now be another script's, which we must neither turn, show nor destroy.
fn forget_camera(shared: &Shared, lost: Camera) {
    let mut st = shared.borrow_mut();
    if st.cam == Some(lost) {
        st.cam = None;
        st.attached = None;
    }
}

/// VIper's timer, on its home thread: everything but turning the camera (unless `every_call` is
/// off), plus the rate report. Never returns an error: that would stop it for good.
fn tick(g: &Game<'_>, shared: &Shared) -> Result<Flow> {
    if !shared.borrow().enabled {
        return Ok(Flow::Stop);
    }
    if let Some(lost) = FRAME.with(|f| f.lost.take()).flatten() {
        forget_camera(shared, lost);
    }
    if g.cutscene_active() {
        if shared.borrow().paused_for_cutscene {
            return Ok(Flow::Continue);
        }
        let Some(lost) = FRAME.with(|f| {
            f.unpublish();
            f.lost.take()
        }) else {
            return Ok(Flow::Continue);
        };
        if let Some(lost) = lost {
            forget_camera(shared, lost);
        }
        let cam = {
            let mut st = shared.borrow_mut();
            st.paused_for_cutscene = true;
            st.attached = None;
            st.cam.take()
        };
        if let Some(cam) = cam {
            release(g, cam);
            viper::log!("vr: paused for cutscene");
        }
        show_player(g, shared);
        return Ok(Flow::Continue);
    }
    let Ok(me) = g.player() else { return Ok(Flow::Continue) };
    if me.death_state().is_ok_and(|d| d.is_dead()) {
        deactivate(g, shared, false);
        return Ok(Flow::Stop);
    }

    // (Re)create the camera after a cutscene or if something destroyed it. While no camera of ours
    // is on screen, the body is shown.
    let cam = match shared.borrow().cam {
        Some(c) if c.exists() => Some(c),
        _ => None,
    };
    let mut fresh = false;
    let cam = match cam {
        Some(c) => c,
        None => {
            if g.cameras_rendering() {
                // Another script's camera is on screen: the player shows in it.
                show_player(g, shared);
                return Ok(Flow::Continue);
            }
            let Ok(c) = create_camera(g, shared) else {
                show_player(g, shared);
                return Ok(Flow::Continue);
            };
            if g.render_cameras(&c, 0).is_err() {
                c.destroy();
                show_player(g, shared);
                return Ok(Flow::Continue);
            }
            fresh = true;
            let shown_at = game_timer();
            let mut st = shared.borrow_mut();
            st.cam = Some(c);
            st.seen_on_screen = false;
            st.rendered_at = shown_at;
            if st.paused_for_cutscene {
                st.paused_for_cutscene = false;
                viper::log!("vr: resumed after cutscene");
            }
            c
        }
    };

    let cfg = shared.borrow().config;
    let in_vehicle = me.vehicle().ok().flatten().is_some();
    let key = (me.entity().address(), me.entity().slot(), in_vehicle);
    if shared.borrow().attached != Some(key) {
        let _ = cam.attach_to(&me.entity(), cfg.offset_for(in_vehicle));
        shared.borrow_mut().attached = Some(key);
    }

    // Script cameras switched off under ours (another script ended its shot, which takes the screen
    // from every script camera): ours takes the screen back, with the per-call update held off
    // meanwhile. Logged only when ours had been seen on screen, so a script that keeps switching
    // them off doesn't fill the log. Not a camera a hook call found destroyed since this run began
    // (its id may be another script's now).
    if !g.cameras_rendering()
        && FRAME
            .with(|f| (f.lost != Some(cam)).then(|| g.render_cameras(&cam, 0)))
            .flatten()
            .is_some_and(|r| r.is_ok())
    {
        let shown_at = game_timer();
        let mut st = shared.borrow_mut();
        if st.seen_on_screen {
            viper::log!("vr: script cameras were switched off; the VR camera takes the screen back");
        }
        st.seen_on_screen = false;
        st.rendered_at = shown_at;
    }
    // The body is hidden only while ours is the camera on screen: when another script's camera has
    // the screen (a shop, a mission shot), the player shows in it, and is hidden again once ours is
    // back. Right after ours was put on screen, "not rendering" may be the report's lag; once the
    // game has shown it reports our cameras, it is trusted after SCREEN_GRACE_MS even if no run saw
    // ours on screen in between (a mission shot that starts right after ours took the screen back).
    let rendering = cam.is_rendering();
    let settled = game_timer().wrapping_sub(shared.borrow().rendered_at) > SCREEN_GRACE_MS;
    let (lost_screen, first_seen) = {
        let mut st = shared.borrow_mut();
        let first_seen = rendering && !st.ever_seen;
        st.ever_seen |= rendering;
        // Only a report taken SCREEN_GRACE_MS after ours was put on screen counts as "seen": one
        // taken sooner may still describe the frames before (ours, just before another script
        // switched script cameras off), and the next run's lagged "not rendering" would then show
        // the body inside the head.
        st.seen_on_screen |= rendering && settled;
        (!rendering && (st.seen_on_screen || (st.ever_seen && settled)), first_seen)
    };
    if first_seen {
        viper::log!("vr: the game reports the VR camera on screen");
    }
    if lost_screen {
        show_player(g, shared);
    } else {
        hide_player(g, shared);
    }

    // Hand the camera to the per-call update (again, if it found it gone), count this run, and
    // turn the camera here only when `every_call` is off.
    let now_us = viper_rt::sys::now_us();
    let thread = viper_rt::sys::thread_id();
    let gp = gameplay_rotation();
    let Some((report, events)) = FRAME.with(|f| {
        if fresh {
            // A new camera, made with `cfg.fov`: the game may give it the id of the one that is
            // gone, so the fov applied to that one must not carry over, and that id, ours again,
            // must not be forgotten as lost.
            f.cam = None;
            f.lost = None;
        }
        // Unless a hook call found it destroyed since this run began: the next run sees to that.
        if f.lost != Some(cam) {
            f.publish(cam, cfg.fov);
        }
        f.on_timer(now_us, thread, gp)
    }) else {
        return Ok(Flow::Continue);
    };
    log_events(events);
    if let Some(line) = report {
        viper::log!("{line}");
    }
    Ok(Flow::Continue)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn identity_head_looks_ahead() {
        let h = head_basis([0.0, 0.0, 0.0, 1.0]).unwrap();
        assert!(close(h[1].y, 1.0) && close(h[0].x, 1.0) && close(h[2].z, 1.0));
        let r = compose(0.0, 0.0, h, 0.0, false);
        assert!(close(r.yaw, 0.0) && close(r.pitch, 0.0) && close(r.roll, 0.0));
    }

    #[test]
    fn head_yaw_left_adds_to_body() {
        let h = head_basis(axis_quat(1, 0.5)).unwrap();
        let r = compose(1.0, 0.0, h, 0.0, false);
        assert!(close(r.yaw, 1.5), "{r:?}");
    }

    #[test]
    fn head_pitch_up() {
        let h = head_basis(axis_quat(0, 0.3)).unwrap();
        let r = compose(2.0, 0.0, h, 0.0, false);
        assert!(close(r.pitch, 0.3) && close(r.yaw, 2.0), "{r:?}");
    }

    #[test]
    fn recenter_removes_head_yaw() {
        let h = head_basis(axis_quat(1, 0.7)).unwrap();
        let c = heading_of(Vec3::new(h[1].x, h[1].y, 0.0));
        let r = compose(0.2, 0.0, h, c, false);
        assert!(close(r.yaw, 0.2), "{r:?}");
    }

    #[test]
    fn rate_counts_gaps_and_turns() {
        let rot = |yaw: f32| Rotation { pitch: 0.0, roll: 0.0, yaw };
        let mut r = Rate::new();
        r.note(1_000_000, Some(rot(0.0)));
        r.note(1_033_000, Some(rot(0.0)));
        r.note(1_100_000, Some(rot(0.5)));
        assert_eq!((r.n, r.gaps, r.min_us, r.max_us, r.sum_us), (3, 2, 33_000, 67_000, 100_000));
        assert_eq!((r.gp_seen, r.gp_changed), (2, 1));
        let next = r.carry();
        assert_eq!((next.n, next.last_us, next.min_us), (0, 1_100_000, u64::MAX));
        assert!(r.describe(1.0).starts_with("3.0/s n=3 gap_us min/avg/max=33000/50000/67000 gp_changed=1/2"), "{}", r.describe(1.0));
    }

    #[test]
    fn report_every_window() {
        let rot = |yaw: f32| Rotation { pitch: 0.0, roll: 0.0, yaw };
        let mut f = Frame::new();
        f.start(10_000_000);
        // 30 s of calls, one every 33 333 us.
        for i in 0..900u64 {
            f.diag.calls.note(10_000_000 + i * 33_333, Some(rot(i as f32 * 0.01)));
        }
        f.diag.timer.note(10_100_000, Some(rot(0.0)));
        f.diag.timer.note(10_700_000, Some(rot(1.0)));
        assert!(f.report(39_999_999, false).is_none());
        let line = f.report(40_000_000, false).unwrap();
        assert!(line.starts_with("vr diag 30.0s rotation_by=every_call | calls 30.0/s n=900 gap_us min/avg/max=33333/33333/33333 gp_changed=899/899"), "{line}");
        assert!(line.contains("| timer 0.1/s n=2 gap_us min/avg/max=600000/600000/600000 gp_changed=1/1"), "{line}");
        // A new window: counts start over, the last samples stay.
        assert_eq!((f.diag.calls.n, f.diag.since_us, f.diag.calls.last_us), (0, 40_000_000, 10_000_000 + 899 * 33_333));
        std::println!("{line}");
    }

    #[test]
    fn last_report_when_vr_goes_off() {
        let rot = |yaw: f32| Rotation { pitch: 0.0, roll: 0.0, yaw };
        let mut f = Frame::new();
        f.start(10_000_000);
        for i in 0..60u64 {
            f.diag.calls.note(10_000_000 + i * 33_333, Some(rot(0.0)));
        }
        // Too short a window: nothing.
        assert!(f.report(10_999_999, true).is_none());
        let line = f.report(12_000_000, true).unwrap();
        assert!(line.starts_with("vr diag 2.0s (vr off) rotation_by=every_call | calls 30.0/s n=60"), "{line}");
        // Off in the settings: never.
        let mut g = Frame::new();
        g.config.diag = false;
        g.start(10_000_000);
        assert!(g.report(50_000_000, true).is_none() && g.report(50_000_000, false).is_none());
    }
}
