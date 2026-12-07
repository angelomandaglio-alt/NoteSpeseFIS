//! Classe [`CambiaMaiuscole`]: **MAIUSC+F3** come in Word, in tutte le
//! caselle di testo del programma.
//!
//! Sul testo selezionato (o, senza selezione, sulla parola dove sta il
//! cursore) cambia a giro: `minuscole` → `Iniziali Maiuscole` → `MAIUSCOLE`
//! → `minuscole`. Il testo resta selezionato, così si può premere ancora.
//!
//! Funziona per tutte le caselle senza toccarle una per una: l'app chiama
//! [`CambiaMaiuscole::prima`] dal suo `raw_input_hook` (prima che le caselle
//! leggano i tasti) e [`CambiaMaiuscole::dopo`] alla fine di `update`.
//! Il testo selezionato si legge con un «copia» interno (gli appunti non si
//! toccano) e si rimette scritto al fotogramma dopo.

use eframe::egui;

/// A che punto è il cambio.
#[derive(Debug, Default, Clone, PartialEq)]
enum Passo {
    #[default]
    Fermo,
    /// Chiesto il testo selezionato (copia interna).
    Copia,
    /// Da scrivere al posto della selezione.
    Scrivi(String),
}

/// MAIUSC+F3 in tutte le caselle di testo (vedi il modulo).
#[derive(Debug, Default)]
pub struct CambiaMaiuscole {
    passo: Passo,
}

fn tasto(key: egui::Key, shift: bool, ctrl: bool) -> egui::Event {
    let modifiers = egui::Modifiers {
        shift,
        ctrl,
        command: ctrl,
        ..Default::default()
    };
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

impl CambiaMaiuscole {
    /// Da `eframe::App::raw_input_hook`: toglie MAIUSC+F3 e mette al suo
    /// posto i tasti che servono alla casella che ha il fuoco.
    pub fn prima(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        match std::mem::take(&mut self.passo) {
            Passo::Scrivi(t) => {
                // scrive al posto della selezione e la riseleziona
                let n = t.chars().count();
                raw.events.push(egui::Event::Text(t));
                for _ in 0..n {
                    raw.events.push(tasto(egui::Key::ArrowLeft, true, false));
                }
            }
            p => self.passo = p,
        }
        let prima = raw.events.len();
        raw.events.retain(|e| {
            !matches!(
                e,
                egui::Event::Key {
                    key: egui::Key::F3,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.shift
            )
        });
        if raw.events.len() == prima || self.passo != Passo::Fermo {
            return;
        }
        // solo se il fuoco è in una casella di testo
        let Some(id) = ctx.memory(|m| m.focused()) else {
            return;
        };
        let Some(stato) = egui::text_edit::TextEditState::load(ctx, id) else {
            return;
        };
        let vuota = stato
            .cursor
            .char_range()
            .map_or(true, |r| r.primary.index == r.secondary.index);
        if vuota {
            // niente selezionato: si prende la parola dove sta il cursore
            raw.events.push(tasto(egui::Key::ArrowRight, false, true));
            raw.events.push(tasto(egui::Key::ArrowLeft, false, true));
            raw.events.push(tasto(egui::Key::ArrowRight, true, true));
        }
        raw.events.push(egui::Event::Copy);
        self.passo = Passo::Copia;
    }

    /// Alla fine di `update`: prende il testo copiato (e lo toglie dagli
    /// appunti) e prepara quello da scrivere.
    pub fn dopo(&mut self, ctx: &egui::Context) {
        if self.passo != Passo::Copia {
            return;
        }
        let copiato = ctx.output_mut(|o| std::mem::take(&mut o.copied_text));
        if !copiato.is_empty() {
            self.passo = Passo::Scrivi(cambia_maiuscole(&copiato));
            ctx.request_repaint();
        } else {
            self.passo = Passo::Fermo;
        }
    }
}

/// Il giro di Word: tutto maiuscolo → minuscolo; iniziali maiuscole →
/// tutto maiuscolo; altrimenti (minuscolo o misto) → iniziali maiuscole.
pub fn cambia_maiuscole(s: &str) -> String {
    let lettere = || s.chars().filter(|c| c.is_alphabetic());
    if lettere().next().is_none() {
        return s.to_string();
    }
    let tutto_maiuscolo = lettere().all(|c| !c.is_lowercase());
    if tutto_maiuscolo {
        return s.to_lowercase();
    }
    let iniziali = iniziali_maiuscole(s);
    if s == iniziali {
        s.to_uppercase()
    } else {
        iniziali
    }
}

/// Ogni parola con la prima lettera maiuscola e le altre minuscole.
fn iniziali_maiuscole(s: &str) -> String {
    let mut r = String::with_capacity(s.len());
    let mut inizio = true;
    for c in s.chars() {
        if c.is_alphabetic() {
            if inizio {
                r.extend(c.to_uppercase());
            } else {
                r.extend(c.to_lowercase());
            }
            inizio = false;
        } else {
            r.push(c);
            // dopo l'apostrofo la parola continua (l'acqua → L'acqua)
            inizio = c != '\'' && !c.is_alphanumeric();
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn giro_come_word() {
        let a = cambia_maiuscole("proximity, begin");
        assert_eq!(a, "Proximity, Begin");
        let b = cambia_maiuscole(&a);
        assert_eq!(b, "PROXIMITY, BEGIN");
        assert_eq!(cambia_maiuscole(&b), "proximity, begin");
        assert_eq!(cambia_maiuscole("fOTOCELLULA inizio"), "Fotocellula Inizio");
        assert_eq!(cambia_maiuscole("123 - 4"), "123 - 4");
        assert_eq!(cambia_maiuscole("motore ZONA 3"), "Motore Zona 3");
    }
}
