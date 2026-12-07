//! Tendina della trasferta su cui si lavora (la stessa in Spese e Foglio ore).

use eframe::egui::{self, RichText};
use notespese_core::db::Archivio;
use notespese_core::modelli::Trasferta;

use crate::ui::Tema;

/// Tendina della trasferta su cui si lavora (la stessa in Spese e Foglio
/// ore). `scelta` è l'UUID; restituisce la trasferta scelta.
pub fn scegli_trasferta(
    ui: &mut egui::Ui,
    a: &Archivio,
    scelta: &mut String,
    anche_chiuse: &mut bool,
) -> Option<Trasferta> {
    let elenco = a.tutte_le_trasferte(*anche_chiuse).unwrap_or_default();
    // il PC è di una sola persona: basta commessa, data e paese
    let nome = |t: &Trasferta, numero: &str| format!("{numero} · dal {} · {}", t.partenza.formato_it(), t.paese);
    let mut trovata = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Trasferta").strong().color(Tema::BLU));
        let testo = elenco
            .iter()
            .find(|(t, _)| &t.uuid == scelta)
            .map(|(t, n)| nome(t, n))
            .unwrap_or_else(|| "scegli la trasferta…".into());
        egui::ComboBox::from_id_salt("scegli_trasferta")
            .width(460.0)
            .selected_text(testo)
            .show_ui(ui, |ui| {
                for (t, n) in &elenco {
                    ui.selectable_value(scelta, t.uuid.clone(), nome(t, n));
                }
            });
        ui.checkbox(anche_chiuse, "anche chiuse e inviate");
    });
    if let Some((t, _)) = elenco.iter().find(|(t, _)| &t.uuid == scelta) {
        trovata = Some(t.clone());
    }
    if elenco.is_empty() {
        ui.label(
            RichText::new("Nessuna trasferta aperta: creala nella pagina «Commesse e trasferte».")
                .weak(),
        );
    }
    ui.add_space(4.0);
    trovata
}
