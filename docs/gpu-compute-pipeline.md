# PhotonFlow GPU Compute Pipeline Architecture (Phase 2)

> **Target audience:** Senior GPU/Rendering engineers.
> **Scope:** Production-grade GPU compute pipeline for a tile-based non-destructive image editor built on Rust + wgpu.

---

## 1. Overall GPU Architecture

### 1.1 Current State (Phase 1)

```
┌─────────────────────────────────────────────────────────────────┐
│ Phase 1: CPU → Upload → Present                                  │
│                                                                   │
│  Image Load                                                       │
│    → CPU RGBA buffer                                              │
│    → apply_adjustments() per tile (PipelineNode chain)            │
│    → queue.write_texture() per tile                               │
│    → Render pass (full-screen quad per tile)                      │
│    → Surface                                                      │
│                                                                   │
│  Problems:                                                        │
│    - CPU per-pixel processing (slow for 24MP+)                    │
│    - write_texture() bandwidth waste every dirty tile             │
│    - No GPU residency — textures recreated on change              │
│    - PipelineNode.execute() iterates all pixels sequentially      │
└─────────────────────────────────────────────────────────────────┘
```

### 1.2 Target State (Phase 2)

```
┌─────────────────────────────────────────────────────────────────┐
│ Phase 2: GPU-Resident Compute Pipeline                            │
│                                                                   │
│  Image Load                                                       │
│    → Upload ONCE to GPU (staging buffer → texture)                │
│    → Compute dispatch chain (all adjustments on GPU)              │
│    → Direct render pass from compute output                       │
│    → Surface                                                      │
│                                                                   │
│  Key properties:                                                  │
│    - Image stays GPU-resident after initial upload                │
│    - Adjustments execute as compute dispatches                    │
│    - Intermediate textures recycled from pool                     │
│    - Only dirty tiles re-dispatched                               │
│    - Slider drag → lightweight param update → single dispatch     │
└─────────────────────────────────────────────────────────────────┘
```

### 1.3 High-Level Architecture

```
┌──────────────────────────────────────────────────────────────────┐
│                    GPU Pipeline Architecture                       │
│                                                                    │
│  ┌──────────┐     ┌──────────────┐     ┌───────────────────────┐ │
│  │ UI Thread │────►│ Render       │────►│ GPU Queue             │ │
│  │ (egui)    │     │ Scheduler    │     │ (wgpu)                │ │
│  │           │     │              │     │                       │ │
│  │ - slider  │     │ - priority   │     │ - compute passes      │ │
│  │ - zoom    │     │ - cancel     │     │ - barriers            │ │
│  │ - pan     │     │ - throttle   │     │ - render pass         │ │
│  └──────────┘     └──────┬───────┘     └───────────────────────┘ │
│                          │                                         │
│                    ┌─────▼──────┐                                  │
│                    │ Tile       │                                  │
│                    │ Scheduler  │                                  │
│                    │            │                                  │
│                    │ - visible  │                                  │
│                    │ - dirty    │                                  │
│                    │ - priority │                                  │
│                    └─────┬──────┘                                  │
│                          │                                         │
│  ┌───────────────────────▼──────────────────────────────────────┐ │
│  │                    Resource System                             │ │
│  │                                                               │ │
│  │  ┌─────────────┐  ┌──────────────┐  ┌─────────────────────┐ │ │
│  │  │ TexturePool  │  │ StagingBuf   │  │ BindGroupCache      │ │ │
│  │  │              │  │              │  │                     │ │ │
│  │  │ - reusable   │  │ - upload     │  │ - param buffers     │ │ │
│  │  │ - ping-pong  │  │ - ring       │  │ - texture views     │ │ │
│  │  │ - transient  │  │              │  │                     │ │ │
│  │  └─────────────┘  └──────────────┘  └─────────────────────┘ │ │
│  └───────────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────┘
```

---

## 2. Runtime Data Flow

### 2.1 Image Load Flow (One-Time)

```
┌──────────────────────────────────────────────────────────────────┐
│ Image Load Pipeline                                               │
│                                                                    │
│  File I/O (background thread)                                     │
│    │                                                              │
│    ▼                                                              │
│  CPU decode → RGBA8 buffer                                        │
│    │                                                              │
│    ▼                                                              │
│  Staging Buffer (wgpu::Buffer, MAP_WRITE | COPY_SRC)              │
│    │  - Ring buffer, 4MB pages                                    │
│    │  - Async map → write → unmap                                 │
│    ▼                                                              │
│  encoder.copy_buffer_to_texture()                                 │
│    │  - Single copy for full image                                │
│    │  - Or tiled upload for >4K images                            │
│    ▼                                                              │
│  GPU Texture (rgba8unorm, TEXTURE_BINDING | STORAGE_BINDING)      │
│    │  - Persistent, lives until image changes                     │
│    │  - Mipmapped (generated via compute)                         │
│    ▼                                                              │
│  Ready for compute pipeline                                       │
└──────────────────────────────────────────────────────────────────┘
```

### 2.2 Adjustment Dispatch Flow (Per-Frame)

```
┌──────────────────────────────────────────────────────────────────┐
│ Adjustment Compute Chain                                          │
│                                                                    │
│  User drags "Exposure" slider                                     │
│    │                                                              │
│    ▼                                                              │
│  UI Thread: update UniformBuffer (exposure value)                 │
│    │  - Single f32 write via queue.write_buffer()                 │
│    │  - No image data transfer                                    │
│    ▼                                                              │
│  Scheduler: mark affected tiles dirty                             │
│    │  - For slider: ALL visible tiles                             │
│    │  - For local edit: only affected region                      │
│    ▼                                                              │
│  For each dirty tile (priority order):                            │
│    │                                                              │
│    │  ┌─────────────────────────────────────────────────┐        │
│    │  │ Compute Pass 1: WhiteBalance                     │        │
│    │  │   input:  source_texture (tile region)           │        │
│    │  │   output: ping_texture_a (tile region)           │        │
│    │  │   uniform: wb_params                             │        │
│    │  └─────────────────────────────────────────────────┘        │
│    │                                                              │
│    │  ┌─────────────────────────────────────────────────┐        │
│    │  │ Compute Pass 2: Exposure                         │        │
│    │  │   input:  ping_texture_a                         │        │
│    │  │   output: ping_texture_b                         │        │
│    │  │   uniform: exposure_params                       │        │
│    │  └─────────────────────────────────────────────────┘        │
│    │                                                              │
│    │  ┌─────────────────────────────────────────────────┐        │
│    │  │ Compute Pass 3: ToneMapping                      │        │
│    │  │   input:  ping_texture_b                         │        │
│    │  │   output: ping_texture_a (reuse!)                │        │
│    │  │   uniform: tonemap_params                        │        │
│    │  └─────────────────────────────────────────────────┘        │
│    │                                                              │
│    ▼                                                              │
│  Render Pass: sample ping_texture_a → screen quad                 │
└──────────────────────────────────────────────────────────────────┘
```

### 2.3 Slider Drag Optimization

```
┌──────────────────────────────────────────────────────────────────┐
│ Slider Drag Fast Path (<16ms)                                     │
│                                                                    │
│  Frame N: slider value = 0.5                                      │
│    → Update uniform buffer (queue.write_buffer, 16 bytes)         │
│    → Dispatch compute for visible tiles only                      │
│    → Render visible tiles                                         │
│    → Total GPU time: ~2ms for 4K visible area                     │
│                                                                    │
│  Frame N+1: slider value = 0.6                                    │
│    → Update same uniform buffer                                   │
│    → Re-dispatch same tiles (params changed)                      │
│    → Reuse same textures (no allocation)                          │
│    → Total GPU time: ~2ms                                         │
│                                                                    │
│  Key: NO texture allocation, NO upload, NO readback               │
│  Only: 1 buffer write + N compute dispatches + 1 render pass      │
└──────────────────────────────────────────────────────────────────┘
```

