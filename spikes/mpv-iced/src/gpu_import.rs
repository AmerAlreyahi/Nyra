//! Zero-copy import of an `mpv_engine::ExportedFrame` into iced's **wgpu 27** device.
//!
//! `mpv-engine` 0.2.1 ships this import only behind its `wgpu` feature, which is locked to
//! wgpu 30; iced 0.14 renders with wgpu 27, and two wgpu majors cannot share a device. These
//! functions port `mpv-engine`'s `src/export/wgpu_{linux,windows,macos}.rs` (MIT OR Apache-2.0,
//! github.com/ophymx/mpv-engine @ 0.2.1) to wgpu-hal 27, with one difference forced by the
//! crate boundary: the frame's pool buffer cannot be moved into wgpu's drop callback from
//! outside the crate, so the caller keeps the `ExportedFrame` alive (see `video.rs`, which holds
//! the last few frames) instead of handing ownership to wgpu.

use mpv_engine::ExportedFrame;

/// Name of the wgpu backend `device` runs on (only backends this build can import into).
pub fn backend_name(device: &wgpu::Device) -> &'static str {
    #[cfg(target_os = "linux")]
    // SAFETY: read-only probe of the hal device; the guard is dropped immediately.
    if unsafe { device.as_hal::<wgpu_hal::api::Vulkan>() }.is_some() {
        return "vulkan";
    }
    #[cfg(target_os = "windows")]
    // SAFETY: as above.
    if unsafe { device.as_hal::<wgpu_hal::api::Dx12>() }.is_some() {
        return "dx12";
    }
    #[cfg(target_os = "macos")]
    // SAFETY: as above.
    if unsafe { device.as_hal::<wgpu_hal::api::Metal>() }.is_some() {
        return "metal";
    }
    let _ = device;
    "other (not importable: GL / Vulkan-on-Windows / …)"
}

/// The descriptor every imported frame is registered with on the wgpu side.
fn texture_desc(width: u32, height: u32) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("mpv-exported-frame"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    }
}

