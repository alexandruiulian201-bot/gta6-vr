//! The player's arms after the animation: the hands go where the VR controllers are.
//!
//! The game function at [`POSE_RVA`] (found by v0.6.9's bone watch) writes a skeleton's bones from
//! the animation: for each bone the transform relative to its parent (the "locals", at the start
//! of the bone buffer) and the transform in the skeleton's own space (the "objects", after the
//! locals and one root entry). Its first argument is the skeleton (`crSkeleton`: bone buffer at
//! +0, skeleton data at +0x18, active bones at +0x1D8). Its entry is detoured: the original runs,
//! then, for the player's skeleton only, each arm with a goal is bent (shoulder and elbow, see
//! [`solve`]) so the hand bone lands on the goal: the upper arm and everything below it turn
//! around the shoulder, the forearm and everything below it around the elbow, in the objects; the
//! two bones' locals are rewritten to match. (v0.7.0 showed that what is written here is drawn.)
//! Then the hand (and everything below it) turns around the wrist so that its fingers and its
//! thumb point where the controller says ([`hand_axes`], [`frame_turn`]; 0.9.0). And the bones
//! that hang beside the upper arm from its parent (the shoulder's helpers, which the game
//! places by the arm it animated) take a part of the upper arm's turn around the shoulder, by
//! where they are ([`shoulder_weight`]; 0.9.5. 0.9.1 turned them all the way and dented the
//! collar; 0.9.2 to 0.9.4 left them and the sleeve hung).
//!
//! A ped's clothes bring bones of their own (0.9.2 log: 9 sub-skeletons, 560 bones the body's
//! and 262 the clothes', one sub-skeleton each: the shirt, the trousers, rings round the arms,
//! a watch...). The skeleton data's parent table does not have them, but their local entries
//! are told from bones of the body (0.9.4 log: [`parents_by_local`]), and the game places them
//! before this detour, by the arm it animated. So those that hang from an arm's bones join the
//! arm's lists when the arms are found, and turn with them ([`clothes_bind`]; 0.9.5).
//!
//! Before writing, each call checks that the layout reads as described (the upper arm's object
//! equals its parent's object followed by its local); if it does not, nothing is written and the
//! counts say so.
//!
//! The original's other arguments are the animation's frame and, per bone, where in it the
//! bone's values are (12 bytes a bone: 16-bit places, in 4-byte steps, of its translation, its
//! rotation and its scale; a value of all ones means "the bone's default"). 0.9.5 showed a long
//! sleeve that stays where the game's arm was although every bone of the arm and of the clothes
//! turns here: something reads the arm from elsewhere. So the turned arm bones' rotations are
//! also written into the frame ([`set_frame_write`]; 0.9.6), for whatever reads it later, and
//! the counts tell what else is posed from the same frame.
//!
//! 0.9.6 showed the sleeve as before with the frame written. But a ped's body has bones that lie
//! on an arm and do not hang from it in the skeleton (0.9.3: the watch hangs from two such bones
//! at the wrist): the game puts them by the arm it animated, before this detour, and what is
//! skinned to them stays there. So when the arms are found, every bone that is on an arm in the
//! skeleton's rest pose and is in the same place on that arm in the pose of the moment (the arm
//! carries it) joins the arm's lists too, whatever it hangs from ([`rest_bind`]; 0.9.7).
//!
//! 0.9.7 found no such bone with a long sleeve on, and its counts showed something else: the
//! game also poses small skeletons (70 bones) made from the player's body data, about seven
//! times for each call for the player, and a few more from the player's frame. If the clothes
//! are drawn from such skeletons, the arm must turn there as well. So every other skeleton
//! posed with the player's body data or from the player's frame is counted and described
//! ([`describe`]), and one with the player's body data whose bones are where the player's were
//! before this detour changed them (the same pose: the player's own, not a passer-by's) gets
//! the same arms ([`pose_twin`]; 0.9.8).
//!
//! 0.9.8 showed those small skeletons to be other peds with the same body. And one thing in the
//! pictures says the sleeve is skinned to bones of this very skeleton: the cuff (bones this
//! detour turns) follows the hand while the rest of the same garment stays on the game's arm.
//! So there are bones here that the game keeps on its arm and that are neither below the arm
//! nor on it in the rest pose. They are found by what they do: at every call, before anything
//! is written, each bone outside the arms' lists is looked at against the six parts of the
//! game's arms (its place and turn in the part's axes), and one that keeps its place on a part
//! while the part moves against the bone's own parent follows that part: it and the bones below
//! it turn with the arm from then on ([`follow_look`], [`follow_find`]; 0.9.9).
//!
//! 0.9.9 found only the two bones at the left wrist that were known (of 635 looked at while the
//! game's arms went 40 to 80 cm): the sleeve is not skinned to a bone of this skeleton that the
//! detour leaves alone. What is left is something computed from the animation's frame before
//! the pose function runs. The job that prepares a creature's frame (game+0x2bb3e70) runs, for
//! each of the creature's learned models, the function at [`MODEL_RVA`]: it gathers the model's
//! inputs from the frame (and from bones worked out of the frame) and hands them over to be
//! evaluated; the frame it is given is the one the pose function is called with afterwards. If
//! a garment's shape comes from such a model, it is fed the game's arm. So that function is
//! detoured too: for the player's skeleton, the arm bones' turns as this detour left them at
//! the last pose call are written into the frame before the model reads it (and the game's own
//! values are put back before the pose function reads the frame, so that everything here still
//! starts from the game's arm); or, as an experiment, the model is not run at all for the
//! player ([`model_detour`], [`set_model_mode`]; 0.9.10).
//!
//! 0.9.10 showed that the player's one such model reads no bone and that the sleeve is the same
//! without it: the long sleeve is left as it is.
//!
//! Shots (0.9.11). The game works out where a shot goes in one function ([`VECTOR_RVA`]: from
//! the gun task's fire, before the weapon fires): for the player from the gameplay camera, for
//! other peds (a flag in its first argument) from the gun itself, by the weapon object's own
//! place and direction (game+0x12ca110: the muzzle, and from there along the barrel as far as
//! the weapon reaches). The weapon is in the hand this detour places, so for the player, while
//! the right arm is posed here, that flag is set for the length of the call: the shot leaves
//! the muzzle along the barrel, wherever the hand points ([`vector_detour`], [`set_hand_aim`]).
//!
//! The goals come from the hook calls ([`set_goals`]: where each controller is, in the ped's
//! axes) or, for a test without a headset (Ctrl+Num*), are made here: both hands circling,
//! raised at the sides and then in front of the chest.
//!
//! The detour goes through a small page of our own (a jump through a slot) that outlives this DLL:
//! on unload the slot is pointed at the original function, and a new copy of the mod finds the
//! page again (by its mark) and points the slot back at itself. VIper's patcher has no unpatch.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

use viper_rt::engine::{plausible, rd};
use viper_rt::layout::game::{self as g, native_mesh as nm};
use viper_rt::link::game_addr;
use viper_rt::math::Vec3;

use crate::head::{qmul, readable, rotate, Xform};
use crate::relay::{Moved, Relay};

/// One bone's entry in the pose function's third argument (where its values are in the frame).
const FRAME_ENTRY: usize = 12;
/// The game function that poses a skeleton from the animation (game_scarlett_master 1.0.2.1).
pub const POSE_RVA: u32 = 0x04DA_5740;
/// The game function that runs one learned model of a creature on its animation frame
/// (item, frame layout, frame data, context, a component's data, dt): see the top of this file.
pub const MODEL_RVA: u32 = 0x006E_9390;
/// Its first instructions (push rbp, r15, r14, r13, r12, rsi, rdi, rbx; sub rsp, 0x58): whole,
/// nothing that depends on where they run.
const MODEL_CODE: [u8; 16] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x58,
];
/// In the model function's context (built by game+0x4e2ab00): what holds the bones' places in
/// the frame (the pose function's third argument is this + [`MAP_IN_HOLDER`]), and the skeleton.
const CTX_MAP_HOLDER: usize = 0x0;
const CTX_SKELETON: usize = 0x8;
const MAP_IN_HOLDER: usize = 0x20;
/// The frame's data in that context: what the model's bone inputs are read from.
const CTX_FRAME: usize = 0x18;
/// In a model item: what binds its inputs to the frame's layout.
const MODEL_BINDING: usize = 0x38;
/// So many of a model's bone inputs are told in the log (and every one of the arms).
const MODEL_BONES_TOLD: usize = 48;
/// The arm's turns kept for the model are used for this long (us).
const FEED_FRESH_US: u64 = 100_000;
/// What the model's detour does for the player: nothing; the arm's turns go into the frame
/// first; the model is not run.
pub const MODEL_LEAVE: u32 = 0;
pub const MODEL_FEED: u32 = 1;
pub const MODEL_SKIP: u32 = 2;
/// The game function that works out where a shot goes (what holds the ped and the flags, where
/// the shot starts and ends (out), the target, three more): see the top of this file.
pub const VECTOR_RVA: u32 = 0x02C2_C920;
/// Its first instructions (push r15, r14, r13, r12, rsi, rdi, rbp, rbx; mov eax, 0x13f8): whole,
/// nothing that depends on where they run (the call that follows stays where it is).
const VECTOR_CODE: [u8; 17] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0xB8, 0xF8, 0x13, 0x00,
    0x00,
];
/// The function that keeps, for each weapon and frame, where its muzzle is and how it is turned
/// in the world (from the weapon's own skeleton): the shots "from the gun" and what lets the
/// game fire read that record.
pub const RECORD_RVA: u32 = 0x0504_EED0;
/// Its first instructions (push r15, r14, rsi, rdi, rbp, rbx; sub rsp, 0xa8): whole, nothing
/// that depends on where they run.
const RECORD_CODE: [u8; 15] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xA8, 0x00, 0x00, 0x00,
];
/// In a weapon: the record's turn (four floats), its place (three floats and two cells of 32 m)
/// and whether it holds.
const REC_TURN: usize = 0xC40;
const REC_PLACE: usize = 0xC50;
const REC_VALID: usize = 0xC78;
/// A muzzle this near one of the player's hands (the game's or the one posed here) is the
/// player's gun.
const REC_NEAR_M: f32 = 0.6;
/// In a weapon: its entity (the object in the hand).
const REC_ENTITY: usize = 0x340;
/// The record is left alone and only looked at, or made what it would be with the gun in the
/// game's own hand (what the game wants to see before it fires).
pub const RECORD_WATCH: u32 = 1;
pub const RECORD_FAKE: u32 = 2;
/// In that function's first argument: the ped, and the flags; the flag that takes the shot
/// from the gun's own place and direction and not from the camera.
const SHOT_PED: usize = 0x0;
const SHOT_FLAGS: usize = 0x8;
const SHOT_FROM_GUN: u8 = 2;
/// In an entity: its axes in the world (three rows of four floats), then its place (three
/// floats and two 16-bit cells of 32 m for x and y), as the shot function reads them.
const ENTITY_AXES: usize = 0x40;
const ENTITY_PLACE: usize = 0x70;
/// A gun's line starts this near the hand that holds it, or the hand is not the one it rides.
const HAND_TO_MUZZLE_M: f32 = 0.45;
/// Its first instructions (push r15..rbx; sub rsp, 0x128): whole, no RIP-relative addressing.
const PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x28,
    0x01, 0x00, 0x00,
];
/// The mark at the end of our page, to find it again after a reload.
const MARK: u64 = u64::from_le_bytes(*b"VRARM01\0");
const PAGE: usize = 0x1000;
const SLOT: usize = 0x40;
const TRAMP: usize = 0x48;
const MARK_AT: usize = 0x50;
const MAX_DESC: usize = 256;
/// The most chains of bones below a hand that are looked at as fingers.
const MAX_ROOTS: usize = 8;
/// The most bones beside the upper arm (below its parent) that turn with it.
const MAX_NEAR: usize = 48;
const MAX_BONES: u32 = 2048;
/// The most sub-skeletons past the first (the clothes', each with bones of its own).
const MAX_SUBS: usize = 16;
/// The most bones past the primary ones that are looked at.
const MAX_CLOTH: usize = 512;
/// A clothes' bone with no parent in an arm goes with a bone of its sub-skeleton that has one
/// when it is this near to it (m): a watch's bones beside the one that hangs from the forearm.
const SIBLING_M: f32 = 0.12;
/// The most bones of the body outside the arms that turn with them (what clothes' bones hang
/// from at a wrist).
const MAX_OUTER: usize = 16;
/// Skeleton field: for each bone past the primary ones its parent (16-bit, an index in the whole
/// skeleton), as the pose function looks a parent up (game+0x4da5a50); the primary bones'
/// parents are in the first skeleton data.
const SKEL_EXTRA_PARENTS: usize = 0x198;
/// One bone in a skeleton data's bone array: its default rotation, translation and scale (16
/// bytes each) come first (the pose function takes them when the frame has none for the bone).
const BONE_DATA_SIZE: usize = 0x50;
/// A bone is "on an arm" in the rest pose within this distance (m) of the line of its bones.
const ON_ARM_M: f32 = 0.12;
/// ... and not before this part of the way from the shoulder to the elbow (nearer the joint the
/// torso's bones are as near).
const ON_ARM_FROM: f32 = 0.2;
/// The arm carries a bone when its place on the arm's bone differs by no more than this (m)
/// between the rest pose and the pose of the moment.
const CARRIED_M: f32 = 0.04;
/// The arm must be at least this far (degrees) from its rest pose to tell what it carries.
const MIN_TURN_DEG: f32 = 20.0;
/// The hand's length for "on the arm" (m), past the wrist along the forearm.
const HAND_M: f32 = 0.20;
/// A bone is "near the arm now" (for the log) within this distance (m) of the line of its bones.
const NEAR_NOW_M: f32 = 0.09;
/// The most bones near an arm but not carried by it that the log names.
const MAX_LOOSE: usize = 48;
/// The most other skeletons (the player's body data, or posed from the player's frame) that
/// are told apart and counted.
const MAX_OTHERS: usize = 16;
/// The player's bones whose places are kept from call to call, to tell a twin by its pose.
const KEPT: usize = 640;
/// A twin's bone is "where the player's is" within this (m): the twin may be posed a frame
/// apart from the player.
const SAME_POSE_M: f32 = 0.02;
/// The arms' parts a bone may follow: the left upper arm, forearm and hand, then the right ones.
const SEGS: usize = 6;
/// The most bones that are looked at for following an arm.
const TRACK_BONES: usize = 1024;
/// A bone is looked at against a part while it is within this (m) of the part's line.
const FOLLOW_NEAR_M: f32 = 0.30;
/// The part's far end must have gone at least this far (m), seen from the bone's parent, to tell.
const FOLLOW_MOVED_M: f32 = 0.05;
/// A bone follows a part when its place on the part varied by no more than this share of how
/// far the part went seen from the bone's parent (and never less than [`FOLLOW_KEEP_M`]) ...
const FOLLOW_KEEP: f32 = 0.2;
const FOLLOW_KEEP_M: f32 = 0.006;
/// ... and its turn against the part by no more than this share of the part's turn seen from
/// the bone's parent (and never less than [`FOLLOW_KEEP_DEG`]): a bone at a joint that does not
/// turn with the part keeps its place too.
const FOLLOW_TURN: f32 = 0.6;
const FOLLOW_KEEP_DEG: f32 = 6.0;
/// Looks at a bone and a part before anything is said about them.
const FOLLOW_LOOKS: u32 = 20;
/// For the log: a bone "nearly" follows when its place varied by less than this share.
const FOLLOW_NEARLY: f32 = 0.6;
/// The most bones that turn with the arms for following them (with the bones below them).
const MAX_EXTRA: usize = 96;
/// Every part's bit in [`Track::dead`], and the mark of a bone that is in the arms' lists.
const ALL_PARTS: u8 = 0x3F;
const LISTED: u8 = 0xFF;
/// How far (m) the upper arm's object may be from what its parent and local say.
const CHECK_M: f32 = 0.01;
/// Goals from the hook calls older than this are not used (VR went off, the mod is stuck).
const STALE_US: u64 = 300_000;
/// A goal further than this from the shoulder is not a hand (m).
const MAX_GOAL_M: f32 = 1.6;

pub const OFF: u32 = 0;
/// Goals from the hook calls ([`set_goals`]).
pub const LIVE: u32 = 1;
/// The test: goals made here, around the head bone.
pub const SIM: u32 = 2;

