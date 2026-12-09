//! The title's `RtBvhHeapFree` (`+0xbfafb0`, game build 1.0.2.1) tells
//! hardware RT which structure is gone (`VICTORY_HW_RT_FREE_HOOK=1`).
//!
//! Ported from ReTerryDavis/ReVIctory 09b8829e (PR #291, by Zalthor). The
//! title cuts every acceleration structure from its own heap
//! (`qword_148420808`, inside its write-combined heap 2) and frees them
//! only through this function, after its own two-frame delay; no memory
//! goes back to the system, so nothing else tells the host. The function
//! (81 bytes) is replaced whole: the callback first, then what the title's
//! does (its heap's own free when the heap holds the address, else the
//! heap-2 free), both called at their places in the image.

use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

const FREE_RVA: usize = 0x0bf_afb0;
const HEAP_GLOBAL_RVA: usize = 0x842_0808;
const HEAP_FREE_RVA: usize = 0x009_3420;
const FREE_HEAP2_RVA: usize = 0x247_2ef0;

/// The function's first bytes in 1.0.2.1 (the `mov rcx, [rip+..]` names
/// [`HEAP_GLOBAL_RVA`]).
const PROLOGUE: [u8; 24] = [
    0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x85, 0xc9, 0x74, 0x40, 0x48, 0x89, 0xce, 0x48, 0x8b, 0x0d,
    0x44, 0x58, 0x82, 0x07, 0x48, 0x85, 0xc9, 0x74,
];

static BASE: AtomicUsize = AtomicUsize::new(0);
static CALLBACK: AtomicUsize = AtomicUsize::new(0);

type Freed = extern "system" fn(u64);
type Contains = unsafe extern "win64" fn(*mut u8, *mut u8) -> u8;
type HeapFree = unsafe extern "win64" fn(*mut u8, *mut u8);
type Free = unsafe extern "win64" fn(*mut u8);

/// `RtBvhHeapFree` as the title has it, with the callback first (before
/// the address can be cut again).
unsafe extern "win64" fn rt_bvh_heap_free(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    let base = BASE.load(Ordering::Relaxed);
    let cb = CALLBACK.load(Ordering::Relaxed);
    if cb != 0 {
        // SAFETY: set by `install` from a `'static` `extern "system" fn(u64)`.
        let cb: Freed = unsafe { std::mem::transmute(cb) };
        cb(ptr as u64);
    }
    // SAFETY: the title's own function, as checked against 1.0.2.1.
    unsafe {
        let heap = ((base + HEAP_GLOBAL_RVA) as *const *mut u8).read();
        if !heap.is_null() {
            let vtable = (heap as *const *const usize).read();
            let contains: Contains = std::mem::transmute(vtable.add(0xc0 / 8).read());
            if contains(heap, ptr) != 0 {
                let free: HeapFree = std::mem::transmute(base + HEAP_FREE_RVA);
                free(heap, ptr);
                return;
            }
        }
        let free: Free = std::mem::transmute(base + FREE_HEAP2_RVA);
        free(ptr);
    }
}

static STUB_CB: AtomicUsize = AtomicUsize::new(0);
static STUB_HEAP: AtomicUsize = AtomicUsize::new(0);
static STUB_CONT: AtomicUsize = AtomicUsize::new(0);
static STUB_NULL: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    fn victory_rt_bvh_free_stub();
}

