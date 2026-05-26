use std::sync::Mutex;
use egui::{Rect, Pos2, Vec2, Color32, Sense};
use crate::data::document::{Document, AdjustmentStack};
use crate::engine::adjustments::adjustment_hash;
use crate::viewport::renderer::ViewportRenderer;
use crate::gpu::viewport_callback::ViewportCallback;

pub struct ViewportPanel {
    render_state: Option<eframe::egui_wgpu::RenderState>,
    last_data_ptr: usize,
    last_adj_hash: u64,
    zoom: f32,
    pan: Vec2,
    dragging: bool,
    mouse_img_pos: Option<(u32, u32)>,
    image_loaded: bool,
}

impl ViewportPanel {
    pub fn new() -> Self {
        Self {
            render_state: None,
            last_data_ptr: 0,
            last_adj_hash: 0,
            zoom: 1.0,
            pan: Vec2::ZERO,
            dragging: false,
            mouse_img_pos: None,
            image_loaded: false,
        }
    }

    pub fn set_render_state(&mut self, rs: eframe::egui_wgpu::RenderState) {
        self.render_state = Some(rs);
    }

    pub fn zoom_percent(&self) -> f32 {
        self.zoom * 100.0
    }

    fn with_renderer<F, R>(&self, f: F) -> Option<R>
    where
        F: FnOnce(&mut ViewportRenderer) -> R,
    {
        let rs = self.render_state.as_ref()?;
        let mut guard = rs.renderer.write();
        let mutex = guard.callback_resources.get_mut::<Mutex<ViewportRenderer>>()?;
        let mut renderer = mutex.lock().ok()?;
        Some(f(&mut renderer))
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: Option<&Document>,
        adj_stack: &AdjustmentStack,
        _use_gpu: bool,
    ) {
        let Some(doc) = document else {
            ui.centered_and_justified(|ui| {
                ui.label("打开图片开始编辑");
            });
            return;
        };

        if self.render_state.is_none() {
            ui.label("GPU not initialized");
            return;
        }

        let data = doc.image_data();
        let data_ptr = data.as_ptr() as usize;

        // Upload source image to GPU (once per image load)
        if self.last_data_ptr != data_ptr || !self.image_loaded {
            self.with_renderer(|r| {
                r.upload_source_image(data, doc.width(), doc.height());
            });
            self.last_data_ptr = data_ptr;
            self.last_adj_hash = 0;
            self.image_loaded = true;
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }

        // Update adjustment stack when it changes
        let combined_hash = adjustment_hash(adj_stack);
        if self.last_adj_hash != combined_hash {
            self.last_adj_hash = combined_hash;
            let stack = adj_stack.clone();
            self.with_renderer(|r| {
                r.set_stack(stack);
            });
        }

        // Allocate space for the viewport
        let (response, _painter) = ui.allocate_painter(ui.available_size(), Sense::drag());
        let view_rect = response.rect;
        let img_w = doc.width() as f32;
        let img_h = doc.height() as f32;

        // Zoom to fit on first display
        if self.zoom == 1.0 && self.pan == Vec2::ZERO {
            let fit_scale = (view_rect.width() / img_w)
                .min(view_rect.height() / img_h)
                .min(1.0);
            self.zoom = fit_scale;
            self.pan = Vec2::new(
                (view_rect.width() - img_w * self.zoom) * 0.5,
                (view_rect.height() - img_h * self.zoom) * 0.5,
            );
        }

        // Scroll to zoom
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll != 0.0 && response.hovered() {
            let mouse_pos = ui.input(|i| i.pointer.latest_pos().unwrap_or(view_rect.center()));
            let img_before = (mouse_pos - response.rect.min - self.pan) / self.zoom;
            let factor = (scroll * 0.005).exp();
            self.zoom = (self.zoom * factor).clamp(0.01, 100.0);
            let img_after = (mouse_pos - response.rect.min - self.pan) / self.zoom;
            self.pan += (img_after - img_before) * self.zoom;
        }

        // Drag to pan
        if response.drag_started() { self.dragging = true; }
        if response.dragged() && self.dragging { self.pan += response.drag_delta(); }
        if response.drag_stopped() { self.dragging = false; }

        // Double-click to fit
        if response.double_clicked() {
            let fit_scale = (view_rect.width() / img_w)
                .min(view_rect.height() / img_h)
                .min(1.0);
            self.zoom = fit_scale;
            self.pan = Vec2::new(
                (view_rect.width() - img_w * self.zoom) * 0.5,
                (view_rect.height() - img_h * self.zoom) * 0.5,
            );
        }

        // Image rect in screen coordinates (with zoom/pan)
        let img_screen_rect = Rect::from_min_size(
            Pos2::new(view_rect.min.x + self.pan.x, view_rect.min.y + self.pan.y),
            Vec2::new(img_w, img_h) * self.zoom,
        );

        // Track mouse position in image space
        self.mouse_img_pos = None;
        if let Some(pointer_pos) = ui.input(|i| i.pointer.latest_pos()) {
            if response.hovered() {
                let ix = (pointer_pos.x - img_screen_rect.min.x) / self.zoom;
                let iy = (pointer_pos.y - img_screen_rect.min.y) / self.zoom;
                if ix >= 0.0 && iy >= 0.0 && ix < img_w && iy < img_h {
                    self.mouse_img_pos = Some((ix as u32, iy as u32));
                }
            }
        }

        // Emit PaintCallback for GPU-direct rendering
        // Clip image rect to viewport and compute UV rect for visible portion
        let clipped = img_screen_rect.intersect(view_rect);
        if clipped.is_positive() {
            let uv_min_x = ((clipped.min.x - img_screen_rect.min.x) / (img_screen_rect.width())).max(0.0);
            let uv_min_y = ((clipped.min.y - img_screen_rect.min.y) / (img_screen_rect.height())).max(0.0);
            let uv_max_x = ((clipped.max.x - img_screen_rect.min.x) / (img_screen_rect.width())).min(1.0);
            let uv_max_y = ((clipped.max.y - img_screen_rect.min.y) / (img_screen_rect.height())).min(1.0);
            let callback = eframe::egui_wgpu::Callback::new_paint_callback(
                clipped,
                ViewportCallback::new(clipped, [uv_min_x, uv_min_y, uv_max_x, uv_max_y]),
            );
            ui.painter().add(egui::Shape::Callback(callback));
        }

        // Bottom status bar
        egui::TopBottomPanel::bottom("viewport_status").show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.label(egui::RichText::new("[GPU-Direct]").size(11.0).color(Color32::from_rgb(0x4a, 0xd9, 0x4a)));
                ui.separator();
                ui.label(egui::RichText::new(format!("{}×{}", doc.width(), doc.height())).size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                ui.separator();
                ui.label(egui::RichText::new(format!("缩放: {:.0}%", self.zoom * 100.0)).size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                ui.separator();
                if let Some((x, y)) = self.mouse_img_pos {
                    ui.label(egui::RichText::new(format!("({}, {})", x, y)).size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                }
            });
        });
    }
}
