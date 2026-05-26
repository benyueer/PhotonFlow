# Lightroom-Style UI Redesign for PhotonFlow

## Overview

Redesign the PhotonFlow image editor UI to follow Adobe Lightroom's professional dark aesthetic. All four major UI areas will be overhauled: toolbar, histogram, adjustments panel, and viewport. Implementation uses pure egui styling and custom painting — no new dependencies.

## 1. Theme & Color System

### Color Palette

| Token | Hex | Usage |
|-------|-----|-------|
| `bg_window` | `#1a1a1a` | Window background, panel gaps |
| `bg_panel` | `#232323` | Panel content areas |
| `bg_header` | `#2a2a2a` | Toolbar, panel title bars |
| `border` | `#3a3a3a` | Panel dividers, subtle outlines |
| `text_primary` | `#e0e0e0` | Body text, labels |
| `text_secondary` | `#888888` | Descriptions, status bar |
| `accent` | `#4a90d9` | Selected state, slider fill highlight |
| `slider_track` | `#444444` | Unfilled slider track |
| `slider_fill` | `#6a6a6a` | Default filled slider portion |

### Font Sizes

- Heading: 14px
- Body: 13px
- Secondary/label: 12px
- Status bar: 11px

### Application Method

Set `cc.egui_ctx.set_visuals()` with a fully custom `egui::Visuals` struct:
- `dark_mode: true`
- `widgets` — customize `noninteractive`, `inactive`, `hovered`, `active` for all widget types
- `extreme_bg_color`, `faint_bg_color` for panel backgrounds
- `window_fill`, `panel_fill` for structural elements
- `override_text_color` for global text color

Customize `egui::Style` for:
- `spacing.item_spacing` — tighter 4px vertical
- `spacing.button_padding` — compact 6px horizontal, 4px vertical
- `spacing.indent` — 16px for collapsing sections
- `visuals.interact.cursor_icon` — appropriate cursors

## 2. Toolbar Redesign

### Layout

```
┌─────────────────────────────────────────────────────┐
│  📂 打开   💾 保存   📤 导出  │  ↩ 撤销  ↪ 重做  │  100% │
└─────────────────────────────────────────────────────┘
```

### Implementation

- Buttons: Unicode icon prefix + Chinese text (e.g., `"📂 打开"`)
- Use `egui::Button::new()` with custom `fill` and `stroke` per state
- Hover: background `#3a3a3a`, subtle border
- Active/pressed: background `#4a4a4a`
- `ui.separator()` with custom color `#3a3a3a` between button groups
- Right-aligned zoom percentage label using `ui.with_layout(Layout::right_to_left())`
- Tighter padding: `button_padding: Vec2::new(6.0, 4.0)`
- Remove the `ui.heading()` call — toolbar is self-explanatory

### Toolbar Struct Changes

Add a `zoom_percent: f32` parameter to `ToolbarPanel::show()` so it can display the current zoom level on the right side.

## 3. Histogram Redesign

### Visual Design

```
┌─ 直方图 ──────────────────────┐
│  ┌──────────────────────────┐ │
│  │ ░░▓▓██                   │ │
│  │ ░░▓▓██  overlaid RGB    │ │
│  │ ░░▓▓██                   │ │
│  └──────────────────────────┘ │
│  R:峰值  G:峰值  B:峰值      │
└───────────────────────────────┘
```

### Changes

1. **Remove `ui.heading("直方图")`** — the dock tab title already says this
2. **Increase size**: width = `ui.available_width()`, height = 150px (from fixed 256x100)
3. **Background**: gradient from `#1a1a1a` (bottom) to `#252525` (top) using `painter.rect_filled()`
4. **Overlaid channels**: draw R, G, B as semi-transparent filled areas (not lines):
   - R: `Color32::from_rgba_premultiplied(255, 60, 60, 40)`
   - G: `Color32::from_rgba_premultiplied(60, 255, 60, 40)`
   - B: `Color32::from_rgba_premultiplied(60, 60, 255, 40)`
   - Draw as a series of vertical bars (same as current) but with fill instead of stroke
   - Overlap creates natural brightening where channels intersect
5. **Luminance overlay**: optional white channel at `Color32::from_rgba_premultiplied(255, 255, 255, 20)` showing combined luminance
6. **Peak info row**: below the graph, show `R:255 G:255 B:255` with colored text matching channel colors
7. **Anti-aliasing**: use `painter.add(Shape::convex_polygon(...))` for smooth curve tops instead of line segments