---

## 3. Render Graph Design

### 3.1 Linear Pipeline (Recommended for Phase 2)

For a Lightroom-type editor, the adjustment chain is always linear:

```
Source → WB → Exposure → Curves → HSL → ColorGrading → Vignette
  → Grain → Sharpen → Denoise → LUT → ToneMap → Output
```

A full DAG render graph is overkill. The dependency graph is trivially linear with optional skip.

**Recommendation: Linear Compute Pipeline with Skip Optimization**

```
┌──────────────────────────────────────────────────────────────────┐
│ Linear Pipeline Architecture                                       │
│                                                                    │
│  struct ComputePipeline {                                          │
│      passes: Vec<ComputePass>,        // ordered adjustment chain  │
│      skip_flags: u32,                 // bitmask of active passes  │
│      ping_textures: [Texture; 2],     // alternating output        │
│      uniform_ring: UniformRing,       // param buffers             │
│  }                                                                 │
│                                                                    │
│  struct ComputePass {                                              │
│      name: String,                                                 │
│      pipeline: wgpu::ComputePipeline,                              │
│      bind_group_layout: BindGroupLayout,                           │
│      params_hash: u64,                 // for dirty detection      │
│  }                                                                 │
│                                                                    │
│  Dispatch per tile:                                                │
│    let mut src = &source_texture;                                  │
│    let mut dst_idx = 0;                                            │
│    for (i, pass) in passes.iter().enumerate() {                    │
│        if skip_flags & (1 << i) == 0 { continue; }                │
│        let dst = &ping_textures[dst_idx % 2];                     │
│        dispatch(pass, src, dst, tile_region);                      │
│        src = dst;                                                  │
│        dst_idx += 1;                                               │
│    }                                                               │
└──────────────────────────────────────────────────────────────────┘
```

### 3.2 Why Not DAG

| Factor | Linear Pipeline | DAG Render Graph |
|--------|----------------|------------------|
| Complexity | Simple, ~200 lines | Complex, ~2000 lines |
| Pass ordering | Fixed, predictable | Runtime resolution |
| Resource reuse | Ping-pong (2 textures) | Allocator needed |
| Debugging | Trivial | Graph inspection tools needed |
| Phase 2 needs | All adjustments linear | Only if compositing layers |
| Future layers | Add as linear passes | Requires rework anyway |

**When to move to DAG:** Phase 3+ when adding layer compositing, masks, and blend modes. At that point, the layer tree IS the DAG.

### 3.3 Barrier Strategy

```
┌──────────────────────────────────────────────────────────────────┐
│ wgpu Barrier Model                                                │
│                                                                    │
│  Between compute passes:                                          │
│    wgpu handles this automatically via CommandEncoder             │
│    No explicit barriers needed — wgpu inserts them                │
│                                                                    │
│  Optimization: batch multiple tiles into one encoder              │
│    let mut encoder = device.create_command_encoder();             │
│    for tile in visible_tiles {                                    │
│        for pass in active_passes {                                │
│            let mut cpass = encoder.begin_compute_pass();          │
│            cpass.set_pipeline(&pass.pipeline);                    │
│            cpass.set_bind_group(0, &tile_bind_group, &[]);       │
│            cpass.dispatch_workgroups(gx, gy, 1);                  │
│        }                                                          │
│    }                                                              │
│    queue.submit(Some(encoder.finish()));                          │
│                                                                    │
│  This batches ALL tiles and ALL passes into ONE submit.           │
│  wgpu/driver handles internal barriers.                           │
└──────────────────────────────────────────────────────────────────┘
```

---

## 4. Texture Lifecycle & Resource System

### 4.1 Texture Pool

```rust
/// Central texture allocator. Avoids device.create_texture() churn.
pub struct TexturePool {
    /// Available textures keyed by (width, height, format)
    free: HashMap<TextureDesc, Vec<wgpu::Texture>>,
    /// Currently in-flight textures (tracked for reclamation)
    in_flight: HashMap<TextureId, TextureDesc>,
    /// Device for creating new textures when pool is empty
    device: wgpu::Device,
    /// Stats
    created: u64,
    reused: u64,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct TextureDesc {
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
}

impl TexturePool {
    /// Acquire a texture from the pool or create a new one
    pub fn acquire(&mut self, desc: &TextureDesc) -> PooledTexture {
        if let Some(textures) = self.free.get_mut(desc) {
            if let Some(tex) = textures.pop() {
                self.reused += 1;
                let id = next_id();
                self.in_flight.insert(id, desc.clone());
                return PooledTexture { id, texture: tex };
            }
        }
        self.created += 1;
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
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
            usage: desc.usage | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let id = next_id();
        self.in_flight.insert(id, desc.clone());
        PooledTexture { id, texture: tex }
    }

    /// Return a texture to the pool for reuse
    pub fn release(&mut self, ptex: PooledTexture) {
        if let Some(desc) = self.in_flight.remove(&ptex.id) {
            self.free.entry(desc).or_default().push(ptex.texture);
        }
    }
}
```

### 4.2 Ping-Pong Textures for Adjustment Chain

```
┌──────────────────────────────────────────────────────────────────┐
│ Ping-Pong Strategy                                                │
│                                                                    │
│  Allocate 2 textures per tile at image load:                      │
│    ping_a: rgba16float, 256x256                                   │
│    ping_b: rgba16float, 256x256                                   │
│                                                                    │
│  Pass 0 (WB):         src=source  → dst=ping_a                    │
│  Pass 1 (Exposure):   src=ping_a  → dst=ping_b                    │
│  Pass 2 (Curves):     src=ping_b  → dst=ping_a                    │
│  Pass 3 (HSL):        src=ping_a  → dst=ping_b                    │
│  ...                                                               │
│  Pass N (ToneMap):    src=ping_?  → dst=ping_?  (alternates)      │
│                                                                    │
│  Final output is always in one of ping_a/ping_b                   │
│  Render pass samples from whichever has the final result          │
│                                                                    │
│  Memory: 2 × 256 × 256 × 8 bytes = 1MB per tile pair             │
│  For 24MP (6000×4000): ~480 tiles × 1MB = 480MB                  │
│  But only VISIBLE tiles need ping-pong textures                   │
│  Visible at any time: ~20-40 tiles = 20-40MB                      │
└──────────────────────────────────────────────────────────────────┘
```

### 4.3 Staging Buffer Ring

```rust
/// Ring buffer for CPU→GPU uploads. Avoids map/unmap per frame.
pub struct StagingRing {
    buffers: Vec<StagingPage>,
    current: usize,
    offset: usize,
    page_size: usize,
}

struct StagingPage {
    buffer: wgpu::Buffer,
    mapped: bool,
    capacity: usize,
}

impl StagingRing {
    pub fn new(device: &wgpu::Device, page_size: usize, num_pages: usize) -> Self {
        let buffers = (0..num_pages).map(|_| StagingPage {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Staging Buffer"),
                size: page_size as u64,
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            mapped: false,
            capacity: page_size,
        }).collect();

        Self { buffers, current: 0, offset: 0, page_size }
    }

    /// Allocate space in the ring. Returns (buffer, offset, size).
    /// Caller must write data then call copy_buffer_to_texture.
    pub fn allocate(&mut self, size: usize) -> (&wgpu::Buffer, u64, usize) {
        let page = &mut self.buffers[self.current];
        if self.offset + size > page.capacity {
            // Advance to next page (previous page's data is consumed by then)
            self.current = (self.current + 1) % self.buffers.len();
            self.offset = 0;
        }
        let page = &self.buffers[self.current];
        let offset = self.offset as u64;
        self.offset += size;
        (&page.buffer, offset, size)
    }
}
```

