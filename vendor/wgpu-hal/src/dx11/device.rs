//! Making things.
use alloc::{collections::BTreeMap, ffi::CString, sync::Arc, vec::Vec};
use core::time::Duration;
use core::{cell::UnsafeCell, ptr::NonNull, sync::atomic::AtomicU64, sync::atomic::Ordering};

use windows::core::PCSTR;

use super::*;

pub struct Device {
    pub(super) shared: Arc<Shared>,
}

impl fmt::Debug for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("dx11::Device")
    }
}

impl Device {
    /// The Direct3D 11 device this window is drawn by.
    pub fn raw(&self) -> &ID3D11Device {
        &self.shared.device
    }

    fn view(
        &self,
        texture: &Texture,
        format: DXGI_FORMAT,
        desc: &crate::TextureViewDescriptor,
        sampled: bool,
        drawn: bool,
    ) -> windows::core::Result<TextureView> {
        let r = &desc.range;
        let layers = (r.array_layer_count)
            .unwrap_or(texture.size.depth_or_array_layers - r.base_array_layer);
        let mips = (r.mip_level_count).unwrap_or(texture.mips - r.base_mip_level);
        let array = desc.dimension == wgt::TextureViewDimension::D2Array;
        let multi = texture.samples > 1;
        let device = &self.shared.device;
        let mut view = TextureView {
            texture: texture.raw.clone(),
            subresource: r.base_mip_level + r.base_array_layer * texture.mips,
            format,
            sampled: None,
            target: None,
        };
        if sampled {
            let mut d = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ..Default::default()
            };
            match (multi, array || r.base_array_layer > 0) {
                (true, _) => d.ViewDimension = D3D_SRV_DIMENSION_TEXTURE2DMS,
                (false, true) => {
                    d.ViewDimension = D3D_SRV_DIMENSION_TEXTURE2DARRAY;
                    d.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_SRV {
                        MostDetailedMip: r.base_mip_level,
                        MipLevels: mips,
                        FirstArraySlice: r.base_array_layer,
                        ArraySize: layers,
                    };
                }
                (false, false) => {
                    d.ViewDimension = D3D_SRV_DIMENSION_TEXTURE2D;
                    d.Anonymous.Texture2D = D3D11_TEX2D_SRV {
                        MostDetailedMip: r.base_mip_level,
                        MipLevels: mips,
                    };
                }
            }
            unsafe {
                device.CreateShaderResourceView(&texture.raw, Some(&d), Some(&mut view.sampled))?
            };
        }
        if drawn {
            let mut d = D3D11_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ..Default::default()
            };
            match (multi, array || r.base_array_layer > 0) {
                (true, _) => d.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2DMS,
                (false, true) => {
                    d.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2DARRAY;
                    d.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_RTV {
                        MipSlice: r.base_mip_level,
                        FirstArraySlice: r.base_array_layer,
                        ArraySize: layers,
                    };
                }
                (false, false) => {
                    d.ViewDimension = D3D11_RTV_DIMENSION_TEXTURE2D;
                    d.Anonymous.Texture2D = D3D11_TEX2D_RTV {
                        MipSlice: r.base_mip_level,
                    };
                }
            }
            unsafe {
                device.CreateRenderTargetView(&texture.raw, Some(&d), Some(&mut view.target))?
            };
        }
        Ok(view)
    }
}

/// Zeroed bytes, as the system gives them: a photo's are written once, not twice.
fn memory(size: u64) -> DeviceResult<Arc<Memory>> {
    let size = (size as usize).max(1);
    let layout =
        core::alloc::Layout::array::<u8>(size).map_err(|_| crate::DeviceError::OutOfMemory)?;
    // SAFETY: a layout of at least one byte.
    let bytes = unsafe { alloc::alloc::alloc_zeroed(layout) };
    if bytes.is_null() {
        return Err(crate::DeviceError::OutOfMemory);
    }
    // SAFETY: `size` initialised bytes of the global allocator, in a `Vec<u8>`'s own layout.
    let v = unsafe { Vec::from_raw_parts(bytes, size, size) };
    Ok(Arc::new(Memory(UnsafeCell::new(v))))
}

/// The registers' letters.
fn letter(ty: &wgt::BindingType) -> usize {
    match ty {
        wgt::BindingType::Buffer {
            ty: wgt::BufferBindingType::Uniform,
            ..
        } => 0,
        wgt::BindingType::Sampler(_) => 2,
        _ => 1,
    }
}

impl crate::Device for Device {
    type A = Api;

