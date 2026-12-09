//! Classe [`PaginaCarteAziendali`] (Impostazioni › «Carte aziendali»): le
//! ultime 4 cifre delle carte aziendali dell'utente. Con queste il programma
//! capisce da solo, dalla ricevuta del POS, se una spesa è pagata con la
//! carta aziendale o con una carta personale (da rimborsare).
//! La carta dell'estratto conto si aggiunge da sola quando lo importi.

use eframe::egui::{self, RichText};
use notespese_core::db::Archivio;
use notespese_core::modelli::CartaAziendale;

use super::{finestra_conferma, Conferma};
use crate::ui::{Icona, Icone, Stato, Tabella, Tema};

#[derive(Default)]
pub struct PaginaCarteAziendali {
    elenco: Option<Vec<CartaAziendale>>,
    cifre: String,
    intestatario: String,
    conferma: Option<Conferma>,
}

impl PaginaCarteAziendali {
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) {
        if self.elenco.is_none() {
            self.elenco = Some(a.carte().unwrap_or_default());
        }
        ui.label(RichText::new("Carte aziendali").strong().size(17.0).color(Tema::BLU));
        ui.label(
            RichText::new(
                "Le ultime 4 cifre delle tue carte aziendali. Dalla ricevuta del POS il programma (e il telefono) capisce da solo se hai pagato con la carta aziendale o con una tua carta, da rimborsare. La carta dell'estratto conto si aggiunge da sola quando lo importi.",
            )
            .color(Tema::INFO),
        );
        ui.add_space(6.0);

        let elenco = self.elenco.clone().unwrap_or_default();
        let t = Tabella::new(&[("", 40.0), ("Carta", 160.0), ("Intestatario", 280.0)]);
        t.intestazione(ui);
        if elenco.is_empty() {
            ui.label(RichText::new("Nessuna carta: aggiungila qui sotto o importa l'estratto conto.").color(Tema::INFO));
        }
        for (i, c) in elenco.iter().enumerate() {
            t.riga(ui, i, None, |ui| {
                Tabella::cella(ui, t.w(0), |ui| {
                    if Tabella::comandi_togli(ui, ("carta", i), "Togli questa carta") {
                        self.conferma = Some(Conferma {
                            testo: format!("Togliere la carta …{}? Le spese già fatte non cambiano.", c.ultime4),
                            uuid: c.uuid.clone(),
                        });
                    }
                });
                Tabella::testo(ui, t.w(1), &format!("**** **** **** {}", c.ultime4));
                Tabella::testo(ui, t.w(2), &c.intestatario);
            });
        }

        ui.add_space(10.0);
        egui::Frame::none()
            .fill(Tema::COMPILAZIONE)
            .stroke(egui::Stroke::new(1.0_f32, Tema::BORDO_COMPILAZIONE))
            .rounding(6.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Ultime 4 cifre");
                    let r = ui.add(egui::TextEdit::singleline(&mut self.cifre).hint_text("8782").desired_width(70.0).char_limit(4));
                    if r.changed() {
                        self.cifre.retain(|c| c.is_ascii_digit());
                    }
                    ui.add_space(8.0);
                    ui.label("Intestatario");
                    ui.add(egui::TextEdit::singleline(&mut self.intestatario).hint_text("come sulla carta").desired_width(220.0));
                    ui.add_space(8.0);
                    let pronta = self.cifre.len() == 4;
                    if icone.pulsante(ui, Icona::Aggiungi, "Aggiungi carta", pronta).clicked() {
                        let mut c = CartaAziendale { ultime4: self.cifre.clone(), intestatario: self.intestatario.clone(), ..Default::default() };
                        if stato.esito(a.salva_carta(&mut c), &format!("Carta …{} aggiunta", c.ultime4)).is_some() {
                            self.cifre.clear();
                            self.elenco = None;
                        }
                    }
                });
            });
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    stato.esito(a.elimina_carta(&c.uuid), "Carta tolta");
                    self.conferma = None;
                    self.elenco = None;
                }
                Some(false) => self.conferma = None,
                None => {}
            }
        }
    }
}
