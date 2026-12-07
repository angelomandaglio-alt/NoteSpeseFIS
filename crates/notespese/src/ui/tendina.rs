//! Tendine prese dalle **tabelle di riferimento** (mai testo riscritto a
//! mano): i valori si scelgono solo dall'elenco, con il pulsante + accanto
//! per aggiungerne uno nuovo ([`NuovaVoce`] per le voci, [`NuovoCodice`] per
//! paesi e valute). Ogni tendina ha copia e incolla ([`super::copia`]).

use eframe::egui;
use notespese_core::db::Archivio;
use notespese_core::fuso::{parse_scarto, Fuso, OraLegale};
use notespese_core::modelli::{Elenco, Paese, Valuta, Voce};

use super::copia::{self, Valore};
use super::{Icona, Icone, Stato};

/// Tendina con la casella di ricerca: aprendola si scrive e l'elenco si
/// filtra per le lettere digitate (prima quelle che iniziano così, poi
/// quelle che le contengono); Invio sceglie la prima. `voci` sono
/// (chiave salvata, testo mostrato); con `vuota` c'è anche la voce "—".
fn filtrabile(
    ui: &mut egui::Ui,
    id: egui::Id,
    voci: &[(String, String)],
    scelta: &mut String,
    larghezza: f32,
    vuota: bool,
) -> egui::Response {
    let testo = voci
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(scelta))
        .map(|(_, t)| t.clone())
        .unwrap_or_else(|| if scelta.is_empty() { "—".into() } else { scelta.clone() });
    let id_filtro = id.with("filtro");
    let mut filtro: String = ui.data(|d| d.get_temp(id_filtro)).unwrap_or_default();
    let mut scelto: Option<String> = None;
    let mut aperta = false;
    // pulsante come una tendina, con la freccia disegnata a destra
    // testo accorciato perché il pulsante non si allarghi oltre la tendina
    let max_car = ((larghezza - 24.0) / 7.5).max(4.0) as usize;
    let testo = if testo.chars().count() > max_car {
        format!("{}…", testo.chars().take(max_car.saturating_sub(1)).collect::<String>())
    } else {
        testo
    };
    let r = ui.add(
        egui::Button::new(egui::RichText::new(testo))
            .min_size(egui::vec2(larghezza, ui.spacing().interact_size.y)),
    );
    {
        let c = egui::pos2(r.rect.right() - 10.0, r.rect.center().y);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![c + egui::vec2(-4.0, -2.0), c + egui::vec2(4.0, -2.0), c + egui::vec2(0.0, 3.0)],
            ui.visuals().text_color(),
            egui::Stroke::NONE,
        ));
    }
    let id_popup = id.with("popup");
    if r.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id_popup));
    }
    egui::popup_below_widget(
        ui,
        id_popup,
        &r,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            aperta = true;
            ui.set_min_width(larghezza.max(180.0));
            let campo = ui.add(
                egui::TextEdit::singleline(&mut filtro)
                    .hint_text("scrivi per cercare…")
                    .desired_width(larghezza.max(180.0) - 12.0),
            );
            campo.request_focus();
            let f = filtro.trim().to_lowercase();
            let mut trovate: Vec<&(String, String)> = voci
                .iter()
                .filter(|(c, t)| f.is_empty() || c.to_lowercase().contains(&f) || t.to_lowercase().contains(&f))
                .collect();
            // prima quelle che iniziano con le lettere scritte
            trovate.sort_by_key(|(c, t)| {
                !(c.to_lowercase().starts_with(&f) || t.to_lowercase().starts_with(&f))
            });
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some((c, _)) = trovate.first() {
                    scelto = Some(c.clone());
                }
            }
            ui.separator();
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                if vuota && f.is_empty() && ui.selectable_label(scelta.is_empty(), "—").clicked() {
                    scelto = Some(String::new());
                }
                for (c, t) in &trovate {
                    if ui.selectable_label(c == scelta, t.as_str()).clicked() {
                        scelto = Some(c.clone());
                    }
                }
                if trovate.is_empty() {
                    ui.label(egui::RichText::new("nessuna voce").weak());
                }
            });
        },
    );
    if let Some(c) = scelto {
        *scelta = c;
        filtro.clear();
        ui.memory_mut(|m| m.close_popup());
    }
    // tendina chiusa: si svuota la ricerca per la prossima volta
    if !aperta {
        filtro.clear();
    }
    ui.data_mut(|d| d.insert_temp(id_filtro, filtro));
    r
}

