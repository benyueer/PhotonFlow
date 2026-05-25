use egui_dock::{DockState, TabViewer};
use crate::ui::{viewport, adjustments, histogram, toolbar};
use crate::data::document::Document;
use crate::engine::image::ImageStore;

pub struct App {
    dock_state: DockState<String>,
    document: Option<Document>,
    viewport_panel: viewport::ViewportPanel,
    adjustments_panel: adjustments::AdjustmentsPanel,
    histogram_panel: histogram::HistogramPanel,
    toolbar_panel: toolbar::ToolbarPanel,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Set dark theme
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let mut dock_state = DockState::new(vec!["Viewport".to_string()]);

        // Create initial layout
        let [_main, right] = dock_state.main_surface_mut().split_left(
            egui_dock::NodeIndex::root(),
            0.7,
            vec!["Adjustments".to_string()],
        );
        let [_right, _bottom_right] = dock_state.main_surface_mut().split_below(
            right,
            0.7,
            vec!["Histogram".to_string()],
        );

        Self {
            dock_state,
            document: None,
            viewport_panel: viewport::ViewportPanel::new(),
            adjustments_panel: adjustments::AdjustmentsPanel::new(),
            histogram_panel: histogram::HistogramPanel::new(),
            toolbar_panel: toolbar::ToolbarPanel::new(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            let mut open = false;
            let mut save = false;
            let mut export = false;
            self.toolbar_panel.show(ui, &mut open, &mut save, &mut export);

            if open {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    if let Ok(store) = ImageStore::load_from_path(&path) {
                        self.document = Some(Document::new(store));
                    }
                }
            }
        });

        // Dock layout
        egui_dock::DockArea::new(&mut self.dock_state)
            .style(egui_dock::Style::from_egui(ctx.style().as_ref()))
            .show(ctx, &mut TabViewerImpl {
                document: &mut self.document,
                viewport_panel: &self.viewport_panel,
                adjustments_panel: &self.adjustments_panel,
                histogram_panel: &self.histogram_panel,
            });
    }
}

struct TabViewerImpl<'a> {
    document: &'a mut Option<Document>,
    viewport_panel: &'a viewport::ViewportPanel,
    adjustments_panel: &'a adjustments::AdjustmentsPanel,
    histogram_panel: &'a histogram::HistogramPanel,
}

impl<'a> TabViewer for TabViewerImpl<'a> {
    type Tab = String;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.as_str().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab.as_str() {
            "Viewport" => {
                self.viewport_panel.show(ui);
            }
            "Adjustments" => {
                if let Some(doc) = self.document {
                    self.adjustments_panel.show(ui, doc.adjustment_stack_mut());
                } else {
                    ui.label("Open an image to start editing");
                }
            }
            "Histogram" => {
                if let Some(doc) = self.document {
                    self.histogram_panel.show(ui, doc.image_data(), doc.width(), doc.height());
                } else {
                    ui.label("No image loaded");
                }
            }
            _ => {}
        }
    }
}
