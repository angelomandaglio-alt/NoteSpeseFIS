//! Tipo di giorno: **feriale**, **sabato** o **festivo**.
//!
//! Festivi: le domeniche, le festività nazionali italiane (con Pasquetta
//! calcolata e San Francesco, 4 ottobre, festa nazionale dal 2026) e i giorni
//! aggiunti a mano (santo patrono della sede, chiusure aziendali…), che
//! stanno nella tabella modificabile `festivi`.

use crate::data::{Data, Settimana};

/// Tipo di giorno per il foglio ore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TipoGiorno {
    Feriale,
    Sabato,
    Festivo,
}

impl TipoGiorno {
    pub fn nome(self) -> &'static str {
        match self {
            TipoGiorno::Feriale => "Feriale",
            TipoGiorno::Sabato => "Sabato",
            TipoGiorno::Festivo => "Festivo",
        }
    }
}

/// Un festivo in più (patrono, chiusura…): ogni anno (`anno = None`) o solo
/// in un anno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FestivoAggiunto {
    pub mese: u32,
    pub giorno: u32,
    pub anno: Option<i32>,
    pub descrizione: String,
}

/// Calendario dei festivi.
#[derive(Debug, Clone, Default)]
pub struct Calendario {
    pub aggiunti: Vec<FestivoAggiunto>,
}

/// Festività nazionali fisse (mese, giorno, descrizione, dal anno).
const FISSE: [(u32, u32, &str, i32); 11] = [
    (1, 1, "Capodanno", 0),
    (1, 6, "Epifania", 0),
    (4, 25, "Festa della Liberazione", 0),
    (5, 1, "Festa del Lavoro", 0),
    (6, 2, "Festa della Repubblica", 0),
    (8, 15, "Ferragosto", 0),
    (10, 4, "San Francesco d'Assisi", 2026),
    (11, 1, "Ognissanti", 0),
    (12, 8, "Immacolata Concezione", 0),
    (12, 25, "Natale", 0),
    (12, 26, "Santo Stefano", 0),
];

impl Calendario {
    /// Festività nazionali di un anno (data e nome), senza le domeniche.
    pub fn nazionali(anno: i32) -> Vec<(Data, String)> {
        let vuoto = Calendario::default();
        let inizio = Data::new(anno, 1, 1).expect("1 gennaio");
        (0..366)
            .map(|i| inizio.piu_giorni(i))
            .filter(|d| d.anno == anno)
            .filter_map(|d| vuoto.festivita(d).map(|n| (d, n)))
            .collect()
    }

    /// Nome della festività nazionale o aggiunta, se il giorno lo è.
    pub fn festivita(&self, d: Data) -> Option<String> {
        for (m, g, nome, dal) in FISSE {
            if m == d.mese && g == d.giorno && d.anno >= dal {
                return Some(nome.to_string());
            }
        }
        if d == Data::pasqua(d.anno) {
            return Some("Pasqua".into());
        }
        if d == Data::pasqua(d.anno).piu_giorni(1) {
            return Some("Lunedì dell'Angelo".into());
        }
        self.aggiunti
            .iter()
            .find(|f| f.mese == d.mese && f.giorno == d.giorno && f.anno.map_or(true, |a| a == d.anno))
            .map(|f| f.descrizione.clone())
    }

    /// Tipo di giorno.
    pub fn tipo(&self, d: Data) -> TipoGiorno {
        if d.settimana() == Settimana::Domenica || self.festivita(d).is_some() {
            TipoGiorno::Festivo
        } else if d.settimana() == Settimana::Sabato {
            TipoGiorno::Sabato
        } else {
            TipoGiorno::Feriale
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    #[test]
    fn tipi() {
        let c = Calendario::default();
        assert_eq!(c.tipo(d(2026, 10, 5)), TipoGiorno::Feriale);
        assert_eq!(c.tipo(d(2026, 10, 10)), TipoGiorno::Sabato);
        assert_eq!(c.tipo(d(2026, 10, 11)), TipoGiorno::Festivo);
        assert_eq!(c.tipo(d(2026, 12, 25)), TipoGiorno::Festivo);
        assert_eq!(c.tipo(d(2027, 3, 29)), TipoGiorno::Festivo); // Pasquetta 2027
        assert_eq!(c.tipo(d(2027, 10, 4)), TipoGiorno::Festivo); // San Francesco, lunedì
        assert_eq!(c.tipo(d(2025, 10, 4)), TipoGiorno::Sabato); // prima del 2026 no
    }

    #[test]
    fn patrono() {
        let c = Calendario {
            aggiunti: vec![FestivoAggiunto {
                mese: 12,
                giorno: 7,
                anno: None,
                descrizione: "Sant'Ambrogio".into(),
            }],
        };
        assert_eq!(c.tipo(d(2026, 12, 7)), TipoGiorno::Festivo);
        assert_eq!(c.festivita(d(2026, 12, 7)).as_deref(), Some("Sant'Ambrogio"));
        let n = Calendario::nazionali(2026);
        assert!(n.iter().any(|(g, nome)| *g == d(2026, 4, 6) && nome == "Lunedì dell'Angelo"), "{n:?}");
        assert!(!n.iter().any(|(g, _)| *g == d(2026, 12, 7)));
    }
}
