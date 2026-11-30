//! AMD FSR frame generation (`VICTORY_FSR_FRAMEGEN=1`; off by default): a generated picture between every two the
//! title renders, by AMD's FidelityFX SDK (`amd_fidelityfx_framegeneration_dx12.dll` in `VICTORY_FIDELITYFX_DIR`,
//! the folder the PC upscaler comes from, `-Fsr4K`). The title never asks for it (its console build has only the
//! upscaler), so it is put in as AMD's integration guide does: the presenter's swap chain is the SDK's frame
//! generation swap chain (`ffxCreateContextDescFrameGenerationSwapChainForHwndDX12`), and right after each of the
//! title's upscales (`victory-hle`'s `fidelityfx`) its depth, motion vectors and camera go to the frame generation
//! prepare pass on the same list, the frame configured just before. A frame with no upscale (menus, loading)
//! presents with frame generation off. The structures are the SDK's own (v2.4.0 headers, MIT).
//!
//! shortcut: no picture without the HUD is given, so the HUD is generated with the scene.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{ID3D12CommandQueue, ID3D12Device, ID3D12GraphicsCommandList};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIFactory2, IDXGISwapChain3, IDXGISwapChain4, DXGI_SWAP_CHAIN_DESC1};
use windows::core::Interface;

#[repr(C)]
#[derive(Clone, Copy)]
struct Header {
    kind: u64,
    next: *mut Header,
}

/// `FfxApiResource`: the resource, its description (type, format, width, height, depth, mips, flags, usage), its
/// state. As the title's upscale holds them.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Resource {
    pub resource: *mut c_void,
    pub description: [u32; 8],
    pub state: u32,
}

impl Resource {
    const NONE: Resource = Resource { resource: std::ptr::null_mut(), description: [0; 8], state: 0 };
}

const OK: u32 = 0;
/// `FFX_API_CREATE_CONTEXT_DESC_TYPE_FRAMEGENERATIONSWAPCHAIN_FOR_HWND_DX12`.
const CREATE_SWAPCHAIN_FOR_HWND: u64 = 0x0003_0006;
/// `FFX_API_CREATE_CONTEXT_DESC_TYPE_FRAMEGENERATION`.
const CREATE_FRAMEGENERATION: u64 = 0x0002_0001;
/// `FFX_API_CREATE_CONTEXT_DESC_TYPE_BACKEND_DX12`.
const CREATE_BACKEND_DX12: u64 = 0x0000_0002;
/// `FFX_API_CONFIGURE_DESC_TYPE_FRAMEGENERATION`.
const CONFIGURE_FRAMEGENERATION: u64 = 0x0002_0002;
/// `FFX_API_DISPATCH_DESC_TYPE_FRAMEGENERATION_PREPARE` (the form AMD's guide pairs with an upscaler; V2 also wants
/// the camera's position and axes, which the title's upscale does not give).
const DISPATCH_PREPARE: u64 = 0x0002_0004;

#[repr(C)]
struct CreateSwapChainForHwnd {
    header: Header,
    swapchain: *mut *mut c_void,
    hwnd: HWND,
    desc: *const DXGI_SWAP_CHAIN_DESC1,
    fullscreen: *const c_void,
    factory: *mut c_void,
    queue: *mut c_void,
}

#[repr(C)]
struct CreateFrameGeneration {
    header: Header,
    flags: u32,
    display: [u32; 2],
    max_render: [u32; 2],
    format: u32,
}

#[repr(C)]
struct Backend {
    header: Header,
    device: *mut c_void,
}

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

type PresentCallback = Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32>;
type GenerateCallback = Option<unsafe extern "C" fn(*mut Header, *mut c_void) -> u32>;

#[repr(C)]
struct Configure {
    header: Header,
    swapchain: *mut c_void,
    present: PresentCallback,
    present_context: *mut c_void,
    generate: GenerateCallback,
    generate_context: *mut c_void,
    enabled: bool,
    async_work: bool,
    hudless: Resource,
    flags: u32,
    only_generated: bool,
    rect: Rect,
    frame: u64,
}

#[repr(C)]
struct Prepare {
    header: Header,
    frame: u64,
    flags: u32,
    list: *mut c_void,
    render: [u32; 2],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    frame_ms: f32,
    reset: bool,
    near: f32,
    far: f32,
    fov: f32,
    meters: f32,
    depth: Resource,
    motion: Resource,
}

