// SPDX-License-Identifier: GPL-3.0-or-later
//! Films that never leave the graphics card (ADR 0029, Windows): mpv draws with its OpenGL renderer
//! through ANGLE (OpenGL ES on Direct3D 11, shipped beside nyra.exe) into one of three textures the
//! app's Direct3D 12 device can open, and a fence says when each is finished. The film is decoded by
//! Windows' own decoder on the same device, so no frame passes through memory.
//!
//! The software renderer's way (mpv converts every frame on the processor, the app uploads it) cost
//! 18-34 % of a core for 1080p30 on an RTX 3090. The driver's own OpenGL was tried first: as light on the
//! processor, but it held 570 MB of the card's memory where this holds 144 (2026-12-24).
//!
//! All of it lives on the render thread: the OpenGL context, mpv's render context, the device. Any step
//! that fails on the way up gives the software way ([`Card::open`]); an app that cannot open the textures
//! (another adapter, another API, no graphics card at all) says so ([`Frames::refuse_card`]) and gets the
//! same frames read back.
//!
//! [`Frames::refuse_card`]: crate::video::Frames::refuse_card
use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, DXGI_GPU_PREFERENCE_MINIMUM_POWER,
    DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE, IDXGIAdapter1, IDXGIFactory6,
    IDXGIResource1,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, HSTRING, Interface, PCSTR, Result};

use crate::mpv::ffi;
use crate::video::{CardFrame, CardRing, Frame};

/// How many frames after the app's last use of a size its textures are freed: the window's device lets
/// go of them only when what it drew with them is done.
const SETTLED: u64 = 8;

/// Access to a shared fence's handle: `GENERIC_ALL`.
const GENERIC_ALL: u32 = 0x1000_0000;

// EGL 1.5 and ANGLE's extensions (egl.h, eglext_angle.h)
const EGL_NONE: i32 = 0x3038;
const EGL_D3D11_DEVICE_ANGLE: i32 = 0x33A1;
const EGL_PLATFORM_DEVICE: u32 = 0x313F;
const EGL_D3D_TEXTURE_ANGLE: u32 = 0x33A3;
const EGL_OPENGL_ES_API: u32 = 0x30A0;
/// RGBA 8 bits each, drawn to a pbuffer, OpenGL ES 3.
const CONFIG: [i32; 13] = [
    0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3033, 0x0001, 0x3040, 0x0040, EGL_NONE,
];
const CONTEXT: [i32; 3] = [0x3098, 3, EGL_NONE];
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_PACK_ROW_LENGTH: u32 = 0x0D02;

type Handle = *mut c_void;

/// ANGLE's functions, looked up once for the process.
struct Angle {
    egl: usize,
    gles: usize,
    get: unsafe extern "system" fn(*const c_char) -> Handle,
    create_device: unsafe extern "system" fn(i32, Handle, *const isize) -> Handle,
    release_device: unsafe extern "system" fn(Handle) -> u32,
    get_display: unsafe extern "system" fn(u32, Handle, *const i32) -> Handle,
    initialize: unsafe extern "system" fn(Handle, *mut i32, *mut i32) -> u32,
    terminate: unsafe extern "system" fn(Handle) -> u32,
    choose_config: unsafe extern "system" fn(Handle, *const i32, *mut Handle, i32, *mut i32) -> u32,
    bind_api: unsafe extern "system" fn(u32) -> u32,
    create_context: unsafe extern "system" fn(Handle, Handle, Handle, *const i32) -> Handle,
    texture_surface: unsafe extern "system" fn(Handle, u32, Handle, Handle, *const i32) -> Handle,
    destroy_surface: unsafe extern "system" fn(Handle, Handle) -> u32,
    make_current: unsafe extern "system" fn(Handle, Handle, Handle, Handle) -> u32,
    flush: unsafe extern "system" fn(),
    pixel_store: unsafe extern "system" fn(u32, i32),
    read_pixels: unsafe extern "system" fn(i32, i32, i32, i32, u32, u32, Handle),
}

