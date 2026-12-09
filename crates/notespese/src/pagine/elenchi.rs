//! Classe [`PaginaElenchi`]: impostazioni e **tabelle di riferimento**
//! (categorie, natura dell'intervento, tipi di assenza, mezzi, persone,
//! clienti).
//!
//! Come in PERES: frecce su/giù a sinistra accanto alla X per l'ordine;
//! rinominare una voce la rinomina ovunque (i dati la collegano con l'UUID);
//! cancellarla pulisce tutti i riferimenti.

use std::path::Path;

use eframe::egui::{self, RichText};
use notespese_core::db::Archivio;
use notespese_core::modelli::{Elenco, Voce};

use super::auto::PaginaAuto;
use super::carte_aziendali::PaginaCarteAziendali;
use super::festivi::PaginaFestivi;
use super::pulizia::PaginaPulizia;
use super::paesi_valute::PaginaCodici;
use super::{finestra_conferma, Conferma};
use crate::ui::tendina::TipoCodice;
use crate::ui::{titolo, AzioneRiga, Divisore, Icona, Icone, Stato, Tabella, Tema};

/// Larghezza della parte di sinistra (elenco delle tabelle), regolabile.
const LATI: Divisore = Divisore::new("impostazioni.sinistra", 260.0, 160.0);

pub struct PaginaElenchi {
    elenco: Elenco,
    /// Voci in modifica (si salvano quando il campo perde il fuoco).
    voci: Vec<Voce>,
    caricato: Option<Elenco>,
    nuova: String,
    conferma: Option<Conferma>,
    /// Paesi o valute scelti nell'elenco di sinistra (al posto delle voci).
    codici_scelti: Option<TipoCodice>,
    codici: PaginaCodici,
    /// «Auto propria e tabelle ACI» scelta nell'elenco di sinistra.
    auto_scelta: bool,
    auto: PaginaAuto,
    /// «Festivi aziendali» (patrono…) scelti nell'elenco di sinistra.
    festivi_scelti: bool,
    festivi: PaginaFestivi,
    /// «Carte aziendali» (ultime 4 cifre) scelte nell'elenco di sinistra.
    carte_scelte: bool,
    carte: PaginaCarteAziendali,
    /// «Pulizia dei dati di prova» scelta nell'elenco di sinistra.
    pulizia_scelta: bool,
    pulizia: PaginaPulizia,
    /// Nome dell'utente di questo PC in modifica (`None`: non caricato).
    nome_utente: Option<String>,
    /// Indirizzo del server in modifica (`None`: non caricato).
    server_url: Option<String>,
    /// «Attiva questo PC» (finché non è attivato dal server).
    attivazione: super::Attivazione,
}

impl Default for PaginaElenchi {
    fn default() -> Self {
        PaginaElenchi {
            elenco: Elenco::Categorie,
            voci: Vec::new(),
            caricato: None,
            nuova: String::new(),
            conferma: None,
            codici_scelti: None,
            codici: PaginaCodici::default(),
            auto_scelta: false,
            auto: PaginaAuto::default(),
            festivi_scelti: false,
            festivi: PaginaFestivi::default(),
            carte_scelte: false,
            carte: PaginaCarteAziendali::default(),
            pulizia_scelta: false,
            pulizia: PaginaPulizia::default(),
            nome_utente: None,
            server_url: None,
            attivazione: super::Attivazione::default(),
        }
    }
}

impl PaginaElenchi {
    fn ricarica(&mut self, a: &Archivio) {
        self.voci = a.voci(self.elenco).unwrap_or_default();
        self.caricato = Some(self.elenco);
    }

