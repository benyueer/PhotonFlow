use egui::{Ui, Color32, Rect, Pos2, Stroke};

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
            let v = (0x1a as f32 * (1.0 - t) + 0x25 as f32 * t) as u8;
            let y_pos = rect.bottom() - (y as f32);
            painter.line_segment(
                [Pos2::new(rect.left(), y_pos), Pos2::new(rect.right(), y_pos)],
                Stroke::new(1.0, Color32::from_rgb(v, v, v)),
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
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3a, 0x3a)), egui::StrokeKind::Outside);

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