/// The two libraries beside the program (nowhere else: nobody can plant one), kept for the life of
/// the process: mpv finds them by name for its decoder.
fn angle() -> Option<&'static Angle> {
    static ANGLE: OnceLock<Option<Angle>> = OnceLock::new();
    ANGLE
        .get_or_init(|| {
            // (`LUCIDRA_ANGLE`: another folder, for the tests, as `LUCIDRA_LIBMPV` is for libmpv)
            if let Some(folder) = std::env::var_os("LUCIDRA_ANGLE") {
                return Angle::load(Path::new(&folder));
            }
            let exe = std::env::current_exe().ok()?;
            Angle::load(exe.parent()?)
        })
        .as_ref()
}

impl Angle {
    fn load(folder: &Path) -> Option<Angle> {
        let open = |name: &str| {
            let path = HSTRING::from(folder.join(name).as_os_str());
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32;
            // SAFETY: an absolute path to a library shipped with the app.
            unsafe { LoadLibraryExW(&path, None, flags) }
                .ok()
                .map(|m| m.0 as usize)
        };
        let gles = open("libGLESv2.dll")?;
        let egl = open("libEGL.dll")?;
        /// SAFETY: the caller gives each name the signature its specification has.
        unsafe fn at<F: Copy>(module: usize, name: &CStr) -> Option<F> {
            const { assert!(size_of::<F>() == size_of::<Handle>()) };
            let f =
                unsafe { GetProcAddress(HMODULE(module as Handle), PCSTR(name.as_ptr().cast())) }?;
            Some(unsafe { std::mem::transmute_copy(&f) })
        }
        // SAFETY: see `at`.
        unsafe {
            let get: unsafe extern "system" fn(*const c_char) -> Handle =
                at(egl, c"eglGetProcAddress")?;
            /// SAFETY: as `at`.
            unsafe fn ext<F: Copy>(
                get: unsafe extern "system" fn(*const c_char) -> Handle,
                name: &CStr,
            ) -> Option<F> {
                const { assert!(size_of::<F>() == size_of::<Handle>()) };
                let f = unsafe { get(name.as_ptr()) };
                (!f.is_null()).then(|| unsafe { std::mem::transmute_copy(&f) })
            }
            Some(Angle {
                egl,
                gles,
                get,
                create_device: ext(get, c"eglCreateDeviceANGLE")?,
                release_device: ext(get, c"eglReleaseDeviceANGLE")?,
                get_display: ext(get, c"eglGetPlatformDisplayEXT")?,
                initialize: at(egl, c"eglInitialize")?,
                terminate: at(egl, c"eglTerminate")?,
                choose_config: at(egl, c"eglChooseConfig")?,
                bind_api: at(egl, c"eglBindAPI")?,
                create_context: at(egl, c"eglCreateContext")?,
                texture_surface: at(egl, c"eglCreatePbufferFromClientBuffer")?,
                destroy_surface: at(egl, c"eglDestroySurface")?,
                make_current: at(egl, c"eglMakeCurrent")?,
                flush: at(gles, c"glFlush")?,
                pixel_store: at(gles, c"glPixelStorei")?,
                read_pixels: at(gles, c"glReadPixels")?,
            })
        }
    }
}

/// An OpenGL function by name, for mpv.
unsafe extern "C" fn address(_: Handle, name: *const c_char) -> Handle {
    let Some(angle) = angle() else {
        return std::ptr::null_mut();
    };
    // SAFETY: a NUL-ended name; both libraries stay loaded.
    unsafe {
        let f = (angle.get)(name);
        if !f.is_null() {
            return f;
        }
        [angle.gles, angle.egl]
            .into_iter()
            .find_map(|m| GetProcAddress(HMODULE(m as Handle), PCSTR(name.cast())))
            .map_or(std::ptr::null_mut(), |f| f as Handle)
    }
}

/// The adapter the window is drawn by: wgpu takes the same preference from the same variable
/// (`lucidra_platform::gpu`: the power-saving one on a laptop).
fn adapter() -> Result<IDXGIAdapter1> {
    let low = std::env::var("WGPU_POWER_PREF").is_ok_and(|p| p.trim().eq_ignore_ascii_case("low"));
    let preference = match low {
        true => DXGI_GPU_PREFERENCE_MINIMUM_POWER,
        false => DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
    };
    // SAFETY: plain DXGI calls, results checked.
    unsafe { CreateDXGIFactory1::<IDXGIFactory6>()?.EnumAdapterByGpuPreference(0, preference) }
}