    pub fn mostra(
        &mut self,
        ui: &mut egui::Ui,
        a: &Archivio,
        icone: &Icone,
        stato: &mut Stato,
        cartella: &Path,
    ) {
        titolo(ui, icone, Icona::Ingranaggi, "Impostazioni");
        ui.label(
            RichText::new(format!(
                "Database: {}   ·   dispositivo {}",
                cartella.join("notespese.db").display(),
                &a.dispositivo[..8.min(a.dispositivo.len())]
            ))
            .small()
            .weak(),
        );
        ui.add_space(6.0);
        // ---- utente di questo PC ----
        let utente = a.utente().ok().flatten();
        let dal_server = a.utente_dal_server().unwrap_or(false);
        let mut salvato = false;
        let nome = self
            .nome_utente
            .get_or_insert_with(|| utente.as_ref().map(|u| u.nome.clone()).unwrap_or_default());
        ui.horizontal(|ui| {
            ui.label(RichText::new("Utente di questo PC").strong().color(Tema::BLU));
            if dal_server {
                ui.label(RichText::new(nome.as_str()).strong())
                    .on_hover_text("Il nome si cambia solo dal server");
                ui.label(RichText::new("attivato dal server").small().color(Tema::OK));
            } else {
                ui.label(RichText::new("solo per provare:").small().weak());
                let r = ui.add(egui::TextEdit::singleline(nome).desired_width(260.0));
                let invio = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let cambiato = utente.as_ref().map(|u| u.nome != *nome).unwrap_or(true);
                if (ui.add_enabled(cambiato, egui::Button::new("Salva")).clicked() || (invio && cambiato))
                    && stato.esito(a.imposta_utente(nome), "Utente salvato").is_some()
                {
                    salvato = true;
                }
            }
        });
        if salvato {
            self.nome_utente = None;
        }
        ui.label(
            RichText::new("Il programma è di una sola persona: trasferte, spese e ore sono sue. L'utente lo dà il server, con l'attivazione del PC.")
                .small()
                .weak(),
        );
        if !dal_server {
            // ---- attiva questo PC (comprende l'indirizzo del server) ----
            ui.add_space(4.0);
            ui.label(RichText::new("Attiva questo PC").strong().color(Tema::BLU));
            if self.attivazione.mostra(ui, a, stato) {
                self.nome_utente = None;
                self.server_url = None;
            }
            ui.add_space(8.0);
        } else {
        egui::CollapsingHeader::new("Attiva di nuovo con un altro codice").id_salt("riattiva").show(ui, |ui| {
            ui.label(RichText::new("Serve se l'amministratore ha bloccato questo PC o lo assegna a un'altra persona.").small().weak());
            if self.attivazione.mostra(ui, a, stato) {
                self.nome_utente = None;
                self.server_url = None;
            }
        });
        // ---- indirizzo del server ----
        let url = self.server_url.get_or_insert_with(|| a.server_url().unwrap_or_default());
        let mut salva_url = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Server").strong().color(Tema::BLU));
            let r = ui.add(egui::TextEdit::singleline(url).desired_width(260.0));
            salva_url = r.lost_focus();
            if ui.small_button("Prova").on_hover_text("Server di prova su questo PC").clicked() {
                *url = notespese_core::db::SERVER_PREDEFINITO.to_string();
                salva_url = true;
            }
        });
        if salva_url && a.server_url().ok().as_deref() != Some(url.trim().trim_end_matches('/')) {
            let testo = url.clone();
            if stato.esito(a.imposta_server_url(&testo), "Indirizzo del server salvato").is_none() {
                self.server_url = None;
            }
        }
        ui.add_space(8.0);
        }
        if self.elenco == Elenco::Persone {
            self.elenco = Elenco::Categorie;
        }
        if self.caricato != Some(self.elenco) {
            self.ricarica(a);
        }
        // due parti affiancate, la barra in mezzo regola la larghezza
        let tutta = ui.available_width();
        let larga = LATI.altezza(ui, a).min(tutta - 320.0).max(160.0);
        let alto = ui.cursor().top();
        let mut sinistra_fine = 0.0;
        let mut basso = alto;
        ui.horizontal_top(|ui| {
            // ---- quali elenchi ----
            let r = ui.allocate_ui_with_layout(egui::vec2(larga, ui.available_height()), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(larga);
            ui.label(RichText::new("Tabelle di riferimento").strong().color(Tema::BLU));
            // le persone non si gestiscono qui: c'è solo l'utente di questo PC
            for e in Elenco::TUTTI.into_iter().filter(|e| *e != Elenco::Persone) {
                if ui
                    .selectable_label(self.codici_scelti.is_none() && !self.auto_scelta && !self.festivi_scelti && !self.carte_scelte && !self.pulizia_scelta && self.elenco == e, e.nome())
                    .clicked()
                {
                    self.elenco = e;
                    self.codici_scelti = None;
                    self.auto_scelta = false;
                    self.festivi_scelti = false;
                    self.carte_scelte = false;
                    self.pulizia_scelta = false;
                }
            }
            for (tipo, nome) in [(TipoCodice::Paese, "Paesi (valuta, fuso, alfabeto)"), (TipoCodice::Valuta, "Valute")] {
                if ui.selectable_label(self.codici_scelti == Some(tipo), nome).clicked() {
                    self.codici_scelti = Some(tipo);
                    self.auto_scelta = false;
                    self.festivi_scelti = false;
                    self.carte_scelte = false;
                    self.pulizia_scelta = false;
                }
            }
            ui.add_space(6.0);
            if ui.selectable_label(self.auto_scelta, "Auto propria e tabelle ACI").clicked() {
                self.auto_scelta = true;
                self.codici_scelti = None;
                self.festivi_scelti = false;
                self.carte_scelte = false;
                self.pulizia_scelta = false;
            }
            if ui.selectable_label(self.carte_scelte, "Carte aziendali").clicked() {
                self.carte_scelte = true;
                self.pulizia_scelta = false;
                self.festivi_scelti = false;
                self.auto_scelta = false;
                self.codici_scelti = None;
            }
            if ui.selectable_label(self.festivi_scelti, "Festivi aziendali (patrono)").clicked() {
                self.festivi_scelti = true;
                self.carte_scelte = false;
                self.pulizia_scelta = false;
                self.auto_scelta = false;
                self.codici_scelti = None;
            }
            ui.add_space(10.0);
            if ui.selectable_label(self.pulizia_scelta, "Pulizia dei dati di prova").clicked() {
                self.pulizia_scelta = true;
                self.carte_scelte = false;
                self.festivi_scelti = false;
                self.auto_scelta = false;
                self.codici_scelti = None;
            }
            });
            sinistra_fine = r.response.rect.right();
            basso = basso.max(r.response.rect.bottom());
            ui.add_space(14.0);
            let r = ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.parte_destra(ui, a, icone, stato),
            );
            basso = basso.max(r.response.rect.bottom());
        });
        let spazio = ui.spacing().item_spacing.x;
        let rect = egui::Rect::from_min_max(
            egui::pos2(sinistra_fine + spazio, alto),
            egui::pos2(sinistra_fine + spazio + 14.0, basso.max(alto + 200.0)),
        );
        LATI.maniglia_laterale(ui, a, rect, tutta - 320.0);
    }

    /// Parte di destra: l'elenco scelto a sinistra.
    fn parte_destra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) {
            if self.auto_scelta {
                self.auto.mostra(ui, a, icone, stato);
                return;
            }
            if self.festivi_scelti {
                self.festivi.mostra(ui, a, icone, stato);
                return;
            }
            if self.carte_scelte {
                self.carte.mostra(ui, a, icone, stato);
                return;
            }
            if self.pulizia_scelta {
                self.pulizia.mostra(ui, a, icone, stato);
                return;
            }
            if let Some(tipo) = self.codici_scelti {
                self.codici.mostra(ui, a, icone, stato, tipo);
                return;
            }

            // ---- voci dell'elenco scelto ----
            ui.label(RichText::new(self.elenco.nome()).strong().size(17.0).color(Tema::BLU));
            let extra = self.elenco.titolo_extra();
            let mut colonne = vec![("", 90.0), ("Nome", 260.0)];
            if !extra.is_empty() {
                colonne.push((extra, 320.0));
            }
            let t = Tabella::new(&colonne);
            t.intestazione(ui);
            let n = self.voci.len();
            let mut azione: Option<(usize, AzioneRiga)> = None;
            let mut da_salvare: Option<usize> = None;
            for i in 0..n {
                t.riga(ui, i, None, |ui| {
                    Tabella::cella(ui, t.w(0), |ui| {
                        ui.horizontal(|ui| {
                            if let Some(az) =
                                Tabella::comandi(ui, ("voce", i), i == 0, i + 1 == n, "Cancella la voce")
                            {
                                azione = Some((i, az));
                            }
                        });
                    });
                    if Tabella::campo(ui, t.w(1), &mut self.voci[i].nome).lost_focus() {
                        da_salvare = Some(i);
                    }
                    if !extra.is_empty() && Tabella::campo(ui, t.w(2), &mut self.voci[i].extra).lost_focus() {
                        da_salvare = Some(i);
                    }
                });
            }
            if let Some(i) = da_salvare {
                let mut v = self.voci[i].clone();
                if v.nome.trim().is_empty() {
                    stato.errore("Il nome non può essere vuoto");
                    self.ricarica(a);
                } else {
                    let r = a.salva_voce(self.elenco, &mut v);
                    stato.esito(r, "Voce salvata (rinominata ovunque)");
                }
            }
            match azione {
                Some((i, AzioneRiga::Su)) | Some((i, AzioneRiga::Giu)) => {
                    let su = matches!(azione, Some((_, AzioneRiga::Su)));
                    let r = a.sposta_voce(self.elenco, &self.voci[i].uuid, su);
                    stato.esito(r, "Ordine cambiato");
                    self.ricarica(a);
                }
                Some((i, AzioneRiga::Togli)) => {
                    self.conferma = Some(Conferma {
                        testo: format!(
                            "Cancellare «{}»? Dove è usata, la voce viene tolta.",
                            self.voci[i].nome
                        ),
                        uuid: self.voci[i].uuid.clone(),
                    });
                }
                None => {}
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.nuova)
                        .hint_text("nuova voce")
                        .desired_width(260.0),
                );
                let invio = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (icone.pulsante(ui, Icona::Aggiungi, "Aggiungi", true).clicked() || invio)
                    && !self.nuova.trim().is_empty()
                {
                    let mut v = Voce {
                        nome: self.nuova.trim().to_string(),
                        ..Default::default()
                    };
                    let r = a.salva_voce(self.elenco, &mut v);
                    if stato.esito(r, "Voce aggiunta").is_some() {
                        self.nuova.clear();
                        self.ricarica(a);
                    }
                }
            });
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        self.codici.finestre(ctx, a, stato);
        self.auto.finestre(ctx, a, stato);
        self.festivi.finestre(ctx, a, stato);
        self.carte.finestre(ctx, a, stato);
        self.pulizia.finestre(ctx, a, stato);
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    match a.elimina_voce(self.elenco, &c.uuid) {
                        Ok(n) => stato.ok(format!("Voce cancellata; riferimenti tolti: {n}")),
                        Err(e) => stato.errore(e),
                    }
                    self.conferma = None;
                    self.ricarica(a);
                }
                Some(false) => self.conferma = None,
                None => {}
            }
        }
    }
}
