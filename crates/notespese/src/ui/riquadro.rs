//! Titolo delle pagine e riquadro di compilazione (sfondo crema, bordo
//! arancione, caratteri più grandi).

use super::{Icona, Icone, Tema};

/// Titolo della pagina con la sua icona.
pub fn titolo(ui: &mut eframe::egui::Ui, icone: &Icone, icona: Icona, testo: &str) {
    ui.horizontal(|ui| {
        icone.piccola(ui, icona, 30.0);
        ui.heading(eframe::egui::RichText::new(testo).color(Tema::BLU).strong());
    });
    ui.add_space(4.0);
}

/// Riquadro di compilazione (nuova spesa, nuovo giorno, trasferta…): sfondo
/// crema, bordo arancione, caratteri più grandi, titolo in blu. Si stacca dal
/// resto della pagina.
pub fn riquadro<R>(
    ui: &mut eframe::egui::Ui,
    titolo: &str,
    contenuto: impl FnOnce(&mut eframe::egui::Ui) -> R,
) -> R {
    use eframe::egui;
    ui.add_space(6.0);
    let r = egui::Frame::none()
        .fill(Tema::COMPILAZIONE)
        .stroke(egui::Stroke::new(2.0_f32, Tema::BORDO_COMPILAZIONE))
        .rounding(8.0)
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            {
                let st = ui.style_mut();
                st.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(17.0));
                st.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(17.0));
                st.spacing.interact_size.y = 30.0;
                st.spacing.item_spacing = egui::vec2(10.0, 8.0);
                st.visuals.extreme_bg_color = egui::Color32::WHITE;
            }
            ui.label(egui::RichText::new(titolo).size(22.0).strong().color(Tema::BLU));
            ui.separator();
            contenuto(ui)
        })
        .inner;
    ui.add_space(6.0);
    r
}
