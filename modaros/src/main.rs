// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icon;

use eframe::egui::{IconData, ViewportBuilder};
use modaros::app::{App, Boxes};
use modaros::{file, lang, theme};

fn main() -> eframe::Result {
    // A model can be given on the command line, as "Open with" does.
    let open = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Modaros")
            .with_inner_size([1920.0, 1027.0])
            .with_min_inner_size([1024.0, 600.0])
            .with_maximized(true)
            .with_icon(IconData { rgba: icon::rgba(64), width: 64, height: 64 }),
        ..Default::default()
    };
    eframe::run_native(
        "Modaros",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            lang::load();
            // Ctrl with + and - belongs to the program, not to the size of its letters.
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            let mut app = App::new(Box::new(Boxes), file::recovery_dir());
            app.start();
            if !cfg!(debug_assertions) {
                app.updates.start(&cc.egui_ctx);
            }
            if let Some(p) = open {
                app.open_dropped(&p);
            }
            Ok(Box::new(app))
        }),
    )
}
