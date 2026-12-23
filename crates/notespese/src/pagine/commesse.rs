//! Classe [`PaginaCommesse`]: elenco delle commesse, dati della commessa
//! scelta e le sue trasferte (una per viaggio e per persona = una nota spese).

use eframe::egui::{self, RichText};
use notespese_core::data::{oggi, Data};
use notespese_core::db::Archivio;
use notespese_core::modelli::*;

use super::{finestra_conferma, Conferma};
use crate::ui::copia;
use crate::ui::tendina::{self, NuovaVoce, NuovoCodice, TipoCodice};
use crate::ui::{
    campo_data, riquadro, sezione, titolo, titolo_sezione, Divisore, Icona, Icone,
    PulsanteModifica, Stato, Tabella, Tema,
};

/// Altezza dell'elenco delle commesse (si regola con la barra sotto).
const COMMESSE: Divisore = Divisore::new("commesse.elenco", 220.0, 80.0);

/// Trasferta in modifica, con le date come testo (`gg/mm/aaaa`).
struct EditorTrasferta {
    t: Trasferta,
    partenza: String,
    ritorno: String,
}

impl EditorTrasferta {
    fn da(t: Trasferta) -> Self {
        EditorTrasferta {
            partenza: t.partenza.formato_it(),
            ritorno: t.ritorno.map(|d| d.formato_it()).unwrap_or_default(),
            t,
        }
    }
}

#[derive(Default)]
pub struct PaginaCommesse {
    cerca: String,
    anche_chiuse: bool,
    /// Commessa scelta nell'elenco (se ne vedono le trasferte).
    scelta: String,
    /// Commessa in modifica (UUID vuoto = nuova): il riquadro aperto.
    commessa: Option<Commessa>,
    trasferta: Option<EditorTrasferta>,
    nuova_voce: NuovaVoce,
    nuovo_codice: NuovoCodice,
    conferma_commessa: Option<Conferma>,
    /// Commessa del server scelta per collegarci la provvisoria in modifica.
    collega_a: String,
    /// Conferma del collegamento: (provvisoria, commessa del server).
    conferma_collega: Option<(Conferma, String)>,
    conferma_trasferta: Option<Conferma>,
    /// Ultima trasferta salvata o aperta (resta scelta anche a riquadro chiuso).
    ultima_trasferta: String,
    /// Sotto l'elenco: tutte le trasferte in ordine di data (invece di quelle
    /// della commessa scelta).
    tutte: bool,
}

/// Nome di una voce dall'UUID.
fn nome(voci: &[Voce], uuid: &str) -> String {
    voci.iter()
        .find(|v| v.uuid == uuid)
        .map(|v| v.nome.clone())
        .unwrap_or_default()
}

