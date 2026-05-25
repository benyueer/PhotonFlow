use egui::Ui;

pub struct HistogramPanel;

impl HistogramPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, image_data: &[u8], _width: u32, _height: u32) {
        ui.heading("Histogram");

        if image_data.is_empty() {
            ui.label("No image loaded");
            return;
        }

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
        let (response, painter) = ui.allocate_painter(egui::vec2(256.0, 100.0), egui::Sense::hover());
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
