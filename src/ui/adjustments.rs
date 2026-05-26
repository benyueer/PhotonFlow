use egui::{Ui, Color32};
use std::ops::RangeInclusive;
use crate::data::document::{AdjustmentStack, Lut3D};

pub struct AdjustmentsPanel;

impl AdjustmentsPanel {
    pub fn new() -> Self { Self }

    pub fn show(&self, ui: &mut Ui, stack: &mut AdjustmentStack) {
        // White Balance
        ui.collapsing(egui::RichText::new("白平衡").strong(), |ui| {
            let wb = stack.white_balance.get_or_insert(Default::default());
            let i1 = slider_row(ui, "色温", &mut wb.temperature, -100.0..=100.0, Format::Int);
            let i2 = slider_row(ui, "色调", &mut wb.tint, -100.0..=100.0, Format::Int);
            // Revert to None only on the very first frame (no interaction yet, all zeros)
            if !i1 && !i2 && wb.temperature == 0.0 && wb.tint == 0.0 {
                stack.white_balance = None;
            }
        });

        ui.add_space(8.0);

        // Exposure
        ui.collapsing(egui::RichText::new("曝光").strong(), |ui| {
            let exp = stack.exposure.get_or_insert(Default::default());
            let i1 = slider_row(ui, "曝光", &mut exp.exposure, -5.0..=5.0, Format::OneDecimal);
            let i2 = slider_row(ui, "对比度", &mut exp.contrast, -100.0..=100.0, Format::Int);
            let i3 = slider_row(ui, "高光", &mut exp.highlights, -100.0..=100.0, Format::Int);
            let i4 = slider_row(ui, "阴影", &mut exp.shadows, -100.0..=100.0, Format::Int);
            let i5 = slider_row(ui, "白色", &mut exp.whites, -100.0..=100.0, Format::Int);
            let i6 = slider_row(ui, "黑色", &mut exp.blacks, -100.0..=100.0, Format::Int);
            if !i1 && !i2 && !i3 && !i4 && !i5 && !i6
                && exp.exposure == 0.0 && exp.contrast == 0.0
                && exp.highlights == 0.0 && exp.shadows == 0.0
                && exp.whites == 0.0 && exp.blacks == 0.0
            {
                stack.exposure = None;
            }
        });

        ui.add_space(8.0);

        // HSL
        ui.collapsing(egui::RichText::new("色相/饱和度/明度").strong(), |ui| {
            let hsl = stack.hsl.get_or_insert(Default::default());
            let mut any_interact = false;
            let colors = [
                Color32::from_rgb(220, 60, 60),   // 红
                Color32::from_rgb(220, 140, 40),   // 橙
                Color32::from_rgb(220, 220, 40),   // 黄
                Color32::from_rgb(60, 200, 60),    // 绿
                Color32::from_rgb(40, 200, 200),   // 青
                Color32::from_rgb(60, 80, 220),    // 蓝
                Color32::from_rgb(160, 60, 220),   // 紫
                Color32::from_rgb(220, 60, 180),   // 品红
            ];
            let labels = ["红", "橙", "黄", "绿", "青", "蓝", "紫", "品红"];
            for (i, (label, color)) in labels.iter().zip(colors.iter()).enumerate() {
                // H row with color dot
                ui.horizontal(|ui| {
                    let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 4.0, *color);
                    ui.add_space(4.0);

                    ui.label(egui::RichText::new(*label).size(12.0));
                    let r = ui.add(
                        egui::Slider::new(&mut hsl.hue[i], -180.0..=180.0)
                            .show_value(false)
                    );
                    any_interact = any_interact || r.changed();
                    ui.label(egui::RichText::new(format!("{:>5.0}", hsl.hue[i])).size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                });
                // S row
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("S").size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                    let r = ui.add(
                        egui::Slider::new(&mut hsl.saturation[i], -100.0..=100.0)
                            .show_value(false)
                    );
                    any_interact = any_interact || r.changed();
                    ui.label(egui::RichText::new(format!("{:>5.0}", hsl.saturation[i])).size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                });
                // L row
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("L").size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                    let r = ui.add(
                        egui::Slider::new(&mut hsl.luminance[i], -100.0..=100.0)
                            .show_value(false)
                    );
                    any_interact = any_interact || r.changed();
                    ui.label(egui::RichText::new(format!("{:>5.0}", hsl.luminance[i])).size(11.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
                });
                ui.add_space(2.0);
            }
            if !any_interact {
                let all_zero = hsl.hue.iter().all(|&v| v == 0.0)
                    && hsl.saturation.iter().all(|&v| v == 0.0)
                    && hsl.luminance.iter().all(|&v| v == 0.0);
                if all_zero { stack.hsl = None; }
            }
        });

        ui.add_space(8.0);