impl PaginaCommesse {
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) {
        titolo(ui, icone, Icona::Cartella, "Commesse e trasferte");
        let clienti = a.voci(Elenco::Clienti).unwrap_or_default();
        let paesi: Vec<(String, String)> = a
            .paesi()
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.codice, p.nome))
            .collect();
        let commesse = a.commesse(self.anche_chiuse).unwrap_or_default();
        // nessuna commessa scelta: si sceglie la prima, così si vedono subito le sue trasferte
        if !commesse.iter().any(|c| c.uuid == self.scelta) {
            self.scelta = commesse.first().map(|c| c.uuid.clone()).unwrap_or_default();
        }

        ui.horizontal(|ui| {
            if icone
                .pulsante(ui, Icona::Aggiungi, "Nuova commessa", true)
                .clicked()
            {
                self.commessa = Some(Commessa::default());
                self.trasferta = None;
            }
            ui.label("Cerca");
            ui.add(egui::TextEdit::singleline(&mut self.cerca).desired_width(200.0));
            ui.checkbox(&mut self.anche_chiuse, "anche chiuse e inviate");
            ui.separator();
            ui.label("Sotto vedi:");
            ui.selectable_value(&mut self.tutte, false, "le trasferte della commessa scelta");
            ui.selectable_value(
                &mut self.tutte,
                true,
                "tutte le trasferte, in ordine di data",
            );
        });
        ui.add_space(4.0);

        // ---- elenco delle commesse ----
        let altezza = COMMESSE.altezza(ui, a);
        sezione(
            ui,
            |ui| titolo_sezione(ui, "Commesse"),
            |ui| {
                let t = Tabella::new(&[
                    ("", PulsanteModifica::LARGHEZZA),
                    // pallino: una sola commessa scelta, quella delle trasferte qui sotto
                    ("Scelta", 56.0),
                    ("Commessa", 110.0),
                    ("Cliente", 240.0),
                    ("Luogo", 200.0),
                    ("Paese", 70.0),
                    ("Stato", 150.0),
                    ("Trasferte", 80.0),
                ]);
                let filtro = self.cerca.to_lowercase();
                let scelta = self.scelta.clone();
                egui::ScrollArea::vertical()
                    .id_salt("elenco_commesse")
                    .max_height(altezza)
                    .min_scrolled_height(altezza)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        t.intestazione(ui);
                        let mut k = 0;
                        for c in &commesse {
                            // sul PC il cliente è una voce; nelle commesse del server è già il nome
                            let cliente = a.nome_cliente(c);
                            let testo = format!("{} {} {} {}", c.numero, cliente, c.luogo, c.paese)
                                .to_lowercase();
                            if !filtro.is_empty() && !testo.contains(&filtro) {
                                continue;
                            }
                            let sfondo = (c.uuid == scelta).then_some(Tema::RIGA_SCELTA);
                            t.riga(ui, k, sfondo, |ui| {
                                // penna: apre il riquadro per modificare la commessa
                                Tabella::cella(ui, t.w(0), |ui| {
                                    if c.server {
                                        // commessa del server: il nome lo decide l'ufficio
                                        ui.label(RichText::new("server").small().weak()).on_hover_text(
                                            "Commessa del server: uguale per tutti, si cambia solo dall'ufficio",
                                        );
                                    } else if PulsanteModifica::mostra(ui, icone, "la commessa") {
                                        self.scelta = c.uuid.clone();
                                        self.commessa = Some(c.clone());
                                        self.trasferta = None;
                                        self.tutte = false;
                                    }
                                });
                                // pallino: la commessa scelta si vede subito
                                Tabella::cella(ui, t.w(1), |ui| {
                                    if ui
                                        .radio(c.uuid == scelta, "")
                                        .on_hover_text("Scegli questa commessa: qui sotto le sue trasferte")
                                        .clicked()
                                    {
                                        self.scelta = c.uuid.clone();
                                        self.trasferta = None;
                                        self.tutte = false;
                                    }
                                });
                                // numero: sceglie la commessa e ne mostra le trasferte
                                Tabella::cella(ui, t.w(2), |ui| {
                                    let r = ui
                                        .selectable_label(
                                            c.uuid == scelta,
                                            RichText::new(&c.numero).strong(),
                                        )
                                        .on_hover_text(format!(
                                            "Mostra le trasferte di questa commessa\n{}",
                                            copia::AIUTO
                                        ));
                                    copia::solo_copia(ui, &r, &c.numero);
                                    if r.clicked() {
                                        self.scelta = c.uuid.clone();
                                        self.trasferta = None;
                                        self.tutte = false;
                                    }
                                });
                                Tabella::testo(ui, t.w(3), &cliente);
                                Tabella::testo(ui, t.w(4), &c.luogo);
                                Tabella::testo(ui, t.w(5), &c.paese);
                                let stato_testo = match (c.server, c.stato) {
                                    (true, StatoCommessa::Aperta) => "Attiva".to_string(),
                                    (true, _) => "Disattivata".to_string(),
                                    (false, s) => format!("Provvisoria · {}", s.nome().to_lowercase()),
                                };
                                Tabella::testo(ui, t.w(6), &stato_testo);
                                let n = a.trasferte(&c.uuid).map(|v| v.len()).unwrap_or(0);
                                Tabella::testo(ui, t.w(7), &n.to_string());
                            });
                            k += 1;
                        }
                        if commesse.is_empty() {
                            ui.label(
                                RichText::new("Nessuna commessa: premi «Nuova commessa».").weak(),
                            );
                        }
                    });
            },
        );
        // la barra sotto l'elenco: trascinando si dà più o meno spazio alle commesse
        COMMESSE.maniglia(ui, a);

        // ---- commessa in modifica ----
        if let Some(c) = self.commessa.as_mut() {
            let mut salva = false;
            let mut annulla = false;
            let mut elimina = false;
            let titolo_riquadro = if c.uuid.is_empty() {
                "Nuova commessa".to_string()
            } else {
                format!("Modifica commessa {}", c.numero)
            };
            riquadro(ui, &titolo_riquadro, |ui| {
                egui::Grid::new("dati_commessa")
                    .num_columns(4)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Numero commessa");
                        ui.add(egui::TextEdit::singleline(&mut c.numero).desired_width(140.0));
                        ui.label("Cliente");
                        ui.horizontal(|ui| {
                            tendina::voci(ui, "cliente_commessa", &clienti, &mut c.cliente, 260.0);
                            self.nuova_voce.pulsante(ui, icone, Elenco::Clienti);
                        });
                        ui.end_row();
                        ui.label("Luogo");
                        ui.add(egui::TextEdit::singleline(&mut c.luogo).desired_width(220.0));
                        ui.label("Paese");
                        ui.horizontal(|ui| {
                            tendina::codici(ui, "paese_commessa", &paesi, &mut c.paese, 260.0);
                            self.nuovo_codice.pulsante(ui, icone, TipoCodice::Paese, 0);
                        });
                        ui.end_row();
                        ui.label("Stato");
                        egui::ComboBox::from_id_salt("stato_commessa")
                            .selected_text(c.stato.nome())
                            .show_ui(ui, |ui| {
                                for s in StatoCommessa::TUTTI {
                                    ui.selectable_value(&mut c.stato, s, s.nome());
                                }
                            });
                        ui.label("Note");
                        ui.add(egui::TextEdit::singleline(&mut c.note).desired_width(260.0));
                        ui.end_row();
                    });
                // provvisoria: si collega a una del server (le trasferte passano lì)
                let del_server: Vec<Commessa> = a.commesse(false).unwrap_or_default().into_iter().filter(|m| m.server).collect();
                if !c.uuid.is_empty() && !del_server.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("Collega a una commessa del server");
                        if self.collega_a.is_empty() {
                            if let Some(m) = a.commessa_simile(&c.numero, &c.uuid).ok().flatten().filter(|m| m.server) {
                                self.collega_a = m.uuid;
                            }
                        }
                        let scelta = del_server.iter().find(|m| m.uuid == self.collega_a).map(|m| format!("{} – {}", m.numero, m.cliente)).unwrap_or_else(|| "scegli…".into());
                        egui::ComboBox::from_id_salt("collega_commessa").selected_text(scelta).width(260.0).show_ui(ui, |ui| {
                            for m in &del_server {
                                ui.selectable_value(&mut self.collega_a, m.uuid.clone(), format!("{} – {} ({})", m.numero, m.cliente, m.luogo));
                            }
                        });
                        let pronto = del_server.iter().any(|m| m.uuid == self.collega_a);
                        if ui.add_enabled(pronto, egui::Button::new("Collega…")).on_hover_text("Le trasferte di questa commessa passano a quella del server, che dà il nome; questa sparisce").clicked() {
                            let m = del_server.iter().find(|m| m.uuid == self.collega_a).cloned().unwrap_or_default();
                            self.conferma_collega = Some((
                                Conferma {
                                    testo: format!("Collegare «{}» alla commessa del server {} – {}? Le sue trasferte passano lì e «{}» sparisce.", c.numero, m.numero, m.cliente, c.numero),
                                    uuid: c.uuid.clone(),
                                },
                                m.uuid,
                            ));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if icone
                        .pulsante(ui, Icona::Matita, "Salva commessa", true)
                        .clicked()
                    {
                        salva = true;
                    }
                    if ui
                        .add_sized([90.0, 32.0], egui::Button::new("Annulla"))
                        .clicked()
                    {
                        annulla = true;
                    }
                    if !c.uuid.is_empty()
                        && icone
                            .pulsante(ui, Icona::Chiudi, "Cancella commessa", true)
                            .clicked()
                    {
                        elimina = true;
                    }
                });
            });
            if elimina {
                self.conferma_commessa = Some(Conferma {
                    testo: format!(
                        "Cancellare la commessa {} con tutte le sue trasferte, spese e ore?",
                        c.numero
                    ),
                    uuid: c.uuid.clone(),
                });
            }
            if salva {
                let r = a.salva_commessa(c);
                if stato.esito(r, "Commessa salvata").is_some() {
                    self.scelta = c.uuid.clone();
                    self.commessa = None;
                }
            } else if annulla {
                self.commessa = None;
            }
        }

        // ---- tutte le trasferte, in ordine di data ----
        if self.tutte {
            ui.add_space(8.0);
            let elenco = a.tutte_le_trasferte(self.anche_chiuse).unwrap_or_default();
            self.trasferte(ui, a, icone, stato, None, elenco, &paesi);
            return;
        }

        // ---- trasferte della commessa scelta ----
        let Some(c) = a
            .commesse(true)
            .unwrap_or_default()
            .into_iter()
            .find(|c| c.uuid == self.scelta)
        else {
            ui.label(
                RichText::new("Clicca una commessa dell'elenco per vedere le sue trasferte.")
                    .weak(),
            );
            return;
        };
        ui.add_space(8.0);
        let elenco = a
            .trasferte(&c.uuid)
            .unwrap_or_default()
            .into_iter()
            .map(|t| (t, c.numero.clone()))
            .collect();
        self.trasferte(ui, a, icone, stato, Some(&c), elenco, &paesi);
    }

    #[allow(clippy::too_many_arguments)]
    /// Elenco delle trasferte (di una commessa, o tutte se `commessa` è
    /// `None`) e riquadro della trasferta aperta.
    #[allow(clippy::too_many_arguments)]
    fn trasferte(
        &mut self,
        ui: &mut egui::Ui,
        a: &Archivio,
        icone: &Icone,
        stato: &mut Stato,
        commessa_scelta: Option<&Commessa>,
        trasferte: Vec<(Trasferta, String)>,
        paesi: &[(String, String)],
    ) {
        let nature = a.voci(Elenco::NatureIntervento).unwrap_or_default();
        let mut nuova: Option<Trasferta> = None;
        sezione(
            ui,
            |ui| {
                let titolo = match commessa_scelta {
                    Some(c) => format!("Trasferte (note spese) della commessa {}", c.numero),
                    None => "Tutte le trasferte, dalla più recente".to_string(),
                };
                titolo_sezione(ui, &titolo);
                // la commessa scelta, ben visibile (le nuove trasferte vanno su questa)
                if let Some(c) = commessa_scelta {
                    let dove = [a.nome_cliente(c), c.luogo.clone()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
                    ui.label(
                        RichText::new(format!("Commessa scelta: {}{}", c.numero, if dove.is_empty() { String::new() } else { format!(" – {dove}") }))
                            .size(16.0)
                            .strong()
                            .color(Tema::BLU),
                    );
                }
                if let Some(c) = commessa_scelta {
                    if icone
                        .pulsante(ui, Icona::Aggiungi, "Nuova trasferta", true)
                        .clicked()
                    {
                        nuova = Some(Trasferta::nuova(&c.uuid, "", oggi(), &c.paese));
                    }
                }
            },
            |ui| {
                let t = Tabella::new(&[
                    ("", PulsanteModifica::LARGHEZZA),
                    ("Commessa", 90.0),
                    ("Partenza", 100.0),
                    ("Ritorno", 100.0),
                    ("Paese", 70.0),
                    ("Natura", 150.0),
                    ("Stato", 150.0),
                ]);
                let scelta = self
                    .trasferta
                    .as_ref()
                    .map(|e| e.t.uuid.clone())
                    .unwrap_or_default();
                t.intestazione(ui);
                for (k, (tr, numero)) in trasferte.iter().enumerate() {
                    let sfondo = (tr.uuid == scelta).then_some(Tema::RIGA_SCELTA);
                    t.riga(ui, k, sfondo, |ui| {
                        Tabella::cella(ui, t.w(0), |ui| {
                            if PulsanteModifica::mostra(ui, icone, "la trasferta") {
                                self.trasferta = Some(EditorTrasferta::da(tr.clone()));
                            }
                        });
                        Tabella::cella(ui, t.w(1), |ui| {
                            let r = ui
                                .selectable_label(false, RichText::new(numero).strong())
                                .on_hover_text(format!(
                                    "Mostra le trasferte di questa commessa\n{}",
                                    copia::AIUTO
                                ));
                            copia::solo_copia(ui, &r, numero);
                            if r.clicked() {
                                self.scelta = tr.commessa.clone();
                                self.tutte = false;
                                self.trasferta = None;
                            }
                        });
                        // la persona non si mostra: il PC è di una sola persona
                        Tabella::testo(ui, t.w(2), &tr.partenza.formato_it());
                        Tabella::testo(
                            ui,
                            t.w(3),
                            &tr.ritorno.map(|d| d.formato_it()).unwrap_or_default(),
                        );
                        Tabella::testo(ui, t.w(4), &tr.paese);
                        Tabella::testo(ui, t.w(5), &nome(&nature, &tr.natura));
                        Tabella::testo(ui, t.w(6), tr.stato.nome());
                    });
                }
                if trasferte.is_empty() {
                    ui.label(RichText::new("Nessuna trasferta.").weak());
                }
            },
        );
        if let Some(t) = nuova {
            self.trasferta = Some(EditorTrasferta::da(t));
        }

        let Some(e) = self.trasferta.as_mut() else {
            return;
        };
        ui.add_space(8.0);
        let mut chiudi = false;
        let titolo_riquadro = if e.t.uuid.is_empty() {
            "Nuova trasferta"
        } else {
            "Modifica trasferta"
        };
        riquadro(ui, titolo_riquadro, |ui| {
            egui::Grid::new("dati_trasferta")
                .num_columns(4)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Paese");
                    ui.horizontal(|ui| {
                        tendina::codici(ui, "paese_trasferta", paesi, &mut e.t.paese, 240.0);
                        self.nuovo_codice.pulsante(ui, icone, TipoCodice::Paese, 1);
                    });
                    ui.end_row();
                    ui.label("Partenza");
                    campo_data(ui, "partenza_trasferta", &mut e.partenza);
                    ui.label("Ritorno");
                    campo_data(ui, "ritorno_trasferta", &mut e.ritorno);
                    ui.end_row();
                    ui.label("Stato");
                    egui::ComboBox::from_id_salt("stato_trasferta")
                        .selected_text(e.t.stato.nome())
                        .show_ui(ui, |ui| {
                            for s in StatoTrasferta::TUTTI {
                                ui.selectable_value(&mut e.t.stato, s, s.nome());
                            }
                        });
                    ui.label("Natura dell'intervento");
                    ui.horizontal(|ui| {
                        tendina::voci(ui, "natura_trasferta", &nature, &mut e.t.natura, 200.0);
                        self.nuova_voce
                            .pulsante(ui, icone, Elenco::NatureIntervento);
                    });
                    ui.end_row();
                    ui.label("Vs. richiesta intervento N°");
                    ui.add(
                        egui::TextEdit::singleline(&mut e.t.richiesta_intervento)
                            .desired_width(160.0),
                    );
                    ui.label("In garanzia");
                    ui.checkbox(&mut e.t.garanzia, "");
                    ui.end_row();
                    ui.label("Your ref.");
                    ui.add(egui::TextEdit::singleline(&mut e.t.your_ref).desired_width(160.0));
                    ui.label("Our ref.");
                    ui.add(egui::TextEdit::singleline(&mut e.t.our_ref).desired_width(160.0));
                    ui.end_row();
                    ui.label("Lavori svolti");
                    ui.add(
                        egui::TextEdit::multiline(&mut e.t.lavori_svolti)
                            .desired_rows(2)
                            .desired_width(420.0),
                    );
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                if icone
                    .pulsante(ui, Icona::Matita, "Salva trasferta", true)
                    .clicked()
                {
                    match (Data::parse(&e.partenza), e.ritorno.trim()) {
                        (None, _) => stato.errore("Data di partenza non valida (gg/mm/aaaa)"),
                        (Some(p), r) => {
                            let ritorno = if r.is_empty() {
                                Ok(None)
                            } else {
                                Data::parse(r).map(Some).ok_or(())
                            };
                            match ritorno {
                                Err(()) => stato.errore("Data di ritorno non valida (gg/mm/aaaa)"),
                                Ok(rit) => {
                                    e.t.partenza = p;
                                    e.t.ritorno = rit;
                                    let r = a.salva_trasferta(&mut e.t);
                                    if stato.esito(r, "Trasferta salvata").is_some() {
                                        chiudi = true;
                                    }
                                }
                            }
                        }
                    }
                }
                if ui
                    .add_sized([90.0, 32.0], egui::Button::new("Annulla"))
                    .clicked()
                {
                    chiudi = true;
                }
                if !e.t.uuid.is_empty()
                    && icone
                        .pulsante(ui, Icona::Chiudi, "Cancella trasferta", true)
                        .clicked()
                {
                    self.conferma_trasferta = Some(Conferma {
                        testo: "Cancellare questa trasferta con le sue spese e le sue ore?".into(),
                        uuid: e.t.uuid.clone(),
                    });
                }
            });
        });
        if chiudi {
            if !e.t.uuid.is_empty() {
                self.ultima_trasferta = e.t.uuid.clone();
            }
            self.trasferta = None;
        }
    }

    /// La trasferta aperta in questa pagina (diventa quella delle pagine
    /// Spese e Foglio ore).
    pub fn trasferta_scelta(&self) -> Option<&str> {
        self.trasferta
            .as_ref()
            .map(|e| e.t.uuid.as_str())
            .filter(|u| !u.is_empty())
            .or(Some(self.ultima_trasferta.as_str()).filter(|u| !u.is_empty()))
    }

    /// Finestre sopra la pagina (voce nuova, conferme).
    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if let Some((_, campo, codice)) = self.nuovo_codice.finestra(ctx, a, stato) {
            match campo {
                0 => {
                    if let Some(c) = self.commessa.as_mut() {
                        c.paese = codice;
                    }
                }
                _ => {
                    if let Some(e) = self.trasferta.as_mut() {
                        e.t.paese = codice;
                    }
                }
            }
        }
        if let Some((elenco, uuid)) = self.nuova_voce.finestra(ctx, a, stato) {
            match elenco {
                Elenco::Clienti => {
                    if let Some(c) = self.commessa.as_mut() {
                        c.cliente = uuid;
                    }
                }
                Elenco::Persone => {
                    if let Some(e) = self.trasferta.as_mut() {
                        e.t.persona = uuid;
                    }
                }
                Elenco::NatureIntervento => {
                    if let Some(e) = self.trasferta.as_mut() {
                        e.t.natura = uuid;
                    }
                }
                _ => {}
            }
        }
        if let Some(c) = &self.conferma_commessa {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    let r = a.elimina_commessa(&c.uuid);
                    if stato.esito(r, "Commessa cancellata").is_some() {
                        self.commessa = None;
                        self.trasferta = None;
                        self.scelta.clear();
                    }
                    self.conferma_commessa = None;
                }
                Some(false) => self.conferma_commessa = None,
                None => {}
            }
        }
        if let Some((c, master)) = &self.conferma_collega {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    let r = a.collega_commessa(&c.uuid, master);
                    if let Some(n) = stato.esito(r, "Commessa collegata") {
                        stato.ok(format!("Commessa collegata a quella del server: {n} trasferte spostate."));
                        self.scelta = master.clone();
                        self.commessa = None;
                        self.collega_a.clear();
                    }
                    self.conferma_collega = None;
                }
                Some(false) => self.conferma_collega = None,
                None => {}
            }
        }
        if let Some(c) = &self.conferma_trasferta {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    let r = a.elimina_trasferta(&c.uuid);
                    if stato.esito(r, "Trasferta cancellata").is_some() {
                        self.trasferta = None;
                    }
                    self.conferma_trasferta = None;
                }
                Some(false) => self.conferma_trasferta = None,
                None => {}
            }
        }
    }
}
