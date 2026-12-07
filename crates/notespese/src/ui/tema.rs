//! Classe [`Tema`]: colori e stile dell'interfaccia (blu FIS).

use eframe::egui::{self, Color32, FontId, TextStyle};

/// Colori dell'interfaccia.
pub struct Tema;

impl Tema {
    /// Blu del logo FIS.
    pub const BLU: Color32 = Color32::from_rgb(0, 90, 160);

    pub const OK: Color32 = Color32::from_rgb(46, 125, 50);
    pub const ERRORE: Color32 = Color32::from_rgb(198, 40, 40);
    pub const AVVISO: Color32 = Color32::from_rgb(230, 126, 0);
    pub const INFO: Color32 = Color32::from_rgb(110, 110, 110);

    /// Sfondo chiaro nelle tendine: valore già scelto una volta…
    pub const USATO_UNA: Color32 = Color32::from_rgb(214, 238, 214);
    /// …o due o più volte.
    pub const USATO_PIU: Color32 = Color32::from_rgb(204, 224, 252);

    /// Sfondo delle righe infrazona (sicurezze di zona).
    pub const INFRAZONA: Color32 = Color32::from_rgb(255, 244, 214);
    /// Sfondo del materiale da non acquistare (lilla chiaro, come nel PDF).
    /// Riga che viene da un'altra pagina (sola lettura).
    pub const DA_MACCHINE: Color32 = Color32::from_rgb(214, 232, 250);
    /// Dispositivo di una macchina che è anche infrazona (come nel PDF).
    pub const MISTO: Color32 = Color32::from_rgb(220, 242, 214);
    /// Tolto (confronto tra versioni).
    pub const TOLTO: Color32 = Color32::from_rgb(252, 222, 222);
    pub const NON_ACQUISTARE: Color32 = Color32::from_rgb(236, 230, 250);
    /// Riga da verificare o a metà (arancio chiaro).
    pub const DA_VERIFICARE: Color32 = Color32::from_rgb(255, 240, 220);
    /// Righe alterne delle tabelle.
    pub const RIGA_ALTERNA: Color32 = Color32::from_rgb(212, 228, 248);
    /// Riga selezionata.
    /// Righe alterne a due colori chiari (righe pari / dispari), per gli elenchi lunghi.
    pub const RIGA_CHIARA_1: Color32 = Color32::from_rgb(255, 255, 255);
    pub const RIGA_CHIARA_2: Color32 = Color32::from_rgb(212, 228, 248);
    pub const RIGA_SCELTA: Color32 = Color32::from_rgb(222, 234, 248);
    /// Sfondo del riquadro di compilazione (giorno del foglio ore…).
    pub const COMPILAZIONE: Color32 = Color32::from_rgb(255, 248, 225);
    /// Bordo del riquadro di compilazione.
    pub const BORDO_COMPILAZIONE: Color32 = Color32::from_rgb(230, 150, 30);
    /// Sfondo della barra laterale.
    pub const BARRA: Color32 = Color32::from_rgb(236, 241, 247);
    /// Intestazioni delle tabelle.
    pub const INTESTAZIONE: Color32 = Color32::from_rgb(0, 90, 160);

    /// Applica lo stile chiaro. `zoom` ingrandisce i caratteri.
    pub fn applica(ctx: &egui::Context, zoom: f32) {
        installa_caratteri(ctx);
        ctx.set_visuals(egui::Visuals::light());
        let mut style = (*ctx.style()).clone();
        let k = zoom.clamp(0.7, 1.6);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.0 * k));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(15.0 * k));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(22.0 * k));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(14.0 * k));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(12.5 * k));
        style.spacing.button_padding = egui::vec2(10.0 * k, 4.0 * k);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0 * k);
        style.spacing.interact_size.y = 26.0 * k;
        style.spacing.combo_height = 420.0;
        style.visuals.selection.bg_fill = Color32::from_rgb(190, 214, 240);
        style.visuals.selection.stroke = egui::Stroke::new(1.0_f32, Self::BLU);
        style.visuals.hyperlink_color = Self::BLU;
        ctx.set_style(style);
    }
}

/// Caratteri di riserva: il carattere di egui non ha frecce, simboli e molti
/// caratteri; su Windows si aggiungono Segoe UI Symbol, Segoe UI e Segoe UI
/// Emoji, usati solo per i caratteri che mancano (come in Tekel e Mene).
/// Famiglia del carattere grassetto (Segoe UI Bold, se c'è).
pub const GRASSETTO: &str = "grassetto";

/// Carattere grassetto della dimensione data (vedi [`GRASSETTO`]).
pub fn grassetto(dimensione: f32) -> egui::FontId {
    egui::FontId::new(dimensione, egui::FontFamily::Name(GRASSETTO.into()))
}

fn installa_caratteri(ctx: &egui::Context) {
    use std::sync::OnceLock;
    static EXTRA: OnceLock<Vec<(String, Vec<u8>)>> = OnceLock::new();
    let extra = EXTRA.get_or_init(|| {
        let dir = std::env::var("WINDIR")
            .map(|w| std::path::PathBuf::from(w).join("Fonts"))
            .unwrap_or_else(|_| std::path::PathBuf::from("C:\\Windows\\Fonts"));
        ["seguisym.ttf", "segoeui.ttf", "seguiemj.ttf", "segoeuib.ttf"]
            .iter()
            .filter_map(|f| std::fs::read(dir.join(f)).ok().map(|b| (f.to_string(), b)))
            .collect()
    });
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in extra {
        fonts
            .font_data
            .insert(name.clone(), egui::FontData::from_owned(bytes.clone()));
        if name == "segoeuib.ttf" {
            continue; // solo nella famiglia del grassetto
        }
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push(name.clone());
        }
    }
    // grassetto: Segoe UI Bold, poi i caratteri normali per i simboli che mancano
    // (la famiglia c'è sempre, anche senza Segoe UI Bold)
    let mut g: Vec<String> = extra
        .iter()
        .filter(|(n, _)| n == "segoeuib.ttf")
        .map(|(n, _)| n.clone())
        .collect();
    g.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(egui::FontFamily::Name(GRASSETTO.into()), g);
    ctx.set_fonts(fonts);
}
