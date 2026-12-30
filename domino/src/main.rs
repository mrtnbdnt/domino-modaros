// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod glyph;
mod icon;
mod theme;
mod words;

fn main() -> eframe::Result {
    // A .dfm marker or .dxf pattern can be passed on the command line (e.g. "Open with").
    let open = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Domino-Marker Making")
            .with_inner_size([1366.0, 820.0])
            .with_min_inner_size([1024.0, 640.0])
            .with_icon(eframe::egui::IconData { rgba: icon::rgba(64), width: 64, height: 64 }),
        ..Default::default()
    };
    eframe::run_native("Domino-Marker Making", options, Box::new(|cc| {
        theme::apply(&cc.egui_ctx);
        modaros::lang::load();
        let mut app = app::App::new(open);
        if !cfg!(debug_assertions) {
            app.updates.start(&cc.egui_ctx);
        }
        Ok(Box::new(app))
    }))
}
