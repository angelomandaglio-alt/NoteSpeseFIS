//! Pagina **Ore di trasferta**: le proprie ore e i giorni di trasferta per
//! mese, anno, trasferta o periodo a scelta, con il dettaglio giorno per
//! giorno. Il calcolo è quello del nucleo ([`notespese_core::riepilogo_ore`]),
//! lo stesso della pagina del server dove l'amministrazione vede tutti.

use eframe::egui::{self, RichText};
use notespese_core::data::{oggi, Data};
use notespese_core::db::Archivio;
use notespese_core::riepilogo_ore::{self as ro, Periodo};

use crate::ui::{campo_data, salva_e_apri_excel, salva_e_apri_pdf, titolo, Icona, Icone, Stato, Tabella, Tema};

const MESI: [&str; 12] = [
    "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre",
    "dicembre",
];
const SETTIMANA: [&str; 7] = ["lun", "mar", "mer", "gio", "ven", "sab", "dom"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Modo {
    #[default]
    Mese,
    Anno,
    Trasferta,
    Periodo,
}

#[derive(Default)]
pub struct PaginaOreTrasferta {
    modo: Modo,
    /// Mese scelto (`None`: quello di oggi).
    mese: Option<(i32, u32)>,
    anno: Option<i32>,
    trasferta: String,
    dal: String,
    al: String,
    /// Mostra le giornate una per una.
    dettaglio: bool,
}

/// Numero allineato a destra in una cella.
fn numero(ui: &mut egui::Ui, w: f32, t: &str, forte: bool) {
    Tabella::cella(ui, w, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = RichText::new(t);
            ui.label(if forte { r.strong() } else { r });
        });
    });
}