### 4.4 Texture Lifecycle State Machine

```
┌─────────┐     acquire      ┌───────────┐    dispatch     ┌──────────┐
│   Pool   │ ──────────────► │ In-Flight  │ ──────────────► │ Bound    │
│ (free)   │                  │            │                 │ (shader) │
└─────────┘                  └───────────┘                 └──────────┘
     ▲                            │                               │
     │                            │ frame complete                │ frame complete
     │                            ▼                               ▼
     │                       ┌───────────┐                       │
     └───────────────────────│ Reclaim   │ ◄─────────────────────┘
           release()         │           │
                             └───────────┘

  Key invariant: textures are NEVER destroyed during a session.
  They cycle between Pool ↔ In-Flight ↔ Bound.
  Pool grows to high-water mark, then stabilizes.
```

---

## 5. Tile-Based GPU Rendering

### 5.1 Tile Manager (Enhanced)

```rust
pub const TILE_SIZE: u32 = 256;

pub struct GpuTileManager {
    image_width: u32,
    image_height: u32,
    tiles_x: u32,
    tiles_y: u32,

    /// Per-tile state
    tiles: Vec<TileState>,

    /// Dirty region (expanded for blur/sharpen kernels)
    dirty_region: DirtyRegion,
}

struct TileState {
    coord: TileCoord,
    /// GPU texture for this tile's source data (uploaded once)
    source_texture: Option<PooledTexture>,
    /// Ping-pong textures for compute output
    ping_a: Option<PooledTexture>,
    ping_b: Option<PooledTexture>,
    /// Which ping texture has the latest result
    latest_ping: PingSide,
    /// Cache key for the final output
    output_hash: u64,
    /// State machine
    state: TileGpuState,
    /// Priority (based on distance from viewport center)
    priority: u32,
}

#[derive(Clone, Copy, PartialEq)]
enum TileGpuState {
    Empty,           // No GPU resources
    SourceReady,     // Source uploaded, compute not run
    Computing,       // Compute in-flight
    Ready,           // Final output available for rendering
    Stale,           // Params changed, needs recompute
}

#[derive(Clone, Copy)]
enum PingSide { A, B }

impl PingSide {
    fn flip(&mut self) {
        *self = match *self { PingSide::A => PingSide::B, PingSide::B => PingSide::A };
    }
    fn index(&self) -> usize {
        match *self { PingSide::A => 0, PingSide::B => 1 }
    }
}
```

### 5.2 Dirty Region Expansion

```
┌──────────────────────────────────────────────────────────────────┐
│ Dirty Region Expansion (Kernel-Aware)                             │
│                                                                    │
│  User adjusts Exposure (affects all pixels — global operation)    │
│    → ALL visible tiles marked dirty                               │
│                                                                    │
│  User adjusts Vignette (affects center more than edges)           │
│    → ALL visible tiles marked dirty (global effect)               │
│                                                                    │
│  Future: Local adjustment with mask                               │
│    → Only tiles overlapping mask region marked dirty              │
│    → Expand by kernel radius for blur/sharpen                     │
│                                                                    │
│  Expansion strategy:                                              │
│    fn expand_dirty(tiles: &mut [TileState], kernel_radius: u32) { │
│        let extra = (kernel_radius + TILE_SIZE - 1) / TILE_SIZE;  │
│        for each dirty tile (x, y):                                │
│            for dx in -(extra as i32)..=(extra as i32):            │
│                for dy in -(extra as i32)..=(extra as i32):        │
│                    mark neighbor (x+dx, y+dy) as dirty            │
│    }                                                              │
└──────────────────────────────────────────────────────────────────┘
```

### 5.3 Tile Priority System

```rust
/// Compute tile priority based on viewport position.
/// Lower priority number = render first.
pub fn compute_priorities(
    tiles: &mut [TileState],
    viewport_center_x: f32,
    viewport_center_y: f32,
    zoom: f32,
) {
    for tile in tiles.iter_mut() {
        let tile_center_x = (tile.coord.x as f32 + 0.5) * TILE_SIZE as f32;
        let tile_center_y = (tile.coord.y as f32 + 0.5) * TILE_SIZE as f32;

        // Distance from viewport center (in tile units)
        let dx = (tile_center_x - viewport_center_x).abs() / TILE_SIZE as f32;
        let dy = (tile_center_y - viewport_center_y).abs() / TILE_SIZE as f32;
        let dist = (dx * dx + dy * dy).sqrt();

        // At high zoom, fewer tiles are visible → all get high priority
        // At low zoom, center tiles get priority over edge tiles
        tile.priority = (dist * 100.0) as u32;
    }
}

/// Get tiles sorted by priority (lowest first = render first)
pub fn prioritized_dirty_tiles(&self) -> Vec<TileCoord> {
    let mut dirty: Vec<(u32, TileCoord)> = self.tiles.iter()
        .filter(|t| t.state == TileGpuState::Stale || t.state == TileGpuState::Empty)
        .map(|t| (t.priority, t.coord))
        .collect();
    dirty.sort_by_key(|(p, _)| *p);
    dirty.into_iter().map(|(_, c)| c).collect()
}
```

---

## 6. Compute Shader Pipeline

### 6.1 Pass-Per-Adjustment vs Mega Shader

```
┌──────────────────────────────────────────────────────────────────┐
│ Analysis: Pass-per-adjustment vs Mega Shader                      │
│                                                                    │
│  Pass-per-adjustment:                                             │
│    ✅ Each pass is small, fast to compile                         │
│    ✅ Easy to enable/disable individual adjustments               │
│    ✅ Params changed → only re-run from that pass onward          │
│    ❌ Each pass reads/writes full tile (memory bandwidth)         │
│    ❌ Dispatch overhead per pass (~0.01ms × N passes)             │
│                                                                    │
│  Mega shader (all adjustments in one):                            │
│    ✅ Single read + single write (minimal bandwidth)              │
│    ✅ Single dispatch overhead                                    │
│    ❌ Huge shader, slow to compile                                │
│    ❌ Register pressure high, occupancy drops                     │
│    ❌ Any param change → full recomputation                       │
│    ❌ Branching for disabled adjustments hurts warp utilization   │
│                                                                    │
│  VERDICT: Pass-per-adjustment for Phase 2.                        │
│                                                                    │
│  Reasons:                                                         │
│    1. Slider drag only changes ONE adjustment at a time           │
│    2. With ping-pong, each pass is 1 read + 1 write              │
│    3. 12 passes × 256×256 tile = ~0.1ms total (well within 16ms) │
│    4. Compile once at startup, cache pipelines                    │
│    5. Easy to skip unused passes (bitmask)                        │
│                                                                    │
│  Future optimization: Pass Fusion for related adjustments         │
│    e.g., WB + Exposure can fuse (both are simple color transforms)│
└──────────────────────────────────────────────────────────────────┘
```

### 6.2 Dispatch Strategy

