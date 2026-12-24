//! Commands, recorded, then replayed on the one context.
use alloc::vec::Vec;
use core::ops::Range;

use windows::Win32::Foundation::RECT;

use super::*;

enum Command {
    Clear(Buffer, crate::MemoryRange),
    Copy(Buffer, Buffer, crate::BufferCopy),
    Upload(Buffer, Texture, crate::BufferTextureCopy),
    ReadBack(Texture, Buffer, crate::BufferTextureCopy),
    CopyTexture(Texture, Texture, crate::TextureCopy),
    Targets(Vec<Option<ID3D11RenderTargetView>>, Vec<(usize, [f32; 4])>),
    Resolve(TextureView, TextureView),
    Group(Vec<Slot>, BindGroup, Vec<u32>),
    Pipeline(RenderPipeline),
    Index(Buffer, u32, DXGI_FORMAT),
    Vertex(u32, Buffer, u32),
    Viewport(D3D11_VIEWPORT),
    Scissor(RECT),
    Constant([f32; 4]),
    Draw(u32, u32, u32, u32),
    DrawIndexed(u32, u32, i32, u32, u32),
}

/// A recording.
pub struct CommandBuffer(Vec<Command>);
#[derive(Default)]
pub struct CommandEncoder {
    commands: Vec<Command>,
    /// The pass being recorded: what is resolved when it ends.
    resolves: Vec<(TextureView, TextureView)>,
}

impl fmt::Debug for CommandBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "dx11::CommandBuffer({})", self.0.len())
    }
}
impl fmt::Debug for CommandEncoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "dx11::CommandEncoder({})", self.commands.len())
    }
}
// SAFETY: references to a free-threaded device's things; replayed under the context's lock.
unsafe impl Send for CommandBuffer {}
unsafe impl Sync for CommandBuffer {}
unsafe impl Send for CommandEncoder {}
unsafe impl Sync for CommandEncoder {}
impl crate::DynCommandBuffer for CommandBuffer {}

/// The rows of a copy between a buffer and a texture: bytes a row, bytes a layer.
fn rows(t: &Texture, r: &crate::BufferTextureCopy) -> (u32, u32) {
    let (_, block_height) = t.format.block_dimensions();
    let tight = r.size.width * t.format.block_copy_size(None).unwrap_or(4);
    let row = r.buffer_layout.bytes_per_row.unwrap_or(tight);
    let count = (r.buffer_layout.rows_per_image).unwrap_or(r.size.height.div_ceil(block_height));
    (row, row * count)
}

fn area(b: &crate::TextureCopyBase, s: &crate::CopyExtent) -> D3D11_BOX {
    D3D11_BOX {
        left: b.origin.x,
        top: b.origin.y,
        front: 0,
        right: b.origin.x + s.width,
        bottom: b.origin.y + s.height,
        back: 1,
    }
}

/// The vertex buffers as they stand: their strides come with the pipeline.
#[derive(Default)]
struct Vertices {
    buffers: Vec<Option<ID3D11Buffer>>,
    offsets: Vec<u32>,
    strides: Vec<u32>,
    changed: bool,
    /// What [`Shared::first`] holds.
    first: Option<[u32; 2]>,
}

impl CommandBuffer {
    /// # Safety
    /// On the device everything recorded is of, with its context locked.
    pub(super) unsafe fn replay(
        &self,
        shared: &Shared,
        c: &ID3D11DeviceContext1,
    ) -> DeviceResult<()> {
        let mut vertices = Vertices::default();
        unsafe { c.VSSetConstantBuffers(FIRST_REGISTER, Some(&[Some(shared.first.clone())])) };
        for command in &self.0 {
            unsafe { command.run(shared, c, &mut vertices)? };
        }
        Ok(())
    }
}

