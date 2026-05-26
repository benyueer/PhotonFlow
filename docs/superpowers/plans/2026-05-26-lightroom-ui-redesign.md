# Lightroom-Style UI Redesign Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Redesign PhotonFlow's egui-based UI to a professional Lightroom-style dark theme with custom-styled widgets across all panels.

**Architecture:** Pure egui customization via `Visuals`/`Style` structs and custom painting. No new dependencies. Each panel file is modified independently — tasks can be executed in any order after Task 1 (theme).

**Tech Stack:** Rust, egui 0.32, egui_dock 0.17, eframe 0.32

---

### Task 1: Global Dark Theme

**Files:**
- Modify: `src/app.rs:25-65`

- [ ] **Step 1: Replace `Visuals::dark()` with custom theme**

In `src/app.rs`, replace line 65 (`cc.egui_ctx.set_visuals(egui::Visuals::dark());`) and add a custom `Style` configuration after it:

```rust
        // Custom Lightroom-style dark theme
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(egui::Color32::from_rgb(0xe0, 0xe0, 0xe0));
        visuals.panel_fill = egui::Color32::from_rgb(0x1a, 0x1a, 0x1a);
        visuals.window_fill = egui::Color32::from_rgb(0x23, 0x23, 0x23);
        visuals.faint_bg_color = egui::Color32::from_rgb(0x2a, 0x2a, 0x2a);
        visuals.extreme_bg_color = egui::Color32::from_rgb(0x15, 0x15, 0x15);
        visuals.window_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x3a, 0x3a, 0x3a));
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(0x23, 0x23, 0x23);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x3a, 0x3a, 0x3a));
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.noninteractive.rounding = egui::Rounding::same(2.0);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(0x2a, 0x2a, 0x2a);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x88, 0x88, 0x88));
        visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.inactive.rounding = egui::Rounding::same(2.0);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(0x3a, 0x3a, 0x3a);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0xe0, 0xe0, 0xe0));
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x4a, 0x4a, 0x4a));
        visuals.widgets.hovered.rounding = egui::Rounding::same(2.0);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(0x4a, 0x4a, 0x4a);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0xff, 0xff, 0xff));
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x4a, 0x90, 0xd9));
        visuals.widgets.active.rounding = egui::Rounding::same(2.0);
        visuals.selection.bg_fill = egui::Color32::from_rgb(0x4a, 0x90, 0xd9);
        visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x6a, 0xb0, 0xf9));
        visuals.slider_trailing_fill = true;
        cc.egui_ctx.set_visuals(visuals);

        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = egui::Vec2::new(8.0, 4.0);
        style.spacing.button_padding = egui::Vec2::new(6.0, 4.0);
        style.spacing.indent = 16.0;
        style.spacing.interact_size.y = 20.0;
        cc.egui_ctx.set_style(style);
```

- [ ] **Step 2: Verify compilation**

Run: `cargo check`
Expected: Compiles without errors. Note: `Rounding` and `Stroke` field names may differ in egui 0.32 — if `Rounding` doesn't exist, use `CornerRadius`. If `Stroke::NONE` doesn't exist, use `Stroke::new(0.0, Color32::TRANSPARENT)`.

- [ ] **Step 3: Run and visually verify**

Run: `cargo run`
Expected: App launches with a noticeably darker theme. Panel backgrounds are dark gray, text is light gray. The overall look should feel more professional than the default dark theme.

- [ ] **Step 4: Commit**

```bash
git add src/app.rs
git commit -m "feat(ui): apply Lightroom-style dark theme with custom Visuals"
```

---

### Task 2: Toolbar Redesign

**Files:**
- Modify: `src/ui/toolbar.rs` (full rewrite)
- Modify: `src/app.rs:106-131` (pass zoom to toolbar)

- [ ] **Step 1: Rewrite toolbar.rs**

Replace the entire contents of `src/ui/toolbar.rs`:

```rust
use egui::Ui;

pub struct ToolbarPanel;

impl ToolbarPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, on_open: &mut bool, on_save: &mut bool, on_export: &mut bool, zoom_percent: f32) {
        ui.horizontal(|ui| {
            // File buttons
            if ui.button("\u{1f4c2} 打开").clicked() {
                *on_open = true;
            }
            if ui.button("\u{1f4be} 保存").clicked() {
                *on_save = true;
            }
            if ui.button("\u{1f4e4} 导出").clicked() {
                *on_export = true;
            }

            ui.separator();

            // Edit buttons
            if ui.button("\u{21a9} 撤销").clicked() {
                // TODO: Trigger undo
            }
            if ui.button("\u{21aa} 重做").clicked() {
                // TODO: Trigger redo
            }

            // Right-aligned zoom display
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                let zoom_text = format!("{:.0}%", zoom_percent);
                ui.label(egui::RichText::new(zoom_text).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)).size(12.0));
                ui.label(egui::RichText::new("\u{1f50d}").size(12.0));
            });
        });
    }
}
```

**Note:** If Unicode emoji icons don't render well in egui on your platform, fall back to simple text prefixes like `[O] 打开`, `[S] 保存`, `[E] 导出`, `[<] 撤销`, `[>] 重做`. The key improvement is the compact layout and right-aligned zoom.

- [ ] **Step 2: Update app.rs to pass zoom to toolbar**

In `src/app.rs`, update the toolbar `show()` call (around line 110) to pass zoom:

```rust
            let zoom = self.viewport_panel.zoom_percent();
            self.toolbar_panel.show(ui, &mut open, &mut save, &mut export, zoom);
```

And add a `zoom_percent()` method to `ViewportPanel` in `src/ui/viewport.rs`:

```rust
    pub fn zoom_percent(&self) -> f32 {
        self.zoom * 100.0
    }
```

- [ ] **Step 3: Verify compilation**

Run: `cargo check`
Expected: Compiles. If the `zoom_percent()` method causes issues because `zoom` is private, ensure the method is added inside the `impl ViewportPanel` block.

- [ ] **Step 4: Run and visually verify**

Run: `cargo run`
Expected: Toolbar shows icon+text buttons with a separator between file and edit groups. Right side shows a zoom indicator (e.g., "🔍 100%"). Buttons have tighter padding than before.

- [ ] **Step 5: Commit**

```bash
git add src/ui/toolbar.rs src/app.rs src/ui/viewport.rs
git commit -m "feat(ui): redesign toolbar with icons and zoom display"
```

---

### Task 3: Histogram Redesign

**Files:**
- Modify: `src/ui/histogram.rs` (full rewrite)

- [ ] **Step 1: Rewrite histogram.rs**

Replace the entire contents of `src/ui/histogram.rs`:

```rust
use egui::{Ui, Color32, Rect, Pos2, Shape, Stroke};

pub struct HistogramPanel {
    cached_hist_r: [u32; 256],
    cached_hist_g: [u32; 256],
    cached_hist_b: [u32; 256],
    cached_luminance: [u32; 256],
    last_data_ptr: usize,
}

impl HistogramPanel {
    pub fn new() -> Self {
        Self {
            cached_hist_r: [0; 256],
            cached_hist_g: [0; 256],
            cached_hist_b: [0; 256],
            cached_luminance: [0; 256],
            last_data_ptr: 0,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, image_data: &[u8], _width: u32, _height: u32) {
        if image_data.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new("未加载图片").color(Color32::from_rgb(0x88, 0x88, 0x88)));
            });
            return;
        }

        let data_ptr = image_data.as_ptr() as usize;
        if self.last_data_ptr != data_ptr {
            self.cached_hist_r = [0; 256];
            self.cached_hist_g = [0; 256];
            self.cached_hist_b = [0; 256];
            self.cached_luminance = [0; 256];
            for chunk in image_data.chunks_exact(4) {
                let r = chunk[0] as usize;
                let g = chunk[1] as usize;
                let b = chunk[2] as usize;
                self.cached_hist_r[r] += 1;
                self.cached_hist_g[g] += 1;
                self.cached_hist_b[b] += 1;
                let lum = ((r as f32 * 0.299 + g as f32 * 0.587 + b as f32 * 0.114) as usize).min(255);
                self.cached_luminance[lum] += 1;
            }
            self.last_data_ptr = data_ptr;
        }

        let max_r = *self.cached_hist_r.iter().max().unwrap_or(&1);
        let max_g = *self.cached_hist_g.iter().max().unwrap_or(&1);
        let max_b = *self.cached_hist_b.iter().max().unwrap_or(&1);
        let max_lum = *self.cached_luminance.iter().max().unwrap_or(&1);
        let max_val = max_r.max(max_g).max(max_b).max(max_lum) as f32;

        let width = ui.available_width();
        let height = 150.0;
        let (response, painter) = ui.allocate_painter(egui::vec2(width, height), egui::Sense::hover());
        let rect = response.rect;

        // Gradient background: dark bottom to slightly lighter top
        for y in 0..(height as u32) {
            let t = y as f32 / height;
            let r = (0x1a as f32 * (1.0 - t) + 0x25 as f32 * t) as u8;
            let g = (0x1a as f32 * (1.0 - t) + 0x25 as f32 * t) as u8;
            let b = (0x1a as f32 * (1.0 - t) + 0x25 as f32 * t) as u8;
            let y_pos = rect.bottom() - (y as f32);
            painter.line_segment(
                [Pos2::new(rect.left(), y_pos), Pos2::new(rect.right(), y_pos)],
                Stroke::new(1.0, Color32::from_rgb(r, g, b)),
            );
        }

        // Draw channels as semi-transparent filled bars (bottom-up)
        let bar_width = rect.width() / 256.0;
        for i in 0..256 {
            let x_left = rect.left() + (i as f32 / 256.0) * rect.width();
            let x_right = x_left + bar_width;

            let h_lum = (self.cached_luminance[i] as f32 / max_val) * rect.height();
            let h_r = (self.cached_hist_r[i] as f32 / max_val) * rect.height();
            let h_g = (self.cached_hist_g[i] as f32 / max_val) * rect.height();
            let h_b = (self.cached_hist_b[i] as f32 / max_val) * rect.height();

            // Luminance (white, very faint)
            if h_lum > 0.5 {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x_left, rect.bottom() - h_lum),
                        Pos2::new(x_right, rect.bottom()),
                    ),
                    0.0,
                    Color32::from_rgba_premultiplied(255, 255, 255, 15),
                );
            }
            // Red channel
            if h_r > 0.5 {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x_left, rect.bottom() - h_r),
                        Pos2::new(x_right, rect.bottom()),
                    ),
                    0.0,
                    Color32::from_rgba_premultiplied(255, 60, 60, 40),
                );
            }
            // Green channel
            if h_g > 0.5 {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x_left, rect.bottom() - h_g),
                        Pos2::new(x_right, rect.bottom()),
                    ),
                    0.0,
                    Color32::from_rgba_premultiplied(60, 255, 60, 40),
                );
            }
            // Blue channel
            if h_b > 0.5 {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x_left, rect.bottom() - h_b),
                        Pos2::new(x_right, rect.bottom()),
                    ),
                    0.0,
                    Color32::from_rgba_premultiplied(60, 60, 255, 40),
                );
            }
        }

        // Border around histogram
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3a, 0x3a)));

        // Peak info row below histogram
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let max_r_val = self.cached_hist_r.iter().enumerate().max_by_key(|(_, v)| **v).map(|(i, _)| i).unwrap_or(0);
            let max_g_val = self.cached_hist_g.iter().enumerate().max_by_key(|(_, v)| **v).map(|(i, _)| i).unwrap_or(0);
            let max_b_val = self.cached_hist_b.iter().enumerate().max_by_key(|(_, v)| **v).map(|(i, _)| i).unwrap_or(0);

            ui.label(egui::RichText::new(format!("R:{}", max_r_val)).color(Color32::from_rgb(255, 80, 80)).size(11.0));
            ui.label(egui::RichText::new(format!("G:{}", max_g_val)).color(Color32::from_rgb(80, 255, 80)).size(11.0));
            ui.label(egui::RichText::new(format!("B:{}", max_b_val)).color(Color32::from_rgb(80, 80, 255)).size(11.0));
        });
    }
}
```

