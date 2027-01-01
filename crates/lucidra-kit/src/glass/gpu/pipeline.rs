// SPDX-License-Identifier: GPL-3.0-or-later
//! The glass pipeline: its buffers, passes and per-frame work.

use super::*;

impl Pipeline {
    pub(super) fn make(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let glass = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/glass.wgsl").into()),
        });
        let pyramid = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass pyramid"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/pyramid.wgsl").into()),
        });
        let compose = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass compose"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/compose.wgsl").into()),
        });
        let encode: &[(&str, f64)] = if format.is_srgb() {
            &[]
        } else {
            &[("OUT_ENCODE", 1.0)]
        };
        let list = wgpu::PrimitiveTopology::TriangleList;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass linear clamp"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pipes = Pipes {
            glass: pipeline(
                device,
                &glass,
                "vs_glass",
                "fs_glass",
                format,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                wgpu::PrimitiveTopology::TriangleStrip,
                encode,
            ),
            compose: pipeline(
                device,
                &compose,
                "vs_full",
                "fs_compose",
                CONTENT_FORMAT,
                None,
                list,
                &[],
            ),
            down_first: pipeline(
                device,
                &pyramid,
                "vs_full",
                "fs_down_first",
                PYRAMID_FORMAT,
                None,
                list,
                &[],
            ),
            down: pipeline(
                device,
                &pyramid,
                "vs_full",
                "fs_down",
                PYRAMID_FORMAT,
                None,
                list,
                &[],
            ),
            sampler,
        };
        Pipeline {
            supported: false,
            pipes,
            sheets: Vec::new(),
            live: 0,
        }
    }

    /// The sheet of `epoch`, and whether it has just begun: a layer's first surface this frame
    /// takes the next free one.
    pub(super) fn sheet(
        &mut self,
        device: &wgpu::Device,
        epoch: u64,
    ) -> (&Pipes, &mut Sheet, bool) {
        let found = self.sheets[..self.live]
            .iter()
            .position(|s| s.frame.epoch == epoch);
        let i = found.unwrap_or(self.live);
        if found.is_none() {
            if i == self.sheets.len() {
                self.sheets.push(Sheet::new(device));
            }
            self.live = i + 1;
        }
        (&self.pipes, &mut self.sheets[i], found.is_none())
    }

    /// The frame is on the screen: the next one's layers take the sheets in the same order (the
    /// one over a still photo finds its blur made), and what this frame left unused is let go.
    pub(super) fn frame_over(&mut self) {
        self.sheets.truncate(self.live.max(1));
        self.live = 0;
    }

    /// The device runs the effect (storage buffers in fragment shaders, pipelines made).
    pub fn supported(&self) -> bool {
        self.supported
    }
}

