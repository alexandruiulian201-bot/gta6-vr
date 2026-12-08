//! The present side: at every `Present` of the game's swap chain, a copy of the finished picture
//! for the headset thread, made on the swap chain's own queue (so it runs after everything Darner
//! put there for this frame), and a note of what the mod drew it with.
//!
//! This runs on Darner's presenting thread. It never waits: when the headset thread holds the
//! shared state, or no texture or command allocator is free yet, this frame is not copied.

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use windows::core::Interface;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGISwapChain1, IDXGISwapChain3};

use crate::depth::{self, Depth};
use crate::dump;
use crate::log;
use crate::shm;

/// Textures the copies rotate through: the newest one (kept for the headset thread), one the
/// headset thread may be reading on the card, one to write next.
pub(crate) const SLOTS: usize = 3;
const ALLOCATORS: usize = 4;
/// How many presents back the mod's state is remembered (more than the largest delay).
const HISTORY: usize = 64;
/// The mod counts as turning the camera while its call counter moved this recently.
const GAME_STALE_MS: u128 = 500;

/// One copied picture.
#[derive(Clone)]
pub(crate) struct Frame {
    pub tex: ID3D12Resource,
    pub slot: usize,
    /// The copy is done on the card once the present-side fence reaches this.
    pub fence_value: u64,
    /// Counts presents (so the headset thread can tell a new picture).
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    pub format: DXGI_FORMAT,
    /// The mod was turning the game camera with the headset when this picture was drawn.
    pub head_driven: bool,
    /// The VRP1 sequence number of the head pose it was drawn with (0: unknown).
    pub pose_seq: u32,
    /// The game camera's field of view then, as the mod set it (degrees; 0: unknown).
    pub fov_deg: f32,
    /// The depth the title drew this picture with, when it was copied (`depth.rs`).
    pub depth: Option<Depth>,
}

/// What the present side and the headset thread share.
pub(crate) struct Shared {
    pub device: Option<ID3D12Device>,
    /// Changes when the game's device does (the headset session must be made again).
    pub epoch: u64,
    /// Signalled on the swap chain's queue after each copy.
    pub copy_fence: Option<ID3D12Fence>,
    /// Signalled by the headset thread on its queue after each read of a slot (none: no reads).
    pub read_fence: Option<ID3D12Fence>,
    pub latest: Option<Frame>,
    /// Per slot: the headset thread's reads of it are done once `read_fence` reaches this.
    pub busy_until: [u64; SLOTS],
    pub next_read: u64,
}

pub(crate) static SHARED: Mutex<Shared> = Mutex::new(Shared {
    device: None,
    epoch: 0,
    copy_fence: None,
    read_fence: None,
    latest: None,
    busy_until: [0; SLOTS],
    next_read: 0,
});

/// The headset session is showing pictures: copies are wanted.
pub(crate) static WANT_FRAMES: AtomicBool = AtomicBool::new(false);
/// Counters for the log.
pub(crate) static PRESENTS: AtomicU64 = AtomicU64::new(0);
pub(crate) static COPIES: AtomicU64 = AtomicU64::new(0);
pub(crate) static SKIPPED: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Default)]
struct Sample {
    driven: bool,
    seq: u32,
    fov_deg: f32,
}

struct Gpu {
    device: ID3D12Device,
    fence: ID3D12Fence,
    next_fence: u64,
    allocators: Vec<ID3D12CommandAllocator>,
    allocator_fence: [u64; ALLOCATORS],
    next_allocator: usize,
    list: ID3D12GraphicsCommandList,
    ring: Vec<ID3D12Resource>,
    ring_desc: (u64, u32, DXGI_FORMAT),
    next_slot: usize,
    /// Textures of an earlier size: released once the card is done with the copies into them.
    graveyard: Vec<(u64, Vec<ID3D12Resource>)>,
}

