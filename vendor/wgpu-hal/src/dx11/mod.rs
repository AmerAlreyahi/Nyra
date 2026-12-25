//! NYRA: Direct3D 11, in the place of OpenGL on Windows (`Backends::GL` there).
//!
//! wgpu has no Direct3D 11 of its own any more. An empty window costs 47 MB and 254 ms on Direct3D 12 and
//! 10 MB and 164 ms on Direct3D 11 (RTX 3090, 2026-12-24), and a film is decoded on Direct3D 11 anyway.
//!
//! What a 2D interface draws, no more: render passes with colour targets (multisampled ones resolved),
//! uniform and read-only storage buffers, sampled textures, copies. No compute, no depth, no queries, no
//! indirect draws: the adapter does not offer them, and wgpu-core refuses them before they get here.
//!
//! Commands are recorded and replayed on the device's one immediate context at `submit`, so the driver
//! tracks every resource's use and a finished submission needs no wait for its uploads.
use alloc::{borrow::ToOwned as _, string::String, sync::Arc, vec, vec::Vec};
use core::{fmt, sync::atomic::AtomicU64, sync::atomic::Ordering, time::Duration};
use std::sync::Mutex;

use windows::core::Interface as _;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND, WAIT_TIMEOUT};
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*, Dxgi::*};
use windows::Win32::System::Threading::WaitForSingleObject;

mod command;
mod conv;
mod device;
mod shader;

pub use command::{CommandBuffer, CommandEncoder};
pub use device::Device;
pub use shader::{collect, collected, compiled_ahead, shaders};

pub type DeviceResult<T> = Result<T, crate::DeviceError>;

#[derive(Clone, Debug)]
pub struct Api;

impl crate::Api for Api {
    const VARIANT: wgt::Backend = wgt::Backend::Gl;

    type Instance = Instance;
    type Surface = Surface;
    type Adapter = Adapter;
    type Device = Device;

    type Queue = Queue;
    type CommandEncoder = CommandEncoder;
    type CommandBuffer = CommandBuffer;

    type Buffer = Buffer;
    type Texture = Texture;
    type SurfaceTexture = Texture;
    type TextureView = TextureView;
    type Sampler = Sampler;
    type QuerySet = Nothing;
    type Fence = Fence;
    type AccelerationStructure = Nothing;
    type PipelineCache = Nothing;

    type BindGroupLayout = BindGroupLayout;
    type BindGroup = BindGroup;
    type PipelineLayout = PipelineLayout;
    type ShaderModule = ShaderModule;
    type RenderPipeline = RenderPipeline;
    type ComputePipeline = Nothing;
}

crate::impl_dyn_resource!(
    Adapter,
    BindGroup,
    BindGroupLayout,
    Buffer,
    CommandBuffer,
    CommandEncoder,
    Device,
    Fence,
    Instance,
    Nothing,
    PipelineLayout,
    Queue,
    RenderPipeline,
    Sampler,
    ShaderModule,
    Surface,
    Texture,
    TextureView
);

/// What this backend never makes.
#[derive(Debug)]
pub struct Nothing;
impl crate::DynAccelerationStructure for Nothing {}
impl crate::DynComputePipeline for Nothing {}
impl crate::DynPipelineCache for Nothing {}
impl crate::DynQuerySet for Nothing {}

pub struct Instance {
    factory: IDXGIFactory6,
}

/// The device and its one queue.
pub struct Shared {
    device: ID3D11Device,
    context: Mutex<ID3D11DeviceContext1>,
    /// The first vertex and the first instance of a draw: Direct3D counts both from zero in a shader.
    first: ID3D11Buffer,
}

/// Where a vertex shader finds [`Shared::first`]: the last register for constants.
const FIRST_REGISTER: u32 = 13;

// SAFETY: a Direct3D 11 device is free-threaded; its context is used under the lock.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

pub struct Adapter {
    raw: IDXGIAdapter1,
    factory: IDXGIFactory6,
}

pub struct Queue {
    shared: Arc<Shared>,
}

impl Queue {
    /// The device's context, for as long as nothing else may draw.
    pub fn context(&self) -> std::sync::MutexGuard<'_, ID3D11DeviceContext1> {
        self.shared.context.lock().unwrap()
    }
}