/// Tendina di voci: `scelta` è l'UUID della voce (vuoto = nessuna).
/// Restituisce `true` se la scelta è cambiata.
pub fn voci(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    elenco: &[Voce],
    scelta: &mut String,
    larghezza: f32,
) -> bool {
    let prima = scelta.clone();
    let voci: Vec<(String, String)> = elenco.iter().map(|v| (v.uuid.clone(), v.nome.clone())).collect();
    let r = filtrabile(ui, egui::Id::new(id), &voci, scelta, larghezza, true).on_hover_text(copia::AIUTO);
    let valori: Vec<Valore> = elenco
        .iter()
        .map(|v| Valore { chiave: v.uuid.clone(), copia: v.nome.clone(), alias: String::new() })
        .collect();
    copia::copia_incolla(ui, &r, scelta, &valori);
    *scelta != prima
}

/// Tendina di codici con descrizione (paesi, valute): `scelta` è il codice.
pub fn codici(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    elenco: &[(String, String)],
    scelta: &mut String,
    larghezza: f32,
) -> bool {
    let prima = scelta.clone();
    let voci: Vec<(String, String)> = elenco.iter().map(|(c, n)| (c.clone(), format!("{c} – {n}"))).collect();
    let r = filtrabile(ui, egui::Id::new(id), &voci, scelta, larghezza, false).on_hover_text(copia::AIUTO);
    let valori: Vec<Valore> = elenco
        .iter()
        .map(|(c, n)| Valore { chiave: c.clone(), copia: c.clone(), alias: n.clone() })
        .collect();
    copia::copia_incolla(ui, &r, scelta, &valori);
    *scelta != prima
}

/// Il ＋ accanto a una tendina: apre la piccola finestra per una voce nuova.
#[derive(Default)]
pub struct NuovaVoce {
    aperta: Option<(Elenco, String)>,
}

impl NuovaVoce {
    /// Pulsante ＋ (da mettere subito dopo la tendina).
    pub fn pulsante(&mut self, ui: &mut egui::Ui, icone: &Icone, elenco: Elenco) {
        if icone
            .pulsante_icona(ui, Icona::Aggiungi, true)
            .on_hover_text(format!("Aggiungi a «{}»", elenco.nome()))
            .clicked()
        {
            self.aperta = Some((elenco, String::new()));
        }
    }

    /// Apre la finestra della voce nuova (per un + disegnato altrove).
    pub fn apri(&mut self, elenco: Elenco) {
        self.aperta = Some((elenco, String::new()));
    }

    /// Finestra della voce nuova; se salvata restituisce (elenco, UUID) da
    /// mettere come scelta nella tendina.
    pub fn finestra(
        &mut self,
        ctx: &egui::Context,
        a: &Archivio,
        stato: &mut Stato,
    ) -> Option<(Elenco, String)> {
        let (elenco, nome) = self.aperta.as_mut()?;
        let elenco = *elenco;
        let mut chiudi = false;
        let mut salvata = None;
        egui::Window::new(format!("Nuova voce – {}", elenco.nome()))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(nome).desired_width(320.0));
                r.request_focus();
                let invio = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if (ui.button("Aggiungi").clicked() || invio) && !nome.trim().is_empty() {
                        let mut v = Voce {
                            nome: nome.trim().to_string(),
                            ..Default::default()
                        };
                        if stato
                            .esito(a.salva_voce(elenco, &mut v), "Voce aggiunta")
                            .is_some()
                        {
                            salvata = Some((elenco, v.uuid));
                            chiudi = true;
                        }
                    }
                    if ui.button("Annulla").clicked() {
                        chiudi = true;
                    }
                });
            });
        if chiudi {
            self.aperta = None;
        }
        salvata
    }
}

/// Paese o valuta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoCodice {
    Paese,
    Valuta,
}

/// Campi della finestra "nuovo paese / nuova valuta".
struct Campi {
    tipo: TipoCodice,
    /// A quale campo della pagina va il codice creato.
    campo: usize,
    codice: String,
    nome: String,
    valuta: String,
    fuso: String,
    legale: OraLegale,
    alfabeto: String,
    decimali: u32,
}

/// Il + accanto alle tendine dei paesi e delle valute.
#[derive(Default)]
pub struct NuovoCodice {
    aperta: Option<Campi>,
}

impl NuovoCodice {
    /// Pulsante + (`campo` dice alla pagina dove mettere il codice creato).
    pub fn pulsante(&mut self, ui: &mut egui::Ui, icone: &Icone, tipo: TipoCodice, campo: usize) {
        let aiuto = match tipo {
            TipoCodice::Paese => "Aggiungi un paese",
            TipoCodice::Valuta => "Aggiungi una valuta",
        };
        if icone.pulsante_icona(ui, Icona::Aggiungi, true).on_hover_text(aiuto).clicked() {
            self.apri(tipo, campo);
        }
    }

