use egui::Ui;

pub struct ToolbarPanel;

impl ToolbarPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, on_open: &mut bool, on_save: &mut bool, on_export: &mut bool) {
        ui.horizontal(|ui| {
            if ui.button("打开").clicked() {
                *on_open = true;
            }
            if ui.button("保存").clicked() {
                *on_save = true;
            }
            if ui.button("导出").clicked() {
                *on_export = true;
            }
            ui.separator();
            if ui.button("撤销").clicked() {
                // TODO: Trigger undo
            }
            if ui.button("重做").clicked() {
                // TODO: Trigger redo
            }
        });
    }
}
