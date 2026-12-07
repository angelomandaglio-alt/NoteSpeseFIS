//! Classe [`PaginaCodici`]: in Impostazioni, le tabelle dei **paesi** e
//! delle **valute** (codice, nome, fuso, ora legale, alfabeto, decimali).
//!
//! Il codice è la chiave e non si cambia (si cancella e si crea di nuovo);
//! gli altri campi si salvano quando si esce dal campo. Cancellare un paese
//! lo toglie da commesse, trasferte e spese; una valuta usata da spese non si
//! cancella.

use eframe::egui::{self, RichText};
use notespese_core::db::Archivio;
use notespese_core::fuso::{formato_scarto, parse_scarto, OraLegale};
use notespese_core::modelli::{Paese, Valuta};

use super::{finestra_conferma, Conferma};
use crate::ui::copia;
use crate::ui::tendina::{self, nome_legale, NuovoCodice, TipoCodice};
use crate::ui::{Icone, Stato, Tabella, Tema};

/// Paese in modifica, con il fuso come testo.
struct RigaPaese {
    p: Paese,
    fuso: String,
}

#[derive(Default)]
pub struct PaginaCodici {
    paesi: Vec<RigaPaese>,
    valute: Vec<Valuta>,
    caricato: bool,
    nuovo: NuovoCodice,
    conferma: Option<(TipoCodice, Conferma)>,
}

impl PaginaCodici {
    fn ricarica(&mut self, a: &Archivio) {
        self.paesi = a
            .paesi()
            .unwrap_or_default()
            .into_iter()
            .map(|p| RigaPaese { fuso: formato_scarto(p.fuso.standard), p })
            .collect();
        self.valute = a.valute().unwrap_or_default();
        self.caricato = true;
    }

