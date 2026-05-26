# Phase 2: Core Features Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Extend PhotonFlow with professional image processing (LUT, sharpen, denoise, vignette, grain, color grading), a preset system, RAW development pipeline, and color management — everything except AI/ML features.

**Architecture:** All new adjustments extend the existing `PipelineNode` trait (CPU-based, RGBA byte slices). Data structs are added to `AdjustmentStack` in `document.rs`. Each task adds one adjustment end-to-end: data struct → PipelineNode → pipeline wiring → UI controls. RAW and color management are independent subsystems with their own modules.

**Tech Stack:** Rust, egui 0.32, existing `PipelineNode` trait, `rawloader` (RAW), `lcms2` (ICC), `palette` (color science)

---

## Group A: Image Processing Pipeline Extensions

### Task 1: Color Grading (Shadows / Midtones / Highlights)

**Files:**
- Modify: `src/data/document.rs` — add `ColorGrading` struct to `AdjustmentStack`
- Create: `src/engine/adjustments/color_grading.rs` — `ColorGradingNode` implementing `PipelineNode`
- Modify: `src/engine/adjustments/mod.rs` — register new module, wire into `apply_adjustments` and `adjustment_hash`
- Modify: `src/ui/adjustments.rs` — add color grading section to UI

- [ ] **Step 1: Add ColorGrading data struct**

In `src/data/document.rs`, add after the `Hsl` struct:

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ColorGrading {
    pub shadows_hue: f32,        // 0-360
    pub shadows_saturation: f32, // 0-100
    pub midtones_hue: f32,       // 0-360
    pub midtones_saturation: f32,// 0-100
    pub highlights_hue: f32,     // 0-360
    pub highlights_saturation: f32, // 0-100
    pub balance: f32,            // -100 to 100 (shift split point)
}
```

Add `pub color_grading: Option<ColorGrading>` to `AdjustmentStack` (after `hsl`). Update `is_empty()` and `len()` to include it. Add `set_color_grading` method.

- [ ] **Step 2: Create ColorGradingNode**

Create `src/engine/adjustments/color_grading.rs`:

```rust
use crate::engine::pipeline::PipelineNode;

pub struct ColorGradingNode {
    shadows_hue: f32,
    shadows_sat: f32,
    midtones_hue: f32,
    midtones_sat: f32,
    highlights_hue: f32,
    highlights_sat: f32,
    balance: f32,
}

impl ColorGradingNode {
    pub fn new(
        shadows_hue: f32, shadows_sat: f32,
        midtones_hue: f32, midtones_sat: f32,
        highlights_hue: f32, highlights_sat: f32,
        balance: f32,
    ) -> Self {
        Self {
            shadows_hue, shadows_sat,
            midtones_hue, midtones_sat,
            highlights_hue, highlights_sat,
            balance,
        }
    }
}

impl PipelineNode for ColorGradingNode {
    fn name(&self) -> &str { "color_grading" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.shadows_hue.to_bits().hash(&mut hasher);
        self.shadows_sat.to_bits().hash(&mut hasher);
        self.midtones_hue.to_bits().hash(&mut hasher);
        self.midtones_sat.to_bits().hash(&mut hasher);
        self.highlights_hue.to_bits().hash(&mut hasher);
        self.highlights_sat.to_bits().hash(&mut hasher);
        self.balance.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        let balance_shift = self.balance / 200.0; // -0.5 to 0.5
        let shadow_end = (0.33 + balance_shift).clamp(0.1, 0.5);
        let highlight_start = (0.67 + balance_shift).clamp(0.5, 0.9);

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;

            // Compute weights for shadows, midtones, highlights
            let shadow_weight = if lum < shadow_end {
                1.0 - (lum / shadow_end)
            } else {
                0.0
            };
            let highlight_weight = if lum > highlight_start {
                (lum - highlight_start) / (1.0 - highlight_start)
            } else {
                0.0
            };
            let midtone_weight = 1.0 - shadow_weight - highlight_weight;

            // Apply color tint
            let (sr, sg, sb) = hsl_to_rgb(self.shadows_hue / 360.0, self.shadows_sat / 100.0, 0.5);
            let (mr, mg, mb) = hsl_to_rgb(self.midtones_hue / 360.0, self.midtones_sat / 100.0, 0.5);
            let (hr, hg, hb) = hsl_to_rgb(self.highlights_hue / 360.0, self.highlights_sat / 100.0, 0.5);

            let strength = 0.3; // Blend factor
            let r = r + (shadow_weight * (sr - 0.5) + midtone_weight * (mr - 0.5) + highlight_weight * (hr - 0.5)) * strength;
            let g = g + (shadow_weight * (sg - 0.5) + midtone_weight * (mg - 0.5) + highlight_weight * (hg - 0.5)) * strength;
            let b = b + (shadow_weight * (sb - 0.5) + midtone_weight * (mb - 0.5) + highlight_weight * (hb - 0.5)) * strength;

            let offset = i * 4;
            output[offset] = (r.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}

// Reuse hsl_to_rgb from hsl.rs — copy the function here or extract to a shared util
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s == 0.0 { return (l, l, l); }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let r = hue_to_rgb(p, q, h + 1.0 / 3.0);
    let g = hue_to_rgb(p, q, h);
    let b = hue_to_rgb(p, q, h - 1.0 / 3.0);
    (r, g, b)
}

fn hue_to_rgb(p: f32, q: f32, t: f32) -> f32 {
    let t = t.rem_euclid(1.0);
    if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t }
    else if t < 1.0 / 2.0 { q }
    else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 }
    else { p }
}
```

- [ ] **Step 3: Register in adjustments/mod.rs**

Add `pub mod color_grading;` at the top. In `apply_adjustments`, add after the HSL block:

```rust
    if let Some(ref cg) = stack.color_grading {
        pipeline.add_node(Box::new(ColorGradingNode::new(
            cg.shadows_hue, cg.shadows_saturation,
            cg.midtones_hue, cg.midtones_saturation,
            cg.highlights_hue, cg.highlights_saturation,
            cg.balance,
        )));
    }
