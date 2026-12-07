//! Classe [`SezioneChilometri`]: i **rimborsi chilometrici** con l'auto
//! propria, nella pagina Spese. Ogni percorso: data, partenza, arrivo,
//! andata e ritorno, auto, km (suggeriti dalla mappa, sempre modificabili) e
//! motivo; l'importo viene dalla tariffa ACI dell'auto per l'anno del viaggio.

use std::sync::mpsc::{channel, Receiver};

use eframe::egui::{self, RichText};
use notespese_core::data::{oggi, Data};
use notespese_core::db::Archivio;
use notespese_core::modelli::{Percorso, Trasferta};

use super::{finestra_conferma, Conferma};
use crate::ui::{campo_data, riquadro, PulsanteModifica, Icona, Icone, Stato, Tabella, Tema};

/// Percorso in modifica.
struct Editor {
    p: Percorso,
    data: String,
    km: String,
    /// Calcolo dei km in corso (thread): risultato o errore.
    calcolo: Option<Receiver<Result<u32, String>>>,
}

#[derive(Default)]
pub struct SezioneChilometri {
    editor: Option<Editor>,
    conferma: Option<Conferma>,
}

fn euro(cent: i64) -> String {
    format!("{} €", notespese_core::modelli::formato_importo(cent * 10, 2))
}

fn euro_km(v: i64) -> String {
    format!("{},{:04}", v / 10000, v % 10000)
}