struct Capture {
    /// The swap chain, by address (it is only compared, and borrowed inside its own `Present`).
    chain: usize,
    queue: ID3D12CommandQueue,
    gpu: Option<Gpu>,
    failed: bool,
    presents: u64,
    history: [Sample; HISTORY],
    last_calls: u32,
    last_calls_change: Option<Instant>,
    logged_first: bool,
    /// The depth copy the last presents went with, and for how many presents it has not changed.
    depth_serial: u64,
    depth_age: u32,
}

static CAPTURE: Mutex<Option<Capture>> = Mutex::new(None);

/// Darner made a swap chain on `queue`: from now on its presents are the game's pictures.
pub(crate) fn swap_chain_made(chain: IDXGISwapChain1, queue: ID3D12CommandQueue) {
    // SAFETY: plain calls on live objects.
    let size = unsafe {
        chain
            .GetDesc1()
            .ok()
            .map(|desc| (desc.Width, desc.Height, desc.Format.0, desc.BufferCount))
    };
    log!(
        "swap chain made: {size:?} (width, height, format, buffers) at {:#x}",
        chain.as_raw() as usize
    );
    shm::create();

    // The headset thread works on the game's device: it learns of it (or of a new one) here.
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: a plain call on a live queue.
    let device = unsafe { queue.GetDevice(&mut device).ok().and(device) };
    let Some(device) = device else {
        log!("the swap chain's queue gave no device: nothing will be shown in the headset");
        return;
    };
    {
        let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        if !shared
            .device
            .as_ref()
            .is_some_and(|d| d.as_raw() == device.as_raw())
        {
            shared.device = Some(device);
            shared.epoch += 1;
        }
        // Pictures of the old swap chain are no longer offered.
        shared.latest = None;
        shared.copy_fence = None;
    }

    let mut cap = CAPTURE.lock().unwrap_or_else(|e| e.into_inner());
    // The old swap chain's textures are dropped below: first the card finishes the last copy
    // into them (a moment; a swap chain is only made again at a resize or a restart).
    if let Some(gpu) = cap.as_ref().and_then(|c| c.gpu.as_ref()) {
        let until = Instant::now() + std::time::Duration::from_millis(250);
        // SAFETY: a plain call on a live fence.
        while unsafe { gpu.fence.GetCompletedValue() } < gpu.next_fence && Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    *cap = Some(Capture {
        chain: chain.as_raw() as usize,
        queue,
        gpu: None,
        failed: false,
        presents: 0,
        history: [Sample::default(); HISTORY],
        last_calls: 0,
        last_calls_change: None,
        logged_first: false,
        depth_serial: 0,
        depth_age: 0,
    });
    drop(cap);
    crate::xr::start();
}

pub(crate) fn transition(
    resource: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                // SAFETY: a copy of the pointer without a reference of its own; the field is
                // never dropped (ManuallyDrop), and the barrier does not outlive `resource`.
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

impl Gpu {
    unsafe fn new(queue: &ID3D12CommandQueue) -> windows::core::Result<Gpu> {
        let mut device: Option<ID3D12Device> = None;
        queue.GetDevice(&mut device)?;
        let device = device.ok_or_else(windows::core::Error::empty)?;
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
        let mut allocators = Vec::new();
        for _ in 0..ALLOCATORS {
            allocators.push(device.CreateCommandAllocator::<ID3D12CommandAllocator>(
                D3D12_COMMAND_LIST_TYPE_DIRECT,
            )?);
        }
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocators[0], None)?;
        list.Close()?;
        Ok(Gpu {
            device,
            fence,
            next_fence: 0,
            allocators,
            allocator_fence: [0; ALLOCATORS],
            next_allocator: 0,
            list,
            ring: Vec::new(),
            ring_desc: (0, 0, DXGI_FORMAT(0)),
            next_slot: 0,
            graveyard: Vec::new(),
        })
    }

    /// Textures like the back buffer, made again when its size or format changes.
    unsafe fn ensure_ring(&mut self, back: &D3D12_RESOURCE_DESC) -> windows::core::Result<()> {
        let want = (back.Width, back.Height, back.Format);
        if self.ring.len() == SLOTS && self.ring_desc == want {
            return Ok(());
        }
        if !self.ring.is_empty() {
            self.graveyard
                .push((self.next_fence, std::mem::take(&mut self.ring)));
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: back.Width,
            Height: back.Height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: back.Format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };
        let mut ring = Vec::new();
        for _ in 0..SLOTS {
            let mut tex: Option<ID3D12Resource> = None;
            self.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                None,
                &mut tex,
            )?;
            ring.push(tex.ok_or_else(windows::core::Error::empty)?);
        }
        self.ring = ring;
        self.ring_desc = want;
        self.next_slot = 0;
        log!(
            "copies: {} textures of {}x{} format {}",
            SLOTS,
            back.Width,
            back.Height,
            back.Format.0
        );
        Ok(())
    }
}

