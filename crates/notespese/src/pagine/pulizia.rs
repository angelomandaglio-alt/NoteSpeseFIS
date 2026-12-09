//! Classe [`PaginaPulizia`] (Impostazioni › «Pulizia dei dati di prova»):
//! si tiene una sola commessa e si tolgono le altre con tutto quello che ne
//! dipende. Prima si vede cosa si toglie, poi si conferma; il database viene
//! copiato nella cartella `backup` prima di togliere. Con «Sincronizza» le
//! cancellazioni arrivano al server (anche le note di prova) e al telefono.

use eframe::egui::{self, RichText};
use notespese_core::db::{Archivio, Pulizia};

use super::{finestra_conferma, Conferma};
use crate::ui::{Icona, Icone, Stato, Tema};

pub struct PaginaPulizia {
    tieni: String,
    anteprima: Option<Result<Pulizia, String>>,
    conferma: Option<Conferma>,
}

impl Default for PaginaPulizia {
    fn default() -> Self {
        PaginaPulizia { tieni: "23018".into(), anteprima: None, conferma: None }
    }
}

impl PaginaPulizia {
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, _stato: &mut Stato) {
        ui.label(RichText::new("Pulizia dei dati di prova").strong().size(17.0).color(Tema::BLU));
        ui.label(
            RichText::new(
                "Tiene una sola commessa (quella vera) e toglie tutte le altre con trasferte, spese, foto, percorsi e foglio ore. Toglie anche tutte le assenze e i movimenti della carta che non riguardano la commessa tenuta. Prima di togliere, il database viene copiato nella cartella «backup».",
            )
            .color(Tema::INFO),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Commessa da tenere");
            if ui.add(egui::TextEdit::singleline(&mut self.tieni).desired_width(120.0)).changed() {
                self.anteprima = None;
            }
            if icone.pulsante(ui, Icona::Info, "Vedi cosa si toglie", !self.tieni.trim().is_empty()).clicked() {
                self.anteprima = Some(a.anteprima_pulizia(&self.tieni));
            }
        });
        ui.add_space(6.0);
        match &self.anteprima {
            None => {
                ui.label(RichText::new("Premi «Vedi cosa si toglie»: per ora non cambia niente.").color(Tema::INFO));
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(Tema::ERRORE));
            }
            Some(Ok(p)) if p.commesse.is_empty() && p.assenze == 0 && p.movimenti == 0 => {
                ui.label(RichText::new(format!("Niente da togliere: c'è solo la commessa {}.", self.tieni.trim())).color(Tema::OK));
            }
            Some(Ok(p)) => {
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(253, 244, 230))
                    .stroke(egui::Stroke::new(1.0_f32, Tema::AVVISO))
                    .rounding(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Si tolgono:").strong());
                        ui.label(p.testo());
                        ui.label(RichText::new(format!("Resta solo la commessa {}, con le sue trasferte e spese.", self.tieni.trim())).strong());
                        ui.add_space(6.0);
                        if ui.button(RichText::new("Togli i dati di prova…").strong()).clicked() {
                            self.conferma = Some(Conferma {
                                testo: format!(
                                    "Togliere {}? Prima il database viene copiato nella cartella «backup». Poi premi «Sincronizza»: le cancellazioni arrivano al server e al telefono.",
                                    p.testo()
                                ),
                                uuid: self.tieni.trim().to_string(),
                            });
                        }
                    });
            }
        }
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    let tieni = c.uuid.clone();
                    self.conferma = None;
                    self.anteprima = None;
                    // prima la copia: se non riesce, non si toglie niente
                    let cartella = a.cartella.join("backup");
                    let quando: String = notespese_core::data::adesso_utc().chars().filter(|c| c.is_ascii_digit()).take(12).collect();
                    let copia = cartella.join(format!("notespese-prima-della-pulizia-{quando}.db"));
                    let fatto = std::fs::create_dir_all(&cartella)
                        .map_err(|e| e.to_string())
                        .and_then(|_| a.copia_di_sicurezza(&copia))
                        .and_then(|_| a.pulisci_tranne(&tieni));
                    match fatto {
                        Ok(p) => stato.ok(format!(
                            "Tolti: {}. Copia di prima in {}. Ora premi «Sincronizza» (barra a sinistra).",
                            p.testo(),
                            copia.display()
                        )),
                        Err(e) => stato.errore(format!("Pulizia non fatta: {e}")),
                    }
                }
                Some(false) => self.conferma = None,
                None => {}
            }
        }
    }
}
