//! Pagina **Carta aziendale**: si carica l'estratto conto della banca
//! (Excel) e, **trasferta per trasferta** (la stessa scelta in Spese), ogni
//! movimento dei suoi giorni si abbina alla spesa pagata con la carta.
//!
//! * abbinata: la spesa prende gli euro veri della banca (il cambio giusto);
//! * senza spesa (manca lo scontrino): un clic la crea nella trasferta,
//!   segnata «senza scontrino»; oppure si collega a mano a una sua spesa, o
//!   si ignora;
//! * i movimenti fuori da ogni trasferta (es. prima del programma) non si vedono;
//! * trasferta chiusa o inviata: la nota spese non si tocca, si segnalano
//!   solo le differenze;
//! * in fondo, le spese della carta che la banca non ha (ancora) addebitato.

use std::collections::HashMap;

use eframe::egui::{self, RichText};
use notespese_core::banca;
use notespese_core::db::Archivio;
use notespese_core::modelli::{formato_importo, MovimentoCarta, Spesa, StatoTrasferta, Trasferta};

use super::scegli_trasferta;
use crate::ui::{titolo, Icona, Icone, Stato, Tabella, Tema};

/// Quello che la pagina mostra, ricaricato dopo ogni modifica.
struct Dati {
    /// Trasferta di questi dati.
    trasferta: Trasferta,
    /// Movimenti dei giorni della trasferta.
    movimenti: Vec<MovimentoCarta>,
    /// Spese della carta (per descrivere quelle abbinate).
    spese: HashMap<String, Spesa>,
    /// Per ogni movimento libero: spese della trasferta da collegare a mano.
    vicine: HashMap<String, Vec<Spesa>>,
    senza_movimento: Vec<Spesa>,
    /// Movimenti caricati in tutto (anche fuori dalla trasferta).
    in_tutto: usize,
}

#[derive(Default)]
pub struct PaginaCarta {
    anche_chiuse: bool,
    mostra_ignorati: bool,
}

