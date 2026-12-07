//! Classe `PaginaAuto`: nelle Impostazioni, **l'auto propria** e le
//! **tabelle ACI** dei costi chilometrici. Le tabelle si scaricano dalla
//! pagina dell'ACI (indirizzo cambiabile) o si caricano da file Excel; la
//! tariffa di ogni auto si aggiorna da sola e si può sempre scrivere a mano.

use std::sync::mpsc::{channel, Receiver};

use eframe::egui::{self, RichText};
use notespese_core::aci::{self, ModelloAci};
use notespese_core::data::oggi;
use notespese_core::db::Archivio;
use notespese_core::modelli::{TariffaKm, Veicolo};

use super::{finestra_conferma, Conferma};
use crate::ui::{riquadro, PulsanteModifica, Icona, Icone, Stato, Tabella, Tema};

/// Chiave dell'impostazione con l'indirizzo della pagina ACI.
const CHIAVE_PAGINA: &str = "aci_pagina";

type Scaricate = Result<(i32, Vec<ModelloAci>, Vec<String>), String>;

/// Auto in modifica.
struct Editor {
    v: Veicolo,
    /// Marca scelta nella tabella ACI e filtro sul modello.
    marca: String,
    cerca: String,
    /// Tariffa scritta a mano: anno e valore («0,4637»).
    anno: i32,
    tariffa: String,
}

#[derive(Default)]
pub struct PaginaAuto {
    pagina: Option<String>,
    /// Anno da scaricare (0: il più recente sulla pagina).
    anno_tabelle: i32,
    in_arrivo: Option<Receiver<Scaricate>>,
    editor: Option<Editor>,
    conferma: Option<Conferma>,
}

fn euro_km(v: i64) -> String {
    format!("{},{:04}", v / 10000, v % 10000)
}

/// «0,4637» o «0.4637» in decimillesimi.
fn leggi_euro_km(t: &str) -> Option<i64> {
    let v: f64 = t.trim().replace(',', ".").parse().ok()?;
    (v > 0.0 && v < 10.0).then(|| (v * 10000.0).round() as i64)
}

