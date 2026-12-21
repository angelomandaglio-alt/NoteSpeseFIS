//! Classe [`Allegati`]: le foto (scontrino fiscale, ricevuta della carta…)
//! allegate alla spesa in modifica.
//!
//! Tutte le modifiche (foto nuove, tipo, "da inviare", rotazione, foto tolte)
//! restano nel riquadro e si scrivono solo con **Salva spesa**: «Annulla»
//! le butta via, come per gli altri campi.
//!
//! Ogni foto nuova si **legge** in sottofondo: codici QR e testo (Tesseract,
//! se installato). I dati trovati riempiono i campi vuoti della spesa, che
//! restano segnati «da controllare».

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

use eframe::egui::{self, RichText};
use notespese_core::db::{Archivio, StatoFile};
use notespese_core::immagine::{orientamento_exif, Formato, Immagine};
use notespese_core::modelli::{Giustificativo, Pagamento, TipoGiustificativo};
use notespese_core::lettura::{estrai, Contesto};
use notespese_core::ocr::Tesseract;
use notespese_core::qr_fiscale::{interpreta, DatiQr};

use crate::ui::{Icona, Icone, Tema};

/// Lato della miniatura nel riquadro.
const MINIATURA: egui::Vec2 = egui::vec2(130.0, 170.0);

/// Una foto della spesa, già allegata o appena scelta.
pub struct Allegato {
    pub g: Giustificativo,
    /// File scelto ma non ancora copiato: si allega con «Salva spesa».
    nuovo: Option<PathBuf>,
    /// Da togliere con «Salva spesa».
    togli: bool,
    /// Com'era nel database (per salvare solo se è cambiato).
    originale: Option<Giustificativo>,
    /// Il file non è più quello allegato (o non c'è).
    stato: StatoFile,
    /// Lettura in corso (in un altro thread: QR e testo di una foto grande
    /// richiedono qualche secondo).
    lettura: Option<Receiver<Letture>>,
    /// La foto è stata letta in questa sessione (per dire «nessun QR»).
    letta: bool,
    /// Errore della lettura del testo (per esempio Tesseract mancante).
    errore_testo: Option<String>,
    /// Dati ricavati dal testo (calcolati una volta).
    dati_testo: Option<Option<DatiQr>>,
}

/// Risultato della lettura di una foto.
struct Letture {
    qr: Vec<String>,
    testo: Result<Vec<String>, String>,
}

/// Separatore delle due letture del testo salvate insieme.
const SEPARATORE: &str = "\n===== seconda lettura =====\n";

/// Tesseract, cercato una volta sola.
fn tesseract() -> Option<&'static Tesseract> {
    static T: std::sync::OnceLock<Option<Tesseract>> = std::sync::OnceLock::new();
    T.get_or_init(|| Tesseract::trova(None)).as_ref()
}

/// Legge QR e testo del file senza bloccare la finestra.
fn leggi_foto(percorso: PathBuf, rotazione: u8, paese: String, ctx: egui::Context) -> Receiver<Letture> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = match std::fs::read(&percorso) {
            Ok(d) => Letture {
                qr: notespese_core::qr::leggi_file(&d),
                testo: match tesseract() {
                    Some(t) => t.leggi(&d, rotazione, &paese),
                    None => Err("Tesseract non installato: il testo non si legge (si compila a mano)".into()),
                },
            },
            Err(e) => Letture { qr: Vec::new(), testo: Err(e.to_string()) },
        };
        let _ = tx.send(r);
        ctx.request_repaint();
    });
    rx
}

#[derive(Default)]
pub struct Allegati {
    pub elenco: Vec<Allegato>,
    /// Miniature diritte, per file (None: non si riesce a leggere).
    miniature: HashMap<PathBuf, Option<Immagine>>,
    texture: HashMap<(PathBuf, u8), egui::TextureHandle>,
}

