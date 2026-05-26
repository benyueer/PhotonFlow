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
