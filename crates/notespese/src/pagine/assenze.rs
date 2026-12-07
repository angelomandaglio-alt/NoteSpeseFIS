//! Classe [`PaginaAssenze`]: ferie e permessi di una persona.
//!
//! I giorni feriali senza trasferta valgono 8 ore d'ufficio senza doverli
//! segnare: qui si segnano solo le eccezioni (ferie, permessi…).

use eframe::egui::{self, RichText};
use notespese_core::data::{formato_ore, formato_ore_minuti, oggi, Data};
use notespese_core::db::Archivio;
use notespese_core::modelli::*;

use super::{finestra_conferma, Conferma};
use crate::ui::tendina::{self, NuovaVoce};
use crate::ui::{campo_data, riquadro, titolo, PulsanteModifica, Icona, Icone, Stato, Tabella, Tema};

struct Editor {
    a: Assenza,
    data: String,
    giornata_intera: bool,
    ore: String,
}

pub struct PaginaAssenze {
    persona: String,
    anno: i32,
    editor: Option<Editor>,
    nuova_voce: NuovaVoce,
    conferma: Option<Conferma>,
}

impl Default for PaginaAssenze {
    fn default() -> Self {
        PaginaAssenze {
            persona: String::new(),
            anno: oggi().anno,
            editor: None,
            nuova_voce: NuovaVoce::default(),
            conferma: None,
        }
    }
}

/// Ore scritte come `2`, `2,5`, `2:30` → minuti.
fn parse_minuti(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Some((h, m)) = s.split_once(':') {
        let h: u32 = h.trim().parse().ok()?;
        let m: u32 = m.trim().parse().ok()?;
        return (m < 60).then_some(h * 60 + m);
    }
    let v: f64 = s.replace(',', ".").parse().ok()?;
    (v > 0.0 && v <= 24.0).then(|| (v * 60.0).round() as u32)
}

