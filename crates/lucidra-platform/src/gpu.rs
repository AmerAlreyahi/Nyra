// SPDX-License-Identifier: GPL-3.0-or-later
//! Which graphics API wgpu opens (`WGPU_BACKEND`, read by iced when it makes the renderer).
//!
//! wgpu's default opens every API it finds: on Windows both the DX12 and the Vulkan driver load
//! (docs/perf.md, "First real-hardware numbers, Windows 11": 600 ms / 176 MB against 360 ms /
//! 152 MB for Vulkan alone). Opening one saves both.

/// The backend to ask for when the user has not (`user`: their `WGPU_BACKEND`): Direct3D 11 on Windows,
/// which Nyra adds to wgpu in the place of OpenGL (ADR 0030: 70 MB less than Direct3D 12 and a third less
/// time to the window; `dx12` still works); elsewhere wgpu's own choice (`None`).
pub fn backend(user: Option<&std::ffi::OsStr>, windows: bool) -> Option<&'static str> {
    if user.is_some() || !windows {
        return None;
    }
    Some("gl")
}

/// Sets `WGPU_BACKEND` as [`backend`] says. Call before any other thread exists.
pub fn prefer_backend() {
    if let Some(b) = backend(std::env::var_os("WGPU_BACKEND").as_deref(), cfg!(windows)) {
        // SAFETY: called first thing in `main`, before any thread exists (iced reads it later).
        unsafe { std::env::set_var("WGPU_BACKEND", b) };
    }
}

/// The GPU to ask for when the user has not (`user`: their `WGPU_POWER_PREF`). iced asks for the
/// high-performance GPU by default, which wakes a laptop's discrete GPU for a photo viewer
/// (docs/research/2026-12-22-glass-gpu-study.md). The power-saving one on a laptop or while the
/// OS battery saver is on; a desktop keeps the fast one (its screens hang on the discrete card, and
/// drawing on another GPU would add a copy between them). Owner, 2026-12-22.
pub fn power(user: Option<&std::ffi::OsStr>, laptop: bool, os_saver: bool) -> Option<&'static str> {
    if user.is_some() || !(laptop || os_saver) {
        return None;
    }
    Some("low")
}

/// Sets `WGPU_POWER_PREF` as [`power`] says. Call before any other thread exists.
// ponytail: start-up facts only (battery, the OS saver); Saver mode switched On by hand in
// Settings takes effect at the next start, as iced picks its adapter once.
pub fn prefer_power() {
    let laptop = crate::power::has_battery() == Some(true);
    let os_saver = crate::power::now() == Some(true);
    if let Some(p) = power(
        std::env::var_os("WGPU_POWER_PREF").as_deref(),
        laptop,
        os_saver,
    ) {
        // SAFETY: called first thing in `main`, before any thread exists (iced reads it later).
        unsafe { std::env::set_var("WGPU_POWER_PREF", p) };
    }
}

/// Wakes the graphics cards for DX12 on threads of their own, before the window is made. Making a
/// device is most of the time to the first picture (the driver loads: ~190 ms on an RTX 3090, and
/// wgpu makes one for every adapter, one after another, before it picks). D3D12 has ONE device per
/// adapter in a process, so when wgpu asks for it later it is there, or on its way: the time the app
/// spends on its settings and its window is no longer added to it, and the adapters no longer to
/// each other (owner 2026-12-23: "look how rustyfiles opens in fraction of second").
#[cfg(windows)]
pub fn wake() {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::{D3D12CreateDevice, ID3D12Device};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    // (another API was asked for: nothing of DX12 is loaded for it)
    if std::env::var("WGPU_BACKEND").is_ok_and(|b| !b.eq_ignore_ascii_case("dx12")) {
        return;
    }
    let wake = |n: u32| {
        move || {
            // SAFETY: plain COM calls with owned arguments; every failure is a value, and means only
            // that wgpu does the work itself as before.
            unsafe {
                let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
                    return;
                };
                let Ok(adapter) = factory.EnumAdapters1(n) else {
                    return;
                };
                let mut device: Option<ID3D12Device> = None;
                let made = D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device);
                if made.is_ok() {
                    // (held until wgpu has its own hold on it: the last one going would undo it)
                    std::thread::sleep(HELD);
                }
            }
        }
    };
    // (a laptop has two and the software one; wgpu looks at each)
    for n in 0..4 {
        let _ = std::thread::Builder::new()
            .name("gpu wake".into())
            .spawn(wake(n));
    }
}

/// How long the woken devices are kept for wgpu to find.
#[cfg(windows)]
const HELD: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(not(windows))]
pub fn wake() {}

#[cfg(test)]
#[path = "gpu_tests.rs"]
mod tests;
