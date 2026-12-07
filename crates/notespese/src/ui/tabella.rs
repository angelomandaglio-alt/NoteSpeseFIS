//! Classe [`Tabella`]: tabelle a colonne con righe colorate (intestazione blu,
//! righe alterne, righe evidenziate come gli infrazona) e **colonne regolabili**.
//!
//! Colonne regolabili (in tutte le tabelle, senza cambiare le pagine):
//!
//! * si **trascina il bordo** di una colonna nell'intestazione: la colonna si
//!   allarga o si stringe e tutto quello che sta dopo si sposta a destra o a
//!   sinistra;
//! * **doppio clic sul bordo**: la colonna prende la larghezza del testo più
//!   lungo che contiene (come in Excel);
//! * le larghezze restano per le volte successive (impostazioni del PC,
//!   sezione `[colonne]` di `notespese.ini`).
//!
//! Come funziona: ogni tabella ha una chiave fatta dalle larghezze di partenza
//! (non dai titoli, che cambiano con la lingua). Dentro [`Tabella::riga`] ogni
//! cella ([`Tabella::cella`], [`Tabella::campo`], [`Tabella::campo_multiplo`],
//! [`Tabella::testo`]) è una colonna, in ordine. Col doppio clic, per un
//! fotogramma le celle di quella colonna si disegnano senza limite di
//! larghezza e si misura il contenuto più largo; al fotogramma dopo la colonna
//! prende quella misura.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use eframe::egui::{self, Color32, RichText};

use super::Tema;

/// Larghezza usata per misurare il contenuto di una colonna.
const LARGO: f32 = 3000.0;
/// Altezza di una voce di un elenco in una cella (vedi [`Tabella::voce`]).
pub const ALTEZZA_VOCE: f32 = 20.0;
/// Larghezza minima di una colonna.
const MINIMA: f32 = 24.0;

/// Colonne di una tabella: titolo e larghezza.
pub struct Tabella {
    pub colonne: Vec<(String, f32)>,
    /// Chiave per ricordare le larghezze (dalle larghezze di partenza).
    chiave: String,
}

/// Comando sulle righe (frecce, cancella).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AzioneRiga {
    Su,
    Giu,
    Togli,
}

// ----------------------------------------------------------------------
// larghezze ricordate e misura col doppio clic
// ----------------------------------------------------------------------

/// Misura in corso di una colonna (doppio clic sul bordo).
struct Misura {
    chiave: String,
    colonna: usize,
    massimo: f32,
}

#[derive(Default)]
struct Archivio {
    larghezze: HashMap<String, Vec<f32>>,
    /// Ci sono larghezze nuove da salvare nelle impostazioni.
    da_salvare: bool,
    misura: Option<Misura>,
}