impl Sheet {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        Sheet {
            globals: uniform(device, "glass globals", GLOBALS_BYTES),
            compose_uniform: uniform(device, "glass compose", COMPOSE_BYTES),
            shapes: storage(
                device,
                "glass shapes",
                (SHAPE_BYTES * FIRST_CAPACITY) as u64,
            ),
            materials: storage(
                device,
                "glass materials",
                (MATERIAL_BYTES * FIRST_CAPACITY) as u64,
            ),
            groups: storage(
                device,
                "glass groups",
                (GROUP_BYTES * FIRST_CAPACITY) as u64,
            ),
            capacity: FIRST_CAPACITY,
            screen: (0, 0),
            content: None,
            pyramid: None,
            image: None,
            composed: None,
            valid: Vec::new(),
            compose_bind: None,
            first_bind: None,
            glass_bind: None,
            last_globals: Vec::new(),
            frame: Frame::default(),
            built: AtomicU64::new(0),
        }
    }

    /// Textures for a `size` px target (on a resize: every cached region goes).
    pub(super) fn ensure_size(&mut self, p: &Pipes, device: &wgpu::Device, size: (u32, u32)) {
        if self.screen == size && self.content.is_some() {
            return;
        }
        let (w, h) = half(size);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass content"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CONTENT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.first_bind = Some(sampled(device, &p.down_first, &p.sampler, &view));
        STATS
            .content_bytes
            .store(u64::from(w) * u64::from(h) * 4, Ordering::Relaxed);
        self.content = Some((texture, view));
        self.pyramid = Some(Pyramid::new(device, &p.down, &p.sampler, size));
        self.screen = size;
        self.composed = None;
        self.valid.clear();
        self.glass_bind = None;
    }

    /// The photo's backdrop copy on the GPU (uploaded once per handle); its id.
    pub(super) fn ensure_image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        handle: &Handle,
    ) -> Option<u64> {
        let Handle::Rgba {
            id,
            width,
            height,
            pixels,
        } = handle
        else {
            return None;
        };
        let key = {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            id.hash(&mut h);
            h.finish()
        };
        if self.image.as_ref().is_some_and(|(k, _, _)| *k == key) {
            return Some(key);
        }
        let (w, h) = (*width, *height);
        if w == 0 || h == 0 || pixels.len() < (w * h * 4) as usize {
            return None;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass backdrop"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CONTENT_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[..(w * h * 4) as usize],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.image = Some((key, texture, view));
        STATS.uploads.fetch_add(1, Ordering::Relaxed);
        Some(key)
    }

    /// Resolves the frame's backdrop: its source on the GPU and, when it differs from what the
    /// content texture holds, the compose pass's inputs. `false`: no glass this frame.
    pub(super) fn begin(
        &mut self,
        p: &Pipes,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        backdrop: &Backdrop,
        s: f32,
    ) -> bool {
        let (view, source_key, frame_size, encoded, used) = match &backdrop.source {
            Source::Image(handle) => {
                let Some(key) = self.ensure_image(device, queue, handle) else {
                    return false;
                };
                let (_, t, v) = self.image.as_ref().expect("uploaded above");
                (v.clone(), key, (t.width(), t.height()), false, [1.0; 2])
            }
            Source::Video => {
                let Ok(video) = VIDEO.lock() else {
                    return false;
                };
                let Some(v) = video.as_ref() else {
                    return false;
                };
                (v.view.clone(), v.seq, v.size, true, v.used)
            }
        };
        let at = match backdrop.source {
            // the frame letterboxed into the surface, as the video pass draws it
            // (a film turned by its rotation flag is shown with its sides swapped)
            Source::Video => contain(
                match backdrop.turns % 2 {
                    1 => (frame_size.1, frame_size.0),
                    _ => frame_size,
                },
                backdrop.at,
            ),
            Source::Image(_) => backdrop.at,
        };
        let (w, h) = (self.screen.0 as f32, self.screen.1 as f32);
        let dst = [
            at.x * s / w,
            at.y * s / h,
            (at.x + at.width) * s / w,
            (at.y + at.height) * s / h,
        ];
        let stage = linear(backdrop.stage);
        let key = {
            let mut hsh = std::collections::hash_map::DefaultHasher::new();
            source_key.hash(&mut hsh);
            for f in dst.iter().chain(stage.iter()) {
                f.to_bits().hash(&mut hsh);
            }
            backdrop.turns.hash(&mut hsh);
            self.screen.hash(&mut hsh);
            hsh.finish()
        };
        if self.composed != Some(key) {
            let mut bytes = Vec::with_capacity(COMPOSE_BYTES as usize);
            push4(&mut bytes, dst);
            push4(&mut bytes, [stage[0], stage[1], stage[2], 1.0]);
            push4(
                &mut bytes,
                [
                    f32::from(backdrop.turns % 4),
                    if encoded { 1.0 } else { 0.0 },
                    used[0],
                    used[1],
                ],
            );
            queue.write_buffer(&self.compose_uniform, 0, &bytes);
            self.compose_bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass compose"),
                layout: &p.compose.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.compose_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&p.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                ],
            }));
            self.composed = Some(key);
            self.valid.clear();
            self.frame.changed = true;
        }
        true
    }

    /// Writes the frame's buffers (all of them: a handful of entries) and the globals.
    pub(super) fn upload(&mut self, p: &Pipes, device: &wgpu::Device, queue: &wgpu::Queue, s: f32) {
        let count = self.frame.count;
        if count > self.capacity {
            let cap = count.next_power_of_two();
            self.shapes = storage(device, "glass shapes", (SHAPE_BYTES * cap) as u64);
            self.materials = storage(device, "glass materials", (MATERIAL_BYTES * cap) as u64);
            self.groups = storage(device, "glass groups", (GROUP_BYTES * cap) as u64);
            self.capacity = cap;
            self.glass_bind = None;
        }
        queue.write_buffer(&self.shapes, 0, &self.frame.shapes);
        queue.write_buffer(&self.materials, 0, &self.frame.materials);
        queue.write_buffer(&self.groups, 0, &self.frame.groups);
        let (w, h) = (self.screen.0 as f32, self.screen.1 as f32);
        let levels = self.pyramid.as_ref().map_or(1, |y| y.levels) as f32;
        let mut globals = Vec::with_capacity(GLOBALS_BYTES as usize);
        push4(&mut globals, [w, h, 1.0 / w, 1.0 / h]);
        // scheme: 1 light, 0 dark (the face follows the theme)
        let scheme = if self.frame.dark { 0.0 } else { 1.0 };
        push4(&mut globals, [s, levels, scheme, 0.0]);
        // the light straight above (liquid-rust's angle 0)
        push4(&mut globals, [0.0, -1.0, 0.0, 0.0]);
        push4(&mut globals, [0.0; 4]);
        if globals != self.last_globals {
            queue.write_buffer(&self.globals, 0, &globals);
            self.last_globals = globals;
        }
        if self.glass_bind.is_none()
            && let (Some((_, content)), Some(pyramid)) = (&self.content, &self.pyramid)
        {
            let entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.shapes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.groups.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&p.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(content),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&pyramid.full),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: self.materials.as_entire_binding(),
                },
            ];
            self.glass_bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass"),
                layout: &p.glass.get_bind_group_layout(0),
                entries: &entries,
            }));
        }
    }

    /// Records the compose and blur passes for the frame's pending regions.
    pub(super) fn rebuild(&self, p: &Pipes, encoder: &mut wgpu::CommandEncoder) {
        let regions = &self.frame.pending;
        let (Some((_, content)), Some(pyramid), Some(compose), Some(first)) = (
            &self.content,
            &self.pyramid,
            &self.compose_bind,
            &self.first_bind,
        ) else {
            return;
        };
        if regions.is_empty() {
            return;
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass compose"),
                color_attachments: &[Some(attachment(content))],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&p.compose);
            pass.set_bind_group(0, compose, &[]);
            let size = half(self.screen);
            // (level 0 reads the content 2 texels past its own margin)
            let margin = 2.0 * pyramid.margins().first().copied().unwrap_or(2.0) + 2.0;
            for r in regions {
                if scissor(&mut pass, expand(scale_bounds(*r, 0.5), margin), size) {
                    pass.draw(0..3, 0..1);
                }
            }
        }
        pyramid.build(p, encoder, first, regions);
        STATS.rebuilds.fetch_add(1, Ordering::Relaxed);
        let px: f32 = regions
            .iter()
            .map(|r| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0))
            .sum();
        STATS.rebuilt_px.fetch_add(px as u64, Ordering::Relaxed);
    }
}