    /// Apre la finestra (per un + disegnato altrove).
    pub fn apri(&mut self, tipo: TipoCodice, campo: usize) {
        {
            self.aperta = Some(Campi {
                tipo,
                campo,
                codice: String::new(),
                nome: String::new(),
                valuta: String::new(),
                fuso: "+1".into(),
                legale: OraLegale::Nessuna,
                alfabeto: "latino".into(),
                decimali: 2,
            });
        }
    }

    /// Finestra; se salvato restituisce (tipo, campo, codice).
    pub fn finestra(
        &mut self,
        ctx: &egui::Context,
        a: &Archivio,
        stato: &mut Stato,
    ) -> Option<(TipoCodice, usize, String)> {
        let c = self.aperta.as_mut()?;
        let mut chiudi = false;
        let mut fatto = None;
        let titolo = match c.tipo {
            TipoCodice::Paese => "Nuovo paese",
            TipoCodice::Valuta => "Nuova valuta",
        };
        egui::Window::new(titolo)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Grid::new("nuovo_codice").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    match c.tipo {
                        TipoCodice::Paese => {
                            ui.label("Codice (2 lettere, es. SG)");
                            ui.add(egui::TextEdit::singleline(&mut c.codice).desired_width(60.0));
                            ui.end_row();
                            ui.label("Nome");
                            ui.add(egui::TextEdit::singleline(&mut c.nome).desired_width(220.0));
                            ui.end_row();
                            ui.label("Valuta");
                            let valute: Vec<(String, String)> = a
                                .valute()
                                .unwrap_or_default()
                                .into_iter()
                                .map(|v| (v.codice, v.nome))
                                .collect();
                            codici(ui, "valuta_nuovo_paese", &valute, &mut c.valuta, 220.0);
                            ui.end_row();
                            ui.label("Fuso da UTC (es. +1, +05:30)");
                            ui.add(egui::TextEdit::singleline(&mut c.fuso).desired_width(80.0));
                            ui.end_row();
                            ui.label("Ora legale");
                            egui::ComboBox::from_id_salt("legale_nuovo_paese")
                                .selected_text(nome_legale(c.legale))
                                .show_ui(ui, |ui| {
                                    for l in [OraLegale::Nessuna, OraLegale::Europa, OraLegale::NordAmerica] {
                                        ui.selectable_value(&mut c.legale, l, nome_legale(l));
                                    }
                                });
                            ui.end_row();
                            ui.label("Alfabeto");
                            ui.add(egui::TextEdit::singleline(&mut c.alfabeto).desired_width(140.0));
                            ui.end_row();
                        }
                        TipoCodice::Valuta => {
                            ui.label("Codice (3 lettere, es. SGD)");
                            ui.add(egui::TextEdit::singleline(&mut c.codice).desired_width(60.0));
                            ui.end_row();
                            ui.label("Nome");
                            ui.add(egui::TextEdit::singleline(&mut c.nome).desired_width(220.0));
                            ui.end_row();
                            ui.label("Decimali");
                            ui.add(egui::DragValue::new(&mut c.decimali).range(0..=3));
                            ui.end_row();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Aggiungi").clicked() {
                        let codice = c.codice.trim().to_uppercase();
                        let r = match c.tipo {
                            TipoCodice::Paese => {
                                if codice.len() != 2 || !codice.chars().all(|x| x.is_ascii_alphabetic()) {
                                    Err("il codice del paese ha 2 lettere (es. SG)".to_string())
                                } else if let Some(f) = parse_scarto(&c.fuso) {
                                    a.salva_paese(&Paese {
                                        codice: codice.clone(),
                                        nome: c.nome.trim().to_string(),
                                        valuta: c.valuta.clone(),
                                        fuso: Fuso { standard: f, legale: c.legale },
                                        alfabeto: c.alfabeto.trim().to_string(),
                                    })
                                } else {
                                    Err("fuso non valido (es. +1, +05:30, -3)".to_string())
                                }
                            }
                            TipoCodice::Valuta => a.salva_valuta(&Valuta {
                                codice: codice.clone(),
                                nome: c.nome.trim().to_string(),
                                decimali: c.decimali,
                            }),
                        };
                        if stato.esito(r, "Aggiunto").is_some() {
                            fatto = Some((c.tipo, c.campo, codice));
                            chiudi = true;
                        }
                    }
                    if ui.button("Annulla").clicked() {
                        chiudi = true;
                    }
                });
            });
        if chiudi {
            self.aperta = None;
        }
        fatto
    }
}

/// Nome della regola dell'ora legale.
pub fn nome_legale(l: OraLegale) -> &'static str {
    match l {
        OraLegale::Nessuna => "Nessuna",
        OraLegale::Europa => "Europa",
        OraLegale::NordAmerica => "Nord America",
    }
}