impl Allegati {
    /// Le foto già allegate alla spesa.
    pub fn carica(&mut self, a: &Archivio, spesa: &str) {
        self.elenco = if spesa.is_empty() {
            Vec::new()
        } else {
            a.giustificativi(spesa)
                .unwrap_or_default()
                .into_iter()
                .map(|g| Allegato {
                    stato: a.leggi_giustificativo(&g).0,
                    originale: Some(g.clone()),
                    g,
                    nuovo: None,
                    togli: false,
                    lettura: None,
                    letta: false,
                    errore_testo: None,
                    dati_testo: None,
                })
                .collect()
        };
    }

    /// Foto o PDF da allegare (dalla finestra di scelta o trascinati sulla
    /// finestra); un PDF diventa una foto per pagina. Restituisce gli errori.
    pub fn aggiungi(&mut self, ctx: &egui::Context, percorsi: Vec<PathBuf>, pagamento: Pagamento, paese: &str) -> Vec<String> {
        let mut errori = Vec::new();
        for p in percorsi {
            if self.elenco.iter().any(|x| x.nuovo.as_deref() == Some(p.as_path())) {
                continue;
            }
            let nome = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let dati = match std::fs::read(&p) {
                Ok(d) => d,
                Err(e) => {
                    errori.push(format!("{nome}: {e}"));
                    continue;
                }
            };
            // PDF (biglietti, fatture, ricevute online): ogni pagina diventa una foto
            if crate::ui::pdf_foto::e_pdf(&dati) {
                match crate::ui::pdf_foto::pagine_in_foto(&p) {
                    Ok(pagine) => errori.extend(self.aggiungi(ctx, pagine, pagamento, paese)),
                    Err(e) => errori.push(format!("{nome}: {e}")),
                }
                continue;
            }
            let formato = Formato::di(&dati);
            if formato == Formato::Sconosciuto {
                errori.push(format!("{nome}: servono foto JPEG o PNG, oppure un PDF"));
                continue;
            }
            // la prima è lo scontrino; con la carta aziendale la seconda è la ricevuta della carta
            let c_e_scontrino = self
                .elenco
                .iter()
                .any(|x| !x.togli && x.g.tipo == TipoGiustificativo::ScontrinoFiscale);
            let tipo = if c_e_scontrino && pagamento == Pagamento::CartaAziendale {
                TipoGiustificativo::RicevutaCarta
            } else if c_e_scontrino {
                TipoGiustificativo::Altro
            } else {
                TipoGiustificativo::ScontrinoFiscale
            };
            let rotazione = if formato == Formato::Jpeg { orientamento_exif(&dati) } else { 0 };
            self.elenco.push(Allegato {
                g: Giustificativo {
                    tipo,
                    da_inviare: true,
                    rotazione,
                    nome_originale: nome,
                    ..Default::default()
                },
                lettura: Some(leggi_foto(p.clone(), rotazione, paese.to_string(), ctx.clone())),
                letta: false,
                errore_testo: None,
                dati_testo: None,
                nuovo: Some(p),
                togli: false,
                originale: None,
                stato: StatoFile::Integro,
            });
        }
        errori
    }

    /// Ci sono modifiche da salvare?
    pub fn cambiate(&self) -> bool {
        self.elenco
            .iter()
            .any(|x| x.nuovo.is_some() || x.togli || x.originale.as_ref() != Some(&x.g))
    }

    /// Scrive le modifiche nella spesa `spesa` (già salvata). Restituisce gli
    /// errori (per esempio una foto già allegata a un'altra spesa).
    pub fn salva(&mut self, a: &Archivio, spesa: &str) -> Vec<String> {
        let mut errori = Vec::new();
        for x in &mut self.elenco {
            let r = if x.togli {
                if x.g.uuid.is_empty() {
                    Ok(())
                } else {
                    a.elimina_giustificativo(&x.g.uuid)
                }
            } else if let Some(p) = &x.nuovo {
                a.allega_file(spesa, p, x.g.tipo).and_then(|mut g| {
                    if g.rotazione != x.g.rotazione || !x.g.da_inviare || !x.g.qr.is_empty() || !x.g.testo.is_empty() {
                        g.rotazione = x.g.rotazione;
                        g.da_inviare = x.g.da_inviare;
                        g.qr = x.g.qr.clone();
                        g.testo = x.g.testo.clone();
                        a.salva_giustificativo(&mut g)?;
                    }
                    Ok(())
                })
            } else if x.originale.as_ref() != Some(&x.g) {
                a.salva_giustificativo(&mut x.g)
            } else {
                Ok(())
            };
            if let Err(e) = r {
                errori.push(e);
            }
        }
        errori
    }

