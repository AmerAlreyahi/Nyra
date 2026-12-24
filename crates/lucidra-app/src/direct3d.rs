// SPDX-License-Identifier: GPL-3.0-or-later
//! The window's graphics on Windows: Direct3D 11 (ADR 0030, `vendor/wgpu-hal/src/dx11`), started before
//! anything else needs it.
use iced::wgpu;
use iced::wgpu::hal::dx11;

/// Every shader of the app, compiled (`tests/shaders_ahead.rs` fails when it is not up to date).
#[doc(hidden)]
pub static SHADERS: &[u8] = include_bytes!("direct3d/shaders.bin");

/// Makes the device on its own thread and hands over the compiled shaders. Before the window is made.
pub fn start() {
    if std::env::var("WGPU_BACKEND").is_ok_and(|b| b.eq_ignore_ascii_case("gl")) {
        dx11::compiled_ahead(SHADERS);
        let saving = std::env::var("WGPU_POWER_PREF");
        dx11::wake(saving.is_ok_and(|p| p.trim().eq_ignore_ascii_case("low")));
    }
}

/// The film's pipeline alone, for `tests/shaders_ahead.rs`.
#[doc(hidden)]
pub fn film_pipeline(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) {
    use iced::widget::shader::Pipeline as _;
    crate::view::surface::Pipeline::new(device, queue, format);
}

#[cfg(test)]
mod tests {
    use super::*;
    use lucidra_kit::testing::gpu;

    fn device() -> (wgpu::Device, wgpu::Queue) {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::GL,
            ..Default::default()
        });
        let adapter =
            gpu::block_on(instance.request_adapter(&Default::default())).expect("adapter");
        gpu::block_on(adapter.request_device(&Default::default())).expect("device")
    }

    /// Two things Direct3D 11 does not say it ignores: part of a constant buffer written alone, and the
    /// number of the first vertex and instance (both drew nothing, or every glass as the first one). The
    /// second of two stored shapes, moved by a constant written on its own, from the fifth vertex on.
    #[test]
    fn parts_of_constants_and_first_instances_reach_the_shader() {
        const SHADER: &str = "
            struct Shape { colour: vec4<f32>, at: vec2<f32>, size: vec2<f32> }
            struct Moved { unused: vec4<f32>, by: vec4<f32> }
            struct Out { @builtin(position) at: vec4<f32>, @location(0) colour: vec4<f32> }
            @group(0) @binding(0) var<uniform> moved: Moved;
            @group(0) @binding(1) var<storage, read> shapes: array<Shape>;
            @vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) n: u32) -> Out {
                let corner = vec2(f32((v - 4u) & 1u), f32((v - 4u) >> 1u));
                let s = shapes[n];
                return Out(vec4(s.at + corner * s.size, 0.0, 1.0) + moved.by, s.colour);
            }
            @fragment fn fs(in: Out) -> @location(0) vec4<f32> { return in.colour; }";
        let (device, queue) = device();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview: None,
            cache: None,
        });
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let bytes = |f: &[f32]| f.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>();
        let moved = buffer(32, wgpu::BufferUsages::UNIFORM);
        queue.write_buffer(&moved, 16, &bytes(&[0.5, 0.0, 0.0, 0.0]));
        let shapes = buffer(64, wgpu::BufferUsages::STORAGE);
        let (red, green) = ([1.0, 0.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]);
        let both = [
            &red[..],
            &[-1.0, -1.0, 2.0, 2.0],
            &green,
            &[-1.0, -1.0, 1.0, 2.0],
        ]
        .concat();
        queue.write_buffer(&shapes, 0, &bytes(&both));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: moved.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: shapes.as_entire_binding(),
                },
            ],
        });
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 64,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let read = buffer(256, wgpu::BufferUsages::MAP_READ);
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(4..8, 1..2);
        }
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: Default::default(),
            },
            target.size(),
        );
        queue.submit([encoder.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("done");
        let row = read.slice(..).get_mapped_range();
        // (the green half, a quarter to the right: columns 16 to 47)
        let greens: Vec<usize> = (0..64).filter(|x| row[x * 4 + 1] == 255).collect();
        assert_eq!(greens, (16..48).collect::<Vec<_>>());
    }
}
