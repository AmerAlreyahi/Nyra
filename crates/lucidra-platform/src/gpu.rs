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

#[cfg(test)]
mod tests {
    use super::backend;
    use std::ffi::OsStr;

    #[test]
    fn windows_picks_one_api_the_user_can_override() {
        assert_eq!(backend(None, true), Some("dx12"));
        assert_eq!(backend(Some(OsStr::new("vulkan")), true), None);
        assert_eq!(backend(None, false), None);
    }
}
