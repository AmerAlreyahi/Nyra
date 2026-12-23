use crate::graphics::{Antialiasing, Shell};
use crate::primitive;
use crate::quad;
use crate::text;
use crate::triangle;

use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct Engine {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) format: wgpu::TextureFormat,

    pub(crate) quad_pipeline: quad::Pipeline,
    pub(crate) text_pipeline: text::Pipeline,
    pub(crate) triangle_pipeline: triangle::Pipeline,
    #[cfg(any(feature = "image", feature = "svg"))]
    pub(crate) image_pipeline: crate::image::Pipeline,
    pub(crate) primitive_storage: Arc<RwLock<primitive::Storage>>,
    _shell: Shell,
}

impl Engine {
    pub fn new(
        _adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        antialiasing: Option<Antialiasing>, // TODO: Initialize AA pipelines lazily
        shell: Shell,
    ) -> Self {
        // NYRA: the pipelines are made side by side. Each compiles its shaders in the driver (on DX12
        // tens of ms apiece), and the window waits for all of them; one after another that was the
        // longest part of the app's start.
        let (quad_pipeline, text_pipeline, triangle_pipeline, image_pipeline) =
            std::thread::scope(|s| {
                let quad = s.spawn(|| quad::Pipeline::new(&device, format));
                let triangle = s.spawn(|| {
                    triangle::Pipeline::new(&device, format, antialiasing)
                });
                let image = s.spawn(|| {
                    #[cfg(any(feature = "image", feature = "svg"))]
                    {
                        let backend = _adapter.get_info().backend;

                        crate::image::Pipeline::new(&device, format, backend)
                    }
                });
                let text = text::Pipeline::new(&device, &queue, format);

                (
                    quad.join().expect("Create quad pipeline"),
                    text,
                    triangle.join().expect("Create triangle pipeline"),
                    image.join().expect("Create image pipeline"),
                )
            });
        #[cfg(not(any(feature = "image", feature = "svg")))]
        let () = image_pipeline;

        Self {
            format,

            quad_pipeline,
            text_pipeline,
            triangle_pipeline,

            #[cfg(any(feature = "image", feature = "svg"))]
            image_pipeline,

            primitive_storage: Arc::new(RwLock::new(
                primitive::Storage::default(),
            )),

            device,
            queue,
            _shell: shell,
        }
    }

    #[cfg(any(feature = "image", feature = "svg"))]
    pub fn create_image_cache(&self) -> crate::image::Cache {
        self.image_pipeline.create_cache(
            &self.device,
            &self.queue,
            &self._shell,
        )
    }

    pub fn trim(&mut self) {
        self.text_pipeline.trim();

        self.primitive_storage
            .write()
            .expect("primitive storage should be writable")
            .trim();
    }
}