impl PaginaCarta {
    fn carica(a: &Archivio, t: Trasferta) -> Dati {
        let movimenti = a.movimenti_della_trasferta(&t.uuid).unwrap_or_default();
        let spese: HashMap<String, Spesa> = a.spese_carta_aziendale().unwrap_or_default().into_iter().map(|s| (s.uuid.clone(), s)).collect();
        let mut vicine = HashMap::new();
        for m in movimenti.iter().filter(|m| m.spesa.is_empty() && !m.ignorato && m.euro > 0) {
            vicine.insert(m.uuid.clone(), a.spese_vicine(m, &t.uuid).unwrap_or_default());
        }
        Dati {
            senza_movimento: a.spese_carta_senza_movimento(&t.uuid).unwrap_or_default(),
            in_tutto: a.movimenti_carta().map(|m| m.len()).unwrap_or(0),
            trasferta: t,
            movimenti,
            spese,
            vicine,
        }
    }

    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato, trasferta: &mut String) {
        titolo(ui, icone, Icona::Foglio, "Carta aziendale");
        ui.label(
            RichText::new(
                "Carica l'estratto conto della carta (il file Excel «Lista Movimenti» della banca). Per la trasferta scelta si vedono i movimenti dei suoi giorni: ognuno si abbina alla spesa pagata con la carta, che prende gli euro veri addebitati dalla banca.",
            )
            .small()
            .weak(),
        );
        ui.add_space(6.0);
        let Some(tr) = scegli_trasferta(ui, a, trasferta, &mut self.anche_chiuse) else {
            return;
        };
        ui.horizontal(|ui| {
            if icone.pulsante(ui, Icona::Foglio, "Carica estratto conto…", true).on_hover_text("File .xlsx scaricato dal sito della banca").clicked() {
                if let Some(file) = rfd::FileDialog::new().add_filter("Estratto conto (Excel)", &["xlsx"]).pick_file() {
                    match std::fs::read(&file).map_err(|e| e.to_string()).and_then(|d| banca::leggi_estratto_conto(&d)) {
                        Ok(e) => {
                            if let Some((nuovi, gia, abbinati)) = stato.esito(a.importa_movimenti(&e.movimenti), "") {
                                stato.ok(format!(
                                    "Carta {} ({}): {} movimenti nuovi, {} già caricati; abbinati ora {}",
                                    e.carta, e.intestatario, nuovi, gia, abbinati
                                ));
                            }
                        }
                        Err(e) => stato.errore(format!("Estratto conto non letto: {e}")),
                    }
                }
            }
            if ui.button("Abbina di nuovo").on_hover_text("Cerca la spesa per i movimenti ancora liberi (dopo aver aggiunto spese)").clicked() {
                if let Some(n) = stato.esito(a.abbina_movimenti(), "") {
                    stato.ok(format!("Abbinati {n} movimenti"));
                }
            }
            ui.checkbox(&mut self.mostra_ignorati, "mostra gli ignorati");
        });
        // si rilegge ogni volta: le spese si possono cambiare nella pagina Spese
        let dati = Self::carica(a, tr);
        self.tabella_movimenti(ui, a, stato, &dati);
    }

    fn tabella_movimenti(&mut self, ui: &mut egui::Ui, a: &Archivio, stato: &mut Stato, d: &Dati) {
        let aperta = d.trasferta.stato == StatoTrasferta::Aperta;
        let (da, al) = Archivio::periodo_carta(&d.trasferta);
        if !aperta {
            ui.label(
                RichText::new("Trasferta chiusa o inviata: la nota spese non si cambia. Si vedono solo gli abbinamenti e le differenze con la banca.")
                    .strong()
                    .color(Tema::AVVISO),
            );
        }
        if d.movimenti.is_empty() {
            ui.add_space(8.0);
            let testo = if d.in_tutto == 0 {
                "Nessun movimento: carica l'estratto conto della carta.".to_string()
            } else {
                format!("Nessun movimento della carta dal {} al {}: carica l'estratto conto di quei giorni.", da.formato_it(), al.formato_it())
            };
            ui.label(RichText::new(testo).weak());
            return;
        }
        let abbinati = d.movimenti.iter().filter(|m| !m.spesa.is_empty()).count();
        let ignorati = d.movimenti.iter().filter(|m| m.ignorato).count();
        let liberi = d.movimenti.iter().filter(|m| m.spesa.is_empty() && !m.ignorato && m.euro > 0).count();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} movimenti dal {} al {}", d.movimenti.len(), da.formato_it(), al.formato_it())).strong());
            ui.label(RichText::new(format!("· {abbinati} abbinati")).color(Tema::OK));
            if liberi > 0 {
                ui.label(RichText::new(format!("· {liberi} senza scontrino")).strong().color(Tema::AVVISO));
            }
            if ignorati > 0 {
                ui.label(RichText::new(format!("· {ignorati} ignorati")).color(Tema::INFO));
            }
        });
        ui.add_space(4.0);
        let t = Tabella::new(&[
            ("Data", 82.0),
            ("Descrizione", 210.0),
            ("Importo", 112.0),
            ("Euro", 86.0),
            ("Cambio", 72.0),
            ("Spesa abbinata", 330.0),
            ("Cosa fare", 420.0),
        ]);
        t.intestazione(ui);
        let mostra_ignorati = self.mostra_ignorati;
        for (k, m) in d.movimenti.iter().filter(|m| mostra_ignorati || !m.ignorato).enumerate() {
            let libero = m.spesa.is_empty() && !m.ignorato && m.euro > 0;
            let sfondo = libero.then_some(Tema::DA_VERIFICARE);
            t.riga(ui, k, sfondo, |ui| {
                Tabella::testo(ui, t.w(0), &m.data.formato_it());
                Tabella::testo(ui, t.w(1), &m.descrizione);
                Tabella::testo(ui, t.w(2), &format!("{} {}", formato_importo(m.importo, 2), m.valuta));
                Tabella::cella(ui, t.w(3), |ui| {
                    ui.label(RichText::new(format!("{} €", formato_importo(m.euro * 10, 2))).strong());
                });
                Tabella::testo(ui, t.w(4), &if m.valuta == "EUR" { String::new() } else { format!("{:.4}", m.cambio()).replace('.', ",") });
                // ---- stato ----
                Tabella::cella(ui, t.w(5), |ui| {
                    if m.ignorato {
                        ui.label(RichText::new("Ignorato").color(Tema::INFO));
                    } else if m.euro <= 0 {
                        ui.label(RichText::new("Accredito (rimborso della banca)").color(Tema::INFO));
                    } else if let Some(sp) = d.spese.get(&m.spesa) {
                        let euro_nota = sp.euro_centesimi();
                        if euro_nota == m.euro {
                            ui.label(RichText::new(format!("{} · {}", sp.data.formato_it(), sp.esercente)).color(Tema::OK))
                                .on_hover_text("Gli euro della spesa sono quelli della banca");
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} · nota {} €, banca {} €",
                                    sp.data.formato_it(),
                                    sp.esercente,
                                    formato_importo(euro_nota * 10, 2),
                                    formato_importo(m.euro * 10, 2)
                                ))
                                .color(Tema::AVVISO),
                            )
                            .on_hover_text(if aperta {
                                "La spesa è stata cambiata dopo l'abbinamento: «Scollega» e collegala di nuovo per prendere gli euro della banca"
                            } else {
                                "La nota spese è chiusa: la spesa tiene il suo cambio"
                            });
                        }
                    } else if !m.spesa.is_empty() {
                        ui.label(RichText::new("Spesa non più della carta aziendale").color(Tema::AVVISO));
                    } else {
                        ui.label(RichText::new("Manca lo scontrino").strong().color(Tema::AVVISO));
                    }
                });
                // ---- azioni ----
                Tabella::cella(ui, t.w(6), |ui| {
                    ui.horizontal(|ui| {
                        if m.ignorato {
                            if ui.small_button("Ripristina").clicked() {
                                stato.esito(a.ignora_movimento(&m.uuid, false), "Movimento ripristinato");
                            }
                            return;
                        }
                        if !m.spesa.is_empty() {
                            if ui.small_button("Scollega").on_hover_text("Toglie l'abbinamento: la spesa resta com'è").clicked() {
                                stato.esito(a.scollega_movimento(&m.uuid), "Abbinamento tolto");
                            }
                            return;
                        }
                        if m.euro <= 0 || !aperta {
                            if !aperta {
                                ui.label(RichText::new("nota chiusa").small().weak());
                            }
                            if ui.small_button("Ignora").clicked() {
                                stato.esito(a.ignora_movimento(&m.uuid, true), "Movimento ignorato");
                            }
                            return;
                        }
                        // crea la spesa in questa trasferta
                        if ui
                            .button(RichText::new("Crea spesa").strong())
                            .on_hover_text("Spesa della carta aziendale in questa trasferta, con data, esercente e importo del movimento, segnata «senza scontrino»")
                            .clicked()
                        {
                            if stato.esito(a.crea_spesa_da_movimento(&m.uuid, &d.trasferta.uuid), "").is_some() {
                                stato.ok(format!("Spesa «{}» creata: completa la categoria nella pagina Spese", m.descrizione));
                            }
                        }
                        // oppure collegala a mano a una spesa vicina
                        let vicine = d.vicine.get(&m.uuid).map(Vec::as_slice).unwrap_or(&[]);
                        if !vicine.is_empty() {
                            egui::ComboBox::from_id_salt(("collega_movimento", &m.uuid))
                                .width(110.0)
                                .selected_text("Collega a…")
                                .show_ui(ui, |ui| {
                                    for sp in vicine {
                                        let testo = format!("{} · {} · {} {}", sp.data.formato_it(), sp.esercente, formato_importo(sp.importo, 2), sp.valuta);
                                        if ui.selectable_label(false, testo).clicked() {
                                            stato.esito(a.collega_movimento(&m.uuid, &sp.uuid), "Collegato");
                                        }
                                    }
                                })
                                .response
                                .on_hover_text("Spese della carta aziendale di questa trasferta non ancora abbinate");
                        }
                        if ui.small_button("Ignora").on_hover_text("Non è una spesa di trasferta").clicked() {
                            stato.esito(a.ignora_movimento(&m.uuid, true), "Movimento ignorato");
                        }
                    });
                });
            });
        }

        // ---- spese della carta che la banca non ha ----
        if !d.senza_movimento.is_empty() {
            ui.add_space(14.0);
            ui.label(RichText::new("Spese della trasferta con la carta aziendale che non sono nell'estratto conto").strong().size(16.0).color(Tema::BLU));
            ui.label(
                RichText::new("Nel periodo dei movimenti caricati. Forse sono state pagate in un altro modo (controlla il pagamento nella spesa) o la banca non le ha ancora addebitate.")
                    .small()
                    .weak(),
            );
            let t = Tabella::new(&[("Data", 81.0), ("Esercente", 211.0), ("Importo", 111.0), ("Euro", 87.0)]);
            t.intestazione(ui);
            for (k, sp) in d.senza_movimento.iter().enumerate() {
                t.riga(ui, k, None, |ui| {
                    Tabella::testo(ui, t.w(0), &sp.data.formato_it());
                    Tabella::testo(ui, t.w(1), &sp.esercente);
                    Tabella::testo(ui, t.w(2), &format!("{} {}", formato_importo(sp.importo, 2), sp.valuta));
                    Tabella::testo(ui, t.w(3), &format!("{} €", formato_importo(sp.euro_centesimi() * 10, 2)));
                });
            }
        }
    }
}
