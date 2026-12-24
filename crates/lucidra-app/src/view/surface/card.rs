// SPDX-License-Identifier: GPL-3.0-or-later
//! The film's textures as the player leaves them on the graphics card (ADR 0029, Windows), opened on the
//! window's own device, Direct3D 11 or 12: nothing is uploaded.
use std::sync::Arc;

use iced::wgpu;
use iced::wgpu::hal::api::{Dx12, Gles as Dx11};
use iced::wgpu::hal::dx11;
use lucidra_player::video::{CardFrame, CardRing};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device1, ID3D11Device5, ID3D11DeviceContext4, ID3D11Fence, ID3D11Texture2D,
};
use windows::Win32::Graphics::Direct3D12::{ID3D12Fence, ID3D12Resource};
use windows::core::Interface as _;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The player's fence, on the window's device.
enum Fence {
    Eleven(ID3D11Fence),
    Twelve(ID3D12Fence),
}

/// One ring, opened.
pub(super) struct Opened {
    pub textures: Vec<wgpu::Texture>,
    fence: Fence,
    /// (last: the player frees its side when this is gone)
    ring: Arc<CardRing>,
}

fn handle(h: isize) -> HANDLE {
    HANDLE(h as *mut std::ffi::c_void)
}

/// As the player made them: one picture, sampled only.
fn description(ring: &CardRing) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("lucidra film on the card"),
        size: wgpu::Extent3d {
            width: ring.width,
            height: ring.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }
}

/// # Safety
/// The ring's handles are open (the caller holds it).
unsafe fn eleven(device: &wgpu::Device, ring: &CardRing) -> Option<(Vec<wgpu::Texture>, Fence)> {
    let of = description(ring);
    // SAFETY: the caller's; the textures are described to wgpu as they were made.
    unsafe {
        let d3d = device.as_hal::<Dx11>()?.raw().clone();
        let mut fence: Option<ID3D11Fence> = None;
        (d3d.cast::<ID3D11Device5>().ok()?)
            .OpenSharedFence(handle(ring.fence), &mut fence)
            .ok()?;
        let opener = d3d.cast::<ID3D11Device1>().ok()?;
        let mut textures = Vec::new();
        for h in ring.textures {
            let t: ID3D11Texture2D = opener.OpenSharedResource1(handle(h)).ok()?;
            let t = dx11::Texture::from_raw(t, FORMAT, of.size);
            textures.push(device.create_texture_from_hal::<Dx11>(t, &of));
        }
        Some((textures, Fence::Eleven(fence?)))
    }
}

/// # Safety
/// As [`eleven`].
unsafe fn twelve(device: &wgpu::Device, ring: &CardRing) -> Option<(Vec<wgpu::Texture>, Fence)> {
    let of = description(ring);
    // SAFETY: as `eleven`.
    unsafe {
        let d3d = device.as_hal::<Dx12>()?.raw_device().clone();
        let mut fence: Option<ID3D12Fence> = None;
        d3d.OpenSharedHandle(handle(ring.fence), &mut fence).ok()?;
        let mut textures = Vec::new();
        for h in ring.textures {
            let mut t: Option<ID3D12Resource> = None;
            d3d.OpenSharedHandle(handle(h), &mut t).ok()?;
            let t = <Dx12 as wgpu::hal::Api>::Device::texture_from_raw(
                t?,
                FORMAT,
                of.dimension,
                of.size,
                1,
                1,
            );
            textures.push(device.create_texture_from_hal::<Dx12>(t, &of));
        }
        Some((textures, Fence::Twelve(fence?)))
    }
}

impl Opened {
    pub fn is(&self, ring: &CardRing) -> bool {
        self.ring.id == ring.id
    }

    /// `None`: this window is drawn by neither Direct3D, or by another card than the player's.
    pub fn new(device: &wgpu::Device, ring: &Arc<CardRing>) -> Option<Opened> {
        // SAFETY: the handles are open while the ring lives, which `Opened` keeps; a handle of another
        // adapter is refused with an error.
        let (textures, fence) = unsafe { eleven(device, ring).or_else(|| twelve(device, ring)) }?;
        Some(Opened {
            textures,
            fence,
            ring: ring.clone(),
        })
    }

    /// What is drawn after this waits, on the card, until the player has finished the frame.
    pub fn wait(&self, queue: &wgpu::Queue, frame: &CardFrame) -> bool {
        // SAFETY: the fence is of this queue's device; the player signals the value after its copy, and
        // has handed that to the card before it published the frame.
        unsafe {
            match &self.fence {
                Fence::Eleven(fence) => queue.as_hal::<Dx11>().is_some_and(|q| {
                    q.context()
                        .cast::<ID3D11DeviceContext4>()
                        .is_ok_and(|c| c.Wait(fence, frame.value).is_ok())
                }),
                Fence::Twelve(fence) => queue
                    .as_hal::<Dx12>()
                    .is_some_and(|q| q.as_raw().Wait(fence, frame.value).is_ok()),
            }
        }
    }
}
