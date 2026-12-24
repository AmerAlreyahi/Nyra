// SPDX-License-Identifier: GPL-3.0-or-later
//! The shaders the app brings compiled (ADR 0030). A program of its own: every shader made in it is
//! collected.
#![cfg(windows)]
use std::collections::BTreeSet;

use iced::wgpu;
use iced::wgpu::hal::dx11;
use lucidra_app::direct3d::{SHADERS, film_pipeline};
use lucidra_kit::testing::gpu;

/// Every shader the app draws with is in `shaders.bin`: one that is not is compiled at every start,
/// before the window opens. After a change to a shader, on Windows:
/// `LUCIDRA_UPDATE_SHADERS=1 cargo test -p lucidra-app --test shaders_ahead`.
#[test]
fn shaders_ahead() {
    dx11::collect();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::GL,
        ..Default::default()
    });
    let adapter = gpu::block_on(instance.request_adapter(&Default::default())).expect("adapter");
    let (device, queue) =
        gpu::block_on(adapter.request_device(&Default::default())).expect("device");
    let format = wgpu::TextureFormat::Bgra8Unorm; // (the window's)
    film_pipeline(&device, &queue, format);
    assert!(lucidra_kit::glass::gpu::make(&device, format), "no glass");
    // (the text's comes with the first text)
    let cache = cryoglyph::Cache::new(&device);
    let mut atlas = cryoglyph::TextAtlas::with_color_mode(
        &device,
        &queue,
        &cache,
        format,
        cryoglyph::ColorMode::Web,
    );
    cryoglyph::TextRenderer::new(&mut atlas, &device, Default::default(), None);
    iced_wgpu::Engine::new(
        &adapter,
        device,
        queue,
        format,
        Some(iced_wgpu::graphics::Antialiasing::MSAAx4),
        iced_wgpu::graphics::Shell::headless(),
    );
    let made = dx11::collected();
    let keys = |f: &[u8]| dx11::shaders(f).map(|s| s.0).collect::<BTreeSet<_>>();
    assert!(
        keys(&made).len() >= 15,
        "only {} shaders",
        keys(&made).len()
    );
    if std::env::var("LUCIDRA_UPDATE_SHADERS").is_ok_and(|v| v == "1") {
        let to = std::env::var("LUCIDRA_SHADERS_TO").unwrap_or_else(|_| {
            concat!(env!("CARGO_MANIFEST_DIR"), "/src/direct3d/shaders.bin").into()
        });
        std::fs::write(to, &made).expect("written");
        return;
    }
    assert_eq!(keys(SHADERS), keys(&made), "shaders.bin is out of date");
}
