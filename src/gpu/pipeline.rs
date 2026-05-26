use crate::data::document::AdjustmentStack;

/// Which ping-pong texture holds the final pipeline result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineOutput {
    /// No passes were active; render from source directly.
    Passthrough,
    /// Final result is in ping_a.
    PingA,
    /// Final result is in ping_b.
    PingB,
}

/// A single compute pass in the pipeline.
pub struct ComputePass {
    pub name: String,
    pub pipeline: wgpu::ComputePipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub params_size: u32,
}

/// GPU compute pipeline that chains multiple compute passes.
pub struct GpuComputePipeline {
    passes: Vec<ComputePass>,
    uniform_buffer: wgpu::Buffer,
    /// Separate storage buffer for curves LUT data (4 x 256 x f32 = 4096 bytes).
    curves_buffer: wgpu::Buffer,
    /// Separate storage buffer for HSL params (3 x 8 x f32 = 96 bytes).
    hsl_buffer: Option<wgpu::Buffer>,
}

/// 4KB uniform buffer — enough for many tiles with dynamic offsets.
const UNIFORM_BUFFER_SIZE: u64 = 4096;

impl GpuComputePipeline {
    pub fn new(device: &wgpu::Device) -> Self {
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Compute Uniform Buffer"),
            size: UNIFORM_BUFFER_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Curves LUT storage buffer: 4 channels x 256 entries x 4 bytes = 4096 bytes
        let curves_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Curves LUT Storage Buffer"),
            size: 4096,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut pipeline = Self {
            passes: Vec::new(),
            uniform_buffer,
            curves_buffer,
            hsl_buffer: None,
        };

        pipeline.add_exposure_pass(device);
        pipeline.add_white_balance_pass(device);
        pipeline.add_curves_pass(device);
        pipeline.add_hsl_pass(device);
        pipeline.add_color_grading_pass(device);
        pipeline.add_vignette_pass(device);
        pipeline.add_grain_pass(device);
        pipeline.add_sharpen_h_pass(device);
        pipeline.add_sharpen_v_pass(device);
        pipeline.add_denoise_pass(device);
        pipeline.add_lut_pass(device);
        pipeline.add_tone_map_pass(device);
        pipeline
    }