type Create = unsafe extern "C" fn(*mut *mut c_void, *mut Header, *const c_void) -> u32;
type Call = unsafe extern "C" fn(*mut *mut c_void, *mut Header) -> u32;

struct Api {
    create: Create,
    configure: Call,
    dispatch: Call,
}

// SAFETY: function pointers of a DLL kept loaded for the run.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

/// What runs: the swap chain's context and the frame generation context (opaque, the SDK's), the swap chain, its
/// size and format.
struct State {
    _swapchain_context: *mut c_void,
    context: *mut c_void,
    swapchain: *mut c_void,
    display: [u32; 2],
    format: u32,
    /// Configured on for the frame being made (an upscale prepared it).
    on: bool,
    frame: u64,
    refused: bool,
}

// SAFETY: opaque SDK handles, used under the lock.
unsafe impl Send for State {}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// AMD's frame generation contexts are not thread-safe: the prepare dispatch (the title's recording thread) and the
/// swap chain's `Present` (ours, which runs the generation through `generate`) must not overlap (the SDK's
/// "Thread safety": races show as access violations, artifacts and hangs). Held around both. Run fg1 faulted on the
/// card 51 s in without it.
static CONTEXT_LOCK: Mutex<()> = Mutex::new(());

/// Held by the presenter around `Present` while frame generation is on.
pub(crate) fn present_guard() -> Option<std::sync::MutexGuard<'static, ()>> {
    api()?;
    Some(CONTEXT_LOCK.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Frames prepared, presents with frame generation off, since the frame line took them.
static STATS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Whether frame generation is asked for (`VICTORY_FSR_FRAMEGEN=1`) and AMD's DLL loads.
pub fn on() -> bool {
    api().is_some()
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        if std::env::var_os("VICTORY_FSR_FRAMEGEN").is_none_or(|v| v != "1") {
            return None;
        }
        let dir = std::env::var_os("VICTORY_FIDELITYFX_DIR")?;
        let path = std::path::Path::new(&dir).join("amd_fidelityfx_framegeneration_dx12.dll");
        // SAFETY: AMD's signed DLL from the user's FidelityFX folder; kept loaded for the run.
        let loaded = unsafe {
            let module = windows::Win32::System::LibraryLoader::LoadLibraryExW(
                &windows::core::HSTRING::from(path.as_os_str()),
                None,
                windows::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
                    | windows::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .ok()?;
            let find = |name: &[u8]| {
                windows::Win32::System::LibraryLoader::GetProcAddress(module, windows::core::PCSTR(name.as_ptr()))
            };
            Some(Api {
                create: std::mem::transmute::<_, Create>(find(b"ffxCreateContext\0")?),
                configure: std::mem::transmute::<_, Call>(find(b"ffxConfigure\0")?),
                dispatch: std::mem::transmute::<_, Call>(find(b"ffxDispatch\0")?),
            })
        };
        match &loaded {
            Some(_) => tracing::info!(path = %path.display(), "FSR frame generation (VICTORY_FSR_FRAMEGEN=1): AMD's DLL loaded"),
            None => tracing::warn!(path = %path.display(), "FSR frame generation asked for, but AMD's DLL did not load: off"),
        }
        loaded
    })
    .as_ref()
}

/// The SDK's surface format of a swap chain's DXGI format (`FfxApiSurfaceFormat`).
fn surface_format(format: DXGI_FORMAT) -> u32 {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM => 10,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => 12,
        DXGI_FORMAT_B8G8R8A8_UNORM => 14,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => 15,
        DXGI_FORMAT_R10G10B10A2_UNORM => 17,
        DXGI_FORMAT_R16G16B16A16_FLOAT => 4,
        _ => 0,
    }
}

