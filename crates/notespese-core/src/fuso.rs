//! **Fusi orari** e ora legale.
//!
//! Gli orari si segnano nell'ora locale del posto (partenza nell'ora del
//! luogo di partenza, arrivo in quella del luogo di arrivo). Ogni blocco
//! orario salva lo scarto da UTC in minuti; l'app lo propone dal paese con
//! [`Fuso::scarto`], che tiene conto dell'ora legale. Niente più correzioni
//! a mano delle ore "in giallo".
//!
//! Le regole coprono Europa e Nord America; i paesi senza ora legale
//! (Giappone, India, paesi arabi, Russia, gran parte del Sud America) hanno
//! scarto fisso. Paesi con più fusi (Russia, Stati Uniti, Brasile…): il
//! fuso del paese è quello più usato, si corregge a mano sul blocco.

use crate::data::{giorni_da_civile, Data, Settimana};

/// Regola dell'ora legale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OraLegale {
    /// Nessuna ora legale.
    Nessuna,
    /// Unione europea e Regno Unito: dall'ultima domenica di marzo
    /// all'ultima domenica di ottobre, alle 01:00 UTC.
    Europa,
    /// Stati Uniti e Canada: dalla seconda domenica di marzo alla prima
    /// domenica di novembre, alle 02:00 locali.
    NordAmerica,
}

impl OraLegale {
    pub fn codice(self) -> &'static str {
        match self {
            OraLegale::Nessuna => "",
            OraLegale::Europa => "EU",
            OraLegale::NordAmerica => "NA",
        }
    }
    pub fn da_codice(s: &str) -> OraLegale {
        match s.trim() {
            "EU" => OraLegale::Europa,
            "NA" => OraLegale::NordAmerica,
            _ => OraLegale::Nessuna,
        }
    }
}

/// Fuso orario di un paese.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fuso {
    /// Scarto da UTC in ora solare, in minuti (Italia +60, India +330).
    pub standard: i32,
    pub legale: OraLegale,
}

/// Ultima domenica del mese.
fn ultima_domenica(anno: i32, mese: u32) -> Data {
    let mut d = Data::new(anno, mese, crate::data::giorni_del_mese(anno, mese)).unwrap();
    while d.settimana() != Settimana::Domenica {
        d = d.piu_giorni(-1);
    }
    d
}

/// `n`-esima domenica del mese (1 = prima).
fn domenica_n(anno: i32, mese: u32, n: i64) -> Data {
    let mut d = Data::new(anno, mese, 1).unwrap();
    while d.settimana() != Settimana::Domenica {
        d = d.piu_giorni(1);
    }
    d.piu_giorni(7 * (n - 1))
}

impl Fuso {
    pub const ITALIA: Fuso = Fuso {
        standard: 60,
        legale: OraLegale::Europa,
    };

    /// Scarto da UTC (minuti) per un orario locale del giorno `d`
    /// (`minuti` dalla mezzanotte locale).
    pub fn scarto(&self, d: Data, minuti: u32) -> i32 {
        let locale = d.giorni() * 1440 + minuti as i64;
        let legale = match self.legale {
            OraLegale::Nessuna => false,
            OraLegale::Europa => {
                // istante UTC, calcolato con l'ora solare
                let utc = locale - self.standard as i64;
                let inizio = ultima_domenica(d.anno, 3).giorni() * 1440 + 60;
                let fine = ultima_domenica(d.anno, 10).giorni() * 1440 + 60;
                utc >= inizio && utc < fine
            }
            OraLegale::NordAmerica => {
                let inizio = domenica_n(d.anno, 3, 2).giorni() * 1440 + 120;
                let fine = domenica_n(d.anno, 11, 1).giorni() * 1440 + 60;
                locale >= inizio && locale < fine
            }
        };
        self.standard + if legale { 60 } else { 0 }
    }
}

/// Istante in minuti UTC dal 1970 per un orario locale con il suo scarto.
pub fn minuti_utc(d: Data, minuti: u32, scarto: i32) -> i64 {
    giorni_da_civile(d.anno, d.mese, d.giorno) * 1440 + minuti as i64 - scarto as i64
}

