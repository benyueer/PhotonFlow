use egui::{TextureHandle, Rect, Pos2, Vec2, Color32, Sense, Mesh};
use crate::data::document::{Document, AdjustmentStack};
use crate::engine::adjustments::{apply_adjustments, adjustment_hash};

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

impl ViewportPanel {
    pub fn new() -> Self {
        Self {
            original_texture: None,
            processed_texture: None,
            last_data_ptr: 0,
            last_adj_hash: 0,
            zoom: 1.0,
            pan: Vec2::ZERO,
            dragging: false,
            mouse_img_pos: None,
        }
    }

    pub fn zoom_percent(&self) -> f32 {
        self.zoom * 100.0
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        document: Option<&Document>,
        adj_stack: &AdjustmentStack,
    ) {
        let Some(doc) = document else {
            ui.centered_and_justified(|ui| {
                ui.label("打开图片开始编辑");
            });
            return;
        };

        let data = doc.image_data();
        let data_ptr = data.as_ptr() as usize;
        let adj_hash = adjustment_hash(adj_stack);

        // Load original texture on new image
        if self.last_data_ptr != data_ptr || self.original_texture.is_none() {
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [doc.width() as usize, doc.height() as usize],
                data,
            );
            let texture = ui.ctx().load_texture(
                "viewport_original",
                color_image,
                egui::TextureOptions::LINEAR,
            );
            self.original_texture = Some(texture);
            self.processed_texture = None;
            self.last_data_ptr = data_ptr;
            self.last_adj_hash = 0;
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }

        // Recompute processed image when adjustments change
        if self.last_adj_hash != adj_hash || self.processed_texture.is_none() {
            let processed = apply_adjustments(data, doc.width(), doc.height(), adj_stack);
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [doc.width() as usize, doc.height() as usize],
                &processed,
            );
            let texture = ui.ctx().load_texture(
                "viewport_processed",
                color_image,
                egui::TextureOptions::LINEAR,
            );
            self.processed_texture = Some(texture);
            self.last_adj_hash = adj_hash;
        }

        let texture = self.processed_texture.as_ref().unwrap();
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::drag());
        let view_rect = response.rect;
        let img_size = texture.size_vec2();

        // Zoom to fit on first display or new image
        if self.zoom == 1.0 && self.pan == Vec2::ZERO {
            let fit_scale = (view_rect.width() / img_size.x)
                .min(view_rect.height() / img_size.y)
                .min(1.0);
            self.zoom = fit_scale;
            self.pan = Vec2::new(
                (view_rect.width() - img_size.x * self.zoom) * 0.5,
                (view_rect.height() - img_size.y * self.zoom) * 0.5,
            );
        }

        // Scroll to zoom (centered on cursor)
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
        if response.drag_started() {
            self.dragging = true;
        }
        if response.dragged() && self.dragging {
            self.pan += response.drag_delta();
        }
        if response.drag_stopped() {
            self.dragging = false;
        }

        // Double-click to fit
        if response.double_clicked() {
            let fit_scale = (view_rect.width() / img_size.x)
                .min(view_rect.height() / img_size.y)
                .min(1.0);
            self.zoom = fit_scale;
            self.pan = Vec2::new(
                (view_rect.width() - img_size.x * self.zoom) * 0.5,
                (view_rect.height() - img_size.y * self.zoom) * 0.5,
            );
        }

        // Image rect in screen coordinates
        let img_rect = Rect::from_min_size(
            Pos2::new(view_rect.min.x + self.pan.x, view_rect.min.y + self.pan.y),
            img_size * self.zoom,
        );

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

        // Compute UV rect (which part of the image is visible)
        let uv_min = Vec2::new(
            ((view_rect.min.x - img_rect.min.x) / self.zoom / img_size.x).max(0.0),
            ((view_rect.min.y - img_rect.min.y) / self.zoom / img_size.y).max(0.0),
        );
        let uv_max = Vec2::new(
            ((view_rect.max.x - img_rect.min.x) / self.zoom / img_size.x).min(1.0),
            ((view_rect.max.y - img_rect.min.y) / self.zoom / img_size.y).min(1.0),
        );

        if uv_min.x < uv_max.x && uv_min.y < uv_max.y {
            let screen_min = Pos2::new(
                img_rect.min.x.max(view_rect.min.x),
                img_rect.min.y.max(view_rect.min.y),
            );
            let screen_max = Pos2::new(
                img_rect.max.x.min(view_rect.max.x),
                img_rect.max.y.min(view_rect.max.y),
            );

            let mut mesh = Mesh::default();
            mesh.texture_id = texture.id();
            mesh.add_rect_with_uv(
                Rect::from_min_max(screen_min, screen_max),
                Rect::from_min_max(
                    Pos2::new(uv_min.x, uv_min.y),
                    Pos2::new(uv_max.x, uv_max.y),
                ),
                Color32::WHITE,
            );
            painter.add(egui::Shape::mesh(mesh));
        }

        // Bottom status bar
        egui::TopBottomPanel::bottom("viewport_status").show_inside(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                // Image dimensions
                ui.label(
                    egui::RichText::new(format!("{}×{}", doc.width(), doc.height()))
                        .size(11.0)
                        .color(Color32::from_rgb(0x88, 0x88, 0x88))
                );
                ui.separator();
                // Zoom
                ui.label(
                    egui::RichText::new(format!("缩放: {:.0}%", self.zoom * 100.0))
                        .size(11.0)
                        .color(Color32::from_rgb(0x88, 0x88, 0x88))
                );
                ui.separator();
                // Mouse coords
                if let Some((x, y)) = self.mouse_img_pos {
                    ui.label(
                        egui::RichText::new(format!("({}, {})", x, y))
                            .size(11.0)
                            .color(Color32::from_rgb(0x88, 0x88, 0x88))
                    );
                }
            });
        });
    }
}