/// The presenter's swap chain, made by the SDK so that it generates frames, when frame generation is on; `None`
/// otherwise or when the SDK refuses (the caller makes its own, as before).
pub(crate) fn swap_chain_for_hwnd(
    factory: &IDXGIFactory2,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
) -> Option<IDXGISwapChain3> {
    let api = api()?;
    let mut swapchain: *mut c_void = std::ptr::null_mut();
    let mut create = CreateSwapChainForHwnd {
        header: Header { kind: CREATE_SWAPCHAIN_FOR_HWND, next: std::ptr::null_mut() },
        swapchain: &mut swapchain,
        hwnd,
        desc,
        fullscreen: std::ptr::null(),
        factory: factory.as_raw(),
        queue: queue.as_raw(),
    };
    let mut context: *mut c_void = std::ptr::null_mut();
    // SAFETY: the SDK's creation with its own description; the objects outlive the call.
    let code = unsafe { (api.create)(&mut context, &mut create.header, std::ptr::null()) };
    if code != OK || swapchain.is_null() {
        tracing::warn!(code, "FSR frame generation: the SDK made no swap chain; presenting as before");
        return None;
    }
    // SAFETY: the SDK hands out an IDXGISwapChain4 with one reference for us.
    let chain = unsafe { IDXGISwapChain4::from_raw(swapchain) };
    let raw = chain.as_raw();
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(State {
        _swapchain_context: context,
        context: std::ptr::null_mut(),
        swapchain: raw,
        display: [desc.Width, desc.Height],
        format: surface_format(desc.Format),
        on: false,
        frame: 0,
        refused: false,
    });
    tracing::info!(width = desc.Width, height = desc.Height, "FSR frame generation: the SDK's swap chain presents");
    chain.cast::<IDXGISwapChain3>().ok()
}

/// The SDK asks for the generation here, once a frame, with our context.
unsafe extern "C" fn generate(params: *mut Header, user: *mut c_void) -> u32 {
    let Some(api) = api() else { return 1 };
    let mut context = user;
    // SAFETY: the SDK's own description, passed back to it with the context it belongs to.
    unsafe { (api.dispatch)(&mut context, params) }
}

/// What a title upscale gives frame generation.
pub struct Frame {
    pub depth: Resource,
    pub motion: Resource,
    pub render: [u32; 2],
    pub max_render: [u32; 2],
    pub jitter: [f32; 2],
    pub motion_scale: [f32; 2],
    pub frame_ms: f32,
    pub reset: bool,
    pub near: f32,
    pub far: f32,
    pub fov: f32,
    pub meters: f32,
    /// The upscaler context's flags (`FfxApiCreateContextUpscaleFlags`).
    pub upscale_flags: u32,
}

/// Right after a title upscale recorded on `list`: the frame configured and its prepare pass recorded there.
pub fn prepare(list: &ID3D12GraphicsCommandList, frame: &Frame) {
    let Some(api) = api() else { return };
    let _context = CONTEXT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = state.as_mut() else { return };
    if s.refused {
        return;
    }
    if s.context.is_null() {
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: the list's own device.
        if unsafe { list.GetDevice(&mut device) }.is_err() {
            return;
        }
        let Some(device) = device else { return };
        // The upscaler's flags that mean the same for frame generation: display-resolution motion vectors, jitter
        // cancellation, inverted and infinite depth. Not HDR: for the upscaler it says its colour input is linear
        // HDR (the title's, 0x29), for frame generation that the presented back buffer is, and ours is an 8-bit
        // SDR picture after the title's tone mapping (fu1 had the flag on and showed artifacts). HDR only when the
        // swap chain's format is a float one.
        let f = frame.upscale_flags;
        let hdr = if s.format == 4 { 1 << 5 } else { 0 };
        let flags = (f & 0b11110) | hdr;
        let mut backend = Backend { header: Header { kind: CREATE_BACKEND_DX12, next: std::ptr::null_mut() }, device: device.as_raw() };
        let mut create = CreateFrameGeneration {
            header: Header { kind: CREATE_FRAMEGENERATION, next: &mut backend.header },
            flags,
            display: s.display,
            max_render: frame.max_render,
            format: s.format,
        };
        let mut context: *mut c_void = std::ptr::null_mut();
        // SAFETY: the SDK's creation chain; the device outlives the context.
        let code = unsafe { (api.create)(&mut context, &mut create.header, std::ptr::null()) };
        if code != OK || context.is_null() {
            tracing::warn!(code, display = ?s.display, max_render = ?frame.max_render, format = s.format,
                "FSR frame generation: the SDK made no context; frames are not generated");
            s.refused = true;
            return;
        }
        tracing::info!(display = ?s.display, max_render = ?frame.max_render, flags, "FSR frame generation: context made");
        s.context = context;
    }
    s.frame += 1;
    let mut configure = Configure {
        header: Header { kind: CONFIGURE_FRAMEGENERATION, next: std::ptr::null_mut() },
        swapchain: s.swapchain,
        present: None,
        present_context: std::ptr::null_mut(),
        generate: Some(generate),
        generate_context: s.context,
        enabled: true,
        async_work: false,
        hudless: Resource::NONE,
        flags: 0,
        only_generated: false,
        rect: Rect { left: 0, top: 0, width: s.display[0] as i32, height: s.display[1] as i32 },
        frame: s.frame,
    };
    let mut context = s.context;
    // SAFETY: the SDK's description for our context.
    let code = unsafe { (api.configure)(&mut context, &mut configure.header) };
    if code != OK {
        tracing::warn!(code, "FSR frame generation: configure refused");
        return;
    }
    s.on = true;
    let mut prepare = Prepare {
        header: Header { kind: DISPATCH_PREPARE, next: std::ptr::null_mut() },
        frame: s.frame,
        flags: 0,
        list: list.as_raw(),
        render: frame.render,
        jitter: frame.jitter,
        motion_scale: frame.motion_scale,
        frame_ms: frame.frame_ms,
        reset: frame.reset,
        near: frame.near,
        far: frame.far,
        fov: frame.fov,
        meters: frame.meters,
        depth: frame.depth,
        motion: frame.motion,
    };
    // SAFETY: the prepare pass on the title's open list, on host resources in the states given.
    let code = unsafe { (api.dispatch)(&mut context, &mut prepare.header) };
    if code != OK {
        tracing::warn!(code, "FSR frame generation: prepare refused");
    }
    STATS[0].fetch_add(1, Ordering::Relaxed);
}

