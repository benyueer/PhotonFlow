use eframe::egui;

fn main() -> eframe::Result {
    tracing_subscriber::fmt::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("IMG-FULL"),
        ..Default::default()
    };

    eframe::run_native(
        "IMG-FULL",
        options,
        Box::new(|cc| Ok(Box::new(img_full::app::App::new(cc)))),
    )
}