    fn add_exposure_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Exposure Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::EXPOSURE_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Exposure Bind Group Layout"),
            entries: &[
                // binding 0: input texture
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                // binding 1: output storage texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                // binding 2: uniform buffer (dynamic offset)
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Exposure Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Exposure Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "exposure".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 8 floats: exposure, contrast, highlights, shadows, whites, blacks, pad, pad
            params_size: 32,
        });
    }

    fn add_white_balance_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("White Balance Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::WHITE_BALANCE_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("White Balance Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("White Balance Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("White Balance Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "white_balance".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 4 floats: temperature, tint, pad.x, pad.y
            params_size: 16,
        });
    }

    fn add_curves_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Curves Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::CURVES_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Curves Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                // Curves uses a storage buffer (not uniform) — 4x256x4 = 4096 bytes
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Curves Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Curves Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "curves".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            params_size: 0, // uses storage buffer, not uniform
        });
    }

    fn add_hsl_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("HSL Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::HSL_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("HSL Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("HSL Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("HSL Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        // Create a dedicated storage buffer for HSL params (96 bytes: 3 × 8 × f32)
        let hsl_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HSL Params Buffer"),
            size: 96,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        self.passes.push(ComputePass {
            name: "hsl".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            params_size: 96,
        });
        self.hsl_buffer = Some(hsl_buffer);
    }

    fn add_color_grading_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Color Grading Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::COLOR_GRADING_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Color Grading Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Color Grading Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Color Grading Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "color_grading".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 8 floats: shadows_hue, shadows_sat, midtones_hue, midtones_sat,
            //           highlights_hue, highlights_sat, balance, pad
            params_size: 32,
        });
    }

    /// Get the uniform buffer.
    pub fn uniform_buffer(&self) -> &wgpu::Buffer {
        &self.uniform_buffer
    }

    /// Dispatch the exposure compute pass.
    ///
    /// `device` - wgpu device (needed to create bind groups)
    /// `encoder` - command encoder to record into
    /// `input_view` - source texture view (rgba8unorm sRGB)
    /// `output_view` - destination storage texture view (rgba16float)
    /// `width`, `height` - image dimensions
    pub fn dispatch_exposure(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[0];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Exposure Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Exposure Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]); // dynamic offset = 0

        // Dispatch workgroups: 8x8 workgroup size, ceil-divide dimensions
        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    /// Dispatch the white balance compute pass.
    pub fn dispatch_white_balance(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[1];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("White Balance Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("White Balance Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    /// Dispatch the curves compute pass.
    ///
    /// `curves_lut` - flat f32 array of 1024 entries (4 channels x 256 entries).
    ///                Values should be normalized to [0, 1].
    pub fn dispatch_curves(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        curves_lut: &[f32],
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[2];

        // Upload LUT data to the storage buffer
        let lut_bytes = bytemuck::cast_slice(curves_lut);
        queue.write_buffer(&self.curves_buffer, 0, lut_bytes);

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Curves Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.curves_buffer.as_entire_binding(),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Curves Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    /// Dispatch the HSL compute pass.
    pub fn dispatch_hsl(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        params: &[f32; 24],
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[3];
        let hsl_buf = self.hsl_buffer.as_ref().expect("HSL buffer not initialized");

        // Write params to the dedicated HSL storage buffer
        let param_bytes: &[u8] = bytemuck::cast_slice(params);
        queue.write_buffer(hsl_buf, 0, param_bytes);

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("HSL Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: hsl_buf.as_entire_binding(),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("HSL Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    /// Dispatch the color grading compute pass.
    pub fn dispatch_color_grading(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[4];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Color Grading Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Color Grading Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    // ── Vignette ──────────────────────────────────────────────────────

    fn add_vignette_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Vignette Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::VIGNETTE_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Vignette Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Vignette Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Vignette Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "vignette".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 4 floats: amount, midpoint, roundness, feather
            params_size: 16,
        });
    }

    /// Dispatch the vignette compute pass.
    pub fn dispatch_vignette(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[5];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Vignette Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Vignette Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    // ── Grain ─────────────────────────────────────────────────────────

    fn add_grain_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Grain Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::GRAIN_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Grain Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Grain Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Grain Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "grain".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 4 floats: amount, size, roughness, pad
            params_size: 16,
        });
    }

    /// Dispatch the grain compute pass.
    pub fn dispatch_grain(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[6];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Grain Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Grain Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    // ── Sharpen (separable: H pass + V pass) ──────────────────────────

    fn add_sharpen_h_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Sharpen H Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::SHARPEN_H_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Sharpen H Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Sharpen H Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Sharpen H Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "sharpen_h".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 4 floats: amount, radius, detail, pad
            params_size: 16,
        });
    }

    fn add_sharpen_v_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Sharpen V Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::SHARPEN_V_WGSL.into(),
            ),
        });

        // Vertical pass has 4 bindings: input, temp (H-blurred), output, uniform
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Sharpen V Bind Group Layout"),
            entries: &[
                // binding 0: original input texture
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                // binding 1: H-blurred intermediate texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                // binding 2: output storage texture
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                // binding 3: uniform buffer
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Sharpen V Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Sharpen V Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "sharpen_v".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 4 floats: amount, radius, detail, pad
            params_size: 16,
        });
    }

    /// Dispatch the sharpen compute pass (separable Gaussian USM).
    ///
    /// Requires two internal compute dispatches:
    /// 1. Horizontal Gaussian blur (input -> temp)
    /// 2. Vertical Gaussian blur + USM application (input + temp -> output)
    ///
    /// `temp_view` - intermediate rgba16float texture for the H-blur result.
    pub fn dispatch_sharpen(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        temp_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        // Pass 1: Horizontal blur (input -> temp)
        {
            let pass = &self.passes[7]; // sharpen_h

            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Sharpen H Bind Group"),
                layout: &pass.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(input_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(temp_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.uniform_buffer,
                            offset: 0,
                            size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                        }),
                    },
                ],
            });

            let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Sharpen H Compute Pass"),
                timestamp_writes: None,
            });

            compute_pass.set_pipeline(&pass.pipeline);
            compute_pass.set_bind_group(0, &bind_group, &[0]);

            let workgroups_x = (width + 7) / 8;
            let workgroups_y = (height + 7) / 8;
            compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
        }

        // Pass 2: Vertical blur + USM (input + temp -> output)
        {
            let pass = &self.passes[8]; // sharpen_v

            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Sharpen V Bind Group"),
                layout: &pass.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(input_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(temp_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(output_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.uniform_buffer,
                            offset: 0,
                            size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                        }),
                    },
                ],
            });

            let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Sharpen V Compute Pass"),
                timestamp_writes: None,
            });

            compute_pass.set_pipeline(&pass.pipeline);
            compute_pass.set_bind_group(0, &bind_group, &[0]);

            let workgroups_x = (width + 7) / 8;
            let workgroups_y = (height + 7) / 8;
            compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
        }
    }

    // ── Denoise ───────────────────────────────────────────────────────

    fn add_denoise_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Denoise Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::DENOISE_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Denoise Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Denoise Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Denoise Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "denoise".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 4 floats: luminance, color, detail, pad
            params_size: 16,
        });
    }

    /// Dispatch the denoise (bilateral filter) compute pass.
    pub fn dispatch_denoise(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[9];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Denoise Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Denoise Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    // ── LUT (3D texture lookup) ──────────────────────────────────────

    fn add_lut_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("LUT Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::LUT_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("LUT Bind Group Layout"),
            entries: &[
                // binding 0: input texture
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                // binding 1: output storage texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                // binding 2: 3D LUT texture
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D3,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                // binding 3: sampler for LUT trilinear interpolation
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // binding 4: uniform buffer (dynamic offset)
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("LUT Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("LUT Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "lut".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 8 floats: intensity, pad (vec3 requires 16-byte alignment → struct is 32 bytes)
            params_size: 32,
        });
    }

    /// Dispatch the LUT (3D texture lookup) compute pass.
    ///
    /// `lut_view` - 3D texture view containing the LUT data
    /// `lut_sampler` - sampler for trilinear interpolation of the LUT
    pub fn dispatch_lut(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        lut_view: &wgpu::TextureView,
        lut_sampler: &wgpu::Sampler,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[10];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("LUT Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(lut_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(lut_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("LUT Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    // ── Tone Map (ACES / Reinhard / Linear) ─────────────────────────

    fn add_tone_map_pass(&mut self, device: &wgpu::Device) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Tone Map Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::TONE_MAP_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Tone Map Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Tone Map Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Tone Map Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        self.passes.push(ComputePass {
            name: "tone_map".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 8 ints: method, pad (vec3 requires 16-byte alignment → struct is 32 bytes)
            params_size: 32,
        });
    }

    /// Dispatch the tone mapping compute pass (always the last pass).
    pub fn dispatch_tone_map(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[11];

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Tone Map Bind Group"),
            layout: &pass.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("Tone Map Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

        let workgroups_x = (width + 7) / 8;
        let workgroups_y = (height + 7) / 8;
        compute_pass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
    }

    // ── Full Pipeline ────────────────────────────────────────────────

    /// Interpolate a curve defined by control points into a 256-entry LUT.
    /// Control points are `[input, output]` pairs normalized to `[0, 1]`.
    fn interpolate_curve(points: &[[f32; 2]]) -> [f32; 256] {
        let mut lut = [0.0f32; 256];
        if points.is_empty() {
            for i in 0..256 {
                lut[i] = i as f32 / 255.0;
            }
            return lut;
        }
        if points.len() == 1 {
            for i in 0..256 {
                lut[i] = points[0][1];
            }
            return lut;
        }

        let mut sorted: Vec<[f32; 2]> = points.to_vec();
        sorted.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));

        for i in 0..256 {
            let x = i as f32 / 255.0;
            if x <= sorted[0][0] {
                lut[i] = sorted[0][1];
            } else if x >= sorted[sorted.len() - 1][0] {
                lut[i] = sorted[sorted.len() - 1][1];
            } else {
                for j in 0..sorted.len() - 1 {
                    if x >= sorted[j][0] && x <= sorted[j + 1][0] {
                        let denom = sorted[j + 1][0] - sorted[j][0];
                        let t = if denom > 0.0 { (x - sorted[j][0]) / denom } else { 0.0 };
                        lut[i] = sorted[j][1] + t * (sorted[j + 1][1] - sorted[j][1]);
                        break;
                    }
                }
            }
        }
        lut
    }

    /// Build a 4-channel x 256-entry f32 LUT from curve control points.
    /// Layout: [r0..r255, g0..g255, b0..b255, rgb0..rgb255].
    fn build_curves_lut(curves: &crate::data::document::Curves) -> [f32; 1024] {
        let mut lut = [0.0f32; 1024];

        let rgb_lut = Self::interpolate_curve(&curves.rgb);
        let red_lut = Self::interpolate_curve(&curves.red);
        let green_lut = Self::interpolate_curve(&curves.green);
        let blue_lut = Self::interpolate_curve(&curves.blue);

        // Apply RGB master curve to each channel
        for i in 0..256 {
            let base = rgb_lut[i];
            lut[i] = red_lut[i] * base;           // R channel
            lut[256 + i] = green_lut[i] * base;   // G channel
            lut[512 + i] = blue_lut[i] * base;    // B channel
            lut[768 + i] = base;                   // RGB master
        }
        lut
    }

    /// Dispatch all active compute passes in the correct pipeline order,
    /// alternating between `ping_a` and `ping_b` textures (ping-pong).
    ///
    /// Returns which texture contains the final result.
    pub fn dispatch_full_pipeline(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source_view: &wgpu::TextureView,
        ping_a: &wgpu::TextureView,
        ping_b: &wgpu::TextureView,
        temp_sharpen: &wgpu::TextureView,
        stack: &AdjustmentStack,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
    ) -> PipelineOutput {
        // Collect active pass indices in pipeline order:
        //   WB(1) -> Exposure(0) -> Curves(2) -> HSL(3) -> ColorGrading(4)
        //   -> Vignette(5) -> Grain(6) -> Sharpen(7) -> Denoise(9)
        //   -> LUT(10) -> ToneMap(11)
        let mut active: Vec<usize> = Vec::with_capacity(12);

        if stack.white_balance.is_some()   { active.push(1); }
        if stack.exposure.is_some()        { active.push(0); }
        if stack.curves.is_some()          { active.push(2); }
        if stack.hsl.is_some()             { active.push(3); }
        if stack.color_grading.is_some()   { active.push(4); }
        if stack.vignette.is_some()        { active.push(5); }
        if stack.grain.is_some()           { active.push(6); }
        if stack.sharpen.is_some()         { active.push(7); }
        if stack.denoise.is_some()         { active.push(9); }
        if stack.lut.is_some()             { active.push(10); }
        // ToneMap only when there are actual adjustments
        if !active.is_empty() {
            active.push(11);
        }

        if active.is_empty() {
            return PipelineOutput::Passthrough;
        }

        let mut output_to_a = true;
        let mut first = true;

        for &pass_idx in &active {
            // Determine input texture view
            let input: &wgpu::TextureView = if first {
                source_view
            } else if output_to_a {
                ping_b
            } else {
                ping_a
            };

            // Determine output texture view
            let output: &wgpu::TextureView = if output_to_a {
                ping_a
            } else {
                ping_b
            };

            match pass_idx {
                0 => { // Exposure
                    if let Some(ref exp) = stack.exposure {
                        // When Exposure is the first pass, input is sRGB and needs decode.
                        // When a prior pass (WB) already decoded, input is linear.
                        let needs_srgb_decode: f32 = if first { 1.0 } else { 0.0 };
                        let params: [f32; 8] = [
                            exp.exposure, exp.contrast, exp.highlights,
                            exp.shadows, exp.whites, exp.blacks, needs_srgb_decode, 0.0,
                        ];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    }
                    self.dispatch_exposure(device, encoder, input, output, width, height);
                }
                1 => { // White Balance
                    if let Some(ref wb) = stack.white_balance {
                        let params: [f32; 4] = [wb.temperature, wb.tint, 0.0, 0.0];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    }
                    self.dispatch_white_balance(device, encoder, input, output, width, height);
                }
                2 => { // Curves (uses storage buffer, not uniform)
                    if let Some(ref curves) = stack.curves {
                        let lut = Self::build_curves_lut(curves);
                        self.dispatch_curves(
                            device, encoder, input, output, &lut, queue, width, height,
                        );
                    }
                }
                3 => { // HSL
                    let params = if let Some(ref hsl) = stack.hsl {
                        let mut p = [0.0f32; 24];
                        p[0..8].copy_from_slice(&hsl.hue);
                        p[8..16].copy_from_slice(&hsl.saturation);
                        p[16..24].copy_from_slice(&hsl.luminance);
                        p
                    } else {
                        [0.0f32; 24]
                    };
                    self.dispatch_hsl(device, queue, encoder, input, output, &params, width, height);
                }
                4 => { // Color Grading
                    if let Some(ref cg) = stack.color_grading {
                        let params: [f32; 8] = [
                            cg.shadows_hue, cg.shadows_saturation,
                            cg.midtones_hue, cg.midtones_saturation,
                            cg.highlights_hue, cg.highlights_saturation,
                            cg.balance, 0.0,
                        ];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    }
                    self.dispatch_color_grading(device, encoder, input, output, width, height);
                }
                5 => { // Vignette
                    if let Some(ref v) = stack.vignette {
                        let params: [f32; 4] = [v.amount, v.midpoint, v.roundness, v.feather];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    }
                    self.dispatch_vignette(device, encoder, input, output, width, height);
                }
                6 => { // Grain
                    if let Some(ref g) = stack.grain {
                        let params: [f32; 4] = [g.amount, g.size, g.roughness, 0.0];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    }
                    self.dispatch_grain(device, encoder, input, output, width, height);
                }
                7 => { // Sharpen (separable H + V)
                    if let Some(ref s) = stack.sharpen {
                        let params: [f32; 4] = [s.amount, s.radius, s.detail, 0.0];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                        self.dispatch_sharpen(
                            device, encoder, input, temp_sharpen, output, width, height,
                        );
                    }
                }
                9 => { // Denoise
                    if let Some(ref d) = stack.denoise {
                        let params: [f32; 4] = [d.luminance, d.color, d.detail, 0.0];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    }
                    self.dispatch_denoise(device, encoder, input, output, width, height);
                }
                10 => { // LUT (3D texture lookup)
                    // Skip if no LUT data is loaded; don't toggle ping-pong
                    if stack.lut.as_ref().and_then(|l| l.lut_data.as_ref()).is_none() {
                        continue;
                    }
                    if let Some(ref lut_adj) = stack.lut {
                        let params: [f32; 8] = [lut_adj.intensity / 100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    }
                    // LUT requires a 3D texture + sampler -- skip dispatch for now
                    // until 3D texture management is wired up.
                    continue;
                }
                11 => { // ToneMap (always active, always last)
                    let params: [i32; 8] = [0, 0, 0, 0, 0, 0, 0, 0]; // method=0 (ACES), 32 bytes for vec3 alignment
                    queue.write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&params));
                    self.dispatch_tone_map(device, encoder, input, output, width, height);
                }
                _ => {}
            }

            first = false;
            output_to_a = !output_to_a;
        }

        // After the loop, output_to_a was toggled after the last write.
        // The last write went to ping_a if output_to_a is now false.
        if !output_to_a { PipelineOutput::PingA } else { PipelineOutput::PingB }
    }
}