impl Command {
    unsafe fn run(
        &self,
        shared: &Shared,
        c: &ID3D11DeviceContext1,
        v: &mut Vertices,
    ) -> DeviceResult<()> {
        // Bytes into a buffer on the card. (Part of a constant buffer cannot be written, the call is ignored
        // without a word: it keeps its bytes in memory too, and goes up whole.)
        let write = |to: &Buffer, at: u64, from: *const u8, len: u64| {
            let Some(raw) = &to.raw else { return };
            if let Some(m) = &to.memory {
                unsafe {
                    m.ptr().add(at as usize).copy_from(from, len as usize);
                    c.UpdateSubresource(raw, 0, None, m.ptr().cast(), 0, 0);
                }
                return;
            }
            let part = D3D11_BOX {
                left: at as u32,
                top: 0,
                front: 0,
                right: (at + len) as u32,
                bottom: 1,
                back: 1,
            };
            unsafe { c.UpdateSubresource(raw, 0, Some(&part), from.cast(), 0, 0) };
        };
        match self {
            Command::Clear(b, range) => {
                let len = (range.end - range.start) as usize;
                if b.raw.is_some() {
                    let zero = alloc::vec![0u8; len];
                    write(b, range.start, zero.as_ptr(), len as u64);
                } else if let Some(m) = &b.memory {
                    unsafe { m.ptr().add(range.start as usize).write_bytes(0, len) };
                }
            }
            Command::Copy(from, to, r) => match (&from.memory, &from.raw, &to.raw, &to.memory) {
                (Some(m), _, Some(_), _) => {
                    let at = unsafe { m.ptr().add(r.src_offset as usize) };
                    write(to, r.dst_offset, at, r.size.get());
                }
                (Some(m), _, _, Some(into)) => unsafe {
                    (into.ptr().add(r.dst_offset as usize))
                        .copy_from(m.ptr().add(r.src_offset as usize), r.size.get() as usize);
                },
                (None, Some(raw), Some(into), None) => {
                    let b = D3D11_BOX {
                        left: r.src_offset as u32,
                        top: 0,
                        front: 0,
                        right: (r.src_offset + r.size.get()) as u32,
                        bottom: 1,
                        back: 1,
                    };
                    unsafe {
                        c.CopySubresourceRegion(
                            into,
                            0,
                            r.dst_offset as u32,
                            0,
                            0,
                            raw,
                            0,
                            Some(&b),
                        )
                    };
                }
                // (a buffer on the card read back: nothing of an interface's does)
                _ => return Err(odd(line!())),
            },
            Command::Upload(from, to, r) => {
                let m = from.memory.as_ref().ok_or_else(|| odd(line!()))?;
                let (row, layer) = rows(to, r);
                for i in 0..r.size.depth {
                    let at = r.buffer_layout.offset + u64::from(layer) * u64::from(i);
                    let sub = r.texture_base.mip_level + (r.texture_base.array_layer + i) * to.mips;
                    unsafe {
                        c.UpdateSubresource(
                            &to.raw,
                            sub,
                            Some(&area(&r.texture_base, &r.size)),
                            m.ptr().add(at as usize).cast(),
                            row,
                            layer,
                        )
                    };
                }
            }
            Command::ReadBack(from, to, r) => {
                let into = to.memory.as_ref().ok_or_else(|| odd(line!()))?;
                let mut d = D3D11_TEXTURE2D_DESC::default();
                unsafe { from.raw.GetDesc(&mut d) };
                d = D3D11_TEXTURE2D_DESC {
                    Width: r.size.width,
                    Height: r.size.height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                    ..d
                };
                let mut staging = None;
                unsafe { shared.device.CreateTexture2D(&d, None, Some(&mut staging)) }
                    .map_err(|e| failed("staging", e))?;
                let staging = staging.ok_or_else(|| odd(line!()))?;
                let sub = r.texture_base.mip_level + r.texture_base.array_layer * from.mips;
                let part = area(&r.texture_base, &r.size);
                unsafe {
                    c.CopySubresourceRegion(&staging, 0, 0, 0, 0, &from.raw, sub, Some(&part))
                };
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                unsafe { c.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map)) }
                    .map_err(|e| failed("read back", e))?;
                let (row, _) = rows(from, r);
                let bytes = r.size.width * from.format.block_copy_size(None).unwrap_or(4);
                for y in 0..r.size.height as usize {
                    unsafe {
                        (into.ptr())
                            .add(r.buffer_layout.offset as usize + y * row as usize)
                            .copy_from(
                                map.pData.cast::<u8>().add(y * map.RowPitch as usize),
                                bytes as usize,
                            );
                    }
                }
                unsafe { c.Unmap(&staging, 0) };
            }
            Command::CopyTexture(from, to, r) => {
                for i in 0..r.size.depth {
                    let sub = |t: &Texture, b: &crate::TextureCopyBase| {
                        b.mip_level + (b.array_layer + i) * t.mips
                    };
                    unsafe {
                        c.CopySubresourceRegion(
                            &to.raw,
                            sub(to, &r.dst_base),
                            r.dst_base.origin.x,
                            r.dst_base.origin.y,
                            0,
                            &from.raw,
                            sub(from, &r.src_base),
                            Some(&area(&r.src_base, &r.size)),
                        )
                    };
                }
            }
            Command::Targets(views, clears) => {
                // (what is drawn into next may still be bound as a picture)
                let none = [const { None }; 16];
                unsafe {
                    c.PSSetShaderResources(0, Some(&none));
                    c.OMSetRenderTargets(Some(views), None);
                    for (i, colour) in clears {
                        if let Some(v) = &views[*i] {
                            c.ClearRenderTargetView(v, colour);
                        }
                    }
                }
            }
            Command::Resolve(from, to) => unsafe {
                c.OMSetRenderTargets(None, None);
                c.ResolveSubresource(
                    &to.texture,
                    to.subresource,
                    &from.texture,
                    from.subresource,
                    to.format,
                );
            },
            Command::Group(slots, group, offsets) => {
                let mut offsets = offsets.iter();
                for (slot, bound) in slots.iter().zip(group.0.iter()) {
                    let vertex = slot.stages.contains(wgt::ShaderStages::VERTEX);
                    let pixel = slot.stages.contains(wgt::ShaderStages::FRAGMENT);
                    match bound {
                        Bound::Uniform {
                            buffer,
                            offset,
                            size,
                            dynamic,
                        } => {
                            let more = match dynamic {
                                true => offsets.next().copied().unwrap_or(0),
                                false => 0,
                            };
                            // (in constants of 16 bytes, sixteen at a time)
                            let first = [(offset + more) / 16];
                            let count = [size.div_ceil(16).next_multiple_of(16).min(4096)];
                            let b = [Some(buffer.clone())];
                            unsafe {
                                if vertex {
                                    c.VSSetConstantBuffers1(
                                        slot.register,
                                        1,
                                        Some(b.as_ptr()),
                                        Some(first.as_ptr()),
                                        Some(count.as_ptr()),
                                    );
                                }
                                if pixel {
                                    c.PSSetConstantBuffers1(
                                        slot.register,
                                        1,
                                        Some(b.as_ptr()),
                                        Some(first.as_ptr()),
                                        Some(count.as_ptr()),
                                    );
                                }
                            }
                        }
                        Bound::Resource(r) => {
                            let r = [Some(r.clone())];
                            unsafe {
                                if vertex {
                                    c.VSSetShaderResources(slot.register, Some(&r));
                                }
                                if pixel {
                                    c.PSSetShaderResources(slot.register, Some(&r));
                                }
                            }
                        }
                        Bound::Sampler(s) => {
                            let s = [Some(s.clone())];
                            unsafe {
                                if vertex {
                                    c.VSSetSamplers(slot.register, Some(&s));
                                }
                                if pixel {
                                    c.PSSetSamplers(slot.register, Some(&s));
                                }
                            }
                        }
                    }
                }
            }
            Command::Pipeline(p) => {
                let p = &p.0;
                unsafe {
                    c.VSSetShader(&p.vertex, None);
                    c.PSSetShader(p.pixel.as_ref(), None);
                    c.IASetInputLayout(p.input.as_ref());
                    c.IASetPrimitiveTopology(p.topology);
                    c.RSSetState(&p.raster);
                    c.OMSetBlendState(&p.blend, None, p.mask);
                }
                v.strides.clone_from(&p.strides);
                v.changed = true;
            }
            Command::Index(b, offset, format) => unsafe {
                c.IASetIndexBuffer(b.raw.as_ref(), *format, *offset);
            },
            Command::Vertex(slot, b, offset) => {
                let slot = *slot as usize;
                if v.buffers.len() <= slot {
                    v.buffers.resize(slot + 1, None);
                    v.offsets.resize(slot + 1, 0);
                }
                v.buffers[slot].clone_from(&b.raw);
                v.offsets[slot] = *offset;
                v.changed = true;
            }
            Command::Viewport(r) => unsafe { c.RSSetViewports(Some(&[*r])) },
            Command::Scissor(r) => unsafe { c.RSSetScissorRects(Some(&[*r])) },
            Command::Constant(colour) => {
                let mut state = None;
                let mut mask = 0;
                unsafe {
                    c.OMGetBlendState(Some(&mut state), None, Some(&mut mask));
                    c.OMSetBlendState(state.as_ref(), Some(colour), mask);
                }
            }
            Command::Draw(first_vertex, vertices, first, instances) => unsafe {
                v.bind(c, &shared.first, [*first_vertex, *first]);
                c.DrawInstanced(*vertices, *instances, *first_vertex, *first);
            },
            Command::DrawIndexed(first_index, indices, base, first, instances) => unsafe {
                v.bind(c, &shared.first, [*base as u32, *first]);
                c.DrawIndexedInstanced(*indices, *instances, *first_index, *base, *first);
            },
        }
        Ok(())
    }
}