- [ ] **Step 2: Verify compilation**

Run: `cargo check`
Expected: Compiles without errors.

- [ ] **Step 3: Run and visually verify**

Run: `cargo run`
Expected: Open an image. The histogram panel should show overlaid semi-transparent RGB channels that brighten where they overlap, a gradient background, a subtle border, and colored peak info text below.

- [ ] **Step 4: Commit**

```bash
git add src/ui/histogram.rs
git commit -m "feat(ui): redesign histogram with overlaid RGB channels and gradient background"
```

---

### Task 4: Adjustments Panel Redesign

**Files:**
- Modify: `src/ui/adjustments.rs` (full rewrite)

- [ ] **Step 1: Rewrite adjustments.rs**

Replace the entire contents of `src/ui/adjustments.rs`:

```rust
use egui::Ui;
use crate::data::document::AdjustmentStack;

pub struct AdjustmentsPanel;

impl AdjustmentsPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, stack: &mut AdjustmentStack) {
        // White Balance
        ui.collapsing(egui::RichText::new("白平衡").strong(), |ui| {
            let wb = stack.white_balance.get_or_insert(Default::default());
            slider_row(ui, "色温", &mut wb.temperature, -100.0..=100.0, Format::Int);
            slider_row(ui, "色调", &mut wb.tint, -100.0..=100.0, Format::Int);
        });

        ui.add_space(8.0);

        // Exposure
        ui.collapsing(egui::RichText::new("曝光").strong(), |ui| {
            let exp = stack.exposure.get_or_insert(Default::default());
            slider_row(ui, "曝光", &mut exp.exposure, -5.0..=5.0, Format::OneDecimal);
            slider_row(ui, "对比度", &mut exp.contrast, -100.0..=100.0, Format::Int);
            slider_row(ui, "高光", &mut exp.highlights, -100.0..=100.0, Format::Int);
            slider_row(ui, "阴影", &mut exp.shadows, -100.0..=100.0, Format::Int);
            slider_row(ui, "白色", &mut exp.whites, -100.0..=100.0, Format::Int);
            slider_row(ui, "黑色", &mut exp.blacks, -100.0..=100.0, Format::Int);
        });

        ui.add_space(8.0);

        // HSL
        ui.collapsing(egui::RichText::new("色相/饱和度/明度").strong(), |ui| {
            let hsl = stack.hsl.get_or_insert(Default::default());
            let colors = [
                Color32::from_rgb(220, 60, 60),   // 红
                Color32::from_rgb(220, 140, 40),   // 橙
                Color32::from_rgb(220, 220, 40),   // 黄
                Color32::from_rgb(60, 200, 60),    // 绿
                Color32::from_rgb(40, 200, 200),   // 青
                Color32::from_rgb(60, 80, 220),    // 蓝
                Color32::from_rgb(160, 60, 220),   // 紫
                Color32::from_rgb(220, 60, 180),   // 品红
            ];
            let labels = ["红", "橙", "黄", "绿", "青", "蓝", "紫", "品红"];
            for (i, (label, color)) in labels.iter().zip(colors.iter()).enumerate() {
                ui.horizontal(|ui| {
                    // Color dot indicator
                    let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 4.0, *color);
                    ui.add_space(4.0);

                    ui.label(egui::RichText::new(*label).size(12.0));
                    let remaining = ui.available_width();
                    let slider_w = (remaining - 100.0).max(60.0);
                    ui.add(
                        egui::Slider::new(&mut hsl.hue[i], -180..=180)
                            .show_value(false)
                            .integer()
                            .custom_mark(|v, _| format!("{}", v))
                            .desired_width(slider_w)
                    );
                    ui.label(egui::RichText::new(format!("{:>4}", hsl.hue[i])).size(11.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
                });
                ui.horizontal(|ui| {
                    ui.add_space(12.0); // indent under the dot
                    ui.label(egui::RichText::new("S").size(11.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
                    let remaining = ui.available_width();
                    let slider_w = (remaining - 100.0).max(60.0);
                    ui.add(
                        egui::Slider::new(&mut hsl.saturation[i], -100..=100)
                            .show_value(false)
                            .integer()
                            .desired_width(slider_w)
                    );
                    ui.label(egui::RichText::new(format!("{:>4}", hsl.saturation[i])).size(11.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
                });
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("L").size(11.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
                    let remaining = ui.available_width();
                    let slider_w = (remaining - 100.0).max(60.0);
                    ui.add(
                        egui::Slider::new(&mut hsl.luminance[i], -100..=100)
                            .show_value(false)
                            .integer()
                            .desired_width(slider_w)
                    );
                    ui.label(egui::RichText::new(format!("{:>4}", hsl.luminance[i])).size(11.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
                });
                ui.add_space(2.0);
            }
        });
    }
}

use egui::Color32;
use std::ops::RangeInclusive;

enum Format {
    Int,
    OneDecimal,
}

fn slider_row(ui: &mut Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>, format: Format) {
    ui.horizontal(|ui| {
        // Fixed-width label, right-aligned
        ui.allocate_ui_with_layout(
            egui::vec2(60.0, ui.spacing().interact_size.y),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.label(egui::RichText::new(label).size(12.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
            },
        );

        // Slider fills remaining space
        let remaining = ui.available_width();
        let slider_w = (remaining - 48.0).max(60.0);
        ui.add(
            egui::Slider::new(value, range)
                .show_value(false)
                .integer(matches!(format, Format::Int))
                .desired_width(slider_w)
        );

        // Fixed-width value display
        let val_text = match format {
            Format::Int => format!("{:>4}", *value as i32),
            Format::OneDecimal => format!("{:>5.1}", value),
        };
        ui.label(egui::RichText::new(val_text).size(12.0));
    });
}
```

