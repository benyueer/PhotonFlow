# GPU Compute Pipeline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Migrate PhotonFlow's image processing from CPU PipelineNode to a GPU-resident compute shader pipeline, achieving real-time editing on 24MP images.

**Architecture:** GPU-resident tile-based pipeline. Image uploaded once to GPU texture. Adjustments execute as WGSL compute dispatches using ping-pong textures from a pool. Only dirty tiles re-dispatched. CPU fallback retained.

**Tech Stack:** Rust, wgpu 24, WGSL, egui 0.32

**Reference:** `docs/gpu-compute-pipeline.md` — full architecture document.

---

## Module Layout

```
src/gpu/
├── mod.rs                  # Module root, GpuContext
├── pool.rs                 # TexturePool, PooledTexture
├── staging.rs              # StagingRing for CPU→GPU uploads
├── pipeline.rs             # GpuComputePipeline (linear pass chain)
├── tile_gpu.rs             # GpuTileManager, GpuTile state
├── scheduler.rs            # RenderScheduler, priority, cancellation
├── histogram.rs            # GPU histogram compute
├── shaders/
│   ├── mod.rs              # include_str!() for all .wgsl files
│   ├── exposure.wgsl       # First shader (validation)
│   ├── white_balance.wgsl
│   ├── curves.wgsl
│   ├── hsl.wgsl
│   ├── color_grading.wgsl
│   ├── vignette.wgsl
│   ├── grain.wgsl
│   ├── sharpen_h.wgsl      # Separable horizontal pass
│   ├── sharpen_v.wgsl      # Separable vertical pass + USM
│   ├── denoise.wgsl        # Bilateral with shared memory
│   ├── lut.wgsl            # 3D LUT texture sample
│   ├── tone_map.wgsl       # ACES / Reinhard
│   ├── histogram.wgsl      # Atomic reduction
│   └── utils.wgsl          # sRGB decode/encode, color conversions
└── color_pipeline.rs       # sRGB→linear→adjustments→tonemap→sRGB chain
```

---

### Task 1: GPU Context & Texture Pool

**Files:**
- Create: `src/gpu/mod.rs`
- Create: `src/gpu/pool.rs`
- Modify: `src/lib.rs` — add `pub mod gpu;`

- [ ] **Step 1: Create `src/gpu/mod.rs`**

```rust
pub mod pool;

use std::sync::Arc;

/// Shared GPU context. One per application.
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub surface_format: wgpu::TextureFormat,
}

impl GpuContext {
    pub async fn new(surface_format: wgpu::TextureFormat) -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });

        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }).await.expect("No GPU adapter found");

        let (device, queue) = adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("PhotonFlow GPU"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ).await.expect("Failed to create GPU device");

        Self { device, queue, surface_format }
    }
}
```

- [ ] **Step 2: Create `src/gpu/pool.rs`**

```rust
use std::collections::HashMap;

/// Key for texture reuse.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TextureDesc {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub usage: wgpu::TextureUsages,
}

/// RAII handle to a pooled texture. Returns to pool on drop.
pub struct PooledTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    desc: TextureDesc,
    pool_tx: std::sync::mpsc::Sender<(TextureDesc, wgpu::Texture)>,
}

impl Drop for PooledTexture {
    fn drop(&mut self) {
        // Return texture to pool. If pool is dropped, texture is freed.
        let _ = self.pool_tx.send((self.desc.clone(), std::mem::replace(
            &mut self.texture,
            // Dummy texture that will be dropped — this is a workaround
            // In practice, we use Option or unsafe to avoid this
            // For now, just leak the texture if send fails
            return,
        )));
    }
}

/// Reusable texture pool. Avoids device.create_texture() churn.
pub struct TexturePool {
    free: HashMap<TextureDesc, Vec<wpu::Texture>>,
    device: wgpu::Device,
    created: u64,
    reused: u64,
}

impl TexturePool {
    pub fn new(device: wgpu::Device) -> Self {
        Self {
            free: HashMap::new(),
            device,
            created: 0,
            reused: 0,
        }
    }

    pub fn acquire(&mut self, desc: &TextureDesc) -> wgpu::Texture {
        if let Some(textures) = self.free.get_mut(desc) {
            if let Some(tex) = textures.pop() {
                self.reused += 1;
                return tex;
            }
        }
        self.created += 1;
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Pooled Texture"),
            size: wgpu::Extent3d {
                width: desc.width,
                height: desc.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: desc.format,
            usage: desc.usage,
            view_formats: &[],
        })
    }

    pub fn release(&mut self, desc: TextureDesc, texture: wgpu::Texture) {
        self.free.entry(desc).or_default().push(texture);
    }

    pub fn stats(&self) -> (u64, u64) {
        (self.created, self.reused)
    }

    pub fn clear(&mut self) {
        self.free.clear();
    }
}
```

