// Release builds on Windows open no console window next to the game.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod background;
mod fonts;
mod history;
mod modes;
mod nav;
mod casual;
mod custom;
mod online;
mod profile;
mod race;
mod replay;
mod settings;
mod settings_screen;
mod stats_screen;
mod sound;
mod widgets;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("typefever")
            .with_app_id("typefever")
            .with_inner_size([1200.0, 760.0])
            .with_min_inner_size([420.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "typefever",
        options,
        Box::new(|cc| Ok(Box::new(app::TypeFever::new(cc)))),
    )
}
