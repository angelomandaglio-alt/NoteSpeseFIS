//! Classe [`Icone`]: le icone dei pulsanti (le stesse di PERES, Tekel e Mene)
//! e il logo FIS, caricati come texture.

use std::collections::HashMap;

use eframe::egui::{self, Align2, Color32, FontId, Rect, Response, Sense, TextureHandle};

/// Icona (le stesse immagini di PERES, cartella `assets/icons`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icona {
    Aggiungi,
    Chiudi,
    Costruzione,
    Database,
    Documento,
    Cartella,
    Info,
    Chiave,
    Lucchetto,
    Matita,
    Stampante,
    Foglio,
    Attrezzi,
    Lingua,
    Utente,
    Utenti,
    Ingranaggi,
    Copia,
    Calcolatrice,
    Orologio,
    /// Calendario con la spunta verde: ferie e permessi.
    Ferie,
    /// Auto di lato (disegnata dal programma, `disegni.rs`): rimborsi chilometrici.
    Auto,
}

macro_rules! png {
    ($n:literal) => {
        include_bytes!(concat!("../../../../assets/icons/", $n, ".png")).as_slice()
    };
}

const DATI: [(Icona, &[u8]); 21] = [
    (Icona::Aggiungi, png!("add")),
    (Icona::Chiudi, png!("close")),
    (Icona::Costruzione, png!("construction")),
    (Icona::Database, png!("database")),
    (Icona::Documento, png!("document")),
    (Icona::Cartella, png!("folder")),
    (Icona::Info, png!("info")),
    (Icona::Chiave, png!("key")),
    (Icona::Lucchetto, png!("lock")),
    (Icona::Matita, png!("pencil")),
    (Icona::Stampante, png!("printer")),
    (Icona::Foglio, png!("sheet")),
    (Icona::Attrezzi, png!("tools")),
    (Icona::Lingua, png!("translate")),
    (Icona::Utente, png!("user")),
    (Icona::Utenti, png!("users")),
    (Icona::Ingranaggi, png!("gears")),
    (Icona::Copia, png!("copy")),
    (Icona::Calcolatrice, png!("calc")),
    (Icona::Orologio, png!("clock")),
    (Icona::Ferie, png!("ferie")),
];

/// Logo dell'azienda (lo stesso di PERES).
const LOGO: &[u8] = notespese_core::marchio::LOGO;

/// Texture delle icone e del logo.
pub struct Icone {
    tex: HashMap<Icona, TextureHandle>,
    logo: Option<TextureHandle>,
}

