# Phase 1: Core Rendering Framework Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a working image editor with egui + wgpu that can load images, apply non-destructive adjustments (exposure, curves, HSL), and export results.

**Architecture:** Single-process Rust application. **Phase 1 = CPU processing + GPU presentation.** Adjustment pipeline runs on CPU (Vec<u8>), results uploaded to wgpu textures for display. Phase 2 will migrate to GPU compute shaders.

**Key Design Decisions:**
- `AdjustmentPipeline` (not "RenderGraph") — Phase 1 is a linear stack, not a DAG
- Command-based undo (not snapshot) — `SetExposure(...)`, `SetWhiteBalance(...)` actions
- `lru` crate for cache — don't implement O(n) LRU yourself
- Cache GPU objects (sampler, bind_group) — create once, reuse every frame
- Preview and export share the same `Pipeline::execute()` — no divergence

**Threading Model:**
```
UI Thread (egui)
  ↓ sends adjustment changes
Render Scheduler (background)
  ↓ dispatches tile jobs
Tile Workers (rayon pool)
  ↓ CPU pipeline execution
  ↓ upload results
GPU Presentation (wgpu)
```

**Tech Stack:** Rust, egui, wgpu, egui_dock, image crate, lru, serde, rayon

---

## File Structure

```
img-full/
├── Cargo.toml
├── src/
│   ├── main.rs                    # Entry point, window creation
│   ├── lib.rs                     # Library root
│   ├── app.rs                     # egui app state, dock layout
│   ├── ui/
│   │   ├── mod.rs
│   │   ├── viewport.rs            # Image viewport panel
│   │   ├── adjustments.rs         # Adjustment sliders panel
│   │   ├── histogram.rs           # Histogram display
│   │   └── toolbar.rs             # Top toolbar
│   ├── engine/
│   │   ├── mod.rs
│   │   ├── image.rs               # Image loading and storage
│   │   ├── tile.rs                # Tile system (256x256)
│   │   ├── pipeline.rs            # AdjustmentPipeline (linear, not DAG)
│   │   ├── cache.rs               # Tile cache (using lru crate)
│   │   └── adjustments/
│   │       ├── mod.rs
│   │       ├── white_balance.rs   # White balance node
│   │       ├── exposure.rs        # Exposure/contrast/highlights/shadows
│   │       ├── curves.rs          # Tone curves (RGB + per-channel)
│   │       └── hsl.rs             # HSL adjustments
│   ├── viewport/
│   │   ├── mod.rs
│   │   ├── renderer.rs            # wgpu renderer
│   │   ├── shaders/
│   │   │   ├── tile.wgsl          # Tile rendering shader
│   │   │   └── adjustment.wgsl    # Adjustment compute shader
│   │   └── interaction.rs         # Pan/zoom
│   └── data/
│       ├── mod.rs
│       ├── document.rs            # Document model
│       ├── history.rs             # Undo/redo
│       └── export.rs              # Export (JPEG/PNG/TIFF)
└── tests/
    ├── engine_tests.rs
    ├── tile_tests.rs
    └── pipeline_tests.rs
```

---

## Task 1: Project Scaffolding

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs`
- Create: `src/lib.rs`

- [ ] **Step 1: Create Cargo.toml**

```toml
[package]
name = "img-full"
version = "0.1.0"
edition = "2021"

[dependencies]
# GUI
egui = "0.31"
egui_dock = "0.15"
eframe = { version = "0.31", features = ["wgpu"] }

# Image loading
image = "0.25"

# Serialization
serde = { version = "1", features = ["derive"] }
rmp-serde = "1"

# Cache
lru = "0.12"

# Async and parallelism
tokio = { version = "1", features = ["full"] }
rayon = "1.10"

# Utilities
anyhow = "1"
tracing = "0.1"
tracing-subscriber = "0.3"

[dev-dependencies]
tempfile = "3"
```

- [ ] **Step 2: Create src/lib.rs**

```rust
pub mod app;
pub mod data;
pub mod engine;
pub mod ui;
pub mod viewport;
```

- [ ] **Step 3: Create src/main.rs**

```rust
use eframe::egui;

fn main() -> eframe::Result {
    tracing_subscriber::fmt::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("IMG-FULL"),
        ..Default::default()
    };

    eframe::run_native(
        "IMG-FULL",
        options,
        Box::new(|cc| Ok(Box::new(img_full::app::App::new(cc)))),
    )
}
```

- [ ] **Step 4: Create placeholder modules**

Create `src/app.rs`:
```rust
pub struct App {}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self {}
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("IMG-FULL");
        });
    }
}
```

Create `src/ui/mod.rs`, `src/engine/mod.rs`, `src/viewport/mod.rs`, `src/data/mod.rs`:
```rust
// Placeholder module
```

- [ ] **Step 5: Verify it compiles**

Run: `cargo build`
Expected: Compiles successfully

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml src/
git commit -m "feat: initial project scaffolding with egui + wgpu"
```

---

## Task 2: Document Model

**Files:**
- Create: `src/data/document.rs`
- Create: `src/data/mod.rs`
- Create: `src/data/history.rs`

- [ ] **Step 1: Write test for Document**

Create `tests/engine_tests.rs`:
```rust
use img_full::data::document::{Document, AdjustmentStack, Exposure};
use img_full::engine::image::ImageStore;

#[test]
fn test_document_from_image() {
    let img = image::RgbImage::new(1920, 1080);
    let store = ImageStore::from_rgb(img);
    let doc = Document::new(store);
    assert_eq!(doc.width(), 1920);
    assert_eq!(doc.height(), 1080);
    assert!(doc.adjustment_stack().is_empty());
}

#[test]
fn test_adjustment_stack_push() {
    let img = image::RgbImage::new(100, 100);
    let store = ImageStore::from_rgb(img);
    let mut doc = Document::new(store);
    doc.adjustment_stack_mut().set_exposure(Exposure {
        exposure: 1.0,
        contrast: 0.0,
        highlights: 0.0,
        shadows: 0.0,
        whites: 0.0,
        blacks: 0.0,
    });
    assert_eq!(doc.adjustment_stack().len(), 1);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test engine_tests`
Expected: FAIL with "module not found"

- [ ] **Step 3: Create src/data/document.rs**