fn archivio() -> std::sync::MutexGuard<'static, Archivio> {
    static A: OnceLock<Mutex<Archivio>> = OnceLock::new();
    A.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Carica le larghezze salvate (all'avvio del programma).
pub fn carica_larghezze(salvate: &BTreeMap<String, Vec<f32>>) {
    let mut a = archivio();
    for (k, v) in salvate {
        a.larghezze.insert(k.clone(), v.clone());
    }
}

/// Le larghezze da salvare nelle impostazioni, se sono cambiate dall'ultima volta.
pub fn larghezze_da_salvare() -> Option<BTreeMap<String, Vec<f32>>> {
    let mut a = archivio();
    if !a.da_salvare {
        return None;
    }
    a.da_salvare = false;
    Some(
        a.larghezze
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}

/// Riga in disegno: per contare le colonne delle celle.
struct RigaCorrente {
    chiave: String,
    colonna: usize,
    /// Celle dentro celle (es. un elenco in una cella): non sono colonne.
    profondita: usize,
    /// Colonna da misurare in questa riga.
    misura: Option<usize>,
}

thread_local! {
    static RIGA: RefCell<Option<RigaCorrente>> = const { RefCell::new(None) };
}

/// Entra in una cella: `true` se è la colonna da misurare.
fn entra_cella() -> bool {
    RIGA.with(|r| match r.borrow_mut().as_mut() {
        Some(r) => {
            let misura = r.profondita == 0 && r.misura == Some(r.colonna);
            if r.profondita == 0 {
                r.colonna += 1;
            }
            r.profondita += 1;
            misura
        }
        None => false,
    })
}

fn esci_cella() {
    RIGA.with(|r| {
        if let Some(r) = r.borrow_mut().as_mut() {
            r.profondita = r.profondita.saturating_sub(1);
        }
    });
}

/// Registra la larghezza del contenuto della colonna che si misura.
fn registra(larghezza: f32) {
    let chiave = RIGA.with(|r| r.borrow().as_ref().map(|r| r.chiave.clone()));
    let mut a = archivio();
    if let (Some(m), Some(k)) = (a.misura.as_mut(), chiave) {
        if m.chiave == k {
            m.massimo = m.massimo.max(larghezza);
        }
    }
}

/// Larghezza di un testo su una riga (la riga più lunga).
fn larghezza_testo(ui: &egui::Ui, testo: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    testo
        .lines()
        .map(|l| {
            ui.fonts(|f| {
                f.layout_no_wrap(l.to_string(), font.clone(), Color32::BLACK)
                    .size()
                    .x
            })
        })
        .fold(0.0, f32::max)
}

impl Tabella {
    pub fn new(colonne: &[(&str, f32)]) -> Tabella {
        let chiave = format!(
            "t_{}",
            colonne
                .iter()
                .map(|(_, w)| format!("{w:.0}"))
                .collect::<Vec<_>>()
                .join("_")
        );
        let mut colonne: Vec<(String, f32)> =
            colonne.iter().map(|(t, w)| (t.to_string(), *w)).collect();
        let mut a = archivio();
        // misura finita (doppio clic nel fotogramma prima): la colonna prende la larghezza misurata
        if a.misura.as_ref().is_some_and(|m| m.chiave == chiave) {
            let m = a.misura.take().unwrap_or(Misura {
                chiave: String::new(),
                colonna: 0,
                massimo: 0.0,
            });
            let mut v = a
                .larghezze
                .get(&chiave)
                .cloned()
                .unwrap_or_else(|| colonne.iter().map(|c| c.1).collect());
            v.resize(colonne.len(), 100.0);
            if m.colonna < v.len() && m.massimo > 0.0 {
                v[m.colonna] = (m.massimo + 10.0).max(MINIMA);
                a.larghezze.insert(chiave.clone(), v);
                a.da_salvare = true;
            }
        }
        if let Some(v) = a.larghezze.get(&chiave) {
            if v.len() == colonne.len() {
                for (c, w) in colonne.iter_mut().zip(v) {
                    c.1 = *w;
                }
            }
        }
        Tabella { colonne, chiave }
    }

    /// Larghezza della colonna `i`.
    pub fn w(&self, i: usize) -> f32 {
        self.colonne.get(i).map(|c| c.1).unwrap_or(100.0)
    }

    /// Cambia la larghezza di una colonna (trascinando il bordo).
    fn imposta(&self, i: usize, w: f32, salva: bool) {
        let mut a = archivio();
        let mut v = a
            .larghezze
            .get(&self.chiave)
            .cloned()
            .unwrap_or_else(|| self.colonne.iter().map(|c| c.1).collect());
        v.resize(self.colonne.len(), 100.0);
        if i < v.len() {
            v[i] = w.max(MINIMA);
        }
        a.larghezze.insert(self.chiave.clone(), v);
        if salva {
            a.da_salvare = true;
        }
    }

    pub fn intestazione(&self, ui: &mut egui::Ui) {
        egui::Frame::none()
            .fill(Tema::INTESTAZIONE)
            .rounding(3.0)
            .inner_margin(egui::Margin::symmetric(4.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let spazio = ui.spacing().item_spacing.x;
                    for (i, (t, w)) in self.colonne.iter().enumerate() {
                        let r = ui.allocate_ui_with_layout(
                            egui::vec2(*w, 18.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_width(*w);
                                // il titolo non allarga mai la colonna (resterebbe
                                // disallineata dalle righe): se non sta, si accorcia
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(t).strong().color(Color32::WHITE).size(13.0),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(t.as_str());
                            },
                        );
                        // bordo destro della colonna: si trascina o doppio clic
                        let x = r.response.rect.right() + spazio / 2.0;
                        let bordo = egui::Rect::from_min_max(
                            egui::pos2(x - 4.0, r.response.rect.top() - 4.0),
                            egui::pos2(x + 4.0, r.response.rect.bottom() + 4.0),
                        );
                        let b = ui
                            .interact(
                                bordo,
                                // la stessa intestazione può comparire più volte (lista materiali): si distingue dalla posizione
                                egui::Id::new((
                                    &self.chiave,
                                    "bordo",
                                    i,
                                    r.response.rect.top() as i32,
                                )),
                                egui::Sense::click_and_drag(),
                            )
                            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                        let attivo = b.hovered() || b.dragged();
                        let colore = if attivo {
                            Color32::WHITE
                        } else {
                            Color32::from_white_alpha(70)
                        };
                        ui.painter().line_segment(
                            [
                                egui::pos2(x, bordo.top() + 3.0),
                                egui::pos2(x, bordo.bottom() - 3.0),
                            ],
                            egui::Stroke::new(if attivo { 2.0_f32 } else { 1.0_f32 }, colore),
                        );
                        if b.double_clicked() {
                            // si misura nelle righe di questo fotogramma (partendo dal titolo)
                            let titolo = larghezza_testo(ui, t) + 6.0;
                            archivio().misura = Some(Misura {
                                chiave: self.chiave.clone(),
                                colonna: i,
                                massimo: titolo,
                            });
                            ui.ctx().request_repaint();
                        } else if b.dragged() {
                            let d = b.drag_delta().x;
                            if d != 0.0 {
                                let attuale = archivio()
                                    .larghezze
                                    .get(&self.chiave)
                                    .and_then(|v| v.get(i).copied())
                                    .unwrap_or(*w);
                                self.imposta(i, attuale + d, false);
                                ui.ctx().request_repaint();
                            }
                        }
                        if b.drag_stopped() {
                            let attuale = archivio()
                                .larghezze
                                .get(&self.chiave)
                                .and_then(|v| v.get(i).copied())
                                .unwrap_or(*w);
                            self.imposta(i, attuale, true);
                        }
                    }
                });
            });
    }

    /// L'intestazione resta ferma in alto e sotto scorrono solo le righe
    /// (`righe` le disegna). In orizzontale l'intestazione segue le righe.
    /// I pulsanti e le tendine messi prima restano fermi anche loro. `id`
    /// distingue le tabelle della stessa pagina.
    pub fn con_righe_scorrevoli<R>(
        &self,
        ui: &mut egui::Ui,
        id: impl std::hash::Hash,
        righe: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        let id = egui::Id::new(("tabella_scorrevole", id));
        // dove sono arrivate le righe in orizzontale (fotogramma prima)
        let x = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
        egui::ScrollArea::horizontal()
            .id_salt(id.with("intestazione"))
            .horizontal_scroll_offset(x)
            .enable_scrolling(false)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    self.intestazione(ui);
                    // la barra delle righe prende un po' di larghezza: così
                    // l'intestazione arriva in fondo come le righe
                    ui.add_space(30.0);
                });
            });
        let out = egui::ScrollArea::both()
            .id_salt(id.with("righe"))
            .auto_shrink([false, false])
            .show(ui, righe);
        let nuovo = out.state.offset.x;
        if (nuovo - x).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(id, nuovo));
            ui.ctx().request_repaint();
        }
        out.inner
    }

    /// Una riga: `sfondo` (o righe alterne con `indice`), contenuto in orizzontale.
    pub fn riga<R>(
        &self,
        ui: &mut egui::Ui,
        indice: usize,
        sfondo: Option<Color32>,
        f: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        // sempre dall'alto: centrate in altezza, con una cella più alta delle
        // altre (elenchi di lampade, testi PLC…) le righe non si allineano
        self.riga_allineata(ui, indice, sfondo, true, f)
    }

    /// Come [`Tabella::riga`], ma le celle partono tutte dall'alto (non
    /// centrate in altezza): per le righe con elenchi di codici in più
    /// colonne (codice, marca, fornitore, descrizione) che devono stare
    /// allineati riga per riga.
    pub fn riga_in_alto<R>(
        &self,
        ui: &mut egui::Ui,
        indice: usize,
        sfondo: Option<Color32>,
        f: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        self.riga_allineata(ui, indice, sfondo, true, f)
    }

    fn riga_allineata<R>(
        &self,
        ui: &mut egui::Ui,
        indice: usize,
        sfondo: Option<Color32>,
        in_alto: bool,
        f: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        // righe a due colori chiari alterni (come il Dizionario PLC)
        let fill = sfondo.unwrap_or(if indice % 2 == 1 {
            Tema::RIGA_CHIARA_2
        } else {
            Tema::RIGA_CHIARA_1
        });
        let misura = archivio()
            .misura
            .as_ref()
            .filter(|m| m.chiave == self.chiave)
            .map(|m| m.colonna);
        let prima = RIGA.with(|r| {
            r.replace(Some(RigaCorrente {
                chiave: self.chiave.clone(),
                colonna: 0,
                profondita: 0,
                misura,
            }))
        });
        let r = egui::Frame::none()
            .fill(fill)
            .inner_margin(egui::Margin::symmetric(4.0, 2.0))
            .show(ui, |ui| {
                // anche le caselle prendono il colore della riga
                if fill != Color32::TRANSPARENT {
                    ui.visuals_mut().extreme_bg_color = fill;
                }
                if in_alto {
                    ui.horizontal_top(|ui| f(ui)).inner
                } else {
                    ui.horizontal(|ui| f(ui)).inner
                }
            })
            .inner;
        RIGA.with(|r| r.replace(prima));
        r
    }

    /// Una voce di un elenco dentro una cella (una lampada, un testo PLC…):
    /// tutte alte [`ALTEZZA_VOCE`], così gli elenchi di colonne vicine
    /// restano allineati voce per voce.
    pub fn voce<R>(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), ALTEZZA_VOCE),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_height(ALTEZZA_VOCE);
                f(ui)
            },
        )
        .inner
    }

    /// Cella larga `w` (contenuto dall'alto, testi a capo).
    pub fn cella<R>(ui: &mut egui::Ui, w: f32, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let misura = entra_cella();
        let r = if misura {
            // colonna da misurare: senza limite, si registra il contenuto
            ui.allocate_ui_with_layout(
                egui::vec2(LARGO, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_max_width(LARGO);
                    let r = f(ui);
                    registra(ui.min_rect().width());
                    r
                },
            )
            .inner
        } else {
            ui.allocate_ui_with_layout(
                egui::vec2(w, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(w);
                    f(ui)
                },
            )
            .inner
        };
        esci_cella();
        r
    }

    /// Campo di testo largo `w`.
    pub fn campo(ui: &mut egui::Ui, w: f32, testo: &mut String) -> egui::Response {
        let misura = entra_cella();
        if misura {
            registra(larghezza_testo(ui, testo) + 16.0);
        }
        let r = in_spazio(ui, w, |ui| {
            ui.add(egui::TextEdit::singleline(testo).desired_width(f32::INFINITY))
        });
        esci_cella();
        r
    }

    /// Campo su più righe largo `w`.
    pub fn campo_multiplo(
        ui: &mut egui::Ui,
        w: f32,
        testo: &mut String,
        righe: usize,
    ) -> egui::Response {
        let misura = entra_cella();
        if misura {
            registra(larghezza_testo(ui, testo) + 16.0);
        }
        let r = in_spazio(ui, w, |ui| {
            ui.add(
                egui::TextEdit::multiline(testo)
                    .desired_width(f32::INFINITY)
                    .desired_rows(righe),
            )
        });
        esci_cella();
        r
    }

    /// Testo in sola lettura largo `w` (va a capo).
    pub fn testo(ui: &mut egui::Ui, w: f32, testo: &str) {
        Self::cella(ui, w, |ui| {
            ui.add(egui::Label::new(RichText::new(testo).color(Color32::from_gray(70))).wrap());
        });
    }

    /// Solo il pulsante "togli" (un clic: la riga si toglie subito; si
    /// recupera con Annulla / Ctrl+Z finché il progetto non è salvato).
    pub fn comandi_togli(ui: &mut egui::Ui, _id: impl std::hash::Hash, suggerimento: &str) -> bool {
        Self::togli(ui, suggerimento)
    }

    fn togli(ui: &mut egui::Ui, suggerimento: &str) -> bool {
        pulsante_segno(ui, Segno::Croce, true)
            .on_hover_text(suggerimento)
            .clicked()
    }

    /// Frecce su/giù e togli (disegnate, non caratteri del font: si vedono
    /// sempre). `primo` / `ultimo`: la freccia su / giù è spenta.
    pub fn comandi(
        ui: &mut egui::Ui,
        id: impl std::hash::Hash,
        primo: bool,
        ultimo: bool,
        togli_suggerimento: &str,
    ) -> Option<AzioneRiga> {
        let mut a = None;
        if pulsante_segno(ui, Segno::Su, !primo).clicked() {
            a = Some(AzioneRiga::Su);
        }
        if pulsante_segno(ui, Segno::Giu, !ultimo).clicked() {
            a = Some(AzioneRiga::Giu);
        }
        let _ = id;
        if Self::togli(ui, togli_suggerimento) {
            a = Some(AzioneRiga::Togli);
        }
        a
    }
}