- [ ] **Step 3: Add `pub mod gpu;` to `src/lib.rs`**

- [ ] **Step 4: Verify compilation**

Run: `cargo check`
Expected: Compiles. The pool module is standalone, no integration yet.

- [ ] **Step 5: Commit**

```bash
git add src/gpu/mod.rs src/gpu/pool.rs src/lib.rs
git commit -m "feat(gpu): add GpuContext and TexturePool"
```

---

### Task 2: Staging Ring Buffer

**Files:**
- Create: `src/gpu/staging.rs`
- Modify: `src/gpu/mod.rs` — add `pub mod staging;`

- [ ] **Step 1: Create `src/gpu/staging.rs`**

```rust
/// Ring buffer for CPU→GPU uploads. Avoids map/unmap per frame.
pub struct StagingRing {
    pages: Vec<StagingPage>,
    current: usize,
    offset: usize,
    page_size: usize,
}

struct StagingPage {
    buffer: wgpu::Buffer,
    capacity: usize,
}

impl StagingRing {
    pub fn new(device: &wgpu::Device, page_size: usize, num_pages: usize) -> Self {
        let pages = (0..num_pages).map(|_| StagingPage {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Staging Buffer"),
                size: page_size as u64,
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            capacity: page_size,
        }).collect();

        Self { pages, current: 0, offset: 0, page_size }
    }

    /// Allocate space in the current page. Advances to next page if full.
    /// Returns (buffer, byte_offset, actual_size).
    pub fn allocate(&mut self, size: usize) -> (&wgpu::Buffer, u64, usize) {
        let page = &self.pages[self.current];
        if self.offset + size > page.capacity {
            self.current = (self.current + 1) % self.pages.len();
            self.offset = 0;
        }
        let page = &self.pages[self.current];
        let offset = self.offset as u64;
        self.offset += size;
        (&page.buffer, offset, size)
    }

    /// Reset for a new frame. Previous pages' data is consumed by then.
    pub fn reset(&mut self) {
        self.current = 0;
        self.offset = 0;
    }
}
```

- [ ] **Step 2: Register in `src/gpu/mod.rs`**

Add `pub mod staging;` after `pub mod pool;`.

- [ ] **Step 3: Verify and commit**

```bash
git add src/gpu/staging.rs src/gpu/mod.rs
git commit -m "feat(gpu): add StagingRing buffer for CPU→GPU uploads"
```

---

### Task 3: First Compute Shader (Exposure) & Pipeline

**Files:**
- Create: `src/gpu/shaders/`
- Create: `src/gpu/shaders/exposure.wgsl`
- Create: `src/gpu/shaders/utils.wgsl`
- Create: `src/gpu/shaders/mod.rs`
- Create: `src/gpu/pipeline.rs`
- Modify: `src/gpu/mod.rs`

- [ ] **Step 1: Create `src/gpu/shaders/utils.wgsl`**

```wgsl
// Shared color utilities for compute shaders

fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    return select(
        pow((srgb + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4)),
        srgb / vec3<f32>(12.92),
        srgb <= vec3<f32>(0.04045)
    );
}

fn linear_to_srgb(lin: vec3<f32>) -> vec3<f32> {
    return select(
        vec3<f32>(1.055) * pow(lin, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055),
        lin * vec3<f32>(12.92),
        lin <= vec3<f32>(0.0031308)
    );
}

fn luminance(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn smoothstep_val(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}
```

