//! An experiment (Ctrl+Num/): who writes and who reads one of the player's bones? While on, every
//! other thread of the process has a hardware data breakpoint (debug registers 0 and 1) on the
//! right upper arm's rotation in the skeleton's bone buffer, and a vectored exception handler
//! counts the instructions that wrote it (Dr0, writes) and that read or wrote it (Dr1). The
//! instructions are logged as game RVAs, to find the code that animates the bones (the arm must
//! be written after it, the hook calls come before it: see [`crate::head::ArmTest`]).
//!
//! Each thread stops trapping after [`MAX_HITS`] hits, so a thread that reads the bone all the
//! time cannot slow the game down for long. Threads started after the watch was set are not
//! watched; the thread that sets it (VIper's home thread) neither.
//!
//! Turning the watch off must leave no thread with a breakpoint and nobody to answer it: 0.9.6
//! closed the game that way (an unhandled single-step exception). Two ways a thread kept one:
//! the thread that turns the watch off was skipped, and under larp it is often another thread
//! than the one that turned it on; and a thread stopped inside the handler gets its debug
//! registers back from the handler's copy when it goes on. So now: turning off clears every
//! thread, the calling one too, twice a moment apart; the handler stays in until the mod is
//! unloaded ([`unload`]); and while no watch is on, the handler takes the breakpoints off any
//! thread that still traps.

use alloc::format;
use alloc::string::String;
use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const SLOTS: usize = 24;
const MAX_HITS: u32 = 4000;
const EXCEPTION_SINGLE_STEP: u32 = 0x8000_0004;
const CONTINUE_EXECUTION: i32 = -1;
const CONTINUE_SEARCH: i32 = 0;
const CONTEXT_DEBUG_REGISTERS: u32 = 0x0010_0010;
const TH32CS_SNAPTHREAD: u32 = 4;
const THREAD_ACCESS: u32 = 0x0002 | 0x0008 | 0x0010; // suspend/resume, get, set context
                                                     // CONTEXT (x64) offsets.
const CTX_FLAGS: usize = 0x30;
const CTX_DR0: usize = 0x48;
const CTX_DR1: usize = 0x50;
const CTX_DR6: usize = 0x68;
const CTX_DR7: usize = 0x70;
const CTX_RIP: usize = 0xF8;

/// Instruction addresses (with the kind in the low bit of the key's slot) and their counts.
static KEYS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static COUNTS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static KINDS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];
static HITS: AtomicU32 = AtomicU32::new(0);
static LOST: AtomicU32 = AtomicU32::new(0);
static HANDLER: AtomicUsize = AtomicUsize::new(0);
/// A watch is on (1) or not (0): with none on, a thread that traps is disarmed by the handler.
static ARMED: AtomicU32 = AtomicU32::new(0);
/// Threads the handler disarmed after the watch went off (for the log).
static HEALED: AtomicU32 = AtomicU32::new(0);

#[repr(C, align(16))]
struct Context([u8; 1232]);

#[repr(C)]
struct ThreadEntry {
    size: u32,
    usage: u32,
    thread: u32,
    process: u32,
    base_pri: i32,
    delta_pri: i32,
    flags: u32,
}

#[repr(C)]
struct ExceptionPointers {
    record: *const u32,
    context: *mut u8,
}

fn proc(name: &str) -> Option<*const c_void> {
    // SAFETY: resolving an export by name.
    unsafe {
        viper::host::resolve_proc("kernel32.dll", name)
            .or_else(|| viper::host::resolve_proc("kernelbase.dll", name))
    }
}