```
┌──────────────────────────────────────────────────────────────────┐
│ Compute Dispatch for 256×256 tile                                 │
│                                                                    │
│  Workgroup size: 8×8 pixels (64 threads)                          │
│  Dispatch: 256/8 × 256/8 = 32×32 = 1024 workgroups               │
│                                                                    │
│  Each workgroup processes an 8×8 pixel block.                     │
│  Shared memory: not needed for simple per-pixel ops.              │
│  For blur/sharpen: use workgroup shared memory for halo pixels.   │
│                                                                    │
│  Texture binding per pass:                                        │
│    @group(0) @binding(0) var input_tex: texture_2d<f32>;         │
│    @group(0) @binding(1) var output_tex: texture_storage_2d<     │
│        rgba16float, write>;                                       │
│    @group(0) @binding(2) var<uniform> params: ExposureParams;    │
│                                                                    │
│  Read: textureLoad(input_tex, gid, 0)                             │
│  Write: textureStore(output_tex, gid, result)                     │
└──────────────────────────────────────────────────────────────────┘
```

### 6.3 WGSL Shader Organization

```
src/viewport/shaders/
├── tile.wgsl                    # Existing: vertex/fragment for presentation
├── compute/
│   ├── white_balance.wgsl       # Temperature + tint
│   ├── exposure.wgsl            # Exposure, contrast, highlights, shadows, whites, blacks
│   ├── curves.wgsl              # 1D LUT per channel (uniform buffer with curve data)
│   ├── hsl.wgsl                 # Per-hue HSL adjustments
│   ├── color_grading.wgsl       # Shadow/midtone/highlight tinting
│   ├── vignette.wgsl            # Radial falloff
│   ├── grain.wgsl               # Hash-based noise
│   ├── sharpen.wgsl             # Separable USM (2 passes: H + V)
│   ├── denoise.wgsl             # Bilateral filter (shared memory halo)
│   ├── lut.wgsl                 # 3D LUT texture sample
│   ├── tone_map.wgsl            # ACES / Reinhard
│   └── utils.wgsl               # Shared color space conversions
└── composite.wgsl               # Final presentation (optional: ICC, soft proof)
```

### 6.4 Example Shader: Exposure (WGSL)

```wgsl
// exposure.wgsl
// Compute shader for exposure, contrast, highlights, shadows, whites, blacks

struct ExposureParams {
    exposure: f32,      // -5.0 to +5.0 EV
    contrast: f32,      // -100 to +100
    highlights: f32,    // -100 to +100
    shadows: f32,       // -100 to +100
    whites: f32,        // -100 to +100
    blacks: f32,        // -100 to +100
    _pad: vec2<f32>,    // alignment
}

@group(0) @binding(0) var input_tex: texture_2d<f32>;
@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var<uniform> params: ExposureParams;

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let size = textureDimensions(input_tex);
    if gid.x >= size.x || gid.y >= size.y { return; }

    var color = textureLoad(input_tex, gid.xy, 0).rgb;

    // Exposure: multiply by 2^EV
    let factor = pow(2.0, params.exposure);
    color *= factor;

    // Contrast: around midpoint
    let mid = vec3<f32>(0.5);
    let contrast_factor = 1.0 + params.contrast / 100.0;
    color = mid + (color - mid) * contrast_factor;

    // Highlights / Shadows
    let lum = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    let highlight_mask = smoothstep(0.5, 1.0, lum);
    let shadow_mask = 1.0 - smoothstep(0.0, 0.5, lum);
    color += vec3<f32>(highlight_mask * params.highlights / 200.0);
    color += vec3<f32>(shadow_mask * params.shadows / 200.0);

    // Whites / Blacks
    let white_mask = smoothstep(0.7, 1.0, lum);
    let black_mask = 1.0 - smoothstep(0.0, 0.3, lum);
    color += vec3<f32>(white_mask * params.whites / 200.0);
    color += vec3<f32>(black_mask * params.blacks / 200.0);

    textureStore(output_tex, gid.xy, vec4<f32>(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
```

### 6.5 Sharpen: Separable Gaussian (2 Passes)

```
┌──────────────────────────────────────────────────────────────────┐
│ Sharpen via Separable USM                                         │
│                                                                    │
│  Pass 1: Horizontal blur                                          │
│    For each pixel (x, y):                                         │
│      blurred = sum of kernel[i] * input[x+i, y]                  │
│    Input: source texture                                          │
│    Output: temp texture (from pool)                               │
│                                                                    │
│  Pass 2: Vertical blur + USM                                      │
│    For each pixel (x, y):                                         │
│      blurred = sum of kernel[i] * temp[x, y+i]                   │
│      output = input + amount * (input - blurred)                  │
│    Input: source texture (rebound) + temp texture                 │
│    Output: ping texture                                           │
│                                                                    │
│  Benefits:                                                        │
│    - O(r) per pixel instead of O(r²)                              │
│    - No shared memory needed for small radii                      │
│    - For radius 3: 7 reads per pass instead of 49                 │
│                                                                    │
│  This means Sharpen counts as 2 compute passes in the pipeline.   │
│  Denoise (non-separable) counts as 1 pass with shared memory.    │
└──────────────────────────────────────────────────────────────────┘
```

### 6.6 Denoise: Shared Memory Halo

```wgsl
// denoise.wgsl — bilateral filter using workgroup shared memory
// Workgroup: 8x8 threads, each loads one center pixel + halo

const RADIUS: u32 = 2u;
const TILE_W: u32 = 8u + 2u * RADIUS;  // 12
const TILE_H: u32 = 8u + 2u * RADIUS;  // 12

var<workgroup> tile: array<array<vec4<f32>, 12>, 12>;

@compute @workgroup_size(8, 8)
fn main(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(workgroup_id) wid: vec3<u32>,
) {
    let size = textureDimensions(input_tex);

    // Each thread loads its center pixel + cooperatively loads halo
    let base_x = wid.x * 8u;
    let base_y = wid.y * 8u;

    // Load tile with halo into shared memory
    for (var dy = lid.y; dy < TILE_H; dy += 8u) {
        for (var dx = lid.x; dx < TILE_W; dx += 8u) {
            let sx = clamp(base_x + dx, 0u, size.x - 1u);
            let sy = clamp(base_y + dy, 0u, size.y - 1u);
            tile[dy][dx] = textureLoad(input_tex, vec2<u32>(sx, sy), 0);
        }
    }
    workgroupBarrier();

    // Bilateral filter
    let lx = lid.x + RADIUS;
    let ly = lid.y + RADIUS;
    let center = tile[ly][lx];
    let center_lum = dot(center.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));

    var sum = vec3<f32>(0.0);
    var weight_sum = 0.0;

    for (var dy = 0u; dy <= 2u * RADIUS; dy++) {
        for (var dx = 0u; dx <= 2u * RADIUS; dx++) {
            let sample = tile[dy][dx];
            let sample_lum = dot(sample.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));

            let spatial = exp(-f32(dx * dx + dy * dy) / 8.0);
            let range = exp(-abs(center_lum - sample_lum) * abs(center_lum - sample_lum) / (2.0 * params.lum_strength));
            let weight = spatial * range;

            sum += sample.rgb * weight;
            weight_sum += weight;
        }
    }

    let filtered = sum / max(weight_sum, 0.001);
    let detail = params.detail / 100.0;
    let result = center.rgb * detail + filtered * (1.0 - detail);

    if gid.x < size.x && gid.y < size.y {
        textureStore(output_tex, gid.xy, vec4<f32>(result, 1.0));
    }
}
```

### 6.7 Pass Count Summary