    unsafe fn create_buffer(&self, desc: &crate::BufferDescriptor) -> DeviceResult<Buffer> {
        use wgt::BufferUses as U;
        // (nor what is only copied from, as wgpu-core's zeros for new textures)
        let bound = desc.usage.intersects(
            U::VERTEX | U::INDEX | U::UNIFORM | U::STORAGE_READ_ONLY | U::STORAGE_READ_WRITE,
        );
        if !bound || desc.usage.intersects(U::MAP_READ | U::MAP_WRITE) {
            return Ok(Buffer {
                memory: Some(memory(desc.size)?),
                raw: None,
                size: desc.size,
            });
        }
        let mut bind = 0;
        let mut misc = 0;
        for (used, flag) in [
            (U::VERTEX, D3D11_BIND_VERTEX_BUFFER),
            (U::INDEX, D3D11_BIND_INDEX_BUFFER),
            (U::STORAGE_READ_ONLY, D3D11_BIND_SHADER_RESOURCE),
        ] {
            if desc.usage.contains(used) {
                bind |= flag.0;
            }
        }
        if desc.usage.contains(U::STORAGE_READ_ONLY) {
            misc |= D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0;
        }
        if desc.usage.contains(U::UNIFORM) {
            // (a constant buffer is nothing else besides)
            bind = D3D11_BIND_CONSTANT_BUFFER.0;
            misc = 0;
        }
        // (constants are bound by 256 bytes; a buffer shorter than what is bound of it reads as zeros)
        let unit = if desc.usage.contains(U::UNIFORM) {
            256
        } else {
            16
        };
        let mut raw = None;
        let d = D3D11_BUFFER_DESC {
            ByteWidth: desc.size.max(1).next_multiple_of(unit) as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind as u32,
            CPUAccessFlags: 0,
            MiscFlags: misc as u32,
            StructureByteStride: 0,
        };
        unsafe { (self.shared.device).CreateBuffer(&d, None, Some(&mut raw)) }
            .map_err(|e| failed("buffer", e))?;
        let whole = u64::from(d.ByteWidth);
        Ok(Buffer {
            memory: match desc.usage.contains(U::UNIFORM) {
                true => Some(memory(whole)?),
                false => None,
            },
            raw,
            size: desc.size,
        })
    }

    unsafe fn destroy_buffer(&self, _: Buffer) {}
    unsafe fn add_raw_buffer(&self, _: &Buffer) {}

    unsafe fn map_buffer(
        &self,
        buffer: &Buffer,
        range: crate::MemoryRange,
    ) -> DeviceResult<crate::BufferMapping> {
        let memory = (buffer.memory.as_ref()).ok_or_else(|| odd(line!()))?;
        assert!(range.start <= range.end && range.end <= buffer.size);
        // SAFETY: inside the vector (checked).
        let ptr = unsafe { memory.ptr().add(range.start as usize) };
        Ok(crate::BufferMapping {
            ptr: NonNull::new(ptr).ok_or_else(|| odd(line!()))?,
            is_coherent: true,
        })
    }
    unsafe fn unmap_buffer(&self, _: &Buffer) {}
    unsafe fn flush_mapped_ranges<I>(&self, _: &Buffer, _: I) {}
    unsafe fn invalidate_mapped_ranges<I>(&self, _: &Buffer, _: I) {}

