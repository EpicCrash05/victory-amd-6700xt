//! Stand-ins for the pieces of VIctory's books that `crate::hwrt` (ported
//! from Darner) names and this tree does not keep: the card ledger, the page
//! map and the DXR answer notes. All do nothing here.

#![allow(dead_code)]

pub(crate) mod cardledger {
    use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Heap, ID3D12Resource};

    #[derive(Clone, Copy)]
    pub(crate) enum Kind {
        RtLeaseSpare,
        OtherLocal,
        AccelStructure,
        Shared,
        RtScratch,
    }
    pub(crate) fn retag(_: &ID3D12Resource, _: Kind) {}
    pub(crate) fn made(_: &ID3D12Device, _: &ID3D12Resource, _: Kind) {}
    pub(crate) fn heap(_: &ID3D12Heap, _: Kind) {}
}

pub(crate) mod pagemap {
    pub(crate) const ACCEL: u8 = 0;
    pub(crate) fn on() -> bool {
        false
    }
    pub(crate) fn declare(_: u64, _: u64, _: u8) {}
    pub(crate) fn undeclare(_: u64, _: u64) {}
}

pub(crate) mod dxr {
    pub(crate) fn note_answer(_: &'static str, _: &'static str, _: Option<u64>, _: [u64; 3]) {}
    pub(crate) fn shape_key(_: u64) -> Option<u64> {
        None
    }
}

/// Title memory the runtime keeps in its books alone does not exist here:
/// every view is a host mapping already.
pub(crate) fn materialize(_: usize, _: usize) -> bool {
    false
}

/// The device-removal breadcrumbs' faulting address (Darner's
/// `host::dred_kept`): not kept here.
pub(crate) fn dred_kept() -> (bool, bool) {
    (false, false)
}

/// Host views of TLASes in the title's descriptor heaps: the lifted shaders
/// here take each TLAS as a root view (`draw.rs`, `SLOT_TLAS_BASE`), read
/// from the console address in the title's table at each dispatch, so no
/// heap view needs pointing at a rebuilt structure.
pub(crate) fn refresh_tlas_views(
    _: u64,
    _: u64,
    _: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
) {
}
