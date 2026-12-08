//! The shared memory blocks between this DLL and the game-side mod (`viper_vr.dll`), both
//! made here (see PROTOCOLO_POSE.md):
//!
//! - `Local\ViperVrPose` ("VRP1", 128 bytes): the head pose, written here, read by the mod;
//! - `Local\ViperVrGame` ("VRG1", 64 bytes): what the mod did with it, written by the mod on every
//!   hook call that turns its camera, read here at every `Present`.
//!
//! - `Local\ViperVrHands` ("VRH1", 128 bytes): where the two controllers are, written here every
//!   headset frame, read by the mod (0.7.1 or later) to put the player's hands there.
//!
//! All use a sequence lock: the writer makes `seq` odd, writes, makes it even.

use std::sync::atomic::{fence, AtomicUsize, Ordering};

use windows::core::w;
use windows::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, FILE_MAP_ALL_ACCESS, PAGE_READWRITE,
};

pub(crate) const POSE_MAGIC: u32 = 0x3150_5256; // "VRP1"
pub(crate) const POSE_SIZE: usize = 128;
pub(crate) const GAME_MAGIC: u32 = 0x3147_5256; // "VRG1"
pub(crate) const GAME_SIZE: usize = 64;

pub(crate) const HANDS_MAGIC: u32 = 0x3148_5256; // "VRH1"
pub(crate) const HANDS_SIZE: usize = 128;
/// VRH1 flags of one hand (the right hand's are shifted left by 8).
pub(crate) const HAND_ORIENTATION: u32 = 1;
pub(crate) const HAND_POSITION: u32 = 1 << 1;
/// The controller is seen right now (else the runtime is guessing where it is).
pub(crate) const HAND_TRACKED: u32 = 1 << 2;

pub(crate) const FLAG_ORIENTATION: u32 = 1;
pub(crate) const FLAG_POSITION: u32 = 1 << 1;
pub(crate) const FLAG_FOV: u32 = 1 << 3;

/// VRG1 flags: the mod's camera is on screen and was turned with a headset pose on this call.
pub(crate) const GAME_HEAD_DRIVEN: u32 = 1;
/// The mod asks for the aim (the pad's left trigger): on foot, the stick to a side or back.
pub(crate) const GAME_STRAFE: u32 = 1 << 1;

static POSE: AtomicUsize = AtomicUsize::new(0);
static GAME: AtomicUsize = AtomicUsize::new(0);
static HANDS: AtomicUsize = AtomicUsize::new(0);

unsafe fn map(name: windows::core::PCWSTR, size: usize) -> usize {
    let Ok(h) = CreateFileMappingW(
        INVALID_HANDLE_VALUE,
        None,
        PAGE_READWRITE,
        0,
        size as u32,
        name,
    ) else {
        return 0;
    };
    // The handle is kept for the life of the process: the block must outlive every reader.
    MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, size).Value as usize
}

/// Makes both blocks (once). Returns whether both are there.
pub(crate) fn create() -> bool {
    if POSE.load(Ordering::Acquire) != 0 && GAME.load(Ordering::Acquire) != 0 {
        return true;
    }
    // SAFETY: named page-file mappings of the sizes given; a fresh mapping is zero-filled.
    unsafe {
        if POSE.load(Ordering::Acquire) == 0 {
            let p = map(w!("Local\\ViperVrPose"), POSE_SIZE);
            if p != 0 {
                wr32(p, 4, 1);
                wr32(p, 0, POSE_MAGIC);
                POSE.store(p, Ordering::Release);
            }
        }
        if GAME.load(Ordering::Acquire) == 0 {
            let g = map(w!("Local\\ViperVrGame"), GAME_SIZE);
            if g != 0 {
                wr32(g, 4, 1);
                wr32(g, 0, GAME_MAGIC);
                GAME.store(g, Ordering::Release);
            }
        }
        // The hands' block is an extra: the head works without it.
        if HANDS.load(Ordering::Acquire) == 0 {
            let h = map(w!("Local\\ViperVrHands"), HANDS_SIZE);
            if h != 0 {
                wr32(h, 4, 1);
                wr32(h, 0, HANDS_MAGIC);
                HANDS.store(h, Ordering::Release);
            }
        }
    }
    POSE.load(Ordering::Acquire) != 0 && GAME.load(Ordering::Acquire) != 0
}

unsafe fn wr32(base: usize, off: usize, v: u32) {
    std::ptr::write_volatile((base + off) as *mut u32, v);
}

unsafe fn rd32(base: usize, off: usize) -> u32 {
    std::ptr::read_volatile((base + off) as *const u32)
}

pub(crate) struct PoseSample {
    pub flags: u32,
    pub time_us: u64,
    pub orient: [f32; 4],
    pub pos: [f32; 3],
    pub ipd: f32,
    /// The field of view the game should draw with (angleLeft, angleRight, angleUp, angleDown).
    pub fov: [f32; 4],
    pub frame: u32,
}