    unsafe fn create_texture(&self, desc: &crate::TextureDescriptor) -> DeviceResult<Texture> {
        use wgt::TextureUses as U;
        let mut format = conv::format(desc.format).ok_or_else(|| odd(line!()))?;
        if !desc.view_formats.is_empty() {
            format = conv::typeless(format);
        }
        let mut bind = 0;
        if desc.usage.contains(U::RESOURCE) {
            bind |= D3D11_BIND_SHADER_RESOURCE.0;
        }
        if desc.usage.contains(U::COLOR_TARGET) {
            bind |= D3D11_BIND_RENDER_TARGET.0;
        }
        let d = D3D11_TEXTURE2D_DESC {
            Width: desc.size.width,
            Height: desc.size.height,
            MipLevels: desc.mip_level_count,
            ArraySize: desc.size.depth_or_array_layers,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: desc.sample_count,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut raw = None;
        unsafe { (self.shared.device).CreateTexture2D(&d, None, Some(&mut raw)) }
            .map_err(|e| failed("texture", e))?;
        Ok(Texture {
            raw: raw.ok_or_else(|| odd(line!()))?,
            format: desc.format,
            size: desc.size,
            mips: desc.mip_level_count,
            samples: desc.sample_count,
        })
    }

    unsafe fn destroy_texture(&self, _: Texture) {}
    unsafe fn add_raw_texture(&self, _: &Texture) {}

    unsafe fn create_texture_view(
        &self,
        texture: &Texture,
        desc: &crate::TextureViewDescriptor,
    ) -> DeviceResult<TextureView> {
        let format = conv::format(desc.format).ok_or_else(|| odd(line!()))?;
        let sampled = desc.usage.contains(wgt::TextureUses::RESOURCE);
        let drawn = desc.usage.contains(wgt::TextureUses::COLOR_TARGET);
        self.view(texture, format, desc, sampled, drawn)
            .map_err(|e| failed("view", e))
    }
    unsafe fn destroy_texture_view(&self, _: TextureView) {}

    unsafe fn create_sampler(&self, desc: &crate::SamplerDescriptor) -> DeviceResult<Sampler> {
        let [u, v, w] = desc.address_modes.map(conv::address);
        let d = D3D11_SAMPLER_DESC {
            Filter: conv::filter(desc.min_filter, desc.mag_filter, desc.mipmap_filter),
            AddressU: u,
            AddressV: v,
            AddressW: w,
            MipLODBias: 0.0,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            BorderColor: [0.0; 4],
            MinLOD: desc.lod_clamp.start,
            MaxLOD: desc.lod_clamp.end,
        };
        let mut raw = None;
        unsafe { (self.shared.device).CreateSamplerState(&d, Some(&mut raw)) }
            .map_err(|e| failed("sampler", e))?;
        raw.map(Sampler).ok_or_else(|| odd(line!()))
    }
    unsafe fn destroy_sampler(&self, _: Sampler) {}

    unsafe fn create_command_encoder(
        &self,
        _: &crate::CommandEncoderDescriptor<Queue>,
    ) -> DeviceResult<CommandEncoder> {
        Ok(CommandEncoder::default())
    }

    unsafe fn create_bind_group_layout(
        &self,
        desc: &crate::BindGroupLayoutDescriptor,
    ) -> DeviceResult<BindGroupLayout> {
        Ok(BindGroupLayout(desc.entries.to_vec()))
    }
    unsafe fn destroy_bind_group_layout(&self, _: BindGroupLayout) {}

    unsafe fn create_pipeline_layout(
        &self,
        desc: &crate::PipelineLayoutDescriptor<BindGroupLayout>,
    ) -> DeviceResult<PipelineLayout> {
        use naga::back::hlsl;
        let mut next = [0u32; 3];
        let mut binding_map = hlsl::BindingMap::default();
        let mut samplers = BTreeMap::new();
        let target = |register| hlsl::BindTarget {
            space: 0,
            register,
            binding_array_size: None,
            dynamic_storage_buffer_offsets_index: None,
            restrict_indexing: true,
        };
        let mut groups = Vec::new();
        for (group, layout) in desc.bind_group_layouts.iter().enumerate() {
            let mut slots = Vec::new();
            for e in &layout.0 {
                let register = &mut next[letter(&e.ty)];
                slots.push(Slot {
                    register: *register,
                    stages: e.visibility,
                });
                let place = naga::ResourceBinding {
                    group: group as u32,
                    binding: e.binding,
                };
                binding_map.insert(place, target(*register));
                *register += 1;
            }
            // (the heaps naga writes for samplers are taken out again: `shader::for_model_5_0`)
            samplers.insert(
                hlsl::SamplerIndexBufferKey {
                    group: group as u32,
                },
                target(0),
            );
            groups.push(slots);
        }
        Ok(PipelineLayout {
            groups,
            naga: hlsl::Options {
                shader_model: hlsl::ShaderModel::V5_0,
                binding_map,
                fake_missing_bindings: false,
                special_constants_binding: Some(target(FIRST_REGISTER)),
                push_constants_target: None,
                sampler_buffer_binding_map: samplers,
                zero_initialize_workgroup_memory: false,
                ..Default::default()
            },
        })
    }
    unsafe fn destroy_pipeline_layout(&self, _: PipelineLayout) {}

    unsafe fn create_bind_group(
        &self,
        desc: &crate::BindGroupDescriptor<BindGroupLayout, Buffer, Sampler, TextureView, Nothing>,
    ) -> DeviceResult<BindGroup> {
        let mut bound = Vec::with_capacity(desc.layout.0.len());
        for l in &desc.layout.0 {
            let e = (desc.entries.iter())
                .find(|e| e.binding == l.binding)
                .ok_or_else(|| odd(line!()))?;
            let i = e.resource_index as usize;
            bound.push(match l.ty {
                wgt::BindingType::Buffer {
                    ty,
                    has_dynamic_offset,
                    ..
                } => {
                    let b = &desc.buffers[i];
                    let raw = (b.buffer.raw.clone()).ok_or_else(|| odd(line!()))?;
                    let size = b.size.map_or(b.buffer.size - b.offset, |s| s.get());
                    if ty == wgt::BufferBindingType::Uniform {
                        Bound::Uniform {
                            buffer: raw,
                            offset: b.offset as u32,
                            size: size as u32,
                            dynamic: has_dynamic_offset,
                        }
                    } else {
                        let mut d = D3D11_SHADER_RESOURCE_VIEW_DESC {
                            Format: DXGI_FORMAT_R32_TYPELESS,
                            ViewDimension: D3D_SRV_DIMENSION_BUFFEREX,
                            ..Default::default()
                        };
                        d.Anonymous.BufferEx = D3D11_BUFFEREX_SRV {
                            FirstElement: (b.offset / 4) as u32,
                            NumElements: (size / 4) as u32,
                            Flags: D3D11_BUFFEREX_SRV_FLAG_RAW.0 as u32,
                        };
                        let mut view = None;
                        unsafe {
                            (self.shared.device).CreateShaderResourceView(
                                &raw,
                                Some(&d),
                                Some(&mut view),
                            )
                        }
                        .map_err(|e| failed("storage view", e))?;
                        Bound::Resource(view.ok_or_else(|| odd(line!()))?)
                    }
                }
                wgt::BindingType::Sampler(_) => Bound::Sampler(desc.samplers[i].0.clone()),
                wgt::BindingType::Texture { .. } => Bound::Resource(
                    (desc.textures[i].view.sampled.clone()).ok_or_else(|| odd(line!()))?,
                ),
                _ => return Err(odd(line!())),
            });
        }
        Ok(BindGroup(Arc::new(bound)))
    }
    unsafe fn destroy_bind_group(&self, _: BindGroup) {}

    unsafe fn create_shader_module(
        &self,
        desc: &crate::ShaderModuleDescriptor,
        shader: crate::ShaderInput,
    ) -> Result<ShaderModule, crate::ShaderError> {
        match shader {
            crate::ShaderInput::Naga(naga) => Ok(ShaderModule {
                naga,
                checks: desc.runtime_checks,
            }),
            _ => Err(crate::ShaderError::Compilation("not WGSL".into())),
        }
    }
    unsafe fn destroy_shader_module(&self, _: ShaderModule) {}

    unsafe fn create_render_pipeline(
        &self,
        desc: &crate::RenderPipelineDescriptor<PipelineLayout, ShaderModule, Nothing>,
    ) -> Result<RenderPipeline, crate::PipelineError> {
        let device = &self.shared.device;
        let made = |what: &str, e| crate::PipelineError::Device(failed(what, e));
        let none = || crate::PipelineError::Device(odd(line!()));
        let crate::VertexProcessor::Standard {
            vertex_buffers,
            vertex_stage,
        } = &desc.vertex_processor
        else {
            return Err(none());
        };
        let fragment = desc.fragment_stage.as_ref();
        let code = shader::compile(
            vertex_stage,
            desc.layout,
            naga::ShaderStage::Vertex,
            fragment,
        )?;
        let mut vertex = None;
        unsafe { device.CreateVertexShader(&code, None, Some(&mut vertex)) }
            .map_err(|e| made("vertex shader", e))?;
        let mut pixel = None;
        if let Some(f) = fragment {
            let code = shader::compile(f, desc.layout, naga::ShaderStage::Fragment, None)?;
            unsafe { device.CreatePixelShader(&code, None, Some(&mut pixel)) }
                .map_err(|e| made("pixel shader", e))?;
        }
        let semantic = CString::new("LOC").unwrap();
        let mut elements = Vec::new();
        for (slot, b) in vertex_buffers.iter().enumerate() {
            for a in b.attributes {
                let instance = b.step_mode == wgt::VertexStepMode::Instance;
                elements.push(D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(semantic.as_ptr().cast()),
                    SemanticIndex: a.shader_location,
                    Format: conv::vertex(a.format)
                        .ok_or_else(|| crate::PipelineError::Device(odd(line!())))?,
                    InputSlot: slot as u32,
                    AlignedByteOffset: a.offset as u32,
                    InputSlotClass: match instance {
                        true => D3D11_INPUT_PER_INSTANCE_DATA,
                        false => D3D11_INPUT_PER_VERTEX_DATA,
                    },
                    InstanceDataStepRate: u32::from(instance),
                });
            }
        }
        let mut input = None;
        if !elements.is_empty() {
            unsafe { device.CreateInputLayout(&elements, &code, Some(&mut input)) }
                .map_err(|e| made("input layout", e))?;
        }
        let raster = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: match desc.primitive.cull_mode {
                None => D3D11_CULL_NONE,
                Some(wgt::Face::Front) => D3D11_CULL_FRONT,
                Some(wgt::Face::Back) => D3D11_CULL_BACK,
            },
            FrontCounterClockwise: (desc.primitive.front_face == wgt::FrontFace::Ccw).into(),
            DepthClipEnable: true.into(),
            ScissorEnable: true.into(),
            MultisampleEnable: (desc.multisample.count > 1).into(),
            ..Default::default()
        };
        let mut raster_state = None;
        unsafe { device.CreateRasterizerState(&raster, Some(&mut raster_state)) }
            .map_err(|e| made("rasterizer", e))?;
        let mut blend = D3D11_BLEND_DESC {
            AlphaToCoverageEnable: desc.multisample.alpha_to_coverage_enabled.into(),
            IndependentBlendEnable: true.into(),
            ..Default::default()
        };
        for (i, t) in blend.RenderTarget.iter_mut().enumerate() {
            *t = conv::blend(desc.color_targets.get(i).and_then(|t| t.as_ref()));
        }
        let mut blend_state = None;
        unsafe { device.CreateBlendState(&blend, Some(&mut blend_state)) }
            .map_err(|e| made("blend", e))?;
        let missing = || crate::PipelineError::Device(odd(line!()));
        Ok(RenderPipeline(Arc::new(Pipeline {
            vertex: vertex.ok_or_else(missing)?,
            pixel,
            input,
            strides: (vertex_buffers.iter())
                .map(|b| b.array_stride as u32)
                .collect(),
            topology: conv::topology(desc.primitive.topology),
            raster: raster_state.ok_or_else(missing)?,
            blend: blend_state.ok_or_else(missing)?,
            mask: desc.multisample.mask as u32,
        })))
    }
    unsafe fn destroy_render_pipeline(&self, _: RenderPipeline) {}

    unsafe fn create_compute_pipeline(
        &self,
        _: &crate::ComputePipelineDescriptor<PipelineLayout, ShaderModule, Nothing>,
    ) -> Result<Nothing, crate::PipelineError> {
        Err(crate::PipelineError::Device(odd(line!())))
    }
    unsafe fn destroy_compute_pipeline(&self, _: Nothing) {}
    unsafe fn create_pipeline_cache(
        &self,
        _: &crate::PipelineCacheDescriptor<'_>,
    ) -> Result<Nothing, crate::PipelineCacheError> {
        Ok(Nothing)
    }
    unsafe fn destroy_pipeline_cache(&self, _: Nothing) {}
    unsafe fn create_query_set(
        &self,
        _: &wgt::QuerySetDescriptor<crate::Label>,
    ) -> DeviceResult<Nothing> {
        Err(odd(line!()))
    }
    unsafe fn destroy_query_set(&self, _: Nothing) {}

    unsafe fn create_fence(&self) -> DeviceResult<Fence> {
        Ok(Fence(AtomicU64::new(0)))
    }
    unsafe fn destroy_fence(&self, _: Fence) {}
    unsafe fn get_fence_value(&self, fence: &Fence) -> DeviceResult<crate::FenceValue> {
        Ok(fence.0.load(Ordering::Acquire))
    }
    unsafe fn wait(
        &self,
        fence: &Fence,
        value: crate::FenceValue,
        _: Option<Duration>,
    ) -> DeviceResult<bool> {
        Ok(fence.0.load(Ordering::Acquire) >= value)
    }

    unsafe fn start_graphics_debugger_capture(&self) -> bool {
        false
    }
    unsafe fn stop_graphics_debugger_capture(&self) {}
    unsafe fn create_acceleration_structure(
        &self,
        _: &crate::AccelerationStructureDescriptor,
    ) -> DeviceResult<Nothing> {
        Err(odd(line!()))
    }
    unsafe fn get_acceleration_structure_build_sizes<'a>(
        &self,
        _: &crate::GetAccelerationStructureBuildSizesDescriptor<'a, Buffer>,
    ) -> crate::AccelerationStructureBuildSizes {
        Default::default()
    }
    unsafe fn get_acceleration_structure_device_address(&self, _: &Nothing) -> wgt::BufferAddress {
        0
    }
    unsafe fn destroy_acceleration_structure(&self, _: Nothing) {}
    fn tlas_instance_to_bytes(&self, _: crate::TlasInstance) -> Vec<u8> {
        Vec::new()
    }
    fn get_internal_counters(&self) -> wgt::HalCounters {
        Default::default()
    }
    fn check_if_oom(&self) -> DeviceResult<()> {
        Ok(())
    }
}
