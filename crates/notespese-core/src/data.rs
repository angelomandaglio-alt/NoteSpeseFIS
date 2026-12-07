//! Date e orari senza librerie esterne.
//!
//! * [`Data`]: giorno del calendario (anno, mese, giorno), con giorno della
//!   settimana, Pasqua e conversione da/a testo `aaaa-mm-gg`;
//! * orari come **minuti dalla mezzanotte** (`u32`), testo `hh:mm`;
//! * [`adesso_utc`]: istante attuale per le date di modifica dei record.

use std::fmt;

/// Giorno del calendario gregoriano.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Data {
    pub anno: i32,
    pub mese: u32,
    pub giorno: u32,
}

/// Giorno della settimana (lunedì = primo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settimana {
    Lunedi,
    Martedi,
    Mercoledi,
    Giovedi,
    Venerdi,
    Sabato,
    Domenica,
}

impl Settimana {
    pub fn nome(self) -> &'static str {
        match self {
            Settimana::Lunedi => "lunedì",
            Settimana::Martedi => "martedì",
            Settimana::Mercoledi => "mercoledì",
            Settimana::Giovedi => "giovedì",
            Settimana::Venerdi => "venerdì",
            Settimana::Sabato => "sabato",
            Settimana::Domenica => "domenica",
        }
    }
}

