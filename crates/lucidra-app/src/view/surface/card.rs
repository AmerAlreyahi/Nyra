// SPDX-License-Identifier: GPL-3.0-or-later
//! The film's textures as the player leaves them on the graphics card (ADR 0029, Windows), opened on the
//! window's own Direct3D 12 device: nothing is uploaded.
use std::sync::Arc;

use iced::wgpu;
use iced::wgpu::hal::api::Dx12;
use lucidra_player::video::{CardFrame, CardRing};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D12::{ID3D12Fence, ID3D12Resource};

/// One ring, opened.
pub(super) struct Opened {
    pub textures: Vec<wgpu::Texture>,
    fence: ID3D12Fence,
    /// (last: the player frees its side when this is gone)
    ring: Arc<CardRing>,
}

impl Opened {
    pub fn is(&self, ring: &CardRing) -> bool {
        self.ring.id == ring.id
    }

    /// `None`: this window is not drawn by Direct3D 12, or by another card than the player's.
    pub fn new(device: &wgpu::Device, ring: &Arc<CardRing>) -> Option<Opened> {
        let handle = |h: isize| HANDLE(h as *mut std::ffi::c_void);
        let size = wgpu::Extent3d {
            width: ring.width,
            height: ring.height,
            depth_or_array_layers: 1,
        };
        // SAFETY: the handles are open while the ring lives (the caller holds it); a handle of another
        // adapter is refused with an error. The textures are described to wgpu as they were made.
        unsafe {
            let mut fence: Option<ID3D12Fence> = None;
            let mut raw = Vec::new();
            {
                let hal = device.as_hal::<Dx12>()?;
                let d3d = hal.raw_device();
                d3d.OpenSharedHandle(handle(ring.fence), &mut fence).ok()?;
                for h in ring.textures {
                    let mut t: Option<ID3D12Resource> = None;
                    d3d.OpenSharedHandle(handle(h), &mut t).ok()?;
                    raw.push(t?);
                }
            }
            let textures = raw.into_iter().map(|t| {
                let format = wgpu::TextureFormat::Rgba8Unorm;
                let t = <Dx12 as wgpu::hal::Api>::Device::texture_from_raw(
                    t,
                    format,
                    wgpu::TextureDimension::D2,
                    size,
                    1,
                    1,
                );
                device.create_texture_from_hal::<Dx12>(
                    t,
                    &wgpu::TextureDescriptor {
                        label: Some("lucidra film on the card"),
                        size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                )
            });
            Some(Opened {
                textures: textures.collect(),
                fence: fence?,
                ring: ring.clone(),
            })
        }
    }

    /// What is drawn after this waits, on the card, until the player has finished the frame.
    pub fn wait(&self, queue: &wgpu::Queue, frame: &CardFrame) -> bool {
        // SAFETY: the fence is of this queue's device; the player signals the value after its copy, and
        // has handed that to the card before it published the frame.
        unsafe {
            queue
                .as_hal::<Dx12>()
                .is_some_and(|q| q.as_raw().Wait(&self.fence, frame.value).is_ok())
        }
    }
}