| Adjustment | Passes | Notes |
|------------|--------|-------|
| WhiteBalance | 1 | Simple per-pixel |
| Exposure | 1 | Per-pixel with smoothstep |
| Curves | 1 | 1D LUT lookup |
| HSL | 1 | RGB→HSL→adjust→RGB |
| ColorGrading | 1 | Luminance zone weighting |
| Vignette | 1 | Distance-based falloff |
| Grain | 1 | Hash noise |
| Sharpen | 2 | Separable H + V blur + USM |
| Denoise | 1 | Bilateral with shared memory |
| LUT | 1 | 3D texture sample |
| ToneMap | 1 | ACES/Reinhard curve |
| **Total** | **12** | ~0.1ms per tile on modern GPU |

---

## 7. Render Scheduler

### 7.1 Thread Model

```
┌──────────────────────────────────────────────────────────────────┐
│ Thread Architecture                                               │
│                                                                    │
│  Main Thread (egui)                                               │
│  ├─ UI rendering (1-2ms/frame)                                    │
│  ├─ Slider value updates → write uniform buffers                 │
│  ├─ Viewport interaction (zoom/pan)                               │
│  └─ Submit render jobs to Scheduler                               │
│                                                                    │
│  Scheduler Thread (dedicated)                                     │
│  ├─ Receives dirty tile list from main thread                     │
│  ├─ Computes tile priorities                                      │
│  ├─ Builds command buffer                                         │
│  ├─ Submits to GPU queue                                          │
│  └─ Manages in-flight frame count                                 │
│                                                                    │
│  GPU (wgpu queue)                                                 │
│  ├─ Compute passes (adjustments)                                  │
│  ├─ Render pass (presentation)                                    │
│  └─ Async buffer operations                                       │
│                                                                    │
│  I/O Thread (background)                                          │
│  ├─ Image decode (RAW, JPEG)                                      │
│  ├─ Staging buffer fill                                           │
│  └─ Export encoding                                               │
└──────────────────────────────────────────────────────────────────┘
```

### 7.2 Scheduler State Machine

```
┌──────────────────────────────────────────────────────────────────┐
│ Render Scheduler Flow                                             │
│                                                                    │
│  ┌─────────┐                                                      │
│  │  Idle   │ ◄──────────────────────────────────┐                │
│  └────┬────┘                                    │                │
│       │ params changed / viewport moved         │                │
│       ▼                                         │                │
│  ┌─────────────┐                                │                │
│  │  Collect    │                                │                │
│  │  dirty tiles│                                │                │
│  └──────┬──────┘                                │                │
│         │                                       │                │
│         ▼                                       │                │
│  ┌─────────────┐    new params    ┌──────────┐ │                │
│  │  Prioritize │ ──────────────► │ Cancel   │ │                │
│  │  tiles      │    (preempt)     │ in-flight│ │                │
│  └──────┬──────┘                  └──────────┘ │                │
│         │                                       │                │
│         ▼                                       │                │
│  ┌─────────────┐                                │                │
│  │  Build      │                                │                │
│  │  commands   │                                │                │
│  └──────┬──────┘                                │                │
│         │                                       │                │
│         ▼                                       │                │
│  ┌─────────────┐                                │                │
│  │  Submit     │ ─── queue.submit() ──────────► │                │
│  │  to GPU     │                                │                │
│  └──────┬──────┘                                │                │
│         │                                       │                │
│         ▼                                       │                │
│  ┌─────────────┐     GPU done                  │                │
│  │  Wait /     │ ──────────────────────────────┘                │
│  │  Poll       │                                                  │
│  └─────────────┘                                                  │
└──────────────────────────────────────────────────────────────────┘
```

### 7.3 Cancellation Strategy

```
┌──────────────────────────────────────────────────────────────────┐
│ Frame Cancellation (Slider Drag)                                  │
│                                                                    │
│  Problem: User drags slider fast → GPU queue fills with stale     │
│           frames → input lag accumulates                          │
│                                                                    │
│  Solution: Double-buffered submission with cancellation           │
│                                                                    │
│  struct RenderState {                                              │
│      frame_number: u64,                                           │
│      in_flight: Option<InFlightFrame>,                            │
│  }                                                                │
│                                                                    │
│  struct InFlightFrame {                                           │
│      frame_number: u64,                                           │
│      submission_id: SubmissionId,                                 │
│  }                                                                │
│                                                                    │
│  // When new params arrive while frame is in-flight:              │
│  fn on_params_changed(&mut self) {                                │
│      self.frame_number += 1;                                      │
│      // Don't wait for previous frame — just mark it stale        │
│      // The GPU will finish it, but we won't display the result   │
│      // Next frame's compute starts fresh with new params         │
│  }                                                                │
│                                                                    │
│  // wgpu doesn't support mid-queue cancellation, so:              │
│  // Strategy: limit in-flight frames to 1                         │
│  // If GPU is busy, skip this frame (drop it)                     │
│  // Slider drag at 60fps → some frames dropped → user sees 30fps  │
│  // but each visible frame uses LATEST params (no lag)            │
└──────────────────────────────────────────────────────────────────┘
```

### 7.4 Progressive Rendering

```
┌──────────────────────────────────────────────────────────────────┐
│ Progressive Refinement                                            │
│                                                                    │
│  When viewport changes (zoom/pan):                                │
│                                                                    │
│  Pass 1 (immediate):                                              │
│    - Render only center 4 tiles at full resolution                │
│    - Use cached/lower-LOD textures for peripheral tiles           │
│    - Display immediately (< 5ms)                                  │
│                                                                    │
│  Pass 2 (within 16ms):                                            │
│    - Render next ring of tiles (8-12 tiles)                       │
│    - Full resolution                                              │
│                                                                    │
│  Pass 3 (within 33ms):                                            │
│    - Render remaining visible tiles                                │
│    - All tiles now at full resolution                             │
│                                                                    │
│  Implementation:                                                  │
│    - TilePriority already sorts by distance from center           │
│    - Scheduler processes tiles in priority order                  │
│    - Each batch is a separate queue.submit()                      │
│    - Surface auto-presents after each submit (if vsync off)      │
│    - Or: accumulate into one submit for tear-free presentation    │
└──────────────────────────────────────────────────────────────────┘
```

---

## 8. GPU Synchronization

### 8.1 Frame Overlap Strategy

```
┌──────────────────────────────────────────────────────────────────┐
│ Triple Buffering with Frame Overlap                               │
│                                                                    │
│  Frame N:                                                         │
│    CPU: build commands for tile batch 1                           │
│    GPU: compute batch 1 → render → present                        │
│                                                                    │
│  Frame N+1:                                                       │
│    CPU: build commands for tile batch 2 (while GPU does batch 1)  │
│    GPU: compute batch 2 → render → present                        │
│                                                                    │
│  Key wgpu primitives:                                             │
│    - queue.submit() is async (returns immediately)                │
│    - device.poll(Maintain::Poll) checks completion without block  │
│    - OnSubmissionComplete callback for precise sync               │
│                                                                    │
│  Avoid:                                                           │
│    - device.poll(Maintain::Wait) — blocks CPU                     │
│    - map_async with Wait — blocks                                 │
│    - Synchronous readback — never                                 │
│                                                                    │
│  Use:                                                             │
│    - OnSubmissionComplete for reclaiming resources                │
│    - Maintain::Poll for non-blocking checks                       │
│    - SubmissionIndex for tracking in-flight work                  │
└──────────────────────────────────────────────────────────────────┘
```

### 8.2 Command Buffer Batching