/// Called before every `Present` of any swap chain (`chain`: the one presenting).
pub(crate) unsafe fn on_present(chain: *mut std::ffi::c_void) {
    let Ok(mut guard) = CAPTURE.try_lock() else {
        return;
    };
    let Some(cap) = guard.as_mut() else { return };
    if cap.chain != chain as usize {
        return;
    }
    cap.presents += 1;
    PRESENTS.fetch_add(1, Ordering::Relaxed);

    // What the mod says about the frame it is on now; the picture presented now was drawn
    // `delay_frames` presents ago.
    let now = Instant::now();
    let state = shm::game_state().unwrap_or_default();
    if state.calls != cap.last_calls || cap.last_calls_change.is_none() {
        if state.calls != cap.last_calls {
            cap.last_calls_change = Some(now);
        }
        cap.last_calls = state.calls;
    }
    let fresh = cap
        .last_calls_change
        .is_some_and(|t| now.duration_since(t).as_millis() < GAME_STALE_MS);
    let sample = Sample {
        driven: fresh && state.flags & shm::GAME_HEAD_DRIVEN != 0,
        seq: state.applied_seq,
        fov_deg: state.fov_deg,
    };
    cap.history[(cap.presents % HISTORY as u64) as usize] = sample;
    let delay = u64::from(crate::config::delay_frames()).min(HISTORY as u64 - 1);
    let then = if cap.presents > delay {
        cap.history[((cap.presents - delay) % HISTORY as u64) as usize]
    } else {
        sample
    };

    dump::poll(cap.presents);
    if !(WANT_FRAMES.load(Ordering::Relaxed) || dump::armed()) || cap.failed {
        return;
    }
    // The depth of this picture: the newest copy whose list the card was given before now. One
    // that has not changed for a few presents is of an older picture (no upscaling now).
    let depth = if depth::wanted() {
        depth::submitted()
    } else {
        None
    };
    let depth = match depth {
        Some(d) => {
            if d.serial != cap.depth_serial {
                cap.depth_serial = d.serial;
                cap.depth_age = 0;
            } else {
                cap.depth_age = cap.depth_age.saturating_add(1);
            }
            (cap.depth_age <= 2 && d.made.elapsed() < depth::FRESH).then_some(d)
        }
        None => None,
    };
    if let Err(e) = copy_frame(cap, chain, then, depth) {
        cap.failed = true;
        log!("copies: stopped for this swap chain after an error: {e}");
    }
}

