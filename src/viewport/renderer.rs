use wgpu::util::DeviceExt;
use crate::gpu::GpuContext;
use crate::gpu::pipeline::{GpuComputePipeline, PipelineOutput};
use crate::data::document::AdjustmentStack;

pub struct ViewportRenderer {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    render_pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    texture_bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    // GPU compute pipeline for adjustments
    compute_pipeline: GpuComputePipeline,
    // Persistent source texture (uploaded once per image load)
    source_texture: Option<wgpu::Texture>,
    // Compute output texture (rgba16float, written by compute shader)
    compute_output: Option<wgpu::Texture>,
    // Ping-pong textures for the full pipeline (rgba16float)
    ping_a: Option<wgpu::Texture>,
    ping_b: Option<wgpu::Texture>,
    // Temporary texture for separable sharpen (rgba16float)
    temp_sharpen: Option<wgpu::Texture>,
    // CPU readback output texture (rgba8unorm, rendered from final pipeline result)
    output_texture_rgba8: Option<wgpu::Texture>,
    // Staging buffer for GPU→CPU readback
    staging_buffer: Option<wgpu::Buffer>,
    // Pending adjustment stack (set by UI, consumed by callback prepare())
    pending_stack: Option<AdjustmentStack>,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    tex_coords: [f32; 2],
}