impl PaginaOreTrasferta {
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) {
        titolo(ui, icone, Icona::Orologio, "Ore di trasferta");
        ui.label(
            RichText::new(
                "Le tue ore del foglio ore, divise come vuole il contratto, e i giorni di trasferta: le stesse che vede l'amministrazione nel server.",
            )
            .small()
            .weak(),
        );
        ui.add_space(6.0);
        let adesso = oggi();
        let tutte = match a.trasferte_ore() {
            Ok(t) => t,
            Err(e) => {
                stato.errore(e);
                Vec::new()
            }
        };

        // ---- scelta del periodo ----
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mostra le ore per").strong());
            for (m, nome) in [(Modo::Mese, "Mese"), (Modo::Anno, "Anno"), (Modo::Trasferta, "Trasferta"), (Modo::Periodo, "Periodo a scelta")] {
                if ui.selectable_label(self.modo == m, RichText::new(nome).size(15.0)).clicked() {
                    self.modo = m;
                }
            }
        });
        ui.add_space(4.0);
        // mesi e anni con una trasferta, più quello di oggi
        let mut mesi: Vec<(i32, u32)> = vec![(adesso.anno, adesso.mese)];
        for t in &tutte {
            let mut d = Data::new(t.partenza.anno, t.partenza.mese, 1).unwrap_or(t.partenza);
            let fine = t.fine(adesso);
            while d <= fine && mesi.len() < 600 {
                mesi.push((d.anno, d.mese));
                d = if d.mese == 12 { Data::new(d.anno + 1, 1, 1) } else { Data::new(d.anno, d.mese + 1, 1) }.unwrap_or(fine.piu_giorni(1));
            }
        }
        mesi.sort();
        mesi.dedup();
        mesi.reverse();
        let mut anni: Vec<i32> = mesi.iter().map(|m| m.0).collect();
        anni.dedup();
        if self.trasferta.is_empty() || !tutte.iter().any(|t| t.uuid == self.trasferta) {
            self.trasferta = tutte.first().map(|t| t.uuid.clone()).unwrap_or_default();
        }
        if self.dal.is_empty() {
            self.dal = Data::new(adesso.anno, adesso.mese, 1).unwrap_or(adesso).formato_it();
            self.al = adesso.formato_it();
        }
        let nome_mese = |(x, y): (i32, u32)| format!("{} {x}", MESI[y as usize - 1]);
        ui.horizontal(|ui| {
            match self.modo {
                Modo::Mese => {
                    let scelto = self.mese.unwrap_or((adesso.anno, adesso.mese));
                    ui.label("Mese");
                    egui::ComboBox::from_id_salt("ore_mese").width(180.0).selected_text(nome_mese(scelto)).show_ui(ui, |ui| {
                        for m in &mesi {
                            if ui.selectable_label(*m == scelto, nome_mese(*m)).clicked() {
                                self.mese = Some(*m);
                            }
                        }
                    });
                }
                Modo::Anno => {
                    let scelto = self.anno.unwrap_or(adesso.anno);
                    ui.label("Anno");
                    egui::ComboBox::from_id_salt("ore_anno").width(100.0).selected_text(scelto.to_string()).show_ui(ui, |ui| {
                        for x in &anni {
                            if ui.selectable_label(*x == scelto, x.to_string()).clicked() {
                                self.anno = Some(*x);
                            }
                        }
                    });
                }
                Modo::Trasferta => {
                    let testo = |t: &ro::TrasfertaOre| format!("{} · dal {}", t.nome(), t.partenza.formato_it());
                    let scelta = tutte.iter().find(|t| t.uuid == self.trasferta).map(testo).unwrap_or_else(|| "nessuna trasferta".into());
                    ui.label("Trasferta");
                    egui::ComboBox::from_id_salt("ore_trasferta").width(340.0).selected_text(scelta).show_ui(ui, |ui| {
                        for t in &tutte {
                            if ui.selectable_label(t.uuid == self.trasferta, testo(t)).clicked() {
                                self.trasferta = t.uuid.clone();
                            }
                        }
                    });
                }
                Modo::Periodo => {
                    ui.label("Dal");
                    campo_data(ui, "ore_dal", &mut self.dal);
                    ui.add_space(8.0);
                    ui.label("Al");
                    campo_data(ui, "ore_al", &mut self.al);
                }
            }
            ui.add_space(16.0);
            ui.checkbox(&mut self.dettaglio, "Giorno per giorno");
        });
        let periodo = match self.modo {
            Modo::Mese => {
                let (x, y) = self.mese.unwrap_or((adesso.anno, adesso.mese));
                Periodo::Mese(x, y)
            }
            Modo::Anno => Periodo::Anno(self.anno.unwrap_or(adesso.anno)),
            Modo::Trasferta => Periodo::Trasferta(self.trasferta.clone()),
            Modo::Periodo => Periodo::Intervallo(Data::parse(&self.dal).unwrap_or(adesso), Data::parse(&self.al).unwrap_or(adesso)),
        };
        // sul PC solo le proprie trasferte: per trasferta, solo la propria
        let righe = ro::calcola(&tutte, &periodo, &|d| a.regole(d).unwrap_or_default(), adesso);
        let titolo_periodo = ro::titolo(&periodo, &tutte, adesso);

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&titolo_periodo).size(17.0).strong().color(Tema::BLU));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icone.pulsante(ui, Icona::Stampante, "Stampa PDF", !righe.is_empty()).clicked() {
                    salva_e_apri_pdf(stato, "Ore di trasferta.pdf", || Ok(ro::pdf(&righe, &titolo_periodo)));
                }
                if icone.pulsante(ui, Icona::Foglio, "Scarica Excel", !righe.is_empty()).clicked() {
                    salva_e_apri_excel(stato, "Ore di trasferta.xlsx", || Ok(ro::excel(&righe, &titolo_periodo)));
                }
            });
        });
        ui.add_space(4.0);
        if righe.is_empty() {
            ui.label(RichText::new("Nessun giorno di trasferta in questo periodo.").weak());
            return;
        }

        // ---- tabella ----
        let mut colonne: Vec<(&str, f32)> = vec![("Giorno e trasferta", 230.0), ("Giorni di trasferta", 80.0), ("di cui lavorati", 70.0)];
        colonne.extend(ro::COLONNE.iter().map(|c| (*c, 84.0)));
        colonne.push(("Totale ore", 84.0));
        let t = Tabella::new(&colonne);
        let celle = |ui: &mut egui::Ui, v: &ro::Voci, forte: bool| {
            for (i, m) in v.valori().iter().enumerate() {
                numero(ui, t.w(3 + i), &ro::hm(*m), forte);
            }
            numero(ui, t.w(12), &ro::hm(v.totale()), true);
        };
        egui::ScrollArea::both().id_salt("ore_trasferta").auto_shrink([false, false]).show(ui, |ui| {
            t.intestazione(ui);
            let mut k = 0;
            for r in &righe {
                if self.dettaglio {
                    for g in &r.giornate {
                        let sfondo = (g.tipo != notespese_core::calendario::TipoGiorno::Feriale).then_some(Tema::BARRA);
                        t.riga(ui, k, sfondo, |ui| {
                            Tabella::cella(ui, t.w(0), |ui| {
                                ui.label(RichText::new(format!(
                                    "{} {} · {}",
                                    SETTIMANA[g.data.settimana() as usize],
                                    g.data.formato_it().get(..5).unwrap_or(""),
                                    g.nome_trasferta
                                )));
                                if let Some(e) = &g.errore {
                                    ui.label(RichText::new(format!("orari da correggere: {e}")).small().color(Tema::AVVISO));
                                }
                            });
                            numero(ui, t.w(1), ro::nome_tipo(g.tipo), false);
                            numero(ui, t.w(2), if g.lavorata { "sì" } else { "riposo" }, false);
                            celle(ui, &g.voci, false);
                        });
                        k += 1;
                    }
                }
                t.riga(ui, k, Some(Tema::RIGA_SCELTA), |ui| {
                    Tabella::cella(ui, t.w(0), |ui| {
                        ui.label(RichText::new(if self.dettaglio { "Totale" } else { "Totale del periodo" }).strong());
                        let errori = r.errori();
                        if errori > 0 {
                            ui.label(
                                RichText::new(format!("{errori} {} con orari da correggere nel Foglio ore", if errori == 1 { "giorno" } else { "giorni" }))
                                    .small()
                                    .color(Tema::AVVISO),
                            );
                        }
                    });
                    numero(ui, t.w(1), &r.giorni.to_string(), true);
                    numero(ui, t.w(2), &r.lavorati.to_string(), true);
                    celle(ui, &r.voci, true);
                });
                k += 1;
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Ore in ore:minuti. «Giorni di trasferta»: tutti i giorni fuori sede, dalla partenza al rientro (o a oggi se è in corso), anche quelli di riposo. Il viaggio di sabato e nei festivi è nella sua colonna.",
                )
                .small()
                .weak(),
            );
        });
    }
}
