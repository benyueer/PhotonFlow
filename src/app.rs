use std::sync::{mpsc, Mutex};
use egui_dock::{DockState, TabViewer};
use crate::ui::{viewport, adjustments, histogram, toolbar, presets};
use crate::data::document::{Document, AdjustmentStack};
use crate::engine::image::ImageStore;
use crate::viewport::renderer::ViewportRenderer;

struct LoadedMessage {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

pub struct App {
    dock_state: DockState<String>,
    document: Option<Document>,
    viewport_panel: viewport::ViewportPanel,
    adjustments_panel: adjustments::AdjustmentsPanel,
    histogram_panel: histogram::HistogramPanel,
    presets_panel: presets::PresetsPanel,
    toolbar_panel: toolbar::ToolbarPanel,
    load_rx: Option<mpsc::Receiver<LoadedMessage>>,
    loading: bool,
    /// When true, viewport renders via GPU compute pipeline; when false, CPU fallback.
    use_gpu: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Load Chinese font
        let mut fonts = egui::FontDefinitions::default();
        let font_paths: &[&str] = if cfg!(target_os = "macos") {
            &[
                "/System/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/STHeiti Medium.ttc",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
            ]
        } else if cfg!(target_os = "windows") {
            &[
                "C:\\Windows\\Fonts\\simhei.ttf",
                "C:\\Windows\\Fonts\\msyh.ttc",
            ]
        } else {
            &[
                "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            ]
        };
        let mut loaded = false;
        for path in font_paths {
            if let Ok(data) = std::fs::read(path) {
                fonts.font_data.insert("ChineseFont".to_owned(), egui::FontData::from_owned(data).into());
                fonts.families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, "ChineseFont".to_owned());
                fonts.families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .push("ChineseFont".to_owned());
                loaded = true;
                break;
            }
        }
        if !loaded {
            tracing::warn!("Failed to load Chinese font from any known path");
        }
        cc.egui_ctx.set_fonts(fonts);
        // Custom Lightroom-style dark theme
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(egui::Color32::from_rgb(0xe0, 0xe0, 0xe0));
        visuals.panel_fill = egui::Color32::from_rgb(0x1a, 0x1a, 0x1a);
        visuals.window_fill = egui::Color32::from_rgb(0x23, 0x23, 0x23);
        visuals.faint_bg_color = egui::Color32::from_rgb(0x2a, 0x2a, 0x2a);
        visuals.extreme_bg_color = egui::Color32::from_rgb(0x15, 0x15, 0x15);
        visuals.window_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x3a, 0x3a, 0x3a));
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(0x23, 0x23, 0x23);
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x3a, 0x3a, 0x3a));
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(2);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(0x2a, 0x2a, 0x2a);
        visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x88, 0x88, 0x88));
        visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(2);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(0x3a, 0x3a, 0x3a);
        visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0xe0, 0xe0, 0xe0));
        visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x4a, 0x4a, 0x4a));
        visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(2);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(0x4a, 0x4a, 0x4a);
        visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0xff, 0xff, 0xff));
        visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x4a, 0x90, 0xd9));
        visuals.widgets.active.corner_radius = egui::CornerRadius::same(2);
        visuals.selection.bg_fill = egui::Color32::from_rgb(0x4a, 0x90, 0xd9);
        visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(0x6a, 0xb0, 0xf9));
        visuals.slider_trailing_fill = true;
        cc.egui_ctx.set_visuals(visuals);

        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = egui::Vec2::new(8.0, 4.0);
        style.spacing.button_padding = egui::Vec2::new(6.0, 4.0);
        style.spacing.indent = 16.0;
        style.spacing.interact_size.y = 20.0;
        cc.egui_ctx.set_style(style);

        let mut dock_state = DockState::new(vec!["视口".to_string()]);

        let [_main, right] = dock_state.main_surface_mut().split_left(
            egui_dock::NodeIndex::root(),
            0.7,
            vec!["调整".to_string(), "预设".to_string()],
        );
        let [_right, _bottom_right] = dock_state.main_surface_mut().split_below(
            right,
            0.7,
            vec!["直方图".to_string()],
        );

        let mut viewport_panel = viewport::ViewportPanel::new();

        // Initialize GPU resources for PaintCallback rendering
        if let Some(rs) = cc.wgpu_render_state.clone() {
            let device = &rs.device;
            let target_format = rs.target_format;

            // Create the ViewportRenderer and insert into callback_resources
            let renderer = ViewportRenderer::from_context(
                &crate::gpu::GpuContext {
                    device: device.clone(),
                    queue: rs.queue.clone(),
                },
                eframe::wgpu::TextureFormat::Rgba8Unorm,
            );

            // Create the render pipeline for the PaintCallback
            let render_res = crate::gpu::viewport_callback::ViewportCallback::create_render_resources(device, target_format);

            // Insert all resources into callback_resources
            {
                let mut guard = rs.renderer.write();
                guard.callback_resources.insert::<Mutex<ViewportRenderer>>(Mutex::new(renderer));
                guard.callback_resources.insert::<crate::gpu::viewport_callback::RenderPipelineResources>(render_res);
            }

            viewport_panel.set_render_state(rs);
            tracing::info!("GPU-Direct rendering initialized");
        }

        Self {
            dock_state,
            document: None,
            viewport_panel,
            adjustments_panel: adjustments::AdjustmentsPanel::new(),
            histogram_panel: histogram::HistogramPanel::new(),
            presets_panel: presets::PresetsPanel::new(),
            toolbar_panel: toolbar::ToolbarPanel::new(),
            load_rx: None,
            loading: false,
            use_gpu: true,
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Poll background image loading
        if let Some(rx) = &self.load_rx {
            if let Ok(msg) = rx.try_recv() {
                let store = ImageStore::from_rgba(msg.rgba, msg.width, msg.height);
                self.document = Some(Document::new(store));
                self.load_rx = None;
                self.loading = false;
            }
        }

        // Toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            let mut open = false;
            let mut save = false;
            let mut export = false;
            let zoom = self.viewport_panel.zoom_percent();
            self.toolbar_panel.show(ui, &mut open, &mut save, &mut export, zoom);

            if open && !self.loading {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Image", &[
                        "jpg", "jpeg", "png", "tiff", "tif", "webp",
                        "cr2", "nef", "arw", "dng", "orf", "raf", "rw2", "pef", "srw",
                    ])
                    .pick_file()
                {
                    let path_ext = path.extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let is_raw = matches!(
                        path_ext.as_str(),
                        "cr2" | "nef" | "arw" | "dng" | "orf" | "raf" | "rw2" | "pef" | "srw"
                    );
                    let (tx, rx) = mpsc::channel();
                    self.load_rx = Some(rx);
                    self.loading = true;
                    std::thread::spawn(move || {
                        let t0 = std::time::Instant::now();
                        let result = if is_raw {
                            match crate::engine::raw::load_raw(&path) {
                                Ok(raw) => Some((raw.data, raw.width as u32, raw.height as u32)),
                                Err(e) => {
                                    tracing::warn!("RAW load failed: {}", e);
                                    None
                                }
                            }
                        } else {
                            match image::open(&path) {
                                Ok(img) => {
                                    let rgba = img.to_rgba8();
                                    let (w, h) = (rgba.width(), rgba.height());
                                    Some((rgba.into_raw(), w, h))
                                }
                                Err(e) => {
                                    tracing::warn!("Image load failed: {}", e);
                                    None
                                }
                            }
                        };
                        if let Some((rgba, width, height)) = result {
                            tracing::info!(
                                "Image loaded: {}×{} ({} MB) in {:.1}s",
                                width, height,
                                rgba.len() / 1024 / 1024,
                                t0.elapsed().as_secs_f64()
                            );
                            let _ = tx.send(LoadedMessage { rgba, width, height });
                        } else {
                            tracing::warn!("Image load failed after {:.1}s", t0.elapsed().as_secs_f64());
                        }
                    });
                }
            }
        });

        // Toggle GPU/CPU with 'G' key
        ctx.input(|i| {
            if i.key_pressed(egui::Key::G) && !i.modifiers.any() {
                self.use_gpu = !self.use_gpu;
                tracing::info!("Render path: {}", if self.use_gpu { "GPU" } else { "CPU" });
            }
        });

        // Dock layout
        egui_dock::DockArea::new(&mut self.dock_state)
            .style(egui_dock::Style::from_egui(ctx.style().as_ref()))
            .show(ctx, &mut TabViewerImpl {
                document: &mut self.document,
                viewport_panel: &mut self.viewport_panel,
                adjustments_panel: &self.adjustments_panel,
                histogram_panel: &mut self.histogram_panel,
                presets_panel: &mut self.presets_panel,
                loading: self.loading,
                use_gpu: self.use_gpu,
            });
    }
}