/// Wrap `frame` as a `Bgra8Unorm` texture on `device`. The caller must keep `frame` alive
/// until the GPU is done with the returned texture.
#[cfg(target_os = "linux")]
pub fn import(frame: &ExportedFrame, device: &wgpu::Device) -> Result<wgpu::Texture, String> {
    use ash::vk;
    use std::os::fd::IntoRawFd;

    const FOURCC_AR24: u32 = u32::from_le_bytes(*b"AR24");
    const FOURCC_XR24: u32 = u32::from_le_bytes(*b"XR24");

    let (width, height) = (frame.width(), frame.height());
    let fourcc = frame.fourcc();
    if fourcc != FOURCC_AR24 && fourcc != FOURCC_XR24 {
        return Err(format!("unsupported DRM fourcc {fourcc:#010x}"));
    }
    let fd = frame
        .dma_buf_fd()
        .try_clone_to_owned()
        .map_err(|e| format!("dup dmabuf fd: {e}"))?;
    let stride = u64::from(frame.stride());
    let modifier = frame.modifier();

    let hal_desc = wgpu_hal::TextureDescriptor {
        label: Some("mpv-exported-frame"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage: wgpu::TextureUses::RESOURCE | wgpu::TextureUses::COPY_SRC,
        memory_flags: wgpu_hal::MemoryFlags::empty(),
        view_formats: vec![],
    };

    let hal_texture = {
        // SAFETY: read-only access to the hal device; dropped before create_texture_from_hal.
        let Some(hal_device) = (unsafe { device.as_hal::<wgpu_hal::api::Vulkan>() }) else {
            return Err("wgpu device is not on the Vulkan backend".into());
        };
        // wgpu-hal 27 enables VK_KHR_external_memory_fd / VK_EXT_external_memory_dma_buf /
        // VK_EXT_image_drm_format_modifier whenever the driver has them (iced requests no
        // features, and needs none for this). If they are missing, the calls below fail.
        let raw_device = hal_device.raw_device().clone();
        let phys = hal_device.raw_physical_device();
        let instance = hal_device.shared_instance().raw_instance();
        let ext_fd = ash::khr::external_memory_fd::Device::new(instance, &raw_device);

        let mut ext_img = vk::ExternalMemoryImageCreateInfo::default()
            .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        let plane = vk::SubresourceLayout {
            offset: 0,
            row_pitch: stride,
            size: 0,
            array_pitch: 0,
            depth_pitch: 0,
        };
        let mut drm = vk::ImageDrmFormatModifierExplicitCreateInfoEXT::default()
            .drm_format_modifier(modifier)
            .plane_layouts(core::slice::from_ref(&plane));
        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::B8G8R8A8_UNORM)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut ext_img)
            .push_next(&mut drm);
        // SAFETY: valid create-info; destroyed on every error path and by the drop callback.
        let image = unsafe { raw_device.create_image(&image_info, None) }
            .map_err(|e| format!("vkCreateImage (dmabuf): {e}"))?;
        // SAFETY: `image` is a live image of this device.
        let reqs = unsafe { raw_device.get_image_memory_requirements(image) };

        let fd_raw = fd.into_raw_fd();
        let cleanup = |close_fd: bool| unsafe {
            if close_fd {
                libc::close(fd_raw);
            }
            raw_device.destroy_image(image, None);
        };

        let mut fd_props = vk::MemoryFdPropertiesKHR::default();
        // SAFETY: fd_raw is an open dmabuf fd.
        if let Err(e) = unsafe {
            ext_fd.get_memory_fd_properties(
                vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
                fd_raw,
                &mut fd_props,
            )
        } {
            cleanup(true);
            return Err(format!("vkGetMemoryFdPropertiesKHR: {e}"));
        }
        // SAFETY: plain query on a valid physical device.
        let mem_props = unsafe { instance.get_physical_device_memory_properties(phys) };
        let type_bits = reqs.memory_type_bits & fd_props.memory_type_bits;
        let Some(mem_type) = (0..mem_props.memory_type_count).find(|i| type_bits & (1 << i) != 0)
        else {
            cleanup(true);
            return Err("no Vulkan memory type accepts this dmabuf".into());
        };
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let mut import = vk::ImportMemoryFdInfoKHR::default()
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
            .fd(fd_raw);
        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(reqs.size)
            .memory_type_index(mem_type)
            .push_next(&mut import)
            .push_next(&mut dedicated);
        // SAFETY: dedicated import allocation; Vulkan owns fd_raw only on success.
        let memory = match unsafe { raw_device.allocate_memory(&alloc_info, None) } {
            Ok(m) => m,
            Err(e) => {
                cleanup(true);
                return Err(format!("vkAllocateMemory (import dmabuf): {e}"));
            }
        };
        // SAFETY: memory was allocated for this image.
        if let Err(e) = unsafe { raw_device.bind_image_memory(image, memory, 0) } {
            unsafe { raw_device.free_memory(memory, None) };
            cleanup(false);
            return Err(format!("vkBindImageMemory (dmabuf): {e}"));
        }
        let cb_device = raw_device.clone();
        // With a drop callback, wgpu-hal 27 destroys neither the image nor the memory: we do,
        // once wgpu has retired every submission using the texture.
        let drop_cb: wgpu_hal::DropCallback = Box::new(move || unsafe {
            cb_device.destroy_image(image, None);
            cb_device.free_memory(memory, None);
        });
        // SAFETY: image matches hal_desc and is bound to memory that outlives it (callback).
        unsafe { hal_device.texture_from_raw(image, &hal_desc, Some(drop_cb)) }
    };
    // SAFETY: hal texture and descriptor agree; content was rendered + glFinish'd by mpv-engine
    // before publish. wgpu-core treats from-hal textures as initialised.
    Ok(unsafe {
        device.create_texture_from_hal::<wgpu_hal::api::Vulkan>(
            hal_texture,
            &texture_desc(width, height),
        )
    })
}

