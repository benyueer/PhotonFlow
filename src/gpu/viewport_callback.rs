use std::sync::Mutex;
use eframe::wgpu::{self, util::DeviceExt};
use eframe::egui_wgpu::{CallbackTrait, CallbackResources, ScreenDescriptor};
use eframe::egui::PaintCallbackInfo;
use crate::viewport::renderer::ViewportRenderer;

/// Resources for the render pipeline (stored in CallbackResources).
pub struct RenderPipelineResources {
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub sampler: wgpu::Sampler,
    pub device: wgpu::Device,
}

// ── Callback ──

/// Renders the GPU compute output directly to the surface via egui PaintCallback.
/// No CPU data transfer — everything stays on GPU.
pub struct ViewportCallback {
    rect: eframe::egui::Rect,
    /// UV rect for the visible portion of the image [uv_min, uv_max].
    uv_rect: [f32; 4],
}

impl ViewportCallback {
    pub fn new(rect: eframe::egui::Rect, uv_rect: [f32; 4]) -> Self {
        Self { rect, uv_rect }
    }

    /// Create the render pipeline used by paint(). Called once during init.
    pub fn create_render_resources(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
    ) -> RenderPipelineResources {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Viewport Callback Shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Callback BGL"),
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
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Callback Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Viewport Callback Pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<[f32; 5]>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 12,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        #[repr(C)]
        #[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
        struct Vert {
            pos: [f32; 3],
            uv: [f32; 2],
        }
        const VERTS: &[Vert] = &[
            Vert { pos: [-1.0, -1.0, 0.0], uv: [0.0, 1.0] },
            Vert { pos: [1.0, -1.0, 0.0], uv: [1.0, 1.0] },
            Vert { pos: [1.0, 1.0, 0.0], uv: [1.0, 0.0] },
            Vert { pos: [-1.0, 1.0, 0.0], uv: [0.0, 0.0] },
        ];
        const INDICES: &[u16] = &[0, 1, 2, 0, 2, 3];

        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Callback VB"),
            contents: bytemuck::cast_slice(VERTS),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Callback IB"),
            contents: bytemuck::cast_slice(INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        RenderPipelineResources {
            pipeline,
            bind_group_layout,
            vertex_buffer: vb,
            index_buffer: ib,
            sampler,
            device: device.clone(),
        }
    }

}

/// Per-frame vertex buffer for the callback's UV-adjusted quad.
struct FrameVertexBuffer(wgpu::Buffer);

impl CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        // Create vertex buffer with adjusted UVs for the visible portion
        let [u0, v0, u1, v1] = self.uv_rect;
        #[repr(C)]
        #[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
        struct Vert { pos: [f32; 3], uv: [f32; 2] }
        let verts = [
            Vert { pos: [-1.0, -1.0, 0.0], uv: [u0, v1] },
            Vert { pos: [1.0, -1.0, 0.0], uv: [u1, v1] },
            Vert { pos: [1.0, 1.0, 0.0], uv: [u1, v0] },
            Vert { pos: [-1.0, 1.0, 0.0], uv: [u0, v0] },
        ];
        let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Frame VB"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        callback_resources.insert::<FrameVertexBuffer>(FrameVertexBuffer(vb));

        // Always dispatch compute if we have a pending stack
        let Some(mutex) = callback_resources.remove::<Mutex<ViewportRenderer>>() else {
            return Vec::new();
        };
        let Ok(mut renderer) = mutex.lock() else {
            callback_resources.insert::<Mutex<ViewportRenderer>>(mutex);
            return Vec::new();
        };

        let result = match renderer.pending_stack().cloned() {
            Some(stack) => {
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Compute Encoder"),
                });
                let output_view = renderer.dispatch_compute(device, &mut encoder, &stack, queue);
                callback_resources.insert::<wgpu::TextureView>(output_view);
                vec![encoder.finish()]
            }
            None => Vec::new(),
        };

        drop(renderer);
        callback_resources.insert::<Mutex<ViewportRenderer>>(mutex);

        result
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(pipeline_res) = callback_resources.get::<RenderPipelineResources>() else {
            return;
        };
        let Some(output_view) = callback_resources.get::<wgpu::TextureView>() else {
            return;
        };

        let bind_group = pipeline_res.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Callback BG"),
            layout: &pipeline_res.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&pipeline_res.sampler),
                },
            ],
        });

        // Use per-frame vertex buffer with adjusted UVs
        let vb = callback_resources.get::<FrameVertexBuffer>()
            .map(|f| f.0.slice(..))
            .unwrap_or_else(|| pipeline_res.vertex_buffer.slice(..));

        render_pass.set_pipeline(&pipeline_res.pipeline);
        render_pass.set_bind_group(0, &bind_group, &[]);
        render_pass.set_vertex_buffer(0, vb);
        render_pass.set_index_buffer(pipeline_res.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        render_pass.draw_indexed(0..6, 0, 0..1);
    }
}

// ── Shader ──

const SHADER_SRC: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>) -> VertexOutput {
    var out: VertexOutput;
    out.position = vec4<f32>(pos, 1.0);
    out.uv = uv;
    return out;
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.0031308 {
        return c * 12.92;
    }
    return 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let linear = textureSample(tex, samp, in.uv);
    // Compute pipeline outputs linear space; convert to sRGB for display
    return vec4<f32>(
        linear_to_srgb(linear.r),
        linear_to_srgb(linear.g),
        linear_to_srgb(linear.b),
        linear.a
    );
}
"#;