impl Icone {
    /// Carica tutte le icone (una volta, all'avvio).
    pub fn carica(ctx: &egui::Context) -> Self {
        let mut tex = HashMap::new();
        for (icona, bytes) in DATI {
            if let Ok(img) = notespese_core::png::decode(bytes) {
                let ci = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width as usize, img.height as usize],
                    &img.pixels,
                );
                tex.insert(
                    icona,
                    ctx.load_texture(format!("icona_{icona:?}"), ci, egui::TextureOptions::LINEAR),
                );
            }
        }
        // icone disegnate dal programma
        for (icona, pixel) in [(Icona::Auto, super::disegni::auto())] {
            let ci = egui::ColorImage::from_rgba_unmultiplied([super::disegni::LATO, super::disegni::LATO], &pixel);
            tex.insert(icona, ctx.load_texture(format!("icona_{icona:?}"), ci, egui::TextureOptions::LINEAR));
        }
        let logo = notespese_core::jpeg::decode(LOGO).ok().map(|img| {
            let ci = egui::ColorImage::from_rgba_unmultiplied(
                [img.width as usize, img.height as usize],
                &img.pixels,
            );
            ctx.load_texture("logo_fis", ci, egui::TextureOptions::LINEAR)
        });
        Icone { tex, logo }
    }

    /// Disegna l'icona nel rettangolo (grigia se `attiva` è falso).
    pub fn disegna(&self, painter: &egui::Painter, rect: Rect, icona: Icona, attiva: bool) {
        if let Some(h) = self.tex.get(&icona) {
            let tinta = if attiva {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 90)
            };
            painter.image(h.id(), rect, uv(), tinta);
        }
    }

    /// Logo FIS alto `altezza` punti.
    pub fn logo(&self, ui: &mut egui::Ui, altezza: f32) -> Response {
        match &self.logo {
            Some(h) => {
                let [w, hh] = h.size();
                let larg = altezza * w as f32 / hh.max(1) as f32;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(larg, altezza), Sense::hover());
                ui.painter().image(h.id(), rect, uv(), Color32::WHITE);
                resp
            }
            None => ui.label(
                egui::RichText::new(notespese_core::marchio::AZIENDA.to_uppercase())
                    .strong()
                    .color(crate::ui::Tema::BLU),
            ),
        }
    }

    /// Logo che sta in `larghezza` (al massimo alto `altezza`): per la
    /// barra laterale, dove un logo largo non deve allargare la barra.
    pub fn logo_in(&self, ui: &mut egui::Ui, larghezza: f32, altezza: f32) -> Response {
        let alt = match &self.logo {
            Some(h) => {
                let [w, hh] = h.size();
                let rapporto = w as f32 / hh.max(1) as f32;
                altezza.min(larghezza / rapporto.max(0.01))
            }
            None => altezza,
        };
        self.logo(ui, alt)
    }

    /// Piccola icona.
    pub fn piccola(&self, ui: &mut egui::Ui, icona: Icona, lato: f32) -> Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(lato, lato), Sense::hover());
        self.disegna(ui.painter(), rect, icona, true);
        resp
    }

    /// Pulsante piccolo con la sola icona (es. "+" accanto a una tendina).
    pub fn pulsante_icona(&self, ui: &mut egui::Ui, icona: Icona, attivo: bool) -> Response {
        let lato = 26.0;
        let sense = if attivo {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(lato, lato), sense);
        if ui.is_rect_visible(rect) {
            let v = ui.style().interact(&resp);
            let fill = if attivo {
                v.bg_fill
            } else {
                Color32::from_gray(238)
            };
            ui.painter().rect(rect, 4.0, fill, v.bg_stroke);
            self.disegna(ui.painter(), rect.shrink(3.0), icona, attivo);
        }
        resp
    }

    /// Pulsante con icona a sinistra e testo.
    pub fn pulsante(&self, ui: &mut egui::Ui, icona: Icona, testo: &str, attivo: bool) -> Response {
        let font = FontId::proportional(14.5);
        let galley_w = ui.fonts(|f| {
            f.layout_no_wrap(testo.to_string(), font.clone(), Color32::BLACK)
                .size()
                .x
        });
        let h = 32.0;
        let w = h + galley_w + 14.0;
        let sense = if attivo {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), sense);
        if ui.is_rect_visible(rect) {
            let v = ui.style().interact(&resp);
            let p = ui.painter();
            let fill = if attivo {
                v.bg_fill
            } else {
                Color32::from_gray(238)
            };
            p.rect(rect, 5.0, fill, v.bg_stroke);
            let ir = Rect::from_min_size(
                rect.left_top() + egui::vec2(5.0, 4.0),
                egui::vec2(h - 8.0, h - 8.0),
            );
            self.disegna(p, ir, icona, attivo);
            let colore = if attivo {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            p.text(
                egui::pos2(ir.right() + 6.0, rect.center().y),
                Align2::LEFT_CENTER,
                testo,
                font,
                colore,
            );
        }
        resp
    }

    /// Voce della barra di navigazione: icona e testo, evidenziata se scelta.
    pub fn voce_menu(
        &self,
        ui: &mut egui::Ui,
        icona: Icona,
        testo: &str,
        scelta: bool,
        attiva: bool,
    ) -> Response {
        let w = ui.available_width();
        let sense = if attiva {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 40.0), sense);
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            if scelta {
                p.rect_filled(rect.shrink(1.0), 6.0, Color32::from_rgb(208, 224, 244));
                p.rect_filled(
                    Rect::from_min_size(
                        rect.left_top() + egui::vec2(1.0, 6.0),
                        egui::vec2(4.0, rect.height() - 12.0),
                    ),
                    2.0,
                    crate::ui::Tema::BLU,
                );
            } else if resp.hovered() && attiva {
                p.rect_filled(rect.shrink(1.0), 6.0, Color32::from_gray(225));
            }
            let ir = Rect::from_min_size(
                rect.left_top() + egui::vec2(12.0, 6.0),
                egui::vec2(28.0, 28.0),
            );
            self.disegna(p, ir, icona, attiva);
            let colore = if !attiva {
                ui.visuals().weak_text_color()
            } else if scelta {
                crate::ui::Tema::BLU
            } else {
                ui.visuals().text_color()
            };
            p.text(
                egui::pos2(ir.right() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                testo,
                FontId::proportional(15.0),
                colore,
            );
        }
        resp
    }
}

fn uv() -> Rect {
    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
}