pub struct Surface {
    window: HWND,
    factory: IDXGIFactory6,
    chain: Mutex<Option<Chain>>,
}

struct Chain {
    raw: IDXGISwapChain2,
    /// Signalled when the next frame may be begun: waited for asleep, where `Present` would spin.
    ready: Ready,
    format: wgt::TextureFormat,
    size: wgt::Extent3d,
    interval: u32,
    flags: DXGI_PRESENT,
}

struct Ready(HANDLE);
impl Drop for Ready {
    fn drop(&mut self) {
        // SAFETY: the chain gave this handle to us, to close.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// How the chain is made, and resized.
const CHAIN: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;

macro_rules! opaque {
    ($($t:ident),*) => {$(
        impl fmt::Debug for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!("dx11::", stringify!($t)))
            }
        }
        // SAFETY: COM pointers of a free-threaded device; what is not is behind a lock.
        unsafe impl Send for $t {}
        unsafe impl Sync for $t {}
    )*};
}
opaque!(
    Adapter,
    BindGroup,
    Buffer,
    Instance,
    Queue,
    RenderPipeline,
    Sampler,
    ShaderModule,
    Shared_,
    Surface,
    Texture,
    TextureView
);
#[doc(hidden)]
pub struct Shared_;
impl fmt::Debug for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("dx11::Shared")
    }
}

/// Bytes shared by the buffer and the commands that read them.
pub struct Memory(core::cell::UnsafeCell<Vec<u8>>);
// SAFETY: wgpu-core lets nobody map a buffer the queue is using, and the other way round.
unsafe impl Send for Memory {}
unsafe impl Sync for Memory {}

impl Memory {
    pub fn ptr(&self) -> *mut u8 {
        // SAFETY: the vector is never resized after it was made.
        unsafe { (*self.0.get()).as_mut_ptr() }
    }
}

#[derive(Clone)]
pub struct Buffer {
    /// A buffer the program maps lives in memory only; uploads copy from it, read-backs into it.
    memory: Option<Arc<Memory>>,
    raw: Option<ID3D11Buffer>,
    size: u64,
}
impl crate::DynBuffer for Buffer {}

#[derive(Clone)]
pub struct Texture {
    raw: ID3D11Texture2D,
    format: wgt::TextureFormat,
    size: wgt::Extent3d,
    mips: u32,
    samples: u32,
}
impl crate::DynTexture for Texture {}
impl crate::DynSurfaceTexture for Texture {}
impl core::borrow::Borrow<dyn crate::DynTexture> for Texture {
    fn borrow(&self) -> &dyn crate::DynTexture {
        self
    }
}

impl Texture {
    /// # Safety
    /// `raw` is a texture of the wgpu device's own Direct3D 11 device, as described.
    pub unsafe fn from_raw(
        raw: ID3D11Texture2D,
        format: wgt::TextureFormat,
        size: wgt::Extent3d,
    ) -> Texture {
        Texture {
            raw,
            format,
            size,
            mips: 1,
            samples: 1,
        }
    }
}

#[derive(Clone)]
pub struct TextureView {
    texture: ID3D11Texture2D,
    subresource: u32,
    format: DXGI_FORMAT,
    sampled: Option<ID3D11ShaderResourceView>,
    target: Option<ID3D11RenderTargetView>,
}
impl crate::DynTextureView for TextureView {}

pub struct Sampler(ID3D11SamplerState);
impl crate::DynSampler for Sampler {}

/// The value of the last submission: everything a submission uploads is taken over when it is made.
#[derive(Debug)]
pub struct Fence(AtomicU64);
impl crate::DynFence for Fence {}

#[derive(Debug)]
pub struct BindGroupLayout(Vec<wgt::BindGroupLayoutEntry>);
impl crate::DynBindGroupLayout for BindGroupLayout {}

/// Where each binding of a pipeline goes: Direct3D 11 has one row of registers a stage, so the groups'
/// bindings are numbered on.
#[derive(Debug, Clone, Copy)]
pub struct Slot {
    register: u32,
    stages: wgt::ShaderStages,
}

#[derive(Debug)]
pub struct PipelineLayout {
    groups: Vec<Vec<Slot>>,
    naga: naga::back::hlsl::Options,
}
impl crate::DynPipelineLayout for PipelineLayout {}