**Note:** If `Slider::custom_mark` doesn't exist in egui 0.32, remove it — it's not essential. If `Slider::integer()` doesn't exist, use `.fixed_decimals(0)` or remove it. The key layout is label (60px) + slider (flex) + value (48px).

- [ ] **Step 2: Verify compilation**

Run: `cargo check`
Expected: If compilation fails due to API differences (e.g., `custom_mark`, `integer`), remove the offending calls and re-check. The core layout pattern is what matters.

- [ ] **Step 3: Run and visually verify**

Run: `cargo run`
Expected: Open an image. The adjustments panel should show compact rows with label-slider-value layout. HSL section should have colored dots next to each color name. Sections are separated by 8px gaps.

- [ ] **Step 4: Commit**

```bash
git add src/ui/adjustments.rs
git commit -m "feat(ui): redesign adjustments panel with compact slider rows and HSL color dots"
```

---

### Task 5: Viewport Status Bar

**Files:**
- Modify: `src/ui/viewport.rs`

- [ ] **Step 1: Add zoom_percent() accessor and mouse_img_pos tracking**

In `src/ui/viewport.rs`, add the accessor method after `new()`:

```rust
    pub fn zoom_percent(&self) -> f32 {
        self.zoom * 100.0
    }
```

Add `mouse_img_pos` field to the struct:

```rust
pub struct ViewportPanel {
    original_texture: Option<TextureHandle>,
    processed_texture: Option<TextureHandle>,
    last_data_ptr: usize,
    last_adj_hash: u64,
    zoom: f32,
    pan: Vec2,
    dragging: bool,
    mouse_img_pos: Option<(u32, u32)>,
}
```

Initialize it in `new()`:

```rust
            mouse_img_pos: None,
```

- [ ] **Step 2: Track mouse position in image space**

Inside the `show()` method, after the drag handling block and before the image rect calculation, add mouse coordinate tracking:

```rust
        // Track mouse position in image space
        self.mouse_img_pos = None;
        if let Some(pointer_pos) = ui.input(|i| i.pointer.latest_pos()) {
            if response.hovered() {
                let img_x = (pointer_pos.x - img_rect.min.x) / self.zoom;
                let img_y = (pointer_pos.y - img_rect.min.y) / self.zoom;
                if img_x >= 0.0 && img_y >= 0.0
                    && img_x < img_size.x && img_y < img_size.y
                {
                    self.mouse_img_pos = Some((img_x as u32, img_y as u32));
                }
            }
        }
```

**Important:** This block must come AFTER `img_rect` is computed (around line 134-137 in the current code). Move the existing zoom indicator removal to Task 5 Step 3.

- [ ] **Step 3: Replace overlay zoom text with bottom status bar**

Remove the existing zoom indicator painter code (lines 172-180 in the current file):

```rust
        // Zoom indicator
        let zoom_pct = (self.zoom * 100.0) as i32;
        painter.text(
            Pos2::new(view_rect.left() + 8.0, view_rect.bottom() - 8.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{zoom_pct}%"),
            egui::FontId::proportional(12.0),
            Color32::from_white_alpha(160),
        );
```

Replace with a bottom status bar. At the very end of `show()`, after the image rendering:

```rust
        // Bottom status bar
        egui::TopBottomPanel::bottom("viewport_status").show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                // Image dimensions
                if let Some(doc) = document {
                    ui.label(
                        egui::RichText::new(format!("{}x{}", doc.width(), doc.height()))
                            .size(11.0)
                            .color(egui::Color32::from_rgb(0x88, 0x88, 0x88))
                    );
                }
                ui.separator();
                // Zoom
                ui.label(
                    egui::RichText::new(format!("缩放: {:.0}%", self.zoom * 100.0))
                        .size(11.0)
                        .color(egui::Color32::from_rgb(0x88, 0x88, 0x88))
                );
                ui.separator();
                // Mouse coords
                if let Some((x, y)) = self.mouse_img_pos {
                    ui.label(
                        egui::RichText::new(format!("({}, {})", x, y))
                            .size(11.0)
                            .color(egui::Color32::from_rgb(0x88, 0x88, 0x88))
                    );
                }
            });
        });
```

**Note:** The `show_inside` method creates a panel within the current ui's allocated space. If it doesn't work as expected, use `ui.horizontal_centered()` at the bottom instead.

- [ ] **Step 4: Verify compilation**

Run: `cargo check`
Expected: Compiles. If `show_inside` is not available, try `ui.horizontal_centered(|ui| { ... })` placed after the image rendering as a simple bottom bar.

- [ ] **Step 5: Run and visually verify**

Run: `cargo run`
Expected: Open an image. The viewport should show a bottom status bar with image dimensions, zoom percentage, and mouse pixel coordinates (when hovering). The old overlay zoom text should be gone.

- [ ] **Step 6: Commit**

```bash
git add src/ui/viewport.rs
git commit -m "feat(ui): add viewport status bar with dimensions, zoom, and mouse coordinates"
```

---

### Task 6: Final Integration & Polish

**Files:**
- Modify: `src/app.rs` (if needed for any integration fixes)

- [ ] **Step 1: Full compilation check**

Run: `cargo check`
Expected: Clean compilation with no errors or warnings (except the existing unused variable warning in pipeline_tests.rs).

- [ ] **Step 2: Full visual test**

Run: `cargo run`
Expected:
- Dark theme applied consistently across all panels
- Toolbar shows icon+text buttons with zoom display on right
- Histogram shows overlaid RGB channels with gradient background
- Adjustments panel has compact label-slider-value rows
- HSL section shows colored dots
- Viewport has bottom status bar with image info
- All Chinese text renders correctly
- Zoom/pan still works correctly
- Image loading and adjustments still work

- [ ] **Step 3: Fix any visual issues**

If any layout looks broken (e.g., text clipping, slider overflow), adjust the fixed widths in `slider_row()` or the histogram dimensions.

- [ ] **Step 4: Final commit**

```bash
git add -A
git commit -m "feat(ui): complete Lightroom-style UI redesign"
```
