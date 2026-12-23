//! Classe [`NoteSpeseApp`]: finestra principale, barra di navigazione,
//! apertura del database, barra di stato.

use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::egui::{self, RichText};
use notespese_core::db::Archivio;

use crate::pagine::{Attivazione, PaginaAssenze, PaginaCarta, PaginaCommesse, PaginaElenchi, PaginaFoglioOre, PaginaOreTrasferta, PaginaRimborsi, PaginaSpese};
use crate::ui::{self, CambiaMaiuscole, Icona, Icone, Stato, Tema};

/// Pagine della barra di navigazione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pagina {
    Commesse,
    Spese,
    Carta,
    Rimborsi,
    FoglioOre,
    OreTrasferta,
    Assenze,
    Impostazioni,
}

impl Pagina {
    const TUTTE: [(Pagina, Icona, &'static str); 8] = [
        (Pagina::Commesse, Icona::Cartella, "Commesse e trasferte"),
        (Pagina::Spese, Icona::Documento, "Spese"),
        (Pagina::Carta, Icona::Foglio, "Carta aziendale"),
        (Pagina::Rimborsi, Icona::Calcolatrice, "Rimborsi"),
        (Pagina::FoglioOre, Icona::Orologio, "Foglio ore"),
        (Pagina::OreTrasferta, Icona::Calcolatrice, "Ore di trasferta"),
        (Pagina::Assenze, Icona::Ferie, "Ferie e permessi"),
        (Pagina::Impostazioni, Icona::Ingranaggi, "Impostazioni"),
    ];
}

pub struct NoteSpeseApp {
    archivio: Option<Archivio>,
    errore_apertura: Option<String>,
    cartella: PathBuf,
    icone: Icone,
    pagina: Pagina,
    stato: Stato,
    maiuscole: CambiaMaiuscole,
    /// Nome scritto nella prima pagina (solo per provare senza server).
    nome_utente: String,
    /// Attivazione del PC con il codice del server (prima pagina).
    attivazione: Attivazione,
    /// UUID dell'utente appena scritto: diventa l'autore dei record.
    utente_nuovo: Option<String>,
    commesse: PaginaCommesse,
    spese: PaginaSpese,
    foglio_ore: PaginaFoglioOre,
    ore_trasferta: PaginaOreTrasferta,
    assenze: PaginaAssenze,
    elenchi: PaginaElenchi,
    carta: PaginaCarta,
    rimborsi: PaginaRimborsi,
    /// Trasferta su cui si lavora (la stessa in Spese e Foglio ore).
    trasferta: String,
    /// Cambi del giorno in arrivo da internet (scaricati in sottofondo).
    cambi_in_arrivo: Option<std::sync::mpsc::Receiver<(Vec<notespese_core::cambi::Cambio>, Vec<String>)>>,
    /// Sincronizzazione con il server in corso (in sottofondo).
    stati_server: Option<std::sync::mpsc::Receiver<Result<notespese_core::sincro::Esito, String>>>,
    /// Controllo dello stato all'avvio: fatto. Esito dell'ultimo controllo.
    server_controllato: bool,
    esito_server: String,
}

/// Cartella del database: `%LOCALAPPDATA%\FIS\NoteSpese` (o quella dell'argomento).
fn cartella_predefinita() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("FIS")
        .join("NoteSpese")
}

/// Larghezze delle colonne salvate nel database: `chiave=w1;w2;…` una per riga.
fn leggi_larghezze(testo: &str) -> BTreeMap<String, Vec<f32>> {
    testo
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            let w: Vec<f32> = v.split(';').filter_map(|x| x.trim().parse().ok()).collect();
            Some((k.trim().to_string(), w))
        })
        .collect()
}

