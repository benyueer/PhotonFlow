use std::sync::mpsc;
use egui_dock::{DockState, TabViewer};
use crate::ui::{viewport, adjustments, histogram, toolbar};
use crate::data::document::{Document, AdjustmentStack};
use crate::engine::image::ImageStore;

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
    toolbar_panel: toolbar::ToolbarPanel,
    load_rx: Option<mpsc::Receiver<LoadedMessage>>,
    loading: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Load Chinese font
        let mut fonts = egui::FontDefinitions::default();
        if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\simhei.ttf") {
            fonts.font_data.insert("SimHei".to_owned(), egui::FontData::from_owned(data).into());
            fonts.families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "SimHei".to_owned());
            fonts.families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("SimHei".to_owned());
        }
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let mut dock_state = DockState::new(vec!["视口".to_string()]);

        let [_main, right] = dock_state.main_surface_mut().split_left(
            egui_dock::NodeIndex::root(),
            0.7,
            vec!["调整".to_string()],
        );
        let [_right, _bottom_right] = dock_state.main_surface_mut().split_below(
            right,
            0.7,
            vec!["直方图".to_string()],
        );

        Self {
            dock_state,
            document: None,
            viewport_panel: viewport::ViewportPanel::new(),
            adjustments_panel: adjustments::AdjustmentsPanel::new(),
            histogram_panel: histogram::HistogramPanel::new(),
            toolbar_panel: toolbar::ToolbarPanel::new(),
            load_rx: None,
            loading: false,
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
            self.toolbar_panel.show(ui, &mut open, &mut save, &mut export);

            if open && !self.loading {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    let (tx, rx) = mpsc::channel();
                    self.load_rx = Some(rx);
                    self.loading = true;
                    std::thread::spawn(move || {
                        if let Ok(img) = image::open(&path) {
                            let rgba = img.to_rgba8();
                            let width = rgba.width();
                            let height = rgba.height();
                            let _ = tx.send(LoadedMessage {
                                rgba: rgba.into_raw(),
                                width,
                                height,
                            });
                        }
                    });
                }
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
                loading: self.loading,
            });
    }
}

struct TabViewerImpl<'a> {
    document: &'a mut Option<Document>,
    viewport_panel: &'a mut viewport::ViewportPanel,
    adjustments_panel: &'a adjustments::AdjustmentsPanel,
    histogram_panel: &'a mut histogram::HistogramPanel,
    loading: bool,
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
                self.viewport_panel.show(ui, self.document.as_ref(), adj);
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
            _ => {}
        }
    }
}