- [ ] **Step 2: Create `src/gpu/shaders/exposure.wgsl`**

```wgsl
// Exposure, contrast, highlights, shadows, whites, blacks

struct ExposureParams {
    exposure: f32,      // -5.0 to +5.0 EV
    contrast: f32,      // -100 to +100
    highlights: f32,    // -100 to +100
    shadows: f32,       // -100 to +100
    whites: f32,        // -100 to +100
    blacks: f32,        // -100 to +100
    _pad: vec2<f32>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: ExposureParams;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    var color = textureLoad(input_tex, gid.xy, 0).rgb;

    // sRGB → linear
    color = srgb_to_linear(color);

    // Exposure
    color *= pow(2.0, params.exposure);

    // Contrast
    let mid = vec3<f32>(0.18); // scene-linear midpoint
    let cf = 1.0 + params.contrast / 100.0;
    color = mid + (color - mid) * cf;

    // Highlights / Shadows
    let lum = luminance(color);
    let hl_mask = smoothstep_val(0.5, 1.0, lum);
    let sh_mask = 1.0 - smoothstep_val(0.0, 0.5, lum);
    color += vec3<f32>(hl_mask * params.highlights / 200.0);
    color += vec3<f32>(sh_mask * params.shadows / 200.0);

    // Whites / Blacks
    let wh_mask = smoothstep_val(0.7, 1.0, lum);
    let bl_mask = 1.0 - smoothstep_val(0.0, 0.3, lum);
    color += vec3<f32>(wh_mask * params.whites / 200.0);
    color += vec3<f32>(bl_mask * params.blacks / 200.0);

    textureStore(output_tex, gid.xy, vec4<f32>(max(color, vec3<f32>(0.0)), 1.0));
}
```

- [ ] **Step 3: Create `src/gpu/shaders/mod.rs`**

```rust
pub const EXPOSURE_WGSL: &str = include_str!("exposure.wgsl");
pub const UTILS_WGSL: &str = include_str!("utils.wgsl");
```

- [ ] **Step 4: Create `src/gpu/pipeline.rs`**

```rust
use wgpu::util::DeviceExt;
use super::shaders;

/// A single compute pass in the adjustment chain.
pub struct ComputePass {
    pub name: String,
    pub pipeline: wgpu::ComputePipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub params_size: u64,
}

/// Linear compute pipeline. Chains multiple adjustment passes.
pub struct GpuComputePipeline {
    pub passes: Vec<ComputePass>,
    /// Uniform buffer for parameters (ring, updated per frame)
    pub uniform_buffer: wgpu::Buffer,
    pub uniform_size: u64,
}

impl GpuComputePipeline {
    pub fn new(device: &wgpu::Device) -> Self {
        // For now, only exposure pass. More passes added in later tasks.
        let exposure_pass = Self::create_pass(
            device,
            "exposure",
            shaders::EXPOSURE_WGSL,
            64, // ExposureParams: 6 × f32 + 2 × f32 pad = 32 bytes, round to 64
        );

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Pipeline Uniform Buffer"),
            size: 4096, // Enough for all params
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            passes: vec![exposure_pass],
            uniform_buffer,
            uniform_size: 4096,
        }
    }

    fn create_pass(
        device: &wgpu::Device,
        name: &str,
        shader_src: &str,
        params_size: u64,
    ) -> ComputePass {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(name),
            source: wgpu::ShaderSource::Wgsl(shader_src.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(&format!("{} bgl", name)),
            entries: &[
                // input texture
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
                // output storage texture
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
                // uniform buffer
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
            label: Some(&format!("{} layout", name)),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(name),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        ComputePass {
            name: name.to_string(),
            pipeline,
            bind_group_layout,
            params_size,
        }
    }

    /// Dispatch compute pipeline for a single tile.
    pub fn dispatch_tile(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
        tile_width: u32,
        tile_height: u32,
        exposure_params: &[f32; 8], // exposure, contrast, highlights, shadows, whites, blacks, pad, pad
    ) {
        // Write params to uniform buffer
        // Note: in production, use queue.write_buffer from caller
        // Here we assume params are already written

        let pass = &self.passes[0]; // exposure
        let bind_group = /* created by caller with input/output views + uniform offset */;

        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(&pass.name),
            timestamp_writes: None,
        });
        cpass.set_pipeline(&pass.pipeline);
        cpass.set_bind_group(0, bind_group, &[]);
        cpass.dispatch_workgroups(
            (tile_width + 7) / 8,
            (tile_height + 7) / 8,
            1,
        );
    }
}
```