/// Giorni dal 1970-01-01 (algoritmo di H. Hinnant, "days_from_civil").
pub fn giorni_da_civile(anno: i32, mese: u32, giorno: u32) -> i64 {
    let y = if mese <= 2 { anno - 1 } else { anno } as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = mese as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + giorno as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Data dai giorni dal 1970-01-01.
pub fn civile_da_giorni(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

/// Giorni del mese.
pub fn giorni_del_mese(anno: i32, mese: u32) -> u32 {
    match mese {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (anno % 4 == 0 && anno % 100 != 0) || anno % 400 == 0 => 29,
        2 => 28,
        _ => 0,
    }
}

impl Default for Data {
    /// 01/01/1970 (solo per i record ancora da riempire).
    fn default() -> Data {
        Data { anno: 1970, mese: 1, giorno: 1 }
    }
}

impl Data {
    /// Data valida o `None`.
    pub fn new(anno: i32, mese: u32, giorno: u32) -> Option<Data> {
        (giorno >= 1 && giorno <= giorni_del_mese(anno, mese)).then_some(Data {
            anno,
            mese,
            giorno,
        })
    }

    /// Giorni dal 1970-01-01.
    pub fn giorni(self) -> i64 {
        giorni_da_civile(self.anno, self.mese, self.giorno)
    }

    pub fn da_giorni(z: i64) -> Data {
        let (anno, mese, giorno) = civile_da_giorni(z);
        Data {
            anno,
            mese,
            giorno,
        }
    }

    pub fn piu_giorni(self, n: i64) -> Data {
        Data::da_giorni(self.giorni() + n)
    }

    pub fn settimana(self) -> Settimana {
        // il 1970-01-01 era giovedì
        match (self.giorni() + 3).rem_euclid(7) {
            0 => Settimana::Lunedi,
            1 => Settimana::Martedi,
            2 => Settimana::Mercoledi,
            3 => Settimana::Giovedi,
            4 => Settimana::Venerdi,
            5 => Settimana::Sabato,
            _ => Settimana::Domenica,
        }
    }

    /// Domenica di Pasqua (calendario gregoriano, algoritmo di Meeus).
    pub fn pasqua(anno: i32) -> Data {
        let a = anno % 19;
        let b = anno / 100;
        let c = anno % 100;
        let d = b / 4;
        let e = b % 4;
        let f = (b + 8) / 25;
        let g = (b - f + 1) / 3;
        let h = (19 * a + b - d - g + 15) % 30;
        let i = c / 4;
        let k = c % 4;
        let l = (32 + 2 * e + 2 * i - h - k) % 7;
        let m = (a + 11 * h + 22 * l) / 451;
        let mese = (h + l - 7 * m + 114) / 31;
        let giorno = (h + l - 7 * m + 114) % 31 + 1;
        Data {
            anno,
            mese: mese as u32,
            giorno: giorno as u32,
        }
    }

    /// Da `aaaa-mm-gg` (o `gg/mm/aaaa`).
    pub fn parse(s: &str) -> Option<Data> {
        let s = s.trim();
        let (y, m, d) = if s.contains('/') {
            let p: Vec<&str> = s.split('/').collect();
            if p.len() != 3 {
                return None;
            }
            (p[2], p[1], p[0])
        } else {
            let p: Vec<&str> = s.split('-').collect();
            if p.len() != 3 {
                return None;
            }
            (p[0], p[1], p[2])
        };
        Data::new(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
    }

    /// `gg/mm/aaaa`.
    pub fn formato_it(self) -> String {
        format!("{:02}/{:02}/{:04}", self.giorno, self.mese, self.anno)
    }
}

/// `aaaa-mm-gg` (forma salvata nel database).
impl fmt::Display for Data {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.anno, self.mese, self.giorno)
    }
}

/// Minuti dalla mezzanotte da `hh:mm` (anche `h.mm` o `hhmm`).
pub fn parse_ora(s: &str) -> Option<u32> {
    let s = s.trim().replace('.', ":");
    let (h, m) = match s.split_once(':') {
        Some((h, m)) => (h.to_string(), m.to_string()),
        None if s.len() == 4 => (s[..2].to_string(), s[2..].to_string()),
        None if !s.is_empty() && s.len() <= 2 => (s.clone(), "0".to_string()),
        None => return None,
    };
    let h: u32 = h.trim().parse().ok()?;
    let m: u32 = m.trim().parse().ok()?;
    (h <= 24 && m < 60 && h * 60 + m <= 24 * 60).then_some(h * 60 + m)
}

/// `hh:mm` dai minuti dalla mezzanotte (oltre le 24 resta `25:30`).
pub fn formato_ora(minuti: u32) -> String {
    format!("{:02}:{:02}", minuti / 60, minuti % 60)
}

/// Durata in ore con due decimali e la virgola, es. `9,50`.
pub fn formato_ore(minuti: i64) -> String {
    let segno = if minuti < 0 { "-" } else { "" };
    let m = minuti.unsigned_abs();
    let centesimi = (m * 100 + 30) / 60;
    format!("{segno}{},{:02}", centesimi / 100, centesimi % 100)
}

/// Durata come la si legge sul foglio: `11 ore 30'`, `8 ore`, `45'`.
pub fn formato_ore_minuti(minuti: i64) -> String {
    let segno = if minuti < 0 { "-" } else { "" };
    let m = minuti.unsigned_abs();
    let (h, r) = (m / 60, m % 60);
    match (h, r) {
        (0, 0) => "0 ore".to_string(),
        (0, r) => format!("{segno}{r}'"),
        (1, 0) => format!("{segno}1 ora"),
        (h, 0) => format!("{segno}{h} ore"),
        (1, r) => format!("{segno}1 ora {r:02}'"),
        (h, r) => format!("{segno}{h} ore {r:02}'"),
    }
}

/// Istante attuale in UTC, `aaaa-mm-ggThh:mm:ssZ` (date di modifica dei record).
pub fn adesso_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let d = Data::da_giorni(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    format!(
        "{d}T{:02}:{:02}:{:02}Z",
        s / 3600,
        (s % 3600) / 60,
        s % 60
    )
}

/// Oggi in UTC (per i valori iniziali; la data esatta la sceglie l'utente).
pub fn oggi() -> Data {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Data::da_giorni(secs.div_euclid(86_400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversioni() {
        for z in [-800_000i64, -1, 0, 1, 20_000, 20_731, 2_000_000] {
            let (y, m, d) = civile_da_giorni(z);
            assert_eq!(giorni_da_civile(y, m, d), z);
        }
        let d = Data::new(2026, 10, 5).unwrap();
        assert_eq!(d.settimana(), Settimana::Lunedi);
        assert_eq!(d.piu_giorni(5).settimana(), Settimana::Sabato);
        assert_eq!(d.to_string(), "2026-10-05");
        assert_eq!(Data::parse("05/10/2026"), Some(d));
        assert_eq!(Data::parse("2026-10-05"), Some(d));
        assert_eq!(Data::parse("2026-02-30"), None);
        // numero di serie di Excel 46300 = 05/10/2026 (dal daily report)
        assert_eq!(Data::da_giorni(46300 - 25569), d);
    }

    #[test]
    fn pasqua() {
        assert_eq!(Data::pasqua(2026), Data::new(2026, 4, 5).unwrap());
        assert_eq!(Data::pasqua(2027), Data::new(2027, 3, 28).unwrap());
        assert_eq!(Data::pasqua(2025), Data::new(2025, 4, 20).unwrap());
    }

    #[test]
    fn ore() {
        assert_eq!(parse_ora("08:30"), Some(510));
        assert_eq!(parse_ora("8.30"), Some(510));
        assert_eq!(parse_ora("0830"), Some(510));
        assert_eq!(parse_ora("7"), Some(420));
        assert_eq!(parse_ora("24:00"), Some(1440));
        assert_eq!(parse_ora("25:00"), None);
        assert_eq!(formato_ora(1050), "17:30");
        assert_eq!(formato_ore(570), "9,50");
        assert_eq!(formato_ore(20), "0,33");
        assert_eq!(formato_ore_minuti(690), "11 ore 30'");
        assert_eq!(formato_ore_minuti(480), "8 ore");
        assert_eq!(formato_ore_minuti(45), "45'");
        assert_eq!(formato_ore_minuti(65), "1 ora 05'");
    }
}
