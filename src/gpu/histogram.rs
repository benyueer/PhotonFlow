/// GPU histogram computation using compute shaders with atomic operations.
///
/// Builds a 256-bin histogram per channel (R, G, B) from an input texture.
/// Uses a single dispatch with global atomics for simplicity.
pub struct GpuHistogram {
    pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    /// Contiguous buffer holding three 256-entry u32 arrays: [R | G | B].
    hist_buffer: wgpu::Buffer,
    /// Staging buffer for CPU readback (MAP_READ + COPY_DST).
    staging_buffer: wgpu::Buffer,
}

/// 256 bins x 4 bytes per bin, per channel.
const CHANNEL_BYTES: u64 = 256 * 4;
/// Total histogram buffer size: 3 channels.
const HIST_BUFFER_SIZE: u64 = CHANNEL_BYTES * 3;

impl GpuHistogram {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Histogram Compute Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::gpu::shaders::HISTOGRAM_WGSL.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Histogram Bind Group Layout"),
            entries: &[
                // binding 0: input texture (tone-mapped output)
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
                // binding 1: R histogram (256 x u32 = 1024 bytes)
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 2: G histogram (256 x u32 = 1024 bytes)
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 3: B histogram (256 x u32 = 1024 bytes)
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Histogram Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Histogram Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("cs_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        // Single contiguous buffer: [R: 256 bins | G: 256 bins | B: 256 bins]
        let hist_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Histogram Buffer"),
            size: HIST_BUFFER_SIZE,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        // Staging buffer for CPU readback
        let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Histogram Staging Buffer"),
            size: HIST_BUFFER_SIZE,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipeline,
            bind_group_layout,
            hist_buffer,
            staging_buffer,
        }
    }

    /// Dispatch the histogram compute shader.
    ///
    /// `input_view` — texture view of the image to histogram (typically the
    ///   tone-mapped output in rgba16float).
    /// `width`, `height` — image dimensions in pixels.
    ///
    /// Call `read_result()` after the GPU finishes to retrieve the bin counts.
    pub fn dispatch(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        // Zero the histogram buffer before accumulation
        queue.write_buffer(&self.hist_buffer, 0, &vec![0u8; HIST_BUFFER_SIZE as usize]);

        // Bind each channel to its own 1024-byte sub-range of the contiguous buffer
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Histogram Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.hist_buffer,
                        offset: 0,
                        size: Some(wgpu::BufferSize::new(CHANNEL_BYTES).unwrap()),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.hist_buffer,
                        offset: CHANNEL_BYTES,
                        size: Some(wgpu::BufferSize::new(CHANNEL_BYTES).unwrap()),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.hist_buffer,
                        offset: CHANNEL_BYTES * 2,
                        size: Some(wgpu::BufferSize::new(CHANNEL_BYTES).unwrap()),
                    }),
                },
            ],
        });

        {
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Histogram Compute Pass"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&self.pipeline);
            cpass.set_bind_group(0, &bind_group, &[]);
            cpass.dispatch_workgroups((width + 7) / 8, (height + 7) / 8, 1);
        }

        // Copy histogram results to staging for CPU readback
        encoder.copy_buffer_to_buffer(
            &self.hist_buffer, 0,
            &self.staging_buffer, 0,
            HIST_BUFFER_SIZE,
        );
    }

    /// Read the histogram results from the GPU. Blocks until the copy completes.
    ///
    /// Returns `(hist_r, hist_g, hist_b)` — each a 256-element array of bin counts.
    pub fn read_result(&self, device: &wgpu::Device) -> ([u32; 256], [u32; 256], [u32; 256]) {
        let slice = self.staging_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        let _ = device.poll(wgpu::PollType::Wait);
        rx.recv().unwrap().unwrap();

        let data = slice.get_mapped_range();
        let mut hist_r = [0u32; 256];
        let mut hist_g = [0u32; 256];
        let mut hist_b = [0u32; 256];

        for i in 0..256 {
            let off = i * 4;
            hist_r[i] = u32::from_le_bytes([data[off], data[off+1], data[off+2], data[off+3]]);
            let off_g = 1024 + off;
            hist_g[i] = u32::from_le_bytes([data[off_g], data[off_g+1], data[off_g+2], data[off_g+3]]);
            let off_b = 2048 + off;
            hist_b[i] = u32::from_le_bytes([data[off_b], data[off_b+1], data[off_b+2], data[off_b+3]]);
        }

        drop(data);
        self.staging_buffer.unmap();

        (hist_r, hist_g, hist_b)
    }
}
