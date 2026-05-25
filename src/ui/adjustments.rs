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