**Note:** The `dispatch_tile` method above is pseudocode — the actual bind_group creation needs the uniform buffer dynamic offset. The real implementation will be refined in Task 4 when we wire everything together.

- [ ] **Step 5: Register in `src/gpu/mod.rs`**

Add `pub mod shaders;` and `pub mod pipeline;`.

- [ ] **Step 6: Verify compilation**

Run: `cargo check`
Expected: Compiles. Shaders are included as strings, pipeline creates wgpu objects.

- [ ] **Step 7: Commit**

```bash
git add src/gpu/shaders/ src/gpu/pipeline.rs src/gpu/mod.rs
git commit -m "feat(gpu): add compute pipeline with exposure shader"
```

---

### Task 4: Wire Compute Pipeline into Viewport (Exposure Only)

**Files:**
- Modify: `src/viewport/renderer.rs` — integrate compute pipeline
- Modify: `src/app.rs` — pass GPU context through

This is the critical integration task. We wire the compute pipeline so that when the user adjusts exposure, the GPU compute shader processes the image instead of the CPU PipelineNode.

- [ ] **Step 1: Refactor ViewportRenderer to accept GpuContext**

In `src/viewport/renderer.rs`, change `ViewportRenderer::new()` to accept a `GpuContext` instead of creating its own device/queue. This allows sharing the device with the compute pipeline.

- [ ] **Step 2: Add compute pipeline to ViewportRenderer**

Add a `GpuComputePipeline` field to `ViewportRenderer`. After loading an image, upload it once to a persistent GPU texture. On each frame, dispatch the compute pipeline to process visible tiles, then render the output.

- [ ] **Step 3: Wire exposure params from AdjustmentStack**

In the viewport `show()` method, read the current exposure values from `AdjustmentStack` and write them to the uniform buffer via `queue.write_buffer()`.

- [ ] **Step 4: Verify with cargo run**

Run: `cargo run`
Expected: Open an image, drag the exposure slider — the image should update in real-time via GPU compute shader. The CPU `apply_adjustments()` is bypassed for exposure.

- [ ] **Step 5: Commit**

```bash
git add src/viewport/renderer.rs src/app.rs
git commit -m "feat(gpu): wire compute pipeline for exposure (GPU-accelerated)"
```

---

### Task 5: Remaining Compute Shaders (Part 1: WB, Curves, HSL, ColorGrading)

**Files:**
- Create: `src/gpu/shaders/white_balance.wgsl`
- Create: `src/gpu/shaders/curves.wgsl`
- Create: `src/gpu/shaders/hsl.wgsl`
- Create: `src/gpu/shaders/color_grading.wgsl`
- Modify: `src/gpu/shaders/mod.rs`
- Modify: `src/gpu/pipeline.rs` — add passes

- [ ] **Step 1: Create white_balance.wgsl**

```wgsl
struct WBParams {
    temperature: f32,  // -100 to 100
    tint: f32,         // -100 to 100
    _pad: vec2<f32>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: WBParams;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    var color = textureLoad(input_tex, gid.xy, 0).rgb;

    let temp = params.temperature / 100.0;
    let tint = params.tint / 100.0;

    color.r += temp * 0.1;
    color.b -= temp * 0.1;
    color.g += tint * 0.05;

    textureStore(output_tex, gid.xy, vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
```

- [ ] **Step 2: Create curves.wgsl**

Uses a 256-entry 1D LUT stored in a uniform buffer.