fn note(rip: usize, kind: u32) {
    HITS.fetch_add(1, Ordering::Relaxed);
    let key = rip.wrapping_mul(2) | kind as usize;
    for i in 0..SLOTS {
        let k = KEYS[i].load(Ordering::Relaxed);
        let mine = k == key
            || (k == 0
                && match KEYS[i].compare_exchange(0, key, Ordering::AcqRel, Ordering::Relaxed) {
                    Ok(_) => {
                        KINDS[i].store(kind, Ordering::Relaxed);
                        true
                    }
                    Err(actual) => actual == key,
                });
        if mine {
            COUNTS[i].fetch_add(1, Ordering::Relaxed);
            return;
        }
    }
    LOST.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "system" fn handler(info: *mut ExceptionPointers) -> i32 {
    let rec = (*info).record;
    if rec.is_null() || *rec != EXCEPTION_SINGLE_STEP {
        return CONTINUE_SEARCH;
    }
    let ctx = (*info).context;
    let dr6 = (ctx.add(CTX_DR6) as *mut u64).read_unaligned();
    if dr6 & 3 == 0 {
        return CONTINUE_SEARCH;
    }
    (ctx.add(CTX_DR6) as *mut u64).write_unaligned(dr6 & !0xF);
    if ARMED.load(Ordering::Acquire) == 0 {
        // No watch is on: this thread kept its breakpoints. Off with them, and on it goes.
        let dr7 = (ctx.add(CTX_DR7) as *mut u64).read_unaligned();
        (ctx.add(CTX_DR7) as *mut u64).write_unaligned(dr7 & !0xF);
        HEALED.fetch_add(1, Ordering::Relaxed);
        return CONTINUE_EXECUTION;
    }
    // (The trap comes after the instruction: this is the address of the one that follows it.)
    let rip = (ctx.add(CTX_RIP) as *const u64).read_unaligned() as usize;
    // Dr0 is write-only, Dr1 read-or-write: a write hits both.
    note(rip, if dr6 & 1 != 0 { 1 } else { 0 });
    if HITS.load(Ordering::Relaxed) > MAX_HITS * 8 {
        // Enough: this thread stops trapping.
        let dr7 = (ctx.add(CTX_DR7) as *mut u64).read_unaligned();
        (ctx.add(CTX_DR7) as *mut u64).write_unaligned(dr7 & !0xF);
    }
    CONTINUE_EXECUTION
}

/// Sets the breakpoints on every other thread (`Some(addr)`), or clears them on every thread,
/// this one too (`None`). Returns how many threads were changed.
///
/// # Safety
/// Suspends and changes the threads of this process for a moment.
pub unsafe fn set(addr: Option<usize>) -> Result<u32, String> {
    if addr.is_none() {
        // From here on the handler disarms whatever still traps.
        ARMED.store(0, Ordering::Release);
        if HANDLER.load(Ordering::Acquire) == 0 {
            return Ok(0);
        }
        let first = pass(None)?;
        // A thread that was inside the handler has its breakpoints back by now: once more.
        if let Some(sleep) = proc("Sleep") {
            let sleep: unsafe extern "system" fn(u32) = core::mem::transmute(sleep);
            sleep(3);
        }
        return pass(None).map(|second| first.max(second));
    }
    for i in 0..SLOTS {
        KEYS[i].store(0, Ordering::Relaxed);
        COUNTS[i].store(0, Ordering::Relaxed);
    }
    HITS.store(0, Ordering::Relaxed);
    LOST.store(0, Ordering::Relaxed);
    if HANDLER.load(Ordering::Acquire) == 0 {
        type AddVeh = unsafe extern "system" fn(
            u32,
            unsafe extern "system" fn(*mut ExceptionPointers) -> i32,
        ) -> *mut c_void;
        let add: AddVeh = core::mem::transmute(
            proc("AddVectoredExceptionHandler").ok_or("AddVectoredExceptionHandler not found")?,
        );
        let h = add(1, handler);
        if h.is_null() {
            return Err("AddVectoredExceptionHandler failed".into());
        }
        HANDLER.store(h as usize, Ordering::Release);
    }
    ARMED.store(1, Ordering::Release);
    pass(addr)
}

/// On unload: the watch off on every thread, then the handler out (its code goes away with this
/// copy of the mod). Returns a note for the log when there was something to undo.
///
/// # Safety
/// As [`set`].
pub unsafe fn unload() -> Option<String> {
    if HANDLER.load(Ordering::Acquire) == 0 {
        return None;
    }
    let r = set(None);
    let h = HANDLER.swap(0, Ordering::AcqRel);
    if h != 0 {
        if let Some(remove) = proc("RemoveVectoredExceptionHandler") {
            let remove: unsafe extern "system" fn(*mut c_void) -> u32 =
                core::mem::transmute(remove);
            remove(h as *mut c_void);
        }
    }
    Some(format!(
        "watch cleared on unload ({r:?} threads; {} disarmed by the handler)",
        HEALED.load(Ordering::Relaxed)
    ))
}

/// One walk over the process's threads: the breakpoints on (`Some`, every thread but this one)
/// or off (`None`, every thread; this one without suspending it).
unsafe fn pass(addr: Option<usize>) -> Result<u32, String> {
    type Snapshot = unsafe extern "system" fn(u32, u32) -> *mut c_void;
    type ThreadWalk = unsafe extern "system" fn(*mut c_void, *mut ThreadEntry) -> i32;
    type OpenThread = unsafe extern "system" fn(u32, i32, u32) -> *mut c_void;
    type Handle1 = unsafe extern "system" fn(*mut c_void) -> u32;
    type Ctx = unsafe extern "system" fn(*mut c_void, *mut Context) -> i32;
    type Close = unsafe extern "system" fn(*mut c_void) -> i32;
    type Id = unsafe extern "system" fn() -> u32;
    let need = |n: &str| proc(n).ok_or_else(|| format!("{n} not found"));
    let snapshot: Snapshot = core::mem::transmute(need("CreateToolhelp32Snapshot")?);
    let first: ThreadWalk = core::mem::transmute(need("Thread32First")?);
    let next: ThreadWalk = core::mem::transmute(need("Thread32Next")?);
    let open: OpenThread = core::mem::transmute(need("OpenThread")?);
    let suspend: Handle1 = core::mem::transmute(need("SuspendThread")?);
    let resume: Handle1 = core::mem::transmute(need("ResumeThread")?);
    let get: Ctx = core::mem::transmute(need("GetThreadContext")?);
    let put: Ctx = core::mem::transmute(need("SetThreadContext")?);
    let close: Close = core::mem::transmute(need("CloseHandle")?);
    let pid: Id = core::mem::transmute(need("GetCurrentProcessId")?);
    let tid: Id = core::mem::transmute(need("GetCurrentThreadId")?);

    let (me, process) = (tid(), pid());
    let snap = snapshot(TH32CS_SNAPTHREAD, 0);
    if snap.is_null() || snap as isize == -1 {
        return Err("no thread snapshot".into());
    }
    let mut e = ThreadEntry {
        size: core::mem::size_of::<ThreadEntry>() as u32,
        usage: 0,
        thread: 0,
        process: 0,
        base_pri: 0,
        delta_pri: 0,
        flags: 0,
    };
    let mut changed = 0u32;
    let mut ok = first(snap, &mut e);
    while ok != 0 {
        // This thread: never armed here, and cleared as it runs (it cannot wait for itself).
        let own = e.thread == me;
        if e.process == process && !(own && addr.is_some()) {
            let h = open(THREAD_ACCESS, 0, e.thread);
            if !h.is_null() {
                if own || suspend(h) != u32::MAX {
                    let mut c = Context([0; 1232]);
                    (c.0.as_mut_ptr().add(CTX_FLAGS) as *mut u32)
                        .write_unaligned(CONTEXT_DEBUG_REGISTERS);
                    if get(h, &mut c) != 0 {
                        let p = c.0.as_mut_ptr();
                        let mut dr7 = (p.add(CTX_DR7) as *const u64).read_unaligned();
                        // Slots 0 and 1: enable bits 0-3, conditions and lengths bits 16-23.
                        dr7 &= !(0xF | (0xFF << 16));
                        if let Some(a) = addr {
                            (p.add(CTX_DR0) as *mut u64).write_unaligned(a as u64);
                            (p.add(CTX_DR1) as *mut u64).write_unaligned(a as u64);
                            // Dr0: write, 4 bytes; Dr1: read or write, 4 bytes.
                            dr7 |= 1
                                | (1 << 2)
                                | (0b01 << 16)
                                | (0b11 << 18)
                                | (0b11 << 20)
                                | (0b11 << 22);
                        } else {
                            (p.add(CTX_DR0) as *mut u64).write_unaligned(0);
                            (p.add(CTX_DR1) as *mut u64).write_unaligned(0);
                        }
                        (p.add(CTX_DR7) as *mut u64).write_unaligned(dr7);
                        if put(h, &mut c) != 0 {
                            changed += 1;
                        }
                    }
                    if !own {
                        resume(h);
                    }
                }
                close(h);
            }
        }
        ok = next(snap, &mut e);
    }
    close(snap);
    Ok(changed)
}

/// What was caught, as game RVAs (or absolute addresses outside the game), most hits first.
pub fn report(game_base: usize) -> String {
    let mut rows: alloc::vec::Vec<(u32, usize, u32)> = (0..SLOTS)
        .filter_map(|i| {
            let k = KEYS[i].load(Ordering::Relaxed);
            (k != 0).then(|| {
                (
                    COUNTS[i].load(Ordering::Relaxed),
                    k / 2,
                    KINDS[i].load(Ordering::Relaxed),
                )
            })
        })
        .collect();
    rows.sort_by_key(|r| core::cmp::Reverse(r.0));
    let mut s = format!(
        "hits {} (not kept {}; threads disarmed late {})",
        HITS.load(Ordering::Relaxed),
        LOST.load(Ordering::Relaxed),
        HEALED.load(Ordering::Relaxed)
    );
    for (n, rip, kind) in rows {
        let at = if rip >= game_base && rip < game_base + 0x1000_0000 {
            format!("game+{:#x}", rip - game_base)
        } else {
            format!("{rip:#x}")
        };
        s.push_str(&format!(
            " | {} {} x{}",
            if kind == 1 { "write" } else { "read" },
            at,
            n
        ));
    }
    s
}
