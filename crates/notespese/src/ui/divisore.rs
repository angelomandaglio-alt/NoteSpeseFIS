//! Parti di una pagina in riquadri separati, con l'altezza regolabile.
//!
//! * [`sezione`]: riquadro con bordo e sfondo, così si vede che è una parte
//!   a sé della pagina (per esempio «Giorni segnati» e «Ore calcolate»).
//! * [`Divisore`]: barra da trascinare sotto una sezione per darle più o
//!   meno altezza. L'altezza si ricorda (tabella `impostazioni`).
//!   Con [`Divisore::maniglia_laterale`] la barra è verticale, tra due parti
//!   affiancate, e regola la larghezza di quella a sinistra.

use eframe::egui::{self, Color32, CursorIcon, RichText, Sense, Stroke};
use notespese_core::db::Archivio;

use super::Tema;

/// Riquadro di una parte della pagina: titolo blu, bordo e sfondo chiaro.
/// `intestazione` disegna la riga del titolo (titolo e, se servono, pulsanti).
pub fn sezione<R>(
    ui: &mut egui::Ui,
    intestazione: impl FnOnce(&mut egui::Ui),
    contenuto: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::none()
        .fill(Color32::from_rgb(250, 252, 255))
        .stroke(Stroke::new(1.5_f32, Color32::from_rgb(150, 180, 215)))
        .rounding(6.0)
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(intestazione);
            ui.add_space(4.0);
            contenuto(ui)
        })
        .inner
}

/// Titolo di una sezione (come quelli già usati nelle pagine).
pub fn titolo_sezione(ui: &mut egui::Ui, testo: &str) {
    ui.label(RichText::new(testo).strong().size(17.0).color(Tema::BLU));
}

/// Altezza regolabile di una sezione, ricordata con la sua `chiave`.
pub struct Divisore {
    chiave: &'static str,
    predefinita: f32,
    min: f32,
}

impl Divisore {
    pub const fn new(chiave: &'static str, predefinita: f32, min: f32) -> Divisore {
        Divisore {
            chiave,
            predefinita,
            min,
        }
    }

    fn id(&self) -> egui::Id {
        egui::Id::new(("divisore", self.chiave))
    }

    /// Altezza da dare alla sezione sopra il divisore.
    pub fn altezza(&self, ui: &egui::Ui, a: &Archivio) -> f32 {
        if let Some(h) = ui.data(|d| d.get_temp::<f32>(self.id())) {
            return h;
        }
        let h = a
            .impostazione(&format!("altezza.{}", self.chiave))
            .ok()
            .flatten()
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(self.predefinita)
            .max(self.min);
        ui.data_mut(|d| d.insert_temp(self.id(), h));
        h
    }

    /// La barra da trascinare (su e giù) sotto la sezione.
    /// Barra verticale da trascinare (a destra e a sinistra) nel rettangolo
    /// `rect`, tra due parti affiancate: regola la larghezza di quella a
    /// sinistra, che si legge con [`Divisore::altezza`].
    pub fn maniglia_laterale(&self, ui: &mut egui::Ui, a: &Archivio, rect: egui::Rect, massima: f32) {
        let w = self.altezza(ui, a);
        let r = ui.interact(rect, self.id().with("maniglia"), Sense::click_and_drag());
        let attiva = r.hovered() || r.dragged();
        if attiva {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        let colore = if attiva { Tema::BLU } else { Color32::from_rgb(160, 175, 195) };
        let c = rect.center();
        ui.painter().line_segment(
            [egui::pos2(c.x, rect.top() + 4.0), egui::pos2(c.x, rect.bottom() - 4.0)],
            Stroke::new(if attiva { 2.0_f32 } else { 1.0 }, colore),
        );
        // presa: tre trattini verticali, in alto dove si vede subito
        let centro = egui::pos2(c.x, rect.top() + 60.0_f32.min(rect.height() / 2.0));
        let presa = egui::Rect::from_center_size(centro, egui::vec2(10.0, 46.0));
        ui.painter().rect_filled(presa, 4.0, if attiva { Tema::BLU } else { Color32::from_rgb(200, 212, 228) });
        for k in -1..=1 {
            let x = centro.x + k as f32 * 2.5;
            ui.painter().line_segment(
                [egui::pos2(x, centro.y - 12.0), egui::pos2(x, centro.y + 12.0)],
                Stroke::new(1.0_f32, Color32::WHITE),
            );
        }
        if r.dragged() {
            let nuova = (w + r.drag_delta().x).clamp(self.min, massima.max(self.min));
            ui.data_mut(|d| d.insert_temp(self.id(), nuova));
        }
        if r.drag_stopped() {
            let _ = a.imposta(&format!("altezza.{}", self.chiave), &format!("{:.0}", self.altezza(ui, a)));
        }
        if r.double_clicked() {
            ui.data_mut(|d| d.insert_temp(self.id(), self.predefinita));
            let _ = a.imposta(&format!("altezza.{}", self.chiave), &format!("{:.0}", self.predefinita));
        }
        r.on_hover_text("Trascina a destra o a sinistra per cambiare la larghezza delle due parti\n(doppio clic: larghezza iniziale)");
    }

    pub fn maniglia(&self, ui: &mut egui::Ui, a: &Archivio) {
        let h = self.altezza(ui, a);
        let (rect, r) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 14.0), Sense::drag());
        let attiva = r.hovered() || r.dragged();
        if attiva {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
        let colore = if attiva {
            Tema::BLU
        } else {
            Color32::from_rgb(160, 175, 195)
        };
        let c = rect.center();
        ui.painter().line_segment(
            [
                egui::pos2(rect.left() + 4.0, c.y),
                egui::pos2(rect.right() - 4.0, c.y),
            ],
            Stroke::new(if attiva { 2.0_f32 } else { 1.0 }, colore),
        );
        // presa al centro: tre trattini
        let presa = egui::Rect::from_center_size(c, egui::vec2(46.0, 10.0));
        ui.painter().rect_filled(
            presa,
            4.0,
            if attiva {
                Tema::BLU
            } else {
                Color32::from_rgb(200, 212, 228)
            },
        );
        for k in -1..=1 {
            let y = c.y + k as f32 * 2.5;
            ui.painter().line_segment(
                [egui::pos2(c.x - 12.0, y), egui::pos2(c.x + 12.0, y)],
                Stroke::new(1.0_f32, Color32::WHITE),
            );
        }
        if r.dragged() {
            let nuova = (h + r.drag_delta().y).max(self.min);
            ui.data_mut(|d| d.insert_temp(self.id(), nuova));
        }
        if r.drag_stopped() {
            let _ = a.imposta(
                &format!("altezza.{}", self.chiave),
                &format!("{:.0}", self.altezza(ui, a)),
            );
        }
        if r.double_clicked() {
            ui.data_mut(|d| d.insert_temp(self.id(), self.predefinita));
            let _ = a.imposta(
                &format!("altezza.{}", self.chiave),
                &format!("{:.0}", self.predefinita),
            );
        }
        r.on_hover_text("Trascina su o giù per cambiare l'altezza della parte sopra\n(doppio clic: altezza iniziale)");
    }
}
