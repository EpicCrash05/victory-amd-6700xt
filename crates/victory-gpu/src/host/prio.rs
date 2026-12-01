//! How Windows shares the card between us and the other programs drawing on it (OBS's capture and
//! encoder, the frame generator's own queue, the desktop). From 101Leafy/victory-leafy 25ac4c695
//! (GPL-3.0, as this): over 61 runs there the same passes took from 24 to 52 ms a frame, the slow
//! runs being those with other programs busy on the card, which is what sharing it in time slices
//! looks like.
//!
//! On by default: the drawing queue is made at high priority (`VICTORY_QUEUE_HIGH=0`: normal), and
//! the whole process asks the card's scheduler for the high class, which needs no admin rights
//! (`VICTORY_GPU_PRIO=above`: above normal; `=normal` or `=0`: left alone; realtime would need admin).
//!
//! On the 6700 XT, Series S with ray tracing, FSR 4 quality and frame generation, recorded with OBS
//! (its capture and encoder on the same card), A-B-B-A from one save: 12.8 and 13.2 rendered fps
//! without, 14.6 and 15.7 with; frames over 100 ms 256 and 123 against 70 and 38 (runs gp0-gp3,
//! 2026-11-30). OBS also kept more of the frames.

use windows::Win32::Graphics::Direct3D12::{D3D12_COMMAND_QUEUE_PRIORITY_HIGH, D3D12_COMMAND_QUEUE_PRIORITY_NORMAL};

/// The drawing queue's priority.
pub(crate) fn drawing_queue() -> i32 {
    let high = std::env::var("VICTORY_QUEUE_HIGH").as_deref() != Ok("0");
    tracing::info!(high, "the drawing queue's priority (VICTORY_QUEUE_HIGH)");
    if high { D3D12_COMMAND_QUEUE_PRIORITY_HIGH.0 } else { D3D12_COMMAND_QUEUE_PRIORITY_NORMAL.0 }
}

/// Sets the process's class in the card's scheduler once, from `VICTORY_GPU_PRIO`.
pub(crate) fn process_class() {
    // D3DKMT_SCHEDULINGPRIORITYCLASS: 2 normal, 3 above normal, 4 high (5, realtime, needs admin).
    let class = match std::env::var("VICTORY_GPU_PRIO").as_deref() {
        Ok("0") | Ok("normal") => return,
        Ok("above") => 3,
        _ => 4,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    type SetClass = unsafe extern "system" fn(*mut core::ffi::c_void, i32) -> i32;
    // SAFETY: gdi32 is loaded in every process that draws; the entry point has this signature and
    // takes the current process's pseudo handle.
    let status = unsafe {
        let gdi = LoadLibraryA(c"gdi32.dll".as_ptr().cast());
        match GetProcAddress(gdi, c"D3DKMTSetProcessSchedulingPriorityClass".as_ptr().cast()) {
            Some(f) => std::mem::transmute::<unsafe extern "system" fn() -> isize, SetClass>(f)(GetCurrentProcess(), class),
            None => -1,
        }
    };
    tracing::info!(class, status = format_args!("{status:#x}"), "the process's class in the card's scheduler (VICTORY_GPU_PRIO)");
}