/// `+01:00`, `+05:30`, `-03:00`.
pub fn formato_scarto(scarto: i32) -> String {
    let s = if scarto < 0 { '-' } else { '+' };
    let a = scarto.unsigned_abs();
    format!("{s}{:02}:{:02}", a / 60, a % 60)
}

/// Scarto da UTC scritto come `+1`, `+05:30`, `-3`, `5.5`, `+0530` → minuti.
pub fn parse_scarto(s: &str) -> Option<i32> {
    let t = s.trim().replace("UTC", "").replace(' ', "");
    if t.is_empty() {
        return None;
    }
    let (segno, resto) = match t.chars().next()? {
        '-' => (-1, &t[1..]),
        '+' => (1, &t[1..]),
        _ => (1, &t[..]),
    };
    let minuti = if let Some((h, m)) = resto.split_once(':') {
        h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?
    } else if resto.len() == 4 && resto.chars().all(|c| c.is_ascii_digit()) {
        resto[..2].parse::<i32>().ok()? * 60 + resto[2..].parse::<i32>().ok()?
    } else {
        (resto.replace(',', ".").parse::<f64>().ok()? * 60.0).round() as i32
    };
    (minuti <= 14 * 60).then_some(segno * minuti)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    #[test]
    fn ora_legale_europa() {
        let it = Fuso::ITALIA;
        assert_eq!(it.scarto(d(2026, 10, 10), 600), 120); // ottobre: ancora legale
        assert_eq!(it.scarto(d(2026, 11, 2), 600), 60);
        assert_eq!(it.scarto(d(2026, 3, 28), 600), 60);
        assert_eq!(it.scarto(d(2026, 3, 29), 600), 120); // ultima domenica di marzo
        let uk = Fuso {
            standard: 0,
            legale: OraLegale::Europa,
        };
        assert_eq!(uk.scarto(d(2026, 10, 10), 420), 60);
    }

    #[test]
    fn nord_america_e_fissi() {
        let ny = Fuso {
            standard: -300,
            legale: OraLegale::NordAmerica,
        };
        assert_eq!(ny.scarto(d(2026, 7, 1), 600), -240);
        assert_eq!(ny.scarto(d(2026, 12, 1), 600), -300);
        let india = Fuso {
            standard: 330,
            legale: OraLegale::Nessuna,
        };
        assert_eq!(india.scarto(d(2026, 7, 1), 600), 330);
        assert_eq!(formato_scarto(330), "+05:30");
        assert_eq!(formato_scarto(-180), "-03:00");
        assert_eq!(parse_scarto("+05:30"), Some(330));
        assert_eq!(parse_scarto("+1"), Some(60));
        assert_eq!(parse_scarto("-3"), Some(-180));
        assert_eq!(parse_scarto("5,5"), Some(330));
        assert_eq!(parse_scarto("+0530"), Some(330));
        assert_eq!(parse_scarto("x"), None);
    }
}

/// Istante UTC del database («2026-12-07T13:05:00Z») in ora italiana:
/// «07/12/2026 14:05». Se non è un istante, lo lascia com'è.
pub fn ora_italiana(utc: &str) -> String {
    let (Some(d), Some(hh), Some(mm)) = (
        Data::parse(utc.get(..10).unwrap_or("")),
        utc.get(11..13).and_then(|x| x.parse::<i64>().ok()),
        utc.get(14..16).and_then(|x| x.parse::<i64>().ok()),
    ) else {
        return utc.to_string();
    };
    let minuti = d.giorni() * 1440 + hh * 60 + mm;
    let scarto = Fuso::ITALIA.scarto(d, (hh * 60 + mm + 60) as u32 % 1440) as i64;
    let locale = minuti + scarto;
    let g = Data::da_giorni(locale.div_euclid(1440));
    let m = locale.rem_euclid(1440);
    format!("{} {:02}:{:02}", g.formato_it(), m / 60, m % 60)
}

#[cfg(test)]
mod prova_ora_italiana {
    #[test]
    fn ora() {
        assert_eq!(super::ora_italiana("2026-12-07T13:05:00Z"), "07/12/2026 14:05");
        assert_eq!(super::ora_italiana("2026-07-01T23:30:00Z"), "02/07/2026 01:30");
        assert_eq!(super::ora_italiana(""), "");
    }
}