impl Vertices {
    unsafe fn bind(&mut self, c: &ID3D11DeviceContext1, buffer: &ID3D11Buffer, first: [u32; 2]) {
        if self.first.replace(first) != Some(first) {
            let bytes = [first[0], first[1], 0, 0];
            unsafe { c.UpdateSubresource(buffer, 0, None, bytes.as_ptr().cast(), 0, 0) };
        }
        if !core::mem::take(&mut self.changed) {
            return;
        }
        let n = self.strides.len().min(self.buffers.len());
        if n > 0 {
            unsafe {
                c.IASetVertexBuffers(
                    0,
                    n as u32,
                    Some(self.buffers.as_ptr()),
                    Some(self.strides.as_ptr()),
                    Some(self.offsets.as_ptr()),
                )
            };
        }
    }
}

impl crate::CommandEncoder for CommandEncoder {
    type A = Api;

    unsafe fn begin_encoding(&mut self, _: crate::Label) -> DeviceResult<()> {
        self.commands.clear();
        Ok(())
    }
    unsafe fn discard_encoding(&mut self) {
        self.commands.clear();
        self.resolves.clear();
    }
    unsafe fn end_encoding(&mut self) -> DeviceResult<CommandBuffer> {
        Ok(CommandBuffer(core::mem::take(&mut self.commands)))
    }
    unsafe fn reset_all<I>(&mut self, buffers: I)
    where
        I: Iterator<Item = CommandBuffer>,
    {
        // (the last one's room is used again)
        if let Some(mut b) = buffers.last() {
            b.0.clear();
            self.commands = b.0;
        }
    }

