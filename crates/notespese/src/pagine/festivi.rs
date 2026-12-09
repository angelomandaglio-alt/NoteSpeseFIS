//! Classe [`PaginaFestivi`] (Impostazioni › «Festivi aziendali»): i festivi
//! in più rispetto a quelli nazionali, come il **santo patrono** della sede
//! (Sant'Ambrogio, 7 dicembre) o una chiusura aziendale di un solo anno.
//! Valgono per il foglio ore (ore festive) e per tutto il calendario.

use eframe::egui::{self, RichText};
use notespese_core::calendario::{Calendario, FestivoAggiunto};
use notespese_core::data::oggi;
use notespese_core::db::Archivio;

use super::{finestra_conferma, Conferma};
use crate::ui::{Icona, Icone, Stato, Tabella, Tema};

const MESI: [&str; 12] = [
    "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre",
];

pub struct PaginaFestivi {
    elenco: Option<Vec<(String, FestivoAggiunto)>>,
    giorno: u32,
    mese: u32,
    nome: String,
    ogni_anno: bool,
    anno: i32,
    conferma: Option<Conferma>,
}

impl Default for PaginaFestivi {
    fn default() -> Self {
        // proposta: il patrono di Milano
        PaginaFestivi {
            elenco: None,
            giorno: 7,
            mese: 12,
            nome: "Sant'Ambrogio".into(),
            ogni_anno: true,
            anno: oggi().anno,
            conferma: None,
        }
    }
}

fn data_testo(f: &FestivoAggiunto) -> String {
    let mese = MESI.get(f.mese as usize - 1).copied().unwrap_or("?");
    match f.anno {
        Some(a) => format!("{} {mese} {a}", f.giorno),
        None => format!("{} {mese}", f.giorno),
    }
}

impl PaginaFestivi {
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) {
        if self.elenco.is_none() {
            self.elenco = Some(a.festivi_aggiunti().unwrap_or_default());
        }
        ui.label(RichText::new("Festivi aziendali").strong().size(17.0).color(Tema::BLU));
        ui.label(
            RichText::new("Giorni di festa in più rispetto a quelli nazionali: il santo patrono della sede, una chiusura aziendale. Nel foglio ore contano come festivi.")
                .color(Tema::INFO),
        );
        ui.add_space(6.0);

        // ---- festivi aggiunti ----
        let elenco = self.elenco.clone().unwrap_or_default();
        let t = Tabella::new(&[("", 40.0), ("Giorno", 170.0), ("Festa", 260.0), ("Vale", 140.0)]);
        t.intestazione(ui);
        if elenco.is_empty() {
            ui.label(RichText::new("Nessun festivo aggiunto: aggiungi qui sotto il patrono.").color(Tema::INFO));
        }
        for (i, (uuid, f)) in elenco.iter().enumerate() {
            t.riga(ui, i, None, |ui| {
                Tabella::cella(ui, t.w(0), |ui| {
                    if Tabella::comandi_togli(ui, ("festivo", i), "Togli questo festivo") {
                        self.conferma = Some(Conferma {
                            testo: format!("Togliere «{}» ({})? Il giorno torna feriale.", f.descrizione, data_testo(f)),
                            uuid: uuid.clone(),
                        });
                    }
                });
                Tabella::testo(ui, t.w(1), &data_testo(f));
                Tabella::testo(ui, t.w(2), &f.descrizione);
                Tabella::testo(ui, t.w(3), if f.anno.is_some() { "solo quell'anno" } else { "ogni anno" });
            });
        }

        // ---- nuovo festivo ----
        ui.add_space(10.0);
        egui::Frame::none()
            .fill(Tema::COMPILAZIONE)
            .stroke(egui::Stroke::new(1.0_f32, Tema::BORDO_COMPILAZIONE))
            .rounding(6.0)
            .inner_margin(10.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Giorno");
                    let max = notespese_core::data::giorni_del_mese(if self.ogni_anno { 2024 } else { self.anno }, self.mese);
                    ui.add(egui::DragValue::new(&mut self.giorno).range(1..=max));
                    egui::ComboBox::from_id_salt("festivo.mese")
                        .selected_text(MESI[self.mese as usize - 1])
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for (i, m) in MESI.iter().enumerate() {
                                ui.selectable_value(&mut self.mese, i as u32 + 1, *m);
                            }
                        });
                    self.giorno = self.giorno.min(max);
                    ui.add_space(8.0);
                    ui.label("Festa");
                    ui.add(egui::TextEdit::singleline(&mut self.nome).hint_text("es. Sant'Ambrogio").desired_width(200.0));
                    ui.add_space(8.0);
                    ui.checkbox(&mut self.ogni_anno, "ogni anno");
                    if !self.ogni_anno {
                        ui.label("solo nel");
                        ui.add(egui::DragValue::new(&mut self.anno).range(2000..=2100));
                    }
                    ui.add_space(8.0);
                    if icone.pulsante(ui, Icona::Aggiungi, "Aggiungi festivo", true).clicked() {
                        let f = FestivoAggiunto {
                            mese: self.mese,
                            giorno: self.giorno,
                            anno: (!self.ogni_anno).then_some(self.anno),
                            descrizione: self.nome.clone(),
                        };
                        if stato.esito(a.nuovo_festivo(&f), &format!("Festivo aggiunto: {} ({})", f.descrizione.trim(), data_testo(&f))).is_some() {
                            self.nome.clear();
                            self.elenco = None;
                        }
                    }
                });
            });

        // ---- per confronto: le feste nazionali dell'anno ----
        let anno = oggi().anno;
        ui.add_space(12.0);
        ui.label(RichText::new(format!("Feste nazionali {anno} (già comprese, non vanno aggiunte)")).strong().color(Tema::INFO));
        let nazionali: Vec<String> = Calendario::nazionali(anno)
            .into_iter()
            .map(|(d, n)| format!("{} {}", d.formato_it(), n))
            .collect();
        ui.label(RichText::new(nazionali.join(" · ")).color(Tema::INFO));
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    stato.esito(a.elimina_festivo(&c.uuid), "Festivo tolto");
                    self.conferma = None;
                    self.elenco = None;
                }
                Some(false) => self.conferma = None,
                None => {}
            }
        }
    }
}
