// SPDX-License-Identifier: GPL-3.0-or-later
//! Pixels become an image handle here, and nowhere else (FIX-OPEN-LAG, AC-OL-2).
//!
//! A handle made from pixels is a texture the renderer uploads the first time it is drawn or
//! allocated. A picture of 2 MB or more goes to iced's upload worker, which holds the device while
//! each one reaches the GPU, so every frame drawn meanwhile waits for it (measured: 8.7 ms frames
//! become 35 ms for as long as five screen-sized pictures upload). So the moment a handle is made
//! and sent is a decision, and the Viewer's upload scheduler (`lucidra-app`, `viewer::upload`)
//! makes it: no upload while a page opens or a photo slides. `clippy.toml` forbids
//! `Handle::from_rgba` everywhere else, so a new picture cannot skip the scheduler by accident.
use iced::widget::image::Handle;

/// `pixels` (straight RGBA, `width × height × 4` bytes) as a handle: the one call of
/// `Handle::from_rgba` the workspace allows.
#[allow(
    clippy::disallowed_methods,
    reason = "the one place pixels become a handle (AC-OL-2)"
)]
pub fn handle(width: u32, height: u32, pixels: impl Into<Vec<u8>>) -> Handle {
    Handle::from_rgba(width, height, pixels.into())
}
