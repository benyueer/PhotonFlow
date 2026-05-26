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

        let mut pipeline = Self {
            passes: Vec::new(),
            uniform_buffer,
        };

        pipeline.add_exposure_pass(device);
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
}