/// Right before the presenter presents: with no upscale since the last present (menus, loading screens), frame
/// generation is turned off for this present, so that nothing is made from an old frame.
pub(crate) fn presenting() {
    let Some(api) = api() else { return };
    let _context = CONTEXT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = state.as_mut() else { return };
    if s.context.is_null() {
        return;
    }
    if s.on {
        s.on = false;
        return;
    }
    s.frame += 1;
    let mut configure = Configure {
        header: Header { kind: CONFIGURE_FRAMEGENERATION, next: std::ptr::null_mut() },
        swapchain: s.swapchain,
        present: None,
        present_context: std::ptr::null_mut(),
        generate: None,
        generate_context: std::ptr::null_mut(),
        enabled: false,
        async_work: false,
        hudless: Resource::NONE,
        flags: 0,
        only_generated: false,
        rect: Rect { left: 0, top: 0, width: s.display[0] as i32, height: s.display[1] as i32 },
        frame: s.frame,
    };
    let mut context = s.context;
    // SAFETY: the SDK's description for our context.
    unsafe { (api.configure)(&mut context, &mut configure.header) };
    STATS[1].fetch_add(1, Ordering::Relaxed);
}

/// For the frame line: frames prepared and presents without frame generation since the last call.
pub(crate) fn line() {
    if api().is_none() {
        return;
    }
    let [prepared, off] = [0, 1].map(|i| STATS[i].swap(0, Ordering::Relaxed));
    tracing::info!(prepared, off, "FSR frame generation since the last line: frames prepared, presents with it off");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The descriptions are laid out as the SDK's headers have them (x64).
    #[test]
    fn layouts_match_the_sdk() {
        assert_eq!(std::mem::size_of::<Resource>(), 0x30);
        // (C's layout of the headers' structs: bools one byte, the rectangle four ints, each field at its own
        // alignment.)
        assert_eq!(std::mem::offset_of!(Configure, hudless), 0x40);
        assert_eq!(std::mem::offset_of!(Configure, rect), 0x78);
        assert_eq!(std::mem::offset_of!(Configure, frame), 0x88);
        assert_eq!(std::mem::offset_of!(Prepare, list), 0x20);
        assert_eq!(std::mem::offset_of!(Prepare, near), 0x48);
        assert_eq!(std::mem::offset_of!(Prepare, depth), 0x58);
        assert_eq!(std::mem::size_of::<Prepare>(), 0xb8);
        assert_eq!(std::mem::offset_of!(CreateSwapChainForHwnd, queue), 0x38);
        assert_eq!(std::mem::size_of::<CreateFrameGeneration>(), 0x28);
    }
}
