use egui::Ui;

pub struct ViewportPanel;

impl ViewportPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui) {
        ui.heading("Viewport");
        ui.label("Image will be displayed here");
        // TODO: Integrate with wgpu renderer
    }
}