        // Color Grading
        ui.collapsing(egui::RichText::new("色彩分级").strong(), |ui| {
            let cg = stack.color_grading.get_or_insert(Default::default());

            ui.label(egui::RichText::new("阴影").size(12.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
            let i1 = slider_row(ui, "色相", &mut cg.shadows_hue, 0.0..=360.0, Format::Int);
            let i2 = slider_row(ui, "饱和度", &mut cg.shadows_saturation, 0.0..=100.0, Format::Int);

            ui.add_space(4.0);
            ui.label(egui::RichText::new("中间调").size(12.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
            let i3 = slider_row(ui, "色相", &mut cg.midtones_hue, 0.0..=360.0, Format::Int);
            let i4 = slider_row(ui, "饱和度", &mut cg.midtones_saturation, 0.0..=100.0, Format::Int);

            ui.add_space(4.0);
            ui.label(egui::RichText::new("高光").size(12.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
            let i5 = slider_row(ui, "色相", &mut cg.highlights_hue, 0.0..=360.0, Format::Int);
            let i6 = slider_row(ui, "饱和度", &mut cg.highlights_saturation, 0.0..=100.0, Format::Int);

            ui.add_space(4.0);
            let i7 = slider_row(ui, "平衡", &mut cg.balance, -100.0..=100.0, Format::Int);
            let any_interact = i1 || i2 || i3 || i4 || i5 || i6 || i7;
            let all_zero = cg.shadows_hue == 0.0 && cg.shadows_saturation == 0.0
                && cg.midtones_hue == 0.0 && cg.midtones_saturation == 0.0
                && cg.highlights_hue == 0.0 && cg.highlights_saturation == 0.0
                && cg.balance == 0.0;
            if !any_interact && all_zero { stack.color_grading = None; }
        });

        ui.add_space(8.0);

        // Vignette
        ui.collapsing(egui::RichText::new("暗角").strong(), |ui| {
            let v = stack.vignette.get_or_insert(Default::default());
            let i1 = slider_row(ui, "数量", &mut v.amount, -100.0..=100.0, Format::Int);
            let i2 = slider_row(ui, "中点", &mut v.midpoint, 0.0..=100.0, Format::Int);
            let i3 = slider_row(ui, "圆度", &mut v.roundness, -100.0..=100.0, Format::Int);
            let i4 = slider_row(ui, "羽化", &mut v.feather, 0.0..=100.0, Format::Int);
            if !i1 && !i2 && !i3 && !i4 && v.amount == 0.0 && v.midpoint == 0.0 && v.roundness == 0.0 && v.feather == 0.0 {
                stack.vignette = None;
            }
        });

        ui.add_space(8.0);

        // Grain
        ui.collapsing(egui::RichText::new("颗粒").strong(), |ui| {
            let g = stack.grain.get_or_insert(Default::default());
            let i1 = slider_row(ui, "数量", &mut g.amount, 0.0..=100.0, Format::Int);
            let i2 = slider_row(ui, "大小", &mut g.size, 0.0..=100.0, Format::Int);
            let i3 = slider_row(ui, "粗糙度", &mut g.roughness, 0.0..=100.0, Format::Int);
            if !i1 && !i2 && !i3 && g.amount == 0.0 && g.size == 0.0 && g.roughness == 0.0 {
                stack.grain = None;
            }
        });

        ui.add_space(8.0);

        // Sharpen
        ui.collapsing(egui::RichText::new("锐化").strong(), |ui| {
            let s = stack.sharpen.get_or_insert(Default::default());
            let i1 = slider_row(ui, "数量", &mut s.amount, 0.0..=150.0, Format::Int);
            let i2 = slider_row(ui, "半径", &mut s.radius, 0.1..=3.0, Format::OneDecimal);
            let i3 = slider_row(ui, "细节", &mut s.detail, 0.0..=100.0, Format::Int);
            if !i1 && !i2 && !i3 && s.amount == 0.0 && s.radius == 0.1 && s.detail == 0.0 {
                stack.sharpen = None;
            }
        });

        ui.add_space(8.0);

        // Denoise
        ui.collapsing(egui::RichText::new("降噪").strong(), |ui| {
            let d = stack.denoise.get_or_insert(Default::default());
            let i1 = slider_row(ui, "明度", &mut d.luminance, 0.0..=100.0, Format::Int);
            let i2 = slider_row(ui, "色彩", &mut d.color, 0.0..=100.0, Format::Int);
            let i3 = slider_row(ui, "细节", &mut d.detail, 0.0..=100.0, Format::Int);
            if !i1 && !i2 && !i3 && d.luminance == 0.0 && d.color == 0.0 && d.detail == 0.0 {
                stack.denoise = None;
            }
        });

        ui.add_space(8.0);

        // LUT
        ui.collapsing(egui::RichText::new("LUT").strong(), |ui| {
            let lut = stack.lut.get_or_insert(Default::default());

            // Show load button or loaded filename
            ui.horizontal(|ui| {
                if ui.button("加载 LUT 文件").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("LUT", &["cube"])
                        .pick_file()
                    {
                        match Lut3D::load_cube(&path) {
                            Ok(lut_data) => {
                                lut.path = Some(path.to_string_lossy().to_string());
                                lut.lut_data = Some(lut_data);
                            }
                            Err(e) => {
                                eprintln!("Failed to load LUT: {}", e);
                            }
                        }
                    }
                }

                if let Some(ref path) = lut.path {
                    let filename = std::path::Path::new(path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.clone());
                    ui.label(
                        egui::RichText::new(filename)
                            .size(11.0)
                            .color(Color32::from_rgb(0x88, 0x88, 0x88)),
                    );
                }
            });

            slider_row(ui, "强度", &mut lut.intensity, 0.0..=100.0, Format::Int);
        });
    }
}

enum Format {
    Int,
    OneDecimal,
}

fn slider_row(ui: &mut Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>, format: Format) -> bool {
    let mut interacted = false;
    ui.horizontal(|ui| {
        // Fixed-width label, right-aligned
        ui.allocate_ui_with_layout(
            egui::vec2(60.0, ui.spacing().interact_size.y),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.label(egui::RichText::new(label).size(12.0).color(Color32::from_rgb(0x88, 0x88, 0x88)));
            },
        );

        // Slider fills remaining space
        let resp = ui.add(
            egui::Slider::new(value, range)
                .show_value(false)
        );
        interacted = resp.changed();

        // Fixed-width value display
        let val_text = match format {
            Format::Int => format!("{:>4}", *value as i32),
            Format::OneDecimal => format!("{:>5.1}", value),
        };
        ui.label(egui::RichText::new(val_text).size(12.0));
    });
    interacted
}
