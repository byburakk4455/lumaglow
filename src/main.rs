mod app;
mod audio;
mod config;
mod demo;
mod lyrics;
mod models;
mod providers;
mod theme;

use eframe::egui;
use models::APP_NAME;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        multisampling: 4,
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_inner_size([1240.0, 760.0])
            .with_min_inner_size([900.0, 580.0]),
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::LumaglowApp::new(cc)))),
    )
}