fn failed(why: &str) -> Error {
    Error::new(E_FAIL, why)
}

/// ANGLE's display and context on our device, current on this thread.
struct Context {
    angle: &'static Angle,
    device: Handle,
    display: Handle,
    config: Handle,
    context: Handle,
}

impl Context {
    fn new(angle: &'static Angle, d3d: &ID3D11Device) -> Result<Context> {
        let none = std::ptr::null_mut();
        // SAFETY: EGL calls in their documented order on handles just made and checked; what was made
        // is freed by `drop`, also when a later step fails.
        unsafe {
            let device =
                (angle.create_device)(EGL_D3D11_DEVICE_ANGLE, d3d.as_raw(), std::ptr::null());
            if device.is_null() {
                return Err(failed("ANGLE takes no device"));
            }
            let mut made = Context {
                angle,
                device,
                display: (angle.get_display)(EGL_PLATFORM_DEVICE, device, std::ptr::null()),
                config: none,
                context: none,
            };
            let (mut major, mut minor, mut found) = (0, 0, 0);
            if made.display.is_null()
                || (angle.initialize)(made.display, &mut major, &mut minor) == 0
                || (angle.choose_config)(
                    made.display,
                    CONFIG.as_ptr(),
                    &mut made.config,
                    1,
                    &mut found,
                ) == 0
                || found == 0
            {
                return Err(failed("no EGL display"));
            }
            (angle.bind_api)(EGL_OPENGL_ES_API);
            made.context =
                (angle.create_context)(made.display, made.config, none, CONTEXT.as_ptr());
            match made.context.is_null() {
                true => Err(failed("no OpenGL ES 3 context")),
                false => Ok(made),
            }
        }
    }

    /// Draws into `surface` from now on.
    fn draw_into(&self, surface: Handle) -> bool {
        // SAFETY: a surface of this display, on the thread that owns the context.
        unsafe { (self.angle.make_current)(self.display, surface, surface, self.context) != 0 }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        let none = std::ptr::null_mut();
        // SAFETY: made by `new` on this thread; `terminate` frees the context and every surface.
        unsafe {
            if !self.display.is_null() {
                (self.angle.make_current)(self.display, none, none, none);
                (self.angle.terminate)(self.display);
            }
            (self.angle.release_device)(self.device);
        }
    }
}

/// The textures of one picture size, each with the surface ANGLE draws it through.
struct Size {
    ring: Arc<CardRing>,
    surfaces: Vec<Handle>,
    _textures: Vec<ID3D11Texture2D>,
}

pub(super) struct Card {
    size: Option<Size>,
    /// Older sizes and the fence's value when each was left: freed once the app has let go of them.
    left: Vec<(Size, u64)>,
    device: ID3D11Device,
    queue: ID3D11DeviceContext4,
    fence: ID3D11Fence,
    value: u64,
    context: Context,
}

/// Textures come in steps of this many pixels a side.
const STEP: u32 = 256;

/// The textures a frame of `size` wants when there are ones of `room` (0 × 0: none): the same while it
/// fits, larger when it outgrew them (never smaller the other way: a window made wider, then higher,
/// asks once for each), and just its own size when they are over six times what it needs.
fn wanted(room: (u32, u32), size: (u32, u32)) -> (u32, u32) {
    let area = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
    let own = (size.0.next_multiple_of(STEP), size.1.next_multiple_of(STEP));
    let grown = (own.0.max(room.0), own.1.max(room.1));
    match area(grown) <= area(own) * 6 {
        true => grown,
        false => own,
    }
}