### HistogramPanel Struct Changes

- Remove `cached_hist_r/g/b` as separate arrays, replace with a combined approach
- Add `luminance: [u32; 256]` for the white overlay
- Compute all 4 histograms in a single pass over image data
- Track `max_val` per-channel (not global max) for better dynamic range

## 4. Adjustments Panel Redesign

### Visual Design

```
┌─ 调整 ────────────────────────┐
│ ▼ 白平衡                      │
│   色温          ───●────  0   │
│   色调          ───●────  0   │
│ ▼ 曝光                        │
│   曝光          ───●────  0.0 │
│   对比度        ───●────  0   │
│   高光          ───●────  0   │
│   阴影          ───●────  0   │
│   白色          ───●────  0   │
│   黑色          ───●────  0   │
│ ▶ 色相/饱和度/明度            │
└───────────────────────────────┘
```

### Changes

1. **Remove `ui.heading("调整")`** — dock tab title suffices
2. **Custom slider row layout**:
   - `ui.horizontal()` with:
     - Label: fixed width 60px, right-aligned, `text_secondary` color
     - Slider: `ui.add(egui::Slider::new(...).show_value(false))` fills remaining space
     - Value: fixed width 40px, right-aligned, `text_primary` color, formatted to 1 decimal for exposure, integer for others
3. **Collapsing header style**: use `ui.collapsing()` but with custom header text styled bold via `RichText::new("白平衡").strong()`
4. **Compact row height**: set `spacing.interact_size.y = 20.0` for slider rows
5. **HSL section**: keep the horizontal layout per color, but make sliders narrower and add color dot indicators (small colored circle before each color name)
6. **Section spacing**: add 8px gap between collapsing sections via `ui.add_space(8.0)`

### Helper Function

Create a `slider_row()` helper function:
```rust
fn slider_row(ui: &mut Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>, format: &str)
```
This encapsulates the label + slider + value pattern to avoid repetition.

## 5. Viewport Enhancements

### Status Bar Design

```
┌─────────────────────────────────────────┐
│              [图片内容区域]              │
├─────────────────────────────────────────┤
│  5472×3648  │  缩放: 45%  │  (123,456) │
└─────────────────────────────────────────┘
```

### Changes

1. **Remove the overlay zoom text** (currently drawn via `painter.text()` at bottom-left)
2. **Add bottom status bar**: use `egui::TopBottomPanel::bottom("viewport_status")` inside the viewport panel area
3. **Status bar content** (horizontal layout, evenly spaced):
   - Image dimensions: `{width}x{height}`
   - Zoom: `缩放: {percent}%`
   - Mouse pixel coords: `(x, y)` — only when hovering over the image
4. **Status bar styling**: background `#1e1e1e`, text `#888`, font 11px
5. **Mouse coordinate tracking**: in the viewport `show()`, check `response.hovered()` and `pointer.latest_pos()` to compute image-space coordinates

### ViewportPanel Struct Changes

- Add `mouse_img_pos: Option<(u32, u32)>` for tracking hovered pixel coordinate
- Compute from `pointer_pos - img_rect.min` divided by zoom, then by pixel size

## Files to Modify

1. **`src/app.rs`** — apply global theme in `App::new()`, pass zoom to toolbar
2. **`src/ui/toolbar.rs`** — icon buttons, zoom display, compact styling
3. **`src/ui/histogram.rs`** — overlaid RGB areas, gradient background, peak info
4. **`src/ui/adjustments.rs`** — custom slider rows, compact layout, color dots for HSL
5. **`src/ui/viewport.rs`** — status bar, mouse coord tracking, remove overlay text

## Non-Goals

- Icon font library (use Unicode symbols for now)
- Filmstrip / thumbnail strip
- Navigator mini-map
- Before/after toggle
- Custom window chrome / titlebar
- Presets panel

## Acceptance Criteria

- [ ] Dark theme applied consistently across all panels
- [ ] Toolbar shows icon+text buttons with hover effects
- [ ] Toolbar right-side shows current zoom percentage
- [ ] Histogram displays overlaid semi-transparent RGB channels
- [ ] Histogram has gradient background and peak info row
- [ ] Adjustment sliders show label | slider | value in compact rows
- [ ] HSL color rows show colored dot indicators
- [ ] Viewport has bottom status bar with dimensions, zoom, mouse coords
- [ ] No new crate dependencies added
- [ ] All Chinese text renders correctly (font loading still works)