impl SezioneChilometri {
    /// Apre l'editor di un percorso nuovo (pulsante accanto a «Nuova spesa»).
    pub fn nuovo(&mut self, a: &Archivio, stato: &mut Stato, tr: &Trasferta) {
        let veicoli = a.veicoli().unwrap_or_default();
        if veicoli.is_empty() {
            stato.errore("Prima aggiungi la tua auto in Impostazioni › Auto propria e tabelle ACI");
            return;
        }
        let percorsi = a.percorsi(&tr.uuid).unwrap_or_default();
        let mut p = Percorso::nuovo(&tr.uuid, oggi());
        // la stessa auto dell'ultimo percorso, altrimenti la prima
        p.veicolo = percorsi.last().map(|x| x.veicolo.clone()).unwrap_or_else(|| veicoli[0].uuid.clone());
        self.editor = Some(Editor { data: p.giorno.formato_it(), km: String::new(), p, calcolo: None });
    }

    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato, tr: &Trasferta) {
        if self.editor.as_ref().is_some_and(|e| e.p.trasferta != tr.uuid) {
            self.editor = None;
        }
        let veicoli = a.veicoli().unwrap_or_default();
        let percorsi = a.percorsi(&tr.uuid).unwrap_or_default();
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            icone.piccola(ui, Icona::Auto, 26.0);
            ui.label(RichText::new("Rimborsi chilometrici (auto propria)").strong().size(16.0).color(Tema::BLU));
        });
        if !percorsi.is_empty() {
            if let Ok(Some(anno)) = a.anno_aci_mancante() {
                ui.label(
                    RichText::new(format!(
                        "Tabelle ACI del {anno} non ancora scaricate: le tariffe sono di un altro anno. Scaricale in Impostazioni › Auto propria e tabelle ACI."
                    ))
                    .strong()
                    .color(Tema::AVVISO),
                );
            }
        }
        let t = Tabella::new(&[
            ("", PulsanteModifica::LARGHEZZA),
            ("Data", 90.0),
            ("Partenza", 190.0),
            ("Arrivo", 190.0),
            ("A/R", 40.0),
            ("Km", 60.0),
            ("Auto", 200.0),
            ("€/km", 75.0),
            ("Euro", 90.0),
            ("Motivo", 200.0),
            ("", 30.0),
        ]);
        let scelto = self.editor.as_ref().map(|e| e.p.uuid.clone()).unwrap_or_default();
        t.intestazione(ui);
        for (k, p) in percorsi.iter().enumerate() {
            let sfondo = (p.uuid == scelto && !scelto.is_empty()).then_some(Tema::RIGA_SCELTA);
            let importo = a.importo_percorso(p).ok().flatten();
            t.riga(ui, k, sfondo, |ui| {
                Tabella::cella(ui, t.w(0), |ui| {
                    if PulsanteModifica::mostra(ui, icone, "il percorso") {
                        self.editor = Some(Editor {
                            data: p.giorno.formato_it(),
                            km: p.km.to_string(),
                            p: p.clone(),
                            calcolo: None,
                        });
                    }
                });
                Tabella::testo(ui, t.w(1), &p.giorno.formato_it());
                Tabella::testo(ui, t.w(2), &p.partenza);
                Tabella::testo(ui, t.w(3), &p.arrivo);
                Tabella::testo(ui, t.w(4), if p.andata_ritorno { "sì" } else { "" });
                Tabella::testo(ui, t.w(5), &p.km_totali().to_string());
                let auto = veicoli.iter().find(|v| v.uuid == p.veicolo).map(|v| v.nome()).unwrap_or_default();
                Tabella::testo(ui, t.w(6), &auto);
                match &importo {
                    Some((cent, tariffa, altro)) => {
                        Tabella::cella(ui, t.w(7), |ui| {
                            let r = ui.label(format!("{}{}", euro_km(tariffa.euro_km_10000), if *altro { " *" } else { "" }));
                            if *altro {
                                r.on_hover_text(format!(
                                    "Manca la tabella ACI {}: usata la tariffa {}",
                                    p.giorno.anno, tariffa.anno
                                ));
                            }
                        });
                        Tabella::testo(ui, t.w(8), &euro(*cent));
                    }
                    None => {
                        Tabella::cella(ui, t.w(7), |ui| {
                            ui.label(RichText::new("manca").color(Tema::ERRORE))
                                .on_hover_text("L'auto non ha una tariffa: scaricala o scrivila in Impostazioni");
                        });
                        Tabella::testo(ui, t.w(8), "");
                    }
                }
                Tabella::testo(ui, t.w(9), &p.motivo);
                Tabella::cella(ui, t.w(10), |ui| {
                    if Tabella::comandi_togli(ui, ("togli_percorso", k), "Cancella il percorso") {
                        self.conferma = Some(Conferma {
                            testo: format!("Cancellare il percorso {} – {}?", p.partenza, p.arrivo),
                            uuid: p.uuid.clone(),
                        });
                    }
                });
            });
        }
        if percorsi.is_empty() {
            ui.label(RichText::new("Nessun percorso con l'auto propria.").weak());
        }

        // ---- percorso in modifica ----
        let Some(e) = self.editor.as_mut() else { return };
        if let Some(rx) = &e.calcolo {
            match rx.try_recv() {
                Ok(Ok(km)) => {
                    e.calcolo = None;
                    e.p.km_suggeriti = km;
                    if e.km.trim().is_empty() || e.km.trim() == "0" {
                        e.km = km.to_string();
                    }
                }
                Ok(Err(err)) => {
                    e.calcolo = None;
                    stato.errore(format!("Km non calcolati: {err}"));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(300)),
                Err(_) => e.calcolo = None,
            }
        }
        ui.add_space(8.0);
        let mut salva = false;
        let mut annulla = false;
        let titolo = if e.p.uuid.is_empty() { "Nuovo percorso con l'auto propria" } else { "Modifica percorso" };
        riquadro(ui, titolo, |ui| {
            egui::Grid::new("percorso_km").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Data");
                campo_data(ui, "data_percorso", &mut e.data);
                ui.label("Auto");
                egui::ComboBox::from_id_salt("auto_percorso")
                    .width(280.0)
                    .selected_text(
                        veicoli.iter().find(|v| v.uuid == e.p.veicolo).map(|v| v.nome()).unwrap_or_else(|| "scegli…".into()),
                    )
                    .show_ui(ui, |ui| {
                        for v in &veicoli {
                            let testo = if v.targa.is_empty() { v.nome() } else { format!("{} · {}", v.nome(), v.targa) };
                            ui.selectable_value(&mut e.p.veicolo, v.uuid.clone(), testo);
                        }
                    });
                ui.end_row();
                ui.label("Partenza");
                ui.add(egui::TextEdit::singleline(&mut e.p.partenza).hint_text("es. Brescia, via Roma 1").desired_width(300.0));
                ui.label("Arrivo");
                ui.add(egui::TextEdit::singleline(&mut e.p.arrivo).hint_text("es. Aeroporto di Bergamo").desired_width(300.0));
                ui.end_row();
                ui.label("Km (andata)");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut e.km).desired_width(70.0));
                    let pronti = !e.p.partenza.trim().is_empty() && !e.p.arrivo.trim().is_empty() && e.calcolo.is_none();
                    if ui
                        .add_enabled(pronti, egui::Button::new(if e.calcolo.is_some() { "Calcolo…" } else { "Calcola km" }))
                        .on_hover_text("Suggerimento dalla mappa (OpenStreetMap): partenza e arrivo vanno ai suoi server. I km si possono sempre correggere.")
                        .clicked()
                    {
                        let (tx, rx) = channel();
                        let (da, a_) = (e.p.partenza.clone(), e.p.arrivo.clone());
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let _ = tx.send(notespese_core::distanze::km_suggeriti(&da, &a_));
                            ctx.request_repaint();
                        });
                        e.calcolo = Some(rx);
                        // i km scritti prima si sostituiscono col suggerimento
                        e.km.clear();
                    }
                    if e.p.km_suggeriti > 0 {
                        let scritti: u32 = e.km.trim().parse().unwrap_or(0);
                        let testo = format!("suggeriti: {} km", e.p.km_suggeriti);
                        let colore = if scritti != 0 && scritti != e.p.km_suggeriti { Tema::AVVISO } else { Tema::BLU };
                        ui.label(RichText::new(testo).small().color(colore))
                            .on_hover_text("Dalla mappa; i km scritti valgono per il rimborso");
                    }
                });
                ui.label("Andata e ritorno");
                ui.checkbox(&mut e.p.andata_ritorno, "sì (i km contano doppio)");
                ui.end_row();
                ui.label("Motivo");
                ui.add(egui::TextEdit::singleline(&mut e.p.motivo).hint_text("es. trasferimento all'aeroporto").desired_width(300.0));
                ui.label("Rimborso");
                let km: u32 = e.km.trim().parse().unwrap_or(0);
                let giorno = Data::parse(&e.data).unwrap_or_else(oggi);
                match a.tariffa_per(&e.p.veicolo, giorno.anno).ok().flatten() {
                    Some((t, altro)) => {
                        let mut prova = e.p.clone();
                        prova.km = km;
                        let testo = format!(
                            "{} km × {} €/km = {}{}",
                            prova.km_totali(),
                            euro_km(t.euro_km_10000),
                            euro(prova.centesimi(t.euro_km_10000)),
                            if altro { format!("  (tariffa {})", t.anno) } else { String::new() }
                        );
                        ui.label(RichText::new(testo).strong());
                    }
                    None => {
                        ui.label(RichText::new("l'auto non ha la tariffa ACI di quest'anno").color(Tema::ERRORE));
                    }
                }
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                salva = icone.pulsante(ui, Icona::Matita, "Salva percorso", true).clicked();
                annulla = ui.button("Annulla").clicked();
            });
        });
        if annulla {
            self.editor = None;
            return;
        }
        if salva {
            let Some(giorno) = Data::parse(&e.data) else {
                stato.errore("Data non valida (gg/mm/aaaa)");
                return;
            };
            let Ok(km) = e.km.trim().parse::<u32>() else {
                stato.errore("Km non validi: scrivi un numero intero");
                return;
            };
            e.p.giorno = giorno;
            e.p.km = km;
            let mut p = e.p.clone();
            if stato.esito(a.salva_percorso(&mut p), "Percorso salvato").is_some() {
                self.editor = None;
            }
        }
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    stato.esito(a.elimina_percorso(&c.uuid), "Percorso cancellato");
                    if self.editor.as_ref().is_some_and(|e| e.p.uuid == c.uuid) {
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