impl Card {
    /// The whole way up, on the thread that will render. An error: this PC takes the software way.
    pub fn open() -> Result<Card> {
        let angle = angle().ok_or_else(|| failed("no ANGLE beside the program"))?;
        let adapter = adapter()?;
        let (mut device, mut queue) = (None, None);
        let mut level = D3D_FEATURE_LEVEL::default();
        let levels = [
            D3D_FEATURE_LEVEL_12_1,
            D3D_FEATURE_LEVEL_12_0,
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
        ];
        // SAFETY: plain Direct3D calls with valid out-pointers, results checked.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut level),
                Some(&mut queue),
            )?;
            // No Direct3D 12 here, as in a virtual machine: the processor draws the window, and would
            // read every frame back, 113 MB more than the software way for nothing. A card of level 12
            // has it; an older one is asked, with no device wanted (80 ms, so not everyone is).
            if level.0 < D3D_FEATURE_LEVEL_12_0.0 {
                let none: *mut Option<ID3D12Device> = std::ptr::null_mut();
                D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, none)?;
            }
            let device = device.ok_or_else(|| failed("no Direct3D 11 device"))?;
            let queue = queue
                .ok_or_else(|| failed("no Direct3D 11 context"))?
                .cast::<ID3D11DeviceContext4>()?;
            // (mpv's decoder uses the same context from its own thread)
            let _ = queue
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let mut fence: Option<ID3D11Fence> = None;
            (device.cast::<ID3D11Device5>()?).CreateFence(
                0,
                D3D11_FENCE_FLAG_SHARED,
                &mut fence,
            )?;
            let mut card = Card {
                size: None,
                left: Vec::new(),
                context: Context::new(angle, &device)?,
                device,
                queue,
                fence: fence.ok_or_else(|| failed("no fence"))?,
                value: 0,
            };
            // (the textures are where drivers differ: tried now, while there is a way back; mpv needs
            // the context current besides)
            card.fit(64, 64)?;
            Ok(card)
        }
    }

    /// mpv's OpenGL render context on this card.
    pub fn render_context(
        &self,
        api: &ffi::VideoApi,
        handle: *mut ffi::mpv_handle,
    ) -> std::result::Result<*mut ffi::mpv_render_context, c_int> {
        #[repr(C)]
        struct Init {
            address: unsafe extern "C" fn(Handle, *const c_char) -> Handle,
            data: Handle,
        }
        let mut init = Init {
            address,
            data: std::ptr::null_mut(),
        };
        let mut params = [
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_API_TYPE,
                data: c"opengl".as_ptr() as Handle,
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_OPENGL_INIT,
                data: (&raw mut init).cast(),
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        let mut ctx = std::ptr::null_mut();
        // SAFETY: `params` is INVALID-ended and outlives the call; the OpenGL context is current here,
        // where every later use of `ctx` is too.
        let r = unsafe { (api.render_create)(&mut ctx, handle, params.as_mut_ptr()) };
        match r < 0 || ctx.is_null() {
            true => Err(r),
            false => Ok(ctx),
        }
    }

    fn texture(&self, width: u32, height: u32) -> Result<ID3D11Texture2D> {
        let shared = D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0;
        let mut made = None;
        // SAFETY: a valid description and out-pointer.
        unsafe {
            self.device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: width,
                    Height: height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: shared as u32,
                },
                None,
                Some(&mut made),
            )?;
        }
        made.ok_or_else(|| failed("no texture"))
    }

    /// Textures `width × height` fits into: the ones there are, unless it outgrew them or needs less
    /// than a quarter. A window being resized asks for another size every frame, and NVIDIA's driver keeps
    /// the memory of textures two devices shared (2-3 MB a resize, never given back, 2026-12-24).
    fn fit(&mut self, width: u32, height: u32) -> Result<()> {
        let room = (self.size.as_ref()).map_or((0, 0), |s| (s.ring.width, s.ring.height));
        let (width, height) = wanted(room, (width, height));
        if room == (width, height) {
            return Ok(());
        }
        let access = DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0;
        let (mut textures, mut surfaces) = (Vec::new(), Vec::new());
        let mut handles = [0; CardRing::LEN];
        let c = &self.context;
        for h in &mut handles {
            let t = self.texture(width, height)?;
            // SAFETY: a texture made to be shared (the handle is closed by the ring's drop) and to be
            // drawn into, of the device ANGLE was given.
            let surface = unsafe {
                *h = (t
                    .cast::<IDXGIResource1>()?
                    .CreateSharedHandle(None, access, None)?)
                .0 as isize;
                (c.angle.texture_surface)(
                    c.display,
                    EGL_D3D_TEXTURE_ANGLE,
                    t.as_raw(),
                    c.config,
                    [EGL_NONE].as_ptr(),
                )
            };
            if surface.is_null() {
                return Err(failed("ANGLE cannot draw into the texture"));
            }
            surfaces.push(surface);
            textures.push(t);
        }
        // SAFETY: a fence made to be shared.
        let fence = unsafe { self.fence.CreateSharedHandle(None, GENERIC_ALL, None)? }.0 as isize;
        if !c.draw_into(surfaces[0]) {
            return Err(failed("ANGLE does not draw"));
        }
        self.left.extend(self.size.take().map(|s| (s, self.value)));
        self.size = Some(Size {
            ring: Arc::new(CardRing::new(width, height, handles, fence)),
            surfaces,
            _textures: textures,
        });
        Ok(())
    }

    /// Frees the sizes the app has no frame of any more, a few frames later (`all`: now).
    fn sweep(&mut self, all: bool) {
        let mut i = 0;
        while i < self.left.len() {
            let (s, since) = &self.left[i];
            if all || (Arc::strong_count(&s.ring) == 1 && self.value > since + SETTLED) {
                for s in &s.surfaces {
                    // SAFETY: made by `fit` on this display; another surface is current.
                    unsafe { (self.context.angle.destroy_surface)(self.context.display, *s) };
                }
                drop(self.left.swap_remove(i));
            } else {
                i += 1;
            }
        }
    }

    /// mpv's current frame drawn at `width × height` into `into`: on the card, or read back into its
    /// bytes. `false`: mpv or the card refused.
    pub fn render(
        &mut self,
        api: &ffi::VideoApi,
        ctx: *mut ffi::mpv_render_context,
        (width, height): (u32, u32),
        read_back: bool,
        into: &mut Frame,
    ) -> bool {
        if self.fit(width, height).is_err() {
            return false;
        }
        self.sweep(false);
        let Some(size) = &self.size else { return false };
        let slot = size.ring.next();
        if !self.context.draw_into(size.surfaces[slot]) {
            return false;
        }
        #[repr(C)]
        struct Target {
            framebuffer: c_int,
            width: c_int,
            height: c_int,
            format: c_int,
        }
        let mut target = Target {
            framebuffer: 0,
            width: width as c_int,
            height: height as c_int,
            format: 0,
        };
        let mut params = [
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_OPENGL_FBO,
                data: (&raw mut target).cast(),
            },
            ffi::mpv_render_param {
                kind: ffi::RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];
        let angle = self.context.angle;
        // SAFETY: the context is current on the slot's surface; the rows are read into a buffer
        // `reserve` made large enough. ANGLE hands its commands to our device's one queue at the flush,
        // so the fence signalled after it is reached when the picture is finished.
        unsafe {
            if (api.render)(ctx, params.as_mut_ptr()) < 0 {
                return false;
            }
            into.card = None;
            if read_back {
                into.reserve(width, height);
                (angle.pixel_store)(GL_PACK_ROW_LENGTH, (into.stride / 4) as i32);
                (angle.read_pixels)(
                    0,
                    0,
                    width as i32,
                    height as i32,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    into.data.as_mut_ptr().cast(),
                );
                return true;
            }
            (angle.flush)();
            self.value += 1;
            if self.queue.Signal(&self.fence, self.value).is_err() {
                return false;
            }
            self.queue.Flush();
        }
        into.width = width;
        into.height = height;
        into.data = Vec::new();
        into.card = Some(CardFrame {
            ring: size.ring.clone(),
            slot,
            value: self.value,
        });
        true
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        self.left.extend(self.size.take().map(|s| (s, self.value)));
        self.sweep(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The driver keeps what is made anew: a window dragged from small to large and back a hundred times
    /// makes a handful of textures, not one set a frame.
    #[test]
    fn resizing_makes_textures_in_steps_and_gives_large_ones_back() {
        let (mut room, mut made) = ((0, 0), 0);
        for i in 0..6000u32 {
            let size = (700 + (i * 13) % 900, 400 + (i * 17) % 500);
            let next = wanted(room, size);
            assert!(next.0 >= size.0 && next.1 >= size.1);
            made += u32::from(next != room);
            room = next;
        }
        assert!(made <= 8, "{made} sets of textures");
        let small = wanted((3840, 2304), (640, 360));
        assert_eq!(
            small,
            (768, 512),
            "no full-screen textures for a small card"
        );
        assert_eq!(wanted((2048, 1280), (1920, 1080)), (2048, 1280));
        assert_eq!(wanted((2048, 1024), (1920, 1080)), (2048, 1280), "too low");
    }
}