    pub fn mostra(
        &mut self,
        ui: &mut egui::Ui,
        a: &Archivio,
        icone: &Icone,
        stato: &mut Stato,
        tipo: TipoCodice,
    ) {
        if !self.caricato {
            self.ricarica(a);
        }
        let titolo = match tipo {
            TipoCodice::Paese => "Paesi",
            TipoCodice::Valuta => "Valute",
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(titolo).strong().size(17.0).color(Tema::BLU));
            self.nuovo.pulsante(ui, icone, tipo, 0);
        });
        match tipo {
            TipoCodice::Paese => self.paesi(ui, a, stato),
            TipoCodice::Valuta => self.valute(ui, a, stato),
        }
    }

    fn paesi(&mut self, ui: &mut egui::Ui, a: &Archivio, stato: &mut Stato) {
        let elenco_valute: Vec<(String, String)> =
            self.valute.iter().map(|v| (v.codice.clone(), v.nome.clone())).collect();
        let t = Tabella::new(&[
            ("", 30.0),
            ("Codice", 60.0),
            ("Nome", 170.0),
            ("Valuta", 150.0),
            ("Fuso (UTC)", 80.0),
            ("Ora legale", 120.0),
            ("Alfabeto", 100.0),
        ]);
        let mut da_salvare: Option<usize> = None;
        let mut togli: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("tabella_paesi")
            .max_height(520.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                t.intestazione(ui);
                for (i, r) in self.paesi.iter_mut().enumerate() {
                    t.riga(ui, i, None, |ui| {
                        Tabella::cella(ui, t.w(0), |ui| {
                            if Tabella::comandi_togli(ui, ("togli_paese", i), "Cancella il paese") {
                                togli = Some(i);
                            }
                        });
                        Tabella::cella(ui, t.w(1), |ui| {
                            let l = ui.label(RichText::new(&r.p.codice).strong()).on_hover_text(copia::AIUTO);
                            copia::solo_copia(ui, &l, &r.p.codice);
                        });
                        if Tabella::campo(ui, t.w(2), &mut r.p.nome).lost_focus() {
                            da_salvare = Some(i);
                        }
                        Tabella::cella(ui, t.w(3), |ui| {
                            if tendina::codici(ui, ("valuta_paese", i), &elenco_valute, &mut r.p.valuta, t.w(3) - 10.0) {
                                da_salvare = Some(i);
                            }
                        });
                        if Tabella::campo(ui, t.w(4), &mut r.fuso).lost_focus() {
                            da_salvare = Some(i);
                        }
                        Tabella::cella(ui, t.w(5), |ui| {
                            let prima = r.p.fuso.legale;
                            egui::ComboBox::from_id_salt(("legale_paese", i))
                                .width(t.w(5) - 10.0)
                                .selected_text(nome_legale(r.p.fuso.legale))
                                .show_ui(ui, |ui| {
                                    for l in [OraLegale::Nessuna, OraLegale::Europa, OraLegale::NordAmerica] {
                                        ui.selectable_value(&mut r.p.fuso.legale, l, nome_legale(l));
                                    }
                                });
                            if r.p.fuso.legale != prima {
                                da_salvare = Some(i);
                            }
                        });
                        if Tabella::campo(ui, t.w(6), &mut r.p.alfabeto).lost_focus() {
                            da_salvare = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = da_salvare {
            let r = &mut self.paesi[i];
            match parse_scarto(&r.fuso) {
                Some(f) => {
                    r.p.fuso.standard = f;
                    r.fuso = formato_scarto(f);
                    let esito = a.salva_paese(&r.p);
                    stato.esito(esito, "Paese salvato");
                }
                None => stato.errore("Fuso non valido (es. +1, +05:30, -3)"),
            }
        }
        if let Some(i) = togli {
            let p = &self.paesi[i].p;
            self.conferma = Some((
                TipoCodice::Paese,
                Conferma {
                    testo: format!("Cancellare il paese {} – {}? Dove è usato, viene tolto.", p.codice, p.nome),
                    uuid: p.codice.clone(),
                },
            ));
        }
    }

    fn valute(&mut self, ui: &mut egui::Ui, a: &Archivio, stato: &mut Stato) {
        let t = Tabella::new(&[("", 30.0), ("Codice", 70.0), ("Nome", 220.0), ("Decimali", 80.0)]);
        let mut da_salvare: Option<usize> = None;
        let mut togli: Option<usize> = None;
        egui::ScrollArea::vertical()
            .id_salt("tabella_valute")
            .max_height(520.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                t.intestazione(ui);
                for (i, v) in self.valute.iter_mut().enumerate() {
                    t.riga(ui, i, None, |ui| {
                        Tabella::cella(ui, t.w(0), |ui| {
                            if Tabella::comandi_togli(ui, ("togli_valuta", i), "Cancella la valuta") {
                                togli = Some(i);
                            }
                        });
                        Tabella::cella(ui, t.w(1), |ui| {
                            let l = ui.label(RichText::new(&v.codice).strong()).on_hover_text(copia::AIUTO);
                            copia::solo_copia(ui, &l, &v.codice);
                        });
                        if Tabella::campo(ui, t.w(2), &mut v.nome).lost_focus() {
                            da_salvare = Some(i);
                        }
                        Tabella::cella(ui, t.w(3), |ui| {
                            if ui.add(egui::DragValue::new(&mut v.decimali).range(0..=3)).changed() {
                                da_salvare = Some(i);
                            }
                        });
                    });
                }
            });
        if let Some(i) = da_salvare {
            let esito = a.salva_valuta(&self.valute[i]);
            stato.esito(esito, "Valuta salvata");
        }
        if let Some(i) = togli {
            let v = &self.valute[i];
            self.conferma = Some((
                TipoCodice::Valuta,
                Conferma {
                    testo: format!("Cancellare la valuta {} – {}?", v.codice, v.nome),
                    uuid: v.codice.clone(),
                },
            ));
        }
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if self.nuovo.finestra(ctx, a, stato).is_some() {
            self.ricarica(a);
        }
        if let Some((tipo, c)) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    let r = match tipo {
                        TipoCodice::Paese => a.elimina_paese(&c.uuid),
                        TipoCodice::Valuta => a.elimina_valuta(&c.uuid),
                    };
                    match r {
                        Ok(n) => stato.ok(format!("Cancellato; riferimenti tolti: {n}")),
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