/// Plain data shared with the detour (any thread): one writer at a time, readers retry.
struct Seq<T: Copy> {
    seq: AtomicU32,
    writing: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: `value` is only read by copy and checked against `seq`; writers exclude each other.
unsafe impl<T: Copy> Sync for Seq<T> {}

impl<T: Copy> Seq<T> {
    const fn new(value: T) -> Self {
        Self {
            seq: AtomicU32::new(0),
            writing: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    fn write(&self, v: T) {
        while self.writing.swap(true, Ordering::Acquire) {
            core::hint::spin_loop();
        }
        self.seq.fetch_add(1, Ordering::AcqRel);
        // SAFETY: the only writer (`writing`); readers copy and check `seq`.
        unsafe { core::ptr::write_volatile(self.value.get(), v) };
        self.seq.fetch_add(1, Ordering::AcqRel);
        self.writing.store(false, Ordering::Release);
    }

    /// `T` must be valid for any bits (numbers only): a torn copy is made, then thrown away.
    fn read(&self) -> Option<T> {
        for _ in 0..8 {
            let s = self.seq.load(Ordering::Acquire);
            if s & 1 == 1 {
                core::hint::spin_loop();
                continue;
            }
            // SAFETY: see above.
            let v = unsafe { core::ptr::read_volatile(self.value.get()) };
            if self.seq.load(Ordering::Acquire) == s {
                return Some(v);
            }
        }
        None
    }
}

/// State of the detour's own that the log reads too: whoever comes second does not wait long.
struct Locked<T> {
    busy: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: `value` is only reached through `with`, one caller at a time (`busy`).
unsafe impl<T> Sync for Locked<T> {}

impl<T> Locked<T> {
    const fn new(value: T) -> Self {
        Self {
            busy: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    /// Runs `f` on the value if nobody else is at it (asking up to `tries` times).
    fn with<R>(&self, tries: u32, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        for _ in 0..tries.max(1) {
            if !self.busy.swap(true, Ordering::Acquire) {
                // SAFETY: the only one at the value until `busy` is cleared.
                let r = f(unsafe { &mut *self.value.get() });
                self.busy.store(false, Ordering::Release);
                return Some(r);
            }
            core::hint::spin_loop();
        }
        None
    }
}

/// One bone against one part of an arm, over the looks so far (all zero: not looked at yet).
#[derive(Clone, Copy)]
struct Pair {
    looks: u32,
    /// At the first look: the bone's place and turn in the part's axes, and the part's far end
    /// and turn in the axes of the bone's parent.
    c0: [f32; 3],
    q0: [f32; 4],
    m0: [f32; 3],
    s0: [f32; 4],
    /// The most each has differed from the first look since (m; for the turns 1 - |dot|).
    dev: f32,
    rdev: f32,
    moved: f32,
    turn: f32,
    /// How far (m) the bone was from the part's line at the last look.
    d: f32,
}

/// See [`follow_look`]. All zero when new (it is big: kept out of the DLL's file that way).
struct Track {
    /// The skeleton's bones ([`signature`]) and their count when the looks began; `bad`: its
    /// parents could not be read.
    sig: usize,
    n: u32,
    bad: u32,
    calls: u32,
    looks: u32,
    /// Per bone: its parent + 1 (0: none), and the parts it is not looked at against (bits).
    up: [u16; TRACK_BONES],
    dead: [u8; TRACK_BONES],
    /// Per part: its far end at the first look and how far it has gone from there since (m).
    end0: [[f32; 3]; SEGS],
    swing: [f32; SEGS],
    pairs: [[Pair; SEGS]; TRACK_BONES],
}

impl Track {
    const NEW: Track = Track {
        sig: 0,
        n: 0,
        bad: 0,
        calls: 0,
        looks: 0,
        up: [0; TRACK_BONES],
        dead: [0; TRACK_BONES],
        end0: [[0.0; 3]; SEGS],
        swing: [0.0; SEGS],
        pairs: [[Pair {
            looks: 0,
            c0: [0.0; 3],
            q0: [0.0; 4],
            m0: [0.0; 3],
            s0: [0.0; 4],
            dev: 0.0,
            rdev: 0.0,
            moved: 0.0,
            turn: 0.0,
            d: 0.0,
        }; SEGS]; TRACK_BONES],
    };
}

/// The bones that follow an arm without hanging from it, as last found: the first `direct` by
/// their own looks, the rest for being below one of those. `seg`: the part (arm * 3 + part).
#[derive(Clone, Copy, PartialEq)]
struct Extra {
    skel: usize,
    bones: u32,
    n: u32,
    direct: u32,
    bone: [u16; MAX_EXTRA],
    seg: [u8; MAX_EXTRA],
}

/// One arm's bones (indices in the skeleton).
#[derive(Clone, Copy)]
struct Arm {
    ok: u32,
    upper: u16,
    fore: u16,
    hand: u16,
    upper_parent: u16,
    fore_parent: u16,
    hand_parent: u16,
    /// The upper arm and every bone below it; the forearm and every bone below it; the hand and
    /// every bone below it.
    n_upper: u16,
    n_fore: u16,
    n_hand: u16,
    below_upper: [u16; MAX_DESC],
    below_fore: [u16; MAX_DESC],
    below_hand: [u16; MAX_DESC],
    /// The hand's children that start a chain of bones (the fingers), the next bone of each
    /// chain, and which of them is the thumb by its shorter chain (`u16::MAX`: not told so).
    n_roots: u16,
    roots: [u16; MAX_ROOTS],
    knuckles: [u16; MAX_ROOTS],
    thumb: u16,
    /// The bones beside the upper arm: the other children of its parent that have bones below
    /// them, and those bones.
    n_near: u16,
    near: [u16; MAX_NEAR],
}

impl Arm {
    const NONE: Arm = Arm {
        ok: 0,
        upper: 0,
        fore: 0,
        hand: 0,
        upper_parent: 0,
        fore_parent: 0,
        hand_parent: 0,
        n_upper: 0,
        n_fore: 0,
        n_hand: 0,
        below_upper: [0; MAX_DESC],
        below_fore: [0; MAX_DESC],
        below_hand: [0; MAX_DESC],
        n_roots: 0,
        roots: [0; MAX_ROOTS],
        knuckles: [0; MAX_ROOTS],
        thumb: u16::MAX,
        n_near: 0,
        near: [0; MAX_NEAR],
    };
}

/// The player's skeleton and its arms (left, right).
#[derive(Clone, Copy)]
struct Rig {
    skel: usize,
    head: u16,
    arms: [Arm; 2],
    /// The bones in its buffer when the arms were found: with another count the lists are not
    /// to be used.
    bones: u32,
}

/// Where the hands go.
#[derive(Clone, Copy)]
struct Goals {
    mode: u32,
    /// When they were set (LIVE).
    time_us: u64,
    /// Per hand (left, right): wanted, and where (the ped's axes, from its origin).
    on: [u32; 2],
    at: [[f32; 3]; 2],
    /// Per hand: its direction is wanted too, and where its fingers and its thumb's side point
    /// (the ped's axes).
    turn: [u32; 2],
    along: [[f32; 3]; 2],
    thumb: [[f32; 3]; 2],
}

static RIG: Seq<Rig> = Seq::new(Rig {
    skel: 0,
    head: 0,
    arms: [Arm::NONE; 2],
    bones: 0,
});
static GOALS: Seq<Goals> = Seq::new(Goals {
    mode: OFF,
    time_us: 0,
    on: [0; 2],
    at: [[0.0; 3]; 2],
    turn: [0; 2],
    along: [[0.0; 3]; 2],
    thumb: [[0.0; 3]; 2],
});
/// The skeleton to pose (the player's), 0 for none: the detour's first, cheap test.
static SKEL: AtomicUsize = AtomicUsize::new(0);
/// Our page and the original function (trampoline).
static STUB: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static IN_FLIGHT: AtomicU32 = AtomicU32::new(0);

// Counts, for the log.
static CALLS: AtomicU32 = AtomicU32::new(0);
static MINE: AtomicU32 = AtomicU32::new(0);
static MISFITS: AtomicU32 = AtomicU32::new(0);
static STALE: AtomicU32 = AtomicU32::new(0);
static BAD_SIZE: AtomicU32 = AtomicU32::new(0);
static WRITTEN: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static UNREACHED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static SKIPPED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// Hands turned, and hands whose own directions could not be told from their bones.
static TURNED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static NO_AXES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// How much of the upper arm's turn the bones beside it take (an f32's bits; 1.0).
static SHOULDER: AtomicU32 = AtomicU32::new(0x3F80_0000);
/// The clothes' bones that hang from the arms turn with them (1) or not (0).
static CLOTHES: AtomicU32 = AtomicU32::new(1);
/// The gap between the arm posed here and the game's own (0.9.21, for the sleeve: the clothes
/// that stay behind seem to be placed by the arm the game animated). Measured at each pose call
/// while it is on (`arm_gap`): per arm the wrist's and the elbow's way (mm) and the upper arm's
/// turn (tenths of a degree), now and the largest since the last line of the log; the time of
/// the last measure (us) and how many there were.
static GAP_ON: AtomicU32 = AtomicU32::new(0);
static GAP_NOW: [[AtomicU32; 3]; 2] = [const { [const { AtomicU32::new(0) }; 3] }; 2];
static GAP_MAX: [[AtomicU32; 3]; 2] = [const { [const { AtomicU32::new(0) }; 3] }; 2];
static GAP_US: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static GAP_CALLS: AtomicU32 = AtomicU32::new(0);
/// The bones that ride on an arm without hanging from it turn with it (1) or not (0).
static RIDERS: AtomicU32 = AtomicU32::new(1);
/// When the detour last wrote to the skeleton (us; 0 never), and what the skeleton's bones were
/// when its arms were found ([`signature`]).
static WROTE_US: AtomicU64 = AtomicU64::new(0);
static SIG: AtomicUsize = AtomicUsize::new(0);
/// The arm's turns also go into the animation's frame (1) or not (0).
static FRAME_WRITE: AtomicU32 = AtomicU32::new(1);
/// The frame and the bones' places in it at the player's last call, and the skeleton data of the
/// player's body.
static FRAME: AtomicUsize = AtomicUsize::new(0);
static MAP: AtomicUsize = AtomicUsize::new(0);
static BODY_DATA: AtomicUsize = AtomicUsize::new(0);
/// Rotations written into the frame (per arm); bones whose value in the frame was not what the
/// game had just read from it; bones with no value there; times the frame still had what this
/// mod wrote at the call before.
static FRAMED: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static FRAME_MISFITS: AtomicU32 = AtomicU32::new(0);
static FRAME_EMPTY: AtomicU32 = AtomicU32::new(0);
static FRAME_KEPT: AtomicU32 = AtomicU32::new(0);
/// The upper arms' rotations as last written into the frame (bits).
static LAST_Q: [[AtomicU32; 4]; 2] = [const { [const { AtomicU32::new(0) }; 4] }; 2];
/// The different frames the player's skeleton was posed from (the first four) and how often the
/// frame was another than at the call before.
static FRAMES: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static FRAME_CHANGES: AtomicU32 = AtomicU32::new(0);
/// Other skeletons posed from the player's frame, and other skeletons with the player's body
/// data: how many calls, and the first four of each (the skeleton, its bones).
static SAME_FRAME: AtomicU32 = AtomicU32::new(0);
static SAME_FRAME_SKELS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static SAME_DATA: AtomicU32 = AtomicU32::new(0);
static SAME_DATA_SKELS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// The other skeletons follow the player's arms (1) or are only counted (0).
static TWINS: AtomicU32 = AtomicU32::new(1);
/// The other skeletons seen (0: free), and per skeleton: calls; calls from the player's frame;
/// calls with the player's body data; arms written; calls whose pose was not the player's;
/// calls without the arm's bones; and what the last call found ([`twin_note`] reads them).
static OTHERS: [AtomicUsize; MAX_OTHERS] = [const { AtomicUsize::new(0) }; MAX_OTHERS];
static O_CALLS: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
static O_FRAME: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
static O_BODY: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
static O_WROTE: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
static O_OTHER_POSE: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
static O_NO_ARM: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
/// Last call: body bones there (low 16 bits) and of those where the player's are (high 16).
static O_MATCH: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
/// Last call: which of the arms' bones are there (bits 0-5: L upper, fore, hand, R ...), and
/// the furthest of them from the player's (mm, bits 8-31).
static O_ARMS: [AtomicU32; MAX_OTHERS] = [const { AtomicU32::new(0) }; MAX_OTHERS];
/// More other skeletons than [`MAX_OTHERS`]: calls not told apart.
static O_LOST: AtomicU32 = AtomicU32::new(0);
/// The player's body bones (objects' places) as the game posed them at the last call, before
/// this detour wrote; and per hand its own directions (fingers, thumb's side) and whether told.
static MINE_AT: Seq<Kept> = Seq::new(Kept {
    have: 0,
    at: [[0.0; 3]; KEPT],
    axes: [[0.0; 6]; 2],
    axes_ok: [0; 2],
});
/// The bones that follow the game's arms turn with them (1) or are only told in the log (0).
static FOLLOW: AtomicU32 = AtomicU32::new(1);
/// What the looks have gathered ([`follow_step`]), and the bones found to follow.
static TRACK: Locked<Track> = Locked::new(Track::NEW);
static EXTRA: Seq<Extra> = Seq::new(Extra {
    skel: 0,
    bones: 0,
    n: 0,
    direct: 0,
    bone: [0; MAX_EXTRA],
    seg: [0; MAX_EXTRA],
});
/// Bones turned for following an arm at the last call that wrote.
static FOLLOWED: AtomicU32 = AtomicU32::new(0);
/// The detour of the model function, what it does for the player ([`MODEL_FEED`]...), and
/// whether it may be put in at all (the setting `arm_model = off` says no).
static MODEL: Relay = Relay::new(
    MODEL_RVA,
    &MODEL_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRMODL1\0"),
);
static MODEL_MODE: AtomicU32 = AtomicU32::new(MODEL_FEED);
static MODEL_ALLOWED: AtomicU32 = AtomicU32::new(1);
/// The arm bones' turns below their parents as the last pose call left them, for the model.
static FEED: Seq<Feed> = Seq::new(Feed {
    time_us: 0,
    on: [0; 2],
    bone: [[0; 3]; 2],
    q: [[[0.0; 4]; 3]; 2],
});
/// What the model's detour changed in the frame, to put back before the pose function reads it.
static SAVED: Seq<Saved> = Seq::new(Saved::NONE);
/// Model calls for the player; those that wrote the arm into the frame; those that found it
/// there already; those with no fresh arm to write; bones with no value in the frame; values
/// there that are not a turn; calls not run; pose calls that put the game's values back; pose
/// calls from another frame than the one written to; and the first four models seen.
static M_CALLS: AtomicU32 = AtomicU32::new(0);
static M_FED: AtomicU32 = AtomicU32::new(0);
static M_ALREADY: AtomicU32 = AtomicU32::new(0);
static M_STALE: AtomicU32 = AtomicU32::new(0);
static M_NONE: AtomicU32 = AtomicU32::new(0);
static M_ODD: AtomicU32 = AtomicU32::new(0);
static M_SKIPPED: AtomicU32 = AtomicU32::new(0);
static M_RESTORED: AtomicU32 = AtomicU32::new(0);
static M_OTHER_FRAME: AtomicU32 = AtomicU32::new(0);
static M_ITEMS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// The detour of the function that says where a shot goes, whether the player's shots are
/// taken from the gun in the hand (the setting `hand_aim`, and its key), and the player's ped.
static VECTOR: Relay = Relay::new(
    VECTOR_RVA,
    &VECTOR_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRAIMV1\0"),
);
static HAND_AIM: AtomicU32 = AtomicU32::new(1);
static RECORD: Relay = Relay::new(
    RECORD_RVA,
    &RECORD_CODE,
    Moved::AsIs,
    u64::from_le_bytes(*b"VRMUZL1\0"),
);
static RECORD_MODE: AtomicU32 = AtomicU32::new(RECORD_FAKE);
/// Records written by the player's hands, and those made as the game wants them.
static R_NEAR: AtomicU32 = AtomicU32::new(0);
static R_FAKED: AtomicU32 = AtomicU32::new(0);
/// Shots given the gun's real line (kept before the record was changed).
static V_REAL: AtomicU32 = AtomicU32::new(0);
static R_STATS: Seq<RecStats> = Seq::new(RecStats::NONE);
static REAL: Seq<Real> = Seq::new(Real {
    time_us: 0,
    start: [0.0; 3],
    dir: [0.0; 3],
    entity: 0,
    off: [0.0; 3],
    fwd: [0.0; 3],
});
static PLAYER: AtomicUsize = AtomicUsize::new(0);
/// Shots asked for: all; the player's; those taken from the gun; those that had the flag
/// already; those with the right arm not posed here; those the game gave no line for. Then the
/// last line (start and end, bits) and how far up the steepest one pointed (thousandths).
static V_CALLS: AtomicU32 = AtomicU32::new(0);
static V_MINE: AtomicU32 = AtomicU32::new(0);
static V_GUN: AtomicU32 = AtomicU32::new(0);
static V_ALREADY: AtomicU32 = AtomicU32::new(0);
static V_NO_ARM: AtomicU32 = AtomicU32::new(0);
static V_FAILED: AtomicU32 = AtomicU32::new(0);
static V_LAST: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];
static V_UP: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// Shots whose line went from the game's hand to the hand posed here ([`hand_move`]).
/// Whether a shot's line is moved from the game's hand to the hand posed here (`hand_move`).
static HAND_MOVE: AtomicU32 = AtomicU32::new(0);
static V_MOVED: AtomicU32 = AtomicU32::new(0);
/// Shots left as the game gave them: its own hand was not near the line's start.
static V_FAR: AtomicU32 = AtomicU32::new(0);
/// Shots left as the game gave them: no fresh hands, or the ped's axes made no sense.
static V_NO_HANDS: AtomicU32 = AtomicU32::new(0);
/// The right hand at the last pose call that wrote it: see [`Hands`].
static HANDS: Seq<Hands> = Seq::new(Hands {
    time_us: 0,
    game: [0.0; 7],
    mine: [0.0; 7],
});
/// The last shot of the player's that was taken from the gun: see [`Shot`].
static SHOT_SERIAL: AtomicU32 = AtomicU32::new(0);
/// The last shot the log was told about ([`shot_line`]).
static SHOT_TOLD: AtomicU32 = AtomicU32::new(0);
static SHOT: Seq<Shot> = Seq::new(Shot::NONE);
/// What the first call that wrote saw (for the log): see [`Seen`].
static SEEN: Seq<Seen> = Seq::new(Seen {
    have: 0,
    bones: 0,
    root: [0.0; 7],
    head: [0.0; 3],
    arm: [[0.0; 9]; 2],
    goal: [[0.0; 3]; 2],
    hand_q: [[0.0; 4]; 2],
    axes: [[0.0; 6]; 2],
});

/// See [`FEED`]: per arm (left, right) whether it was written, its upper arm, forearm and hand
/// bones and their turns below their parents.
#[derive(Clone, Copy)]
struct Feed {
    time_us: u64,
    on: [u32; 2],
    bone: [[u16; 3]; 2],
    q: [[[f32; 4]; 3]; 2],
}

/// See [`HANDS`]: the right hand among the body's bones (turn xyzw, then place) as the game
/// posed it and as it was written here, at one pose call.
#[derive(Clone, Copy)]
struct Hands {
    time_us: u64,
    game: [f32; 7],
    mine: [f32; 7],
}

/// See [`R_STATS`]: where the player's gun's record starts and points (x, y, z each), lowest
/// and highest seen, in the game's hand's axes, in the axes of the hand posed here, and among
/// the ped's bones.
#[derive(Clone, Copy)]
struct RecStats {
    n: u32,
    lo: [[f32; 6]; 3],
    hi: [[f32; 6]; 3],
}

impl RecStats {
    const NONE: RecStats = RecStats {
        n: 0,
        lo: [[0.0; 6]; 3],
        hi: [[0.0; 6]; 3],
    };
}

/// See [`REAL`]: the player's gun's line in the world as the game last kept it.
#[derive(Clone, Copy)]
struct Real {
    time_us: u64,
    start: [f32; 3],
    dir: [f32; 3],
    /// The weapon's entity (0 if its axes could not be read), and the line's start and direction
    /// in that entity's own axes (0.9.16: what hangs from the gun rides them every frame).
    entity: usize,
    off: [f32; 3],
    fwd: [f32; 3],
}

/// The player's gun's real line, for what is drawn along it: see [`gun_line`].
#[derive(Clone, Copy, Debug)]
pub struct GunLine {
    /// The weapon's entity.
    pub entity: usize,
    /// Where the line starts (the muzzle) and points, in the world.
    pub start: Vec3,
    pub dir: Vec3,
    /// The same in the weapon entity's own axes.
    pub off: Vec3,
    pub fwd: Vec3,
}

/// The line of the gun in the player's hand as the game last kept it (not older than a tenth of
/// a second), or `None`: no gun in the hands posed here, or its entity's axes were not readable.
pub fn gun_line() -> Option<GunLine> {
    let r = REAL.read().filter(|r| {
        r.time_us != 0
            && r.entity != 0
            && viper_rt::sys::now_us().saturating_sub(r.time_us) < FEED_FRESH_US
    })?;
    let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
    Some(GunLine {
        entity: r.entity,
        start: v(r.start),
        dir: v(r.dir),
        off: v(r.off),
        fwd: v(r.fwd),
    })
}

/// See [`SHOT`]: the line the game gave (start, end, in the world), whether it was moved to
/// the hand posed here, how far the game's own hand was from its start, and the line in that
/// hand's axes (where it starts, where it points).
#[derive(Clone, Copy)]
struct Shot {
    /// Which shot (counted from 1 since the mod was loaded; 0: none).
    have: u32,
    moved: u32,
    game: [f32; 6],
    /// The line as it went back to the game.
    out: [f32; 6],
    hand_m: f32,
    muzzle: [f32; 3],
    along: [f32; 3],
    /// Microseconds into the test hands' 8 s when the line was asked for.
    cycle_us: u32,
    /// The game's line among the ped's bones: its start and where it points.
    body: [f32; 6],
    /// Where the game's hand and the hand posed here are among the ped's bones.
    hands: [f32; 6],
    /// The game's line in the axes of the hand posed here: its start and where it points.
    mine: [f32; 6],
}

impl Shot {
    const NONE: Shot = Shot {
        have: 0,
        moved: 0,
        game: [0.0; 6],
        out: [0.0; 6],
        hand_m: 0.0,
        muzzle: [0.0; 3],
        along: [0.0; 3],
        cycle_us: 0,
        body: [0.0; 6],
        hands: [0.0; 6],
        mine: [0.0; 6],
    };
}

/// See [`SAVED`]: the frame written to (0: none), and per value its place, what the game had
/// there and what was written (bits).
#[derive(Clone, Copy)]
struct Saved {
    frame: usize,
    n: u32,
    place: [usize; 6],
    orig: [[u32; 4]; 6],
    wrote: [[u32; 4]; 6],
}

impl Saved {
    const NONE: Saved = Saved {
        frame: 0,
        n: 0,
        place: [0; 6],
        orig: [[0; 4]; 6],
        wrote: [[0; 4]; 6],
    };
}

/// See [`MINE_AT`]. `have`: how many bones' places are kept.
#[derive(Clone, Copy)]
struct Kept {
    have: u32,
    at: [[f32; 3]; KEPT],
    axes: [[f32; 6]; 2],
    axes_ok: [u32; 2],
}

/// The skeleton as the first writing call found it, before writing.
#[derive(Clone, Copy)]
struct Seen {
    have: u32,
    bones: u32,
    /// The root entry between locals and objects (quaternion, position).
    root: [f32; 7],
    head: [f32; 3],
    /// Per arm: shoulder, elbow, wrist (objects).
    arm: [[f32; 9]; 2],
    goal: [[f32; 3]; 2],
    hand_q: [[f32; 4]; 2],
    /// Per hand: the hand bone's own directions, along the fingers and to the thumb's side.
    axes: [[f32; 6]; 2],
}

type PoseFn = unsafe extern "system" fn(usize, usize, usize, usize);
type ModelFn = unsafe extern "system" fn(usize, usize, usize, usize, usize, f32) -> usize;
type RecordFn = unsafe extern "system" fn(usize) -> usize;
type VectorFn = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize, usize) -> usize;

fn proc(name: &str) -> Option<*const c_void> {
    // SAFETY: resolving an export by name.
    unsafe {
        viper::host::resolve_proc("kernel32.dll", name)
            .or_else(|| viper::host::resolve_proc("kernelbase.dll", name))
    }
}

fn conj(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn unit(v: Vec3) -> Option<Vec3> {
    let n = v.length();
    (n.is_finite() && n > 1.0e-5).then(|| v * (1.0 / n))
}

/// The shortest turn that takes the direction `a` to the direction `b` (both unit).
fn arc(a: Vec3, b: Vec3) -> [f32; 4] {
    let d = a.dot(b);
    if d < -0.9999 {
        // Opposite: half a turn around any axis across `a`.
        let other = if a.x.abs() < 0.9 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let axis = unit(cross(a, other)).unwrap_or(Vec3::new(0.0, 0.0, 1.0));
        return [axis.x, axis.y, axis.z, 0.0];
    }
    let c = cross(a, b);
    let q = [c.x, c.y, c.z, 1.0 + d];
    let n = libm::sqrtf(q.iter().map(|v| v * v).sum::<f32>());
    q.map(|v| v / n)
}

/// A hand bone's own directions, from its fingers' knuckles (`points`: for each of the five
/// fingers the second bone of its chain, in the hand bone's axes): along the fingers, and across
/// them to the thumb's side (unit, at right angles). The thumb is `thumb` when the skeleton
/// tells (its chain is the short one); else the finger that points away from the other four.
/// `None`: not five fingers, or no telling.
pub fn hand_axes(points: &[Vec3], thumb: Option<usize>) -> Option<(Vec3, Vec3)> {
    if points.len() != 5 {
        return None;
    }
    let mut dirs = [Vec3::new(0.0, 0.0, 0.0); 5];
    for (d, r) in dirs.iter_mut().zip(points) {
        *d = unit(*r)?;
    }
    let thumb = match thumb.filter(|t| *t < 5) {
        Some(t) => t,
        None => {
            // Without the thumb the other four point most alike.
            let spread = |k: usize| -> Option<f32> {
                let sum = (0..5)
                    .filter(|i| *i != k)
                    .fold(Vec3::new(0.0, 0.0, 0.0), |a, i| a + dirs[i]);
                let mean = unit(sum)?;
                Some(
                    (0..5)
                        .filter(|i| *i != k)
                        .map(|i| 1.0 - dirs[i].dot(mean))
                        .sum(),
                )
            };
            let mut thumb = 0;
            let mut least = spread(0)?;
            for k in 1..5 {
                let s = spread(k)?;
                if s < least {
                    (thumb, least) = (k, s);
                }
            }
            thumb
        }
    };
    let four = |i: &usize| *i != thumb;
    let mean = (0..5)
        .filter(four)
        .fold(Vec3::new(0.0, 0.0, 0.0), |a, i| a + points[i])
        * 0.25;
    let along = unit(mean)?;
    // Across the fingers: between the two knuckles furthest apart (index and little finger).
    let across = |v: Vec3| v - along * v.dot(along);
    let (mut wide, mut span) = (Vec3::new(0.0, 0.0, 0.0), 0.0);
    for i in (0..5).filter(four) {
        for j in (i + 1..5).filter(four) {
            let v = across(points[i] - points[j]);
            if v.length() > span {
                (wide, span) = (v, v.length());
            }
        }
    }
    let wide = unit(wide)?;
    let side = wide.dot(across(points[thumb] - mean));
    if !side.is_finite() || side == 0.0 {
        return None;
    }
    Some((along, if side > 0.0 { wide } else { wide * -1.0 }))
}

/// Part `f` (0 to 1) of the turn `q`.
fn part(q: [f32; 4], f: f32) -> [f32; 4] {
    let q = if q[3] < 0.0 { q.map(|v| -v) } else { q };
    let f = if f.is_finite() {
        f.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let r = [q[0] * f, q[1] * f, q[2] * f, 1.0 - f + q[3] * f];
    let n = libm::sqrtf(r.iter().map(|v| v * v).sum::<f32>());
    if n.is_finite() && n > 1.0e-6 {
        r.map(|v| v / n)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// The turn that takes the direction `a` to `c` and, around it, the direction `b` to `d` (as
/// near as it goes: `b` and `d` count without their parts along `a` and `c`).
pub fn frame_turn(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Option<[f32; 4]> {
    let (a, c) = (unit(a)?, unit(c)?);
    let first = arc(a, c);
    let b1 = unit(rotate(first, b - a * b.dot(a)))?;
    let d1 = unit(d - c * d.dot(c))?;
    // Both across `c`: the second turn is around `c`.
    let second = if b1.dot(d1) < -0.9999 {
        [c.x, c.y, c.z, 0.0]
    } else {
        arc(b1, d1)
    };
    let q = qmul(second, first);
    let n = libm::sqrtf(q.iter().map(|v| v * v).sum::<f32>());
    (n.is_finite() && n > 0.5).then(|| q.map(|v| v / n))
}

/// How an arm bends to put the wrist on a goal.
#[derive(Clone, Copy, Debug)]
pub struct Bend {
    /// The turn of the upper arm (and all below it) around the shoulder.
    pub upper: [f32; 4],
    /// Where the elbow ends up.
    pub elbow: Vec3,
    /// Then the turn of the forearm (and all below it) around the new elbow.
    pub fore: [f32; 4],
    /// Where the wrist ends up (the goal, or as near as the arm reaches).
    #[cfg_attr(not(test), allow(dead_code))]
    pub wrist: Vec3,
    pub reached: bool,
}

/// Two-bone IK: shoulder `s`, elbow `e` and wrist `w` as they are, the wrist wanted at `goal`,
/// the elbow kept on the side `pole` points to (all in one space). The bones keep their lengths.
pub fn solve(s: Vec3, e: Vec3, w: Vec3, goal: Vec3, pole: Vec3) -> Option<Bend> {
    let (l1, l2) = ((e - s).length(), (w - e).length());
    if !(0.05..1.0).contains(&l1) || !(0.05..1.0).contains(&l2) || !goal.is_finite() {
        return None;
    }
    let to = goal - s;
    let dir = unit(to)?;
    let far = to.length();
    let reach = far.clamp((l1 - l2).abs() + 0.01, (l1 + l2) * 0.999);
    let cos = ((l1 * l1 + reach * reach - l2 * l2) / (2.0 * l1 * reach)).clamp(-1.0, 1.0);
    let sin = libm::sqrtf(1.0 - cos * cos);
    // The elbow's side: `pole` without its part along the arm's line (or any side, if it has none).
    let side = unit(pole - dir * pole.dot(dir))
        .or_else(|| unit(cross(dir, Vec3::new(1.0, 0.0, 0.0))))
        .or_else(|| unit(cross(dir, Vec3::new(0.0, 1.0, 0.0))))?;
    let elbow = s + dir * (l1 * cos) + side * (l1 * sin);
    let wrist = s + dir * reach;
    let upper = arc(unit(e - s)?, unit(elbow - s)?);
    let w1 = s + rotate(upper, w - s);
    let fore = arc(unit(w1 - elbow)?, unit(wrist - elbow)?);
    Some(Bend {
        upper,
        elbow,
        fore,
        wrist,
        reached: (far - reach).abs() < 0.005,
    })
}

unsafe fn rd_x(at: usize) -> Xform {
    Xform {
        q: [
            rd::<f32>(at),
            rd::<f32>(at + 4),
            rd::<f32>(at + 8),
            rd::<f32>(at + 12),
        ],
        t: Vec3::new(rd::<f32>(at + 16), rd::<f32>(at + 20), rd::<f32>(at + 24)),
    }
}

unsafe fn wr_q(at: usize, q: [f32; 4]) {
    for (k, v) in q.iter().enumerate() {
        core::ptr::write_volatile((at + 4 * k) as *mut f32, *v);
    }
}

/// A rotation into the animation's frame: one 16-byte store (other threads may read it).
unsafe fn wr_q16(at: usize, q: [f32; 4]) {
    #[cfg(target_arch = "x86_64")]
    core::arch::x86_64::_mm_storeu_ps(at as *mut f32, core::arch::x86_64::_mm_loadu_ps(q.as_ptr()));
    #[cfg(not(target_arch = "x86_64"))]
    wr_q(at, q);
}

unsafe fn wr_t(at: usize, t: Vec3) {
    for (k, v) in [t.x, t.y, t.z].iter().enumerate() {
        core::ptr::write_volatile((at + 16 + 4 * k) as *mut f32, *v);
    }
}

/// The detour: the original, then the arms.
unsafe extern "system" fn detour(skel: usize, a: usize, b: usize, c: usize) {
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    let mine = SKEL.load(Ordering::Acquire);
    if skel != 0 && skel == mine {
        // What the model's detour wrote into this frame: the game's values again.
        model_restore(a);
    }
    let orig = ORIGINAL.load(Ordering::Acquire);
    if orig != 0 {
        let f: PoseFn = core::mem::transmute::<usize, PoseFn>(orig);
        f(skel, a, b, c);
    }
    CALLS.fetch_add(1, Ordering::Relaxed);
    if skel != 0 && skel == mine {
        MINE.fetch_add(1, Ordering::Relaxed);
        if FRAME.swap(a, Ordering::Relaxed) != a {
            FRAME_CHANGES.fetch_add(1, Ordering::Relaxed);
            keep(&FRAMES, a);
        }
        MAP.store(b, Ordering::Relaxed);
        pose_arms(skel, a, b);
    } else if mine != 0 && skel != 0 {
        // What else is posed from the player's frame, or with the player's body?
        let same_frame = a != 0 && a == FRAME.load(Ordering::Relaxed);
        if same_frame {
            SAME_FRAME.fetch_add(1, Ordering::Relaxed);
            keep(&SAME_FRAME_SKELS, skel);
        }
        let body = BODY_DATA.load(Ordering::Relaxed);
        let same_body = body != 0 && rd::<usize>(skel + nm::SKEL_DATA_ARRAY) == body;
        if same_body {
            SAME_DATA.fetch_add(1, Ordering::Relaxed);
            keep(&SAME_DATA_SKELS, skel);
        }
        if same_frame || same_body {
            match other_index(skel) {
                Some(i) => {
                    O_CALLS[i].fetch_add(1, Ordering::Relaxed);
                    if same_frame {
                        O_FRAME[i].fetch_add(1, Ordering::Relaxed);
                    }
                    if same_body {
                        O_BODY[i].fetch_add(1, Ordering::Relaxed);
                        pose_twin(skel, i);
                    }
                }
                None => {
                    O_LOST.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
}

/// Four 32-bit values at `at` (a rotation in a frame, as bits).
unsafe fn rd_bits(at: usize) -> [u32; 4] {
    [
        rd::<u32>(at),
        rd::<u32>(at + 4),
        rd::<u32>(at + 8),
        rd::<u32>(at + 12),
    ]
}

/// The detour of the model function ([`MODEL_RVA`]): for the player's skeleton, while the arms
/// are posed here, the arm goes into the frame first ([`model_feed`]) or the model is not run;
/// everything else runs as it was.
unsafe extern "system" fn model_detour(
    item: usize,
    layout: usize,
    frame: usize,
    ctx: usize,
    comp: usize,
    dt: f32,
) -> usize {
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    let mode = MODEL_MODE.load(Ordering::Relaxed);
    let mine = SKEL.load(Ordering::Acquire);
    let mut run = true;
    if mode != MODEL_LEAVE
        && mine != 0
        && plausible(ctx)
        && rd::<usize>(ctx + CTX_SKELETON) == mine
        && GOALS.read().is_some_and(|g| g.mode != OFF)
    {
        M_CALLS.fetch_add(1, Ordering::Relaxed);
        keep(&M_ITEMS, item);
        if mode == MODEL_SKIP {
            // As when the game finds the model not ready: nothing gathered, nothing applied.
            M_SKIPPED.fetch_add(1, Ordering::Relaxed);
            run = false;
        } else {
            // The bones are read from the context's frame (the same as `frame` in the game's
            // own calls).
            let read = rd::<usize>(ctx + CTX_FRAME);
            model_feed(
                if plausible(read) { read } else { frame },
                rd::<usize>(ctx + CTX_MAP_HOLDER),
                viper_rt::sys::now_us(),
            );
        }
    }
    let orig = MODEL.original();
    let out = if run && orig != 0 {
        let f: ModelFn = core::mem::transmute::<usize, ModelFn>(orig);
        f(item, layout, frame, ctx, comp, dt)
    } else {
        0
    };
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    out
}

/// Writes the arm bones' turns of the last pose call ([`FEED`], if fresh at `now`) into the
/// frame the player's model is about to read, where the frame has a turn for the bone, and
/// keeps what the game had there ([`SAVED`]). `holder`: what holds the bones' places in the
/// frame (the context's first field).
unsafe fn model_feed(frame: usize, holder: usize, now: u64) {
    let Some(feed) = FEED
        .read()
        .filter(|f| f.time_us != 0 && now.saturating_sub(f.time_us) < FEED_FRESH_US)
    else {
        M_STALE.fetch_add(1, Ordering::Relaxed);
        return;
    };
    if !plausible(frame) || !plausible(holder) {
        M_NONE.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let map = holder + MAP_IN_HOLDER;
    let mut saved = SAVED
        .read()
        .filter(|s| s.frame == frame)
        .unwrap_or(Saved::NONE);
    let (mut wrote, mut already) = (0, 0);
    for k in 0..2 {
        if feed.on[k] == 0 {
            continue;
        }
        for i in 0..3 {
            let at = frame
                + usize::from(
                    rd::<u16>(map + usize::from(feed.bone[k][i]) * FRAME_ENTRY + 2) & 0x7FFF,
                ) * 4;
            let (have, want) = (rd_bits(at), feed.q[k][i].map(f32::to_bits));
            if have == want {
                already += 1;
            } else if have == [u32::MAX; 4] {
                M_NONE.fetch_add(1, Ordering::Relaxed);
            } else if !(0.9..1.1).contains(
                &have
                    .iter()
                    .map(|b| f32::from_bits(*b))
                    .map(|v| v * v)
                    .sum::<f32>(),
            ) {
                M_ODD.fetch_add(1, Ordering::Relaxed);
            } else {
                let n = saved.n as usize;
                if n < saved.place.len() {
                    (saved.place[n], saved.orig[n], saved.wrote[n]) = (at, have, want);
                    saved.n += 1;
                    wr_q16(at, feed.q[k][i]);
                    wrote += 1;
                }
            }
        }
    }
    if wrote > 0 {
        saved.frame = frame;
        SAVED.write(saved);
        M_FED.fetch_add(1, Ordering::Relaxed);
    } else if already > 0 {
        M_ALREADY.fetch_add(1, Ordering::Relaxed);
    }
}

/// Before the pose function reads `frame` for the player: where the model's detour wrote the
/// arm into it and its value is still there, the game's value goes back.
unsafe fn model_restore(frame: usize) {
    let Some(saved) = SAVED.read().filter(|s| s.frame != 0) else {
        return;
    };
    if saved.frame == frame {
        for i in 0..(saved.n as usize).min(saved.place.len()) {
            if rd_bits(saved.place[i]) == saved.wrote[i] {
                wr_q16(saved.place[i], saved.orig[i].map(f32::from_bits));
            }
        }
        M_RESTORED.fetch_add(1, Ordering::Relaxed);
    } else {
        M_OTHER_FRAME.fetch_add(1, Ordering::Relaxed);
    }
    SAVED.write(Saved::NONE);
}

/// Whether arm `k` (0 left, 1 right) was posed here at the last pose call, not long before `now`.
fn arm_posed(k: usize, now: u64) -> bool {
    FEED.read().is_some_and(|f| {
        f.on[k] != 0 && f.time_us != 0 && now.saturating_sub(f.time_us) < FEED_FRESH_US
    })
}

/// How far up a line from `start` to `end` points (1 straight up, -1 straight down), if it has
/// a length.
fn line_up(start: [f32; 3], end: [f32; 3]) -> Option<f32> {
    let d = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let len = libm::sqrtf(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    (len.is_finite() && len > 1.0e-3).then(|| d[2] / len)
}

/// A ped's axes in the world (right, ahead, up) and its place, from the entity: three rows of
/// four at [`ENTITY_AXES`], then the place with its cells of 32 m in the last four bytes.
unsafe fn ped_axes(ped: usize) -> Option<([Vec3; 3], Vec3)> {
    if !plausible(ped) {
        return None;
    }
    let row = |i: usize| {
        Vec3::new(
            rd::<f32>(ped + ENTITY_AXES + 16 * i),
            rd::<f32>(ped + ENTITY_AXES + 16 * i + 4),
            rd::<f32>(ped + ENTITY_AXES + 16 * i + 8),
        )
    };
    let rows = [row(0), row(1), row(2)];
    let at = ped + ENTITY_PLACE;
    let place = Vec3::new(
        rd::<f32>(at) + 32.0 * f32::from(rd::<i16>(at + 12)),
        rd::<f32>(at + 4) + 32.0 * f32::from(rd::<i16>(at + 14)),
        rd::<f32>(at + 8),
    );
    axes_ok(&rows, place).then_some((rows, place))
}

/// Whether three rows are a turn (unit length, square to each other) and the place is a number.
fn axes_ok(rows: &[Vec3; 3], place: Vec3) -> bool {
    place.is_finite()
        && rows
            .iter()
            .all(|r| r.is_finite() && (0.98..1.02).contains(&r.length()))
        && rows[0].dot(rows[1]).abs() < 0.02
        && rows[0].dot(rows[2]).abs() < 0.02
        && rows[1].dot(rows[2]).abs() < 0.02
}

/// A point of the world among the ped's bones.
fn to_body(rows: &[Vec3; 3], place: Vec3, p: Vec3) -> Vec3 {
    let d = p - place;
    Vec3::new(d.dot(rows[0]), d.dot(rows[1]), d.dot(rows[2]))
}

/// A point among the ped's bones in the world.
fn to_world(rows: &[Vec3; 3], place: Vec3, o: Vec3) -> Vec3 {
    place + rows[0] * o.x + rows[1] * o.y + rows[2] * o.z
}

/// The turn whose three axes are `axes` (so that [`rotate`] takes x, y, z to them).
fn quat_of(axes: &[Vec3; 3]) -> [f32; 4] {
    let (m00, m01, m02) = (axes[0].x, axes[1].x, axes[2].x);
    let (m10, m11, m12) = (axes[0].y, axes[1].y, axes[2].y);
    let (m20, m21, m22) = (axes[0].z, axes[1].z, axes[2].z);
    let trace = m00 + m11 + m22;
    if trace > 0.0 {
        let s = libm::sqrtf(trace + 1.0) * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, s / 4.0]
    } else if m00 > m11 && m00 > m22 {
        let s = libm::sqrtf(1.0 + m00 - m11 - m22) * 2.0;
        [s / 4.0, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = libm::sqrtf(1.0 + m11 - m00 - m22) * 2.0;
        [(m01 + m10) / s, s / 4.0, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = libm::sqrtf(1.0 + m22 - m00 - m11) * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, s / 4.0, (m10 - m01) / s]
    }
}

/// A gun's record (turn, place in the world) that rides on the hand posed here (`mine`), as it
/// would be riding the same way on the game's own hand (`game`).
fn record_on_game_hand(
    rows: &[Vec3; 3],
    place: Vec3,
    game: &[f32; 7],
    mine: &[f32; 7],
    q: [f32; 4],
    p: Vec3,
) -> ([f32; 4], Vec3) {
    // Among the bones: from the hand posed here to the game's. In the world: the same, through
    // the ped's turn.
    let among = qmul(hand_of(game).0, conj(hand_of(mine).0));
    let ped = quat_of(rows);
    let world = qmul(ped, qmul(among, conj(ped)));
    let q2 = qmul(world, q);
    let n = libm::sqrtf(q2.iter().map(|v| v * v).sum::<f32>());
    (q2.map(|v| v / n), hand_move(rows, place, mine, game, p))
}

/// The detour of the function that keeps a weapon's muzzle record ([`RECORD_RVA`]): the game's
/// own, then the player's gun's record is looked at (and changed, see [`record_seen`]).
unsafe extern "system" fn record_detour(weapon: usize) -> usize {
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    let orig = RECORD.original();
    let out = if orig != 0 {
        let f: RecordFn = core::mem::transmute::<usize, RecordFn>(orig);
        f(weapon)
    } else {
        0
    };
    let mode = RECORD_MODE.load(Ordering::Relaxed);
    if mode != 0
        && HAND_AIM.load(Ordering::Relaxed) != 0
        && plausible(weapon)
        && rd::<u8>(weapon + REC_VALID) == 1
    {
        record_seen(weapon, mode);
    }
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    out
}

/// A weapon's record just written: if it is by the player's hands (posed here not long ago), it
/// is the player's gun's. Where it starts and points goes to the counts and is kept as the
/// gun's real line; with [`RECORD_FAKE`] and the gun on the hand posed here, the record is made
/// what it would be with the gun in the game's own hand.
unsafe fn record_seen(weapon: usize, mode: u32) {
    let now = viper_rt::sys::now_us();
    let Some(h) = HANDS
        .read()
        .filter(|h| h.time_us != 0 && now.saturating_sub(h.time_us) < FEED_FRESH_US)
    else {
        return;
    };
    let at = weapon + REC_PLACE;
    let cells = (f32::from(rd::<i16>(at + 12)), f32::from(rd::<i16>(at + 14)));
    let p = Vec3::new(
        rd::<f32>(at) + 32.0 * cells.0,
        rd::<f32>(at + 4) + 32.0 * cells.1,
        rd::<f32>(at + 8),
    );
    let q = rd_x(weapon + REC_TURN).q;
    if !p.is_finite() || !(0.98..1.02).contains(&q.iter().map(|v| v * v).sum::<f32>()) {
        return;
    }
    let Some((rows, place)) = ped_axes(PLAYER.load(Ordering::Relaxed)) else {
        return;
    };
    let o = to_body(&rows, place, p);
    let (hg, hm) = (hand_of(&h.game), hand_of(&h.mine));
    let (far_g, far_m) = ((o - hg.1).length(), (o - hm.1).length());
    if !(far_g < REC_NEAR_M || far_m < REC_NEAR_M) {
        return;
    }
    R_NEAR.fetch_add(1, Ordering::Relaxed);
    let d = rotate(q, Vec3::new(1.0, 0.0, 0.0));
    let db = Vec3::new(d.dot(rows[0]), d.dot(rows[1]), d.dot(rows[2]));
    let flat = |a: Vec3, b: Vec3| [a.x, a.y, a.z, b.x, b.y, b.z];
    let seen = [
        flat(in_hand(&h.game, o), rotate(conj(hg.0), db)),
        flat(in_hand(&h.mine, o), rotate(conj(hm.0), db)),
        flat(o, db),
    ];
    let mut st = R_STATS.read().unwrap_or(RecStats::NONE);
    for (k, row) in seen.iter().enumerate() {
        for (i, v) in row.iter().enumerate() {
            if st.n == 0 || *v < st.lo[k][i] {
                st.lo[k][i] = *v;
            }
            if st.n == 0 || *v > st.hi[k][i] {
                st.hi[k][i] = *v;
            }
        }
    }
    st.n += 1;
    R_STATS.write(st);
    // The same line in the weapon entity's own axes (the entity is the weapon's at +0x340).
    let entity = rd::<usize>(weapon + REC_ENTITY);
    let (entity, off, fwd) = match ped_axes(entity) {
        Some((er, ep)) => (
            entity,
            to_body(&er, ep, p),
            Vec3::new(d.dot(er[0]), d.dot(er[1]), d.dot(er[2])),
        ),
        None => (0, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0)),
    };
    REAL.write(Real {
        time_us: now,
        start: [p.x, p.y, p.z],
        dir: [d.x, d.y, d.z],
        entity,
        off: [off.x, off.y, off.z],
        fwd: [fwd.x, fwd.y, fwd.z],
    });
    if mode == RECORD_FAKE && far_m < HAND_TO_MUZZLE_M {
        let (q2, p2) = record_on_game_hand(&rows, place, &h.game, &h.mine, q, p);
        if p2.is_finite() && q2.iter().all(|v| v.is_finite()) {
            wr_q16(weapon + REC_TURN, q2);
            core::ptr::write_volatile(at as *mut f32, p2.x - 32.0 * cells.0);
            core::ptr::write_volatile((at + 4) as *mut f32, p2.y - 32.0 * cells.1);
            core::ptr::write_volatile((at + 8) as *mut f32, p2.z);
            R_FAKED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// For the log: the muzzle record's detour and what it saw.
fn record_note() -> String {
    let l = |a: &AtomicU32| a.load(Ordering::Relaxed);
    let mode = ["off", "watch", "fake"][(l(&RECORD_MODE) as usize).min(2)];
    let mut s = format!(
        " | muzzle record (aim_record {mode}; detour {}): {} written by the player's hands, {} made as the game wants them, {} shots given the gun's real line",
        if RECORD.installed() { "in" } else { "not in" },
        l(&R_NEAR),
        l(&R_FAKED),
        l(&V_REAL)
    );
    if let Some(st) = R_STATS.read().filter(|st| st.n != 0) {
        for (k, name) in [
            "in the game's hand's axes",
            "in the axes of the hand posed here",
            "among the ped's bones",
        ]
        .into_iter()
        .enumerate()
        {
            let r = |i: usize| format!("{:.3}..{:.3}", st.lo[k][i], st.hi[k][i]);
            s.push_str(&format!(
                "; {name} it starts at [{}, {}, {}] and points [{}, {}, {}]",
                r(0),
                r(1),
                r(2),
                r(3),
                r(4),
                r(5)
            ));
        }
    }
    s
}

fn hand_of(h: &[f32; 7]) -> ([f32; 4], Vec3) {
    ([h[0], h[1], h[2], h[3]], Vec3::new(h[4], h[5], h[6]))
}

/// A point among the body's bones in a hand's own axes.
fn in_hand(h: &[f32; 7], o: Vec3) -> Vec3 {
    let (q, t) = hand_of(h);
    rotate(conj(q), o - t)
}

/// A point of the world that rides on the hand as the game posed it (`game`), where it is when
/// it rides the same way on the hand posed here (`mine`); the ped's axes and place as given.
fn hand_move(rows: &[Vec3; 3], place: Vec3, game: &[f32; 7], mine: &[f32; 7], p: Vec3) -> Vec3 {
    let (q, t) = hand_of(mine);
    to_world(
        rows,
        place,
        t + rotate(q, in_hand(game, to_body(rows, place, p))),
    )
}

/// The detour of the function that says where a shot goes ([`VECTOR_RVA`]): for the player,
/// while the right arm is posed here and `hand_aim` is on, the shot is taken from the gun (the
/// game's own way for other peds), and the line the game gives (from its own pose of the gun)
/// goes to where the gun is in the hand posed here; everything else runs as it was.
unsafe extern "system" fn vector_detour(
    ctx: usize,
    start: usize,
    end: usize,
    target: usize,
    a: usize,
    b: usize,
    c: usize,
) -> usize {
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    V_CALLS.fetch_add(1, Ordering::Relaxed);
    let player = PLAYER.load(Ordering::Relaxed);
    let mine = player != 0 && plausible(ctx) && rd::<usize>(ctx + SHOT_PED) == player;
    let mut set = false;
    if mine {
        V_MINE.fetch_add(1, Ordering::Relaxed);
        if HAND_AIM.load(Ordering::Relaxed) != 0 {
            if !arm_posed(1, viper_rt::sys::now_us()) {
                V_NO_ARM.fetch_add(1, Ordering::Relaxed);
            } else if rd::<u8>(ctx + SHOT_FLAGS) & SHOT_FROM_GUN != 0 {
                V_ALREADY.fetch_add(1, Ordering::Relaxed);
            } else {
                core::ptr::write_volatile(
                    (ctx + SHOT_FLAGS) as *mut u8,
                    rd::<u8>(ctx + SHOT_FLAGS) | SHOT_FROM_GUN,
                );
                set = true;
            }
        }
    }
    let orig = VECTOR.original();
    let out = if orig != 0 {
        let f: VectorFn = core::mem::transmute::<usize, VectorFn>(orig);
        f(ctx, start, end, target, a, b, c)
    } else {
        0
    };
    if set {
        core::ptr::write_volatile(
            (ctx + SHOT_FLAGS) as *mut u8,
            rd::<u8>(ctx + SHOT_FLAGS) & !SHOT_FROM_GUN,
        );
        V_GUN.fetch_add(1, Ordering::Relaxed);
        if out & 0xFF != 0 && plausible(start) && plausible(end) {
            // The game took the line from its own pose of the gun: the same line on the hand
            // posed here.
            let v = |at: usize| Vec3::new(rd::<f32>(at), rd::<f32>(at + 4), rd::<f32>(at + 8));
            let (s, e) = (v(start), v(end));
            let hands = HANDS.read().filter(|h| {
                h.time_us != 0 && viper_rt::sys::now_us().saturating_sub(h.time_us) < FEED_FRESH_US
            });
            match (hands, ped_axes(player)) {
                (Some(h), Some((rows, place))) if s.is_finite() && e.is_finite() => {
                    let (so, eo) = (to_body(&rows, place, s), to_body(&rows, place, e));
                    let (sl, el) = (in_hand(&h.game, so), in_hand(&h.game, eo));
                    let far = (so - hand_of(&h.game).1).length();
                    let along = unit(el - sl).unwrap_or(Vec3::new(0.0, 0.0, 0.0));
                    // With the record made as the game wants it, the line it gave is the game's
                    // own hand's: the gun's real line goes back instead.
                    let real = REAL.read().filter(|r| {
                        RECORD_MODE.load(Ordering::Relaxed) == RECORD_FAKE
                            && r.time_us != 0
                            && viper_rt::sys::now_us().saturating_sub(r.time_us) < FEED_FRESH_US
                    });
                    let moved = real.is_some()
                        || (HAND_MOVE.load(Ordering::Relaxed) != 0 && far < HAND_TO_MUZZLE_M);
                    let (mut s2, mut e2) = (s, e);
                    if let Some(r) = real {
                        s2 = Vec3::new(r.start[0], r.start[1], r.start[2]);
                        e2 = s2 + Vec3::new(r.dir[0], r.dir[1], r.dir[2]) * (e - s).length();
                        V_REAL.fetch_add(1, Ordering::Relaxed);
                    } else if moved {
                        (s2, e2) = (
                            hand_move(&rows, place, &h.game, &h.mine, s),
                            hand_move(&rows, place, &h.game, &h.mine, e),
                        );
                    }
                    if moved {
                        for (at, p) in [(start, s2), (end, e2)] {
                            core::ptr::write_volatile(at as *mut f32, p.x);
                            core::ptr::write_volatile((at + 4) as *mut f32, p.y);
                            core::ptr::write_volatile((at + 8) as *mut f32, p.z);
                        }
                        V_MOVED.fetch_add(1, Ordering::Relaxed);
                    } else if HAND_MOVE.load(Ordering::Relaxed) != 0 {
                        V_FAR.fetch_add(1, Ordering::Relaxed);
                    }
                    let (sm, em) = (in_hand(&h.mine, so), in_hand(&h.mine, eo));
                    let (am, ab) = (
                        unit(em - sm).unwrap_or(Vec3::new(0.0, 0.0, 0.0)),
                        unit(eo - so).unwrap_or(Vec3::new(0.0, 0.0, 0.0)),
                    );
                    let (hg, hm) = (hand_of(&h.game).1, hand_of(&h.mine).1);
                    SHOT.write(Shot {
                        have: SHOT_SERIAL.fetch_add(1, Ordering::Relaxed) + 1,
                        moved: if real.is_some() { 2 } else { u32::from(moved) },
                        game: [s.x, s.y, s.z, e.x, e.y, e.z],
                        out: [s2.x, s2.y, s2.z, e2.x, e2.y, e2.z],
                        hand_m: far,
                        muzzle: [sl.x, sl.y, sl.z],
                        along: [along.x, along.y, along.z],
                        cycle_us: (viper_rt::sys::now_us() % 8_000_000) as u32,
                        body: [so.x, so.y, so.z, ab.x, ab.y, ab.z],
                        hands: [hg.x, hg.y, hg.z, hm.x, hm.y, hm.z],
                        mine: [sm.x, sm.y, sm.z, am.x, am.y, am.z],
                    });
                }
                _ => {
                    V_NO_HANDS.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
    if mine {
        if out & 0xFF == 0 {
            V_FAILED.fetch_add(1, Ordering::Relaxed);
        } else if plausible(start) && plausible(end) {
            let line = [
                rd::<f32>(start),
                rd::<f32>(start + 4),
                rd::<f32>(start + 8),
                rd::<f32>(end),
                rd::<f32>(end + 4),
                rd::<f32>(end + 8),
            ];
            for (slot, v) in V_LAST.iter().zip(line) {
                slot.store(v.to_bits(), Ordering::Relaxed);
            }
            if let Some(up) = line_up([line[0], line[1], line[2]], [line[3], line[4], line[5]]) {
                // Kept as thousandths above -1, so that 0 means nothing seen yet.
                let t = ((up + 1.0) * 1000.0) as u32 + 1;
                V_UP[0].fetch_max(t, Ordering::Relaxed);
                if V_UP[1].load(Ordering::Relaxed) == 0 || t < V_UP[1].load(Ordering::Relaxed) {
                    V_UP[1].store(t, Ordering::Relaxed);
                }
            }
        }
    }
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    out
}

/// For the log: one shot taken from the gun.
fn shot_text(shot: &Shot) -> String {
    let (g, o) = (shot.game, shot.out);
    let up = |l: [f32; 6]| line_up([l[0], l[1], l[2]], [l[3], l[4], l[5]]).unwrap_or(0.0);
    let v = |a: &[f32]| format!("[{:.3}, {:.3}, {:.3}]", a[0], a[1], a[2]);
    let far = |a: &[f32], b: &[f32]| {
        libm::sqrtf(
            (a[0] - b[0]) * (a[0] - b[0])
                + (a[1] - b[1]) * (a[1] - b[1])
                + (a[2] - b[2]) * (a[2] - b[2]),
        )
    };
    let t = shot.cycle_us as f32 / 1.0e6;
    format!(
        "at {:.2} s of the test hands' 8 s ({}), {}: the game's line from [{:.2}, {:.2}, {:.2}] to [{:.2}, {:.2}, {:.2}] (up {:.2}); among the ped's bones it starts at {} and points {}; the game's hand at {}, {:.2} m from the start: in its axes the line starts at {} and points {}; the hand posed here at {}, {:.2} m from the start: in its axes the line starts at {} and points {}; the line given back from [{:.2}, {:.2}, {:.2}] to [{:.2}, {:.2}, {:.2}] (up {:.2})",
        t,
        if t < 4.0 { "raised" } else { "in front" },
        ["left as the game gave it", "moved to the hand posed here", "given the gun's real line"][(shot.moved as usize).min(2)],
        g[0],
        g[1],
        g[2],
        g[3],
        g[4],
        g[5],
        up(g),
        v(&shot.body[..3]),
        v(&shot.body[3..]),
        v(&shot.hands[..3]),
        shot.hand_m,
        v(&shot.muzzle),
        v(&shot.along),
        v(&shot.hands[3..]),
        far(&shot.body[..3], &shot.hands[3..]),
        v(&shot.mine[..3]),
        v(&shot.mine[3..]),
        o[0],
        o[1],
        o[2],
        o[3],
        o[4],
        o[5],
        up(o)
    )
}

/// A line for the log when the player has fired from the gun since the last call.
pub fn shot_line() -> Option<String> {
    let shot = SHOT
        .read()
        .filter(|x| x.have != 0 && x.have != SHOT_TOLD.load(Ordering::Relaxed))?;
    SHOT_TOLD.store(shot.have, Ordering::Relaxed);
    Some(format!("vr aim: shot {} {}", shot.have, shot_text(&shot)))
}

/// For the log: the shots' detour and its counts.
fn vector_note() -> String {
    let l = |a: &AtomicU32| a.load(Ordering::Relaxed);
    let v = |i: usize| f32::from_bits(V_LAST[i].load(Ordering::Relaxed));
    let mut s = format!(
        " | shots (hand_aim {}, hand_move {}; detour {}): {} lines asked for, {} for the player: {} taken from the gun in the hand (flag there already {}, right arm not posed here {}), no line {}",
        if l(&HAND_AIM) != 0 { "on" } else { "off" },
        if l(&HAND_MOVE) != 0 { "on" } else { "off" },
        if VECTOR.installed() { "in" } else { "not in" },
        l(&V_CALLS),
        l(&V_MINE),
        l(&V_GUN),
        l(&V_ALREADY),
        l(&V_NO_ARM),
        l(&V_FAILED)
    );
    if l(&V_UP[0]) != 0 {
        let up = |t: u32| (t as f32 - 1.0) / 1000.0 - 1.0;
        let d = [v(3) - v(0), v(4) - v(1), v(5) - v(2)];
        let len = libm::sqrtf(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
        s.push_str(&format!(
            "; last from [{:.2}, {:.2}, {:.2}] to [{:.2}, {:.2}, {:.2}] ({:.1} m, up {:.2}); up between {:.2} and {:.2}",
            v(0),
            v(1),
            v(2),
            v(3),
            v(4),
            v(5),
            len,
            line_up([v(0), v(1), v(2)], [v(3), v(4), v(5)]).unwrap_or(0.0),
            up(l(&V_UP[1])),
            up(l(&V_UP[0]))
        ));
    }
    s.push_str(&format!("; line moved to the hand posed here {} (the game's hand not at the line's start {}, no hands or ped axes {})", l(&V_MOVED), l(&V_FAR), l(&V_NO_HANDS)));
    if let Some(shot) = SHOT.read().filter(|x| x.have != 0) {
        s.push_str("; last one ");
        s.push_str(&shot_text(&shot));
    }
    s
}

/// For the log: the model's detour and its counts.
fn model_note() -> String {
    let l = |a: &AtomicU32| a.load(Ordering::Relaxed);
    let mode = ["leave", "feed", "skip"][(l(&MODEL_MODE) as usize).min(2)];
    let mut s = format!(
        " | the models on the frame (arm_model {mode}; detour {}): {} calls for the player, the arm written first in {} (there already {}, no fresh arm {}, bones with no turn in the frame {}, values that are no turn {}), not run {}; before the pose: the game's values put back {} times, posed from another frame {}; models:",
        if MODEL.installed() { "in" } else { "not in" },
        l(&M_CALLS),
        l(&M_FED),
        l(&M_ALREADY),
        l(&M_STALE),
        l(&M_NONE),
        l(&M_ODD),
        l(&M_SKIPPED),
        l(&M_RESTORED),
        l(&M_OTHER_FRAME)
    );
    for item in M_ITEMS
        .iter()
        .map(|a| a.load(Ordering::Relaxed))
        .filter(|v| *v != 0)
    {
        s.push_str(&format!(" {item:#x}"));
        if !readable(item, 0x80) {
            continue;
        }
        // SAFETY: readable just now; what is read is only printed.
        let (desc, model) = unsafe { (rd::<usize>(item), rd::<usize>(item + 0x18)) };
        if plausible(desc) && readable(desc, 0xE0) {
            // SAFETY: as above.
            let c = unsafe {
                [
                    rd::<u32>(desc + 0x1C),
                    rd::<u32>(desc + 0x5C),
                    rd::<u32>(desc + 0x9C),
                    rd::<u32>(desc + 0xDC),
                ]
            };
            s.push_str(&format!(
                " (inputs: {} from the frame, {} from bones, {} and {} others",
                c[0], c[1], c[2], c[3]
            ));
            if plausible(model) && readable(model, 0x58) {
                // SAFETY: as above.
                let m = unsafe {
                    (
                        rd::<u32>(model + 0x40),
                        rd::<u32>(model + 0x44),
                        rd::<u16>(model + 0x50),
                    )
                };
                s.push_str(&format!("; sizes {} and {}, kind {}", m.0, m.1, m.2));
            }
            s.push(')');
        }
        // What the model reads of the bones (game+0x6ea2a0): a list of 16-byte entries at
        // [binding+0x60], [binding+0x5c] of them: what is read (a hash), the bone, where it goes.
        // SAFETY: readable just now; what is read is only printed.
        let binding = unsafe { rd::<usize>(item + MODEL_BINDING) };
        if !plausible(binding) || !readable(binding, 0x78) {
            continue;
        }
        // SAFETY: as above.
        let (n, list) = unsafe {
            (
                rd::<u32>(binding + 0x5C) as usize,
                rd::<usize>(binding + 0x60),
            )
        };
        if n == 0 || n > 4096 || !plausible(list) || !readable(list, n * 16) {
            continue;
        }
        let arm = FEED.read().map(|f| f.bone).unwrap_or([[u16::MAX; 3]; 2]);
        let (mut of_arm, mut last) = (0, u32::MAX);
        s.push_str(&format!("; reads {n} values of bones (r a turn, t and o other things; * a bone of the arms written here):"));
        for i in 0..n {
            // SAFETY: as above.
            let (what, bone) = unsafe { (rd::<u32>(list + i * 16), rd::<u32>(list + i * 16 + 4)) };
            let mine = arm.iter().flatten().any(|b| u32::from(*b) == bone);
            of_arm += usize::from(mine);
            if i < MODEL_BONES_TOLD || mine && bone != last {
                let kind = match what {
                    0x98E1_750C => 'r',
                    0xF791_A95F => 't',
                    0x7AAA_9F60 => 'o',
                    _ => '?',
                };
                s.push_str(&format!(
                    " {}{kind}{}",
                    if mine { "*" } else { "" },
                    bone as i32
                ));
            }
            last = bone;
        }
        s.push_str(&format!("; {of_arm} of them of the arms"));
    }
    s
}

/// Where `skel` is in [`OTHERS`] (put there when new), `None` when the list is full.
fn other_index(skel: usize) -> Option<usize> {
    for (i, slot) in OTHERS.iter().enumerate() {
        match slot.compare_exchange(0, skel, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return Some(i),
            Err(have) if have == skel => return Some(i),
            Err(_) => {}
        }
    }
    None
}

/// A skeleton made from the player's body data, just posed by the game: if its bones are where
/// the player's were at the player's last call (the same pose: it is the player's own, drawn
/// apart, not another ped with the same body), its arms go where the player's go. It may have
/// only some of the body's bones: a bone's entry is found through the 16-bit list after the
/// objects (the pose function's own way; -1: not there). Only the body's bones are touched
/// (the same index means the same bone there); the locals of the arm's bones are rewritten
/// when their parent is there too.
///
/// `i`: the skeleton's place in [`OTHERS`], for the counts.
unsafe fn pose_twin(skel: usize, i: usize) {
    let Some(goals) = GOALS.read() else { return };
    let Some(kept) = MINE_AT.read().filter(|k| k.have != 0) else {
        return;
    };
    let mine = SKEL.load(Ordering::Acquire);
    let Some(rig) = RIG.read().filter(|r| r.skel == mine && mine != 0) else {
        return;
    };
    let now = if goals.mode == OFF {
        0
    } else {
        viper_rt::sys::now_us()
    };
    twin_arms(skel, i, &goals, &kept, &rig, now);
}

/// [`pose_twin`] with what it reads from this mod's own state given (`now`: the clock, us).
unsafe fn twin_arms(skel: usize, i: usize, goals: &Goals, kept: &Kept, rig: &Rig, now: u64) {
    let (n, total, primary) = (
        rd::<u32>(skel + nm::SKEL_ACTIVE_BONES) as usize,
        rd::<u32>(skel + nm::SKEL_TOTAL_BONES) as usize,
        rd::<u32>(skel + nm::SKEL_PRIMARY_BONES) as usize,
    );
    let buf: usize = rd(skel + nm::SKEL_BUFFER);
    if n == 0
        || n > MAX_BONES as usize
        || total > MAX_BONES as usize
        || primary > total
        || !plausible(buf)
    {
        return;
    }
    let slots = buf + (2 * n + 1) * nm::TRANSFORM_V_SIZE;
    let slot = |b: u16| -> Option<usize> {
        if usize::from(b) >= primary {
            return None;
        }
        let s = rd::<i16>(slots + 2 * usize::from(b));
        (s >= 0 && (s as usize) < n).then_some(s as usize)
    };
    let local = |s: usize| buf + s * nm::TRANSFORM_V_SIZE;
    let object = |s: usize| buf + (n + 1 + s) * nm::TRANSFORM_V_SIZE;
    let was = |b: u16| {
        Vec3::new(
            kept.at[usize::from(b)][0],
            kept.at[usize::from(b)][1],
            kept.at[usize::from(b)][2],
        )
    };
    // Its pose against the player's.
    let have = (kept.have as usize).min(KEPT).min(primary);
    let (mut there, mut same) = (0u32, 0u32);
    for b in 0..have as u16 {
        if let Some(s) = slot(b) {
            there += 1;
            if (rd_x(object(s)).t - was(b)).length() <= SAME_POSE_M {
                same += 1;
            }
        }
    }
    O_MATCH[i].store(
        (same.min(0xFFFF) << 16) | there.min(0xFFFF),
        Ordering::Relaxed,
    );
    let (mut mask, mut worst) = (0u32, 0.0f32);
    for (k, arm) in rig.arms.iter().enumerate() {
        for (j, b) in [arm.upper, arm.fore, arm.hand].into_iter().enumerate() {
            if arm.ok != 0 && usize::from(b) < have {
                if let Some(s) = slot(b) {
                    mask |= 1 << (3 * k + j);
                    worst = worst.max((rd_x(object(s)).t - was(b)).length());
                }
            }
        }
    }
    O_ARMS[i].store(
        mask | (((worst * 1000.0).min(8_000_000.0) as u32) << 8),
        Ordering::Relaxed,
    );
    if goals.mode == OFF || TWINS.load(Ordering::Relaxed) == 0 {
        return;
    }
    if goals.mode == LIVE && now.saturating_sub(goals.time_us) > STALE_US {
        return;
    }
    // The player's own: nine in ten of its bones where the player's are, and the arms' bones too.
    if there < 8 || same * 10 < there * 9 || worst > SAME_POSE_M {
        O_OTHER_POSE[i].fetch_add(1, Ordering::Relaxed);
        return;
    }
    if usize::from(rig.head) >= have {
        return;
    }
    let head = was(rig.head);
    // The entries (objects) of a list's bones that are here.
    fn first(list: &[u16], count: u16) -> &[u16] {
        &list[..usize::from(count).min(list.len())]
    }
    for (k, arm) in rig.arms.iter().enumerate() {
        if goals.on[k] == 0 || arm.ok == 0 {
            continue;
        }
        let (Some(us), Some(fs), Some(hs)) = (slot(arm.upper), slot(arm.fore), slot(arm.hand))
        else {
            O_NO_ARM[i].fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let (s, e, w) = (rd_x(object(us)).t, rd_x(object(fs)).t, rd_x(object(hs)).t);
        let goal = if goals.mode == SIM {
            head + sim_goal(k, now)
        } else {
            Vec3::new(goals.at[k][0], goals.at[k][1], goals.at[k][2])
        };
        let pole = Vec3::new(if k == 0 { -0.5 } else { 0.5 }, -0.4, -1.0);
        let bend = match solve(s, e, w, goal, pole) {
            Some(b) if (goal - s).length() < MAX_GOAL_M => b,
            _ => continue,
        };
        for at in first(&arm.below_upper, arm.n_upper)
            .iter()
            .filter_map(|d| slot(*d))
            .map(object)
        {
            let x = rd_x(at);
            wr_q(at, qmul(bend.upper, x.q));
            wr_t(at, s + rotate(bend.upper, x.t - s));
        }
        let follow = f32::from_bits(SHOULDER.load(Ordering::Relaxed));
        if let (true, Some(cs)) = (follow > 0.0, slot(arm.upper_parent)) {
            let c = rd_x(object(cs)).t;
            for at in first(&arm.near, arm.n_near)
                .iter()
                .filter_map(|d| slot(*d))
                .map(object)
            {
                let x = rd_x(at);
                let weight = follow * shoulder_weight(x.t, s, e, c);
                if weight > 0.0 {
                    let turn = part(bend.upper, weight);
                    wr_q(at, qmul(turn, x.q));
                    wr_t(at, s + rotate(turn, x.t - s));
                }
            }
        }
        for at in first(&arm.below_fore, arm.n_fore)
            .iter()
            .filter_map(|d| slot(*d))
            .map(object)
        {
            let x = rd_x(at);
            wr_q(at, qmul(bend.fore, x.q));
            wr_t(at, bend.elbow + rotate(bend.fore, x.t - bend.elbow));
        }
        let relocal = |bone: usize, parent: u16| {
            if let Some(ps) = slot(parent) {
                let (p, o) = (rd_x(object(ps)), rd_x(object(bone)));
                wr_q(local(bone), qmul(conj(p.q), o.q));
            }
        };
        relocal(us, arm.upper_parent);
        relocal(fs, arm.fore_parent);
        // The hand, by its own directions as the player's skeleton told them (its fingers may
        // not be here).
        let want = if goals.mode == SIM {
            Some(sim_turn(k, now))
        } else {
            let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
            (goals.turn[k] != 0).then(|| (v(goals.along[k]), v(goals.thumb[k])))
        };
        if let (Some((along, thumb)), true) = (want, kept.axes_ok[k] != 0) {
            let a = kept.axes[k];
            let (f, t) = (Vec3::new(a[0], a[1], a[2]), Vec3::new(a[3], a[4], a[5]));
            let hx = rd_x(object(hs));
            if let Some(turn) = frame_turn(rotate(hx.q, f), rotate(hx.q, t), along, thumb) {
                for at in first(&arm.below_hand, arm.n_hand)
                    .iter()
                    .filter_map(|d| slot(*d))
                    .map(object)
                {
                    let x = rd_x(at);
                    wr_q(at, qmul(turn, x.q));
                    wr_t(at, hx.t + rotate(turn, x.t - hx.t));
                }
                relocal(hs, arm.hand_parent);
            }
        }
        O_WROTE[i].fetch_add(1, Ordering::Relaxed);
    }
}

/// For the log: the other skeletons seen, one by one.
fn twin_note() -> String {
    let l = |a: &AtomicU32| a.load(Ordering::Relaxed);
    let mut s = String::new();
    for (i, slot) in OTHERS.iter().enumerate() {
        let skel = slot.load(Ordering::Relaxed);
        if skel == 0 {
            break;
        }
        s.push_str(&format!(" {skel:#x}"));
        // SAFETY: read only when the memory is there (the skeleton may be gone by now).
        unsafe {
            if readable(skel, nm::SKEL_ACTIVE_BONES + 4) {
                s.push_str(&format!(
                    " ({} of {} bones, {} the body's, {} sub-skeletons)",
                    rd::<u32>(skel + nm::SKEL_ACTIVE_BONES),
                    rd::<u32>(skel + nm::SKEL_TOTAL_BONES),
                    rd::<u32>(skel + nm::SKEL_PRIMARY_BONES),
                    rd::<u32>(skel + nm::SKEL_NUM_SUB_SKELS)
                ));
            }
        }
        let (m, a) = (l(&O_MATCH[i]), l(&O_ARMS[i]));
        let arms: String = (0..6)
            .map(|j| {
                if a & (1 << j) != 0 {
                    ['u', 'f', 'h'][j % 3]
                } else {
                    '-'
                }
            })
            .collect();
        s.push_str(&format!(
            ": {} calls, {} from the player's frame, {} with the player's body; last: {} body bones there, {} where the player's were, arm bones L {} R {} at most {} mm off; arms written {}, pose not the player's {}, arm not there {};",
            l(&O_CALLS[i]),
            l(&O_FRAME[i]),
            l(&O_BODY[i]),
            m & 0xFFFF,
            m >> 16,
            &arms[..3],
            &arms[3..],
            a >> 8,
            l(&O_WROTE[i]),
            l(&O_OTHER_POSE[i]),
            l(&O_NO_ARM[i])
        ));
    }
    if s.is_empty() {
        s.push_str(" none");
    }
    let lost = l(&O_LOST);
    if lost != 0 {
        s.push_str(&format!(" (and {lost} calls for others not told apart)"));
    }
    s
}

/// Keeps `v` in the first free place of `list` unless it is there (a full list keeps its own).
fn keep(list: &[AtomicUsize; 4], v: usize) {
    for slot in list {
        match slot.compare_exchange(0, v, Ordering::AcqRel, Ordering::Relaxed) {
            Ok(_) => return,
            Err(have) if have == v => return,
            Err(_) => {}
        }
    }
}

/// Where a bone's rotation is in the animation's frame, if the frame has it and it is what the
/// game has just put in the bone's local entry (`local`, bit for bit): else the layout is not as
/// read, and nothing is written there.
unsafe fn frame_place(frame: usize, map: usize, bone: u16, local: [f32; 4]) -> Option<usize> {
    if FRAME_WRITE.load(Ordering::Relaxed) == 0 || !plausible(frame) || !plausible(map) {
        return None;
    }
    let at = frame + usize::from(rd::<u16>(map + usize::from(bone) * FRAME_ENTRY + 2) & 0x7FFF) * 4;
    if at & 15 != 0 {
        FRAME_MISFITS.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let have: [u32; 4] = [rd(at), rd(at + 4), rd(at + 8), rd(at + 12)];
    if have == [u32::MAX; 4] {
        FRAME_EMPTY.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    if have != local.map(f32::to_bits) {
        FRAME_MISFITS.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    Some(at)
}

/// How much of the upper arm's turn a helper bone of the shoulder at `p` takes (0 to 1). `s`
/// the shoulder, `e` the elbow, `c` where the upper arm's parent is (the collarbone's start).
/// Along the arm (a quarter of the way to the elbow and further): all. Near the joint, or out
/// past it away from the neck: half. Towards the neck, above or behind: none (0.9.1 turned
/// those and dented the collar).
pub fn shoulder_weight(p: Vec3, s: Vec3, e: Vec3, c: Vec3) -> f32 {
    let dot = |a: Vec3, b: Vec3| a.x * b.x + a.y * b.y + a.z * b.z;
    let v = p - s;
    let arm = e - s;
    let len2 = dot(arm, arm);
    let along = if len2 > 1.0e-6 {
        (dot(v, arm) / len2 / 0.25).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let out = unit(s - c).map_or(0.0, |o| (dot(v, o) / 0.04).clamp(0.0, 1.0));
    let joint = if v.length() < 0.03 { 1.0 } else { 0.0 };
    along.max(0.5 * out).max(0.5 * joint)
}

/// Where the test puts a hand (`k`: 0 left, 1 right), from the head bone, in the ped's axes.
/// Four seconds raised at the sides (seen from behind, in third person), then four in front of
/// the chest (seen in first person), circling once every two seconds.
fn sim_goal(k: usize, now_us: u64) -> Vec3 {
    let side = if k == 0 { -1.0 } else { 1.0 };
    let phase = (now_us % 2_000_000) as f32 / 2_000_000.0 * core::f32::consts::TAU;
    let (s, c) = (libm::sinf(phase), libm::cosf(phase));
    if now_us % 8_000_000 < 4_000_000 {
        Vec3::new(side * (0.42 + 0.08 * c), 0.15, 0.12 * s)
    } else {
        Vec3::new(side * (0.16 + 0.08 * c), 0.40, -0.22 + 0.10 * s)
    }
}

/// Where the test points a hand (`k`: 0 left, 1 right): its fingers and its thumb's side, in the
/// ped's axes. Raised at the sides: fingers up, palms ahead (the thumbs towards the head). In
/// front of the chest: fingers ahead, thumbs up (the palms face each other), the fingers swept
/// once every two seconds some 19 degrees to each side and 14 up and down (0.9.13: what a gun
/// in the hand points at changes with it).
fn sim_turn(k: usize, now_us: u64) -> (Vec3, Vec3) {
    if now_us % 8_000_000 < 4_000_000 {
        (
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(if k == 0 { 1.0 } else { -1.0 }, 0.0, 0.0),
        )
    } else {
        let phase = (now_us % 2_000_000) as f32 / 2_000_000.0 * core::f32::consts::TAU;
        (
            Vec3::new(0.35 * libm::cosf(phase), 1.0, 0.25 * libm::sinf(phase)),
            Vec3::new(0.0, 0.0, 1.0),
        )
    }
}

unsafe fn pose_arms(skel: usize, frame: usize, map: usize) {
    let Some(goals) = GOALS.read() else { return };
    if goals.mode == OFF {
        return;
    }
    let Some(rig) = RIG.read().filter(|r| r.skel == skel) else {
        return;
    };
    let n = rd::<u32>(skel + nm::SKEL_ACTIVE_BONES);
    let buf: usize = rd(skel + nm::SKEL_BUFFER);
    if n == 0 || n > MAX_BONES || n != rig.bones || !plausible(buf) || u32::from(rig.head) >= n {
        BAD_SIZE.fetch_add(1, Ordering::Relaxed);
        return;
    }
    // The pose is the game's here: what follows its arms without hanging from them?
    follow_step(skel, &rig, n, buf);
    let extra = EXTRA
        .read()
        .filter(|e| FOLLOW.load(Ordering::Relaxed) != 0 && e.skel == skel && e.bones == n);
    let now = viper_rt::sys::now_us();
    if goals.mode == LIVE && now.saturating_sub(goals.time_us) > STALE_US {
        STALE.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let local = |i: u16| buf + i as usize * nm::TRANSFORM_V_SIZE;
    let object = |i: u16| buf + (n as usize + 1 + i as usize) * nm::TRANSFORM_V_SIZE;
    let head = rd_x(object(rig.head)).t;
    let mut seen = SEEN.read().filter(|s| s.have == 0).map(|mut s| {
        let root = rd_x(buf + n as usize * nm::TRANSFORM_V_SIZE);
        s.bones = n;
        s.root = [
            root.q[0], root.q[1], root.q[2], root.q[3], root.t.x, root.t.y, root.t.z,
        ];
        s.head = [head.x, head.y, head.z];
        s
    });
    // The body's bones as the game posed them, for the twins ([`pose_twin`]).
    let mut kept = MINE_AT.read().unwrap_or(Kept {
        have: 0,
        at: [[0.0; 3]; KEPT],
        axes: [[0.0; 6]; 2],
        axes_ok: [0; 2],
    });
    kept.have = rd::<u32>(skel + nm::SKEL_PRIMARY_BONES)
        .min(n)
        .min(KEPT as u32);
    for b in 0..kept.have as u16 {
        let t = rd_x(object(b)).t;
        kept.at[usize::from(b)] = [t.x, t.y, t.z];
    }
    let (mut wrote, mut followed) = (false, 0u32);
    let mut feed = Feed {
        time_us: now,
        on: [0; 2],
        bone: [[0; 3]; 2],
        q: [[[0.0; 4]; 3]; 2],
    };
    for (k, arm) in rig.arms.iter().enumerate() {
        if goals.on[k] == 0 || arm.ok == 0 {
            continue;
        }
        let bones = [
            arm.upper,
            arm.fore,
            arm.hand,
            arm.upper_parent,
            arm.fore_parent,
            arm.hand_parent,
        ];
        if bones.iter().any(|b| u32::from(*b) >= n) {
            BAD_SIZE.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        let (po, uo, ul) = (
            rd_x(object(arm.upper_parent)),
            rd_x(object(arm.upper)),
            rd_x(local(arm.upper)),
        );
        if !((po.t + rotate(po.q, ul.t)) - uo.t).length().lt(&CHECK_M) {
            MISFITS.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        // The bones that follow this arm without hanging from it, by how far along it: `ex[0]`
        // turn with the upper arm, `ex[1]` with the forearm too, `ex[2]` with the hand too.
        let (mut ex, mut nx) = ([[0u16; MAX_EXTRA]; 3], [0usize; 3]);
        if let Some(e) = extra.as_ref() {
            for i in 0..(e.n as usize).min(MAX_EXTRA) {
                let (side, part) = (usize::from(e.seg[i]) / 3, usize::from(e.seg[i]) % 3);
                if side == k && u32::from(e.bone[i]) < n {
                    for p in 0..=part {
                        ex[p][nx[p]] = e.bone[i];
                        nx[p] += 1;
                    }
                }
            }
        }
        followed += nx[0] as u32;
        // Where the three bones' rotations are in the frame (before their locals are changed).
        let places =
            [arm.upper, arm.fore, arm.hand].map(|b| frame_place(frame, map, b, rd_x(local(b)).q));
        if places[0].is_some()
            && ul.q.map(f32::to_bits) == [0, 1, 2, 3].map(|i| LAST_Q[k][i].load(Ordering::Relaxed))
        {
            FRAME_KEPT.fetch_add(1, Ordering::Relaxed);
        }
        let hand_game = rd_x(object(arm.hand));
        let (s, e, w) = (uo.t, rd_x(object(arm.fore)).t, hand_game.t);
        let goal = if goals.mode == SIM {
            head + sim_goal(k, now)
        } else {
            Vec3::new(goals.at[k][0], goals.at[k][1], goals.at[k][2])
        };
        // The elbow: down, a little out and back (the ped's axes: x right, y ahead, z up).
        let pole = Vec3::new(if k == 0 { -0.5 } else { 0.5 }, -0.4, -1.0);
        let bend = match solve(s, e, w, goal, pole) {
            Some(b) if (goal - s).length() < MAX_GOAL_M => b,
            _ => {
                SKIPPED[k].fetch_add(1, Ordering::Relaxed);
                continue;
            }
        };
        if GAP_ON.load(Ordering::Relaxed) != 0 {
            gap_seen(k, now, arm_gap(s, e, w, bend.elbow, goal));
        }
        if let Some(sn) = seen.as_mut() {
            sn.arm[k] = [s.x, s.y, s.z, e.x, e.y, e.z, w.x, w.y, w.z];
            sn.goal[k] = [goal.x, goal.y, goal.z];
            sn.hand_q[k] = rd_x(object(arm.hand)).q;
        }
        for d in arm
            .below_upper
            .iter()
            .take(usize::from(arm.n_upper).min(MAX_DESC))
            .chain(&ex[0][..nx[0]])
        {
            if u32::from(*d) >= n {
                continue;
            }
            let at = object(*d);
            let x = rd_x(at);
            wr_q(at, qmul(bend.upper, x.q));
            wr_t(at, s + rotate(bend.upper, x.t - s));
        }
        // The bones beside the upper arm (the shoulder's helpers: the game places them by the
        // arm it animated): each takes a part of the upper arm's turn around the shoulder, by
        // where it is ([`shoulder_weight`]): those along the arm all of it, those at the joint
        // half, those towards the neck none.
        let follow = f32::from_bits(SHOULDER.load(Ordering::Relaxed));
        if follow > 0.0 {
            let c = rd_x(object(arm.upper_parent)).t;
            for d in arm
                .near
                .iter()
                .take(usize::from(arm.n_near).min(MAX_NEAR))
                .filter(|d| u32::from(**d) < n)
            {
                let at = object(*d);
                let x = rd_x(at);
                let weight = follow * shoulder_weight(x.t, s, e, c);
                if weight > 0.0 {
                    let turn = part(bend.upper, weight);
                    wr_q(at, qmul(turn, x.q));
                    wr_t(at, s + rotate(turn, x.t - s));
                }
            }
        }
        for d in arm
            .below_fore
            .iter()
            .take(usize::from(arm.n_fore).min(MAX_DESC))
            .chain(&ex[1][..nx[1]])
        {
            if u32::from(*d) >= n {
                continue;
            }
            let at = object(*d);
            let x = rd_x(at);
            wr_q(at, qmul(bend.fore, x.q));
            wr_t(at, bend.elbow + rotate(bend.fore, x.t - bend.elbow));
        }
        // The two bones' locals, from the objects as they are now.
        for (i, (bone, parent)) in [(arm.upper, arm.upper_parent), (arm.fore, arm.fore_parent)]
            .into_iter()
            .enumerate()
        {
            let (p, o) = (rd_x(object(parent)), rd_x(object(bone)));
            let q = qmul(conj(p.q), o.q);
            wr_q(local(bone), q);
            if let Some(at) = places[i] {
                wr_q16(at, q);
                if i == 0 {
                    for (slot, v) in LAST_Q[k].iter().zip(q) {
                        slot.store(v.to_bits(), Ordering::Relaxed);
                    }
                    FRAMED[k].fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        // The hand: its fingers and its thumb where the controller's are, around the wrist.
        let want = if goals.mode == SIM {
            Some(sim_turn(k, now))
        } else {
            let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
            (goals.turn[k] != 0).then(|| (v(goals.along[k]), v(goals.thumb[k])))
        };
        if let Some((along, thumb)) = want {
            let mut roots = [Vec3::new(0.0, 0.0, 0.0); MAX_ROOTS];
            let count = usize::from(arm.n_roots).min(MAX_ROOTS);
            for (r, (b, k)) in roots
                .iter_mut()
                .zip(arm.roots[..count].iter().zip(&arm.knuckles[..count]))
            {
                if u32::from(*b) < n && u32::from(*k) < n {
                    // The knuckle in the hand's axes: the finger's first bone, then its second.
                    let (first, second) = (rd_x(local(*b)), rd_x(local(*k)));
                    *r = first.t + rotate(first.q, second.t);
                }
            }
            let hx = rd_x(object(arm.hand));
            let which = (arm.thumb != u16::MAX).then_some(usize::from(arm.thumb));
            let turn = hand_axes(&roots[..count], which).and_then(|(f, t)| {
                kept.axes[k] = [f.x, f.y, f.z, t.x, t.y, t.z];
                kept.axes_ok[k] = 1;
                if let Some(sn) = seen.as_mut() {
                    sn.axes[k] = [f.x, f.y, f.z, t.x, t.y, t.z];
                }
                frame_turn(rotate(hx.q, f), rotate(hx.q, t), along, thumb)
            });
            match turn {
                Some(turn) => {
                    for d in arm
                        .below_hand
                        .iter()
                        .take(usize::from(arm.n_hand).min(MAX_DESC))
                        .chain(&ex[2][..nx[2]])
                    {
                        if u32::from(*d) >= n {
                            continue;
                        }
                        let at = object(*d);
                        let x = rd_x(at);
                        wr_q(at, qmul(turn, x.q));
                        wr_t(at, hx.t + rotate(turn, x.t - hx.t));
                    }
                    let (p, o) = (rd_x(object(arm.hand_parent)), rd_x(object(arm.hand)));
                    let q = qmul(conj(p.q), o.q);
                    wr_q(local(arm.hand), q);
                    if let Some(at) = places[2] {
                        wr_q16(at, q);
                    }
                    TURNED[k].fetch_add(1, Ordering::Relaxed);
                }
                None => {
                    NO_AXES[k].fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        WRITTEN[k].fetch_add(1, Ordering::Relaxed);
        if !bend.reached {
            UNREACHED[k].fetch_add(1, Ordering::Relaxed);
        }
        // For the model's detour: the three bones' turns below their parents as they are now.
        feed.on[k] = 1;
        feed.bone[k] = [arm.upper, arm.fore, arm.hand];
        feed.q[k] = feed.bone[k].map(|b| rd_x(local(b)).q);
        if k == 1 {
            // For the shots' detour: the hand that holds the gun, the game's and this one.
            let flat = |x: Xform| [x.q[0], x.q[1], x.q[2], x.q[3], x.t.x, x.t.y, x.t.z];
            HANDS.write(Hands {
                time_us: now,
                game: flat(hand_game),
                mine: flat(rd_x(object(arm.hand))),
            });
        }
        wrote = true;
    }
    MINE_AT.write(kept);
    if wrote {
        WROTE_US.store(now, Ordering::Relaxed);
        FOLLOWED.store(followed, Ordering::Relaxed);
        FEED.write(feed);
    }
    if let (true, Some(mut sn)) = (wrote, seen) {
        sn.have = 1;
        SEEN.write(sn);
    }
}

/// Installs the detour (once per game session) or finds the one a previous copy installed, and
/// points it at this copy.
///
/// # Safety
/// Patches the game's code.
unsafe fn install() -> Result<&'static str, String> {
    if STUB.load(Ordering::Acquire) != 0 {
        return Ok("already");
    }
    let base = viper_rt::hooks::game_base();
    let size = viper_rt::hooks::game_size();
    if base == 0 {
        return Err("game image not linked".into());
    }
    let entry = base + POSE_RVA as usize;
    let head = core::slice::from_raw_parts(entry as *const u8, 14);
    if head[0] == 0xFF && head[1] == 0x25 && head[2..6] == [0, 0, 0, 0] {
        // Ours from a previous copy? jmp [rip+0] -> our page.
        let page = rd::<usize>(entry + 6);
        if plausible(page) && rd::<u64>(page + MARK_AT) == MARK {
            let tramp = rd::<usize>(page + TRAMP);
            ORIGINAL.store(tramp, Ordering::Release);
            STUB.store(page, Ordering::Release);
            core::ptr::write_volatile((page + SLOT) as *mut usize, detour as *const () as usize);
            return Ok("found the page of a previous copy");
        }
        return Err("the function is already detoured by someone else".into());
    }
    if head != &PROLOGUE[..14] {
        return Err(format!(
            "unexpected code at the pose function: {:02x?}",
            head
        ));
    }
    type Alloc = unsafe extern "system" fn(*const c_void, usize, u32, u32) -> *mut u8;
    let alloc: Alloc = core::mem::transmute(proc("VirtualAlloc").ok_or("VirtualAlloc not found")?);
    // MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE: the slot changes at run time.
    let page = alloc(core::ptr::null(), PAGE, 0x3000, 0x40) as usize;
    if page == 0 {
        return Err("VirtualAlloc failed".into());
    }
    // jmp qword ptr [rip + (SLOT - 6)]
    let d = (SLOT - 6) as u32;
    let code = [
        0xFF,
        0x25,
        d as u8,
        (d >> 8) as u8,
        (d >> 16) as u8,
        (d >> 24) as u8,
    ];
    core::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len());
    core::ptr::write_volatile((page + SLOT) as *mut usize, detour as *const () as usize);
    core::ptr::write_volatile((page + MARK_AT) as *mut u64, MARK);
    static TRAMP_OUT: AtomicUsize = AtomicUsize::new(0);
    let r = viper_rt::hooks::detour_prologue(
        base,
        size,
        POSE_RVA,
        &PROLOGUE,
        page as *const c_void,
        Some(&TRAMP_OUT),
    );
    // The trampoline is published before the entry is patched, so live calls see it.
    let tramp = TRAMP_OUT.load(Ordering::Acquire);
    match r {
        Ok(Some(_)) if tramp != 0 => {
            ORIGINAL.store(tramp, Ordering::Release);
            core::ptr::write_volatile((page + TRAMP) as *mut usize, tramp);
            STUB.store(page, Ordering::Release);
            Ok("installed")
        }
        Ok(_) => Err("the patcher says the function is already detoured".into()),
        Err(e) => Err(e),
    }
}

/// The bones past the primary ones, by sub-skeleton: the first of them, how many sub-skeletons
/// past the first, each one's first bone and count; and a note for the log. The skeleton holds
/// its sub-skeletons' data one after the other (the first is the body's); their bones follow in
/// the buffer in that order (0.9.2 log: 560 + 69 + 51 + 43 + 32 + 24 + 22 + 16 + 5 = 822). None
/// when the counts do not add up to the active bones.
unsafe fn sub_ranges(skel: usize) -> (u16, u16, [[u16; 2]; MAX_SUBS], String) {
    let none = |why: String| {
        (
            0,
            0,
            [[0; 2]; MAX_SUBS],
            format!("; clothes' bones not told: {why}"),
        )
    };
    let (primary, active, count) = (
        rd::<u32>(skel + nm::SKEL_PRIMARY_BONES),
        rd::<u32>(skel + nm::SKEL_ACTIVE_BONES),
        rd::<u32>(skel + nm::SKEL_NUM_SUB_SKELS) as usize,
    );
    if !(2..=MAX_SUBS + 1).contains(&count)
        || primary == 0
        || active <= primary
        || active > MAX_BONES
    {
        return none(format!(
            "{count} sub-skeletons, {primary} primary and {active} active bones"
        ));
    }
    let mut subs = [[0u16; 2]; MAX_SUBS];
    let mut at = primary;
    let mut note = String::from("; clothes' bones by sub-skeleton:");
    for k in 0..count {
        let data: usize = rd(skel + nm::SKEL_DATA_ARRAY + 8 * k);
        if !plausible(data) || !readable(data, nm::SKEL_DATA_NUM_BONES + 2) {
            return none(format!("sub-skeleton {k} has no data"));
        }
        let bones = u32::from(rd::<u16>(data + nm::SKEL_DATA_NUM_BONES));
        if k == 0 {
            if bones != primary {
                return none(format!(
                    "the first sub-skeleton has {bones} bones, not the {primary} primary ones"
                ));
            }
            continue;
        }
        subs[k - 1] = [at as u16, bones as u16];
        note.push_str(&format!(" {k}: {at}..{} ({bones});", at + bones.max(1) - 1));
        at += bones;
    }
    if at != active {
        return none(format!(
            "the sub-skeletons have {at} bones, the buffer {active}"
        ));
    }
    (primary as u16, (count - 1) as u16, subs, note)
}

/// The bones whose object entry is where bone `i`'s object and local entries say its parent is
/// (the first four, and how many there are), and whether that place is the root entry's. `n`
/// bones in the buffer at `buf`.
unsafe fn parents_by_local(buf: usize, n: usize, i: usize) -> ([u16; 4], usize, bool) {
    let local = rd_x(buf + i * nm::TRANSFORM_V_SIZE);
    let object = |j: usize| rd_x(buf + (n + 1 + j) * nm::TRANSFORM_V_SIZE);
    let dot = |a: [f32; 4], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let o = object(i);
    // object = the parent's object, then the local: so the parent's object is this.
    let pq = qmul(o.q, conj(local.q));
    let pt = o.t - rotate(pq, local.t);
    let (mut found, mut count) = ([0u16; 4], 0);
    for j in (0..n).filter(|j| *j != i) {
        let x = object(j);
        if (x.t - pt).length() < 0.003 && libm::fabsf(dot(x.q, pq)) > 0.9995 {
            if count < found.len() {
                found[count] = j as u16;
            }
            count += 1;
        }
    }
    (
        found,
        count,
        pt.length() < 0.003 && libm::fabsf(pq[3]) > 0.9995,
    )
}

/// The clothes' bones that hang from the arms join the arms' lists, so that they turn with
/// them. From the pose as the game made it (before this skeleton is written to):
/// - a clothes' bone whose parent (by its local entry, [`parents_by_local`]) is at or below an
///   arm's bone turns as that bone does (0.9.4 log: the rings round the arms hang from the
///   forearm and from helper bones of the upper arm; a watch's bone from a forearm's helper);
/// - a clothes' bone with no such parent, within [`SIBLING_M`] of one of its sub-skeleton that
///   has one, turns as that one does, and so do the body's bones it hangs from (the watch's
///   other bones hang from two bones of the body at the wrist that are not the arm's) and what
///   is below those.
///
/// Returns a note for the log.
unsafe fn clothes_bind(
    skel: usize,
    arms: &mut [Arm; 2],
    first: u16,
    n_subs: u16,
    subs: &[[u16; 2]; MAX_SUBS],
) -> String {
    let n = rd::<u32>(skel + nm::SKEL_ACTIVE_BONES).min(MAX_BONES) as usize;
    let buf: usize = rd(skel + nm::SKEL_BUFFER);
    let first = usize::from(first);
    if CLOTHES.load(Ordering::Relaxed) == 0 || n_subs == 0 {
        return String::from("; clothes' bones: none taken");
    }
    if n == 0
        || n - first.min(n) > MAX_CLOTH
        || !plausible(buf)
        || !readable(buf, (2 * n + 1) * nm::TRANSFORM_V_SIZE)
    {
        return String::from("; clothes' bones: the bone buffer cannot be read");
    }
    let place = |i: usize| rd_x(buf + (n + 1 + i) * nm::TRANSFORM_V_SIZE).t;
    // How a bone of the body turns: 0 not with an arm; else 1 + 3 * arm + (0 with the upper
    // arm, 1 with the forearm too, 2 with the hand too).
    let lists = *arms;
    let code_of = |b: u16| -> u8 {
        for (k, arm) in lists.iter().enumerate().filter(|(_, a)| a.ok != 0) {
            let has = |list: &[u16; MAX_DESC], count: u16| {
                list[..usize::from(count).min(MAX_DESC)].contains(&b)
            };
            if has(&arm.below_hand, arm.n_hand) {
                return 3 + 3 * k as u8;
            } else if has(&arm.below_fore, arm.n_fore) {
                return 2 + 3 * k as u8;
            } else if has(&arm.below_upper, arm.n_upper) {
                return 1 + 3 * k as u8;
            }
        }
        0
    };
    let mut goes = [0u8; MAX_CLOTH];
    let mut outer = [(0u16, 0u8); MAX_OUTER];
    let mut n_outer = 0;
    for sub in subs.iter().take(usize::from(n_subs).min(MAX_SUBS)) {
        let (start, count) = (usize::from(sub[0]), usize::from(sub[1]));
        if start < first || start + count > n {
            continue;
        }
        // By their parents.
        for i in start..start + count {
            let (found, k, _) = parents_by_local(buf, n, i);
            goes[i - first] = found[..k.min(found.len())]
                .iter()
                .map(|b| code_of(*b))
                .find(|c| *c != 0)
                .unwrap_or(0);
        }
        // The others, by the nearest of the sub-skeleton that has one.
        for i in start..start + count {
            if goes[i - first] != 0 {
                continue;
            }
            let near = (start..start + count)
                .filter(|j| goes[*j - first] & 0x7F != 0 && goes[*j - first] & 0x80 == 0)
                .map(|j| ((place(j) - place(i)).length(), j))
                .filter(|(d, _)| *d <= SIBLING_M)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, j)) = near else { continue };
            let code = goes[j - first];
            goes[i - first] = code | 0x80;
            let (found, k, _) = parents_by_local(buf, n, i);
            for b in found[..k.min(found.len())]
                .iter()
                .filter(|b| usize::from(**b) < first && code_of(**b) == 0)
            {
                if !outer[..n_outer].iter().any(|(o, _)| o == b) && n_outer < MAX_OUTER {
                    outer[n_outer] = (*b, code);
                    n_outer += 1;
                }
            }
        }
    }
    // What is below those bones of the body.
    let data: usize = rd(skel + nm::SKEL_DATA_ARRAY);
    let parents: usize = if plausible(data) {
        rd(data + nm::SKEL_DATA_PARENTS)
    } else {
        0
    };
    if plausible(parents) && readable(parents, 2 * first.max(1)) {
        let tops = n_outer;
        for b in 0..first as u16 {
            let mut i = i32::from(rd::<i16>(parents + 2 * usize::from(b)));
            for _ in 0..64 {
                if i < 0 || i as usize >= first {
                    break;
                }
                if let Some((_, code)) = outer[..tops].iter().find(|(o, _)| i32::from(*o) == i) {
                    if code_of(b) == 0
                        && !outer[..n_outer].iter().any(|(o, _)| *o == b)
                        && n_outer < MAX_OUTER
                    {
                        outer[n_outer] = (b, *code);
                        n_outer += 1;
                    }
                    break;
                }
                i = i32::from(rd::<i16>(parents + 2 * i as usize));
            }
        }
    }
    // Into the lists.
    let mut note = String::from(
        "; clothes' bones with the arms (u upper arm, f forearm, h hand; ~ by a bone beside it):",
    );
    let mut full = false;
    let mut add = |arms: &mut [Arm; 2], bone: u16, code: u8| {
        let (k, part) = (usize::from((code & 0x7F) - 1) / 3, ((code & 0x7F) - 1) % 3);
        let arm = &mut arms[k];
        let mut push = |list: &mut [u16; MAX_DESC], count: &mut u16| {
            if list[..usize::from(*count)].contains(&bone) {
            } else if usize::from(*count) < MAX_DESC {
                list[usize::from(*count)] = bone;
                *count += 1;
            } else {
                full = true;
            }
        };
        push(&mut arm.below_upper, &mut arm.n_upper);
        if part >= 1 {
            push(&mut arm.below_fore, &mut arm.n_fore);
        }
        if part == 2 {
            push(&mut arm.below_hand, &mut arm.n_hand);
        }
        (["L", "R"][k], ["u", "f", "h"][usize::from(part)])
    };
    for (j, code) in goes.iter().enumerate().filter(|(_, c)| **c != 0) {
        let (side, part) = add(arms, (first + j) as u16, *code);
        note.push_str(&format!(
            " {}{}{side}{part}",
            first + j,
            if code & 0x80 != 0 { "~" } else { "" }
        ));
    }
    note.push_str("; the body's bones they hang from, outside the arms:");
    for (b, code) in &outer[..n_outer] {
        let (side, part) = add(arms, *b, *code);
        note.push_str(&format!(" {b}{side}{part}"));
    }
    if full {
        note.push_str("; (a list is full: some were left out)");
    }
    note
}

/// How far `p` is from the stretch from `a` to `b`, and how far along it the nearest point is
/// (0 at `a`, 1 at `b`).
pub fn to_stretch(p: Vec3, a: Vec3, b: Vec3) -> (f32, f32) {
    let ab = b - a;
    let len2 = ab.dot(ab);
    let f = if len2 > 1.0e-9 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p - (a + ab * f)).length(), f)
}

/// Each bone's place in the skeleton's own space from every bone's place below its parent
/// (`parents`: an index, or less than 0 for none; a parent may come after its child). `None`
/// for a bone whose parents do not end (or are not in the list).
pub fn objects_from(locals: &[Xform], parents: &[i32]) -> Vec<Option<Xform>> {
    let n = locals.len().min(parents.len());
    let mut out: Vec<Option<Xform>> = Vec::new();
    out.resize(n, None);
    for _ in 0..64 {
        let mut more = false;
        for i in 0..n {
            if out[i].is_some() {
                continue;
            }
            let p = parents[i];
            if p < 0 {
                out[i] = Some(locals[i]);
                more = true;
            } else if (p as usize) < n && p as usize != i {
                if let Some(parent) = out[p as usize] {
                    out[i] = Some(parent.then(locals[i]));
                    more = true;
                }
            }
        }
        if !more {
            break;
        }
    }
    out
}

/// Does an arm carry a bone? `rest_arm`, `now_arm`: the upper arm, the forearm and the hand in
/// the rest pose and in the pose of the moment; `rest`, `now`: where the bone is in each.
/// `None`: the bone is not on the arm in the rest pose. Else the arm's bone it keeps its place
/// on best (0 upper arm, 1 forearm, 2 hand; of those within a centimetre of the best, the one
/// it lies along in the rest pose) and how far (m) that place moved between the two poses:
/// next to nothing for a bone the arm carries, as far as the arm went for one that stays with
/// the body.
pub fn rides_on(
    rest_arm: &[Xform; 3],
    now_arm: &[Xform; 3],
    rest: Vec3,
    now: Vec3,
) -> Option<(usize, f32)> {
    let [s, e, w] = [rest_arm[0].t, rest_arm[1].t, rest_arm[2].t];
    let tip = w + unit(w - e).map_or(Vec3::new(0.0, 0.0, 0.0), |d| d * HAND_M);
    let (du, fu) = to_stretch(rest, s, e);
    let along = [du, to_stretch(rest, e, w).0, to_stretch(rest, w, tip).0];
    let on = (du <= ON_ARM_M && fu >= ON_ARM_FROM) || along[1] <= ON_ARM_M || along[2] <= ON_ARM_M;
    if !on {
        return None;
    }
    let place = |bone: &Xform, p: Vec3| rotate(conj(bone.q), p - bone.t);
    let off = [0, 1, 2].map(|i| (place(&rest_arm[i], rest) - place(&now_arm[i], now)).length());
    let best = off.iter().fold(f32::INFINITY, |a, b| a.min(*b));
    (0..3)
        .filter(|i| off[*i] <= best + 0.01)
        .min_by(|a, b| along[*a].total_cmp(&along[*b]))
        .map(|i| (i, off[i]))
}

/// Every bone's default place below its parent and its parent, from the skeleton's data (the
/// body's bones first, then each sub-skeleton's), for the `n` bones of the buffer.
unsafe fn rest_locals(skel: usize, n: usize) -> Option<(Vec<Xform>, Vec<i32>)> {
    let count = (rd::<u32>(skel + nm::SKEL_NUM_SUB_SKELS) as usize).min(MAX_SUBS + 1);
    let primary = rd::<u32>(skel + nm::SKEL_PRIMARY_BONES) as usize;
    if count == 0 || primary == 0 || primary > n {
        return None;
    }
    let mut locals: Vec<Xform> = Vec::with_capacity(n);
    for k in 0..count {
        let data: usize = rd(skel + nm::SKEL_DATA_ARRAY + 8 * k);
        if !plausible(data) || !readable(data, nm::SKEL_DATA_NUM_BONES + 2) {
            return None;
        }
        let bones = usize::from(rd::<u16>(data + nm::SKEL_DATA_NUM_BONES));
        let at: usize = rd(data + nm::SKEL_DATA_BONES);
        if bones == 0 {
            continue;
        }
        if !plausible(at) || !readable(at, bones * BONE_DATA_SIZE) || locals.len() + bones > n {
            return None;
        }
        for j in 0..bones {
            locals.push(rd_x(at + j * BONE_DATA_SIZE));
        }
    }
    let table: usize = rd(rd::<usize>(skel + nm::SKEL_DATA_ARRAY) + nm::SKEL_DATA_PARENTS);
    let extra: usize = rd(skel + SKEL_EXTRA_PARENTS);
    if locals.len() != n || !plausible(table) || !readable(table, 2 * primary) {
        return None;
    }
    if n > primary && (!plausible(extra) || !readable(extra, 2 * (n - primary))) {
        return None;
    }
    let parents = (0..n)
        .map(|i| {
            i32::from(if i < primary {
                rd::<i16>(table + 2 * i)
            } else {
                rd::<i16>(extra + 2 * (i - primary))
            })
        })
        .collect();
    Some((locals, parents))
}

/// Adds `bone` to an arm's lists, to turn as its part does (0 with the upper arm, 1 with the
/// forearm too, 2 with the hand too). `false`: a list is full.
fn join(arm: &mut Arm, bone: u16, part: usize) -> bool {
    fn push(list: &mut [u16; MAX_DESC], count: &mut u16, bone: u16) -> bool {
        let have = usize::from(*count).min(MAX_DESC);
        if list[..have].contains(&bone) {
            true
        } else if have < MAX_DESC {
            list[have] = bone;
            *count += 1;
            true
        } else {
            false
        }
    }
    let mut ok = push(&mut arm.below_upper, &mut arm.n_upper, bone);
    if part >= 1 {
        ok &= push(&mut arm.below_fore, &mut arm.n_fore, bone);
    }
    if part >= 2 {
        ok &= push(&mut arm.below_hand, &mut arm.n_hand, bone);
    }
    ok
}

/// The bones that ride on an arm without hanging from it join the arm's lists (after
/// [`clothes_bind`]; from the pose as the game made it). A bone of the body or of the clothes
/// that is not in the arm's lists, is not the arm's parent or above it, and is not one of the
/// shoulder's helpers (those turn by [`shoulder_weight`]) joins when [`rides_on`] says the arm
/// carries it: it is on the arm in the rest pose and in the same place on the arm now.
///
/// Returns a note for the log: the bones taken (`bone<parent`, arm and part, how far its place
/// on the arm moved in cm) and the ones near an arm in the rest pose that the arm does not carry.
unsafe fn rest_bind(skel: usize, arms: &mut [Arm; 2]) -> String {
    if RIDERS.load(Ordering::Relaxed) == 0 {
        return String::from("; bones riding on the arms: not looked for (body_follow is off)");
    }
    let n = rd::<u32>(skel + nm::SKEL_ACTIVE_BONES).min(MAX_BONES) as usize;
    let buf: usize = rd(skel + nm::SKEL_BUFFER);
    if n == 0 || !plausible(buf) || !readable(buf, (2 * n + 1) * nm::TRANSFORM_V_SIZE) {
        return String::from("; bones riding on the arms: the bone buffer cannot be read");
    }
    let Some((locals, parents)) = rest_locals(skel, n) else {
        return String::from("; bones riding on the arms: the rest pose cannot be read");
    };
    let rest = objects_from(&locals, &parents);
    let now = |i: usize| rd_x(buf + (n + 1 + i) * nm::TRANSFORM_V_SIZE);
    let mut note = String::from("; bones riding on the arms, outside them (bone<parent, arm and part, cm its place on the arm moved from the rest pose):");
    let mut loose = String::new();
    let mut about = String::new();
    let (mut n_loose, mut taken, mut full) = (0usize, 0usize, false);
    for k in 0..2 {
        let (arm, other) = (arms[k], arms[1 - k]);
        let ids = [arm.upper, arm.fore, arm.hand].map(usize::from);
        if arm.ok == 0 || ids.iter().any(|i| *i >= n) {
            continue;
        }
        let side = ["L", "R"][k];
        let (Some(ru), Some(rf), Some(rh)) = (rest[ids[0]], rest[ids[1]], rest[ids[2]]) else {
            about.push_str(&format!(" {side} arm: no rest pose;"));
            continue;
        };
        let (rest_arm, now_arm) = ([ru, rf, rh], [now(ids[0]), now(ids[1]), now(ids[2])]);
        let turned = match (unit(rf.t - ru.t), unit(now_arm[1].t - now_arm[0].t)) {
            (Some(a), Some(b)) => libm::acosf(a.dot(b).clamp(-1.0, 1.0)).to_degrees(),
            _ => 0.0,
        };
        about.push_str(&format!(
            " {side} arm in the rest pose: shoulder ({:+.2}, {:+.2}, {:+.2}) elbow ({:+.2}, {:+.2}, {:+.2}) wrist ({:+.2}, {:+.2}, {:+.2}), now {turned:.0} degrees from it;",
            ru.t.x, ru.t.y, ru.t.z, rf.t.x, rf.t.y, rf.t.z, rh.t.x, rh.t.y, rh.t.z
        ));
        // The upper arm's parent and what is above it.
        let mut above = [u16::MAX; 64];
        let mut i = parents[ids[0]];
        for slot in above.iter_mut() {
            if i < 0 || i as usize >= n {
                break;
            }
            *slot = i as u16;
            i = parents[i as usize];
        }
        let has = |list: &[u16], count: u16, b: u16| {
            list[..usize::from(count).min(list.len())].contains(&b)
        };
        // For the log: what is near the arm as the game has it now and is not in its lists
        // (with the arm hanging, the thigh's bones too).
        let [ns, ne, nw] = [now_arm[0].t, now_arm[1].t, now_arm[2].t];
        let tip = nw + unit(nw - ne).map_or(Vec3::new(0.0, 0.0, 0.0), |d| d * HAND_M);
        let mut near_now = 0;
        about.push_str(&format!(" near the {side} arm now, outside both arms' lists (bone<parent, cm from the arm's line; u f h the nearest part):"));
        for (b, parent) in parents.iter().enumerate() {
            let b16 = b as u16;
            if has(&arm.below_upper, arm.n_upper, b16)
                || has(&arm.near, arm.n_near, b16)
                || above.contains(&b16)
            {
                continue;
            }
            if other.ok != 0
                && (has(&other.below_upper, other.n_upper, b16)
                    || has(&other.near, other.n_near, b16))
            {
                continue;
            }
            let p = now(b).t;
            let (du, fu) = to_stretch(p, ns, ne);
            let d = [
                if fu >= ON_ARM_FROM { du } else { f32::INFINITY },
                to_stretch(p, ne, nw).0,
                to_stretch(p, nw, tip).0,
            ];
            let part = (0..3).min_by(|x, y| d[*x].total_cmp(&d[*y])).unwrap_or(0);
            if d[part] <= NEAR_NOW_M {
                near_now += 1;
                if near_now <= MAX_LOOSE {
                    about.push_str(&format!(
                        " {b}<{parent}{}{:.0}",
                        ["u", "f", "h"][part],
                        d[part] * 100.0
                    ));
                }
            }
        }
        about.push_str(&format!(" ({near_now} in all);"));
        if turned < MIN_TURN_DEG {
            about.push_str(&format!(
                " (too near its rest pose to tell what the {side} arm carries);"
            ));
            continue;
        }
        for b in 0..n {
            let b16 = b as u16;
            if has(&arm.below_upper, arm.n_upper, b16)
                || has(&arm.near, arm.n_near, b16)
                || above.contains(&b16)
                || (other.ok != 0 && has(&other.below_upper, other.n_upper, b16))
            {
                continue;
            }
            let Some(r) = rest[b] else { continue };
            let Some((part, off)) = rides_on(&rest_arm, &now_arm, r.t, now(b).t) else {
                continue;
            };
            let label = format!(
                " {b}<{}{side}{}{:.0}",
                parents[b],
                ["u", "f", "h"][part],
                off * 100.0
            );
            if off <= CARRIED_M {
                full |= !join(&mut arms[k], b16, part);
                taken += 1;
                note.push_str(&label);
            } else if n_loose < MAX_LOOSE {
                n_loose += 1;
                loose.push_str(&label);
            } else {
                n_loose += 1;
            }
        }
    }
    if taken == 0 {
        note.push_str(" none");
    }
    note.push_str(&format!(
        "; near an arm in the rest pose but not carried by it ({n_loose}):{loose}"
    ));
    if full {
        note.push_str("; (a list is full: some were left out)");
    }
    note.push(';');
    note.push_str(&about);
    // The clothes' bones' parents by the skeleton's table against what the pose says
    // ([`parents_by_local`]): do they agree, and what does the table say where the pose is silent?
    let primary = (rd::<u32>(skel + nm::SKEL_PRIMARY_BONES) as usize).min(n);
    if n > primary && n - primary <= MAX_CLOTH {
        let (mut agree, mut differ, mut silent) = (0, 0, 0);
        let mut told = String::new();
        for (i, parent) in parents.iter().enumerate().skip(primary) {
            let (found, k, _) = parents_by_local(buf, n, i);
            if k == 0 {
                silent += 1;
                if silent <= 32 {
                    told.push_str(&format!(" {i}<{parent}"));
                }
            } else if found[..k.min(found.len())]
                .iter()
                .any(|f| i32::from(*f) == *parent)
                || k > found.len()
            {
                agree += 1;
            } else {
                differ += 1;
            }
        }
        note.push_str(&format!(" clothes' parents by the skeleton's table: {agree} as the pose says, {differ} not, {silent} the pose does not tell:{told};"));
    }
    note
}

/// One look at the pose as the game made it (before this detour writes): every bone that is
/// not in the arms' lists against every part of the arms it is near. `object`: a bone's place in
/// the skeleton's space; `segs`: per part (see [`SEGS`]) its bone's place and its far end (the
/// next joint; `None`: that arm was not found). What is kept per bone and part: the bone's
/// place and turn in the part's axes, and the part's far end and turn in the axes of the bone's
/// parent, both against the first look. A bone carried by the part keeps the first while the
/// second changes; a bone of the torso that the arm merely passes does not.
fn follow_look(
    t: &mut Track,
    n: usize,
    object: &dyn Fn(usize) -> Xform,
    segs: &[Option<(Xform, Vec3)>; SEGS],
) {
    let n = n.min(TRACK_BONES);
    let arr = |v: Vec3| [v.x, v.y, v.z];
    let far = |a: [f32; 3], b: [f32; 3]| Vec3::new(a[0] - b[0], a[1] - b[1], a[2] - b[2]).length();
    let dot = |a: [f32; 4], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    for (j, seg) in segs.iter().enumerate() {
        if let Some((_, end)) = seg {
            if t.looks == 0 {
                t.end0[j] = arr(*end);
            } else {
                t.swing[j] = t.swing[j].max(far(arr(*end), t.end0[j]));
            }
        }
    }
    for b in 0..n {
        if t.dead[b] & ALL_PARTS == ALL_PARTS {
            continue;
        }
        let x = object(b);
        let parent = match usize::from(t.up[b]) {
            0 => Xform::IDENTITY,
            p if p <= n => object(p - 1),
            _ => {
                t.dead[b] |= ALL_PARTS;
                continue;
            }
        };
        for (j, seg) in segs.iter().enumerate() {
            if t.dead[b] & (1 << j) != 0 {
                continue;
            }
            let Some((part, end)) = seg else {
                t.dead[b] |= 1 << j;
                continue;
            };
            let d = to_stretch(x.t, part.t, *end).0;
            if d.is_nan() || d > FOLLOW_NEAR_M {
                t.dead[b] |= 1 << j;
                continue;
            }
            let c = arr(rotate(conj(part.q), x.t - part.t));
            let q = qmul(conj(part.q), x.q);
            let m = arr(rotate(conj(parent.q), *end - parent.t));
            let s = qmul(conj(parent.q), part.q);
            let pair = &mut t.pairs[b][j];
            if pair.looks == 0 {
                (pair.c0, pair.q0, pair.m0, pair.s0) = (c, q, m, s);
            } else {
                pair.dev = pair.dev.max(far(c, pair.c0));
                pair.rdev = pair.rdev.max(1.0 - dot(q, pair.q0).abs());
                pair.moved = pair.moved.max(far(m, pair.m0));
                pair.turn = pair.turn.max(1.0 - dot(s, pair.s0).abs());
            }
            pair.d = d;
            pair.looks = pair.looks.saturating_add(1);
        }
    }
    t.looks = t.looks.saturating_add(1);
}

/// What the looks at a bone and a part say. `None`: too few looks, or the part has not moved
/// enough seen from the bone's parent. Else: does the bone follow the part, how far its place
/// on the part varied and how far the part went (m), how much its turn against the part varied
/// and how much the part turned (degrees).
fn follow_judge(p: &Pair) -> Option<(bool, f32, f32, f32, f32)> {
    if p.looks < FOLLOW_LOOKS || p.moved.is_nan() || p.moved < FOLLOW_MOVED_M {
        return None;
    }
    let deg = |v: f32| 2.0 * libm::acosf((1.0 - v).clamp(-1.0, 1.0)).to_degrees();
    let (r, turned) = (deg(p.rdev), deg(p.turn));
    let ok = p.dev <= FOLLOW_KEEP_M.max(FOLLOW_KEEP * p.moved)
        && r <= FOLLOW_KEEP_DEG.max(FOLLOW_TURN * turned);
    Some((ok, p.dev, p.moved, r, turned))
}

/// The part a bone follows by its own looks, if any: the one it keeps its place on best; of
/// those within half a centimetre of the best, the one whose line it is nearest to.
fn follow_part(t: &Track, b: usize) -> Option<usize> {
    if b >= TRACK_BONES || t.dead[b] & ALL_PARTS == ALL_PARTS {
        return None;
    }
    let mut best: Option<(usize, f32, f32)> = None;
    for j in 0..SEGS {
        if t.dead[b] & (1 << j) != 0 {
            continue;
        }
        let p = &t.pairs[b][j];
        if let Some((true, dev, ..)) = follow_judge(p) {
            let better = match best {
                None => true,
                Some((_, bd, bdist)) => {
                    dev + 0.005 < bd || ((dev - bd).abs() <= 0.005 && p.d < bdist)
                }
            };
            if better {
                best = Some((j, dev, p.d));
            }
        }
    }
    best.map(|(j, ..)| j)
}

/// The bones that follow a part of an arm, with their parts: first those that do by their own
/// looks, then (from `direct` on) the bones below one of them that are not in the arms' lists.
fn follow_find(t: &Track) -> ([u16; MAX_EXTRA], [u8; MAX_EXTRA], usize, usize) {
    let n = (t.n as usize).min(TRACK_BONES);
    let (mut bone, mut seg, mut count) = ([0u16; MAX_EXTRA], [0u8; MAX_EXTRA], 0usize);
    let mut of = [u8::MAX; TRACK_BONES];
    for (b, slot) in of.iter_mut().enumerate().take(n) {
        if let Some(j) = follow_part(t, b) {
            *slot = j as u8;
            if count < MAX_EXTRA {
                (bone[count], seg[count]) = (b as u16, j as u8);
                count += 1;
            }
        }
    }
    let direct = count;
    for b in 0..n {
        if of[b] != u8::MAX || t.dead[b] == LISTED {
            continue;
        }
        let mut up = usize::from(t.up[b]);
        for _ in 0..32 {
            if up == 0 || up > n || t.dead[up - 1] == LISTED {
                break;
            }
            if of[up - 1] != u8::MAX {
                if count < MAX_EXTRA {
                    (bone[count], seg[count]) = (b as u16, of[up - 1]);
                    count += 1;
                }
                break;
            }
            up = usize::from(t.up[up - 1]);
        }
    }
    (bone, seg, count, direct)
}

/// Starts the looks over for the skeleton as it is now: the bones' parents (the body's table,
/// then the skeleton's own for the bones past the body's), and the bones that are never looked
/// at: those in the arms' lists (they turn already) and the upper arms' parents and what is
/// above them.
unsafe fn follow_reset(t: &mut Track, skel: usize, rig: &Rig, n: u32, sig: usize) {
    // SAFETY: all zero is a valid `Track` (numbers only).
    core::ptr::write_bytes(t as *mut Track, 0, 1);
    t.sig = sig;
    t.bad = 1;
    let count = n as usize;
    let primary = rd::<u32>(skel + nm::SKEL_PRIMARY_BONES) as usize;
    let body: usize = rd(skel + nm::SKEL_DATA_ARRAY);
    if count == 0
        || count > TRACK_BONES
        || primary == 0
        || primary > count
        || !plausible(body)
        || !readable(body, nm::SKEL_DATA_PARENTS + 8)
    {
        return;
    }
    let table: usize = rd(body + nm::SKEL_DATA_PARENTS);
    let extra: usize = rd(skel + SKEL_EXTRA_PARENTS);
    if !plausible(table)
        || !readable(table, 2 * primary)
        || (count > primary && (!plausible(extra) || !readable(extra, 2 * (count - primary))))
    {
        return;
    }
    for b in 0..count {
        let p = if b < primary {
            rd::<i16>(table + 2 * b)
        } else {
            rd::<i16>(extra + 2 * (b - primary))
        };
        t.up[b] = if p >= 0 && (p as usize) < count && p as usize != b {
            p as u16 + 1
        } else {
            0
        };
    }
    for arm in rig.arms.iter().filter(|a| a.ok != 0) {
        let lists = arm
            .below_upper
            .iter()
            .take(usize::from(arm.n_upper).min(MAX_DESC))
            .chain(arm.near.iter().take(usize::from(arm.n_near).min(MAX_NEAR)));
        for b in lists.map(|b| usize::from(*b)).filter(|b| *b < count) {
            t.dead[b] = LISTED;
        }
        let mut up = usize::from(arm.upper_parent) + 1;
        for _ in 0..64 {
            if up == 0 || up > count {
                break;
            }
            t.dead[up - 1] = LISTED;
            up = usize::from(t.up[up - 1]);
        }
    }
    t.n = n;
    t.bad = 0;
}

/// At each of the player's calls, before anything is written: one more look
/// ([`follow_look`]; one call in eight once there are many), and every sixteenth look what
/// follows the arms is found again and told to [`pose_arms`] when it has changed.
unsafe fn follow_step(skel: usize, rig: &Rig, n: u32, buf: usize) {
    let sig = SIG.load(Ordering::Acquire);
    TRACK.with(1, |t| {
        if t.sig != sig || (t.n != n && t.bad == 0) {
            follow_reset(t, skel, rig, n, sig);
        }
        if t.bad != 0 {
            return;
        }
        t.calls = t.calls.wrapping_add(1);
        if t.looks >= 3000 && t.calls % 8 != 0 {
            return;
        }
        let object = |i: usize| rd_x(buf + (n as usize + 1 + i) * nm::TRANSFORM_V_SIZE);
        let mut segs: [Option<(Xform, Vec3)>; SEGS] = [None; SEGS];
        for (k, arm) in rig.arms.iter().enumerate() {
            if arm.ok == 0
                || [arm.upper, arm.fore, arm.hand]
                    .iter()
                    .any(|b| u32::from(*b) >= n)
            {
                continue;
            }
            let (u, f, h) = (
                object(usize::from(arm.upper)),
                object(usize::from(arm.fore)),
                object(usize::from(arm.hand)),
            );
            // The hand's far end: a hand's length along its own x (its fingers' way).
            segs[3 * k] = Some((u, f.t));
            segs[3 * k + 1] = Some((f, h.t));
            segs[3 * k + 2] = Some((h, h.t + rotate(h.q, Vec3::new(0.10, 0.0, 0.0))));
        }
        follow_look(t, n as usize, &object, &segs);
        if t.looks % 16 == 0 {
            let (bone, seg, count, direct) = follow_find(t);
            let found = Extra {
                skel,
                bones: n,
                n: count as u32,
                direct: direct as u32,
                bone,
                seg,
            };
            if EXTRA.read() != Some(found) {
                EXTRA.write(found);
            }
        }
    });
}

/// For the log: what the looks say so far.
fn follow_note() -> String {
    let on = FOLLOW.load(Ordering::Relaxed) != 0;
    let side = |j: usize| format!("{}{}", ["L", "R"][j / 3], ["u", "f", "h"][j % 3]);
    let told = TRACK.with(2_000_000, |t| {
        if t.bad != 0 {
            return String::from(" the bones' parents could not be read");
        }
        if t.looks == 0 {
            return String::from(" no looks yet");
        }
        let n = (t.n as usize).min(TRACK_BONES);
        let mut s = format!(" {} looks at {} bones outside the arms' lists; the game's arms went (cm, each part's far end):", t.looks, (0..n).filter(|b| t.dead[*b] != LISTED).count());
        for j in 0..SEGS {
            s.push_str(&format!(" {} {:.0}", side(j), t.swing[j] * 100.0));
        }
        let numbers = |b: usize, j: usize| match follow_judge(&t.pairs[b][j]) {
            Some((_, dev, moved, r, turned)) => format!("{b}<{}{} {:.1}/{:.0} {:.0}/{:.0}", i32::from(t.up[b]) - 1, side(j), dev * 100.0, moved * 100.0, r, turned),
            None => format!("{b}<{}{}", i32::from(t.up[b]) - 1, side(j)),
        };
        let (bone, seg, count, direct) = follow_find(t);
        s.push_str("; they follow a part (bone<parent and part, cm its place on the part varied / cm the part went seen from its parent, degrees its turn varied / the part turned):");
        if direct == 0 {
            s.push_str(" none");
        }
        for i in 0..direct {
            s.push(' ');
            s.push_str(&numbers(usize::from(bone[i]), usize::from(seg[i])));
        }
        if count > direct {
            s.push_str("; below them:");
            for i in direct..count {
                s.push_str(&format!(" {}<{}{}", bone[i], i32::from(t.up[usize::from(bone[i])]) - 1, side(usize::from(seg[i]))));
            }
        }
        if count == MAX_EXTRA {
            s.push_str(" (the list is full)");
        }
        // Those that nearly do (their place varied by less than [`FOLLOW_NEARLY`] of the way).
        let (mut nearly, mut shown) = (0, String::new());
        for b in 0..n {
            if t.dead[b] & ALL_PARTS == ALL_PARTS || follow_part(t, b).is_some() {
                continue;
            }
            let best = (0..SEGS)
                .filter(|j| t.dead[b] & (1 << j) == 0)
                .filter_map(|j| follow_judge(&t.pairs[b][j]).filter(|v| v.1 <= FOLLOW_NEARLY * v.2).map(|v| (j, v.1 / v.2)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((j, _)) = best {
                nearly += 1;
                if nearly <= 32 {
                    shown.push(' ');
                    shown.push_str(&numbers(b, j));
                }
            }
        }
        s.push_str(&format!("; nearly ({nearly}):{shown}"));
        s
    });
    format!(" | bones that follow the game's arms without hanging from them (arm_follow {}; {} turned at the last call):{}", if on { "on" } else { "off" }, FOLLOWED.load(Ordering::Relaxed), told.unwrap_or_else(|| String::from(" busy")))
}

/// What tells one set of bones from another in the same skeleton (other clothes bring other
/// sub-skeletons): the counts and where each sub-skeleton's data is.
unsafe fn signature(skel: usize) -> usize {
    let count = (rd::<u32>(skel + nm::SKEL_NUM_SUB_SKELS) as usize).min(MAX_SUBS + 1);
    // (Not where the buffer is: that changes while the bones stay the same.)
    let mut sig = rd::<u32>(skel + nm::SKEL_ACTIVE_BONES) as usize ^ (count << 24);
    for k in 0..count {
        sig = sig.rotate_left(9) ^ rd::<usize>(skel + nm::SKEL_DATA_ARRAY + 8 * k);
    }
    sig | 1
}

/// For the log, from the pose as the game made it (before this skeleton is written to): per
/// clothes' bone, the bone its local entry is told from ([`parents_by_local`]): `i<p`; `i<r`:
/// the root entry; `i<?`: no bone is there; `+n`: n more bones are there too.
unsafe fn hierarchy_note(
    skel: usize,
    first: u16,
    n_subs: u16,
    subs: &[[u16; 2]; MAX_SUBS],
) -> String {
    let n = rd::<u32>(skel + nm::SKEL_ACTIVE_BONES).min(MAX_BONES) as usize;
    let buf: usize = rd(skel + nm::SKEL_BUFFER);
    if n == 0 || !plausible(buf) || !readable(buf, (2 * n + 1) * nm::TRANSFORM_V_SIZE) {
        return String::from("vr arms: parents: the bone buffer cannot be read");
    }
    let mut s = String::from("vr arms: parents of the clothes' bones (by their local entries):");
    for (si, sub) in subs
        .iter()
        .take(usize::from(n_subs).min(MAX_SUBS))
        .enumerate()
    {
        let (start, count) = (usize::from(sub[0]), usize::from(sub[1]));
        if start < usize::from(first) || start + count > n {
            continue;
        }
        s.push_str(&format!(" [{}]", si + 1));
        for i in start..start + count {
            match parents_by_local(buf, n, i) {
                (found, 1, _) => s.push_str(&format!(" {i}<{}", found[0])),
                (found, k, _) if k > 1 => s.push_str(&format!(" {i}<{}+{}", found[0], k - 1)),
                (_, _, true) => s.push_str(&format!(" {i}<r")),
                _ => s.push_str(&format!(" {i}<?")),
            }
        }
        s.push(';');
    }
    s
}

/// For the log: the skeleton's counts and first fields, `clothes` (the note of [`sub_ranges`]),
/// and the bones past the primary ones (the clothes'): each one's place in the ped's axes.
unsafe fn bones_note(skel: usize, clothes: &str) -> String {
    let (primary, total, active) = (
        rd::<u32>(skel + nm::SKEL_PRIMARY_BONES),
        rd::<u32>(skel + nm::SKEL_TOTAL_BONES),
        rd::<u32>(skel + nm::SKEL_ACTIVE_BONES),
    );
    let mut s = format!(
        "vr arms: bones: primary {primary}, total {total}, active {active}, sub-skeletons {}",
        rd::<u32>(skel + nm::SKEL_NUM_SUB_SKELS)
    );
    s.push_str("; skeleton fields:");
    for off in (0..0x60usize).step_by(8) {
        let v: usize = rd(skel + off);
        s.push_str(&format!(" +{off:#x} {v:#x}"));
        if plausible(v) && readable(v, nm::SKEL_DATA_NUM_BONES + 2) {
            s.push_str(&format!(
                " (as data: {} bones)",
                rd::<u16>(v + nm::SKEL_DATA_NUM_BONES)
            ));
        }
    }
    s.push_str(clothes);
    let buf: usize = rd(skel + nm::SKEL_BUFFER);
    let n = active.min(MAX_BONES) as usize;
    if n == 0 || !plausible(buf) || !readable(buf, (2 * n + 1) * nm::TRANSFORM_V_SIZE) {
        s.push_str("; the bone buffer cannot be read");
        return s;
    }
    let first = (primary as usize).min(n);
    if n > first {
        s.push_str("; bones past the primary ones (index: place):");
        for i in first..n {
            let t = rd_x(buf + (n + 1 + i) * nm::TRANSFORM_V_SIZE).t;
            s.push_str(&format!(" {i}: ({:+.2}, {:+.2}, {:+.2});", t.x, t.y, t.z));
        }
    }
    s
}

/// The bones of one arm of `skel`, by the ids of its upper arm, forearm and hand; and a note for
/// the log on the bones around the hand and the shoulder.
unsafe fn arm_bones(skel: usize, ids: [u32; 3]) -> Result<(Arm, String), String> {
    type BoneIndex = extern "C" fn(usize, u32, *mut i32) -> bool;
    // SAFETY: verified site; signature as documented.
    let index: BoneIndex =
        core::mem::transmute::<usize, BoneIndex>(game_addr(g::SKEL_CONVERT_BONE_ID_TO_IDX.rva));
    let data: usize = rd(skel + nm::SKEL_DATA_ARRAY);
    if !plausible(data) {
        return Err("no skeleton data".into());
    }
    let parents: usize = rd(data + nm::SKEL_DATA_PARENTS);
    let primary = rd::<u32>(skel + nm::SKEL_PRIMARY_BONES).min(MAX_BONES);
    if !plausible(parents) {
        return Err("no parent table".into());
    }
    let mut found = [0u16; 3];
    for (slot, id) in found.iter_mut().zip(ids) {
        let mut i = -1i32;
        if !index(skel, id, &mut i) || i < 0 || i as u32 >= primary {
            return Err(format!(
                "bone {id:#x} is not in the skeleton (primary bones {primary})"
            ));
        }
        *slot = i as u16;
    }
    let [upper, fore, hand] = found;
    let (table, bones) = (parents, primary);
    let parent = |i: u16| rd::<i16>(table + 2 * usize::from(i));
    let (up, fp) = (parent(upper), parent(fore));
    if up < 0 || fp < 0 {
        return Err("an arm bone has no parent".into());
    }
    // Every bone at or below `top`.
    let below = |top: u16| -> Result<([u16; MAX_DESC], u16), String> {
        let (mut out, mut count) = ([0u16; MAX_DESC], 0usize);
        for b in 0..bones as u16 {
            let mut i = b as i32;
            for _ in 0..64 {
                if i == i32::from(top) {
                    if count == MAX_DESC {
                        return Err(format!("more than {MAX_DESC} bones below bone {top}"));
                    }
                    out[count] = b;
                    count += 1;
                    break;
                }
                if i < 0 || i as u32 >= bones {
                    break;
                }
                i = i32::from(parent(i as u16));
            }
        }
        Ok((out, count as u16))
    };
    let (below_upper, n_upper) = below(upper)?;
    let (below_fore, n_fore) = below(fore)?;
    if !below_upper[..usize::from(n_upper)].contains(&fore)
        || !below_fore[..usize::from(n_fore)].contains(&hand)
    {
        return Err(
            "the forearm is not below the upper arm, or the hand not below the forearm".into(),
        );
    }
    let hp = parent(hand);
    if hp < 0 {
        return Err("the hand has no parent".into());
    }
    let (below_hand, n_hand) = below(hand)?;
    // How many steps up from `b` its ancestor `top` is.
    let steps = |b: u16, top: u16| -> Option<usize> {
        let mut i = i32::from(b);
        for k in 0..64 {
            if i == i32::from(top) {
                return Some(k);
            }
            if i < 0 || i as u32 >= bones {
                return None;
            }
            i = i32::from(parent(i as u16));
        }
        None
    };
    let buf: usize = rd(skel + nm::SKEL_BUFFER);
    let place = |b: u16| -> String {
        if !plausible(buf) {
            return String::new();
        }
        let t = rd_x(buf + usize::from(b) * nm::TRANSFORM_V_SIZE).t;
        format!(" at ({:.3}, {:.3}, {:.3})", t.x, t.y, t.z)
    };
    // The hand's children; those with two or more bones below them, one after another, are the
    // fingers.
    let (mut roots, mut knuckles, mut chains, mut n_roots) = (
        [0u16; MAX_ROOTS],
        [0u16; MAX_ROOTS],
        [0usize; MAX_ROOTS],
        0usize,
    );
    let in_hand = &below_hand[..usize::from(n_hand)];
    let depth = |c: u16| {
        in_hand
            .iter()
            .filter_map(|d| steps(*d, c))
            .max()
            .unwrap_or(0)
    };
    let mut note = String::new();
    note.push_str(&format!(
        "hand {hand} (parent {hp}, {n_hand} bones) has children:"
    ));
    for c in in_hand
        .iter()
        .copied()
        .filter(|c| i32::from(parent(*c)) == i32::from(hand))
    {
        let deep = depth(c);
        note.push_str(&format!(" {c} (chain of {}){}", deep + 1, place(c)));
        // The next bone of the chain: the child with the most bones below it, one after another.
        let next = in_hand
            .iter()
            .copied()
            .filter(|d| i32::from(parent(*d)) == i32::from(c))
            .max_by_key(|d| depth(*d));
        if let (true, Some(k)) = (deep >= 2 && n_roots < MAX_ROOTS, next) {
            (roots[n_roots], knuckles[n_roots], chains[n_roots]) = (c, k, deep);
            n_roots += 1;
            note.push_str(&format!(", then {k}{}", place(k)));
        }
        note.push(';');
    }
    // The thumb: the one finger whose chain is shorter than the others'.
    let shortest = chains[..n_roots].iter().copied().min().unwrap_or(0);
    let short = || (0..n_roots).filter(|i| chains[*i] == shortest);
    let thumb = if n_roots == 5 && short().count() == 1 {
        short().next().map_or(u16::MAX, |i| i as u16)
    } else {
        u16::MAX
    };
    if thumb != u16::MAX {
        note.push_str(&format!(
            " thumb by its chain: {};",
            roots[usize::from(thumb)]
        ));
    }
    // The shoulder: what else hangs from the upper arm's parent. Those with bones below them
    // turn with the upper arm (their place from the shoulder is in the note).
    let active = rd::<u32>(skel + nm::SKEL_ACTIVE_BONES);
    let from_shoulder = |b: u16| -> String {
        if !plausible(buf) || u32::from(b) >= active || u32::from(upper) >= active {
            return String::new();
        }
        let object =
            |i: u16| rd_x(buf + (active as usize + 1 + usize::from(i)) * nm::TRANSFORM_V_SIZE).t;
        let d = object(b) - object(upper);
        format!(" ({:+.2}, {:+.2}, {:+.2})", d.x, d.y, d.z)
    };
    let (mut near, mut n_near, mut n_near_tops) = ([0u16; MAX_NEAR], 0usize, 0usize);
    note.push_str(&format!(
        " bone {up} (parent {}) has children:",
        parent(up as u16)
    ));
    let mut tops = [0u16; 8];
    for c in (0..bones as u16).filter(|c| i32::from(parent(*c)) == i32::from(up)) {
        let size = (0..bones as u16).filter(|d| steps(*d, c).is_some()).count();
        note.push_str(&format!(" {c} ({size} bones){};", place(c)));
        if c != upper && size > 1 && n_near_tops < tops.len() {
            tops[n_near_tops] = c;
            n_near_tops += 1;
        }
    }
    // The tops first, then the bones below them.
    for t in &tops[..n_near_tops] {
        near[n_near] = *t;
        n_near += 1;
    }
    let mut whole = true;
    for t in &tops[..n_near_tops] {
        note.push_str(&format!(
            " beside the arm, from the shoulder: {t}{}",
            from_shoulder(*t)
        ));
        for d in (0..bones as u16).filter(|d| *d != *t && steps(*d, *t).is_some()) {
            note.push_str(&format!(", {d} below {}{}", parent(d), from_shoulder(d)));
            if n_near < MAX_NEAR {
                near[n_near] = d;
                n_near += 1;
            } else {
                whole = false;
            }
        }
        note.push(';');
    }
    if !whole {
        // A part of a group turned and the rest not would tear it: none then.
        n_near = 0;
        note.push_str(&format!(
            " more than {MAX_NEAR} bones beside the arm: they are left as they are;"
        ));
    }
    let arm = Arm {
        ok: 1,
        upper,
        fore,
        hand,
        upper_parent: up as u16,
        fore_parent: fp as u16,
        hand_parent: hp as u16,
        n_upper,
        n_fore,
        n_hand,
        below_upper,
        below_fore,
        below_hand,
        n_roots: n_roots as u16,
        roots,
        knuckles,
        thumb,
        n_near: n_near as u16,
        near,
    };
    Ok((arm, note))
}

/// Finds `ped`'s skeleton and arms (again, when the skeleton is another one) for the detour.
/// Returns a line for the log when something changed.
///
/// # Safety
/// Inside the hook or on the home thread, with `ped` the live local player ped.
pub unsafe fn prepare(ped: usize) -> Option<String> {
    if !plausible(ped) {
        return None;
    }
    PLAYER.store(ped, Ordering::Relaxed);
    type GetSkeleton = extern "C" fn(usize) -> usize;
    type BoneIndex = extern "C" fn(usize, u32, *mut i32) -> bool;
    // SAFETY: verified sites; signatures as documented.
    let get: GetSkeleton =
        core::mem::transmute::<usize, GetSkeleton>(game_addr(g::CPED_GET_SKELETON.rva));
    let index: BoneIndex =
        core::mem::transmute::<usize, BoneIndex>(game_addr(g::SKEL_CONVERT_BONE_ID_TO_IDX.rva));
    let skel = get(ped);
    if !plausible(skel) {
        return None;
    }
    let sig = signature(skel);
    if SKEL.load(Ordering::Acquire) == skel && SIG.load(Ordering::Acquire) == sig {
        return None;
    }
    // Another skeleton, or other bones in it (other clothes): the detour stops, and the arms are
    // found once the pose is the game's again (the clothes' bones are told from it).
    SKEL.store(0, Ordering::Release);
    let wrote = WROTE_US.load(Ordering::Relaxed);
    if wrote != 0 && viper_rt::sys::now_us().saturating_sub(wrote) < 200_000 {
        return None;
    }
    let mut h = -1i32;
    if !index(skel, nm::BONE_HEAD, &mut h) || !(0..MAX_BONES as i32).contains(&h) {
        SKEL.store(0, Ordering::Release);
        return Some("vr arms: no head bone in the player's skeleton".into());
    }
    let sides = [
        (
            "left",
            [nm::BONE_L_UPPER_ARM, nm::BONE_L_FOREARM, nm::BONE_L_HAND],
        ),
        (
            "right",
            [nm::BONE_R_UPPER_ARM, nm::BONE_R_FOREARM, nm::BONE_R_HAND],
        ),
    ];
    let mut line = format!("vr arms: skeleton {skel:#x}, head bone {h}");
    let mut arms = [Arm::NONE; 2];
    for (k, (name, ids)) in sides.into_iter().enumerate() {
        match arm_bones(skel, ids) {
            Ok((a, note)) => {
                line.push_str(&format!(
                    "; {name} arm {}>{}>{} (parents {}, {}; {} and {} bones turn; {} fingers; {} bones beside the arm); {name} {note}",
                    a.upper, a.fore, a.hand, a.upper_parent, a.fore_parent, a.n_upper, a.n_fore, a.n_roots, a.n_near
                ));
                arms[k] = a;
            }
            Err(e) => line.push_str(&format!("; {name} arm not found: {e}")),
        }
    }
    let (first_cloth, n_subs, subs, mut clothes) = sub_ranges(skel);
    // The detour has not written to this skeleton for a while: the pose is the game's.
    let hierarchy = hierarchy_note(skel, first_cloth, n_subs, &subs);
    clothes.push_str(&clothes_bind(skel, &mut arms, first_cloth, n_subs, &subs));
    let riders = rest_bind(skel, &mut arms);
    RIG.write(Rig {
        skel,
        head: h as u16,
        arms,
        bones: rd::<u32>(skel + nm::SKEL_ACTIVE_BONES),
    });
    SIG.store(sig, Ordering::Release);
    BODY_DATA.store(rd::<usize>(skel + nm::SKEL_DATA_ARRAY), Ordering::Relaxed);
    SKEL.store(skel, Ordering::Release);
    line.push_str("\r\n            ");
    line.push_str(&hierarchy);
    line.push_str("\r\n            ");
    line.push_str(&bones_note(skel, &clothes));
    line.push_str("\r\n            vr arms: rest pose");
    line.push_str(&riders);
    Some(line)
}

/// Puts the detour in (from the home thread). `Ok`: how.
///
/// # Safety
/// Patches the game's code the first time.
pub unsafe fn start() -> Result<&'static str, String> {
    let how = install()?;
    let page = STUB.load(Ordering::Acquire);
    if page != 0 {
        core::ptr::write_volatile((page + SLOT) as *mut usize, detour as *const () as usize);
    }
    Ok(how)
}

/// The hands' goals from a hook call: per hand (left, right) where the wrist goes, in the ped's
/// axes from its origin (`None`: leave that arm to the animation), and where its fingers and its
/// thumb's side point (`None`: as the animation has the hand). Does not replace the test.
pub fn set_goals(now_us: u64, at: [Option<Vec3>; 2], turn: [Option<(Vec3, Vec3)>; 2]) {
    if GOALS.read().is_some_and(|g| g.mode == SIM) {
        return;
    }
    let p = |v: Option<Vec3>| v.map_or([0.0; 3], |v| [v.x, v.y, v.z]);
    let turn = turn.map(|t| t.filter(|(a, b)| a.is_finite() && b.is_finite()));
    GOALS.write(Goals {
        mode: LIVE,
        time_us: now_us,
        on: at.map(|v| u32::from(v.is_some_and(|v| v.is_finite()))),
        at: at.map(p),
        turn: turn.map(|t| u32::from(t.is_some())),
        along: turn.map(|t| p(t.map(|t| t.0))),
        thumb: turn.map(|t| p(t.map(|t| t.1))),
    });
}

/// The clothes' bones that hang from the arms turn with them, or stay as the game made them
/// (read when a skeleton's arms are found).
pub fn set_clothes_follow(on: bool) {
    CLOTHES.store(u32::from(on), Ordering::Relaxed);
}

/// The bones that ride on an arm without hanging from it turn with it, or stay as the game made
/// them (read when a skeleton's arms are found).
pub fn set_body_follow(on: bool) {
    RIDERS.store(u32::from(on), Ordering::Relaxed);
}

/// The other skeletons made from the player's body and posed as the player get the player's
/// arms too, or are only counted.
pub fn set_twin_follow(on: bool) {
    TWINS.store(u32::from(on), Ordering::Relaxed);
}

/// Puts the model function's detour in (from the home thread), unless the settings said not
/// to. The text says how it went, for the log.
///
/// # Safety
/// Patches the game's code the first time.
pub unsafe fn start_model() -> String {
    if MODEL_ALLOWED.load(Ordering::Relaxed) == 0 {
        return String::from("not put in (arm_model is off)");
    }
    match MODEL.install(model_detour as *const () as usize) {
        Ok(how) => String::from(how),
        Err(e) => format!("NOT in: {e}"),
    }
}

/// What the model's detour does for the player ([`MODEL_LEAVE`], [`MODEL_FEED`],
/// [`MODEL_SKIP`]); `allowed`: whether the detour may be put in at all.
pub fn set_model_mode(mode: u32, allowed: bool) {
    MODEL_MODE.store(mode.min(MODEL_SKIP), Ordering::Relaxed);
    MODEL_ALLOWED.store(u32::from(allowed), Ordering::Relaxed);
}

pub fn model_mode() -> u32 {
    MODEL_MODE.load(Ordering::Relaxed)
}

/// Puts the detour of the function that says where a shot goes in (from the home thread). The
/// text says how it went, for the log.
///
/// # Safety
/// Patches the game's code the first time.
pub unsafe fn start_vector() -> String {
    match VECTOR.install(vector_detour as *const () as usize) {
        Ok(how) => String::from(how),
        Err(e) => format!("NOT in: {e}"),
    }
}

/// Puts the detour of the function that keeps the weapons' muzzle records in (from the home
/// thread), unless `aim_record` is off, and starts its counts again. The text says how it went.
///
/// # Safety
/// Patches the game's code the first time.
pub unsafe fn start_record() -> String {
    reset_record_counts();
    if RECORD_MODE.load(Ordering::Relaxed) == 0 {
        return String::from("off (aim_record)");
    }
    match RECORD.install(record_detour as *const () as usize) {
        Ok(how) => String::from(how),
        Err(e) => format!("NOT in: {e}"),
    }
}

/// What is done with the player's gun's muzzle record: 0 nothing, [`RECORD_WATCH`],
/// [`RECORD_FAKE`].
pub fn set_record_mode(mode: u32) {
    RECORD_MODE.store(mode.min(RECORD_FAKE), Ordering::Relaxed);
}

pub fn record_mode() -> u32 {
    RECORD_MODE.load(Ordering::Relaxed)
}

fn reset_record_counts() {
    for c in [&R_NEAR, &R_FAKED, &V_REAL] {
        c.store(0, Ordering::Relaxed);
    }
    R_STATS.write(RecStats::NONE);
}

/// The player's shots are taken from the gun in the hand while the right arm is posed here, or
/// left to the game (from the camera).
pub fn set_hand_aim(on: bool) {
    HAND_AIM.store(u32::from(on), Ordering::Relaxed);
}

pub fn hand_aim() -> bool {
    HAND_AIM.load(Ordering::Relaxed) != 0
}

/// With `hand_aim`: the line the game gives is moved from its own hand to the hand posed here,
/// or left as it is.
pub fn set_hand_move(on: bool) {
    HAND_MOVE.store(u32::from(on), Ordering::Relaxed);
}

/// The shots' counts start again (when `hand_aim` changes).
pub fn reset_vector_counts() {
    for c in [
        &V_CALLS,
        &V_MINE,
        &V_GUN,
        &V_ALREADY,
        &V_NO_ARM,
        &V_FAILED,
        &V_MOVED,
        &V_FAR,
        &V_NO_HANDS,
    ]
    .into_iter()
    .chain(&V_LAST)
    .chain(&V_UP)
    {
        c.store(0, Ordering::Relaxed);
    }
    SHOT.write(Shot::NONE);
    reset_record_counts();
}

/// Whether the settings let the model's detour be put in.
pub fn model_allowed() -> bool {
    MODEL_ALLOWED.load(Ordering::Relaxed) != 0
}

/// The model detour's counts start again (when its way changes).
pub fn reset_model_counts() {
    for c in [
        &M_CALLS,
        &M_FED,
        &M_ALREADY,
        &M_STALE,
        &M_NONE,
        &M_ODD,
        &M_SKIPPED,
        &M_RESTORED,
        &M_OTHER_FRAME,
    ] {
        c.store(0, Ordering::Relaxed);
    }
}

/// How far an arm posed here is from the game's own: the wrist's way and the elbow's way (m),
/// and the upper arm's turn (degrees). `s`, `e`, `w`: the game's shoulder, elbow and wrist;
/// `elbow`, `wrist`: where the elbow and the wrist go.
pub fn arm_gap(s: Vec3, e: Vec3, w: Vec3, elbow: Vec3, wrist: Vec3) -> [f32; 3] {
    let (a, b) = (e - s, elbow - s);
    let (la, lb) = (a.length(), b.length());
    let turn = if la > 1e-4 && lb > 1e-4 {
        libm::acosf((a.dot(b) / (la * lb)).clamp(-1.0, 1.0)).to_degrees()
    } else {
        0.0
    };
    [(wrist - w).length(), (elbow - e).length(), turn]
}

fn gap_seen(k: usize, now: u64, gap: [f32; 3]) {
    for (i, v) in gap.iter().enumerate() {
        let n = if v.is_finite() {
            (v * if i == 2 { 10.0 } else { 1000.0 }) as u32
        } else {
            0
        };
        GAP_NOW[k][i].store(n, Ordering::Relaxed);
        GAP_MAX[k][i].fetch_max(n, Ordering::Relaxed);
    }
    GAP_US[k].store(now, Ordering::Relaxed);
    GAP_CALLS.fetch_add(1, Ordering::Relaxed);
}

/// The arms' gap is measured (`arm_gap`), or not.
pub fn set_gap(on: bool) {
    GAP_ON.store(u32::from(on), Ordering::Relaxed);
}

pub fn gap_on() -> bool {
    GAP_ON.load(Ordering::Relaxed) != 0
}

/// For the log, while the gap is measured: both arms' gap now and the largest since the last
/// call of this (then forgotten). `None` while no arm was posed in the last half second.
pub fn gap_note(now_us: u64) -> Option<String> {
    if !gap_on()
        || !GAP_US
            .iter()
            .any(|t| now_us.saturating_sub(t.load(Ordering::Relaxed)) < 500_000)
    {
        return None;
    }
    let mut s = format!("{} pose calls;", GAP_CALLS.swap(0, Ordering::Relaxed));
    for (k, name) in ["L", "R"].iter().enumerate() {
        let max = [0, 1, 2].map(|i| GAP_MAX[k][i].swap(0, Ordering::Relaxed));
        if now_us.saturating_sub(GAP_US[k].load(Ordering::Relaxed)) >= 500_000 {
            s.push_str(&format!(" {name} not posed;"));
            continue;
        }
        let now = [0, 1, 2].map(|i| GAP_NOW[k][i].load(Ordering::Relaxed));
        s.push_str(&format!(
            " {name} wrist {:.2} m (max {:.2}), elbow {:.2} m (max {:.2}), upper arm turned {:.0} deg (max {:.0});",
            now[0] as f32 / 1000.0,
            max[0] as f32 / 1000.0,
            now[1] as f32 / 1000.0,
            max[1] as f32 / 1000.0,
            now[2] as f32 / 10.0,
            max[2] as f32 / 10.0
        ));
    }
    Some(s)
}

/// The bones that follow the game's arms without hanging from them ([`follow_look`]) turn with
/// the arms, or are only told in the log.
pub fn set_arm_follow(on: bool) {
    FOLLOW.store(u32::from(on), Ordering::Relaxed);
}

/// How much of their part of the upper arm's turn the shoulder's helper bones take
/// ([`shoulder_weight`]): 0 none, 1 all of it.
pub fn set_shoulder_follow(f: f32) {
    SHOULDER.store(
        if f.is_finite() {
            f.clamp(0.0, 1.0)
        } else {
            0.0
        }
        .to_bits(),
        Ordering::Relaxed,
    );
}

/// The turned arm bones' rotations also go into the animation's frame, or only into the
/// skeleton's bones (0.9.5 and before).
pub fn set_frame_write(on: bool) {
    FRAME_WRITE.store(u32::from(on), Ordering::Relaxed);
}

/// For the watch (Ctrl+Num/): where the right upper arm's rotation is in the frame the player
/// was last posed from, and where its object entry is in the skeleton's bones. `None` before the
/// arms were found and a call was seen.
///
/// # Safety
/// Reads the game's skeleton.
pub unsafe fn watch_places() -> Option<(usize, usize)> {
    let rig = RIG
        .read()
        .filter(|r| r.skel != 0 && r.skel == SKEL.load(Ordering::Acquire))?;
    let arm = rig.arms[1];
    let (frame, map) = (FRAME.load(Ordering::Relaxed), MAP.load(Ordering::Relaxed));
    if arm.ok == 0 || !plausible(frame) || !plausible(map) {
        return None;
    }
    let n = rd::<u32>(rig.skel + nm::SKEL_ACTIVE_BONES) as usize;
    let buf: usize = rd(rig.skel + nm::SKEL_BUFFER);
    if n != rig.bones as usize || !plausible(buf) {
        return None;
    }
    let dof =
        frame + usize::from(rd::<u16>(map + usize::from(arm.upper) * FRAME_ENTRY + 2) & 0x7FFF) * 4;
    let object = buf + (n + 1 + usize::from(arm.upper)) * nm::TRANSFORM_V_SIZE;
    (readable(dof, 16) && readable(object, 16)).then_some((dof, object))
}

/// The test's goals on or off, or everything off.
pub fn set_mode(mode: u32) {
    GOALS.write(Goals {
        mode,
        time_us: 0,
        on: if mode == SIM { [1; 2] } else { [0; 2] },
        at: [[0.0; 3]; 2],
        turn: [0; 2],
        along: [[0.0; 3]; 2],
        thumb: [[0.0; 3]; 2],
    });
}

pub fn mode() -> u32 {
    GOALS.read().map_or(OFF, |g| g.mode)
}

pub fn reset_counts() {
    for c in [
        &CALLS,
        &MINE,
        &MISFITS,
        &STALE,
        &BAD_SIZE,
        &FRAME_MISFITS,
        &FRAME_EMPTY,
        &FRAME_KEPT,
        &FRAME_CHANGES,
        &SAME_FRAME,
        &SAME_DATA,
    ]
    .into_iter()
    .chain(&WRITTEN)
    .chain(&UNREACHED)
    .chain(&SKIPPED)
    .chain(&TURNED)
    .chain(&NO_AXES)
    .chain(&FRAMED)
    {
        c.store(0, Ordering::Relaxed);
    }
    for list in [&FRAMES, &SAME_FRAME_SKELS, &SAME_DATA_SKELS] {
        for slot in list {
            slot.store(0, Ordering::Relaxed);
        }
    }
    FRAME.store(0, Ordering::Relaxed);
    for i in 0..MAX_OTHERS {
        for c in [
            &O_CALLS[i],
            &O_FRAME[i],
            &O_BODY[i],
            &O_WROTE[i],
            &O_OTHER_POSE[i],
            &O_NO_ARM[i],
            &O_MATCH[i],
            &O_ARMS[i],
        ] {
            c.store(0, Ordering::Relaxed);
        }
        OTHERS[i].store(0, Ordering::Relaxed);
    }
    O_LOST.store(0, Ordering::Relaxed);
    reset_model_counts();
    reset_vector_counts();
    for slot in &M_ITEMS {
        slot.store(0, Ordering::Relaxed);
    }
    if let Some(mut s) = SEEN.read() {
        s.have = 0;
        SEEN.write(s);
    }
}

/// The counts since the last reset, and what the first writing call saw.
pub fn describe() -> String {
    let l = |a: &AtomicU32| a.load(Ordering::Relaxed);
    let mut s = format!(
        "pose calls {} player {} | written L {} R {} (goal out of reach L {} R {}; no bend L {} R {}) | hands turned L {} R {} (fingers not told L {} R {}) | misfits {} stale {} bad size {}",
        l(&CALLS),
        l(&MINE),
        l(&WRITTEN[0]),
        l(&WRITTEN[1]),
        l(&UNREACHED[0]),
        l(&UNREACHED[1]),
        l(&SKIPPED[0]),
        l(&SKIPPED[1]),
        l(&TURNED[0]),
        l(&TURNED[1]),
        l(&NO_AXES[0]),
        l(&NO_AXES[1]),
        l(&MISFITS),
        l(&STALE),
        l(&BAD_SIZE)
    );
    let list = |l: &[AtomicUsize; 4], bones: bool| {
        let mut t = String::new();
        for v in l
            .iter()
            .map(|a| a.load(Ordering::Relaxed))
            .filter(|v| *v != 0)
        {
            t.push_str(&format!(" {v:#x}"));
            if bones && readable(v, nm::SKEL_ACTIVE_BONES + 4) {
                // SAFETY: a skeleton the pose function was called with, its memory still there.
                t.push_str(&format!(" ({} bones)", unsafe {
                    rd::<u32>(v + nm::SKEL_ACTIVE_BONES)
                }));
            }
        }
        t
    };
    s.push_str(&format!(
        " | frame: arm turns written L {} R {} (values not as read {}, none there {}, found as this mod left them {}); the player's frames:{} (another than the call before: {} times); other skeletons posed from the player's frame: {} calls{}; other skeletons with the player's body: {} calls{}",
        l(&FRAMED[0]),
        l(&FRAMED[1]),
        l(&FRAME_MISFITS),
        l(&FRAME_EMPTY),
        l(&FRAME_KEPT),
        list(&FRAMES, false),
        l(&FRAME_CHANGES),
        l(&SAME_FRAME),
        list(&SAME_FRAME_SKELS, true),
        l(&SAME_DATA),
        list(&SAME_DATA_SKELS, true)
    ));
    s.push_str(" | the other skeletons, each:");
    s.push_str(&twin_note());
    s.push_str(&follow_note());
    s.push_str(&model_note());
    s.push_str(&vector_note());
    s.push_str(&record_note());
    if let Some(sn) = SEEN.read().filter(|s| s.have != 0) {
        s.push_str(&format!(
            " | first write: {} bones, root entry q {:.2?} t {:.2?}, head {:.2?}",
            sn.bones,
            &sn.root[..4],
            &sn.root[4..],
            sn.head
        ));
        for (k, name) in ["L", "R"].into_iter().enumerate() {
            let a = sn.arm[k];
            if a != [0.0; 9] {
                let len = |i: usize| {
                    Vec3::new(a[i + 3] - a[i], a[i + 4] - a[i + 1], a[i + 5] - a[i + 2]).length()
                };
                s.push_str(&format!(
                    "; {name} shoulder {:.2?} elbow {:.2?} wrist {:.2?} (bones {:.2} + {:.2} m) goal {:.2?} hand q {:.2?}, its fingers along {:.2?} and thumb's side {:.2?} (its own axes)",
                    &a[..3],
                    &a[3..6],
                    &a[6..],
                    len(0),
                    len(3),
                    sn.goal[k],
                    sn.hand_q[k],
                    &sn.axes[k][..3],
                    &sn.axes[k][3..]
                ));
            }
        }
    }
    s
}

/// On unload (and when nothing is wanted any more): the page's slot goes back to the original
/// function, and calls in our code are let finish (bounded wait).
pub fn unload() {
    set_mode(OFF);
    MODEL.release();
    VECTOR.release();
    RECORD.release();
    let page = STUB.load(Ordering::Acquire);
    let orig = ORIGINAL.load(Ordering::Acquire);
    if page != 0 && orig != 0 {
        // SAFETY: our own page, the slot is a pointer-sized aligned field.
        unsafe { core::ptr::write_volatile((page + SLOT) as *mut usize, orig) };
    }
    if (page != 0 && orig != 0) || MODEL.installed() || VECTOR.installed() {
        let start = viper_rt::sys::now_us();
        while IN_FLIGHT.load(Ordering::Acquire) != 0
            && viper_rt::sys::now_us().saturating_sub(start) < 100_000
        {
            core::hint::spin_loop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1.0e-4
    }

    /// The arm after a bend: elbow and wrist.
    fn bent(s: Vec3, e: Vec3, w: Vec3, b: &Bend) -> (Vec3, Vec3) {
        let e1 = s + rotate(b.upper, e - s);
        let w1 = s + rotate(b.upper, w - s);
        (e1, b.elbow + rotate(b.fore, w1 - b.elbow))
    }

    #[test]
    fn the_gap_of_an_arm_against_the_games() {
        let (s, e, w) = (
            Vec3::new(0.0, 0.0, 1.4),
            Vec3::new(0.0, 0.0, 1.1),
            Vec3::new(0.0, 0.0, 0.8),
        );
        // Left as the game has it: no gap.
        assert_eq!(arm_gap(s, e, w, e, w), [0.0, 0.0, 0.0]);
        // The arm raised straight ahead: the upper arm turned a quarter turn.
        let g = arm_gap(s, e, w, Vec3::new(0.0, 0.3, 1.4), Vec3::new(0.0, 0.6, 1.4));
        assert!(
            (g[0] - libm::sqrtf(0.72)).abs() < 1e-4
                && (g[1] - libm::sqrtf(0.18)).abs() < 1e-4
                && (g[2] - 90.0).abs() < 1e-3,
            "{g:?}"
        );
        // Only the forearm bent: the elbow stays, the wrist moves.
        let g = arm_gap(s, e, w, e, Vec3::new(0.0, 0.3, 1.1));
        assert!(g[0] > 0.4 && g[1] == 0.0 && g[2] == 0.0, "{g:?}");
    }

    #[test]
    fn the_wrist_reaches_a_goal_within_reach_and_the_bones_keep_their_lengths() {
        let (s, e, w) = (
            Vec3::new(0.2, 0.0, 1.4),
            Vec3::new(0.25, 0.0, 1.12),
            Vec3::new(0.27, 0.05, 0.86),
        );
        let goal = Vec3::new(0.3, 0.4, 1.2);
        let b = solve(s, e, w, goal, Vec3::new(0.5, -0.4, -1.0)).unwrap();
        let (e1, w1) = bent(s, e, w, &b);
        assert!(b.reached);
        assert!(close(e1, b.elbow), "{e1:?} {:?}", b.elbow);
        assert!(close(w1, goal), "{w1:?}");
        assert!(((e1 - s).length() - (e - s).length()).abs() < 1.0e-4);
        assert!(((w1 - e1).length() - (w - e).length()).abs() < 1.0e-4);
        // The elbow is below the line from shoulder to hand.
        let mid = s + (goal - s) * 0.5;
        assert!(e1.z < mid.z);
    }

    #[test]
    fn a_goal_too_far_stretches_the_arm_towards_it() {
        let (s, e, w) = (
            Vec3::new(0.2, 0.0, 1.4),
            Vec3::new(0.2, 0.0, 1.1),
            Vec3::new(0.2, 0.0, 0.85),
        );
        let goal = Vec3::new(0.2, 1.5, 1.4);
        let b = solve(s, e, w, goal, Vec3::new(0.5, -0.4, -1.0)).unwrap();
        let (_, w1) = bent(s, e, w, &b);
        assert!(!b.reached);
        assert!(close(w1, b.wrist));
        assert!(
            (w1.y - 0.55).abs() < 0.01 && (w1.z - 1.4).abs() < 0.03,
            "{w1:?}"
        );
    }

    #[test]
    fn an_arc_turns_one_direction_into_the_other() {
        let (a, b) = (Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 1.0, 0.0));
        assert!(close(rotate(arc(a, b), a), b));
        assert!(close(rotate(arc(a, -a), a), -a));
    }

    /// A right hand's knuckles in the hand bone's axes: fingers along +x, the thumb's side
    /// towards -z, the palm towards -y (thumb, index, middle, ring, little).
    fn right_hand() -> [Vec3; 5] {
        [
            Vec3::new(0.03, -0.02, -0.03),
            Vec3::new(0.09, 0.0, -0.03),
            Vec3::new(0.092, 0.0, -0.005),
            Vec3::new(0.088, 0.0, 0.015),
            Vec3::new(0.078, 0.0, 0.035),
        ]
    }

    #[test]
    fn a_hand_tells_its_fingers_from_its_thumb() {
        let (along, thumb) = hand_axes(&right_hand(), None).unwrap();
        assert!(along.x > 0.99, "{along:?}");
        assert!(
            thumb.z < -0.99 && along.dot(thumb).abs() < 1.0e-4,
            "{thumb:?}"
        );
        // In any order of the fingers, and mirrored (a left hand).
        let mut other = right_hand();
        other.swap(0, 3);
        let (a2, t2) = hand_axes(&other, None).unwrap();
        assert!(close(a2, along) && close(t2, thumb));
        let left = right_hand().map(|v| Vec3::new(v.x, v.y, -v.z));
        let (a3, t3) = hand_axes(&left, None).unwrap();
        assert!(a3.x > 0.99 && t3.z > 0.99, "{a3:?} {t3:?}");
        // Four chains are not a hand.
        assert!(hand_axes(&right_hand()[..4], None).is_none());
        // Told which is the thumb, the same.
        let (a4, t4) = hand_axes(&right_hand(), Some(0)).unwrap();
        assert!(close(a4, along) && close(t4, thumb));
    }

    #[test]
    fn a_part_of_a_turn_is_a_smaller_turn_around_the_same_line() {
        let q = arc(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        assert!(close(
            rotate(part(q, 1.0), Vec3::new(1.0, 0.0, 0.0)),
            Vec3::new(0.0, 1.0, 0.0)
        ));
        assert!(close(
            rotate(part(q, 0.0), Vec3::new(1.0, 0.0, 0.0)),
            Vec3::new(1.0, 0.0, 0.0)
        ));
        let half = rotate(part(q, 0.5), Vec3::new(1.0, 0.0, 0.0));
        assert!(
            (half.x - half.y).abs() < 1.0e-4 && half.z.abs() < 1.0e-4,
            "{half:?}"
        );
        assert!(close(
            rotate(part(q, f32::NAN), Vec3::new(1.0, 0.0, 0.0)),
            Vec3::new(1.0, 0.0, 0.0)
        ));
    }

    #[test]
    fn a_turn_puts_the_fingers_and_the_thumb_where_they_are_wanted() {
        let (f, t) = hand_axes(&right_hand(), None).unwrap();
        for (c, d) in [
            (Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(0.0, 0.0, 1.0), Vec3::new(-1.0, 0.0, 0.0)),
            (Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0)),
            (Vec3::new(0.6, 0.8, 0.0), Vec3::new(0.0, 0.3, 1.0)),
        ] {
            let q = frame_turn(f, t, c, d).unwrap();
            let c1 = unit(c).unwrap();
            let d1 = unit(d - c1 * d.dot(c1)).unwrap();
            assert!(close(rotate(q, f), c1), "{c:?}: {:?}", rotate(q, f));
            assert!(close(rotate(q, t), d1), "{d:?}: {:?}", rotate(q, t));
        }
        // A right hand with its fingers ahead and its thumb up shows its back to the right.
        let q = frame_turn(f, t, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)).unwrap();
        let palm = rotate(q, Vec3::new(0.0, -1.0, 0.0));
        assert!(palm.x < -0.99, "{palm:?}");
    }

    #[test]
    fn shared_data_reads_back() {
        static S: Seq<[u32; 3]> = Seq::new([0; 3]);
        S.write([1, 2, 3]);
        assert_eq!(S.read(), Some([1, 2, 3]));
    }

    /// The 0.9.2 log's left shoulder helpers (from the shoulder; the arm hangs): those along
    /// the arm take all of its turn, those at the joint half, those towards the neck none.
    #[test]
    fn the_shoulders_helpers_follow_the_arm_by_where_they_are() {
        let v = Vec3::new;
        let (s, e) = (v(-0.20, -0.04, 0.44), v(-0.29, 0.00, 0.16));
        let c = s + v(0.17, 0.01, -0.01);
        let w = |x: f32, y: f32, z: f32| shoulder_weight(s + v(x, y, z), s, e, c);
        // 199, 200: on the upper arm.
        assert!(w(-0.04, 0.03, -0.10) > 0.99 && w(-0.02, 0.03, -0.13) > 0.99);
        // 205: at the joint. 202: out past it.
        assert!(
            (w(0.01, -0.01, 0.00) - 0.5).abs() < 0.01 && (w(-0.05, 0.04, 0.04) - 0.5).abs() < 0.01
        );
        // 198 (the group's top, at the collarbone's start), 201, 203, 206, 207, 213: towards the neck.
        for p in [
            (0.17, 0.01, -0.01),
            (0.02, -0.01, 0.08),
            (0.14, 0.06, 0.01),
            (0.04, 0.00, 0.08),
            (0.08, -0.01, 0.07),
            (0.05, 0.01, 0.06),
        ] {
            assert_eq!(w(p.0, p.1, p.2), 0.0, "{p:?}");
        }
        // 204, 209, 211, 212: behind, towards the back: little or none.
        for p in [
            (0.02, -0.10, 0.04),
            (0.09, -0.07, 0.05),
            (0.13, -0.07, 0.05),
            (0.09, -0.12, -0.06),
        ] {
            assert!(w(p.0, p.1, p.2) < 0.2, "{p:?}");
        }
        // The same on the right.
        let (s, e) = (v(0.16, -0.05, 0.44), v(0.27, -0.05, 0.16));
        let c = s + v(-0.17, 0.01, -0.01);
        assert!(shoulder_weight(s + v(0.04, 0.03, -0.10), s, e, c) > 0.99);
        assert_eq!(shoulder_weight(s + v(-0.04, 0.00, 0.08), s, e, c), 0.0);
    }

    /// A made-up skeleton with some of the body's bones, as the game's memory has one: the
    /// skeleton's fields, and its buffer (locals, the root entry, objects, then for each bone
    /// of the whole skeleton its entry or -1). `bones`: (bone, where it is).
    struct Fake {
        skel: alloc::vec::Vec<u64>,
        buf: alloc::vec::Vec<u64>,
        n: usize,
    }

    impl Fake {
        fn new(total: usize, bones: &[(u16, Vec3)]) -> Fake {
            let n = bones.len();
            let mut f = Fake {
                skel: alloc::vec![0u64; 0x1E0 / 8],
                buf: alloc::vec![0u64; ((2 * n + 1) * 0x30 + 2 * total).div_ceil(8) + 1],
                n,
            };
            let (skel, buf) = (f.skel.as_mut_ptr() as usize, f.buf.as_mut_ptr() as usize);
            unsafe {
                *(skel as *mut usize) = buf;
                *((skel + nm::SKEL_PRIMARY_BONES) as *mut u32) = total as u32;
                *((skel + nm::SKEL_TOTAL_BONES) as *mut u32) = total as u32;
                *((skel + nm::SKEL_ACTIVE_BONES) as *mut u32) = n as u32;
                let slots = buf + (2 * n + 1) * 0x30;
                for b in 0..total {
                    *((slots + 2 * b) as *mut i16) = -1;
                }
                for (s, (b, at)) in bones.iter().enumerate() {
                    *((slots + 2 * usize::from(*b)) as *mut i16) = s as i16;
                    for entry in [buf + s * 0x30, buf + (n + 1 + s) * 0x30] {
                        wr_q(entry, [0.0, 0.0, 0.0, 1.0]);
                    }
                    wr_t(buf + (n + 1 + s) * 0x30, *at);
                }
            }
            f
        }

        fn object(&self, s: usize) -> Xform {
            unsafe { rd_x(self.buf.as_ptr() as usize + (self.n + 1 + s) * 0x30) }
        }
    }

    /// A skeleton with the player's body and the player's pose gets the player's arm, by the
    /// entries its bones have there; one in another pose is left as it is.
    #[test]
    fn a_twin_in_the_players_pose_gets_the_arm_and_another_ped_does_not() {
        let v = Vec3::new;
        // The body: 0 root, 1 spine, 2 collarbone, 3 upper arm, 4 forearm, 5 hand, 6 head, 7 a finger.
        let places = [
            v(0.0, 0.0, 0.0),
            v(0.0, 0.0, 0.3),
            v(-0.05, 0.0, 0.45),
            v(-0.2, 0.0, 0.45),
            v(-0.2, 0.0, 0.15),
            v(-0.2, 0.05, -0.1),
            v(0.0, 0.05, 0.64),
            v(-0.2, 0.06, -0.18),
        ];
        let mut arm = Arm::NONE;
        arm.ok = 1;
        (
            arm.upper,
            arm.fore,
            arm.hand,
            arm.upper_parent,
            arm.fore_parent,
            arm.hand_parent,
        ) = (3, 4, 5, 2, 3, 4);
        (arm.n_upper, arm.n_fore, arm.n_hand) = (4, 3, 2);
        arm.below_upper[..4].copy_from_slice(&[3, 4, 5, 7]);
        arm.below_fore[..3].copy_from_slice(&[4, 5, 7]);
        arm.below_hand[..2].copy_from_slice(&[5, 7]);
        let rig = Rig {
            skel: 1,
            head: 6,
            arms: [arm, Arm::NONE],
            bones: 8,
        };
        let mut kept = Kept {
            have: 8,
            at: [[0.0; 3]; KEPT],
            axes: [[0.0; 6]; 2],
            axes_ok: [0; 2],
        };
        for (b, p) in places.iter().enumerate() {
            kept.at[b] = [p.x, p.y, p.z];
        }
        let goal = v(-0.35, 0.3, 0.4);
        let goals = Goals {
            mode: LIVE,
            time_us: 1000,
            on: [1, 0],
            at: [[goal.x, goal.y, goal.z], [0.0; 3]],
            turn: [0; 2],
            along: [[0.0; 3]; 2],
            thumb: [[0.0; 3]; 2],
        };
        // The twin has the spine, the collarbone, the arm and the head, in an order of its own
        // (no root, no finger): 9 bones there would be more, it has 6 of the 8.
        let order = [6u16, 1, 2, 5, 4, 3];
        let mut bones: alloc::vec::Vec<(u16, Vec3)> = order
            .iter()
            .map(|b| (*b, places[usize::from(*b)]))
            .collect();
        // (Eight bones are needed to tell a pose: two more of the body, where the player's are.)
        let twin = Fake::new(8, &bones);
        let skel = twin.skel.as_ptr() as usize;
        unsafe { twin_arms(skel, 14, &goals, &kept, &rig, 1000) };
        // Six bones are too few to tell the pose by: nothing is written.
        assert!(close(twin.object(3).t, places[5]) && O_WROTE[14].load(Ordering::Relaxed) == 0);
        // With the root and the finger too it is told, and the hand goes to the goal.
        bones.push((0, places[0]));
        bones.push((7, places[7]));
        let twin = Fake::new(8, &bones);
        unsafe { twin_arms(twin.skel.as_ptr() as usize, 14, &goals, &kept, &rig, 1000) };
        assert_eq!(O_WROTE[14].load(Ordering::Relaxed), 1);
        let (shoulder, elbow, hand, finger) = (
            twin.object(5).t,
            twin.object(4).t,
            twin.object(3).t,
            twin.object(7).t,
        );
        assert!(close(shoulder, places[3]) && close(hand, goal), "{hand:?}");
        assert!(
            ((elbow - shoulder).length() - 0.3).abs() < 1.0e-3
                && ((hand - elbow).length() - (places[5] - places[4]).length()).abs() < 1.0e-3
        );
        // The finger keeps its distance from the hand; the head, the spine and the collarbone stay.
        assert!(((finger - hand).length() - (places[7] - places[5]).length()).abs() < 1.0e-3);
        assert!(
            close(twin.object(0).t, places[6])
                && close(twin.object(1).t, places[1])
                && close(twin.object(2).t, places[2])
        );
        // The forearm's local says how it is turned from the upper arm now.
        let (u, f) = (twin.object(5), twin.object(4));
        let local = unsafe { rd_x(twin.buf.as_ptr() as usize + 4 * 0x30) };
        let want = qmul(conj(u.q), f.q);
        assert!(local
            .q
            .iter()
            .zip(want)
            .all(|(a, b)| (a - b).abs() < 1.0e-5));
        // Another ped with the same body, its arm elsewhere: counted, not written.
        let mut other = bones.clone();
        for (b, p) in other.iter_mut() {
            if [3, 4, 5, 7].contains(b) {
                *p = *p + v(0.0, 0.1, 0.05);
            }
        }
        let ped = Fake::new(8, &other);
        unsafe { twin_arms(ped.skel.as_ptr() as usize, 15, &goals, &kept, &rig, 1000) };
        assert_eq!(
            (
                O_WROTE[15].load(Ordering::Relaxed),
                O_OTHER_POSE[15].load(Ordering::Relaxed)
            ),
            (0, 1)
        );
        assert!(close(ped.object(3).t, places[5] + v(0.0, 0.1, 0.05)));
        // And stale goals write nothing.
        let twin = Fake::new(8, &bones);
        unsafe {
            twin_arms(
                twin.skel.as_ptr() as usize,
                13,
                &goals,
                &kept,
                &rig,
                1000 + STALE_US + 1,
            )
        };
        assert!(close(twin.object(3).t, places[5]) && O_WROTE[13].load(Ordering::Relaxed) == 0);
    }

    /// A bone's place in the skeleton comes from its parents', whatever their order in the list.
    #[test]
    fn the_rest_pose_follows_the_parents() {
        let v = Vec3::new;
        let quarter = [
            0.0,
            0.0,
            core::f32::consts::FRAC_1_SQRT_2,
            core::f32::consts::FRAC_1_SQRT_2,
        ]; // x to y
        let x = |q: [f32; 4], t: Vec3| Xform { q, t };
        let id = [0.0, 0.0, 0.0, 1.0];
        // 0: the root, turned; 1 hangs from 2 (which comes after it); 2 from 0; 3 from itself; 4 from nowhere in the list.
        let locals = [
            x(quarter, v(1.0, 0.0, 0.0)),
            x(id, v(0.5, 0.0, 0.0)),
            x(id, v(2.0, 0.0, 0.0)),
            x(id, v(0.0, 0.0, 0.0)),
            x(id, v(0.0, 0.0, 0.0)),
        ];
        let out = objects_from(&locals, &[-1, 2, 0, 3, 9]);
        assert!(close(out[0].unwrap().t, v(1.0, 0.0, 0.0)));
        assert!(close(out[2].unwrap().t, v(1.0, 2.0, 0.0)));
        assert!(close(out[1].unwrap().t, v(1.0, 2.5, 0.0)));
        assert!(out[3].is_none() && out[4].is_none());
    }

    #[test]
    fn the_distance_to_a_stretch_is_to_its_nearest_point() {
        let v = Vec3::new;
        let (d, f) = to_stretch(v(0.5, 0.2, 0.0), v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0));
        assert!((d - 0.2).abs() < 1.0e-6 && (f - 0.5).abs() < 1.0e-6);
        let (d, f) = to_stretch(v(1.3, 0.4, 0.0), v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0));
        assert!((d - 0.5).abs() < 1.0e-6 && f == 1.0);
    }

    /// An arm stretched to the side in the rest pose and hanging now: the bones it carries keep
    /// their place on it, the body's bones beside it do not, and bones away from it are not
    /// looked at.
    #[test]
    fn an_arm_carries_the_bones_that_keep_their_place_on_it() {
        let v = Vec3::new;
        let id = [0.0, 0.0, 0.0, 1.0];
        let x = |q: [f32; 4], t: Vec3| Xform { q, t };
        // Rest: shoulder at (-0.2, 0, 1.4), the arm along -x. Now: turned a quarter around y
        // at the shoulder, so that it hangs along -z (-x goes to -z: x to z).
        let s = v(-0.2, 0.0, 1.4);
        let rest_arm = [
            x(id, s),
            x(id, s + v(-0.3, 0.0, 0.0)),
            x(id, s + v(-0.56, 0.0, 0.0)),
        ];
        let turn = arc(v(-1.0, 0.0, 0.0), v(0.0, 0.0, -1.0));
        let moved = |p: Vec3| s + rotate(turn, p - s);
        let now_arm = [
            x(turn, s),
            x(turn, moved(rest_arm[1].t)),
            x(turn, moved(rest_arm[2].t)),
        ];
        // A sleeve's bone at the middle of the upper arm, 5 cm off its line, carried.
        let sleeve = s + v(-0.15, 0.05, 0.0);
        let (part, off) = rides_on(&rest_arm, &now_arm, sleeve, moved(sleeve)).unwrap();
        assert!(off < 0.001 && part == 0, "{part} {off}");
        // The same bone left where the animation's arm was: it is seen, and it is not carried.
        let (_, off) = rides_on(&rest_arm, &now_arm, sleeve, sleeve).unwrap();
        assert!(off > 0.15, "{off}");
        // A cuff's bone at the wrist, carried by the hand: also found.
        let cuff = s + v(-0.6, 0.0, 0.03);
        let (part, off) = rides_on(&rest_arm, &now_arm, cuff, moved(cuff)).unwrap();
        assert!(off < 0.001 && part == 2, "{part} {off}");
        // A bone of the chest by the shoulder joint, and one at the hip: not on the arm.
        assert!(rides_on(
            &rest_arm,
            &now_arm,
            s + v(0.02, 0.05, -0.05),
            s + v(0.02, 0.05, -0.05)
        )
        .is_none());
        assert!(rides_on(
            &rest_arm,
            &now_arm,
            v(-0.15, 0.0, 0.95),
            v(-0.15, 0.0, 0.95)
        )
        .is_none());
        // With the forearm bent now, a bone on the forearm keeps its place on the forearm only.
        let bend = arc(v(0.0, 0.0, -1.0), v(0.0, 1.0, 0.0));
        let elbow = now_arm[1].t;
        let fore_q = qmul(bend, turn);
        let on_fore = |p: Vec3| elbow + rotate(bend, moved(p) - elbow);
        let bent = [
            now_arm[0],
            x(fore_q, elbow),
            x(fore_q, on_fore(rest_arm[2].t)),
        ];
        let ring = s + v(-0.45, 0.0, 0.04);
        let (part, off) = rides_on(&rest_arm, &bent, ring, on_fore(ring)).unwrap();
        assert!(part == 1 && off < 0.001, "{part} {off}");
        // And one on the upper arm, 15 cm from the elbow, its place on the upper arm.
        let (part, off) = rides_on(&rest_arm, &bent, sleeve, moved(sleeve)).unwrap();
        assert!(part == 0 && off < 0.001, "{part} {off}");
    }

    /// A zeroed [`Track`] for `parents` (-1: none), with `listed` never looked at.
    fn track_for(parents: &[i32], listed: &[usize]) -> alloc::boxed::Box<Track> {
        // SAFETY: all zero is a valid `Track`.
        let mut t = unsafe {
            alloc::boxed::Box::from_raw(alloc::alloc::alloc_zeroed(
                core::alloc::Layout::new::<Track>(),
            ) as *mut Track)
        };
        t.n = parents.len() as u32;
        for (b, p) in parents.iter().enumerate() {
            t.up[b] = if *p < 0 { 0 } else { *p as u16 + 1 };
        }
        for b in listed {
            t.dead[*b] = LISTED;
        }
        t
    }

    /// A turn of `deg` degrees around `axis`.
    fn turn_by(axis: Vec3, deg: f32) -> [f32; 4] {
        let a = unit(axis).unwrap();
        let (s, c) = (
            libm::sinf(deg.to_radians() / 2.0),
            libm::cosf(deg.to_radians() / 2.0),
        );
        [a.x * s, a.y * s, a.z * s, c]
    }

    /// The pose of a small body at `time` (0 to 1 over a few steps): 0 root, 1 spine, 2
    /// collarbone, 3 upper arm, 4 forearm, 5 hand, 6 a chest bone, 7 a sleeve's bone that hangs
    /// from the spine but is kept on the forearm, 8 a bone below it, 9 a bone at the shoulder
    /// joint that does not turn with the arm, 10 a thigh, 11 a finger. `swing`: the arm swings
    /// and bends (else only the spine sways, the arm with it).
    fn body_at(time: f32, swing: bool) -> alloc::vec::Vec<Xform> {
        let v = Vec3::new;
        let x = |q: [f32; 4], t: Vec3| Xform { q, t };
        let wave = libm::sinf(time * 6.283);
        let root = Xform::IDENTITY;
        let spine = root.then(x(turn_by(v(0.0, 0.0, 1.0), 8.0 * wave), v(0.0, 0.0, 1.1)));
        let collar = spine.then(x(Xform::IDENTITY.q, v(-0.03, 0.0, 0.32)));
        let arm = if swing { 35.0 * wave } else { 0.0 };
        let upper = collar.then(x(turn_by(v(1.0, 0.0, 0.0), arm), v(-0.17, 0.0, 0.0)));
        let fore = upper.then(x(
            turn_by(
                v(1.0, 0.0, 0.0),
                if swing { 25.0 + 20.0 * wave } else { 25.0 },
            ),
            v(0.0, 0.0, -0.28),
        ));
        let hand = fore.then(x(
            turn_by(v(0.0, 0.0, 1.0), if swing { 15.0 * wave } else { 0.0 }),
            v(0.0, 0.0, -0.26),
        ));
        let chest = spine.then(x(Xform::IDENTITY.q, v(-0.12, 0.08, 0.25)));
        let sleeve = fore.then(x(turn_by(v(0.0, 1.0, 0.0), 30.0), v(0.03, 0.0, -0.10)));
        let below = sleeve.then(x(Xform::IDENTITY.q, v(0.0, 0.02, -0.05)));
        let joint = collar.then(x(Xform::IDENTITY.q, v(-0.17, 0.01, 0.0)));
        let thigh = root.then(x(Xform::IDENTITY.q, v(-0.1, 0.0, 0.95)));
        let finger = hand.then(x(Xform::IDENTITY.q, v(0.0, 0.0, -0.09)));
        alloc::vec![
            root, spine, collar, upper, fore, hand, chest, sleeve, below, joint, thigh, finger
        ]
    }

    const BODY_PARENTS: [i32; 12] = [-1, 0, 1, 2, 3, 4, 1, 1, 7, 2, 0, 5];

    fn looks(t: &mut Track, count: usize, swing: bool) {
        for i in 0..count {
            let pose = body_at(i as f32 / count as f32, swing);
            let object = |b: usize| pose[b];
            let mut segs: [Option<(Xform, Vec3)>; SEGS] = [None; SEGS];
            segs[0] = Some((pose[3], pose[4].t));
            segs[1] = Some((pose[4], pose[5].t));
            segs[2] = Some((
                pose[5],
                pose[5].t + rotate(pose[5].q, Vec3::new(0.0, 0.0, -0.1)),
            ));
            follow_look(t, pose.len(), &object, &segs);
        }
    }

    #[test]
    fn a_bone_kept_on_the_forearm_follows_it_and_the_torsos_bones_do_not() {
        // The arm's own bones (and its parents) are in the lists: never looked at.
        let mut t = track_for(&BODY_PARENTS, &[0, 1, 2, 3, 4, 5, 11]);
        looks(&mut t, 60, true);
        let (bone, seg, count, direct) = follow_find(&t);
        // The sleeve's bone follows the left forearm (part 1); the bone below it comes with it.
        assert_eq!(
            (count, direct),
            (2, 1),
            "{:?} {:?}",
            &bone[..count],
            &seg[..count]
        );
        assert_eq!((bone[0], seg[0], bone[1], seg[1]), (7, 1, 8, 1));
        // The chest's bone, the one at the shoulder joint and the thigh do not follow any part.
        assert!([6, 9, 10].iter().all(|b| follow_part(&t, *b).is_none()));
        // The one at the joint keeps its place on the upper arm but not its turn: that is why.
        let (ok, dev, moved, r, turned) = follow_judge(&t.pairs[9][0]).unwrap();
        assert!(
            !ok && dev <= FOLLOW_KEEP * moved && r > FOLLOW_TURN * turned,
            "{dev} {moved} {r} {turned}"
        );
        // The log names it and its numbers.
        let numbers = follow_judge(&t.pairs[7][1]).unwrap();
        assert!(
            numbers.0
                && numbers.1 < 0.001
                && numbers.2 > 0.1
                && numbers.3 < 1.0
                && numbers.4 > 20.0,
            "{numbers:?}"
        );
    }

    #[test]
    fn nothing_is_said_while_the_arm_does_not_move_against_the_body() {
        let mut t = track_for(&BODY_PARENTS, &[0, 1, 2, 3, 4, 5, 11]);
        // The spine sways and carries the arm with it: the sleeve's bone and the chest's both
        // keep their place on the arm, and neither is told to follow.
        looks(&mut t, 60, false);
        let (_, _, count, _) = follow_find(&t);
        assert_eq!(count, 0);
        assert!(follow_judge(&t.pairs[7][1]).is_none() && follow_judge(&t.pairs[6][0]).is_none());
        // Too few looks say nothing either, however the arm swings.
        let mut t = track_for(&BODY_PARENTS, &[0, 1, 2, 3, 4, 5, 11]);
        looks(&mut t, FOLLOW_LOOKS as usize - 1, true);
        assert_eq!(follow_find(&t).2, 0);
    }

    /// The model is given the arm of the last pose call: its bones' turns go into the frame
    /// where the frame has a turn for them, the game's values come back before the pose
    /// function reads the frame, and an old arm is not written at all.
    #[test]
    fn the_models_frame_gets_the_arm_and_the_pose_gets_the_games_values_back() {
        // Bones 10, 11, 12 (the left arm): their turns are the frame's values 5, 9 and 13
        // (the second with the flag bit on its place; the third has no value: all ones).
        let mut holder = alloc::vec![0u8; MAP_IN_HOLDER + 16 * FRAME_ENTRY];
        for (bone, place) in [(10usize, 5u16), (11, 9 | 0x8000), (12, 13)] {
            let at = MAP_IN_HOLDER + bone * FRAME_ENTRY + 2;
            holder[at..at + 2].copy_from_slice(&place.to_le_bytes());
        }
        let game = [[0.0f32, 0.0, 0.0, 1.0], [0.6, 0.0, 0.0, 0.8]];
        let mut frame = alloc::vec![7.0f32; 24];
        frame[5..9].copy_from_slice(&game[0]);
        frame[9..13].copy_from_slice(&game[1]);
        for v in &mut frame[13..17] {
            *v = f32::from_bits(u32::MAX);
        }
        let mine = [
            [0.0f32, 0.6, 0.0, 0.8],
            [0.0, 0.0, 0.6, 0.8],
            [0.8, 0.0, 0.6, 0.0],
        ];
        let (f, h) = (frame.as_mut_ptr() as usize, holder.as_ptr() as usize);
        let now = 5_000_000;
        unsafe {
            // An arm of long ago: nothing is written.
            FEED.write(Feed {
                time_us: now - 2 * FEED_FRESH_US,
                on: [1, 0],
                bone: [[10, 11, 12], [0; 3]],
                q: [mine, [[0.0; 4]; 3]],
            });
            model_feed(f, h, now);
            assert_eq!([rd_x(f + 20).q, rd_x(f + 36).q], game);
            assert!(!SAVED.read().is_some_and(|s| s.frame != 0));
            // A fresh one: the two bones with a turn in the frame get it, twice over is once.
            FEED.write(Feed {
                time_us: now - 1000,
                on: [1, 0],
                bone: [[10, 11, 12], [0; 3]],
                q: [mine, [[0.0; 4]; 3]],
            });
            model_feed(f, h, now);
            model_feed(f, h, now);
            assert_eq!([rd_x(f + 20).q, rd_x(f + 36).q], [mine[0], mine[1]]);
            assert_eq!(rd_bits(f + 52), [u32::MAX; 4]);
            assert_eq!(SAVED.read().map(|s| (s.frame, s.n)), Some((f, 2)));
            // The game changes one of them afterwards: that one stays, the other goes back.
            wr_q16(f + 36, [1.0, 0.0, 0.0, 0.0]);
            model_restore(f);
            assert_eq!(
                [rd_x(f + 20).q, rd_x(f + 36).q],
                [game[0], [1.0, 0.0, 0.0, 0.0]]
            );
            assert!(!SAVED.read().is_some_and(|s| s.frame != 0));
            // Posed from another frame: this one is left alone, and nothing is kept.
            model_feed(f, h, now);
            let other = alloc::vec![0.0f32; 24];
            model_restore(other.as_ptr() as usize);
            assert_eq!(rd_x(f + 20).q, mine[0]);
            assert!(!SAVED.read().is_some_and(|s| s.frame != 0));
        }
        assert_eq!(frame[0], 7.0);
        assert_eq!(frame[17], 7.0);
    }

    /// How far up a shot's line points, for the log.
    #[test]
    fn a_line_says_how_far_up_it_points() {
        assert_eq!(line_up([1.0, 2.0, 3.0], [1.0, 2.0, 13.0]), Some(1.0));
        assert_eq!(line_up([1.0, 2.0, 3.0], [11.0, 2.0, 3.0]), Some(0.0));
        assert!((line_up([0.0, 0.0, 0.0], [3.0, 0.0, -4.0]).unwrap() + 0.8).abs() < 1.0e-6);
        assert_eq!(line_up([1.0, 2.0, 3.0], [1.0, 2.0, 3.0]), None);
    }

    #[test]
    fn a_shot_line_goes_from_the_games_hand_to_the_hand_posed_here() {
        // The ped looks to the west (ahead = -x of the world), 6 km from the middle.
        let rows = [
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        let place = Vec3::new(-1773.0, -5838.0, 3.0);
        assert!(axes_ok(&rows, place));
        assert!(!axes_ok(&[rows[0], rows[0], rows[2]], place));
        // The game's hand: 0.3 m ahead of the chest, not turned; the gun's line starts 0.2 m
        // ahead of it and goes on ahead.
        let game = [0.0, 0.0, 0.0, 1.0, 0.2, 0.3, 0.4];
        let start = to_world(&rows, place, Vec3::new(0.2, 0.5, 0.4));
        let end = to_world(&rows, place, Vec3::new(0.2, 250.5, 0.4));
        assert!((start - Vec3::new(-1773.5, -5837.8, 3.4)).length() < 1.0e-3);
        // The same hand: nothing moves.
        assert!((hand_move(&rows, place, &game, &game, start) - start).length() < 1.0e-3);
        // The hand posed here: raised at the side, turned so that what was ahead is up (a
        // quarter turn around the ped's x).
        let h = core::f32::consts::FRAC_1_SQRT_2;
        let mine = [h, 0.0, 0.0, h, 0.45, 0.15, 0.6];
        let (s2, e2) = (
            hand_move(&rows, place, &game, &mine, start),
            hand_move(&rows, place, &game, &mine, end),
        );
        assert!(
            (to_body(&rows, place, s2) - Vec3::new(0.45, 0.15, 0.8)).length() < 1.0e-3,
            "{:?}",
            to_body(&rows, place, s2)
        );
        assert!(((e2 - s2).length() - 250.0).abs() < 0.05);
        let up = line_up([s2.x, s2.y, s2.z], [e2.x, e2.y, e2.z]).unwrap();
        assert!(up > 0.999, "{up}");
        // In the game's hand's axes the line starts 0.2 m ahead.
        assert!(
            (in_hand(&game, to_body(&rows, place, start)) - Vec3::new(0.0, 0.2, 0.0)).length()
                < 1.0e-3
        );
    }

    #[test]
    fn a_guns_record_goes_to_the_games_hand_and_its_turn_with_it() {
        let h = core::f32::consts::FRAC_1_SQRT_2;
        // Any turn: its axes give it back.
        for q in [
            [0.0, 0.0, 0.0, 1.0],
            [h, 0.0, 0.0, h],
            [0.0, 0.0, h, h],
            [0.182_574_2, 0.365_148_4, 0.547_722_6, 0.730_296_7],
            [0.0, 1.0, 0.0, 0.0],
            [0.6, 0.0, 0.8, 0.0],
        ] {
            let axes = [
                rotate(q, Vec3::new(1.0, 0.0, 0.0)),
                rotate(q, Vec3::new(0.0, 1.0, 0.0)),
                rotate(q, Vec3::new(0.0, 0.0, 1.0)),
            ];
            let back = quat_of(&axes);
            for (i, e) in [
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(0.0, 0.0, 1.0),
            ]
            .into_iter()
            .enumerate()
            {
                assert!(
                    (rotate(back, e) - axes[i]).length() < 1.0e-4,
                    "{q:?} axis {i}"
                );
            }
        }
        // The ped looks to the west. The hand posed here is raised and turned so that what was
        // ahead is up; the game's hand is in front, not turned. A gun in the hand posed here
        // points up from 0.2 m above it.
        let rows = [
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        let place = Vec3::new(-1773.0, -5838.0, 3.0);
        let game = [0.0, 0.0, 0.0, 1.0, 0.2, 0.3, 0.4];
        let mine = [h, 0.0, 0.0, h, 0.45, 0.15, 0.6];
        let p = to_world(&rows, place, Vec3::new(0.45, 0.15, 0.8));
        // Its first axis (the barrel) is the world's up.
        let q = quat_of(&[
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
        ]);
        assert!((rotate(q, Vec3::new(1.0, 0.0, 0.0)) - Vec3::new(0.0, 0.0, 1.0)).length() < 1.0e-4);
        let (q2, p2) = record_on_game_hand(&rows, place, &game, &mine, q, p);
        // On the game's hand: 0.2 m ahead of it, pointing where the ped looks (the west).
        assert!(
            (to_body(&rows, place, p2) - Vec3::new(0.2, 0.5, 0.4)).length() < 1.0e-3,
            "{:?}",
            to_body(&rows, place, p2)
        );
        let barrel = rotate(q2, Vec3::new(1.0, 0.0, 0.0));
        assert!(
            (barrel - Vec3::new(-1.0, 0.0, 0.0)).length() < 1.0e-3,
            "{barrel:?}"
        );
        // And back with the move of the shots' line.
        assert!((hand_move(&rows, place, &game, &mine, p2) - p).length() < 1.0e-3);
    }
}