/// Publishes a head pose (one writer: the XR thread). Returns its sequence number (even, never
/// 0), or 0 when the block is not there.
pub(crate) fn publish_pose(s: &PoseSample) -> u32 {
    let p = POSE.load(Ordering::Acquire);
    if p == 0 {
        return 0;
    }
    // SAFETY: our own mapping of POSE_SIZE bytes; offsets as in PROTOCOLO_POSE.md.
    unsafe {
        let mut seq = rd32(p, 8).wrapping_add(1) | 1;
        if seq == u32::MAX {
            seq = 1; // the even number after it would be 0, which means "none"
        }
        wr32(p, 8, seq);
        fence(Ordering::SeqCst);
        wr32(p, 12, s.flags);
        std::ptr::write_volatile((p + 16) as *mut u64, s.time_us);
        for (i, v) in s.orient.iter().enumerate() {
            wr32(p, 24 + 4 * i, v.to_bits());
        }
        for (i, v) in s.pos.iter().enumerate() {
            wr32(p, 40 + 4 * i, v.to_bits());
        }
        wr32(p, 52, s.ipd.to_bits());
        for (i, v) in s.fov.iter().enumerate() {
            wr32(p, 56 + 4 * i, v.to_bits());
            wr32(p, 72 + 4 * i, v.to_bits());
        }
        wr32(p, 88, 0);
        wr32(p, 92, s.frame);
        fence(Ordering::SeqCst);
        wr32(p, 8, seq.wrapping_add(1));
        seq.wrapping_add(1)
    }
}

/// Marks the pose as no longer valid (the headset went away): the mod falls back at once.
pub(crate) fn unpublish_pose() {
    let p = POSE.load(Ordering::Acquire);
    if p == 0 {
        return;
    }
    // SAFETY: as in `publish_pose`.
    unsafe {
        let seq = rd32(p, 8).wrapping_add(1) | 1;
        wr32(p, 8, seq);
        fence(Ordering::SeqCst);
        wr32(p, 12, 0);
        fence(Ordering::SeqCst);
        wr32(p, 8, seq.wrapping_add(1));
    }
}

/// One controller, in the same space as the head (OpenXR LOCAL).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Hand {
    /// `HAND_*` bits.
    pub flags: u32,
    /// The grip pose: orientation (x, y, z, w) and position (metres).
    pub orient: [f32; 4],
    pub pos: [f32; 3],
    /// The index trigger and the grip, 0 to 1.
    pub trigger: f32,
    pub grip: f32,
}

/// Publishes both hands (left, right) for the mod (one writer: the XR thread). `head_seq`: the
/// sequence number of the head pose published in the same headset frame.
pub(crate) fn publish_hands(hands: &[Hand; 2], time_us: u64, head_seq: u32, frame: u32) {
    let p = HANDS.load(Ordering::Acquire);
    if p == 0 {
        return;
    }
    // SAFETY: our own mapping of HANDS_SIZE bytes; offsets as in PROTOCOLO_POSE.md.
    unsafe {
        let mut seq = rd32(p, 8).wrapping_add(1) | 1;
        if seq == u32::MAX {
            seq = 1;
        }
        wr32(p, 8, seq);
        fence(Ordering::SeqCst);
        wr32(
            p,
            12,
            (hands[0].flags & 0xFF) | ((hands[1].flags & 0xFF) << 8),
        );
        std::ptr::write_volatile((p + 16) as *mut u64, time_us);
        wr32(p, 24, head_seq);
        wr32(p, 28, frame);
        for (i, h) in hands.iter().enumerate() {
            let at = 32 + 40 * i;
            for (k, v) in h.orient.iter().enumerate() {
                wr32(p, at + 4 * k, v.to_bits());
            }
            for (k, v) in h.pos.iter().enumerate() {
                wr32(p, at + 16 + 4 * k, v.to_bits());
            }
            wr32(p, at + 28, h.trigger.to_bits());
            wr32(p, at + 32, h.grip.to_bits());
            wr32(p, at + 36, 0);
        }
        fence(Ordering::SeqCst);
        wr32(p, 8, seq.wrapping_add(1));
    }
}

/// Marks the hands as gone (no controllers, or the headset went away).
pub(crate) fn unpublish_hands() {
    let p = HANDS.load(Ordering::Acquire);
    if p == 0 {
        return;
    }
    // SAFETY: as in `publish_hands`.
    unsafe {
        let seq = rd32(p, 8).wrapping_add(1) | 1;
        wr32(p, 8, seq);
        fence(Ordering::SeqCst);
        wr32(p, 12, 0);
        fence(Ordering::SeqCst);
        wr32(p, 8, seq.wrapping_add(1));
    }
}

/// What the mod last wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct GameState {
    pub flags: u32,
    /// The VRP1 sequence number of the pose last written to the game camera (0: none).
    pub applied_seq: u32,
    /// Counts the hook calls that turned the camera.
    pub calls: u32,
    pub fov_deg: f32,
}

/// The mod's block, if it has written a consistent state.
pub(crate) fn game_state() -> Option<GameState> {
    let g = GAME.load(Ordering::Acquire);
    if g == 0 {
        return None;
    }
    // SAFETY: our own mapping of GAME_SIZE bytes.
    unsafe {
        for _ in 0..4 {
            let s1 = rd32(g, 8);
            if s1 & 1 == 1 {
                std::hint::spin_loop();
                continue;
            }
            fence(Ordering::SeqCst);
            let st = GameState {
                flags: rd32(g, 12),
                applied_seq: rd32(g, 16),
                calls: rd32(g, 20),
                fov_deg: f32::from_bits(rd32(g, 24)),
            };
            fence(Ordering::SeqCst);
            if rd32(g, 8) == s1 {
                return Some(st);
            }
        }
    }
    None
}
