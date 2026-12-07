//! Campo **data**: si scrive a mano (`gg/mm/aaaa`) oppure si sceglie dal
//! calendario con il pulsante a destra. Il disegno del pulsante e delle
//! frecce è fatto col pennello (nessun simbolo del font che potrebbe mancare).

use eframe::egui::{self, Color32, RichText};
use notespese_core::data::{giorni_del_mese, oggi, Data, Settimana};

use super::Tema;

const MESI: [&str; 12] = [
    "Gennaio", "Febbraio", "Marzo", "Aprile", "Maggio", "Giugno", "Luglio", "Agosto",
    "Settembre", "Ottobre", "Novembre", "Dicembre",
];

/// Mese mostrato dal calendario aperto (anno, mese).
#[derive(Clone, Copy, Default)]
struct Aperto(Option<(i32, u32)>);

/// Pulsante 26×24 col disegno di un calendario.
fn pulsante_calendario(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 24.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&resp);
        let p = ui.painter();
        p.rect(rect, 3.0, v.bg_fill, v.bg_stroke);
        let r = rect.shrink2(egui::vec2(6.0, 5.0));
        p.rect_stroke(r, 1.5, egui::Stroke::new(1.2_f32, Color32::from_gray(60)));
        let testa = egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, r.min.y + 3.5));
        p.rect_filled(testa, 1.0, Tema::BLU);
        for riga in 0..2 {
            for col in 0..3 {
                let c = egui::pos2(
                    r.min.x + 3.0 + col as f32 * 4.0,
                    r.min.y + 7.0 + riga as f32 * 3.5,
                );
                p.circle_filled(c, 0.9, Color32::from_gray(60));
            }
        }
    }
    resp.on_hover_text("Scegli dal calendario")
}

/// Freccia sinistra/destra disegnata (cambia mese).
fn freccia(ui: &mut egui::Ui, destra: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), egui::Sense::click());
    let v = ui.style().interact(&resp);
    let p = ui.painter();
    p.rect(rect, 3.0, v.bg_fill, v.bg_stroke);
    let c = rect.center();
    let s = if destra { 1.0 } else { -1.0 };
    p.add(egui::Shape::convex_polygon(
        vec![
            c + egui::vec2(4.0 * s, 0.0),
            c + egui::vec2(-3.0 * s, -5.0),
            c + egui::vec2(-3.0 * s, 5.0),
        ],
        Color32::from_gray(55),
        egui::Stroke::NONE,
    ));
    resp.clicked()
}

/// Campo data con il calendario. `testo` è la data scritta (`gg/mm/aaaa`).
/// Restituisce `true` se è cambiata.
pub fn campo_data(ui: &mut egui::Ui, id: impl std::hash::Hash, testo: &mut String) -> bool {
    let id = egui::Id::new(("campo_data", id));
    let prima = testo.clone();
    let mut aperto = ui.data(|d| d.get_temp::<Aperto>(id)).unwrap_or_default();
    let mut bottone = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.add(egui::TextEdit::singleline(testo).desired_width(95.0).hint_text("gg/mm/aaaa"));
        let r = pulsante_calendario(ui);
        if r.clicked() {
            aperto.0 = match aperto.0 {
                Some(_) => None,
                None => {
                    let d = Data::parse(testo).unwrap_or_else(oggi);
                    Some((d.anno, d.mese))
                }
            };
        }
        bottone = Some(r.rect);
    });
    if let (Some((anno, mese)), Some(rect)) = (aperto.0, bottone) {
        let scelta = Data::parse(testo);
        let oggi = oggi();
        let mut nuovo = Some((anno, mese));
        let area = egui::Area::new(id.with("calendario"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.left_bottom() + egui::vec2(-150.0, 2.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if freccia(ui, false) {
                            nuovo = Some(if mese == 1 { (anno - 1, 12) } else { (anno, mese - 1) });
                        }
                        ui.add_sized(
                            [150.0, 22.0],
                            egui::Label::new(
                                RichText::new(format!("{} {anno}", MESI[(mese - 1) as usize]))
                                    .strong()
                                    .color(Tema::BLU),
                            ),
                        );
                        if freccia(ui, true) {
                            nuovo = Some(if mese == 12 { (anno + 1, 1) } else { (anno, mese + 1) });
                        }
                    });
                    egui::Grid::new(id.with("giorni"))
                        .spacing([2.0, 2.0])
                        .show(ui, |ui| {
                            for g in ["L", "M", "M", "G", "V", "S", "D"] {
                                ui.add_sized([28.0, 18.0], egui::Label::new(RichText::new(g).small().weak()));
                            }
                            ui.end_row();
                            let primo = Data::new(anno, mese, 1).unwrap_or(oggi);
                            let vuoti = match primo.settimana() {
                                Settimana::Lunedi => 0,
                                Settimana::Martedi => 1,
                                Settimana::Mercoledi => 2,
                                Settimana::Giovedi => 3,
                                Settimana::Venerdi => 4,
                                Settimana::Sabato => 5,
                                Settimana::Domenica => 6,
                            };
                            for _ in 0..vuoti {
                                ui.label("");
                            }
                            let mut col = vuoti;
                            for g in 1..=giorni_del_mese(anno, mese) {
                                let d = Data { anno, mese, giorno: g };
                                let mut t = RichText::new(g.to_string());
                                if d == oggi {
                                    t = t.strong().color(Tema::BLU);
                                }
                                if col >= 5 {
                                    t = t.color(Tema::ERRORE);
                                }
                                let b = egui::Button::new(t).selected(scelta == Some(d)).min_size(egui::vec2(28.0, 22.0));
                                if ui.add(b).clicked() {
                                    *testo = d.formato_it();
                                    nuovo = None;
                                }
                                col += 1;
                                if col == 7 {
                                    col = 0;
                                    ui.end_row();
                                }
                            }
                        });
                    ui.horizontal(|ui| {
                        if ui.small_button("Oggi").clicked() {
                            *testo = oggi.formato_it();
                            nuovo = None;
                        }
                        if ui.small_button("Chiudi").clicked() {
                            nuovo = None;
                        }
                    });
                });
            });
        // clic fuori dal calendario e dal pulsante: si chiude
        let fuori = ui.input(|i| i.pointer.any_pressed())
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| !area.response.rect.contains(p) && !rect.contains(p));
        if fuori {
            nuovo = None;
        }
        aperto.0 = nuovo;
    }
    ui.data_mut(|d| d.insert_temp(id, aperto));
    *testo != prima
}