impl PaginaAssenze {
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) {
        titolo(ui, icone, Icona::Ferie, "Ferie e permessi");
        ui.label(
            RichText::new("I giorni feriali senza trasferta valgono 8 ore d'ufficio: qui si segnano solo ferie e permessi.")
                .weak(),
        );
        let tipi = a.voci(Elenco::TipiAssenza).unwrap_or_default();
        // le assenze sono dell'utente di questo PC
        self.persona = a.utente().ok().flatten().map(|u| u.uuid).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label("Anno");
            ui.add(egui::DragValue::new(&mut self.anno).range(2020..=2100));
        });
        if self.persona.is_empty() {
            ui.label(RichText::new("Scrivi il tuo nome nelle Impostazioni (utente di questo PC).").weak());
            return;
        }
        let assenze = a.assenze(&self.persona, self.anno).unwrap_or_default();
        let nome_tipo = |u: &str| {
            tipi.iter()
                .find(|v| v.uuid == u)
                .map(|v| v.nome.clone())
                .unwrap_or_default()
        };

        // ---- totali per tipo ----
        ui.horizontal_wrapped(|ui| {
            for tp in &tipi {
                let m: u32 = assenze.iter().filter(|x| x.tipo == tp.uuid).map(|x| x.minuti).sum();
                if m > 0 {
                    ui.label(RichText::new(format!("{}: {}", tp.nome, formato_ore_minuti(m as i64))).strong());
                    ui.separator();
                }
            }
            if icone.pulsante(ui, Icona::Aggiungi, "Nuova assenza", true).clicked() {
                self.editor = Some(Editor {
                    a: Assenza {
                        uuid: String::new(),
                        persona: self.persona.clone(),
                        data: oggi(),
                        tipo: tipi.first().map(|v| v.uuid.clone()).unwrap_or_default(),
                        minuti: 480,
                        note: String::new(),
                    },
                    data: oggi().formato_it(),
                    giornata_intera: true,
                    ore: String::new(),
                });
            }
        });
        ui.add_space(4.0);

        let t = Tabella::new(&[
            ("", PulsanteModifica::LARGHEZZA),
            ("Data", 160.0),
            ("Tipo", 160.0),
            ("Ore", 95.0),
            ("Note", 300.0),
        ]);
        let scelta = self.editor.as_ref().map(|e| e.a.uuid.clone()).unwrap_or_default();
        egui::ScrollArea::vertical()
            .id_salt("elenco_assenze")
            .max_height(320.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                t.intestazione(ui);
                for (k, x) in assenze.iter().enumerate() {
                    let sfondo = (x.uuid == scelta).then_some(Tema::RIGA_SCELTA);
                    t.riga(ui, k, sfondo, |ui| {
                        Tabella::cella(ui, t.w(0), |ui| {
                            if PulsanteModifica::mostra(ui, icone, "l'assenza") {
                                self.editor = Some(Editor {
                                    a: x.clone(),
                                    data: x.data.formato_it(),
                                    giornata_intera: x.minuti >= 480,
                                    ore: formato_ore(x.minuti as i64),
                                });
                            }
                        });
                        Tabella::testo(ui, t.w(1), &format!("{} {}", x.data.settimana().nome(), x.data.formato_it()));
                        Tabella::testo(ui, t.w(2), &nome_tipo(&x.tipo));
                        Tabella::testo(ui, t.w(3), &formato_ore_minuti(x.minuti as i64));
                        Tabella::testo(ui, t.w(4), &x.note);
                    });
                }
                if assenze.is_empty() {
                    ui.label(RichText::new(format!("Nessuna assenza nel {}.", self.anno)).weak());
                }
            });

        let Some(e) = self.editor.as_mut() else {
            return;
        };
        ui.add_space(6.0);
        let mut salva = false;
        let mut annulla = false;
        let titolo_riquadro = if e.a.uuid.is_empty() { "Nuova assenza" } else { "Modifica assenza" };
        riquadro(ui, titolo_riquadro, |ui| {
            egui::Grid::new("dati_assenza")
                .num_columns(4)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Data");
                    campo_data(ui, "data_assenza", &mut e.data);
                    ui.label("Tipo");
                    ui.horizontal(|ui| {
                        tendina::voci(ui, "tipo_assenza", &tipi, &mut e.a.tipo, 180.0);
                        self.nuova_voce.pulsante(ui, icone, Elenco::TipiAssenza);
                    });
                    ui.end_row();
                    ui.label("Durata");
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut e.giornata_intera, "giornata intera (8 h)");
                        if !e.giornata_intera {
                            ui.add(egui::TextEdit::singleline(&mut e.ore).hint_text("ore, es. 2,5").desired_width(70.0));
                        }
                    });
                    ui.label("Note");
                    ui.add(egui::TextEdit::singleline(&mut e.a.note).desired_width(240.0));
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                if icone.pulsante(ui, Icona::Matita, "Salva", true).clicked() {
                    salva = true;
                }
                if ui.add_sized([90.0, 32.0], egui::Button::new("Annulla")).clicked() {
                    annulla = true;
                }
                if !e.a.uuid.is_empty() && icone.pulsante(ui, Icona::Chiudi, "Cancella", true).clicked() {
                    self.conferma = Some(Conferma {
                        testo: format!("Cancellare l'assenza del {}?", e.data),
                        uuid: e.a.uuid.clone(),
                    });
                }
            });
        });
        if annulla {
            self.editor = None;
            return;
        }
        if salva {
            let minuti = if e.giornata_intera { Some(480) } else { parse_minuti(&e.ore) };
            match (Data::parse(&e.data), minuti) {
                (None, _) => stato.errore("Data non valida (gg/mm/aaaa)"),
                (_, None) => stato.errore("Ore non valide (es. 2,5 oppure 2:30)"),
                (Some(d), Some(m)) => {
                    e.a.data = d;
                    e.a.minuti = m;
                    e.a.persona = self.persona.clone();
                    let r = a.salva_assenza(&mut e.a);
                    if stato.esito(r, "Assenza salvata").is_some() {
                        self.editor = None;
                    }
                }
            }
        }
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        match self.nuova_voce.finestra(ctx, a, stato) {
            Some((Elenco::TipiAssenza, uuid)) => {
                if let Some(e) = self.editor.as_mut() {
                    e.a.tipo = uuid;
                }
            }
            _ => {}
        }
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    let r = a.elimina_assenza(&c.uuid);
                    if stato.esito(r, "Assenza cancellata").is_some() {
                        self.editor = None;
                    }
                    self.conferma = None;
                }
                Some(false) => self.conferma = None,
                None => {}
            }
        }
    }
}
