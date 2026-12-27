//! `vn-editor-app` — Native `egui` / `wgpu` desktop GUI editor for the Marko VN Engine.
//!
//! Built on top of the headless `vn-editor-core` backend with:
//! - `egui_dock` docked workspace presets
//! - Live `vn-gpu` preview viewport (`PlaySession` -> `vn-ui` -> `vn-gpu`)
//! - Virtualized multilingual `i18n` table (arbitrary BCP-47 locales: AR, EN, FR, ZH, JA, ...)
//! - Live `vn-tools` diagnostics, `GameState` debugger, and JSON buffer editor

#![forbid(unsafe_code)]

mod app;
mod assets_panel;
mod audio;
mod catalogs_panel;
mod fonts;
mod graph_panel;
mod i18n_panel;
mod rtl_text;
mod script_panel;
mod theme;
mod ui_designer_panel;
mod viewport;

use std::path::PathBuf;

use app::EditorApp;

fn main() -> eframe::Result<()> {
    let initial_project = std::env::args().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Marko VN Editor")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Marko VN Editor",
        options,
        Box::new(move |cc| Ok(Box::new(EditorApp::new(cc, initial_project.clone())))),
    )
}