```rust
/// Build all compute passes for all dirty tiles into ONE command buffer.
/// This minimizes submit overhead and lets the driver optimize internally.
fn build_frame_commands(
    device: &wgpu::Device,
    tile_manager: &GpuTileManager,
    pipeline: &ComputePipeline,
    dirty_tiles: &[TileCoord],
) -> wgpu::CommandBuffer {
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Frame Encoder"),
    });

    for &tile_coord in dirty_tiles {
        let tile = tile_manager.get_tile(tile_coord);
        let mut src_side = PingSide::A;

        for (i, pass) in pipeline.passes.iter().enumerate() {
            if pipeline.skip_flags & (1 << i) != 0 {
                continue;
            }

            let src_view = tile.get_ping_view(src_side);
            let dst_view = tile.get_ping_view(src_side.flip());
            let bind_group = pipeline.create_bind_group(src_view, dst_view, pass);

            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(&format!("{} tile({},{})", pass.name, tile_coord.x, tile_coord.y)),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&pass.pipeline);
            cpass.set_bind_group(0, &bind_group, &[]);
            cpass.dispatch_workgroups(
                (TILE_SIZE + 7) / 8,
                (TILE_SIZE + 7) / 8,
                1,
            );

            src_side.flip();
        }
    }

    encoder.finish()
}
```

### 8.3 Staging Buffer Sync

```
┌──────────────────────────────────────────────────────────────────┐
│ Upload Synchronization                                            │
│                                                                    │
│  Initial image upload (one-time):                                 │
│    1. Map staging buffer (async)                                  │
│    2. Write CPU data to mapped region                             │
│    3. Unmap                                                       │
│    4. encoder.copy_buffer_to_texture(staging → gpu_texture)       │
│    5. Submit                                                      │
│                                                                    │
│  After this, the GPU texture is populated. No further uploads     │
│  needed until a new image is loaded.                              │
│                                                                    │
│  For images > 16MP, upload in tile batches:                       │
│    - 4MB staging page holds ~4 tiles (256×256×4 bytes each)       │
│    - Upload tiles in batches, submit between batches              │
│    - Start compute on uploaded tiles while uploading next batch   │
│    - This overlaps I/O and compute                                │
│                                                                    │
│  Ring buffer:                                                     │
│    Page 0: upload tiles 0-3   → submit → compute tiles 0-3       │
│    Page 1: upload tiles 4-7   → submit → compute tiles 4-7       │
│    Page 0: upload tiles 8-11  → submit → compute tiles 8-11      │
│    (By the time Page 0 is reused, its previous upload is done)    │
└──────────────────────────────────────────────────────────────────┘
```

---

## 9. HDR-Ready Color Pipeline

### 9.1 Texture Format Strategy

```
┌──────────────────────────────────────────────────────────────────┐
│ Texture Format Decision Tree                                      │
│                                                                    │
│  Source image (uploaded):                                         │
│    Format: rgba8unorm (sRGB)                                      │
│    Reason: 4 bytes/pixel, matches most image files                │
│    Size: 24MP × 4 = 96MB VRAM                                     │
│                                                                    │
│  Intermediate textures (ping-pong):                               │
│    Format: rgba16float                                            │
│    Reason: HDR range, no clamping, sufficient precision           │
│    Size: 256×256 × 8 = 512KB per texture                         │
│    Per tile: 2 textures = 1MB                                     │
│    Visible tiles (~40): 40MB                                      │
│                                                                    │
│  LUT texture (3D):                                                │
│    Format: rgba16float, 3D texture                                │
│    Size: 33³ × 8 = ~285KB (for 33×33×33 LUT)                    │
│                                                                    │
│  Final presentation:                                              │
│    Format: Surface format (bgra8unorm typically)                  │
│    Render pass converts rgba16float → bgra8unorm with tonemap     │
│                                                                    │
│  WHY rgba16float for intermediates:                               │
│    - 16-bit float has range ±65504, sufficient for HDR            │
│    - No clamping between passes (exposure can go >1.0)            │
│    - 8 bytes/pixel is acceptable for tile-sized textures          │
│    - GPU float texture sampling is hardware-accelerated           │
│    - ACES tonemap operates in linear float space                  │
│                                                                    │
│  WHY NOT rgba32float:                                             │
│    - 16 bytes/pixel doubles bandwidth                             │
│    - 16-bit precision sufficient for display-referred content     │
│    - 32-bit only needed for scene-linear HDR (future)             │
└──────────────────────────────────────────────────────────────────┘
```

### 9.2 Color Pipeline Stages

```
┌──────────────────────────────────────────────────────────────────┐
│ Complete Color Pipeline on GPU                                    │
│                                                                    │
│  Stage 1: Source (rgba8unorm sRGB)                                │
│    │  Upload from CPU, decode sRGB gamma in shader                │
│    │  linear = pow(srgb, 2.2)  // approximate                     │
│    ▼                                                              │
│  Stage 2: Linear Working Space (rgba16float)                      │
│    │  All adjustments operate in linear light                     │
│    │  This is mathematically correct for exposure/curves          │
│    ▼                                                              │
│  Stage 3: Adjustment Chain (rgba16float)                          │
│    │  WB → Exposure → Curves → HSL → ... → LUT                   │
│    │  All in linear space                                        │
│    ▼                                                              │
│  Stage 4: Tone Mapping (rgba16float → rgba8unorm)                │
│    │  ACES: maps scene-linear → display-referred                  │
│    │  Reinhard: simple compression                                │
│    ▼                                                              │
│  Stage 5: Display Transform                                       │
│    │  Apply display gamma (sRGB EOTF inverse)                     │
│    │  Optional: soft proofing with ICC profile                    │
│    ▼                                                              │
│  Stage 6: Presentation (surface format)                           │
│    Render pass: sample final texture → screen quad                │
└──────────────────────────────────────────────────────────────────┘
```

### 9.3 sRGB Decode in Compute Shader

```wgsl
// Decode sRGB to linear (applied once at source texture read)
fn srgb_to_linear(srgb: vec3<f32>) -> vec3<f32> {
    return select(
        pow((srgb + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4)),
        srgb / vec3<f32>(12.92),
        srgb <= vec3<f32>(0.04045)
    );
}

// Encode linear to sRGB (applied at final output)
fn linear_to_srgb(lin: vec3<f32>) -> vec3<f32> {
    return select(
        vec3<f32>(1.055) * pow(lin, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055),
        lin * vec3<f32>(12.92),
        lin <= vec3<f32>(0.0031308)
    );
}
```

---

## 10. GPU Histogram Pipeline

### 10.1 Histogram Architecture

```
┌──────────────────────────────────────────────────────────────────┐
│ GPU Histogram Pipeline                                            │
│                                                                    │
│  Problem: CPU histogram iterates all pixels every frame           │
│  Solution: Compute shader reduction                               │
│                                                                    │
│  Pass 1: Tile-local histogram (per 256×256 tile)                  │
│    - Each workgroup computes histogram for its 8×8 block          │
│    - 1024 workgroups × 256 bins × 3 channels = atomic adds       │
│    - Output: 256×3 uint32 buffer per tile                         │
│                                                                    │
│  Pass 2: Merge tile histograms                                    │
│    - Sum all tile-local histograms                                │
│    - Single workgroup, 256 threads, each sums one bin             │
│    - Output: 256×3 uint32 final histogram                         │
│                                                                    │
│  Pass 3: Normalize (optional, on GPU)                             │
│    - Find max bin value                                           │
│    - Normalize to 0.0-1.0 float                                   │
│    - Output: 256×3 float buffer ready for UI rendering            │
│                                                                    │
│  Async:                                                           │
│    - Histogram runs on a SEPARATE encoder submission              │
│    - Does NOT block the adjustment pipeline                       │
│    - Uses device.poll(Poll) to check completion                   │
│    - Reads result via staging buffer (async map)                  │
│    - UI displays previous frame's histogram (1-frame lag = OK)    │
└──────────────────────────────────────────────────────────────────┘
```