#[derive(Clone)]
enum Bound {
    Uniform {
        buffer: ID3D11Buffer,
        offset: u32,
        size: u32,
        dynamic: bool,
    },
    Resource(ID3D11ShaderResourceView),
    Sampler(ID3D11SamplerState),
}

/// The bound things, in the layout's order.
#[derive(Clone)]
pub struct BindGroup(Arc<Vec<Bound>>);
impl crate::DynBindGroup for BindGroup {}

pub struct ShaderModule {
    naga: crate::NagaShader,
    checks: wgt::ShaderRuntimeChecks,
}
impl crate::DynShaderModule for ShaderModule {}

#[derive(Clone)]
pub struct RenderPipeline(Arc<Pipeline>);
impl crate::DynRenderPipeline for RenderPipeline {}

struct Pipeline {
    vertex: ID3D11VertexShader,
    pixel: Option<ID3D11PixelShader>,
    input: Option<ID3D11InputLayout>,
    strides: Vec<u32>,
    topology: D3D_PRIMITIVE_TOPOLOGY,
    raster: ID3D11RasterizerState,
    blend: ID3D11BlendState,
    mask: u32,
}
// SAFETY: states and shaders of a free-threaded device.
unsafe impl Send for Pipeline {}
unsafe impl Sync for Pipeline {}

/// Something wgpu-core should not have asked for, by the line that found it.
fn odd(line: u32) -> crate::DeviceError {
    log::error!("Direct3D 11: unexpected at {line}");
    crate::DeviceError::Unexpected
}

/// A Direct3D failure in wgpu's words.
fn failed(what: &str, e: windows::core::Error) -> crate::DeviceError {
    log::error!("Direct3D 11: {what}: {e}");
    match e.code() {
        windows::Win32::Foundation::E_OUTOFMEMORY => crate::DeviceError::OutOfMemory,
        DXGI_ERROR_DEVICE_REMOVED | DXGI_ERROR_DEVICE_RESET | DXGI_ERROR_DEVICE_HUNG => {
            crate::DeviceError::Lost
        }
        _ => crate::DeviceError::Unexpected,
    }
}

/// A device, and the adapter it is of.
struct Made {
    adapter: windows::Win32::Foundation::LUID,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}
// SAFETY: a free-threaded device; its context goes from the thread that made it to the lock.
unsafe impl Send for Made {}

unsafe fn make(adapter: &IDXGIAdapter1) -> windows::core::Result<Made> {
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let context: ID3D11DeviceContext = context.ok_or(windows::core::Error::empty())?;
        Ok(Made {
            adapter: adapter.GetDesc1()?.AdapterLuid,
            device: device.ok_or(windows::core::Error::empty())?,
            context,
        })
    }
}

/// The device [`wake`] is making.
static WOKEN: Mutex<Option<std::thread::JoinHandle<Option<Made>>>> = Mutex::new(None);

/// Makes the device on a thread of its own, before anybody asks for one: the driver loads (100-150 ms)
/// while the app reads its settings. `saving`: the power-saving adapter's, as wgpu will choose.
pub fn wake(saving: bool) {
    let preference = match saving {
        true => DXGI_GPU_PREFERENCE_MINIMUM_POWER,
        false => DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
    };
    let making = std::thread::Builder::new()
        .name("gpu wake".into())
        .spawn(move || unsafe {
            let factory: IDXGIFactory6 = CreateDXGIFactory1().ok()?;
            make(&factory.EnumAdapterByGpuPreference(0, preference).ok()?).ok()
        });
    *WOKEN.lock().unwrap() = making.ok();
}

impl crate::Instance for Instance {
    type A = Api;

    unsafe fn init(_: &crate::InstanceDescriptor) -> Result<Self, crate::InstanceError> {
        let factory = unsafe { CreateDXGIFactory1() }
            .map_err(|e| crate::InstanceError::new(alloc::format!("no DXGI: {e}")))?;
        Ok(Instance { factory })
    }

