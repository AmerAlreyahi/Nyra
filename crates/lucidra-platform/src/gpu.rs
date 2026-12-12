// SPDX-License-Identifier: GPL-3.0-or-later
//! Which graphics API wgpu opens (`WGPU_BACKEND`, read by iced when it makes the renderer).
//!
//! wgpu's default opens every API it finds: on Windows both the DX12 and the Vulkan driver load
//! (docs/perf.md, "First real-hardware numbers, Windows 11": 600 ms / 176 MB against 360 ms /
//! 152 MB for Vulkan alone). Opening one halves that.

/// The backend to ask for when the user has not (`user`: their `WGPU_BACKEND`): Windows → Vulkan
/// when its loader is installed (the GPU drivers bring it; fastest start), else DX12 (always
/// there); elsewhere wgpu's own choice (`None`).
// ponytail: a Vulkan loader without a working driver leaves iced on its CPU renderer; try DX12
// then if that is ever reported.
pub fn backend(
    user: Option<&std::ffi::OsStr>,
    windows: bool,
    vulkan_loader: bool,
) -> Option<&'static str> {
    if user.is_some() || !windows {
        return None;
    }
    Some(if vulkan_loader { "vulkan" } else { "dx12" })
}

/// Sets `WGPU_BACKEND` as [`backend`] says. Call before any other thread exists.
pub fn prefer_backend() {
    let loader = std::env::var_os("SystemRoot").is_some_and(|r| {
        std::path::Path::new(&r)
            .join(r"System32\vulkan-1.dll")
            .is_file()
    });
    if let Some(b) = backend(
        std::env::var_os("WGPU_BACKEND").as_deref(),
        cfg!(windows),
        loader,
    ) {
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
        assert_eq!(backend(None, true, true), Some("vulkan"));
        assert_eq!(backend(None, true, false), Some("dx12"));
        assert_eq!(backend(Some(OsStr::new("dx12")), true, true), None);
        assert_eq!(backend(None, false, true), None);
    }
}
