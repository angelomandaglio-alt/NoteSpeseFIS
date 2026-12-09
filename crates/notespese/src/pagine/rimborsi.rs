//! Pagina **Rimborsi**: il resoconto di tutte le note spese inviate al
//! server, anche quelle già rimborsate (restano per sempre). Per ognuna:
//! importi inviati, stato, quando è stata rimborsata e la verifica di aver
//! ricevuto davvero il rimborso (es. in busta paga).

use eframe::egui::{self, RichText};
use notespese_core::data::oggi;
use notespese_core::db::{Archivio, NotaServer};
use notespese_core::fuso::ora_italiana;
use notespese_core::modelli::formato_importo;

use crate::ui::{titolo, Icona, Icone, Stato, Tabella, Tema};

#[derive(Default)]
pub struct PaginaRimborsi {
    /// Anno della partenza (`None`: tutti).
    anno: Option<i32>,
}

fn euro(c: i64) -> String {
    format!("{} €", formato_importo(c * 10, 2))
}

/// Solo la data di un istante UTC («07/12/2026»).
fn giorno(utc: &str) -> String {
    ora_italiana(utc).get(..10).unwrap_or("").to_string()
}

fn colore(stato: &str) -> egui::Color32 {
    match stato {
        "Rimborsata" | "Approvata" => Tema::OK,
        "Da rimborsare" => Tema::BLU,
        "Respinta" => Tema::AVVISO,
        _ => Tema::INFO,
    }
}

/// Riquadro con un titolo piccolo e un valore grande.
fn riquadro(ui: &mut egui::Ui, titolo: &str, valore: &str, nota: &str, c: egui::Color32) {
    egui::Frame::none()
        .fill(egui::Color32::WHITE)
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(205, 214, 226)))
        .rounding(8.0)
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_min_width(210.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(titolo).small().color(Tema::INFO));
                ui.label(RichText::new(valore).strong().size(22.0).color(c));
                if !nota.is_empty() {
                    ui.label(RichText::new(nota).small().weak());
                }
            });
        });
}

impl PaginaRimborsi {
    /// Ritorna la trasferta da aprire nelle Spese, se si preme «Apri».
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, icone: &Icone, stato: &mut Stato) -> Option<String> {
        let mut apri = None;
        titolo(ui, icone, Icona::Calcolatrice, "Rimborsi");
        ui.label(
            RichText::new(
                "Tutte le note spese inviate al server, anche quelle già rimborsate. Quando il rimborso arriva (es. in busta paga), segnalo come verificato.",
            )
            .small()
            .weak(),
        );
        ui.add_space(6.0);
        let tutte = a.note_inviate().unwrap_or_default();
        if tutte.is_empty() {
            ui.label(RichText::new("Nessuna nota inviata: si inviano dalla pagina Spese, «Invia al server».").weak());
            return None;
        }
        // ---- anno ----
        let mut anni: Vec<i32> = tutte.iter().map(|n| n.partenza.anno).collect();
        anni.sort_unstable_by(|x, y| y.cmp(x));
        anni.dedup();
        ui.horizontal(|ui| {
            ui.label("Anno");
            egui::ComboBox::from_id_salt("anno_rimborsi")
                .selected_text(self.anno.map(|x| x.to_string()).unwrap_or_else(|| "tutti".into()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.anno, None, "tutti");
                    for x in &anni {
                        ui.selectable_value(&mut self.anno, Some(*x), x.to_string());
                    }
                });
        });
        let note: Vec<&NotaServer> = tutte.iter().filter(|n| self.anno.map_or(true, |x| n.partenza.anno == x)).collect();

        // ---- riepilogo ----
        let somma = |f: &dyn Fn(&NotaServer) -> bool| -> (usize, i64) {
            note.iter().filter(|n| f(n)).fold((0, 0), |(k, s), n| (k + 1, s + n.rimborso))
        };
        let (n_attesa, attesa) = somma(&|n| ["Inviata", "Da rimborsare"].contains(&n.stato.as_str()) && n.rimborso > 0);
        let (n_da_verificare, da_verificare) = somma(&|n| n.stato == "Rimborsata" && n.verificata.is_none());
        let (n_ricevuti, ricevuti) = somma(&|n| n.stato == "Rimborsata" && n.verificata.is_some());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            riquadro(ui, "In attesa di rimborso", &euro(attesa), &format!("{n_attesa} note inviate o approvate"), Tema::BLU);
            riquadro(ui, "Rimborsate, da verificare", &euro(da_verificare), &format!("{n_da_verificare} note: controlla la busta paga"), if n_da_verificare > 0 { Tema::AVVISO } else { Tema::INFO });
            riquadro(ui, "Ricevute e verificate", &euro(ricevuti), &format!("{n_ricevuti} note"), Tema::OK);
        });
        ui.add_space(8.0);

        // ---- elenco ----
        let t = Tabella::new(&[
            ("", 70.0),
            ("Commessa", 151.0),
            ("Periodo", 171.0),
            ("Inviata il", 91.0),
            ("Da rimborsare", 111.0),
            ("Carta az.", 101.0),
            ("Stato", 131.0),
            ("Rimborsata il", 101.0),
            ("Ricevuto", 171.0),
        ]);
        t.intestazione(ui);
        for (k, n) in note.iter().enumerate() {
            t.riga(ui, k, None, |ui| {
                Tabella::cella(ui, t.w(0), |ui| {
                    if ui.small_button("Apri").on_hover_text("Apri le spese di questa trasferta").clicked() {
                        apri = Some(n.trasferta.clone());
                    }
                });
                Tabella::testo(ui, t.w(1), &format!("{} · {}", n.commessa, n.paese));
                let periodo = match n.ritorno {
                    Some(r) => format!("{} – {}", n.partenza.formato_it(), r.formato_it()),
                    None => format!("dal {}", n.partenza.formato_it()),
                };
                Tabella::testo(ui, t.w(2), &periodo);
                Tabella::testo(ui, t.w(3), &giorno(&n.inviata));
                Tabella::cella(ui, t.w(4), |ui| {
                    ui.label(RichText::new(euro(n.rimborso)).strong());
                });
                Tabella::testo(ui, t.w(5), &euro(n.carta));
                Tabella::cella(ui, t.w(6), |ui| {
                    let storia = n
                        .storia
                        .iter()
                        .map(|(q, s, m)| if m.is_empty() { format!("{} · {s}", ora_italiana(q)) } else { format!("{} · {s}: «{m}»", ora_italiana(q)) })
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.label(RichText::new(&n.stato).strong().color(colore(&n.stato))).on_hover_text(storia);
                });
                Tabella::testo(ui, t.w(7), &n.rimborsata_il().map(giorno).unwrap_or_default());
                Tabella::cella(ui, t.w(8), |ui| {
                    if n.stato != "Rimborsata" {
                        return;
                    }
                    let mut ricevuto = n.verificata.is_some();
                    let testo = match n.verificata {
                        Some(d) => format!("sì, verificato il {}", d.formato_it()),
                        None => "da verificare".to_string(),
                    };
                    if ui.checkbox(&mut ricevuto, testo).on_hover_text("Spunta quando hai controllato di aver ricevuto il rimborso").changed() {
                        stato.esito(
                            a.segna_verificata(&n.trasferta, ricevuto.then(oggi)),
                            if ricevuto { "Rimborso verificato" } else { "Verifica tolta" },
                        );
                    }
                });
            });
        }
        apri
    }
}
