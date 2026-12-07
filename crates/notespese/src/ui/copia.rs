//! **Copia e incolla dei codici**, come in Macchine di PERES: una funzione
//! sola per tutto il programma, chiamata da ogni tendina e codice.
//!
//! * tasto destro sul codice: menu **Copia ‹codice›** / **Incolla ‹codice›**
//!   (Incolla acceso solo se negli appunti c'è un valore ammesso);
//! * **Ctrl+C / Ctrl+V con il mouse sopra**: le stesse azioni senza menu;
//! * si incollano solo valori dell'elenco, anche con minuscole, spazi diversi
//!   o altro testo intorno; se non c'è nell'elenco non cambia niente;
//! * si copia negli appunti di sistema (Excel, mail…) e in quelli interni,
//!   che il menu Incolla legge (quelli di sistema non si leggono bene).

use std::sync::{Mutex, MutexGuard, OnceLock};

use eframe::egui;

/// Suggerimento sui codici copiabili.
pub const AIUTO: &str = "Tasto destro: copia / incolla · Ctrl+C / Ctrl+V con il mouse sopra";

/// Un valore ammesso in un campo: `chiave` è quello che si salva (UUID o
/// codice), `copia` quello che si copia e si mostra, `alias` un altro testo
/// riconosciuto quando si incolla (per esempio il nome del paese).
#[derive(Clone, Debug)]
pub struct Valore {
    pub chiave: String,
    pub copia: String,
    pub alias: String,
}

fn appunti() -> MutexGuard<'static, String> {
    static A: OnceLock<Mutex<String>> = OnceLock::new();
    A.get_or_init(|| Mutex::new(String::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn normalizza(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Il valore dell'elenco che corrisponde al testo incollato: uguale (senza
/// badare a maiuscole e spazi), altrimenti il più lungo contenuto nel testo.
pub fn trova<'a>(testo: &str, valori: &'a [Valore]) -> Option<&'a Valore> {
    let t = normalizza(testo);
    if t.is_empty() {
        return None;
    }
    let uguale = |v: &&Valore| {
        normalizza(&v.copia) == t || (!v.alias.is_empty() && normalizza(&v.alias) == t)
    };
    if let Some(v) = valori.iter().find(uguale) {
        return Some(v);
    }
    valori
        .iter()
        .filter(|v| {
            let c = normalizza(&v.copia);
            c.len() >= 2 && t.contains(&c)
        })
        .max_by_key(|v| v.copia.len())
}

fn copia(ctx: &egui::Context, testo: &str) {
    ctx.copy_text(testo.to_string());
    *appunti() = testo.to_string();
}

/// Copia e incolla su un campo con un elenco di valori ammessi. `scelta` è
/// la chiave salvata. Restituisce `true` se un incolla l'ha cambiata.
pub fn copia_incolla(
    ui: &egui::Ui,
    r: &egui::Response,
    scelta: &mut String,
    valori: &[Valore],
) -> bool {
    let attuale = valori
        .iter()
        .find(|v| &v.chiave == scelta)
        .map(|v| v.copia.clone())
        .unwrap_or_default();
    let mut cambiata = false;
    if r.hovered() {
        for e in ui.input(|i| i.events.clone()) {
            match e {
                egui::Event::Copy if !attuale.is_empty() => copia(ui.ctx(), &attuale),
                egui::Event::Paste(t) => {
                    if let Some(v) = trova(&t, valori) {
                        if &v.chiave != scelta {
                            *scelta = v.chiave.clone();
                            cambiata = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    r.context_menu(|ui| {
        let testo_copia = if attuale.is_empty() { "Copia".to_string() } else { format!("Copia {attuale}") };
        if ui.add_enabled(!attuale.is_empty(), egui::Button::new(testo_copia)).clicked() {
            copia(ui.ctx(), &attuale);
            ui.close_menu();
        }
        let negli_appunti = appunti().clone();
        let trovato = trova(&negli_appunti, valori).cloned();
        let testo_incolla = match &trovato {
            Some(v) => format!("Incolla {}", v.copia),
            None => "Incolla".to_string(),
        };
        let r = ui
            .add_enabled(trovato.is_some(), egui::Button::new(testo_incolla))
            .on_disabled_hover_text(if negli_appunti.trim().is_empty() {
                "Non hai copiato niente".to_string()
            } else {
                format!("«{}» non è nell'elenco", negli_appunti.trim())
            });
        if r.clicked() {
            if let Some(v) = trovato {
                *scelta = v.chiave;
                cambiata = true;
            }
            ui.close_menu();
        }
    });
    cambiata
}

/// Solo copia (codici mostrati ma non modificabili lì, es. il numero di
/// commessa nell'elenco).
pub fn solo_copia(ui: &egui::Ui, r: &egui::Response, testo: &str) {
    if testo.is_empty() {
        return;
    }
    if r.hovered() && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
        copia(ui.ctx(), testo);
    }
    r.context_menu(|ui| {
        if ui.button(format!("Copia {testo}")).clicked() {
            copia(ui.ctx(), testo);
            ui.close_menu();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(c: &str, alias: &str) -> Valore {
        Valore { chiave: c.to_lowercase(), copia: c.into(), alias: alias.into() }
    }

    #[test]
    fn trova_valori() {
        let elenco = [v("GB", "Regno Unito"), v("IT", "Italia"), v("GBP", "Sterlina")];
        assert_eq!(trova(" gb ", &elenco).unwrap().copia, "GB");
        assert_eq!(trova("regno  unito", &elenco).unwrap().copia, "GB");
        assert_eq!(trova("pagato in GBP ieri", &elenco).unwrap().copia, "GBP");
        assert!(trova("XYZ", &elenco).is_none());
        assert!(trova("", &elenco).is_none());
    }
}