    unsafe fn create_surface(
        &self,
        _: raw_window_handle::RawDisplayHandle,
        window: raw_window_handle::RawWindowHandle,
    ) -> Result<Surface, crate::InstanceError> {
        match window {
            raw_window_handle::RawWindowHandle::Win32(h) => Ok(Surface {
                window: HWND(h.hwnd.get() as *mut _),
                factory: self.factory.clone(),
                chain: Mutex::new(None),
            }),
            other => Err(crate::InstanceError::new(alloc::format!(
                "not a Windows window: {other:?}"
            ))),
        }
    }

    unsafe fn enumerate_adapters(&self, _: Option<&Surface>) -> Vec<crate::ExposedAdapter<Api>> {
        let mut found = Vec::new();
        // (memory of its own says little: a processor's graphics may set gigabytes aside)
        let saving = unsafe {
            (self.factory)
                .EnumAdapterByGpuPreference::<IDXGIAdapter1>(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)
                .and_then(|a| a.GetDesc1())
        }
        .map(|d| d.AdapterLuid);
        let mut fastest = None;
        while let Ok(raw) = unsafe {
            (self.factory).EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                found.len() as u32,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            )
        } {
            let Ok(desc) = (unsafe { raw.GetDesc1() }) else {
                break;
            };
            let end = (desc.Description.iter())
                .position(|c| *c == 0)
                .unwrap_or(desc.Description.len());
            let software = desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
            let fastest = *fastest.get_or_insert(desc.AdapterLuid);
            let saves = Ok(desc.AdapterLuid) == saving && desc.AdapterLuid != fastest;
            found.push(crate::ExposedAdapter {
                adapter: Adapter {
                    raw,
                    factory: self.factory.clone(),
                },
                info: wgt::AdapterInfo {
                    name: String::from_utf16_lossy(&desc.Description[..end]),
                    vendor: desc.VendorId,
                    device: desc.DeviceId,
                    device_type: match (software, saves, desc.DedicatedVideoMemory >> 20) {
                        (true, ..) => wgt::DeviceType::Cpu,
                        (_, true, _) | (_, _, 0..=1024) => wgt::DeviceType::IntegratedGpu,
                        _ => wgt::DeviceType::DiscreteGpu,
                    },
                    driver: String::new(),
                    driver_info: "Direct3D 11".to_owned(),
                    backend: wgt::Backend::Gl,
                },
                features: wgt::Features::empty(),
                capabilities: capabilities(),
            });
        }
        found
    }
}

fn capabilities() -> crate::Capabilities {
    let four = wgt::BufferSize::new(4).unwrap();
    crate::Capabilities {
        limits: wgt::Limits {
            max_texture_dimension_1d: D3D11_REQ_TEXTURE1D_U_DIMENSION,
            max_texture_dimension_2d: D3D11_REQ_TEXTURE2D_U_OR_V_DIMENSION,
            max_texture_dimension_3d: D3D11_REQ_TEXTURE3D_U_V_OR_W_DIMENSION,
            max_uniform_buffers_per_shader_stage: FIRST_REGISTER,
            max_vertex_attributes: 16,
            ..wgt::Limits::default()
        },
        alignments: crate::Alignments {
            buffer_copy_offset: four,
            buffer_copy_pitch: four,
            uniform_bounds_check_alignment: wgt::BufferSize::new(16).unwrap(),
            raw_tlas_instance_size: 0,
            ray_tracing_scratch_buffer_alignment: 1,
        },
        downlevel: wgt::DownlevelCapabilities {
            flags: wgt::DownlevelFlags::VERTEX_STORAGE
                | wgt::DownlevelFlags::FRAGMENT_STORAGE
                | wgt::DownlevelFlags::NON_POWER_OF_TWO_MIPMAPPED_TEXTURES
                | wgt::DownlevelFlags::INDEPENDENT_BLEND
                | wgt::DownlevelFlags::ANISOTROPIC_FILTERING
                | wgt::DownlevelFlags::VIEW_FORMATS
                | wgt::DownlevelFlags::SURFACE_VIEW_FORMATS
                | wgt::DownlevelFlags::UNRESTRICTED_INDEX_BUFFER
                | wgt::DownlevelFlags::FULL_DRAW_INDEX_UINT32
                | wgt::DownlevelFlags::SHADER_F16_IN_F32
                | wgt::DownlevelFlags::MULTISAMPLED_SHADING,
            limits: wgt::DownlevelLimits {},
            shader_model: wgt::ShaderModel::Sm5,
        },
    }
}

