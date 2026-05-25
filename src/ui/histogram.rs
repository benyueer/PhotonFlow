use egui::Ui;

pub struct HistogramPanel {
    cached_hist_r: [u32; 256],
    cached_hist_g: [u32; 256],
    cached_hist_b: [u32; 256],
    last_data_ptr: usize,
}

impl HistogramPanel {
    pub fn new() -> Self {
        Self {
            cached_hist_r: [0; 256],
            cached_hist_g: [0; 256],
            cached_hist_b: [0; 256],
            last_data_ptr: 0,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, image_data: &[u8], _width: u32, _height: u32) {
        ui.heading("直方图");

        if image_data.is_empty() {
            ui.label("未加载图片");
            return;
        }

        let data_ptr = image_data.as_ptr() as usize;
        if self.last_data_ptr != data_ptr {
            self.cached_hist_r = [0; 256];
            self.cached_hist_g = [0; 256];
            self.cached_hist_b = [0; 256];
            for chunk in image_data.chunks_exact(4) {
                self.cached_hist_r[chunk[0] as usize] += 1;
                self.cached_hist_g[chunk[1] as usize] += 1;
                self.cached_hist_b[chunk[2] as usize] += 1;
            }
            self.last_data_ptr = data_ptr;
        }

        let max_val = self.cached_hist_r.iter()
            .chain(self.cached_hist_g.iter())
            .chain(self.cached_hist_b.iter())
            .max().copied().unwrap_or(1);

        let (response, painter) = ui.allocate_painter(egui::vec2(256.0, 100.0), egui::Sense::hover());
        let rect = response.rect;

        for i in 0..256 {
            let x = rect.left() + (i as f32 / 255.0) * rect.width();
            let h_r = (self.cached_hist_r[i] as f32 / max_val as f32) * rect.height();
            let h_g = (self.cached_hist_g[i] as f32 / max_val as f32) * rect.height();
            let h_b = (self.cached_hist_b[i] as f32 / max_val as f32) * rect.height();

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
