// SPDX-License-Identifier: GPL-3.0-or-later
//! Which graphics API wgpu opens (`WGPU_BACKEND`, read by iced when it makes the renderer).
//!
//! wgpu's default opens every API it finds: on Windows both the DX12 and the Vulkan driver load
//! (docs/perf.md, "First real-hardware numbers, Windows 11": 600 ms / 176 MB against 360 ms /
//! 152 MB for Vulkan alone). Opening one saves both.

/// The backend to ask for when the user has not (`user`: their `WGPU_BACKEND`): DX12 on Windows
/// (always there on Windows 10/11, ~33 MB less RAM than Vulkan; owner, 2026-12-12); elsewhere
/// wgpu's own choice (`None`).
pub fn backend(user: Option<&std::ffi::OsStr>, windows: bool) -> Option<&'static str> {
    if user.is_some() || !windows {
        return None;
    }
    Some("dx12")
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

#[cfg(test)]
#[path = "gpu_tests.rs"]
mod tests;