fn scrivi_larghezze(m: &BTreeMap<String, Vec<f32>>) -> String {
    m.iter()
        .map(|(k, v)| {
            let w: Vec<String> = v.iter().map(|x| format!("{x:.0}")).collect();
            format!("{k}={}", w.join(";"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl NoteSpeseApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cartella: Option<PathBuf>) -> Self {
        Tema::applica(&cc.egui_ctx, 1.0);
        let cartella = cartella.unwrap_or_else(cartella_predefinita);
        let (archivio, errore_apertura) = match std::fs::create_dir_all(&cartella)
            .map_err(|e| format!("cartella {}: {e}", cartella.display()))
            .and_then(|_| Archivio::apri(&cartella.join("notespese.db")))
        {
            Ok(mut a) => {
                // chi scrive: l'utente di questo PC (o, finché manca, l'utente di Windows)
                a.autore = match a.utente() {
                    Ok(Some(u)) => u.uuid,
                    _ => std::env::var("USERNAME").unwrap_or_default(),
                };
                if let Ok(Some(t)) = a.impostazione("colonne") {
                    ui::carica_larghezze(&leggi_larghezze(&t));
                }
                (Some(a), None)
            }
            Err(e) => (None, Some(e)),
        };
        NoteSpeseApp {
            archivio,
            errore_apertura,
            cartella,
            icone: Icone::carica(&cc.egui_ctx),
            pagina: Pagina::Commesse,
            stato: Stato::default(),
            maiuscole: CambiaMaiuscole::default(),
            nome_utente: String::new(),
            utente_nuovo: None,
            attivazione: Attivazione::default(),
            commesse: PaginaCommesse::default(),
            spese: PaginaSpese::default(),
            foglio_ore: PaginaFoglioOre::default(),
            ore_trasferta: PaginaOreTrasferta::default(),
            assenze: PaginaAssenze::default(),
            elenchi: PaginaElenchi::default(),
            carta: PaginaCarta::default(),
            rimborsi: PaginaRimborsi::default(),
            trasferta: String::new(),
            stati_server: None,
            server_controllato: false,
            esito_server: String::new(),
            cambi_in_arrivo: None,
        }
        .con_cambi(&cc.egui_ctx)
    }

    /// Scarica in sottofondo i cambi del giorno (BCE, banche centrali), se non
    /// sono già di oggi. Senza internet non succede niente.
    fn con_cambi(mut self, ctx: &egui::Context) -> Self {
        let Some(a) = &self.archivio else { return self };
        let oggi = notespese_core::data::oggi();
        if a.ultimo_aggiornamento_cambi().ok().flatten().is_some_and(|d| d >= oggi) {
            return self;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(notespese_core::cambi::scarica_tutti());
            ctx.request_repaint();
        });
        self.cambi_in_arrivo = Some(rx);
        self
    }

    fn barra_laterale(&mut self, ctx: &egui::Context) {
        const LARGHEZZA: f32 = 230.0;
        egui::SidePanel::left("navigazione")
            .resizable(false)
            .exact_width(LARGHEZZA)
            .frame(egui::Frame::side_top_panel(&ctx.style()).fill(Tema::BARRA))
            .show(ctx, |ui| {
                // niente può allargare la barra oltre la sua larghezza
                // (altrimenti resta una striscia nera tra barra e pagina)
                let larghezza = ui.available_width().min(LARGHEZZA);
                ui.set_max_width(larghezza);
                ui.add_space(8.0);
                self.icone.logo_in(ui, larghezza, 46.0);
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(notespese_core::APP_NAME).strong().color(Tema::BLU))
                        .truncate(),
                );
                ui.add(egui::Label::new(RichText::new(notespese_core::APP_SUBTITLE).small().weak()).truncate());
                ui.add_space(14.0);
                let attiva = self.archivio.is_some();
                for (p, icona, testo) in Pagina::TUTTE {
                    if self
                        .icone
                        .voce_menu(ui, icona, testo, self.pagina == p, attiva)
                        .clicked()
                    {
                        self.pagina = p;
                    }
                }
                self.riquadro_server(ui);
            });
    }

    /// Nella barra a sinistra, sempre visibile: «Sincronizza» (dati, foto e
    /// stato delle note inviate; anche all'avvio) e le note respinte da correggere.
    fn riquadro_server(&mut self, ui: &mut egui::Ui) {
        let Some(a) = &self.archivio else { return };
        let Ok(Some(_)) = a.utente() else { return };
        let attivato = a.utente_dal_server().unwrap_or(false);
        // risposta in arrivo
        if let Some(rx) = &self.stati_server {
            match rx.try_recv() {
                Ok(r) => {
                    self.stati_server = None;
                    let ora = notespese_core::fuso::ora_italiana(&notespese_core::data::adesso_utc());
                    let ora = ora.get(11..16).unwrap_or("");
                    match r {
                        Ok(e) => {
                            self.esito_server = format!("sincronizzato alle {ora}: {}", e.testo());
                            if e.ricevuti + e.note_cambiate > 0 {
                                self.stato.ok(format!("Server: {}", e.testo()));
                            }
                        }
                        Err(e) => self.esito_server = format!("alle {ora}: {e}"),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)),
                Err(_) => self.stati_server = None,
            }
        }
        // all'avvio una volta, se il PC è attivato
        let mut chiedi = !self.server_controllato && attivato;
        ui.add_space(16.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Server").strong().color(Tema::BLU));
            if self.stati_server.is_some() {
                ui.spinner();
            } else if ui
                .add_enabled(attivato, egui::Button::new("Sincronizza"))
                .on_hover_text("Manda al server i dati cambiati qui, riceve quelli fatti sul telefono (con le foto) e lo stato delle note spese")
                .on_disabled_hover_text("Prima attiva il PC: Impostazioni › Attiva questo PC")
                .clicked()
            {
                chiedi = true;
            }
        });
        if !attivato {
            ui.label(RichText::new("PC non attivato").small().weak());
        }
        if !self.esito_server.is_empty() {
            ui.add(egui::Label::new(RichText::new(&self.esito_server).small().weak()).wrap());
        }
        // note respinte: un clic apre le spese di quella trasferta
        for (t, numero, s) in a.note_respinte().unwrap_or_default() {
            let r = ui
                .add(egui::Label::new(RichText::new(format!("Respinta: {numero} · dal {}", t.partenza.formato_it())).strong().color(Tema::AVVISO)).sense(egui::Sense::click()))
                .on_hover_text(format!("«{}»\nUn clic: apri le spese, correggi e invia di nuovo", s.motivo));
            if r.clicked() {
                self.trasferta = t.uuid.clone();
                self.pagina = Pagina::Spese;
            }
        }
        if chiedi && self.stati_server.is_none() {
            self.server_controllato = true;
            let url = a.server_url().unwrap_or_default();
            let database = self.cartella.join("notespese.db");
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(notespese_core::sincro::sincronizza(&database, &url));
            });
            self.stati_server = Some(rx);
        }
    }

    fn barra_stato(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("stato").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "v{} · {}",
                        notespese_core::APP_VERSION,
                        notespese_core::marchio::progettato_da()
                    ))
                    .small()
                    .weak(),
                );
                ui.separator();
                let colore = if self.stato.errore { Tema::ERRORE } else { Tema::OK };
                ui.label(RichText::new(&self.stato.testo).color(colore));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(a) = &self.archivio {
                        let n = a.modifiche_da_inviare().unwrap_or(0);
                        ui.label(
                            RichText::new(format!("Modifiche non ancora inviate al server: {n}"))
                                .small()
                                .weak(),
                        );
                    }
                });
            });
        });
    }
}