impl PaginaAuto {
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) {
        // ---- tabelle ACI scaricate in sottofondo ----
        if let Some(rx) = &self.in_arrivo {
            match rx.try_recv() {
                Ok(Ok((anno, modelli, errori))) => {
                    self.in_arrivo = None;
                    match a.salva_modelli_aci(anno, &modelli) {
                        Ok(n) => {
                            let mut t = format!("Tabelle ACI {anno}: {} modelli; tariffe aggiornate: {n}", modelli.len());
                            if !errori.is_empty() {
                                t.push_str(&format!(" (non letti: {})", errori.join("; ")));
                            }
                            stato.ok(t);
                        }
                        Err(e) => stato.errore(e),
                    }
                }
                Ok(Err(e)) => {
                    self.in_arrivo = None;
                    stato.errore(format!("Tabelle ACI non scaricate: {e}"));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(300)),
                Err(_) => self.in_arrivo = None,
            }
        }

        ui.label(RichText::new("Tabelle ACI dei costi chilometrici").strong().size(17.0).color(Tema::BLU));
        ui.label(
            RichText::new("Ogni anno l'ACI pubblica il costo al km di ogni modello (colonna «costo km 15.000 km»): è la tariffa dei rimborsi.")
                .small()
                .weak(),
        );
        if let Ok(Some(anno)) = a.anno_aci_mancante() {
            ui.label(
                RichText::new(format!(
                    "Tabelle ACI del {anno} non ancora scaricate: le tariffe sono di un altro anno. Premi «Scarica tabelle ACI» qui sotto."
                ))
                .strong()
                .color(Tema::AVVISO),
            );
        }
        let pagina = self.pagina.get_or_insert_with(|| {
            a.impostazione(CHIAVE_PAGINA).ok().flatten().filter(|p| !p.is_empty()).unwrap_or_else(|| aci::PAGINA_PREDEFINITA.to_string())
        });
        ui.horizontal(|ui| {
            ui.label("Pagina ACI");
            let r = ui.add(egui::TextEdit::singleline(pagina).desired_width(420.0));
            if r.lost_focus() {
                let _ = a.imposta(CHIAVE_PAGINA, pagina.trim());
            }
            r.on_hover_text("Se l'ACI sposta la pagina, scrivi qui il nuovo indirizzo");
            if ui.button("Apri").on_hover_text("Apri la pagina nel browser").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(pagina.trim()));
            }
            if ui.small_button("Predefinita").clicked() {
                *pagina = aci::PAGINA_PREDEFINITA.to_string();
                let _ = a.imposta(CHIAVE_PAGINA, pagina);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Anno");
            let testo = if self.anno_tabelle == 0 { "il più recente".to_string() } else { self.anno_tabelle.to_string() };
            egui::ComboBox::from_id_salt("anno_aci").selected_text(testo).show_ui(ui, |ui| {
                ui.selectable_value(&mut self.anno_tabelle, 0, "il più recente");
                for anno in (2021..=oggi().anno + 1).rev() {
                    ui.selectable_value(&mut self.anno_tabelle, anno, anno.to_string());
                }
            });
            let libero = self.in_arrivo.is_none();
            if icone.pulsante(ui, Icona::Aggiungi, if libero { "Scarica tabelle ACI" } else { "Scarico…" }, libero).clicked() {
                let (tx, rx) = channel();
                let (p, anno) = (pagina.trim().to_string(), (self.anno_tabelle != 0).then_some(self.anno_tabelle));
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(aci::scarica_tabelle(&p, anno));
                    ctx.request_repaint();
                });
                self.in_arrivo = Some(rx);
            }
            if ui
                .button("Carica file Excel…")
                .on_hover_text("I file .xlsx scaricati dalla pagina ACI (l'anno si legge dal nome del file)")
                .clicked()
            {
                if let Some(file) = rfd::FileDialog::new().add_filter("Tabelle ACI (Excel)", &["xlsx"]).pick_files() {
                    carica_file(a, stato, &file);
                }
            }
        });
        let anni = a.anni_aci().unwrap_or_default();
        if anni.is_empty() {
            ui.label(RichText::new("Nessuna tabella ACI: scaricala o carica i file Excel.").color(Tema::AVVISO));
        }
        // per ogni anno, i tipi caricati: se ne manca uno, il modello può non esserci
        for anno in anni.iter().take(3) {
            let tipi = a.tipi_aci(*anno).unwrap_or_default();
            let testo = tipi.iter().map(|(t, n)| format!("{} {n}", if t.is_empty() { "altro" } else { t })).collect::<Vec<_>>().join(" · ");
            ui.label(RichText::new(format!("{anno}: {testo}")).small().color(Tema::INFO));
        }
        if !anni.is_empty() {
            ui.label(
                RichText::new("Se non trovi la tua auto, forse manca il suo file (es. benzina «fuori produzione»): «Scarica tabelle ACI» li prende tutti.")
                    .small()
                    .weak(),
            );
        }

        // ---- le mie auto ----
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Le mie auto").strong().size(17.0).color(Tema::BLU));
            if icone.pulsante(ui, Icona::Aggiungi, "Aggiungi auto", true).clicked() {
                self.editor = Some(Editor { v: Veicolo::default(), marca: String::new(), cerca: String::new(), anno: oggi().anno, tariffa: String::new() });
            }
        });
        let veicoli = a.veicoli().unwrap_or_default();
        let t = Tabella::new(&[
            ("", PulsanteModifica::LARGHEZZA),
            ("Tag", 100.0),
            ("Auto", 300.0),
            ("Targa", 90.0),
            ("Alimentazione", 170.0),
            ("Tariffe (€/km)", 300.0),
            ("", 30.0),
        ]);
        t.intestazione(ui);
        for (k, v) in veicoli.iter().enumerate() {
            let tariffe = a.tariffe(&v.uuid).unwrap_or_default();
            t.riga(ui, k, None, |ui| {
                Tabella::cella(ui, t.w(0), |ui| {
                    if PulsanteModifica::mostra(ui, icone, "l'auto") {
                        self.editor = Some(Editor { v: v.clone(), marca: String::new(), cerca: String::new(), anno: oggi().anno, tariffa: String::new() });
                    }
                });
                Tabella::testo(ui, t.w(1), &v.tag);
                Tabella::testo(ui, t.w(2), &v.descrizione);
                Tabella::testo(ui, t.w(3), &v.targa);
                Tabella::testo(ui, t.w(4), &v.alimentazione);
                let testo = tariffe
                    .iter()
                    .take(3)
                    .map(|x| format!("{}: {}{}", x.anno, euro_km(x.euro_km_10000), if x.fonte == "aci" { " ACI" } else { " a mano" }))
                    .collect::<Vec<_>>()
                    .join(" · ");
                Tabella::cella(ui, t.w(5), |ui| {
                    if tariffe.is_empty() {
                        ui.label(RichText::new("nessuna tariffa").color(Tema::ERRORE));
                    } else {
                        ui.label(testo);
                    }
                });
                Tabella::cella(ui, t.w(6), |ui| {
                    if Tabella::comandi_togli(ui, ("togli_auto", k), "Cancella l'auto") {
                        self.conferma = Some(Conferma {
                            testo: format!("Cancellare l'auto «{}»? I percorsi già scritti restano.", v.descrizione),
                            uuid: v.uuid.clone(),
                        });
                    }
                });
            });
        }
        if veicoli.is_empty() {
            ui.label(RichText::new("Nessuna auto: premi «Aggiungi auto».").weak());
        }

        // ---- auto in modifica ----
        let Some(e) = self.editor.as_mut() else { return };
        ui.add_space(8.0);
        let mut salva = false;
        let mut annulla = false;
        let mut salva_tariffa = false;
        riquadro(ui, if e.v.uuid.is_empty() { "Nuova auto" } else { "Modifica auto" }, |ui| {
            // marca dalla tendina, poi il modello si filtra da solo (tutti i file ACI caricati)
            let marche = a.marche_aci(None).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label("Marca");
                egui::ComboBox::from_id_salt("marca_aci")
                    .width(200.0)
                    .height(400.0)
                    .selected_text(if e.marca.is_empty() { "scegli…" } else { e.marca.as_str() })
                    .show_ui(ui, |ui| {
                        for m in &marche {
                            ui.selectable_value(&mut e.marca, m.clone(), m.as_str());
                        }
                    });
                ui.label("Modello");
                ui.add(egui::TextEdit::singleline(&mut e.cerca).hint_text("filtra, es. cx-3 2.0").desired_width(220.0));
                if marche.is_empty() {
                    ui.label(RichText::new("prima scarica le tabelle ACI").color(Tema::AVVISO));
                }
            });
            if !e.marca.is_empty() {
                let trovati = a.modelli_aci(&e.marca, &e.cerca, None).unwrap_or_default();
                ui.label(RichText::new(format!("{} modelli", trovati.len())).small().weak());
                egui::ScrollArea::vertical().id_salt("modelli_aci").max_height(220.0).show(ui, |ui| {
                    for m in &trovati {
                        let testo = format!("{} · {} · {} €/km", m.modello, m.alimentazione, euro_km(m.euro_km_10000));
                        if ui.selectable_label(e.v.id_aci == m.id && e.v.alimentazione == m.alimentazione, testo).clicked() {
                            // l'auto vera resta quella scritta, se diversa
                            if e.v.descrizione.trim().is_empty() || e.v.descrizione == e.v.modello_aci {
                                e.v.descrizione = m.descrizione();
                            }
                            e.v.modello_aci = m.descrizione();
                            e.v.id_aci = m.id.clone();
                            e.v.alimentazione = m.alimentazione.clone();
                        }
                    }
                    if trovati.is_empty() {
                        ui.label(RichText::new("Nessun modello con queste parole: prova a scriverne meno.").weak());
                    }
                });
            }
            egui::Grid::new("dati_auto").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("Auto").on_hover_text("La tua auto vera. Se non è nelle tabelle ACI scrivila qui e scegli sopra un modello equivalente");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut e.v.descrizione).desired_width(340.0));
                    if !e.v.id_aci.is_empty() {
                        ui.label(RichText::new(format!("ACI {}", e.v.id_aci)).small().color(Tema::OK))
                            .on_hover_text("Collegata alla tabella ACI: la tariffa si aggiorna ogni anno da sola");
                    }
                });
                ui.end_row();
                if !e.v.modello_aci.is_empty() {
                    ui.label("Tariffa ACI di");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&e.v.modello_aci).strong());
                        if e.v.equivalente() {
                            ui.label(RichText::new("modello equivalente: si stampa nella nota spese").small().color(Tema::AVVISO))
                                .on_hover_text("La tua auto non è nelle tabelle ACI: la tariffa viene da questo modello simile");
                        }
                    });
                    ui.end_row();
                }
                ui.label("Tag").on_hover_text("Un nome tuo per riconoscerla quando scegli l'auto nei percorsi");
                ui.add(egui::TextEdit::singleline(&mut e.v.tag).hint_text("Mia, Moglie, Muletto…").desired_width(160.0));
                ui.end_row();
                ui.label("Targa");
                ui.add(egui::TextEdit::singleline(&mut e.v.targa).desired_width(120.0));
                ui.end_row();
                ui.label("Alimentazione");
                ui.add(egui::TextEdit::singleline(&mut e.v.alimentazione).desired_width(220.0));
                ui.end_row();
                if !e.v.uuid.is_empty() {
                    ui.label("Tariffa a mano");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut e.anno).range(2015..=2100));
                        ui.add(egui::TextEdit::singleline(&mut e.tariffa).hint_text("0,4637").desired_width(80.0));
                        ui.label("€/km");
                        salva_tariffa = ui
                            .button("Salva tariffa")
                            .on_hover_text("Vale per quell'anno al posto della tabella ACI")
                            .clicked();
                    });
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                salva = icone.pulsante(ui, Icona::Matita, "Salva auto", true).clicked();
                annulla = ui.button("Annulla").clicked();
            });
        });
        if annulla {
            self.editor = None;
            return;
        }
        if salva_tariffa {
            match leggi_euro_km(&e.tariffa) {
                Some(v) => {
                    let t = TariffaKm { veicolo: e.v.uuid.clone(), anno: e.anno, euro_km_10000: v, fonte: "manuale".into() };
                    if stato.esito(a.salva_tariffa(&t), "Tariffa salvata").is_some() {
                        e.tariffa.clear();
                    }
                }
                None => stato.errore("Tariffa non valida: scrivi gli euro al km, es. 0,4637"),
            }
        }
        if salva {
            let mut v = e.v.clone();
            if stato.esito(a.salva_veicolo(&mut v), "Auto salvata").is_some() {
                // la tariffa dalle tabelle ACI già scaricate
                let _ = a.tariffe_da_aci();
                self.editor = None;
            }
        }
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    stato.esito(a.elimina_veicolo(&c.uuid), "Auto cancellata");
                    self.conferma = None;
                }
                Some(false) => self.conferma = None,
                None => {}
            }
        }
    }
}