```wgsl
struct CurvesParams {
    rgb_lut: array<f32, 256>,
    red_lut: array<f32, 256>,
    green_lut: array<f32, 256>,
    blue_lut: array<f32, 256>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: CurvesParams;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    var color = textureLoad(input_tex, gid.xy, 0).rgb;

    let r_idx = u32(clamp(color.r * 255.0, 0.0, 255.0));
    let g_idx = u32(clamp(color.g * 255.0, 0.0, 255.0));
    let b_idx = u32(clamp(color.b * 255.0, 0.0, 255.0));

    color.r = params.rgb_lut[u32(params.red_lut[r_idx] * 255.0)];
    color.g = params.rgb_lut[u32(params.green_lut[g_idx] * 255.0)];
    color.b = params.rgb_lut[u32(params.blue_lut[b_idx] * 255.0)];

    textureStore(output_tex, gid.xy, vec4<f32>(color, 1.0));
}
```

- [ ] **Step 3: Create hsl.wgsl**

Per-hue HSL adjustment. Uses the same hue bucket logic as the CPU version.

- [ ] **Step 4: Create color_grading.wgsl**

Shadow/midtone/highlight zone tinting with balance parameter.

- [ ] **Step 5: Register all shaders in `src/gpu/shaders/mod.rs`**

```rust
pub const WHITE_BALANCE_WGSL: &str = include_str!("white_balance.wgsl");
pub const CURVES_WGSL: &str = include_str!("curves.wgsl");
pub const HSL_WGSL: &str = include_str!("hsl.wgsl");
pub const COLOR_GRADING_WGSL: &str = include_str!("color_grading.wgsl");
```

- [ ] **Step 6: Add passes to GpuComputePipeline**

In `src/gpu/pipeline.rs`, extend `new()` to create passes for WB, Curves, HSL, ColorGrading after Exposure.

- [ ] **Step 7: Verify and commit**

```bash
git commit -m "feat(gpu): add WB, curves, HSL, color grading compute shaders"
```

---

### Task 6: Remaining Compute Shaders (Part 2: Vignette, Grain, Sharpen, Denoise)

**Files:**
- Create: `src/gpu/shaders/vignette.wgsl`
- Create: `src/gpu/shaders/grain.wgsl`
- Create: `src/gpu/shaders/sharpen_h.wgsl`
- Create: `src/gpu/shaders/sharpen_v.wgsl`
- Create: `src/gpu/shaders/denoise.wgsl`
- Modify: `src/gpu/shaders/mod.rs`
- Modify: `src/gpu/pipeline.rs`

- [ ] **Step 1: Create vignette.wgsl**

Radial falloff based on distance from center with roundness and feather.

- [ ] **Step 2: Create grain.wgsl**

Hash-based noise with size and roughness parameters.

- [ ] **Step 3: Create sharpen_h.wgsl and sharpen_v.wgsl**

Separable Gaussian USM: horizontal blur pass → vertical blur + unsharp mask pass. This is 2 compute passes.

- [ ] **Step 4: Create denoise.wgsl**

Bilateral filter with workgroup shared memory for halo pixels (5×5 window).

- [ ] **Step 5: Register and add passes**

- [ ] **Step 6: Verify and commit**

```bash
git commit -m "feat(gpu): add vignette, grain, sharpen, denoise compute shaders"
```

---

### Task 7: LUT & ToneMap Compute Shaders

**Files:**
- Create: `src/gpu/shaders/lut.wgsl`
- Create: `src/gpu/shaders/tone_map.wgsl`
- Modify: `src/gpu/shaders/mod.rs`
- Modify: `src/gpu/pipeline.rs`

- [ ] **Step 1: Create lut.wgsl**

3D LUT texture sampling with intensity blending. Requires a 3D texture binding.

- [ ] **Step 2: Create tone_map.wgsl**

ACES and Reinhard tone mapping. Always the last pass.

```wgsl
struct ToneMapParams {
    method: u32,  // 0=ACES, 1=Reinhard, 2=Linear
    _pad: vec3<u32>,
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: ToneMapParams;

fn aces(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

fn reinhard(x: f32) -> f32 {
    return x / (1.0 + x);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    var color = textureLoad(input_tex, gid.xy, 0).rgb;

    if params.method == 0u {
        color = vec3<f32>(aces(color.r), aces(color.g), aces(color.b));
    } else if params.method == 1u {
        color = vec3<f32>(reinhard(color.r), reinhard(color.g), reinhard(color.b));
    }

    // Linear → sRGB for final output
    color = linear_to_srgb(color);

    textureStore(output_tex, gid.xy, vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
```