unsafe fn copy_frame(
    cap: &mut Capture,
    chain: *mut std::ffi::c_void,
    then: Sample,
    depth: Option<Depth>,
) -> windows::core::Result<()> {
    if cap.gpu.is_none() {
        let gpu = Gpu::new(&cap.queue)?;
        // The headset thread waits for this fence before it reads a picture.
        let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        shared.copy_fence = Some(gpu.fence.clone());
        shared.latest = None;
        shared.busy_until = [0; SLOTS];
        drop(shared);
        cap.gpu = Some(gpu);
    }
    let Some(gpu) = cap.gpu.as_mut() else {
        return Ok(());
    };

    let Some(unknown) = windows::core::IUnknown::from_raw_borrowed(&chain) else {
        return Ok(());
    };
    let chain3: IDXGISwapChain3 = unknown.cast()?;
    let back: ID3D12Resource = chain3.GetBuffer(chain3.GetCurrentBackBufferIndex())?;
    let desc = back.GetDesc();
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || desc.SampleDesc.Count != 1 {
        return Ok(());
    }
    gpu.ensure_ring(&desc)?;

    let done = gpu.fence.GetCompletedValue();
    gpu.graveyard.retain(|(value, _)| *value > done);

    // An allocator whose earlier list the card has finished.
    let a = gpu.next_allocator;
    if gpu.allocator_fence[a] > done {
        SKIPPED.fetch_add(1, Ordering::Relaxed);
        return Ok(());
    }
    // A texture that is neither the newest picture nor still read by the headset thread.
    let slot = {
        let Ok(shared) = SHARED.try_lock() else {
            SKIPPED.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        };
        let read_done = match &shared.read_fence {
            Some(f) => f.GetCompletedValue(),
            None => u64::MAX,
        };
        let newest = shared.latest.as_ref().map(|f| f.slot);
        let mut pick = None;
        for i in 0..SLOTS {
            let s = (gpu.next_slot + i) % SLOTS;
            if Some(s) != newest && shared.busy_until[s] <= read_done {
                pick = Some(s);
                break;
            }
        }
        pick
    };
    let Some(slot) = slot else {
        SKIPPED.fetch_add(1, Ordering::Relaxed);
        return Ok(());
    };
    gpu.next_slot = (slot + 1) % SLOTS;

    let allocator = &gpu.allocators[a];
    allocator.Reset()?;
    gpu.list.Reset(allocator, None)?;
    let tex = &gpu.ring[slot];
    gpu.list.ResourceBarrier(&[
        transition(
            &back,
            D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        ),
        transition(
            tex,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        ),
    ]);
    gpu.list.CopyResource(tex, &back);
    // A dump asked for (`dump.rs`): this picture and its depth are also read back, to files.
    let dumping = if dump::armed() {
        dump::record(
            &gpu.device,
            &gpu.list,
            &back,
            &desc,
            depth.as_ref(),
            then.fov_deg,
        )
    } else {
        None
    };
    gpu.list.ResourceBarrier(&[
        transition(
            &back,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_PRESENT,
        ),
        transition(
            tex,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        ),
    ]);
    gpu.list.Close()?;
    let list: ID3D12CommandList = gpu.list.cast()?;
    cap.queue.ExecuteCommandLists(&[Some(list)]);
    gpu.next_fence += 1;
    cap.queue.Signal(&gpu.fence, gpu.next_fence)?;
    gpu.allocator_fence[a] = gpu.next_fence;
    gpu.next_allocator = (a + 1) % ALLOCATORS;
    if let Some(d) = dumping {
        dump::finish(d, gpu.fence.clone(), gpu.next_fence);
    }

    let frame = Frame {
        tex: tex.clone(),
        slot,
        fence_value: gpu.next_fence,
        serial: cap.presents,
        width: desc.Width as u32,
        height: desc.Height,
        format: desc.Format,
        head_driven: then.driven,
        pose_seq: then.seq,
        fov_deg: then.fov_deg,
        depth,
    };
    // Published even if the headset thread holds the lock for a moment: the copy is already on
    // the queue, and that thread holds the lock for a few assignments only.
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.latest = Some(frame);
    drop(shared);
    COPIES.fetch_add(1, Ordering::Relaxed);
    if !cap.logged_first {
        cap.logged_first = true;
        log!(
            "copies: the first picture went to the headset thread ({}x{}, format {})",
            desc.Width,
            desc.Height,
            desc.Format.0
        );
    }
    Ok(())
}