impl crate::Adapter for Adapter {
    type A = Api;

    unsafe fn open(
        &self,
        _: wgt::Features,
        _: &wgt::Limits,
        _: &wgt::MemoryHints,
    ) -> DeviceResult<crate::OpenDevice<Api>> {
        let id = unsafe { self.raw.GetDesc1() }.map_err(|e| failed("adapter", e))?;
        // (made ahead for this very adapter? else now)
        let woken = WOKEN.lock().unwrap().take().and_then(|w| w.join().ok()?);
        let Made {
            device, context, ..
        } = match woken {
            Some(w) if w.adapter == id.AdapterLuid => w,
            _ => unsafe { make(&self.raw) }.map_err(|e| failed("no device", e))?,
        };
        let context = context.cast().map_err(|e| failed("no 11.1 context", e))?;
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: 16,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let mut first = None;
        unsafe { device.CreateBuffer(&desc, None, Some(&mut first)) }
            .map_err(|e| failed("constants", e))?;
        let shared = Arc::new(Shared {
            device,
            context: Mutex::new(context),
            first: first.ok_or(crate::DeviceError::Unexpected)?,
        });
        Ok(crate::OpenDevice {
            device: Device {
                shared: shared.clone(),
            },
            queue: Queue { shared },
        })
    }

    unsafe fn texture_format_capabilities(
        &self,
        format: wgt::TextureFormat,
    ) -> crate::TextureFormatCapabilities {
        use crate::TextureFormatCapabilities as C;
        if conv::format(format).is_none() {
            return C::empty();
        }
        let whole = C::SAMPLED | C::COPY_SRC | C::COPY_DST;
        let drawn = C::SAMPLED_LINEAR
            | C::COLOR_ATTACHMENT
            | C::COLOR_ATTACHMENT_BLEND
            | C::MULTISAMPLE_X2
            | C::MULTISAMPLE_X4
            | C::MULTISAMPLE_RESOLVE;
        match format.sample_type(None, None) {
            Some(wgt::TextureSampleType::Float { filterable: true }) => whole | drawn,
            _ => whole,
        }
    }

    unsafe fn surface_capabilities(&self, surface: &Surface) -> Option<crate::SurfaceCapabilities> {
        let mut r = windows::Win32::Foundation::RECT::default();
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetClientRect(surface.window, &mut r) }
            .ok()?;
        let _ = &self.factory;
        Some(crate::SurfaceCapabilities {
            formats: vec![
                wgt::TextureFormat::Bgra8UnormSrgb,
                wgt::TextureFormat::Bgra8Unorm,
                wgt::TextureFormat::Rgba8UnormSrgb,
                wgt::TextureFormat::Rgba8Unorm,
            ],
            maximum_frame_latency: 1..=3,
            current_extent: Some(wgt::Extent3d {
                width: (r.right - r.left).max(0) as u32,
                height: (r.bottom - r.top).max(0) as u32,
                depth_or_array_layers: 1,
            }),
            usage: wgt::TextureUses::COLOR_TARGET
                | wgt::TextureUses::COPY_SRC
                | wgt::TextureUses::COPY_DST,
            present_modes: vec![wgt::PresentMode::Fifo, wgt::PresentMode::Mailbox],
            composite_alpha_modes: vec![wgt::CompositeAlphaMode::Opaque],
        })
    }

    unsafe fn get_presentation_timestamp(&self) -> wgt::PresentationTimestamp {
        wgt::PresentationTimestamp::INVALID_TIMESTAMP
    }
}

impl crate::Surface for Surface {
    type A = Api;