- [ ] **Step 3: Register, add passes, verify, commit**

```bash
git commit -m "feat(gpu): add LUT and tone mapping compute shaders"
```

---

### Task 8: Full Pipeline Integration (All 12 Passes)

**Files:**
- Modify: `src/gpu/pipeline.rs` — complete pipeline with all passes
- Modify: `src/viewport/renderer.rs` — dispatch full chain

- [ ] **Step 1: Build complete pipeline**

In `GpuComputePipeline::new()`, create all 12 passes in order:
1. WhiteBalance
2. Exposure
3. Curves
4. HSL
5. ColorGrading
6. Vignette
7. Grain
8. SharpenH
9. SharpenV
10. Denoise
11. LUT
12. ToneMap

- [ ] **Step 2: Implement skip logic**

Add a `skip_flags: u32` field. Each bit corresponds to a pass. If the adjustment is `None` in `AdjustmentStack`, set the skip bit. Only dispatch passes that are not skipped.

- [ ] **Step 3: Implement ping-pong dispatch**

For each tile:
- Allocate 2 rgba16float textures from pool (ping_a, ping_b)
- Source → pass 0 → ping_a → pass 1 → ping_b → pass 2 → ping_a → ...
- Track which ping has the final result
- Render pass samples from the final ping

- [ ] **Step 4: Wire all adjustment params**

Read each `Option<T>` from `AdjustmentStack`, write params to uniform buffer with dynamic offset, dispatch the corresponding pass.

- [ ] **Step 5: Verify with cargo run**

Run: `cargo run`
Expected: All adjustments work via GPU compute. CPU `apply_adjustments()` is no longer called.

- [ ] **Step 6: Commit**

```bash
git commit -m "feat(gpu): full compute pipeline with all 12 adjustment passes"
```

---

### Task 9: GpuTileManager

**Files:**
- Create: `src/gpu/tile_gpu.rs`
- Modify: `src/gpu/mod.rs`

- [ ] **Step 1: Create `src/gpu/tile_gpu.rs`**

```rust
use super::pool::{TexturePool, TextureDesc};

pub const TILE_SIZE: u32 = 256;

pub struct GpuTileManager {
    pub tiles: Vec<GpuTile>,
    image_width: u32,
    image_height: u32,
    tiles_x: u32,
    tiles_y: u32,
}

pub struct GpuTile {
    pub coord: TileCoord,
    pub source: Option<wgpu::Texture>,
    pub ping: [Option<wgpu::Texture>; 2],
    pub latest_ping: usize,
    pub state: TileState,
    pub priority: u32,
    pub output_hash: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileCoord {
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum TileState {
    Empty,
    SourceReady,
    Computing,
    Ready,
    Stale,
}

impl GpuTileManager {
    pub fn new(image_width: u32, image_height: u32) -> Self {
        let tiles_x = (image_width + TILE_SIZE - 1) / TILE_SIZE;
        let tiles_y = (image_height + TILE_SIZE - 1) / TILE_SIZE;
        let tiles = (0..tiles_y).flat_map(|y| {
            (0..tiles_x).map(move |x| GpuTile {
                coord: TileCoord { x, y },
                source: None,
                ping: [None, None],
                latest_ping: 0,
                state: TileState::Empty,
                priority: 0,
                output_hash: 0,
            })
        }).collect();

        Self { tiles, image_width, image_height, tiles_x, tiles_y }
    }

    pub fn visible_tiles(&self, vx: f32, vy: f32, vw: f32, vh: f32) -> Vec<TileCoord> {
        let ts = TILE_SIZE as f32;
        let x0 = (vx / ts).floor().max(0.0) as u32;
        let y0 = (vy / ts).floor().max(0.0) as u32;
        let x1 = ((vx + vw) / ts).ceil().min(self.tiles_x as f32) as u32;
        let y1 = ((vy + vh) / ts).ceil().min(self.tiles_y as f32) as u32;

        let mut result = Vec::new();
        for y in y0..y1 {
            for x in x0..x1 {
                result.push(TileCoord { x, y });
            }
        }
        result
    }

    pub fn compute_priorities(&mut self, cx: f32, cy: f32) {
        for tile in &mut self.tiles {
            let tx = (tile.coord.x as f32 + 0.5) * TILE_SIZE as f32;
            let ty = (tile.coord.y as f32 + 0.5) * TILE_SIZE as f32;
            let dx = (tx - cx).abs() / TILE_SIZE as f32;
            let dy = (ty - cy).abs() / TILE_SIZE as f32;
            tile.priority = ((dx * dx + dy * dy).sqrt() * 100.0) as u32;
        }
    }

    pub fn mark_all_stale(&mut self) {
        for tile in &mut self.tiles {
            if tile.state != TileState::Empty {
                tile.state = TileState::Stale;
            }
        }
    }

    pub fn dirty_tiles(&self) -> Vec<TileCoord> {
        let mut dirty: Vec<_> = self.tiles.iter()
            .filter(|t| t.state == TileState::Stale || t.state == TileState::Empty)
            .map(|t| (t.priority, t.coord))
            .collect();
        dirty.sort_by_key(|(p, _)| *p);
        dirty.into_iter().map(|(_, c)| c).collect()
    }
}
```