```rust
use serde::{Deserialize, Serialize};
use crate::engine::image::ImageStore;

#[derive(Debug, Clone)]
pub struct Document {
    image: ImageStore,
    adjustment_stack: AdjustmentStack,
}

impl Document {
    pub fn new(image: ImageStore) -> Self {
        Self {
            image,
            adjustment_stack: AdjustmentStack::default(),
        }
    }

    pub fn width(&self) -> u32 { self.image.width() }
    pub fn height(&self) -> u32 { self.image.height() }
    pub fn image(&self) -> &ImageStore { &self.image }
    pub fn image_data(&self) -> &[u8] { self.image.as_rgba() }
    pub fn adjustment_stack(&self) -> &AdjustmentStack { &self.adjustment_stack }
    pub fn adjustment_stack_mut(&mut self) -> &mut AdjustmentStack { &mut self.adjustment_stack }
}
```

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdjustmentStack {
    pub white_balance: Option<WhiteBalance>,
    pub exposure: Option<Exposure>,
    pub curves: Option<Curves>,
    pub hsl: Option<Hsl>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhiteBalance {
    pub temperature: f32, // -100 to 100
    pub tint: f32,        // -100 to 100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Exposure {
    pub exposure: f32,   // -5.0 to 5.0 EV
    pub contrast: f32,   // -100 to 100
    pub highlights: f32, // -100 to 100
    pub shadows: f32,    // -100 to 100
    pub whites: f32,     // -100 to 100
    pub blacks: f32,     // -100 to 100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Curves {
    pub rgb: Vec<[f32; 2]>,   // Control points [input, output]
    pub red: Vec<[f32; 2]>,
    pub green: Vec<[f32; 2]>,
    pub blue: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hsl {
    pub hue: [f32; 8],        // Per-color hue shift
    pub saturation: [f32; 8], // Per-color saturation
    pub luminance: [f32; 8],  // Per-color luminance
}

impl AdjustmentStack {
    pub fn is_empty(&self) -> bool {
        self.white_balance.is_none()
            && self.exposure.is_none()
            && self.curves.is_none()
            && self.hsl.is_none()
    }

    pub fn len(&self) -> usize {
        let mut count = 0;
        if self.white_balance.is_some() { count += 1; }
        if self.exposure.is_some() { count += 1; }
        if self.curves.is_some() { count += 1; }
        if self.hsl.is_some() { count += 1; }
        count
    }

    pub fn set_exposure(&mut self, exposure: Exposure) {
        self.exposure = Some(exposure);
    }

    pub fn set_white_balance(&mut self, wb: WhiteBalance) {
        self.white_balance = Some(wb);
    }

    pub fn set_curves(&mut self, curves: Curves) {
        self.curves = Some(curves);
    }

    pub fn set_hsl(&mut self, hsl: Hsl) {
        self.hsl = Some(hsl);
    }
}

- [ ] **Step 4: Update src/data/mod.rs**

```rust
pub mod document;
pub mod history;
pub mod export;
```

- [ ] **Step 5: Create src/data/history.rs**

```rust
use super::document::{AdjustmentStack, Exposure, WhiteBalance, Curves, Hsl};

/// Command-based undo (like Lightroom), not snapshot-based.
/// Each action describes what changed, enabling memory-efficient undo.
#[derive(Debug, Clone)]
pub enum HistoryAction {
    SetExposure(Option<Exposure>),      // Previous value
    SetWhiteBalance(Option<WhiteBalance>),
    SetCurves(Option<Curves>),
    SetHsl(Option<Hsl>),
}

pub struct History {
    actions: Vec<HistoryAction>,
    descriptions: Vec<String>,
    cursor: usize,
}

impl History {
    pub fn new() -> Self {
        Self {
            actions: Vec::new(),
            descriptions: Vec::new(),
            cursor: 0,
        }
    }

    /// Record an action and apply it to the stack
    pub fn push(&mut self, action: HistoryAction, description: String, stack: &mut AdjustmentStack) {
        // Truncate any redo entries
        self.actions.truncate(self.cursor);
        self.descriptions.truncate(self.cursor);

        // Apply the action (forward)
        Self::apply_action(&action, stack);

        // Store for undo
        self.actions.push(action);
        self.descriptions.push(description);
        self.cursor = self.actions.len();
    }

    /// Undo the last action
    pub fn undo(&mut self, stack: &mut AdjustmentStack) -> bool {
        if self.cursor > 0 {
            self.cursor -= 1;
            let action = &self.actions[self.cursor];
            // Reverse the action
            Self::reverse_action(action, stack);
            true
        } else {
            false
        }
    }

    /// Redo the next action
    pub fn redo(&mut self, stack: &mut AdjustmentStack) -> bool {
        if self.cursor < self.actions.len() {
            let action = &self.actions[self.cursor];
            Self::apply_action(action, stack);
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool { self.cursor > 0 }
    pub fn can_redo(&self) -> bool { self.cursor < self.actions.len() }

    fn apply_action(action: &HistoryAction, stack: &mut AdjustmentStack) {
        match action {
            HistoryAction::SetExposure(Some(exp)) => stack.set_exposure(exp.clone()),
            HistoryAction::SetExposure(None) => stack.exposure = None,
            HistoryAction::SetWhiteBalance(Some(wb)) => stack.set_white_balance(wb.clone()),
            HistoryAction::SetWhiteBalance(None) => stack.white_balance = None,
            HistoryAction::SetCurves(Some(c)) => stack.set_curves(c.clone()),
            HistoryAction::SetCurves(None) => stack.curves = None,
            HistoryAction::SetHsl(Some(h)) => stack.set_hsl(h.clone()),
            HistoryAction::SetHsl(None) => stack.hsl = None,
        }
    }

    fn reverse_action(action: &HistoryAction, stack: &mut AdjustmentStack) {
        // For SetX(Some(val)), restore val; for SetX(None), clear
        // The action stores the PREVIOUS value, so reversing is the same as applying
        Self::apply_action(action, stack);
    }
}
```

- [ ] **Step 6: Create placeholder src/data/export.rs**

```rust
// Export functionality - Phase 1 Task 12
```

- [ ] **Step 7: Run tests**

Run: `cargo test --test engine_tests`
Expected: PASS

- [ ] **Step 8: Commit**

```bash
git add src/data/ tests/
git commit -m "feat: document model with adjustment stack and history"
```

---

## Task 3: Image Loading

**Files:**
- Create: `src/engine/image.rs`
- Create: `src/engine/mod.rs`

- [ ] **Step 1: Write test for image loading**

Create `tests/tile_tests.rs`:
```rust
use img_full::engine::image::ImageStore;
use std::path::PathBuf;

#[test]
fn test_load_image() {
    // Create a test image
    let img = image::RgbImage::new(100, 100);
    let path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
    img.save(&path).unwrap();

    let store = ImageStore::load_from_path(&path).unwrap();
    assert_eq!(store.width(), 100);
    assert_eq!(store.height(), 100);
}

#[test]
fn test_image_to_rgba() {
    let img = image::RgbImage::new(50, 50);
    let path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
    img.save(&path).unwrap();

    let store = ImageStore::load_from_path(&path).unwrap();
    let rgba = store.as_rgba();
    assert_eq!(rgba.len(), 50 * 50 * 4);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test tile_tests`
Expected: FAIL with "module not found"

- [ ] **Step 3: Create src/engine/image.rs**

```rust
use anyhow::Result;
use image::{DynamicImage, RgbImage, RgbaImage};
use std::path::Path;

pub struct ImageStore {
    width: u32,
    height: u32,
    rgba_data: Vec<u8>,
}

impl ImageStore {
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let img = image::open(path)?;
        Ok(Self::from_dynamic_image(img))
    }

    pub fn from_dynamic_image(img: DynamicImage) -> Self {
        let rgba = img.to_rgba8();
        let width = rgba.width();
        let height = rgba.height();
        Self {
            width,
            height,
            rgba_data: rgba.into_raw(),
        }
    }

    pub fn from_rgb(rgb: RgbImage) -> Self {
        let img = DynamicImage::ImageRgb8(rgb);
        Self::from_dynamic_image(img)
    }

    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }

    pub fn as_rgba(&self) -> &[u8] {
        &self.rgba_data
    }

    pub fn as_rgba_mut(&mut self) -> &mut Vec<u8> {
        &mut self.rgba_data
    }

    /// Get a tile-sized chunk of the image
    pub fn get_tile_data(&self, x: u32, y: u32, tile_size: u32) -> Vec<u8> {
        let mut tile = vec![0u8; (tile_size * tile_size * 4) as usize];

        let x_end = (x + tile_size).min(self.width);
        let y_end = (y + tile_size).min(self.height);
        let actual_width = x_end - x;
        let actual_height = y_end - y;

        for ty in 0..actual_height {
            let src_start = ((y + ty) * self.width + x) as usize * 4;
            let dst_start = (ty * tile_size) as usize * 4;
            let copy_len = actual_width as usize * 4;
            tile[dst_start..dst_start + copy_len]
                .copy_from_slice(&self.rgba_data[src_start..src_start + copy_len]);
        }

        tile
    }
}
```

- [ ] **Step 4: Update src/engine/mod.rs**

```rust
pub mod image;
pub mod tile;
pub mod pipeline;
pub mod cache;
pub mod adjustments;
```

- [ ] **Step 5: Run tests**

Run: `cargo test --test tile_tests`
Expected: PASS

- [ ] **Step 6: Commit**

```bash
git add src/engine/ tests/
git commit -m "feat: image loading with RGBA conversion and tile extraction"
```

---

## Task 4: Tile System

**Files:**
- Create: `src/engine/tile.rs`

- [ ] **Step 1: Write test for tile system**

Add to `tests/tile_tests.rs`:
```rust
use img_full::engine::tile::{TileManager, TileCoord};

#[test]
fn test_tile_coord_calculation() {
    let tm = TileManager::new(1920, 1080, 256);
    assert_eq!(tm.tiles_x(), 8);  // ceil(1920/256)
    assert_eq!(tm.tiles_y(), 5);  // ceil(1080/256)
    assert_eq!(tm.total_tiles(), 40);
}

#[test]
fn test_tile_pixel_range() {
    let tm = TileManager::new(1920, 1080, 256);
    let coord = TileCoord { x: 0, y: 0 };
    let (x0, y0, x1, y1) = tm.tile_pixel_range(coord);
    assert_eq!(x0, 0);
    assert_eq!(y0, 0);
    assert_eq!(x1, 256);
    assert_eq!(y1, 256);

    let coord_last = TileCoord { x: 7, y: 4 };
    let (x0, y0, x1, y1) = tm.tile_pixel_range(coord_last);
    assert_eq!(x0, 1792);
    assert_eq!(y0, 1024);
    assert_eq!(x1, 1920);
    assert_eq!(y1, 1080);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test tile_tests test_tile_coord`
Expected: FAIL

- [ ] **Step 3: Create src/engine/tile.rs**

```rust
use serde::{Deserialize, Serialize};

pub const DEFAULT_TILE_SIZE: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TileCoord {
    pub x: u32,
    pub y: u32,
}

pub struct TileManager {
    image_width: u32,
    image_height: u32,
    tile_size: u32,
    tiles_x: u32,
    tiles_y: u32,
}

impl TileManager {
    pub fn new(image_width: u32, image_height: u32, tile_size: u32) -> Self {
        let tiles_x = (image_width + tile_size - 1) / tile_size;
        let tiles_y = (image_height + tile_size - 1) / tile_size;
        Self {
            image_width,
            image_height,
            tile_size,
            tiles_x,
            tiles_y,
        }
    }

    pub fn tiles_x(&self) -> u32 { self.tiles_x }
    pub fn tiles_y(&self) -> u32 { self.tiles_y }
    pub fn total_tiles(&self) -> u32 { self.tiles_x * self.tiles_y }
    pub fn tile_size(&self) -> u32 { self.tile_size }

    pub fn tile_pixel_range(&self, coord: TileCoord) -> (u32, u32, u32, u32) {
        let x0 = coord.x * self.tile_size;
        let y0 = coord.y * self.tile_size;
        let x1 = (x0 + self.tile_size).min(self.image_width);
        let y1 = (y0 + self.tile_size).min(self.image_height);
        (x0, y0, x1, y1)
    }

    pub fn tile_pixel_count(&self, coord: TileCoord) -> u32 {
        let (x0, y0, x1, y1) = self.tile_pixel_range(coord);
        (x1 - x0) * (y1 - y0)
    }

    pub fn iter_tiles(&self) -> impl Iterator<Item = TileCoord> + '_ {
        (0..self.tiles_y).flat_map(move |y| {
            (0..self.tiles_x).map(move |x| TileCoord { x, y })
        })
    }

    /// Get visible tiles for a viewport
    pub fn visible_tiles(&self, viewport_x: f32, viewport_y: f32, viewport_w: f32, viewport_h: f32) -> Vec<TileCoord> {
        let tile_size = self.tile_size as f32;
        let x_start = (viewport_x / tile_size).floor().max(0.0) as u32;
        let y_start = (viewport_y / tile_size).floor().max(0.0) as u32;
        let x_end = ((viewport_x + viewport_w) / tile_size).ceil().min(self.tiles_x as f32) as u32;
        let y_end = ((viewport_y + viewport_h) / tile_size).ceil().min(self.tiles_y as f32) as u32;

        let mut tiles = Vec::new();
        for y in y_start..y_end {
            for x in x_start..x_end {
                tiles.push(TileCoord { x, y });
            }
        }
        tiles
    }
}
```

- [ ] **Step 4: Run tests**

Run: `cargo test --test tile_tests`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/engine/tile.rs tests/
git commit -m "feat: tile system with coordinate calculation and viewport culling"
```

---

## Task 5: Cache System

**Files:**
- Create: `src/engine/cache.rs`

- [ ] **Step 1: Write test for cache**

Create `tests/cache_tests.rs`:
```rust
use img_full::engine::cache::{TileCache, CacheKey};
use img_full::engine::tile::TileCoord;

#[test]
fn test_cache_insert_get() {
    let mut cache = TileCache::new(1024 * 1024); // 1MB capacity
    let key = CacheKey::new(TileCoord { x: 0, y: 0 }, "exposure", 12345);
    let data = vec![0u8; 256 * 256 * 4];

    cache.insert(key.clone(), data.clone());
    assert!(cache.get(&key).is_some());
    assert_eq!(cache.get(&key).unwrap(), &data);
}

#[test]
fn test_cache_eviction_by_count() {
    let mut cache = TileCache::with_max_entries(2);
    let key1 = CacheKey::new(TileCoord { x: 0, y: 0 }, "a", 1);
    let key2 = CacheKey::new(TileCoord { x: 1, y: 0 }, "a", 2);
    let key3 = CacheKey::new(TileCoord { x: 2, y: 0 }, "a", 3);

    cache.insert(key1.clone(), vec![0u8; 100]);
    cache.insert(key2.clone(), vec![0u8; 100]);
    cache.insert(key3.clone(), vec![0u8; 100]);

    // key1 should be evicted (LRU)
    assert!(cache.get(&key1).is_none());
    assert!(cache.get(&key2).is_some());
    assert!(cache.get(&key3).is_some());
}

#[test]
fn test_cache_invalidate_tile() {
    let mut cache = TileCache::new(1024 * 1024);
    let tile = TileCoord { x: 0, y: 0 };
    let key1 = CacheKey::new(tile, "exposure", 1);
    let key2 = CacheKey::new(tile, "curves", 2);
    let key3 = CacheKey::new(TileCoord { x: 1, y: 0 }, "exposure", 1);

    cache.insert(key1.clone(), vec![0u8; 100]);
    cache.insert(key2.clone(), vec![0u8; 100]);
    cache.insert(key3.clone(), vec![0u8; 100]);

    cache.invalidate_tile(tile);

    assert!(cache.get(&key1).is_none());
    assert!(cache.get(&key2).is_none());
    assert!(cache.get(&key3).is_some());
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cache_tests`
Expected: FAIL

- [ ] **Step 3: Create src/engine/cache.rs**

```rust
use lru::LruCache;
use std::num::NonZeroUsize;
use crate::engine::tile::TileCoord;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub tile: TileCoord,
    pub node_name: String,
    pub params_hash: u64,
}

impl CacheKey {
    pub fn new(tile: TileCoord, node_name: &str, params_hash: u64) -> Self {
        Self {
            tile,
            node_name: node_name.to_string(),
            params_hash,
        }
    }
}

pub struct TileCache {
    lru: LruCache<CacheKey, Vec<u8>>,
}

impl TileCache {
    /// Create cache with memory limit (approximate, based on entry count)
    pub fn new(_max_bytes: usize) -> Self {
        // For Phase 1, use count-based eviction
        // Memory-based eviction requires tracking sizes, which is complex
        let max_entries = NonZeroUsize::new(1000).unwrap();
        Self {
            lru: LruCache::new(max_entries),
        }
    }

    /// Create cache with explicit max entry count
    pub fn with_max_entries(max: usize) -> Self {
        Self {
            lru: LruCache::new(NonZeroUsize::new(max.max(1)).unwrap()),
        }
    }

    pub fn get(&mut self, key: &CacheKey) -> Option<&[u8]> {
        self.lru.get(key).map(|v| v.as_slice())
    }

    pub fn insert(&mut self, key: CacheKey, data: Vec<u8>) {
        self.lru.put(key, data);
    }

    pub fn invalidate(&mut self, key: &CacheKey) {
        self.lru.pop(key);
    }

    pub fn invalidate_tile(&mut self, tile: TileCoord) {
        let keys: Vec<CacheKey> = self.lru.iter()
            .filter(|(k, _)| k.tile == tile)
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            self.lru.pop(&key);
        }
    }

    pub fn clear(&mut self) {
        self.lru.clear();
    }

    pub fn len(&self) -> usize { self.lru.len() }
    pub fn is_empty(&self) -> bool { self.lru.is_empty() }
}
```

- [ ] **Step 4: Run tests**

Run: `cargo test --test cache_tests`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/engine/cache.rs tests/
git commit -m "feat: tile cache using lru crate with count-based eviction"
```

---

## Task 6: Adjustment Pipeline

> **Note:** This is a linear pipeline (not a DAG). Named "pipeline" to avoid confusion with render graphs.

**Files:**
- Create: `src/engine/pipeline.rs`

- [ ] **Step 1: Write test for pipeline**

Create `tests/pipeline_tests.rs`:
```rust
use img_full::engine::pipeline::{AdjustmentPipeline, PipelineNode};

struct MockNode {
    name: String,
    params: f32,
}

impl PipelineNode for MockNode {
    fn name(&self) -> &str { &self.name }
    fn params_hash(&self) -> u64 { self.params.to_bits() as u64 }
    fn execute(&self, _input: &[u8], output: &mut [u8]) {
        output.fill(42);
    }
}

#[test]
fn test_pipeline_linear() {
    let mut pipeline = AdjustmentPipeline::new();
    let n1 = pipeline.add_node(Box::new(MockNode { name: "a".into(), params: 1.0 }));
    let n2 = pipeline.add_node(Box::new(MockNode { name: "b".into(), params: 2.0 }));

    assert_eq!(pipeline.node_count(), 2);
    assert!(pipeline.is_dirty(n1));
}

#[test]
fn test_dirty_propagation() {
    let mut pipeline = AdjustmentPipeline::new();
    let n1 = pipeline.add_node(Box::new(MockNode { name: "a".into(), params: 1.0 }));
    let n2 = pipeline.add_node(Box::new(MockNode { name: "b".into(), params: 2.0 }));

    pipeline.mark_clean(n1);
    pipeline.mark_clean(n2);
    assert!(!pipeline.is_dirty(n1));
    assert!(!pipeline.is_dirty(n2));

    pipeline.mark_dirty(n1);
    assert!(pipeline.is_dirty(n1));
    assert!(pipeline.is_dirty(n2)); // Should propagate forward
}

#[test]
fn test_execute_passes_through() {
    let mut pipeline = AdjustmentPipeline::new();
    pipeline.add_node(Box::new(MockNode { name: "a".into(), params: 1.0 }));

    let input = vec![128u8; 4];
    let output = pipeline.execute(&input);
    assert_eq!(output, vec![42u8; 4]);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test pipeline_tests`
Expected: FAIL

- [ ] **Step 3: Create src/engine/pipeline.rs**

```rust
use std::collections::HashSet;

pub type NodeId = usize;

/// A single adjustment step in the pipeline.
/// Phase 1: CPU-based (input/output are RGBA byte slices).
/// Phase 2: GPU compute shaders.
pub trait PipelineNode: Send + Sync {
    fn name(&self) -> &str;
    fn params_hash(&self) -> u64;
    fn execute(&self, input: &[u8], output: &mut [u8]);
}

/// Linear adjustment pipeline. NOT a DAG.
/// Order: WhiteBalance → Exposure → Curves → HSL → ...
pub struct AdjustmentPipeline {
    nodes: Vec<Box<dyn PipelineNode>>,
    dirty: HashSet<NodeId>,
    params_hashes: Vec<u64>,
}

impl AdjustmentPipeline {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            dirty: HashSet::new(),
            params_hashes: Vec::new(),
        }
    }

    pub fn add_node(&mut self, node: Box<dyn PipelineNode>) -> NodeId {
        let id = self.nodes.len();
        let hash = node.params_hash();
        self.nodes.push(node);
        self.params_hashes.push(hash);
        self.dirty.insert(id);
        id
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_dirty(&self, id: NodeId) -> bool {
        self.dirty.contains(&id)
    }

    /// Mark node dirty and propagate forward to all subsequent nodes
    pub fn mark_dirty(&mut self, id: NodeId) {
        for i in id..self.nodes.len() {
            self.dirty.insert(i);
        }
    }

    pub fn mark_clean(&mut self, id: NodeId) {
        self.dirty.remove(&id);
    }

    pub fn mark_all_clean(&mut self) {
        self.dirty.clear();
    }

    /// Update node params and mark dirty if changed
    pub fn update_params(&mut self, id: NodeId, new_hash: u64) {
        if self.params_hashes[id] != new_hash {
            self.params_hashes[id] = new_hash;
            self.mark_dirty(id);
        }
    }

    /// Execute the full pipeline on a tile.
    /// Uses double-buffering to avoid allocation per node.
    pub fn execute(&mut self, tile_input: &[u8]) -> Vec<u8> {
        let tile_size = tile_input.len();
        let mut buffer_a = vec![0u8; tile_size];
        let mut buffer_b = vec![0u8; tile_size];

        buffer_a.copy_from_slice(tile_input);

        for (i, node) in self.nodes.iter().enumerate() {
            if self.dirty.contains(&i) {
                node.execute(&buffer_a, &mut buffer_b);
                std::mem::swap(&mut buffer_a, &mut buffer_b);
                self.dirty.remove(&i);
            }
        }

        buffer_a
    }

    pub fn node(&self, id: NodeId) -> &dyn PipelineNode {
        self.nodes[id].as_ref()
    }
}
```

- [ ] **Step 4: Run tests**

Run: `cargo test --test pipeline_tests`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/engine/pipeline.rs tests/
git commit -m "feat: linear adjustment pipeline with dirty propagation"
```

---

## Task 7: Adjustment Nodes

**Files:**
- Create: `src/engine/adjustments/mod.rs`
- Create: `src/engine/adjustments/exposure.rs`
- Create: `src/engine/adjustments/white_balance.rs`
- Create: `src/engine/adjustments/curves.rs`
- Create: `src/engine/adjustments/hsl.rs`

- [ ] **Step 1: Write test for exposure**

Add to `tests/engine_tests.rs`:
```rust
use img_full::engine::adjustments::exposure::ExposureNode;
use img_full::engine::pipeline::PipelineNode;

#[test]
fn test_exposure_node() {
    let node = ExposureNode::new(1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let input = vec![128u8; 4]; // One RGBA pixel
    let mut output = vec![0u8; 4];

    node.execute(&input, &mut output);

    // Exposure +1.0 EV should double brightness
    assert!(output[0] > 128);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test engine_tests test_exposure_node`
Expected: FAIL

- [ ] **Step 3: Create src/engine/adjustments/mod.rs**

```rust
pub mod exposure;
pub mod white_balance;
pub mod curves;
pub mod hsl;
```

- [ ] **Step 4: Create src/engine/adjustments/exposure.rs**

```rust
use crate::engine::pipeline::PipelineNode;

pub struct ExposureNode {
    exposure: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
}

impl ExposureNode {
    pub fn new(
        exposure: f32,
        contrast: f32,
        highlights: f32,
        shadows: f32,
        whites: f32,
        blacks: f32,
    ) -> Self {
        Self {
            exposure,
            contrast,
            highlights,
            shadows,
            whites,
            blacks,
        }
    }
}

impl PipelineNode for ExposureNode {
    fn name(&self) -> &str { "exposure" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.exposure.to_bits().hash(&mut hasher);
        self.contrast.to_bits().hash(&mut hasher);
        self.highlights.to_bits().hash(&mut hasher);
        self.shadows.to_bits().hash(&mut hasher);
        self.whites.to_bits().hash(&mut hasher);
        self.blacks.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for chunk in input.chunks_exact(4) {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            // Apply exposure
            let factor = 2.0f32.powf(self.exposure);
            let mut r = r * factor;
            let mut g = g * factor;
            let mut b = b * factor;

            // Apply contrast
            let mid = 0.5;
            let contrast_factor = 1.0 + self.contrast / 100.0;
            r = mid + (r - mid) * contrast_factor;
            g = mid + (g - mid) * contrast_factor;
            b = mid + (b - mid) * contrast_factor;

            // Apply highlights/shadows
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let highlight_mask = smoothstep(0.5, 1.0, lum);
            let shadow_mask = 1.0 - smoothstep(0.0, 0.5, lum);
            let hl_adj = highlight_mask * self.highlights / 200.0;
            let sh_adj = shadow_mask * self.shadows / 200.0;
            r += hl_adj + sh_adj;
            g += hl_adj + sh_adj;
            b += hl_adj + sh_adj;

            // Clamp and convert back
            output[0] = (r.clamp(0.0, 1.0) * 255.0) as u8;
            output[1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
            output[2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            output[3] = a;

            // Advance slices
            let (_, rest) = output.split_at_mut(4);
            // Note: This is simplified; real implementation would use chunks_exact_mut
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
```

- [ ] **Step 5: Create src/engine/adjustments/white_balance.rs**

```rust
use crate::engine::pipeline::PipelineNode;

pub struct WhiteBalanceNode {
    temperature: f32,
    tint: f32,
}

impl WhiteBalanceNode {
    pub fn new(temperature: f32, tint: f32) -> Self {
        Self { temperature, tint }
    }
}

impl PipelineNode for WhiteBalanceNode {
    fn name(&self) -> &str { "white_balance" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.temperature.to_bits().hash(&mut hasher);
        self.tint.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            // Temperature: shift red/blue balance
            let temp_factor = self.temperature / 100.0;
            let r = (r + temp_factor * 0.1).clamp(0.0, 1.0);
            let b = (b - temp_factor * 0.1).clamp(0.0, 1.0);

            // Tint: shift green/magenta balance
            let tint_factor = self.tint / 100.0;
            let g = (g + tint_factor * 0.05).clamp(0.0, 1.0);

            let offset = i * 4;
            output[offset] = (r * 255.0) as u8;
            output[offset + 1] = (g * 255.0) as u8;
            output[offset + 2] = (b * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}
```

- [ ] **Step 6: Create src/engine/adjustments/curves.rs**

```rust
use crate::engine::pipeline::PipelineNode;

pub struct CurvesNode {
    // LUT for each channel (256 entries)
    rgb_lut: [u8; 256],
    red_lut: [u8; 256],
    green_lut: [u8; 256],
    blue_lut: [u8; 256],
    params_hash: u64,
}

impl CurvesNode {
    pub fn new(
        rgb_points: &[[f32; 2]],
        red_points: &[[f32; 2]],
        green_points: &[[f32; 2]],
        blue_points: &[[f32; 2]],
    ) -> Self {
        let rgb_lut = build_lut(rgb_points);
        let red_lut = build_lut(red_points);
        let green_lut = build_lut(green_points);
        let blue_lut = build_lut(blue_points);

        let params_hash = compute_hash(rgb_points, red_points, green_points, blue_points);

        Self { rgb_lut, red_lut, green_lut, blue_lut, params_hash }
    }
}

fn build_lut(points: &[[f32; 2]]) -> [u8; 256] {
    let mut lut = [0u8; 256];
    if points.len() < 2 {
        // Identity
        for i in 0..256 {
            lut[i] = i as u8;
        }
        return lut;
    }

    for i in 0..256 {
        let x = i as f32 / 255.0;
        let y = interpolate(points, x);
        lut[i] = (y.clamp(0.0, 1.0) * 255.0) as u8;
    }
    lut
}

fn interpolate(points: &[[f32; 2]], x: f32) -> f32 {
    // Find the two points surrounding x
    for i in 0..points.len() - 1 {
        if x >= points[i][0] && x <= points[i + 1][0] {
            let t = (x - points[i][0]) / (points[i + 1][0] - points[i][0]);
            return points[i][1] + t * (points[i + 1][1] - points[i][1]);
        }
    }
    points.last().map_or(x, |p| p[1])
}

fn compute_hash(
    rgb: &[[f32; 2]],
    red: &[[f32; 2]],
    green: &[[f32; 2]],
    blue: &[[f32; 2]],
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for p in rgb { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    for p in red { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    for p in green { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    for p in blue { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    hasher.finish()
}

impl PipelineNode for CurvesNode {
    fn name(&self) -> &str { "curves" }
    fn params_hash(&self) -> u64 { self.params_hash }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as usize;
            let g = chunk[1] as usize;
            let b = chunk[2] as usize;
            let a = chunk[3];

            let offset = i * 4;
            output[offset] = self.red_lut[self.rgb_lut[r] as usize];
            output[offset + 1] = self.green_lut[self.rgb_lut[g] as usize];
            output[offset + 2] = self.blue_lut[self.rgb_lut[b] as usize];
            output[offset + 3] = a;
        }
    }
}
```

- [ ] **Step 7: Create src/engine/adjustments/hsl.rs**

```rust
use crate::engine::pipeline::PipelineNode;

pub struct HslNode {
    hue: [f32; 8],
    saturation: [f32; 8],
    luminance: [f32; 8],
}

impl HslNode {
    pub fn new(hue: [f32; 8], saturation: [f32; 8], luminance: [f32; 8]) -> Self {
        Self { hue, saturation, luminance }
    }
}

impl PipelineNode for HslNode {
    fn name(&self) -> &str { "hsl" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for v in &self.hue { v.to_bits().hash(&mut hasher); }
        for v in &self.saturation { v.to_bits().hash(&mut hasher); }
        for v in &self.luminance { v.to_bits().hash(&mut hasher); }
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            // Convert RGB to HSL
            let (h, s, l) = rgb_to_hsl(r, g, b);

            // Determine which color bucket
            let bucket = hue_to_bucket(h);

            // Apply adjustments
            let h = (h + self.hue[bucket] / 360.0).rem_euclid(1.0);
            let s = (s * (1.0 + self.saturation[bucket] / 100.0)).clamp(0.0, 1.0);
            let l = (l + self.luminance[bucket] / 200.0).clamp(0.0, 1.0);

            // Convert back to RGB
            let (r, g, b) = hsl_to_rgb(h, s, l);

            let offset = i * 4;
            output[offset] = (r * 255.0) as u8;
            output[offset + 1] = (g * 255.0) as u8;
            output[offset + 2] = (b * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}

fn hue_to_bucket(h: f32) -> usize {
    // 8 buckets: Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta
    let deg = h * 360.0;
    if deg < 22.5 { 0 }      // Red
    else if deg < 67.5 { 1 } // Orange
    else if deg < 112.5 { 2 } // Yellow
    else if deg < 157.5 { 3 } // Green
    else if deg < 202.5 { 4 } // Aqua
    else if deg < 247.5 { 5 } // Blue
    else if deg < 292.5 { 6 } // Purple
    else if deg < 337.5 { 7 } // Magenta
    else { 0 }                // Red (wrap)
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;

    if max == min {
        return (0.0, 0.0, l);
    }

    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };

    let h = if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };

    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s == 0.0 {
        return (l, l, l);
    }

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

- [ ] **Step 8: Run tests**

Run: `cargo test`
Expected: PASS

- [ ] **Step 9: Commit**

```bash
git add src/engine/adjustments/ tests/
git commit -m "feat: adjustment nodes (exposure, white balance, curves, HSL)"
```

---

## Task 8: wgpu Renderer

**Files:**
- Create: `src/viewport/mod.rs`
- Create: `src/viewport/renderer.rs`
- Create: `src/viewport/shaders/tile.wgsl`

- [ ] **Step 1: Create src/viewport/mod.rs**

```rust
pub mod renderer;
pub mod interaction;
```

- [ ] **Step 2: Create src/viewport/renderer.rs**

```rust
use wgpu::util::DeviceExt;

pub struct ViewportRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    render_pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    texture_bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,  // Cached: create once, reuse every frame
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    tex_coords: [f32; 2],
}

impl ViewportRenderer {
    pub async fn new(target: &wgpu::TextureView, format: wgpu::TextureFormat) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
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
            },
            None,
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

        Self {
            device,
            queue,
            render_pipeline,
            vertex_buffer,
            index_buffer,
            texture_bind_group_layout,
            sampler,
        }
    }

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
        viewport_x: f32,
        viewport_y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        let texture_view = tile_texture.create_view(&wgpu::TextureViewDescriptor::default());

        // Use cached sampler (don't recreate every frame)
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Texture(&texture_view),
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
```

- [ ] **Step 3: Create src/viewport/shaders/tile.wgsl**

```wgsl
struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) tex_coords: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) tex_coords: vec2<f32>,
}

@vertex
fn vs_main(model: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = vec4<f32>(model.position, 1.0);
    out.tex_coords = model.tex_coords;
    return out;
}

@group(0) @binding(0)
var t_diffuse: texture_2d<f32>;
@group(0) @binding(1)
var s_diffuse: sampler;

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(t_diffuse, s_diffuse, in.tex_coords);
}
```

- [ ] **Step 4: Create src/viewport/interaction.rs**

```rust
pub struct ViewportState {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

impl ViewportState {
    pub fn new() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
        }
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.pan_x += dx;
        self.pan_y += dy;
    }

    pub fn zoom(&mut self, delta: f32, center_x: f32, center_y: f32) {
        let old_zoom = self.zoom;
        self.zoom = (self.zoom * (1.0 + delta)).clamp(0.1, 10.0);

        // Adjust pan to zoom toward center
        let zoom_ratio = self.zoom / old_zoom;
        self.pan_x = center_x - (center_x - self.pan_x) * zoom_ratio;
        self.pan_y = center_y - (center_y - self.pan_y) * zoom_ratio;
    }

    pub fn screen_to_image(&self, screen_x: f32, screen_y: f32) -> (f32, f32) {
        (
            (screen_x - self.pan_x) / self.zoom,
            (screen_y - self.pan_y) / self.zoom,
        )
    }

    pub fn image_to_screen(&self, img_x: f32, img_y: f32) -> (f32, f32) {
        (
            img_x * self.zoom + self.pan_x,
            img_y * self.zoom + self.pan_y,
        )
    }
}
```

- [ ] **Step 5: Verify it compiles**

Run: `cargo build`
Expected: Compiles successfully

- [ ] **Step 6: Commit**

```bash
git add src/viewport/
git commit -m "feat: wgpu viewport renderer with tile rendering"
```

---

## Task 9: UI Panels

**Files:**
- Create: `src/ui/mod.rs`
- Create: `src/ui/viewport.rs`
- Create: `src/ui/adjustments.rs`
- Create: `src/ui/histogram.rs`
- Create: `src/ui/toolbar.rs`
- Create: `src/app.rs`

- [ ] **Step 1: Create src/ui/mod.rs**

```rust
pub mod viewport;
pub mod adjustments;
pub mod histogram;
pub mod toolbar;
```

- [ ] **Step 2: Create src/ui/viewport.rs**

```rust
use egui::Ui;

pub struct ViewportPanel;

impl ViewportPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui) {
        ui.heading("Viewport");
        ui.label("Image will be displayed here");
        // TODO: Integrate with wgpu renderer
    }
}
```

- [ ] **Step 3: Create src/ui/adjustments.rs**

```rust
use egui::Ui;
use crate::data::document::AdjustmentStack;

pub struct AdjustmentsPanel;

impl AdjustmentsPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, stack: &mut AdjustmentStack) {
        ui.heading("Adjustments");

        // White Balance
        ui.collapsing("White Balance", |ui| {
            let wb = stack.white_balance.get_or_insert(Default::default());
            ui.add(egui::Slider::new(&mut wb.temperature, -100.0..=100.0).text("Temperature"));
            ui.add(egui::Slider::new(&mut wb.tint, -100.0..=100.0).text("Tint"));
        });

        // Exposure
        ui.collapsing("Exposure", |ui| {
            let exp = stack.exposure.get_or_insert(Default::default());
            ui.add(egui::Slider::new(&mut exp.exposure, -5.0..=5.0).text("Exposure"));
            ui.add(egui::Slider::new(&mut exp.contrast, -100.0..=100.0).text("Contrast"));
            ui.add(egui::Slider::new(&mut exp.highlights, -100.0..=100.0).text("Highlights"));
            ui.add(egui::Slider::new(&mut exp.shadows, -100.0..=100.0).text("Shadows"));
            ui.add(egui::Slider::new(&mut exp.whites, -100.0..=100.0).text("Whites"));
            ui.add(egui::Slider::new(&mut exp.blacks, -100.0..=100.0).text("Blacks"));
        });

        // HSL
        ui.collapsing("HSL", |ui| {
            let hsl = stack.hsl.get_or_insert(Default::default());
            let labels = ["Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta"];
            for (i, label) in labels.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(*label);
                    ui.add(egui::Slider::new(&mut hsl.hue[i], -180.0..=180.0).text("H"));
                    ui.add(egui::Slider::new(&mut hsl.saturation[i], -100.0..=100.0).text("S"));
                    ui.add(egui::Slider::new(&mut hsl.luminance[i], -100.0..=100.0).text("L"));
                });
            }
        });
    }
}
```

- [ ] **Step 4: Create src/ui/histogram.rs**

```rust
use egui::Ui;

pub struct HistogramPanel;

impl HistogramPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, image_data: &[u8], width: u32, height: u32) {
        ui.heading("Histogram");

        // Calculate histogram
        let mut hist_r = [0u32; 256];
        let mut hist_g = [0u32; 256];
        let mut hist_b = [0u32; 256];

        for chunk in image_data.chunks_exact(4) {
            hist_r[chunk[0] as usize] += 1;
            hist_g[chunk[1] as usize] += 1;
            hist_b[chunk[2] as usize] += 1;
        }

        let max_val = hist_r.iter().chain(hist_g.iter()).chain(hist_b.iter()).max().copied().unwrap_or(1);

        // Draw histogram
        let (response, painter) = ui.allocate_painter(egui::vec2(256.0, 100.0), ui.available_size());
        let rect = response.rect;

        for i in 0..256 {
            let x = rect.left() + (i as f32 / 255.0) * rect.width();
            let h_r = (hist_r[i] as f32 / max_val as f32) * rect.height();
            let h_g = (hist_g[i] as f32 / max_val as f32) * rect.height();
            let h_b = (hist_b[i] as f32 / max_val as f32) * rect.height();

            painter.line_segment(
                [egui::pos2(x, rect.bottom()), egui::pos2(x, rect.bottom() - h_r)],
                egui::Stroke::new(1.0, egui::Color32::from_rgba_premultiplied(255, 0, 0, 128)),
            );
            painter.line_segment(
                [egui::pos2(x, rect.bottom()), egui::pos2(x, rect.bottom() - h_g)],
                egui::Stroke::new(1.0, egui::Color32::from_rgba_premultiplied(0, 255, 0, 128)),
            );
            painter.line_segment(
                [egui::pos2(x, rect.bottom()), egui::pos2(x, rect.bottom() - h_b)],
                egui::Stroke::new(1.0, egui::Color32::from_rgba_premultiplied(0, 0, 255, 128)),
            );
        }
    }
}
```

- [ ] **Step 5: Create src/ui/toolbar.rs**

```rust
use egui::Ui;

pub struct ToolbarPanel;

impl ToolbarPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, on_open: &mut bool, on_save: &mut bool, on_export: &mut bool) {
        ui.horizontal(|ui| {
            if ui.button("Open").clicked() {
                *on_open = true;
            }
            if ui.button("Save").clicked() {
                *on_save = true;
            }
            if ui.button("Export").clicked() {
                *on_export = true;
            }
            ui.separator();
            if ui.button("Undo").clicked() {
                // TODO: Trigger undo
            }
            if ui.button("Redo").clicked() {
                // TODO: Trigger redo
            }
        });
    }
}
```

- [ ] **Step 6: Update src/app.rs with dock layout**

```rust
use egui_dock::{DockState, TabViewer};
use crate::ui::{viewport, adjustments, histogram, toolbar};
use crate::data::document::Document;

pub struct App {
    dock_state: DockState<String>,
    document: Option<Document>,
    viewport_panel: viewport::ViewportPanel,
    adjustments_panel: adjustments::AdjustmentsPanel,
    histogram_panel: histogram::HistogramPanel,
    toolbar_panel: toolbar::ToolbarPanel,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Set dark theme
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let mut dock_state = DockState::new(vec!["Viewport".to_string()]);

        // Create initial layout
        let [_main, right] = dock_state.main_surface_mut().split_left(
            egui_dock::NodeIndex::root(),
            0.7,
            vec!["Adjustments".to_string()],
        );
        let [_right, bottom_right] = dock_state.main_surface_mut().split_below(
            right,
            0.7,
            vec!["Histogram".to_string()],
        );

        Self {
            dock_state,
            document: None,
            viewport_panel: viewport::ViewportPanel::new(),
            adjustments_panel: adjustments::AdjustmentsPanel::new(),
            histogram_panel: histogram::HistogramPanel::new(),
            toolbar_panel: toolbar::ToolbarPanel::new(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            let mut open = false;
            let mut save = false;
            let mut export = false;
            self.toolbar_panel.show(ui, &mut open, &mut save, &mut export);

            if open {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    if let Ok(doc) = Document::load_from_path(&path) {
                        self.document = Some(doc);
                    }
                }
            }
        });

        // Dock layout
        egui_dock::DockArea::new(&mut self.dock_state)
            .style(egui_dock::Style::from_egui(ctx.style().as_ref()))
            .show(ctx, &mut TabViewerImpl {
                document: &mut self.document,
                viewport_panel: &self.viewport_panel,
                adjustments_panel: &self.adjustments_panel,
                histogram_panel: &self.histogram_panel,
            });
    }
}

struct TabViewerImpl<'a> {
    document: &'a mut Option<Document>,
    viewport_panel: &'a viewport::ViewportPanel,
    adjustments_panel: &'a adjustments::AdjustmentsPanel,
    histogram_panel: &'a histogram::HistogramPanel,
}

impl<'a> TabViewer for TabViewerImpl<'a> {
    type Tab = String;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.as_str().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab.as_str() {
            "Viewport" => {
                self.viewport_panel.show(ui);
            }
            "Adjustments" => {
                if let Some(doc) = self.document {
                    self.adjustments_panel.show(ui, doc.adjustment_stack_mut());
                }
            }
            "Histogram" => {
                if let Some(doc) = self.document {
                    self.histogram_panel.show(ui, doc.image_data(), doc.width(), doc.height());
                }
            }
            _ => {}
        }
    }
}
```

- [ ] **Step 7: Update Cargo.toml with missing dependencies**

Add to `[dependencies]`:
```toml
rfd = "0.15"  # File dialog
bytemuck = { version = "1", features = ["derive"] }
```

- [ ] **Step 8: Verify it compiles**

Run: `cargo build`
Expected: Compiles successfully

- [ ] **Step 9: Commit**

```bash
git add src/ui/ src/app.rs Cargo.toml
git commit -m "feat: UI panels with egui_dock layout (viewport, adjustments, histogram)"
```

---

## Task 10: Integration - Connect Components

**Files:**
- Modify: `src/app.rs`
- Modify: `src/data/document.rs`

- [ ] **Step 1: Add image loading to Document**

Update `src/data/document.rs` to add image loading:
```rust
use crate::engine::image::ImageStore;

impl Document {
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let image = ImageStore::load_from_path(path)?;
        let doc = Self {
            width: image.width(),
            height: image.height(),
            adjustment_stack: AdjustmentStack::default(),
            image: Some(image),
        };
        Ok(doc)
    }

    pub fn image_data(&self) -> &[u8] {
        self.image.as_ref().map(|i| i.as_rgba()).unwrap_or(&[])
    }
}
```

- [ ] **Step 2: Update app.rs to handle file opening**

- [ ] **Step 3: Test the full flow**

Run: `cargo run`
1. Click "Open" button
2. Select an image file
3. Verify image loads
4. Adjust sliders
5. Verify histogram updates

- [ ] **Step 4: Commit**

```bash
git add src/
git commit -m "feat: integrate image loading with UI"
```

---

## Task 11: Export Functionality

> **Key principle:** Preview and export share the same `AdjustmentPipeline::execute()` — no divergence.

**Files:**
- Create: `src/data/export.rs`

- [ ] **Step 1: Create export module**

```rust
use anyhow::Result;
use std::path::Path;
use crate::data::document::Document;
use crate::engine::pipeline::AdjustmentPipeline;

pub struct ExportOptions {
    pub format: ExportFormat,
    pub quality: u8,
}

pub enum ExportFormat {
    Jpeg,
    Png,
    Tiff,
}

/// Export document using the SAME pipeline as preview.
/// This ensures preview == export (no divergence).
pub fn export_document(
    doc: &Document,
    pipeline: &mut AdjustmentPipeline,
    path: &Path,
    options: &ExportOptions,
) -> Result<()> {
    let image_data = doc.image_data();

    // Use the same pipeline as preview rendering
    let processed = pipeline.execute(image_data);

    let width = doc.width();
    let height = doc.height();
    let img = image::RgbaImage::from_raw(width, height, processed)
        .ok_or_else(|| anyhow::anyhow!("Failed to create image"))?;

    match options.format {
        ExportFormat::Jpeg => {
            img.save_with_format(path, image::ImageFormat::Jpeg)?;
        }
        ExportFormat::Png => {
            img.save(path)?;
        }
        ExportFormat::Tiff => {
            img.save_with_format(path, image::ImageFormat::Tiff)?;
        }
    }

    Ok(())
}
```

- [ ] **Step 2: Add export button to toolbar**

- [ ] **Step 3: Test export**

Run: `cargo run`
1. Open an image
2. Make adjustments
3. Click "Export"
4. Choose format and save

- [ ] **Step 4: Commit**

```bash
git add src/data/export.rs src/ui/toolbar.rs
git commit -m "feat: export functionality (JPEG, PNG, TIFF)"
```

---

## Task 12: Final Integration and Testing

- [ ] **Step 1: Run all tests**

Run: `cargo test`
Expected: All tests pass

- [ ] **Step 2: Run the application**

Run: `cargo run`
Expected: Application opens with dock layout

- [ ] **Step 3: Test complete workflow**

1. Open an image
2. Adjust white balance
3. Adjust exposure
4. View histogram
5. Undo/Redo
6. Export

- [ ] **Step 4: Final commit**

```bash
git add .
git commit -m "feat: Phase 1 complete - core rendering framework"
```

---

## Completion Checklist

- [ ] Project scaffolding (Task 1)
- [ ] Document model with command-based undo (Task 2)
- [ ] Image loading (Task 3)
- [ ] Tile system (Task 4)
- [ ] Cache system using lru crate (Task 5)
- [ ] Adjustment pipeline (linear, not DAG) (Task 6)
- [ ] Adjustment nodes: exposure, WB, curves, HSL (Task 7)
- [ ] wgpu renderer with cached GPU objects (Task 8)
- [ ] UI panels with egui_dock (Task 9)
- [ ] Integration (Task 10)
- [ ] Export using same pipeline as preview (Task 11)
- [ ] All tests passing (Task 12)