### 10.2 Histogram Compute Shader

```wgsl
// histogram.wgsl
// Pass 1: Per-tile histogram using atomic operations

var<workgroup> local_hist: array<atomic<u32>, 768>;  // 256 bins × 3 channels

@compute @workgroup_size(8, 8)
fn hist_pass1(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(workgroup_id) wid: vec3<u32>,
) {
    // Initialize shared memory
    let idx = lid.y * 8u + lid.x;
    for (var i = idx; i < 768u; i += 64u) {
        atomicStore(&local_hist[i], 0u);
    }
    workgroupBarrier();

    // Each thread processes multiple pixels (256 pixels / 64 threads = 4 each)
    let tile_x = wid.x * 256u;
    let tile_y = wid.y * 256u;

    for (var i = 0u; i < 4u; i++) {
        let px = tile_x + (idx * 4u + i) % 256u;
        let py = tile_y + (idx * 4u + i) / 256u;
        let color = textureLoad(input_tex, vec2<u32>(px, py), 0);
        let r_bin = u32(color.r * 255.0);
        let g_bin = u32(color.g * 255.0);
        let b_bin = u32(color.b * 255.0);
        atomicAdd(&local_hist[r_bin], 1u);
        atomicAdd(&local_hist[256u + g_bin], 1u);
        atomicAdd(&local_hist[512u + b_bin], 1u);
    }
    workgroupBarrier();

    // Write to global buffer
    for (var i = idx; i < 768u; i += 64u) {
        let val = atomicLoad(&local_hist[i]);
        atomicAdd(&output_bins[i], val);
    }
}
```

---

## 11. AI Integration Boundary

### 11.1 Architecture for AI Inference

```
┌──────────────────────────────────────────────────────────────────┐
│ AI Integration Architecture                                       │
│                                                                    │
│  ┌──────────────────────┐     IPC      ┌──────────────────────┐ │
│  │ Main Process         │ ◄──────────► │ AI Worker Process    │ │
│  │ (egui + wgpu + engine)│  Unix socket │ (ONNX Runtime)       │ │
│  │                      │              │                      │ │
│  │ - UI rendering       │              │ - Model loading      │ │
│  │ - Compute pipeline   │              │ - Inference          │ │
│  │ - Tile management    │              │ - Post-processing    │ │
│  │                      │              │                      │ │
│  │ VRAM: ~60% budget    │              │ VRAM: ~30% budget    │ │
│  └──────────┬───────────┘              └──────────┬───────────┘ │
│             │                                       │             │
│             │ Shared Memory (pixel data)            │             │
│             │ mmap'd region for large tensors       │             │
│             │                                       │             │
│  ┌──────────▼───────────────────────────────────────▼───────────┐ │
│  │                    GPU (Physical)                              │ │
│  │                                                               │ │
│  │  wgpu queue (compute + render)                                │ │
│  │  ┌─────────────────┐  ┌─────────────────────────────────┐   │ │
│  │  │ Image Pipeline  │  │ ONNX Runtime (CUDA/CoreML)      │   │ │
│  │  │ (Vulkan/Metal)  │  │ (separate GPU context)          │   │ │
│  │  │                 │  │                                 │   │ │
│  │  │ - adjustments   │  │ - segmentation inference        │   │ │
│  │  │ - compositing   │  │ - face detection                │   │ │
│  │  │ - presentation  │  │ - mask generation               │   │ │
│  │  └─────────────────┘  └─────────────────────────────────┘   │ │
│  └───────────────────────────────────────────────────────────────┘ │
│                                                                    │
│  VRAM Budget (RTX 3060 12GB):                                     │
│    Image pipeline:    ~4GB  (textures + compute)                  │
│    AI models:         ~2GB  (loaded ONNX models)                  │
│    AI inference:      ~1GB  (input/output tensors)                │
│    Safety margin:     ~5GB                                        │
│                                                                    │
│  Scheduling:                                                      │
│    - AI inference runs on separate GPU queue (async compute)      │
│    - Does NOT block image pipeline                                │
│    - VRAM manager pre-checks before loading models                │
│    - If VRAM low: evict tile textures first, then AI models       │
└──────────────────────────────────────────────────────────────────┘
```

### 11.2 AI ↔ Pipeline Data Flow

```
┌──────────────────────────────────────────────────────────────────┐
│ AI Mask Integration                                               │
│                                                                    │
│  User requests: "Select sky"                                      │
│    │                                                              │
│    ▼                                                              │
│  Main Process:                                                    │
│    1. Downscale image to 512×512                                  │
│    2. Copy to shared memory                                       │
│    3. Send IPC message: SegmentRequest(model="deeplab", class=sky)│
│    │                                                              │
│    ▼                                                              │
│  AI Process:                                                      │
│    1. Read from shared memory                                     │
│    2. Run ONNX inference                                          │
│    3. Generate binary mask (512×512)                               │
│    4. Write mask to shared memory                                 │
│    5. Send IPC response: SegmentComplete                          │
│    │                                                              │
│    ▼                                                              │
│  Main Process:                                                    │
│    1. Read mask from shared memory                                │
│    2. Upscale mask to full resolution (GPU compute)               │
│    3. Upload mask as texture                                      │
│    4. Create masked adjustment: Exposure(-1.0, mask=sky_tex)      │
│    5. Sky darkened, rest of image unchanged                       │
│                                                                    │
│  Timing: ~50ms GPU inference + ~5ms IPC + ~2ms upload = ~60ms    │
│  User perceives: "Select sky" → mask appears in <100ms           │
└──────────────────────────────────────────────────────────────────┘
```

---

## 12. Performance Targets & Analysis

### 12.1 Performance Budget

| Operation | Target | Budget |
|-----------|--------|--------|
| Slider drag (per frame) | <16ms | Compute: 2ms, Render: 1ms, CPU: 1ms |
| Zoom/Pan | <16ms | Only re-render visible tiles |
| Image load (24MP) | <500ms | Decode: 200ms, Upload: 100ms, Compute: 200ms |
| Export (24MP JPEG) | <500ms | Full compute: 200ms, Encode: 300ms |
| VRAM (24MP, editing) | <1GB | Source: 96MB, Ping-pong: 40MB, Overhead: 50MB |
| AI segmentation | <500ms | Inference: 50ms, Upload: 5ms |

### 12.2 Memory Bandwidth Analysis

```
┌──────────────────────────────────────────────────────────────────┐
│ Bandwidth Budget (24MP, single slider drag)                       │
│                                                                    │
│  Source texture read (once):                                      │
│    24MP × 4 bytes = 96MB read                                     │
│                                                                    │
│  12 compute passes × (read + write):                              │
│    12 × 2 × tile_area × 8 bytes                                   │
│    For visible tiles (~40): 12 × 2 × 256² × 8 × 40 = 2.5GB      │
│    But tiles are 256×256, so: 12 × 2 × 256² × 8 = 12.5MB/tile   │
│    40 tiles × 12.5MB = 500MB total bandwidth                      │
│                                                                    │
│  RTX 3060 memory bandwidth: 360 GB/s                              │
│  500MB / 360GB/s = 1.4ms                                          │
│                                                                    │
│  This is well within the 16ms frame budget.                       │
│  Even with 2x overhead (cache misses, barriers): ~3ms             │
│                                                                    │
│  For full 24MP (all tiles): 960 tiles × 12.5MB = 12GB            │
│  12GB / 360GB/s = 33ms (one-time, for export)                    │
│  This is acceptable for export (no frame budget)                  │
└──────────────────────────────────────────────────────────────────┘
```