/// Segno disegnato su un pulsante piccolo.
#[derive(Clone, Copy)]
enum Segno {
    Su,
    Giu,
    Croce,
}

/// Pulsante 24×22 con una freccia o la X disegnate col pennello (grigio e
/// senza clic se non `attivo`).
fn pulsante_segno(ui: &mut egui::Ui, segno: Segno, attivo: bool) -> egui::Response {
    let sense = if attivo {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), sense);
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&resp);
        let fill = if attivo {
            v.bg_fill
        } else {
            Color32::from_gray(240)
        };
        let p = ui.painter();
        p.rect(rect, 3.0, fill, v.bg_stroke);
        let c = rect.center();
        let colore = match (segno, attivo) {
            (_, false) => Color32::from_gray(190),
            (Segno::Croce, true) => Tema::ERRORE,
            _ => Color32::from_gray(55),
        };
        let punti = |v: [(f32, f32); 3]| -> Vec<egui::Pos2> {
            v.iter().map(|(x, y)| c + egui::vec2(*x, *y)).collect()
        };
        match segno {
            Segno::Su => {
                p.add(egui::Shape::convex_polygon(
                    punti([(0.0, -5.0), (6.0, 4.0), (-6.0, 4.0)]),
                    colore,
                    egui::Stroke::NONE,
                ));
            }
            Segno::Giu => {
                p.add(egui::Shape::convex_polygon(
                    punti([(-6.0, -4.0), (6.0, -4.0), (0.0, 5.0)]),
                    colore,
                    egui::Stroke::NONE,
                ));
            }
            Segno::Croce => {
                let s = egui::Stroke::new(2.4_f32, colore);
                p.line_segment([c + egui::vec2(-4.5, -4.5), c + egui::vec2(4.5, 4.5)], s);
                p.line_segment([c + egui::vec2(4.5, -4.5), c + egui::vec2(-4.5, 4.5)], s);
            }
        }
    }
    resp
}

/// Scambia l'ordine di due righe di una lista (`i` e `j` sono posizioni nella lista).
pub fn scambia<T>(lista: &mut [T], i: usize, j: usize, ordine: fn(&mut T) -> &mut i64) {
    if i >= lista.len() || j >= lista.len() || i == j {
        return;
    }
    let oi = *ordine(&mut lista[i]);
    let oj = *ordine(&mut lista[j]);
    if oi == oj {
        // ordini uguali: si separano
        *ordine(&mut lista[i]) = oj + if i < j { 1 } else { -1 };
    } else {
        *ordine(&mut lista[i]) = oj;
        *ordine(&mut lista[j]) = oi;
    }
}

/// Un widget in uno spazio largo esattamente `w`: un campo di testo messo
/// direttamente nella riga si stringe quando la tabella è più larga della
/// finestra (prende solo lo spazio che resta a destra) e le colonne dopo
/// si spostano rispetto all'intestazione; così invece occupa sempre la sua
/// colonna.
fn in_spazio<R>(ui: &mut egui::Ui, w: f32, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(w, 0.0),
        egui::Layout::top_down_justified(egui::Align::LEFT),
        |ui| {
            ui.set_width(w);
            f(ui)
        },
    )
    .inner
}