// The title's function from its own first bytes (1.0.2.1):
//   +0x00 push rsi; sub rsp, 0x20; test rcx, rcx; je +0x4a
//   +0x0a mov rsi, rcx; mov rcx, [heap global]   (+0x14 goes on)
// replayed after the callback, with rax, rcx, rdx, r8-r11 and xmm0-5 kept
// across it (callers in the title may count on more than the Win64 rules).
std::arch::global_asm!(
    ".globl victory_rt_bvh_free_stub",
    "victory_rt_bvh_free_stub:",
    "push rax",
    "push rcx",
    "push rdx",
    "push r8",
    "push r9",
    "push r10",
    "push r11",
    "sub rsp, 0x80",
    "movdqu [rsp + 0x20], xmm0",
    "movdqu [rsp + 0x30], xmm1",
    "movdqu [rsp + 0x40], xmm2",
    "movdqu [rsp + 0x50], xmm3",
    "movdqu [rsp + 0x60], xmm4",
    "movdqu [rsp + 0x70], xmm5",
    "test rcx, rcx",
    "jz 2f",
    "mov rax, qword ptr [rip + {cb}]",
    "test rax, rax",
    "jz 2f",
    "call rax",
    "2:",
    "movdqu xmm0, [rsp + 0x20]",
    "movdqu xmm1, [rsp + 0x30]",
    "movdqu xmm2, [rsp + 0x40]",
    "movdqu xmm3, [rsp + 0x50]",
    "movdqu xmm4, [rsp + 0x60]",
    "movdqu xmm5, [rsp + 0x70]",
    "add rsp, 0x80",
    "pop r11",
    "pop r10",
    "pop r9",
    "pop r8",
    "pop rdx",
    "pop rcx",
    "pop rax",
    "push rsi",
    "sub rsp, 0x20",
    "test rcx, rcx",
    "jz 3f",
    "mov rsi, rcx",
    "mov rcx, qword ptr [rip + {heap}]",
    "mov rcx, qword ptr [rcx]",
    "jmp qword ptr [rip + {cont}]",
    "3:",
    "jmp qword ptr [rip + {null}]",
    cb = sym STUB_CB,
    heap = sym STUB_HEAP,
    cont = sym STUB_CONT,
    null = sym STUB_NULL,
);

/// Replaces `RtBvhHeapFree` with [`rt_bvh_heap_free`], calling
/// `on_freed(address)` at each free. Left alone (a warning) when the
/// image is not 1.0.2.1 there.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and nothing of it
/// runs yet; `on_freed` is a `'static` `extern "system" fn(u64)`.
pub unsafe fn install(base: usize, size: usize, on_freed: usize) -> bool {
    if on_freed == 0 || FREE_RVA + PROLOGUE.len() > size || HEAP_GLOBAL_RVA + 8 > size {
        return false;
    }
    let at = base + FREE_RVA;
    // SAFETY: inside the mapped image (checked above).
    let head = unsafe { std::slice::from_raw_parts(at as *const u8, PROLOGUE.len()) };
    if head != PROLOGUE {
        tracing::warn!("hwrt: RtBvhHeapFree is not where 1.0.2.1 has it; free hook off (VICTORY_HW_RT_FREE_HOOK)");
        return false;
    }
    BASE.store(base, Ordering::Relaxed);
    CALLBACK.store(on_freed, Ordering::Relaxed);
    let stub = std::env::var_os("VICTORY_HW_RT_FREE_STUB").is_some_and(|v| v == "1");
    let target = if stub {
        // (`VICTORY_HW_RT_FREE_STUB=1`: the title's own function runs, after
        // a stub that keeps every register the callback could change.)
        STUB_CB.store(on_freed, Ordering::Relaxed);
        STUB_HEAP.store(base + HEAP_GLOBAL_RVA, Ordering::Relaxed);
        STUB_CONT.store(at + 20, Ordering::Relaxed);
        STUB_NULL.store(at + 0x4a, Ordering::Relaxed);
        tracing::info!("hwrt: RtBvhHeapFree keeps the title's own code, behind a register-keeping stub (VICTORY_HW_RT_FREE_STUB)");
        victory_rt_bvh_free_stub as unsafe extern "C" fn() as usize as u64
    } else {
        rt_bvh_heap_free as unsafe extern "win64" fn(*mut u8) as usize as u64
    };
    let mut patch = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    patch[6..].copy_from_slice(&target.to_le_bytes());
    let mut old = 0;
    // SAFETY: the function's head (checked above), writable for the write
    // and put back; nothing of the image runs yet.
    unsafe {
        if VirtualProtect(at as *const _, patch.len(), PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            tracing::warn!("hwrt: RtBvhHeapFree would not become writable; free hook off");
            return false;
        }
        std::ptr::copy_nonoverlapping(patch.as_ptr(), at as *mut u8, patch.len());
        VirtualProtect(at as *const _, patch.len(), old, &mut old);
        FlushInstructionCache(GetCurrentProcess(), at as *const _, patch.len());
    }
    tracing::info!("hwrt: RtBvhHeapFree hooked, the host drops each structure the title frees (VICTORY_HW_RT_FREE_HOOK)");
    true
}