- [ ] **Step 2: Register, verify, commit**

```bash
git commit -m "feat(gpu): add GpuTileManager with priority-based dirty tracking"
```

---

### Task 10: Render Scheduler

**Files:**
- Create: `src/gpu/scheduler.rs`
- Modify: `src/gpu/mod.rs`

- [ ] **Step 1: Create `src/gpu/scheduler.rs`**

```rust
use super::tile_gpu::TileCoord;

pub struct RenderScheduler {
    frame_number: u64,
    max_in_flight: usize,
    pending: Vec<TileJob>,
}

pub struct TileJob {
    pub coord: TileCoord,
    pub priority: u32,
    pub passes_needed: u32, // bitmask of passes to run
}

impl RenderScheduler {
    pub fn new(max_in_flight: usize) -> Self {
        Self {
            frame_number: 0,
            max_in_flight,
            pending: Vec::new(),
        }
    }

    pub fn submit_tiles(&mut self, dirty: Vec<TileCoord>, passes: u32) {
        self.frame_number += 1;
        self.pending.clear();
        for coord in dirty {
            self.pending.push(TileJob {
                coord,
                priority: 0, // set by tile manager
                passes_needed: passes,
            });
        }
    }

    pub fn next_batch(&mut self, max_tiles: usize) -> Vec<TileJob> {
        let batch: Vec<_> = self.pending.drain(..self.pending.len().min(max_tiles)).collect();
        batch
    }

    pub fn frame_number(&self) -> u64 {
        self.frame_number
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
}
```

- [ ] **Step 2: Register, verify, commit**

```bash
git commit -m "feat(gpu): add RenderScheduler with frame batching"
```

---

### Task 11: GPU Histogram

**Files:**
- Create: `src/gpu/shaders/histogram.wgsl`
- Create: `src/gpu/histogram.rs`
- Modify: `src/gpu/shaders/mod.rs`
- Modify: `src/gpu/mod.rs`

- [ ] **Step 1: Create histogram.wgsl**

Compute shader that uses atomic operations to build a per-channel 256-bin histogram.

- [ ] **Step 2: Create `src/gpu/histogram.rs`**

Implements GPU histogram: dispatch compute → read back via staging buffer → display in UI. Runs on a separate encoder submission (async, does not block adjustment pipeline).

- [ ] **Step 3: Wire into histogram panel**

Replace the CPU histogram computation in `src/ui/histogram.rs` with the GPU result.

- [ ] **Step 4: Verify and commit**

```bash
git commit -m "feat(gpu): add GPU histogram with async compute"
```

---

### Task 12: HDR Color Pipeline

