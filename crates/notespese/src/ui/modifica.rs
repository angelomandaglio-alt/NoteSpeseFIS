//! Classe [`PulsanteModifica`]: la **penna a sinistra di ogni riga** che apre
//! il riquadro per modificarla. È la regola di tutte le pagine (commesse,
//! trasferte, spese, foglio ore, ferie e permessi):
//!
//! * clic sulla **penna** → si apre il riquadro di modifica della riga;
//! * clic sulla **riga** (es. il numero di commessa) → si sceglie e si
//!   vedono i suoi dati collegati (es. le trasferte), senza aprire la modifica.

use eframe::egui;

use super::{Icona, Icone};

/// La penna delle righe.
pub struct PulsanteModifica;

impl PulsanteModifica {
    /// Larghezza della colonna della penna (prima colonna delle tabelle).
    pub const LARGHEZZA: f32 = 34.0;

    /// Disegna la penna; `true` se è stata cliccata. `cosa` completa il
    /// suggerimento: "Modifica la spesa", "Modifica il giorno"…
    pub fn mostra(ui: &mut egui::Ui, icone: &Icone, cosa: &str) -> bool {
        icone
            .pulsante_icona(ui, Icona::Matita, true)
            .on_hover_text(format!("Modifica {cosa}"))
            .clicked()
    }
}