### 12.3 Occupancy Analysis

```
┌──────────────────────────────────────────────────────────────────┐
│ GPU Occupancy (Compute Shaders)                                   │
│                                                                    │
│  Workgroup size: 8×8 = 64 threads                                 │
│  Registers per thread: ~20 (typical for our shaders)              │
│  Shared memory per workgroup: 0 (most shaders) or 1.5KB (denoise)│
│                                                                    │
│  RTX 3060:                                                        │
│    Max threads per SM: 1536                                       │
│    Max workgroups per SM: 1536/64 = 24                            │
│    Register file: 65536 per SM → 65536/20 = 3276 threads max     │
│    → Occupancy limited by registers: 1536/3276 = 47%              │
│    → 12 active workgroups per SM                                  │
│    → 48 SMs × 12 = 576 concurrent workgroups                     │
│    → We dispatch 1024 per tile → ~2 SM waves per tile             │
│                                                                    │
│  This is good occupancy. Not optimal, but sufficient.             │
│  Optimization: reduce register pressure in complex shaders.       │
└──────────────────────────────────────────────────────────────────┘
```

---

## 13. Rust Module Layout

```
src/
├── gpu/
│   ├── mod.rs                     # GPU module root
│   ├── device.rs                  # Device creation, feature detection
│   ├── pool.rs                    # TexturePool, StagingRing
│   ├── pipeline.rs                # ComputePipeline (linear pass chain)
│   ├── scheduler.rs               # RenderScheduler, priority, cancellation
│   ├── tile_gpu.rs                # GpuTileManager, tile state machine
│   ├── histogram.rs               # GPU histogram pipeline
│   ├── color.rs                   # ColorManager (ICC, soft proof)
│   └── shaders/
│       ├── mod.rs                 # Shader module include_str!()s
│       ├── tile.wgsl              # Presentation shader (existing)
│       ├── white_balance.wgsl
│       ├── exposure.wgsl
│       ├── curves.wgsl
│       ├── hsl.wgsl
│       ├── color_grading.wgsl
│       ├── vignette.wgsl
│       ├── grain.wgsl
│       ├── sharpen.wgsl
│       ├── denoise.wgsl
│       ├── lut.wgsl
│       ├── tone_map.wgsl
│       ├── histogram.wgsl
│       └── utils.wgsl
├── viewport/
│   ├── mod.rs
│   ├── renderer.rs                # Existing: simplified to use gpu::pipeline
│   └── interaction.rs             # Existing
├── engine/                        # Phase 1: CPU fallback (kept for tests)
│   ├── adjustments/
│   │   ├── mod.rs                 # apply_adjustments() — CPU fallback
│   │   └── ...
│   ├── pipeline.rs                # PipelineNode trait — CPU fallback
│   └── ...
└── ...
```

### 13.1 Key Structs

```rust
// gpu/device.rs
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub features: GpuFeatures,
    pub limits: GpuLimits,
}

// gpu/pool.rs
pub struct TexturePool { ... }
pub struct StagingRing { ... }

// gpu/pipeline.rs
pub struct GpuComputePipeline {
    passes: Vec<ComputePass>,
    skip_flags: u32,
    ping_desc: TextureDesc,
    uniform_ring: UniformRing,
    bind_group_layout: wgpu::BindGroupLayout,
}

pub struct ComputePass {
    name: String,
    pipeline: wgpu::ComputePipeline,
    params_size: u64,
}

// gpu/scheduler.rs
pub struct RenderScheduler {
    state: SchedulerState,
    frame_number: u64,
    max_in_flight: usize,
    pending_tiles: Vec<TileJob>,
}

pub struct TileJob {
    coord: TileCoord,
    priority: u32,
    passes_needed: u32,  // bitmask
}

// gpu/tile_gpu.rs
pub struct GpuTileManager {
    tiles: Vec<GpuTile>,
    image_width: u32,
    image_height: u32,
    tile_size: u32,
}

pub struct GpuTile {
    coord: TileCoord,
    source: Option<wgpu::Texture>,
    ping: [Option<wgpu::Texture>; 2],
    latest: usize,
    state: TileState,
    priority: u32,
    params_hash: u64,
}
```

---

## 14. Risk & Tradeoffs

| Risk | Mitigation |
|------|------------|
| wgpu compute limitations on older GPUs | Keep CPU fallback path (Phase 1 code) |
| rgba16float not supported on all hardware | Fall back to rgba8unorm with precision loss |
| Large texture allocation failures | TexturePool with LRU eviction to system memory |
| AI process VRAM contention | Separate process, explicit VRAM budget negotiation |
| Sharpen/denoise kernel crosses tile boundaries | Expand dirty region, load halo pixels from neighbors |
| Histogram atomic contention | Use shared memory reduction before global atomics |
| Slider drag latency on integrated GPU | Reduce visible tile count, use LOD for distant tiles |
| wgpu API instability | Pin wgpu version, abstract behind gpu:: module |

---

## 15. Migration Roadmap (Phase 1 → Phase 2)

```
┌──────────────────────────────────────────────────────────────────┐
│ Migration Steps (incremental, not big-bang)                       │
│                                                                    │
│  Step 1: GPU Texture Pool + Staging Ring                          │
│    - Replace create_texture() churn with pool                     │
│    - Add staging buffer ring for uploads                          │
│    - Keep CPU adjustments, just improve upload path               │
│    - Verify: same visual result, fewer allocations                │
│                                                                    │
│  Step 2: Single Compute Pass (Exposure only)                      │
│    - Write exposure.wgsl compute shader                           │
│    - Wire up: source texture → compute → render                  │
│    - Keep all other adjustments on CPU                            │
│    - Verify: exposure slider is GPU-accelerated                   │
│                                                                    │
│  Step 3: Full Compute Pipeline                                    │
│    - Port all 12 adjustments to WGSL compute shaders             │
│    - Implement ping-pong texture strategy                         │
│    - Remove CPU adjustment path (keep as fallback)                │
│    - Verify: all adjustments work on GPU                          │
│                                                                    │
│  Step 4: Tile-Based GPU Scheduling                                │
│    - Implement GpuTileManager                                     │
│    - Implement RenderScheduler with priority                      │
│    - Implement dirty tile tracking                                │
│    - Verify: only dirty tiles re-computed                         │
│                                                                    │
│  Step 5: GPU Histogram                                            │
│    - Implement histogram compute shader                           │
│    - Async execution (separate submission)                        │
│    - Verify: histogram updates without blocking viewport          │
│                                                                    │
│  Step 6: HDR Color Pipeline                                       │
│    - Switch intermediates to rgba16float                          │
│    - Add sRGB decode at source, encode at output                  │
│    - Add ACES tonemap as final compute pass                       │
│    - Verify: correct HDR handling                                 │
│                                                                    │
│  Step 7: AI Integration Boundary                                  │
│    - Shared memory IPC for AI process                             │
│    - Mask texture upload from AI output                           │
│    - Verify: AI masks integrate with adjustment pipeline          │
│                                                                    │
│  Each step is independently testable and deployable.              │
│  CPU fallback always available if GPU path fails.                 │
└──────────────────────────────────────────────────────────────────┘
```