impl eframe::App for NoteSpeseApp {
    /// Sfondo della finestra: chiaro (quello predefinito di eframe è quasi nero
    /// e si vedrebbe in ogni spazio non coperto da un pannello).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        Tema::BARRA.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.maiuscole.prima(ctx, raw_input);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.cambi_in_arrivo {
            if let Ok((cambi, _errori)) = rx.try_recv() {
                self.cambi_in_arrivo = None;
                if let Some(a) = &self.archivio {
                    if !cambi.is_empty() && a.salva_cambi(&cambi).is_ok() && self.stato.testo.is_empty() {
                        self.stato.ok("Cambi del giorno aggiornati (BCE e banche centrali)");
                    }
                }
            }
        }
        self.barra_laterale(ctx);
        self.barra_stato(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
          // la pagina scorre se non sta nella finestra (le trasferte stanno in fondo)
          egui::ScrollArea::vertical()
            .id_salt("pagina")
            .auto_shrink([false, false])
            .show(ui, |ui| {
            let Some(a) = &self.archivio else {
                ui::titolo(ui, &self.icone, Icona::Database, "Database non aperto");
                ui.label(
                    RichText::new(self.errore_apertura.clone().unwrap_or_default())
                        .color(Tema::ERRORE),
                );
                ui.label(format!("Cartella: {}", self.cartella.display()));
                return;
            };
            // il PC è di una sola persona: la prima volta si scrive chi è
            if !matches!(a.utente(), Ok(Some(_))) {
                ui::titolo(ui, &self.icone, Icona::Chiave, "Attiva questo PC");
                ui.label("Questo programma è di una sola persona. Chiedi all'amministratore il codice di attivazione e scrivilo qui: il PC riceve dal server il tuo utente.");
                ui.add_space(8.0);
                self.attivazione.mostra(ui, a, &mut self.stato);
                ui.add_space(16.0);
                let mut salva = false;
                egui::CollapsingHeader::new("Senza server (solo per provare)").show(ui, |ui| {
                    ui.label(RichText::new("Il nome scritto qui non vale per il server: per inviare le note il PC va comunque attivato con il codice.").small().weak());
                    ui.horizontal(|ui| {
                        ui.label("Nome e cognome");
                        let r = ui.add(egui::TextEdit::singleline(&mut self.nome_utente).desired_width(260.0));
                        salva = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        salva |= ui.button("Salva").clicked();
                    });
                });
                if salva {
                    match a.imposta_utente(&self.nome_utente) {
                        Ok(u) => {
                            self.stato.ok(format!("Benvenuto, {}", u.nome));
                            self.utente_nuovo = Some(u.uuid);
                        }
                        Err(e) => self.stato.errore(e),
                    }
                }
                return;
            }
            match self.pagina {
                Pagina::Commesse => {
                    self.commesse.mostra(ui, a, &self.icone, &mut self.stato);
                    if let Some(u) = self.commesse.trasferta_scelta() {
                        self.trasferta = u.to_string();
                    }
                }
                Pagina::Spese => {
                    self.spese
                        .mostra(ui, a, &self.icone, &mut self.stato, &mut self.trasferta)
                }
                Pagina::FoglioOre => {
                    self.foglio_ore
                        .mostra(ui, a, &self.icone, &mut self.stato, &mut self.trasferta)
                }
                Pagina::OreTrasferta => self.ore_trasferta.mostra(ui, a, &self.icone, &mut self.stato),
                Pagina::Assenze => self.assenze.mostra(ui, a, &self.icone, &mut self.stato),
                Pagina::Carta => self.carta.mostra(ui, a, &self.icone, &mut self.stato, &mut self.trasferta),
                Pagina::Rimborsi => {
                    if let Some(t) = self.rimborsi.mostra(ui, a, &self.icone, &mut self.stato) {
                        self.trasferta = t;
                        self.spese.mostra_anche_chiuse();
                        self.pagina = Pagina::Spese;
                    }
                }
                Pagina::Impostazioni => {
                    self.elenchi
                        .mostra(ui, a, &self.icone, &mut self.stato, &self.cartella)
                }
            }
            });
        });
        if let (Some(u), Some(a)) = (self.utente_nuovo.take(), self.archivio.as_mut()) {
            a.autore = u;
        }
        // dopo l'attivazione l'utente può cambiare UUID: l'autore lo segue
        if let Some(a) = self.archivio.as_mut() {
            if let Ok(Some(u)) = a.utente() {
                if a.autore != u.uuid {
                    a.autore = u.uuid;
                }
            }
        }
        if let Some(a) = &self.archivio {
            self.commesse.finestre(ctx, a, &mut self.stato);
            self.spese.finestre(ctx, a, &mut self.stato);
            self.foglio_ore.finestre(ctx, a, &mut self.stato);
            self.assenze.finestre(ctx, a, &mut self.stato);
            self.elenchi.finestre(ctx, a, &mut self.stato);
            if let Some(l) = ui::larghezze_da_salvare() {
                let _ = a.imposta("colonne", &scrivi_larghezze(&l));
            }
        }
        self.maiuscole.dopo(ctx);
    }
}
