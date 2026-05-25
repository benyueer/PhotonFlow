use egui::Ui;

pub struct ToolbarPanel;

impl ToolbarPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, on_open: &mut bool, on_save: &mut bool, on_export: &mut bool) {
        ui.horizontal(|ui| {
            if ui.button("Open").clicked() {
                *on_open = true;
            }
            if ui.button("Save").clicked() {
                *on_save = true;
            }
            if ui.button("Export").clicked() {
                *on_export = true;
            }
            ui.separator();
            if ui.button("Undo").clicked() {
                // TODO: Trigger undo
            }
            if ui.button("Redo").clicked() {
                // TODO: Trigger redo
            }
        });
    }
}