    fn percorso(a: &Archivio, x: &Allegato) -> PathBuf {
        x.nuovo.clone().unwrap_or_else(|| a.percorso_giustificativo(&x.g))
    }

    /// Miniatura girata come la foto, pronta da disegnare.
    fn texture(&mut self, ctx: &egui::Context, percorso: &Path, rotazione: u8) -> Option<egui::TextureHandle> {
        let chiave = (percorso.to_path_buf(), rotazione % 4);
        if let Some(t) = self.texture.get(&chiave) {
            return Some(t.clone());
        }
        let base = self
            .miniature
            .entry(percorso.to_path_buf())
            .or_insert_with(|| {
                let dati = std::fs::read(percorso).ok()?;
                Some(Immagine::decodifica(&dati).ok()?.miniatura(340))
            })
            .as_ref()?;
        let img = base.ruota(rotazione);
        let colori = egui::ColorImage::from_rgba_unmultiplied(
            [img.larghezza as usize, img.altezza as usize],
            &img.rgba,
        );
        let t = ctx.load_texture(
            format!("giustificativo {} {}", percorso.display(), rotazione),
            colori,
            egui::TextureOptions::LINEAR,
        );
        self.texture.insert(chiave, t.clone());
        Some(t)
    }

    /// La sezione «Giustificativi» del riquadro della spesa. Restituisce gli
    /// errori e i dati di un QR da usare per compilare la spesa («Usa i dati»).
    pub fn mostra(
        &mut self,
        ui: &mut egui::Ui,
        a: &Archivio,
        icone: &Icone,
        pagamento: Pagamento,
        contesto: &Contesto,
    ) -> (Vec<String>, Option<(DatiQr, bool)>) {
        let mut errori = Vec::new();
        // (dati, sovrascrivi): letti da soli riempiono solo i campi vuoti
        let mut usa: Option<(DatiQr, bool)> = None;
        // letture finite
        for x in &mut self.elenco {
            let Some(rx) = &x.lettura else { continue };
            let Ok(r) = rx.try_recv() else { continue };
            x.lettura = None;
            x.letta = true;
            if !r.qr.is_empty() {
                x.g.qr = r.qr.join("\n");
            }
            match r.testo {
                Ok(t) => {
                    x.g.testo = t.join(SEPARATORE);
                    x.errore_testo = None;
                }
                Err(e) => x.errore_testo = Some(e),
            }
            x.dati_testo = None;
            // foto appena allegata: i dati si propongono subito (prima il QR fiscale, poi il testo)
            if x.nuovo.is_some() {
                let mut d = r.qr.iter().find_map(|t| interpreta(t)).unwrap_or_default();
                let testo = dati_testo(x, contesto);
                if let Some(t) = &testo {
                    d.completa(t);
                    if t.ricevuta_carta && x.g.tipo == TipoGiustificativo::ScontrinoFiscale {
                        x.g.tipo = TipoGiustificativo::RicevutaCarta;
                    }
                }
                if d.formato.is_empty() {
                    d.formato = "testo dello scontrino".into();
                }
                if d.utile() || d.esercente.is_some() || d.categoria.is_some() {
                    usa = Some((d, false));
                }
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Giustificativi (foto o PDF)").strong().color(Tema::BLU));
            if icone.pulsante(ui, Icona::Cartella, "Allega foto o PDF…", true).clicked() {
                if let Some(f) = rfd::FileDialog::new()
                    .set_title("Foto o PDF dello scontrino, del biglietto o della ricevuta")
                    .add_filter("Foto e PDF", &["jpg", "jpeg", "png", "pdf"])
                    .add_filter("Foto (JPEG, PNG)", &["jpg", "jpeg", "png"])
                    .add_filter("PDF", &["pdf"])
                    .pick_files()
                {
                    errori = self.aggiungi(ui.ctx(), f, pagamento, &contesto.paese);
                }
            }
            ui.label(
                RichText::new("Puoi anche trascinare foto e PDF sulla finestra (ogni pagina del PDF diventa una foto). Clic sulla foto: si apre.")
                    .small()
                    .weak(),
            );
        });
        let visibili = self.elenco.iter().filter(|x| !x.togli).count();
        if visibili == 0 {
            ui.label(RichText::new("Nessuna foto allegata.").weak());
            return (errori, usa);
        }
        let ctx = ui.ctx().clone();
        let mut apri: Option<PathBuf> = None;
        ui.horizontal_wrapped(|ui| {
            for i in 0..self.elenco.len() {
                if self.elenco[i].togli {
                    continue;
                }
                let percorso = Self::percorso(a, &self.elenco[i]);
                let rot = self.elenco[i].g.rotazione;
                let tex = self.texture(&ctx, &percorso, rot);
                let x = &mut self.elenco[i];
                let testo = dati_testo(x, contesto);
                ui.group(|ui| {
                    ui.set_width(MINIATURA.x + 20.0);
                    ui.vertical(|ui| {
                        // foto
                        let (rect, r) = ui.allocate_exact_size(
                            egui::vec2(MINIATURA.x + 20.0, MINIATURA.y),
                            egui::Sense::click(),
                        );
                        ui.painter().rect_filled(rect, 4.0, egui::Color32::from_gray(235));
                        match &tex {
                            Some(t) => {
                                let s = t.size_vec2();
                                let k = (rect.width() / s.x).min(rect.height() / s.y);
                                let dentro = egui::Rect::from_center_size(rect.center(), s * k);
                                ui.painter().image(
                                    t.id(),
                                    dentro,
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    egui::Color32::WHITE,
                                );
                            }
                            None => {
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "anteprima\nnon disponibile",
                                    egui::FontId::proportional(12.0),
                                    egui::Color32::GRAY,
                                );
                            }
                        }
                        let aiuto = if x.nuovo.is_some() {
                            format!("{}\n(si allega con «Salva spesa»)", x.g.nome_originale)
                        } else {
                            x.g.nome_originale.clone()
                        };
                        if r.on_hover_text(aiuto).clicked() {
                            apri = Some(percorso.clone());
                        }
                        // tipo
                        egui::ComboBox::from_id_salt(("tipo_giustificativo", i))
                            .width(MINIATURA.x + 10.0)
                            .selected_text(x.g.tipo.nome())
                            .show_ui(ui, |ui| {
                                for t in TipoGiustificativo::TUTTI {
                                    ui.selectable_value(&mut x.g.tipo, t, t.nome());
                                }
                            });
                        ui.checkbox(&mut x.g.da_inviare, "da inviare")
                            .on_hover_text("Va nella nota spese (PDF) e al server");
                        ui.horizontal(|ui| {
                            if ui.button("Gira").on_hover_text("Gira la foto di 90° in senso orario").clicked() {
                                x.g.rotazione = (x.g.rotazione + 1) % 4;
                            }
                            if icone.pulsante_icona(ui, Icona::Chiudi, true).on_hover_text("Togli la foto dalla spesa").clicked() {
                                x.togli = true;
                            }
                        });
                        if x.nuovo.is_some() {
                            ui.label(RichText::new("da salvare").small().color(Tema::BLU));
                        }
                        // lettura: QR e testo
                        if x.lettura.is_some() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new("lettura…").small());
                            });
                        } else {
                            for riga in x.g.qr.lines() {
                                match interpreta(riga) {
                                    Some(d) => {
                                        ui.label(RichText::new(format!("QR: {}", d.riassunto())).small().color(Tema::BLU))
                                            .on_hover_text(riga);
                                        if ui
                                            .small_button("Usa i dati")
                                            .on_hover_text("Compila data, ora, importo e valuta della spesa con i dati del QR")
                                            .clicked()
                                        {
                                            usa = Some((d, true));
                                        }
                                    }
                                    None => {
                                        let breve: String = riga.chars().take(28).collect();
                                        ui.label(RichText::new(format!("QR senza dati della spesa: {breve}…")).small().weak())
                                            .on_hover_text(riga);
                                    }
                                }
                            }
                            if x.letta && x.g.qr.is_empty() {
                                ui.label(RichText::new("nessun QR").small().weak());
                            }
                            match &testo {
                                Some(d) => {
                                    let mut r = d.riassunto().replace(" · testo dello scontrino", "");
                                    if d.importo_incerto {
                                        r.push_str(" (totale ricostruito: controllalo)");
                                    }
                                    let l = ui.add(egui::Label::new(RichText::new(format!("Testo: {r}")).small().color(Tema::BLU)).sense(egui::Sense::click()))
                                        .on_hover_text(format!("{}\n\nTasto destro: copia il testo letto", x.g.testo.replace(SEPARATORE, "\n— — —\n")));
                                    menu_copia_testo(&l, &x.g.testo);
                                    if ui
                                        .small_button("Usa i dati")
                                        .on_hover_text("Compila la spesa con i dati letti dal testo dello scontrino")
                                        .clicked()
                                    {
                                        usa = Some((d.clone(), true));
                                    }
                                }
                                None if !x.g.testo.is_empty() => {
                                    let l = ui.add(egui::Label::new(RichText::new("Testo letto, dati non trovati").small().weak()).sense(egui::Sense::click()))
                                        .on_hover_text(format!("{}\n\nTasto destro: copia il testo letto", x.g.testo.replace(SEPARATORE, "\n— — —\n")));
                                    menu_copia_testo(&l, &x.g.testo);
                                }
                                None => {}
                            }
                            if let Some(e) = &x.errore_testo {
                                ui.label(RichText::new(e).small().color(Tema::AVVISO));
                            }
                            // si può sempre (ri)leggere: QR e testo
                            let etichetta = if x.g.testo.is_empty() && x.g.qr.is_empty() { "Leggi scontrino" } else { "Rileggi" };
                            if ui
                                .small_button(etichetta)
                                .on_hover_text("Legge i codici QR e il testo della foto (data, totale, valuta, esercente…)")
                                .clicked()
                            {
                                x.lettura = Some(leggi_foto(percorso.clone(), x.g.rotazione, contesto.paese.clone(), ui.ctx().clone()));
                            }
                        }
                        match x.stato {
                            StatoFile::Integro => {}
                            StatoFile::Modificato => {
                                ui.label(RichText::new("file cambiato dopo l'allegato!").small().color(Tema::ERRORE));
                            }
                            StatoFile::Mancante => {
                                ui.label(RichText::new("file mancante!").small().color(Tema::ERRORE));
                            }
                        }
                    });
                });
            }
        });
        if let Some(p) = apri {
            apri_file(&p);
        }
        (errori, usa)
    }
}

/// Tasto destro sul testo letto: lo copia negli appunti (per incollarlo
/// in una mail o un messaggio quando un dato non viene trovato).
fn menu_copia_testo(r: &egui::Response, testo: &str) {
    r.context_menu(|ui| {
        if ui.button("Copia il testo letto").clicked() {
            ui.ctx().copy_text(testo.replace(SEPARATORE, "\n— — —\n"));
            ui.close_menu();
        }
    });
}

/// Dati ricavati dal testo letto della foto (calcolati una volta e tenuti).
fn dati_testo(x: &mut Allegato, contesto: &Contesto) -> Option<DatiQr> {
    if x.g.testo.trim().is_empty() {
        return None;
    }
    x.dati_testo
        .get_or_insert_with(|| {
            let testi: Vec<&str> = x.g.testo.split(SEPARATORE).collect();
            Some(estrai(&testi, contesto)).filter(|d| d.utile() || d.esercente.is_some())
        })
        .clone()
}

/// Apre il file con il programma predefinito di Windows.
fn apri_file(p: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(p).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = p;
    }
}
