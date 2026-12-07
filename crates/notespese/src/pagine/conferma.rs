//! Classe [`Conferma`]: la domanda Sì/No prima di una cancellazione.

use eframe::egui;

/// Domanda di conferma per una cancellazione.
pub struct Conferma {
    pub testo: String,
    pub uuid: String,
}

/// Finestra Sì/No: `Some(true)` confermato, `Some(false)` annullato.
pub fn finestra_conferma(ctx: &egui::Context, c: &Conferma) -> Option<bool> {
    let mut esito = None;
    egui::Window::new("Conferma")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label(&c.testo);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Sì, cancella").clicked() {
                    esito = Some(true);
                }
                if ui.button("Annulla").clicked() {
                    esito = Some(false);
                }
            });
        });
    esito
}