#[cfg(target_os = "windows")]
pub fn import(frame: &ExportedFrame, device: &wgpu::Device) -> Result<wgpu::Texture, String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

    let (width, height) = (frame.width(), frame.height());
    let handle = HANDLE(frame.shared_handle());
    let resource = {
        // SAFETY: read-only access to the hal device; dropped before create_texture_from_hal.
        let Some(hal_device) = (unsafe { device.as_hal::<wgpu_hal::api::Dx12>() }) else {
            return Err("wgpu device is not on the DX12 backend (set WGPU_BACKEND=dx12)".into());
        };
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: live shared NT handle to a D3D11 texture; OpenSharedHandle duplicates it.
        unsafe {
            hal_device
                .raw_device()
                .OpenSharedHandle(handle, &mut resource)
        }
        .map_err(|e| format!("ID3D12Device::OpenSharedHandle: {e}"))?;
        resource.ok_or_else(|| "OpenSharedHandle returned no resource".to_string())?
    };
    // SAFETY: resource is a 2D, 1-mip, 1-sample BGRA8 texture rendered before publish.
    let hal_texture = unsafe {
        wgpu_hal::dx12::Device::texture_from_raw(
            resource,
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureDimension::D2,
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            1,
            1,
        )
    };
    // SAFETY: hal texture and descriptor agree.
    Ok(unsafe {
        device.create_texture_from_hal::<wgpu_hal::api::Dx12>(
            hal_texture,
            &texture_desc(width, height),
        )
    })
}

#[cfg(target_os = "macos")]
#[allow(unexpected_cfgs)] // objc 0.2's msg_send! checks a `cargo-clippy` feature
pub fn import(frame: &ExportedFrame, device: &wgpu::Device) -> Result<wgpu::Texture, String> {
    use metal::foreign_types::ForeignType;
    use metal::objc::{msg_send, sel, sel_impl};

    let (width, height) = (frame.width(), frame.height());
    let raw_device: metal::Device = {
        // SAFETY: read-only access; guard dropped before any other wgpu call.
        let Some(hal_device) = (unsafe { device.as_hal::<wgpu_hal::api::Metal>() }) else {
            return Err("wgpu device is not on the Metal backend".into());
        };
        hal_device.raw_device().lock().clone()
    };
    let desc = metal::TextureDescriptor::new();
    desc.set_texture_type(metal::MTLTextureType::D2);
    desc.set_pixel_format(metal::MTLPixelFormat::BGRA8Unorm);
    desc.set_width(u64::from(width));
    desc.set_height(u64::from(height));
    desc.set_mipmap_level_count(1);
    desc.set_usage(metal::MTLTextureUsage::ShaderRead);
    desc.set_storage_mode(if raw_device.has_unified_memory() {
        metal::MTLStorageMode::Shared
    } else {
        metal::MTLStorageMode::Managed
    });
    let surface = frame.io_surface();
    // SAFETY: `surface` is a live IOSurfaceRef while `frame` lives; the texture retains it.
    let raw: *mut metal::MTLTexture = unsafe {
        msg_send![raw_device.as_ref(), newTextureWithDescriptor: desc.as_ref() iosurface: surface plane: 0u64]
    };
    if raw.is_null() {
        return Err(format!(
            "newTextureWithDescriptor:iosurface:plane: failed for {width}x{height}"
        ));
    }
    // SAFETY: `new…` returns a +1 retained texture; Texture takes that reference.
    let texture = unsafe { metal::Texture::from_ptr(raw) };
    // SAFETY: matches the descriptor below.
    let hal_texture = unsafe {
        wgpu_hal::metal::Device::texture_from_raw(
            texture,
            wgpu::TextureFormat::Bgra8Unorm,
            metal::MTLTextureType::D2,
            1,
            1,
            wgpu_hal::CopyExtent {
                width,
                height,
                depth: 1,
            },
        )
    };
    // SAFETY: hal texture and descriptor agree.
    Ok(unsafe {
        device.create_texture_from_hal::<wgpu_hal::api::Metal>(
            hal_texture,
            &texture_desc(width, height),
        )
    })
}
