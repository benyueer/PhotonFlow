use egui::Ui;
use crate::data::preset::Preset;
use crate::data::document::AdjustmentStack;

pub struct PresetsPanel {
    presets: Vec<Preset>,
    new_preset_name: String,
    last_refresh: std::time::Instant,
}

impl PresetsPanel {
    pub fn new() -> Self {
        Self {
            presets: Preset::list_presets(),
            new_preset_name: String::new(),
            last_refresh: std::time::Instant::now(),
        }
    }

    pub fn show(&mut self, ui: &mut Ui, stack: &mut AdjustmentStack) {
        // Refresh preset list every 2 seconds
        if self.last_refresh.elapsed() > std::time::Duration::from_secs(2) {
            self.presets = Preset::list_presets();
            self.last_refresh = std::time::Instant::now();
        }

        // Save current as preset
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("名称").size(12.0));
            ui.add(egui::TextEdit::singleline(&mut self.new_preset_name).desired_width(120.0));
            if ui.button("保存预设").clicked() && !self.new_preset_name.is_empty() {
                let preset = Preset::from_current(&self.new_preset_name, stack);
                let path = Preset::presets_dir().join(format!("{}.preset", &self.new_preset_name));
                if let Err(e) = preset.save_to_file(&path) {
                    tracing::warn!("保存预设失败: {}", e);
                }
                self.new_preset_name.clear();
                self.presets = Preset::list_presets();
            }
        });

        ui.separator();

        // List presets
        if self.presets.is_empty() {
            ui.label(egui::RichText::new("没有已保存的预设").size(12.0).color(egui::Color32::from_rgb(0x88, 0x88, 0x88)));
        }

        let mut to_delete = None;
        let mut to_apply = None;

        for preset in &self.presets {
            ui.horizontal(|ui| {
                if ui.selectable_label(false, &preset.name).clicked() {
                    to_apply = Some(preset.clone());
                }
                if ui.small_button("\u{00d7}").on_hover_text("删除").clicked() {
                    to_delete = Some(preset.name.clone());
                }
            });
        }

        // Apply selected preset
        if let Some(preset) = to_apply {
            *stack = preset.adjustments;
        }

        // Delete selected preset
        if let Some(name) = to_delete {
            if Preset::delete_file(&name).is_ok() {
                self.presets = Preset::list_presets();
            }
        }
    }
}
