use egui::Ui;
use crate::data::document::AdjustmentStack;

pub struct AdjustmentsPanel;

impl AdjustmentsPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, stack: &mut AdjustmentStack) {
        ui.heading("调整");

        // White Balance
        ui.collapsing("白平衡", |ui| {
            let wb = stack.white_balance.get_or_insert(Default::default());
            ui.add(egui::Slider::new(&mut wb.temperature, -100.0..=100.0).text("色温"));
            ui.add(egui::Slider::new(&mut wb.tint, -100.0..=100.0).text("色调"));
        });

        // Exposure
        ui.collapsing("曝光", |ui| {
            let exp = stack.exposure.get_or_insert(Default::default());
            ui.add(egui::Slider::new(&mut exp.exposure, -5.0..=5.0).text("曝光"));
            ui.add(egui::Slider::new(&mut exp.contrast, -100.0..=100.0).text("对比度"));
            ui.add(egui::Slider::new(&mut exp.highlights, -100.0..=100.0).text("高光"));
            ui.add(egui::Slider::new(&mut exp.shadows, -100.0..=100.0).text("阴影"));
            ui.add(egui::Slider::new(&mut exp.whites, -100.0..=100.0).text("白色"));
            ui.add(egui::Slider::new(&mut exp.blacks, -100.0..=100.0).text("黑色"));
        });

        // HSL
        ui.collapsing("色相/饱和度/明度", |ui| {
            let hsl = stack.hsl.get_or_insert(Default::default());
            let labels = ["红", "橙", "黄", "绿", "青", "蓝", "紫", "品红"];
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