    // (the driver tracks these itself)
    unsafe fn transition_buffers<'a, T>(&mut self, _: T)
    where
        T: Iterator<Item = crate::BufferBarrier<'a, Buffer>>,
    {
    }
    unsafe fn transition_textures<'a, T>(&mut self, _: T)
    where
        T: Iterator<Item = crate::TextureBarrier<'a, Texture>>,
    {
    }

    unsafe fn clear_buffer(&mut self, buffer: &Buffer, range: crate::MemoryRange) {
        self.commands.push(Command::Clear(buffer.clone(), range));
    }
    unsafe fn copy_buffer_to_buffer<T>(&mut self, src: &Buffer, dst: &Buffer, regions: T)
    where
        T: Iterator<Item = crate::BufferCopy>,
    {
        (self.commands).extend(regions.map(|r| Command::Copy(src.clone(), dst.clone(), r)));
    }
    unsafe fn copy_texture_to_texture<T>(
        &mut self,
        src: &Texture,
        _: wgt::TextureUses,
        dst: &Texture,
        regions: T,
    ) where
        T: Iterator<Item = crate::TextureCopy>,
    {
        (self.commands).extend(regions.map(|r| Command::CopyTexture(src.clone(), dst.clone(), r)));
    }
    unsafe fn copy_buffer_to_texture<T>(&mut self, src: &Buffer, dst: &Texture, regions: T)
    where
        T: Iterator<Item = crate::BufferTextureCopy>,
    {
        (self.commands).extend(regions.map(|r| Command::Upload(src.clone(), dst.clone(), r)));
    }
    unsafe fn copy_texture_to_buffer<T>(
        &mut self,
        src: &Texture,
        _: wgt::TextureUses,
        dst: &Buffer,
        regions: T,
    ) where
        T: Iterator<Item = crate::BufferTextureCopy>,
    {
        (self.commands).extend(regions.map(|r| Command::ReadBack(src.clone(), dst.clone(), r)));
    }

