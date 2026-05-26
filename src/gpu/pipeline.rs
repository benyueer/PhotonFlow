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
        };

        pipeline.add_exposure_pass(device);
        pipeline.add_white_balance_pass(device);
        pipeline.add_curves_pass(device);
        pipeline.add_hsl_pass(device);
        pipeline.add_color_grading_pass(device);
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
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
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

        self.passes.push(ComputePass {
            name: "hsl".to_string(),
            pipeline: compute_pipeline,
            bind_group_layout,
            // 24 floats: 3 arrays of 8 (hue, saturation, luminance)
            params_size: 96,
        });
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
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        let pass = &self.passes[3];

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
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(pass.params_size as u64).unwrap()),
                    }),
                },
            ],
        });

        let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("HSL Compute Pass"),
            timestamp_writes: None,
        });

        compute_pass.set_pipeline(&pass.pipeline);
        compute_pass.set_bind_group(0, &bind_group, &[0]);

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
}
