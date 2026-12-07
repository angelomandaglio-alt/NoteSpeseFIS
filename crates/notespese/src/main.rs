//! **Note Spese FIS** – note spese e ore di trasferta (programma per PC).
//!
//! Argomenti: `--cartella <percorso>` – cartella del database (altrimenti
//! `%LOCALAPPDATA%\FIS\NoteSpese`).
//!
//! Struttura (una classe per file, come PERES):
//! * [`app::NoteSpeseApp`] – finestra, navigazione, database;
//! * `ui` – classi comuni dell'interfaccia (tema, icone, tabelle, tendine,
//!   MAIUSC+F3), riprese da PERES;
//! * `pagine` – una classe per pagina.
//!
//! La logica è nella libreria `notespese-core`.

// Nessuna finestra console in release su Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod pagine;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cartella = args
        .iter()
        .position(|a| a == "--cartella")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from);
    let icona = notespese_core::png::decode(include_bytes!("../../../assets/notespese_64.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(notespese_core::marchio::titolo_finestra(notespese_core::APP_NAME))
        .with_app_id("notespese")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([1000.0, 640.0]);
    if let Some(i) = icona {
        viewport = viewport.with_icon(egui::IconData {
            rgba: i.pixels,
            width: i.width,
            height: i.height,
        });
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        notespese_core::APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::NoteSpeseApp::new(cc, cartella)))),
    )
}