impl ViewportRenderer {
    pub async fn new(_target: &wgpu::TextureView, format: wgpu::TextureFormat) -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });

        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }).await.unwrap();

        let (device, queue) = adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("Viewport Renderer"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            },
        ).await.unwrap();

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Tile Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/tile.wgsl").into()),
        });

        let texture_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
            label: Some("texture_bind_group_layout"),
        });

        let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[&texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Vertex::desc()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        });

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Vertex Buffer"),
            contents: bytemuck::cast_slice(&VERTICES),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Index Buffer"),
            contents: bytemuck::cast_slice(&INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });

        // Create sampler once, reuse every frame (GPU objects are expensive)
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        // Create the GPU compute pipeline (exposure shader)
        let compute_pipeline = GpuComputePipeline::new(&device);

        Self {
            device,
            queue,
            render_pipeline,
            vertex_buffer,
            index_buffer,
            texture_bind_group_layout,
            sampler,
            compute_pipeline,
            source_texture: None,
            compute_output: None,
            ping_a: None,
            ping_b: None,
            temp_sharpen: None,
            output_texture_rgba8: None,
            staging_buffer: None,
            pending_stack: None,
        }
    }

    /// Create a new ViewportRenderer from an existing GpuContext (shared device/queue).
    pub fn from_context(
        ctx: &GpuContext,
        format: wgpu::TextureFormat,
    ) -> Self {
        let device = &ctx.device;
        let queue = &ctx.queue;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Tile Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/tile.wgsl").into()),
        });

        let texture_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
            label: Some("texture_bind_group_layout"),
        });

        let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[&texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Vertex::desc()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        });

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Vertex Buffer"),
            contents: bytemuck::cast_slice(&VERTICES),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Index Buffer"),
            contents: bytemuck::cast_slice(&INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let compute_pipeline = GpuComputePipeline::new(device);

        Self {
            device: device.clone(),
            queue: queue.clone(),
            render_pipeline,
            vertex_buffer,
            index_buffer,
            texture_bind_group_layout,
            sampler,
            compute_pipeline,
            source_texture: None,
            compute_output: None,
            ping_a: None,
            ping_b: None,
            temp_sharpen: None,
            output_texture_rgba8: None,
            staging_buffer: None,
            pending_stack: None,
        }
    }

    /// Get a reference to the underlying device.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Get a reference to the underlying queue.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Upload source image data to a persistent GPU texture.
    /// Call this once when a new image is loaded.
    pub fn upload_source_image(&mut self, data: &[u8], width: u32, height: u32) {
        // Create source texture (rgba8unorm sRGB, copy-dst for uploads)
        self.source_texture = Some(self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Source Image"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        }));

        // Upload pixel data
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: self.source_texture.as_ref().unwrap(),
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        // Create compute output texture (rgba16float, writable by compute shader, readable by render)
        self.compute_output = Some(self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Compute Output"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }));

        // Create ping-pong textures for the full pipeline
        let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let usage = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING;

        self.ping_a = Some(self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Ping A"), size: extent, mip_level_count: 1,
            sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float, usage, view_formats: &[],
        }));
        self.ping_b = Some(self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Ping B"), size: extent, mip_level_count: 1,
            sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float, usage, view_formats: &[],
        }));
        self.temp_sharpen = Some(self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Temp Sharpen"), size: extent, mip_level_count: 1,
            sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float, usage, view_formats: &[],
        }));

        // RGBA8 output texture for CPU readback (render target from final pipeline result)
        self.output_texture_rgba8 = Some(self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("CPU Readback Output"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        }));

        // Staging buffer for GPU→CPU readback
        let bytes_per_row = 4 * width;
        let padded_bytes_per_row = (bytes_per_row + 255) & !255;
        let buffer_size = (padded_bytes_per_row * height) as u64;
        self.staging_buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Readback Staging Buffer"),
            size: buffer_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
    }

    /// Dispatch the exposure compute shader and render the result to the target.
    ///
    /// `target` - the surface texture view to render to
    /// `exposure_params` - [exposure, contrast, highlights, shadows, whites, blacks]
    pub fn render_with_exposure(
        &self,
        target: &wgpu::TextureView,
        exposure_params: [f32; 6],
    ) {
        let source = self.source_texture.as_ref().expect("No source image uploaded");
        let output = self.compute_output.as_ref().expect("No compute output texture");

        let width = source.width();
        let height = source.height();

        let source_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let output_view = output.create_view(&wgpu::TextureViewDescriptor::default());

        // Write exposure params to uniform buffer
        // Layout: [exposure, contrast, highlights, shadows, whites, blacks, needs_srgb_decode, pad]
        let mut uniform_data = [0.0f32; 8];
        uniform_data[..6].copy_from_slice(&exposure_params);
        uniform_data[6] = 1.0; // reading directly from sRGB source texture
        let uniform_bytes = bytemuck::cast_slice::<f32, u8>(&uniform_data);
        self.queue.write_buffer(
            self.compute_pipeline.uniform_buffer(),
            0,
            uniform_bytes,
        );

        // Create command encoder for both compute and render passes
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Compute + Render Encoder"),
        });

        // Dispatch compute: source -> compute_output
        self.compute_pipeline.dispatch_exposure(
            &self.device,
            &mut encoder,
            &source_view,
            &output_view,
            width,
            height,
        );

        // Render: sample compute_output -> target
        let render_texture_view = output.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&render_texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
            label: Some("render_bind_group"),
        });

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.1,
                            g: 0.1,
                            b: 0.1,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            render_pass.draw_indexed(0..6, 0, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
    }

    /// Dispatch the full 12-pass compute pipeline and render the result.
    ///
    /// This is the primary render path. It:
    /// 1. Dispatches all active passes in order (WB, Exposure, Curves, ...)
    /// 2. Ping-pongs between two intermediate textures
    /// 3. Renders the final result to the surface target
    pub fn render_with_pipeline(
        &self,
        target: &wgpu::TextureView,
        stack: &AdjustmentStack,
    ) {
        let source = self.source_texture.as_ref().expect("No source image uploaded");
        let ping_a = self.ping_a.as_ref().expect("No ping_a texture");
        let ping_b = self.ping_b.as_ref().expect("No ping_b texture");
        let temp = self.temp_sharpen.as_ref().expect("No temp_sharpen texture");

        let width = source.width();
        let height = source.height();

        let source_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let ping_a_view = ping_a.create_view(&wgpu::TextureViewDescriptor::default());
        let ping_b_view = ping_b.create_view(&wgpu::TextureViewDescriptor::default());
        let temp_view = temp.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Full Pipeline Encoder"),
        });

        let output = self.compute_pipeline.dispatch_full_pipeline(
            &self.device,
            &mut encoder,
            &source_view,
            &ping_a_view,
            &ping_b_view,
            &temp_view,
            stack,
            &self.queue,
            width,
            height,
        );

        // Determine which texture to render from
        let render_source = match output {
            PipelineOutput::Passthrough => source,
            PipelineOutput::PingA => ping_a,
            PipelineOutput::PingB => ping_b,
        };

        let render_view = render_source.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&render_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
            label: Some("pipeline_render_bind_group"),
        });

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Pipeline Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.1,
                            g: 0.1,
                            b: 0.1,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            render_pass.draw_indexed(0..6, 0, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
    }

    /// Run the full compute pipeline and read back the result as RGBA8 bytes (CPU).
    ///
    /// This is the GPU→CPU bridge: dispatches all active compute passes,
    /// renders the final result to an RGBA8 texture, copies to a staging
    /// buffer, and maps it for CPU readback. Returns RGBA pixel bytes.
    pub fn render_and_readback(
        &self,
        stack: &AdjustmentStack,
    ) -> Vec<u8> {
        let source = self.source_texture.as_ref().expect("No source image");
        let ping_a = self.ping_a.as_ref().expect("No ping_a");
        let ping_b = self.ping_b.as_ref().expect("No ping_b");
        let temp = self.temp_sharpen.as_ref().expect("No temp_sharpen");
        let output_rgba8 = self.output_texture_rgba8.as_ref().expect("No output_texture_rgba8");
        let staging = self.staging_buffer.as_ref().expect("No staging_buffer");

        let width = source.width();
        let height = source.height();

        let source_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let ping_a_view = ping_a.create_view(&wgpu::TextureViewDescriptor::default());
        let ping_b_view = ping_b.create_view(&wgpu::TextureViewDescriptor::default());
        let temp_view = temp.create_view(&wgpu::TextureViewDescriptor::default());
        let output_view = output_rgba8.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Readback Pipeline Encoder"),
        });

        // Dispatch the full compute pipeline (ping-pong between A/B)
        let pipeline_output = self.compute_pipeline.dispatch_full_pipeline(
            &self.device,
            &mut encoder,
            &source_view,
            &ping_a_view,
            &ping_b_view,
            &temp_view,
            stack,
            &self.queue,
            width,
            height,
        );

        // Determine which texture holds the final result
        let result_texture = match pipeline_output {
            PipelineOutput::Passthrough => source,
            PipelineOutput::PingA => ping_a,
            PipelineOutput::PingB => ping_b,
        };

        // Render the result to the RGBA8 output texture
        let result_view = result_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&result_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
            label: Some("readback_render_bind_group"),
        });

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Readback Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            render_pass.draw_indexed(0..6, 0, 0..1);
        }

        // Copy from RGBA8 output texture to staging buffer
        let bytes_per_row = 4 * width;
        let padded_bytes_per_row = (bytes_per_row + 255) & !255;
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: output_rgba8,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        self.queue.submit(std::iter::once(encoder.finish()));

        // Map the staging buffer and read back pixels
        let buffer_slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });

        // Spin-wait for the mapping to complete
        let _ = self.device.poll(wgpu::PollType::Wait);

        if rx.recv().ok().and_then(|r| r.ok()).is_some() {
            let data = buffer_slice.get_mapped_range();
            let mut pixels = Vec::with_capacity((width * height * 4) as usize);
            for row in 0..height {
                let row_start = (row * padded_bytes_per_row) as usize;
                let row_end = row_start + (bytes_per_row as usize);
                pixels.extend_from_slice(&data[row_start..row_end]);
            }
            drop(data);
            staging.unmap();
            pixels
        } else {
            staging.unmap();
            Vec::new()
        }
    }

    // --- Legacy API (kept for backward compatibility) ---

    pub fn create_tile_texture(&self, width: u32, height: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Tile Texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    pub fn upload_tile(&self, texture: &wgpu::Texture, data: &[u8], width: u32, height: u32) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn render_tile(
        &self,
        target: &wgpu::TextureView,
        tile_texture: &wgpu::Texture,
    ) {
        let texture_view = tile_texture.create_view(&wgpu::TextureViewDescriptor::default());

        // Use cached sampler (don't recreate every frame)
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
            label: Some("tile_bind_group"),
        });

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Render Encoder"),
        });

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.1,
                            g: 0.1,
                            b: 0.1,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            render_pass.draw_indexed(0..6, 0, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
    }

    // ── PaintCallback integration ──

    /// Set the adjustment stack and mark compute as needing to run.
    pub fn set_stack(&mut self, stack: AdjustmentStack) {
        self.pending_stack = Some(stack);
    }

    /// Get the pending adjustment stack (for callback prepare()).
    pub fn pending_stack(&self) -> Option<&AdjustmentStack> {
        self.pending_stack.as_ref()
    }

    /// Dispatch the compute pipeline and return the output texture view.
    /// The result stays on GPU — no CPU readback.
    pub fn dispatch_compute(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        stack: &AdjustmentStack,
        queue: &wgpu::Queue,
    ) -> wgpu::TextureView {
        let source = self.source_texture.as_ref().expect("No source image");
        let ping_a = self.ping_a.as_ref().expect("No ping_a");
        let ping_b = self.ping_b.as_ref().expect("No ping_b");
        let temp = self.temp_sharpen.as_ref().expect("No temp_sharpen");

        let width = source.width();
        let height = source.height();

        let source_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let ping_a_view = ping_a.create_view(&wgpu::TextureViewDescriptor::default());
        let ping_b_view = ping_b.create_view(&wgpu::TextureViewDescriptor::default());
        let temp_view = temp.create_view(&wgpu::TextureViewDescriptor::default());

        let output = self.compute_pipeline.dispatch_full_pipeline(
            device,
            encoder,
            &source_view,
            &ping_a_view,
            &ping_b_view,
            &temp_view,
            stack,
            queue,
            width,
            height,
        );

        match output {
            PipelineOutput::Passthrough => source_view,
            PipelineOutput::PingA => ping_a_view,
            PipelineOutput::PingB => ping_b_view,
        }
    }
}

const VERTICES: &[Vertex] = &[
    Vertex { position: [-1.0, -1.0, 0.0], tex_coords: [0.0, 1.0] },
    Vertex { position: [1.0, -1.0, 0.0], tex_coords: [1.0, 1.0] },
    Vertex { position: [1.0, 1.0, 0.0], tex_coords: [1.0, 0.0] },
    Vertex { position: [-1.0, 1.0, 0.0], tex_coords: [0.0, 0.0] },
];

const INDICES: &[u16] = &[0, 1, 2, 0, 2, 3];

impl Vertex {
    fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 3]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
            ],
        }
    }
}