**Files:**
- Modify: `src/gpu/pipeline.rs` — add sRGB decode at start, encode at end
- Modify: `src/gpu/shaders/exposure.wgsl` — already has sRGB decode (verify)
- Modify: `src/gpu/shaders/tone_map.wgsl` — already has sRGB encode (verify)

- [ ] **Step 1: Verify color pipeline flow**

Ensure the full chain is:
1. Source texture: rgba8unorm sRGB
2. First pass reads with sRGB→linear decode
3. All intermediate passes operate in linear float (rgba16float)
4. ToneMap pass applies ACES, then linear→sRGB encode
5. Output to surface format

- [ ] **Step 2: Add soft proofing pass (optional)**

If a display ICC profile is loaded, add a final compute pass that applies the ICC transform via the `ColorManager` (already implemented in Phase 2 CPU code).

- [ ] **Step 3: Verify with test images**

Run: `cargo run`
Test with:
- Normal exposure image (should look identical to CPU path)
- High-dynamic-range image (should show ACES tonemapping effect)
- Extreme exposure adjustments (should not clamp in intermediate passes)

- [ ] **Step 4: Commit**

```bash
git commit -m "feat(gpu): complete HDR color pipeline with sRGB round-trip"
```

---

### Task 13: CPU Fallback & Performance Verification

**Files:**
- Modify: `src/app.rs` — toggle between CPU and GPU paths
- Modify: `src/viewport/renderer.rs` — fallback logic

- [ ] **Step 1: Add GPU/CPU toggle**

Add a flag to switch between GPU compute and CPU PipelineNode paths. Useful for:
- Debugging GPU issues
- Running on hardware without compute shader support
- Performance comparison

- [ ] **Step 2: Benchmark comparison**

Measure and compare:
- 24MP image, single exposure slider drag: CPU vs GPU time
- Full adjustment stack: CPU vs GPU time
- Memory usage: CPU vs GPU

- [ ] **Step 3: Final integration test**

Run: `cargo run`
- Open a large image (8K+)
- Drag each slider — verify real-time response
- Zoom/pan — verify smooth interaction
- Export — verify correct output

- [ ] **Step 4: Commit**

```bash
git commit -m "feat(gpu): add CPU/GPU fallback toggle and performance verification"
```

---

## Summary

| Task | Component | New Files | Key Deliverable |
|------|-----------|-----------|-----------------|
| 1 | GPU Context + Pool | `gpu/mod.rs`, `gpu/pool.rs` | Reusable texture allocator |
| 2 | Staging Ring | `gpu/staging.rs` | Zero-alloc upload buffer |
| 3 | Exposure Shader | `gpu/shaders/exposure.wgsl`, `gpu/pipeline.rs` | First compute pass |
| 4 | Viewport Integration | (modify) | GPU exposure working |
| 5 | Shaders Part 1 | 4 .wgsl files | WB, curves, HSL, color grading |
| 6 | Shaders Part 2 | 5 .wgsl files | Vignette, grain, sharpen, denoise |
| 7 | LUT + ToneMap | 2 .wgsl files | LUT sampling, ACES tonemap |
| 8 | Full Pipeline | (modify) | All 12 passes wired |
| 9 | Tile Manager | `gpu/tile_gpu.rs` | Dirty tracking, priorities |
| 10 | Scheduler | `gpu/scheduler.rs` | Frame batching, cancellation |
| 11 | GPU Histogram | `gpu/histogram.rs`, 1 .wgsl | Async histogram |
| 12 | HDR Pipeline | (modify) | sRGB round-trip, ACES |
| 13 | Fallback | (modify) | CPU/GPU toggle, benchmarks |

**Total:** ~15 new files, modifications to ~5 existing files.

## Acceptance Criteria

- [ ] All 12 adjustments execute as GPU compute shaders
- [ ] Slider drag updates image in <16ms (60fps) on 24MP
- [ ] Only dirty tiles re-dispatched (verified via frame capture)
- [ ] Texture pool eliminates allocation churn (stats show reuse)
- [ ] CPU fallback still works (toggle via flag)
- [ ] All tests pass
- [ ] Visual output matches CPU path (within float precision)