```

In `adjustment_hash`, add after the HSL block:

```rust
    if let Some(ref cg) = stack.color_grading {
        hash_f32!(cg.shadows_hue);
        hash_f32!(cg.shadows_saturation);
        hash_f32!(cg.midtones_hue);
        hash_f32!(cg.midtones_saturation);
        hash_f32!(cg.highlights_hue);
        hash_f32!(cg.highlights_saturation);
        hash_f32!(cg.balance);
    }
```

- [ ] **Step 4: Add UI section**

In `src/ui/adjustments.rs`, add a new collapsing section after HSL:

```rust
        ui.add_space(8.0);
        ui.collapsing(egui::RichText::new("色彩分级").strong(), |ui| {
            let cg = stack.color_grading.get_or_insert(Default::default());
            ui.label(egui::RichText::new("阴影").size(12.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
            slider_row(ui, "色相", &mut cg.shadows_hue, 0.0..=360.0, Format::Int);
            slider_row(ui, "饱和度", &mut cg.shadows_saturation, 0.0..=100.0, Format::Int);
            ui.add_space(4.0);
            ui.label(egui::RichText::new("中间调").size(12.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
            slider_row(ui, "色相", &mut cg.midtones_hue, 0.0..=360.0, Format::Int);
            slider_row(ui, "饱和度", &mut cg.midtones_saturation, 0.0..=100.0, Format::Int);
            ui.add_space(4.0);
            ui.label(egui::RichText::new("高光").size(12.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
            slider_row(ui, "色相", &mut cg.highlights_hue, 0.0..=360.0, Format::Int);
            slider_row(ui, "饱和度", &mut cg.highlights_saturation, 0.0..=100.0, Format::Int);
            ui.add_space(4.0);
            slider_row(ui, "平衡", &mut cg.balance, -100.0..=100.0, Format::Int);
        });
```

- [ ] **Step 5: Verify and commit**

Run: `cargo check && cargo test`
```bash
git add -A
git commit -m "feat: add color grading adjustment (shadows/midtones/highlights)"
```

---

### Task 2: Vignette

**Files:**
- Modify: `src/data/document.rs` — add `Vignette` struct
- Create: `src/engine/adjustments/vignette.rs`
- Modify: `src/engine/adjustments/mod.rs`
- Modify: `src/ui/adjustments.rs`

- [ ] **Step 1: Add Vignette data struct**

In `src/data/document.rs`:

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Vignette {
    pub amount: f32,   // -100 to 100 (negative = darken, positive = lighten)
    pub midpoint: f32, // 0-100
    pub roundness: f32,// -100 to 100
    pub feather: f32,  // 0-100
}
```

Add `pub vignette: Option<Vignette>` to `AdjustmentStack`. Update `is_empty()`, `len()`, add setter.

- [ ] **Step 2: Create VignetteNode**

Create `src/engine/adjustments/vignette.rs`:

```rust
use crate::engine::pipeline::PipelineNode;

pub struct VignetteNode {
    amount: f32,
    midpoint: f32,
    roundness: f32,
    feather: f32,
}

impl VignetteNode {
    pub fn new(amount: f32, midpoint: f32, roundness: f32, feather: f32) -> Self {
        Self { amount, midpoint, roundness, feather }
    }
}

impl PipelineNode for VignetteNode {
    fn name(&self) -> &str { "vignette" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.amount.to_bits().hash(&mut hasher);
        self.midpoint.to_bits().hash(&mut hasher);
        self.roundness.to_bits().hash(&mut hasher);
        self.feather.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        // Determine image dimensions from buffer length (assume square-ish for now)
        let pixel_count = input.len() / 4;
        let dim = (pixel_count as f32).sqrt();
        let w = dim;
        let h = dim;

        let cx = w / 2.0;
        let cy = h / 2.0;
        let max_dist = ((cx * cx + cy * cy) as f32).sqrt();

        let midpoint_norm = self.midpoint / 100.0;
        let feather_norm = self.feather / 100.0;
        let roundness_factor = 1.0 + self.roundness / 100.0;
        let amount = self.amount / 100.0;

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let px = (i as f32 % w) as f32;
            let py = (i as f32 / w) as f32;

            let dx = (px - cx) / cx;
            let dy = (py - cy) / cy;

            // Elliptical distance
            let dist = ((dx * dx + roundness_factor * dy * dy) as f32).sqrt();
            let normalized_dist = dist * max_dist / (w.max(h) / 2.0);

            // Apply midpoint and feather
            let vignette = 1.0 - amount * smoothstep(midpoint_norm, midpoint_norm + feather_norm, normalized_dist);

            let r = chunk[0] as f32 * vignage;
            let g = chunk[1] as f32 * vignage;
            let b = chunk[2] as f32 * vignage;
            let a = chunk[3];

            let offset = i * 4;
            output[offset] = r.clamp(0.0, 255.0) as u8;
            output[offset + 1] = g.clamp(0.0, 255.0) as u8;
            output[offset + 2] = b.clamp(0.0, 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
```

- [ ] **Step 3: Register, add UI, verify, commit**

Same pattern as Task 1: register in mod.rs, add collapsing UI section with slider_row calls, `cargo check`, commit.

```bash
git commit -m "feat: add vignette adjustment"
```

---

### Task 3: Grain / Film Texture

**Files:**
- Modify: `src/data/document.rs`
- Create: `src/engine/adjustments/grain.rs`
- Modify: `src/engine/adjustments/mod.rs`
- Modify: `src/ui/adjustments.rs`

- [ ] **Step 1: Add Grain data struct**

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Grain {
    pub amount: f32,  // 0-100
    pub size: f32,    // 0-100
    pub roughness: f32, // 0-100
}
```

Add to `AdjustmentStack`, update `is_empty()`, `len()`, add setter.

- [ ] **Step 2: Create GrainNode**

Create `src/engine/adjustments/grain.rs`:

```rust
use crate::engine::pipeline::PipelineNode;

pub struct GrainNode {
    amount: f32,
    size: f32,
    roughness: f32,
}

impl GrainNode {
    pub fn new(amount: f32, size: f32, roughness: f32) -> Self {
        Self { amount, size, roughness }
    }
}

/// Simple hash-based noise (no external RNG dependency)
fn hash_noise(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h = h ^ (h >> 16);
    (h as f32) / (u32::MAX as f32)
}

impl PipelineNode for GrainNode {
    fn name(&self) -> &str { "grain" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.amount.to_bits().hash(&mut hasher);
        self.size.to_bits().hash(&mut hasher);
        self.roughness.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        let pixel_count = input.len() / 4;
        let w = (pixel_count as f32).sqrt() as u32;
        let grain_scale = 1.0 + self.size / 25.0; // 1.0-5.0
        let amount = self.amount / 100.0 * 0.3;    // Scale down
        let roughness = self.roughness / 100.0;

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let x = i as u32 % w;
            let y = i as u32 / w;

            // Sample noise at grain scale
            let nx = (x as f32 / grain_scale) as u32;
            let ny = (y as f32 / grain_scale) as u32;
            let noise = hash_noise(nx, ny);

            // Mix fine and coarse noise based on roughness
            let fine = hash_noise(x, y);
            let mixed = noise * (1.0 - roughness) + fine * roughness;

            // Center noise around 0
            let grain = (mixed - 0.5) * amount;

            let r = chunk[0] as f32 + grain * 255.0;
            let g = chunk[1] as f32 + grain * 255.0;
            let b = chunk[2] as f32 + grain * 255.0;
            let a = chunk[3];

            let offset = i * 4;
            output[offset] = r.clamp(0.0, 255.0) as u8;
            output[offset + 1] = g.clamp(0.0, 255.0) as u8;
            output[offset + 2] = b.clamp(0.0, 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}
```

- [ ] **Step 3: Register, add UI, verify, commit**

```bash
git commit -m "feat: add grain/film texture adjustment"
```

---

### Task 4: Sharpen (Unsharp Mask)

**Files:**
- Modify: `src/data/document.rs`
- Create: `src/engine/adjustments/sharpen.rs`
- Modify: `src/engine/adjustments/mod.rs`
- Modify: `src/ui/adjustments.rs`

- [ ] **Step 1: Add Sharpen data struct**

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sharpen {
    pub amount: f32,  // 0-150
    pub radius: f32,  // 0.1-3.0
    pub detail: f32,  // 0-100
}
```

Add to `AdjustmentStack`, update `is_empty()`, `len()`, add setter.

- [ ] **Step 2: Create SharpenNode**

Create `src/engine/adjustments/sharpen.rs`. Uses unsharp mask (USM): blur the image, subtract from original, add back with amount multiplier.

```rust
use crate::engine::pipeline::PipelineNode;

pub struct SharpenNode {
    amount: f32,
    radius: f32,
    detail: f32,
}

impl SharpenNode {
    pub fn new(amount: f32, radius: f32, detail: f32) -> Self {
        Self { amount, radius, detail }
    }
}

impl PipelineNode for SharpenNode {
    fn name(&self) -> &str { "sharpen" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.amount.to_bits().hash(&mut hasher);
        self.radius.to_bits().hash(&mut hasher);
        self.detail.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        let pixel_count = input.len() / 4;
        let w = (pixel_count as f32).sqrt() as usize;
        let h = pixel_count / w;
        let r = self.radius.max(0.5) as usize;
        let amount = self.amount / 100.0;
        let detail_amount = self.detail / 100.0;

        // Build Gaussian kernel
        let kernel_size = r * 2 + 1;
        let mut kernel = vec![0.0f32; kernel_size * kernel_size];
        let sigma = self.radius.max(0.5);
        let mut sum = 0.0;
        for ky in 0..kernel_size {
            for kx in 0..kernel_size {
                let dx = kx as f32 - r as f32;
                let dy = ky as f32 - r as f32;
                let val = (-((dx * dx + dy * dy) / (2.0 * sigma * sigma))).exp();
                kernel[ky * kernel_size + kx] = val;
                sum += val;
            }
        }
        for v in &mut kernel { *v /= sum; }

        // Apply USM: output = input + amount * (input - blurred)
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let px = i % w;
            let py = i / w;

            let mut blurred_r = 0.0f32;
            let mut blurred_g = 0.0f32;
            let mut blurred_b = 0.0f32;

            for ky in 0..kernel_size {
                for kx in 0..kernel_size {
                    let sx = (px + kx).saturating_sub(r).min(w - 1);
                    let sy = (py + ky).saturating_sub(r).min(h - 1);
                    let si = sy * w + sx;
                    let k = kernel[ky * kernel_size + kx];
                    let src = &input[si * 4..];
                    blurred_r += src[0] as f32 * k;
                    blurred_g += src[1] as f32 * k;
                    blurred_b += src[2] as f32 * k;
                }
            }

            let orig_r = chunk[0] as f32;
            let orig_g = chunk[1] as f32;
            let orig_b = chunk[2] as f32;

            // USM + detail masking
            let detail_factor = 1.0 + detail_amount * 2.0;
            let r = orig_r + (orig_r - blurred_r) * amount * detail_factor;
            let g = orig_g + (orig_g - blurred_g) * amount * detail_factor;
            let b = orig_b + (orig_b - blurred_b) * amount * detail_factor;

            let offset = i * 4;
            output[offset] = r.clamp(0.0, 255.0) as u8;
            output[offset + 1] = g.clamp(0.0, 255.0) as u8;
            output[offset + 2] = b.clamp(0.0, 255.0) as u8;
            output[offset + 3] = chunk[3];
        }
    }
}
```

- [ ] **Step 3: Register, add UI, verify, commit**

```bash
git commit -m "feat: add sharpen (unsharp mask) adjustment"
```

---

### Task 5: Denoise

**Files:**
- Modify: `src/data/document.rs`
- Create: `src/engine/adjustments/denoise.rs`
- Modify: `src/engine/adjustments/mod.rs`
- Modify: `src/ui/adjustments.rs`

- [ ] **Step 1: Add Denoise data struct**

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Denoise {
    pub luminance: f32,  // 0-100
    pub color: f32,      // 0-100
    pub detail: f32,     // 0-100
}
```

Add to `AdjustmentStack`, update `is_empty()`, `len()`, add setter.

- [ ] **Step 2: Create DenoiseNode**

Simple bilateral-style denoise: for each pixel, average neighbors weighted by both spatial distance and color similarity.

```rust
use crate::engine::pipeline::PipelineNode;

pub struct DenoiseNode {
    luminance: f32,
    color: f32,
    detail: f32,
}

impl DenoiseNode {
    pub fn new(luminance: f32, color: f32, detail: f32) -> Self {
        Self { luminance, color, detail }
    }
}

impl PipelineNode for DenoiseNode {
    fn name(&self) -> &str { "denoise" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.luminance.to_bits().hash(&mut hasher);
        self.color.to_bits().hash(&mut hasher);
        self.detail.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        let pixel_count = input.len() / 4;
        let w = (pixel_count as f32).sqrt() as usize;
        let h = pixel_count / w;
        let radius = 2; // Fixed 5x5 window
        let lum_strength = self.luminance / 50.0;
        let color_strength = self.color / 50.0;
        let detail_preserve = self.detail / 100.0;

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let px = i % w;
            let py = i / w;
            let center_r = chunk[0] as f32;
            let center_g = chunk[1] as f32;
            let center_b = chunk[2] as f32;
            let center_lum = 0.2126 * center_r + 0.7152 * center_g + 0.0722 * center_b;

            let mut sum_r = 0.0f32;
            let mut sum_g = 0.0f32;
            let mut sum_b = 0.0f32;
            let mut weight_sum = 0.0f32;

            for dy in 0..=radius * 2 {
                for dx in 0..=radius * 2 {
                    let sx = (px + dx).saturating_sub(radius).min(w - 1);
                    let sy = (py + dy).saturating_sub(radius).min(h - 1);
                    let si = sy * w + sx;
                    let src = &input[si * 4..];
                    let nr = src[0] as f32;
                    let ng = src[1] as f32;
                    let nb = src[2] as f32;

                    // Spatial weight (Gaussian-like)
                    let sdx = dx as f32 - radius as f32;
                    let sdy = dy as f32 - radius as f32;
                    let spatial = (-(sdx * sdx + sdy * sdy) / 4.0).exp();

                    // Luminance similarity
                    let nlum = 0.2126 * nr + 0.7152 * ng + 0.0722 * nb;
                    let lum_diff = (center_lum - nlum).abs();
                    let lum_w = (-lum_diff * lum_diff / (2.0 * 25.0 * lum_strength * lum_strength)).exp();

                    // Color similarity
                    let cr_diff = (center_r - nr).abs();
                    let cg_diff = (center_g - ng).abs();
                    let cb_diff = (center_b - nb).abs();
                    let color_diff = cr_diff + cg_diff + cb_diff;
                    let color_w = (-color_diff * color_diff / (2.0 * 50.0 * color_strength * color_strength)).exp();

                    let weight = spatial * lum_w * color_w;
                    sum_r += nr * weight;
                    sum_g += ng * weight;
                    sum_b += nb * weight;
                    weight_sum += weight;
                }
            }

            let r = if weight_sum > 0.0 {
                let filtered = sum_r / weight_sum;
                center_r * detail_preserve + filtered * (1.0 - detail_preserve)
            } else {
                center_r
            };
            let g = if weight_sum > 0.0 {
                let filtered = sum_g / weight_sum;
                center_g * detail_preserve + filtered * (1.0 - detail_preserve)
            } else {
                center_g
            };
            let b = if weight_sum > 0.0 {
                let filtered = sum_b / weight_sum;
                center_b * detail_preserve + filtered * (1.0 - detail_preserve)
            } else {
                center_b
            };

            let offset = i * 4;
            output[offset] = r.clamp(0.0, 255.0) as u8;
            output[offset + 1] = g.clamp(0.0, 255.0) as u8;
            output[offset + 2] = b.clamp(0.0, 255.0) as u8;
            output[offset + 3] = chunk[3];
        }
    }
}
```

- [ ] **Step 3: Register, add UI, verify, commit**

```bash
git commit -m "feat: add denoise adjustment"
```

---

### Task 6: 3D LUT Application

**Files:**
- Modify: `src/data/document.rs`
- Create: `src/engine/adjustments/lut.rs`
- Modify: `src/engine/adjustments/mod.rs`
- Modify: `src/ui/adjustments.rs`
- Modify: `src/app.rs` — add LUT file picker

- [ ] **Step 1: Add Lut data struct**

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LutAdjustment {
    pub path: Option<String>,  // Path to .cube file
    pub intensity: f32,        // 0-100
    #[serde(skip)]
    pub lut_data: Option<Lut3D>,
}

#[derive(Debug, Clone)]
pub struct Lut3D {
    pub size: usize,
    pub data: Vec<[f32; 3]>, // size^3 entries
}
```

Add `pub lut: Option<LutAdjustment>` to `AdjustmentStack`.

- [ ] **Step 2: Create .cube file parser**

Create `src/engine/adjustments/lut.rs`:

```rust
use crate::engine::pipeline::PipelineNode;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Lut3D {
    pub size: usize,
    pub data: Vec<[f32; 3]>,
}

impl Lut3D {
    pub fn load_cube(path: &Path) -> Result<Self, String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read LUT file: {}", e))?;

        let mut size = 0usize;
        let mut data = Vec::new();

        for line in content.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            if line.starts_with("LUT_3D_SIZE") {
                size = line.split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse().ok())
                    .ok_or("Invalid LUT_3D_SIZE")?;
                continue;
            }
            let parts: Vec<f32> = line.split_whitespace()
                .filter_map(|s| s.parse().ok())
                .collect();
            if parts.len() == 3 {
                data.push([parts[0], parts[1], parts[2]]);
            }
        }

        if size == 0 || data.len() != size * size * size {
            return Err(format!("LUT size mismatch: declared {} but got {} entries", size, data.len()));
        }

        Ok(Self { size, data })
    }

    pub fn lookup(&self, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let s = self.size as f32 - 1.0;
        let ri = (r * s).clamp(0.0, s) as usize;
        let gi = (g * s).clamp(0.0, s) as usize;
        let bi = (b * s).clamp(0.0, s) as usize;
        let idx = ri + gi * self.size + bi * self.size * self.size;
        let entry = self.data[idx.min(self.data.len() - 1)];
        (entry[0], entry[1], entry[2])
    }
}

pub struct LutNode {
    lut: Lut3D,
    intensity: f32,
}

impl LutNode {
    pub fn new(lut: Lut3D, intensity: f32) -> Self {
        Self { lut, intensity }
    }
}

impl PipelineNode for LutNode {
    fn name(&self) -> &str { "lut" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.intensity.to_bits().hash(&mut hasher);
        // Hash LUT size as a proxy (full data hash too expensive)
        self.lut.size.hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        let intensity = self.intensity / 100.0;

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;

            let (lr, lg, lb) = self.lut.lookup(r, g, b);

            let r = r * (1.0 - intensity) + lr * intensity;
            let g = g * (1.0 - intensity) + lg * intensity;
            let b = b * (1.0 - intensity) + lb * intensity;

            let offset = i * 4;
            output[offset] = (r.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 3] = chunk[3];
        }
    }
}
```

- [ ] **Step 3: Register in mod.rs, add UI with file picker**

The LUT UI section needs a "Load LUT" button (file picker for .cube files) and an intensity slider. In `app.rs`, add a file picker dialog for LUT files similar to the image open dialog.

- [ ] **Step 4: Verify and commit**

```bash
git commit -m "feat: add 3D LUT application with .cube file support"
```

---

## Group B: Preset System

### Task 7: Preset Data Model & Storage

**Files:**
- Create: `src/data/preset.rs`
- Modify: `src/data/mod.rs`

- [ ] **Step 1: Create preset module**

Create `src/data/preset.rs`:

```rust
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use crate::data::document::AdjustmentStack;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub description: String,
    pub adjustments: AdjustmentStack,
    pub thumbnail: Option<Vec<u8>>, // JPEG thumbnail
}

impl Preset {
    pub fn from_current(name: &str, stack: &AdjustmentStack) -> Self {
        Self {
            name: name.to_string(),
            description: String::new(),
            adjustments: stack.clone(),
            thumbnail: None,
        }
    }

    pub fn save_to_file(&self, path: &PathBuf) -> Result<(), String> {
        let bytes = rmp_serde::to_vec(self)
            .map_err(|e| format!("Failed to serialize preset: {}", e))?;
        std::fs::write(path, bytes)
            .map_err(|e| format!("Failed to write preset file: {}", e))
    }

    pub fn load_from_file(path: &PathBuf) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("Failed to read preset file: {}", e))?;
        rmp_serde::from_slice(&bytes)
            .map_err(|e| format!("Failed to parse preset file: {}", e))
    }

    pub fn presets_dir() -> PathBuf {
        let mut dir = dirs_or_default();
        dir.push("presets");
        dir
    }

    pub fn list_presets() -> Vec<Preset> {
        let dir = Self::presets_dir();
        if !dir.exists() {
            return Vec::new();
        }
        let mut presets = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map_or(false, |e| e == "preset") {
                    if let Ok(preset) = Self::load_from_file(&path) {
                        presets.push(preset);
                    }
                }
            }
        }
        presets
    }
}

fn dirs_or_default() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("photonflow")
}
```

Add `pub mod preset;` to `src/data/mod.rs`.

- [ ] **Step 2: Add `dirs` crate dependency**

In `Cargo.toml`, add: `dirs = "5"` (for cross-platform app data directory).

- [ ] **Step 3: Add built-in presets**

Create `presets/` directory with 3 built-in presets as JSON files:
- `presets/portrait.json` — slight warm WB, reduced highlights, increased shadows, subtle vignette
- `presets/landscape.json` — increased clarity, vibrance, slight cool WB
- `presets/film_portra.json` — warm tones, lifted blacks, slight grain

- [ ] **Step 4: Verify and commit**

```bash
git commit -m "feat: add preset data model and storage system"
```

---

### Task 8: Preset Browser UI

**Files:**
- Create: `src/ui/presets.rs`
- Modify: `src/ui/mod.rs`
- Modify: `src/app.rs` — add presets panel to dock

- [ ] **Step 1: Create presets panel**

Create `src/ui/presets.rs` with a grid/list view of available presets. Clicking a preset applies its adjustments to the current document. Include "Save Current" and "Delete" buttons.

- [ ] **Step 2: Add to dock layout**

In `app.rs`, add the presets panel as a new tab in the dock (split below the adjustments panel or as a separate tab).

- [ ] **Step 3: Verify and commit**

```bash
git commit -m "feat: add preset browser UI panel"
```

---

## Group C: RAW Development Pipeline

### Task 9: RAW File Loading

**Files:**
- Create: `src/engine/raw.rs`
- Modify: `src/engine/mod.rs`
- Modify: `src/app.rs` — support RAW file extensions in file picker
- Modify: `Cargo.toml` — add `rawloader` dependency

- [ ] **Step 1: Add rawloader dependency**

In `Cargo.toml`: `rawloader = "0.37"`

- [ ] **Step 2: Create RAW decoder module**

Create `src/engine/raw.rs`:

```rust
use rawloader::RawLoader;
use std::path::Path;

pub struct RawImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,      // RGBA 8-bit
    pub wb_coeffs: [f32; 4], // Camera white balance coefficients
    pub camera_model: String,
}

pub fn load_raw(path: &Path) -> Result<RawImage, String> {
    let loader = RawLoader::new();
    let raw = loader.decode_file(path)
        .map_err(|e| format!("RAW decode error: {}", e))?;

    let width = raw.width;
    let height = raw.height;

    // Get the raw Bayer data
    let bayer_data = raw.data.as_flat_u16()
        .map_err(|e| format!("RAW data format error: {}", e))?;

    // Simple demosaic: bilinear interpolation
    let mut rgba = vec![0u8; width * height * 4];
    let bayer_pattern = &raw.cfa;

    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let raw_val = bayer_data[idx] as f32;

            // Determine which channel this pixel is (R, G, or B)
            let (r, g, b) = demosaic_bilinear(bayer_data, width, height, x, y, bayer_pattern);

            let offset = idx * 4;
            rgba[offset] = (r.clamp(0.0, 255.0)) as u8;
            rgba[offset + 1] = (g.clamp(0.0, 255.0)) as u8;
            rgba[offset + 2] = (b.clamp(0.0, 255.0)) as u8;
            rgba[offset + 3] = 255;
        }
    }

    let wb = raw.wb_coeffs;

    Ok(RawImage {
        width,
        height,
        data: rgba,
        wb_coeffs: [wb[0], wb[1], wb[2], wb[3]],
        camera_model: raw.clean_model().unwrap_or_default(),
    })
}

fn demosaic_bilinear(data: &[u16], w: usize, h: usize, x: usize, y: usize, cfa: &rawloader::CFA) -> (f32, f32, f32) {
    // Simplified bilinear demosaic
    // For each pixel, average the available neighbors of each color channel
    let val = data[y * w + x] as f32;
    let c = cfa.color_at(y, x);

    match c {
        0 => (val, avg_neighbors(data, w, h, x, y, cfa, 1), avg_neighbors(data, w, h, x, y, cfa, 2)), // R pixel
        1 => (avg_neighbors(data, w, h, x, y, cfa, 0), val, avg_neighbors(data, w, h, x, y, cfa, 2)), // G pixel
        2 => (avg_neighbors(data, w, h, x, y, cfa, 0), avg_neighbors(data, w, h, x, y, cfa, 1), val), // B pixel
        _ => (val, val, val),
    }
}

fn avg_neighbors(data: &[u16], w: usize, h: usize, x: usize, y: usize, cfa: &rawloader::CFA, target_c: usize) -> f32 {
    let mut sum = 0.0f32;
    let mut count = 0;
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                if cfa.color_at(ny as usize, nx as usize) == target_c {
                    sum += data[ny as usize * w + nx as usize] as f32;
                    count += 1;
                }
            }
        }
    }
    if count > 0 { sum / count as f32 } else { 0.0 }
}
```

- [ ] **Step 3: Update app.rs for RAW file support**

In the file picker dialog, add RAW extensions to the filter: `.cr2`, `.nef`, `.arw`, `.dng`, `.orf`, `.raf`, `.rw2`.

- [ ] **Step 4: Verify and commit**

```bash
git commit -m "feat: add RAW file loading with bilinear demosaic"
```

---

## Group D: Color Management

### Task 10: ICC Profile Support

**Files:**
- Create: `src/engine/color.rs`
- Modify: `src/engine/mod.rs`
- Modify: `Cargo.toml` — add `lcms2` dependency

- [ ] **Step 1: Add lcms2 dependency**

In `Cargo.toml`: `lcms2 = "6"`

- [ ] **Step 2: Create color management module**

Create `src/engine/color.rs`:

```rust
use lcms2::{Profile, Transform, PixelFormat};
use std::path::Path;

pub struct ColorManager {
    srgb_profile: Profile,
    display_profile: Option<Profile>,
}

impl ColorManager {
    pub fn new() -> Self {
        Self {
            srgb_profile: Profile::new_srgb(),
            display_profile: None,
        }
    }

    pub fn load_display_profile(&mut self, path: &Path) -> Result<(), String> {
        let data = std::fs::read(path)
            .map_err(|e| format!("Failed to read ICC profile: {}", e))?;
        self.display_profile = Some(
            Profile::new_icc(&data)
                .map_err(|e| format!("Invalid ICC profile: {}", e))?
        );
        Ok(())
    }

    /// Convert RGBA pixels from sRGB to display profile
    pub fn soft_proof(&self, rgba: &mut [u8]) {
        if let Some(ref display) = self.display_profile {
            let transform = Transform::new(
                &self.srgb_profile,
                PixelFormat::RGBA_8,
                display,
                PixelFormat::RGBA_8,
                lcms2::Intent::Perceptual,
            ).expect("Failed to create color transform");

            // Process in chunks to avoid stack overflow
            for chunk in rgba.chunks_mut(4096) {
                let mut output = vec![0u8; chunk.len()];
                transform.transform_pixels(chunk, &mut output);
                chunk.copy_from_slice(&output);
            }
        }
    }
}
```

- [ ] **Step 3: Register, verify, commit**

```bash
git commit -m "feat: add ICC color management with soft proofing"
```

---

### Task 11: Tone Mapping

**Files:**
- Create: `src/engine/adjustments/tone_map.rs`
- Modify: `src/engine/adjustments/mod.rs`

- [ ] **Step 1: Create tone mapping node**

Add ACES and Reinhard tone mapping as a pipeline node. This is applied at the end of the pipeline for HDR content.

```rust
use crate::engine::pipeline::PipelineNode;

pub struct ToneMapNode {
    method: ToneMapMethod,
    exposure: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum ToneMapMethod {
    Aces,
    Reinhard,
    Linear,
}

impl ToneMapNode {
    pub fn new(method: ToneMapMethod, exposure: f32) -> Self {
        Self { method, exposure }
    }
}

impl PipelineNode for ToneMapNode {
    fn name(&self) -> &str { "tone_map" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (self.method as u8).hash(&mut hasher);
        self.exposure.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;

            let (r, g, b) = match self.method {
                ToneMapMethod::Aces => (aces(r), aces(g), aces(b)),
                ToneMapMethod::Reinhard => (reinhard(r), reinhard(g), reinhard(b)),
                ToneMapMethod::Linear => (r, g, b),
            };

            let offset = i * 4;
            output[offset] = (r.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 3] = chunk[3];
        }
    }
}

fn aces(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

fn reinhard(x: f32) -> f32 {
    x / (1.0 + x)
}
```

- [ ] **Step 2: Register, verify, commit**

```bash
git commit -m "feat: add tone mapping (ACES/Reinhard)"
```

---

## Summary: File Changes by Task

| Task | New Files | Modified Files |
|------|-----------|----------------|
| 1. Color Grading | `adjustments/color_grading.rs` | `document.rs`, `adjustments/mod.rs`, `ui/adjustments.rs` |
| 2. Vignette | `adjustments/vignette.rs` | `document.rs`, `adjustments/mod.rs`, `ui/adjustments.rs` |
| 3. Grain | `adjustments/grain.rs` | `document.rs`, `adjustments/mod.rs`, `ui/adjustments.rs` |
| 4. Sharpen | `adjustments/sharpen.rs` | `document.rs`, `adjustments/mod.rs`, `ui/adjustments.rs` |
| 5. Denoise | `adjustments/denoise.rs` | `document.rs`, `adjustments/mod.rs`, `ui/adjustments.rs` |
| 6. LUT | `adjustments/lut.rs` | `document.rs`, `adjustments/mod.rs`, `ui/adjustments.rs`, `app.rs` |
| 7. Preset Model | `data/preset.rs` | `data/mod.rs`, `Cargo.toml` |
| 8. Preset UI | `ui/presets.rs` | `ui/mod.rs`, `app.rs` |
| 9. RAW Loading | `engine/raw.rs` | `engine/mod.rs`, `app.rs`, `Cargo.toml` |
| 10. ICC Profiles | `engine/color.rs` | `engine/mod.rs`, `Cargo.toml` |
| 11. Tone Mapping | `adjustments/tone_map.rs` | `adjustments/mod.rs` |

**Total:** 11 new files, modifications to ~8 existing files.

## Acceptance Criteria

- [ ] All new adjustments appear in the UI with correct slider controls
- [ ] Adjustments are applied in the correct pipeline order
- [ ] LUT files (.cube) can be loaded and applied with adjustable intensity
- [ ] Presets can be saved, loaded, and applied
- [ ] RAW files (.cr2, .nef, .arw, .dng) can be opened
- [ ] ICC profiles can be loaded for soft proofing
- [ ] Tone mapping works on HDR content
- [ ] `cargo check` passes with no errors
- [ ] `cargo test` passes (existing + new tests)
- [ ] All Chinese text renders correctly