struct TabViewerImpl<'a> {
    document: &'a mut Option<Document>,
    viewport_panel: &'a mut viewport::ViewportPanel,
    adjustments_panel: &'a adjustments::AdjustmentsPanel,
    histogram_panel: &'a mut histogram::HistogramPanel,
    presets_panel: &'a mut presets::PresetsPanel,
    loading: bool,
    use_gpu: bool,
}

impl<'a> TabViewer for TabViewerImpl<'a> {
    type Tab = String;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.as_str().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab.as_str() {
            "视口" => {
                let default_adj = AdjustmentStack::default();
                let adj = self.document.as_ref()
                    .map(|d| d.adjustment_stack())
                    .unwrap_or(&default_adj);
                self.viewport_panel.show(ui, self.document.as_ref(), adj, self.use_gpu);
            }
            "调整" => {
                if let Some(doc) = self.document {
                    self.adjustments_panel.show(ui, doc.adjustment_stack_mut());
                } else if self.loading {
                    ui.label("正在加载图片...");
                } else {
                    ui.label("打开图片开始编辑");
                }
            }
            "直方图" => {
                if let Some(doc) = self.document {
                    self.histogram_panel.show(ui, doc.image_data(), doc.width(), doc.height());
                } else if self.loading {
                    ui.label("正在加载图片...");
                } else {
                    ui.label("未加载图片");
                }
            }
            "预设" => {
                if let Some(doc) = self.document {
                    self.presets_panel.show(ui, doc.adjustment_stack_mut());
                } else {
                    ui.label("打开图片后可管理预设");
                }
            }
            _ => {}
        }
    }
}