    unsafe fn begin_query(&mut self, _: &Nothing, _: u32) {}
    unsafe fn end_query(&mut self, _: &Nothing, _: u32) {}
    unsafe fn write_timestamp(&mut self, _: &Nothing, _: u32) {}
    unsafe fn read_acceleration_structure_compact_size(&mut self, _: &Nothing, _: &Buffer) {}
    unsafe fn reset_queries(&mut self, _: &Nothing, _: Range<u32>) {}
    unsafe fn copy_query_results(
        &mut self,
        _: &Nothing,
        _: Range<u32>,
        _: &Buffer,
        _: wgt::BufferAddress,
        _: wgt::BufferSize,
    ) {
    }

    unsafe fn begin_render_pass(
        &mut self,
        desc: &crate::RenderPassDescriptor<Nothing, TextureView>,
    ) -> DeviceResult<()> {
        let mut views = Vec::new();
        let mut clears = Vec::new();
        self.resolves.clear();
        for (i, a) in desc.color_attachments.iter().enumerate() {
            views.push(a.as_ref().and_then(|a| a.target.view.target.clone()));
            let Some(a) = a else { continue };
            if !a.ops.contains(crate::AttachmentOps::LOAD) {
                let k = a.clear_value;
                clears.push((i, [k.r as f32, k.g as f32, k.b as f32, k.a as f32]));
            }
            if let Some(into) = &a.resolve_target {
                (self.resolves).push((a.target.view.clone(), into.view.clone()));
            }
        }
        self.commands.push(Command::Targets(views, clears));
        let (w, h) = (desc.extent.width, desc.extent.height);
        unsafe {
            self.set_viewport(
                &crate::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: w as f32,
                    h: h as f32,
                },
                0.0..1.0,
            );
            self.set_scissor_rect(&crate::Rect { x: 0, y: 0, w, h });
        }
        Ok(())
    }
    unsafe fn end_render_pass(&mut self) {
        let done = core::mem::take(&mut self.resolves);
        (self.commands).extend(done.into_iter().map(|(a, b)| Command::Resolve(a, b)));
    }

    unsafe fn set_bind_group(
        &mut self,
        layout: &PipelineLayout,
        index: u32,
        group: &BindGroup,
        offsets: &[wgt::DynamicOffset],
    ) {
        self.commands.push(Command::Group(
            layout.groups[index as usize].clone(),
            group.clone(),
            offsets.to_vec(),
        ));
    }
    unsafe fn set_push_constants(
        &mut self,
        _: &PipelineLayout,
        _: wgt::ShaderStages,
        _: u32,
        _: &[u32],
    ) {
    }
    unsafe fn insert_debug_marker(&mut self, _: &str) {}
    unsafe fn begin_debug_marker(&mut self, _: &str) {}
    unsafe fn end_debug_marker(&mut self) {}

    unsafe fn set_render_pipeline(&mut self, pipeline: &RenderPipeline) {
        self.commands.push(Command::Pipeline(pipeline.clone()));
    }
    unsafe fn set_index_buffer<'a>(
        &mut self,
        binding: crate::BufferBinding<'a, Buffer>,
        format: wgt::IndexFormat,
    ) {
        let format = match format {
            wgt::IndexFormat::Uint16 => DXGI_FORMAT_R16_UINT,
            wgt::IndexFormat::Uint32 => DXGI_FORMAT_R32_UINT,
        };
        let offset = binding.offset as u32;
        (self.commands).push(Command::Index(binding.buffer.clone(), offset, format));
    }
    unsafe fn set_vertex_buffer<'a>(
        &mut self,
        index: u32,
        binding: crate::BufferBinding<'a, Buffer>,
    ) {
        let offset = binding.offset as u32;
        (self.commands).push(Command::Vertex(index, binding.buffer.clone(), offset));
    }
    unsafe fn set_viewport(&mut self, r: &crate::Rect<f32>, depth: Range<f32>) {
        self.commands.push(Command::Viewport(D3D11_VIEWPORT {
            TopLeftX: r.x,
            TopLeftY: r.y,
            Width: r.w,
            Height: r.h,
            MinDepth: depth.start,
            MaxDepth: depth.end,
        }));
    }
    unsafe fn set_scissor_rect(&mut self, r: &crate::Rect<u32>) {
        self.commands.push(Command::Scissor(RECT {
            left: r.x as i32,
            top: r.y as i32,
            right: (r.x + r.w) as i32,
            bottom: (r.y + r.h) as i32,
        }));
    }
    unsafe fn set_stencil_reference(&mut self, _: u32) {}
    unsafe fn set_blend_constants(&mut self, colour: &[f32; 4]) {
        self.commands.push(Command::Constant(*colour));
    }
    unsafe fn draw(&mut self, first_vertex: u32, vertices: u32, first: u32, instances: u32) {
        (self.commands).push(Command::Draw(first_vertex, vertices, first, instances));
    }
    unsafe fn draw_indexed(
        &mut self,
        first_index: u32,
        indices: u32,
        base: i32,
        first: u32,
        instances: u32,
    ) {
        (self.commands).push(Command::DrawIndexed(
            first_index,
            indices,
            base,
            first,
            instances,
        ));
    }

    // (not offered: `capabilities`)
    unsafe fn draw_mesh_tasks(&mut self, _: u32, _: u32, _: u32) {}
    unsafe fn draw_indirect(&mut self, _: &Buffer, _: wgt::BufferAddress, _: u32) {}
    unsafe fn draw_indexed_indirect(&mut self, _: &Buffer, _: wgt::BufferAddress, _: u32) {}
    unsafe fn draw_mesh_tasks_indirect(&mut self, _: &Buffer, _: wgt::BufferAddress, _: u32) {}
    unsafe fn draw_indirect_count(
        &mut self,
        _: &Buffer,
        _: wgt::BufferAddress,
        _: &Buffer,
        _: wgt::BufferAddress,
        _: u32,
    ) {
    }
    unsafe fn draw_indexed_indirect_count(
        &mut self,
        _: &Buffer,
        _: wgt::BufferAddress,
        _: &Buffer,
        _: wgt::BufferAddress,
        _: u32,
    ) {
    }
    unsafe fn draw_mesh_tasks_indirect_count(
        &mut self,
        _: &Buffer,
        _: wgt::BufferAddress,
        _: &Buffer,
        _: wgt::BufferAddress,
        _: u32,
    ) {
    }
    unsafe fn begin_compute_pass(&mut self, _: &crate::ComputePassDescriptor<Nothing>) {}
    unsafe fn end_compute_pass(&mut self) {}
    unsafe fn set_compute_pipeline(&mut self, _: &Nothing) {}
    unsafe fn dispatch(&mut self, _: [u32; 3]) {}
    unsafe fn dispatch_indirect(&mut self, _: &Buffer, _: wgt::BufferAddress) {}
    unsafe fn build_acceleration_structures<'a, T>(&mut self, _: u32, _: T)
    where
        Api: 'a,
        T: IntoIterator<Item = crate::BuildAccelerationStructureDescriptor<'a, Buffer, Nothing>>,
    {
    }
    unsafe fn place_acceleration_structure_barrier(
        &mut self,
        _: crate::AccelerationStructureBarrier,
    ) {
    }
    unsafe fn copy_acceleration_structure_to_acceleration_structure(
        &mut self,
        _: &Nothing,
        _: &Nothing,
        _: wgt::AccelerationStructureCopy,
    ) {
    }
}