/// Carica tabelle ACI da file Excel scelti a mano (l'anno dal nome del file).
fn carica_file(a: &Archivio, stato: &mut Stato, file: &[std::path::PathBuf]) {
    let mut per_anno: std::collections::BTreeMap<i32, Vec<ModelloAci>> = Default::default();
    let mut errori = Vec::new();
    for f in file {
        let nome = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Some(anno) = aci::anno_nel_nome(&nome) else {
            errori.push(format!("{nome}: nel nome manca l'anno"));
            continue;
        };
        match std::fs::read(f).map_err(|e| e.to_string()).and_then(|d| aci::leggi_tabella(&d, &nome, anno)) {
            Ok(m) => per_anno.entry(anno).or_default().extend(m),
            Err(e) => errori.push(e),
        }
    }
    let mut fatti = Vec::new();
    for (anno, modelli) in &per_anno {
        match a.salva_modelli_aci(*anno, modelli) {
            Ok(n) => fatti.push(format!("{anno}: {} modelli, tariffe aggiornate {n}", modelli.len())),
            Err(e) => errori.push(e),
        }
    }
    if errori.is_empty() {
        stato.ok(format!("Tabelle ACI caricate · {}", fatti.join(" · ")));
    } else {
        stato.errore(format!("{} · {}", fatti.join(" · "), errori.join(" · ")));
    }
}