    unsafe fn configure(
        &self,
        device: &Device,
        config: &crate::SurfaceConfiguration,
    ) -> Result<(), crate::SurfaceError> {
        let lost = |what: &str, e| crate::SurfaceError::Device(failed(what, e));
        // (a flip chain's buffers are never sRGB; the view drawn into is)
        let format = conv::format(config.format.remove_srgb_suffix())
            .ok_or(crate::SurfaceError::Other("format"))?;
        let mut chain = self.chain.lock().unwrap();
        let (w, h) = (config.extent.width, config.extent.height);
        let old = chain.take();
        {
            // (its buffers go only when nothing is bound to them)
            let c = device.shared.context.lock().unwrap();
            unsafe {
                c.ClearState();
                c.Flush();
            }
        }
        let same = |c: &Chain| c.format.remove_srgb_suffix() == config.format.remove_srgb_suffix();
        let (raw, ready): (IDXGISwapChain2, Ready) = match old.filter(same) {
            Some(c) => {
                unsafe { (c.raw).ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, CHAIN) }
                    .map_err(|e| lost("resize", e))?;
                (c.raw, c.ready)
            }
            None => {
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Width: w,
                    Height: h,
                    Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    Flags: CHAIN.0 as u32,
                    ..Default::default()
                };
                let raw = unsafe {
                    (self.factory).CreateSwapChainForHwnd(
                        &device.shared.device,
                        self.window,
                        &desc,
                        None,
                        None,
                    )
                }
                .map_err(|e| lost("swap chain", e))?;
                // (Alt+Enter is the app's)
                let _ = unsafe {
                    (self.factory).MakeWindowAssociation(self.window, DXGI_MWA_NO_WINDOW_CHANGES)
                };
                let raw: IDXGISwapChain2 = raw.cast().map_err(|e| lost("swap chain", e))?;
                let ready = Ready(unsafe { raw.GetFrameLatencyWaitableObject() });
                (raw, ready)
            }
        };
        unsafe { raw.SetMaximumFrameLatency(config.maximum_frame_latency) }
            .map_err(|e| lost("latency", e))?;
        *chain = Some(Chain {
            raw,
            ready,
            format: config.format,
            size: config.extent,
            interval: u32::from(config.present_mode == wgt::PresentMode::Fifo),
            flags: DXGI_PRESENT(0),
        });
        Ok(())
    }

    unsafe fn unconfigure(&self, device: &Device) {
        *self.chain.lock().unwrap() = None;
        let c = device.shared.context.lock().unwrap();
        unsafe {
            c.ClearState();
            c.Flush();
        }
    }

    unsafe fn acquire_texture(
        &self,
        timeout: Option<Duration>,
        _: &Fence,
    ) -> Result<Option<crate::AcquiredSurfaceTexture<Api>>, crate::SurfaceError> {
        let chain = self.chain.lock().unwrap();
        let c = chain.as_ref().ok_or(crate::SurfaceError::Outdated)?;
        // (never for good: a window nobody sees may get no signal)
        let ms = timeout.map_or(1000, |t| t.as_millis().min(1000) as u32);
        if unsafe { WaitForSingleObject(c.ready.0, ms) } == WAIT_TIMEOUT {
            return Ok(None);
        }
        // (Direct3D 11 turns the buffers itself: the one to draw is always the first)
        let raw = unsafe { c.raw.GetBuffer(0) }
            .map_err(|e| crate::SurfaceError::Device(failed("back buffer", e)))?;
        Ok(Some(crate::AcquiredSurfaceTexture {
            texture: Texture {
                raw,
                format: c.format,
                size: c.size,
                mips: 1,
                samples: 1,
            },
            suboptimal: false,
        }))
    }

    unsafe fn discard_texture(&self, _: Texture) {}
}

impl crate::Queue for Queue {
    type A = Api;

    unsafe fn submit(
        &self,
        buffers: &[&CommandBuffer],
        _: &[&Texture],
        (fence, value): (&mut Fence, crate::FenceValue),
    ) -> DeviceResult<()> {
        let context = self.shared.context.lock().unwrap();
        for b in buffers {
            unsafe { b.replay(&self.shared, &context)? };
        }
        fence.0.store(value, Ordering::Release);
        Ok(())
    }

    unsafe fn present(
        &self,
        surface: &Surface,
        texture: Texture,
    ) -> Result<(), crate::SurfaceError> {
        drop(texture);
        let chain = surface.chain.lock().unwrap();
        let c = chain.as_ref().ok_or(crate::SurfaceError::Outdated)?;
        let r = unsafe { c.raw.Present(c.interval, c.flags) };
        match r.is_ok() {
            true => Ok(()),
            false => Err(crate::SurfaceError::Device(failed("present", r.into()))),
        }
    }

    unsafe fn get_timestamp_period(&self) -> f32 {
        1.0
    }
}
