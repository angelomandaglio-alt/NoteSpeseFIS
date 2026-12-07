//! Calcolo del **foglio ore** di trasferta.
//!
//! Si segnano solo gli orari di inizio e fine di viaggi e blocchi di lavoro,
//! in ordine di orario; gli spazi tra un blocco e l'altro sono pause e non
//! si contano. L'app divide le ore di ogni giorno così (regole decise con
//! Angelo il 27/11/2026, vedi le specifiche):
//!
//! **Feriale** – le prime 8 ore del giorno, in ordine di orario, sono
//! ordinarie (lavoro o viaggio: in trasferta l'orario d'inizio è
//! flessibile). Le ore nella fascia notturna (prima delle 06:00 o dalle
//! 22:00) non sono mai ordinarie. Oltre le 8 ore:
//! * viaggio → *viaggio oltre l'orario*;
//! * lavoro → *straordinario feriale*, prime 2 ore e successive; di notte
//!   *straordinario notturno*.
//!
//! **Sabato** – lavoro: prime 2 ore e successive; viaggio: *viaggio sabato*.
//!
//! **Festivo** (domeniche e festività) – *lavoro festivo*, *viaggio festivo*.
//!
//! Le soglie stanno in [`Regole`] (tabella del contratto, modificabile): a
//! ogni rinnovo del CCNL si cambia la tabella, non il codice. Si calcolano
//! le **ore**, non gli importi.
//!
//! Durate e fusi: ogni orario è nell'ora locale del posto con il suo scarto
//! da UTC, quindi un viaggio da Londra (07:00, +1) a Milano (17:30, +2) dura
//! 9,5 h. La posizione nella giornata (per la fascia notturna e l'ordine) è
//! quella dell'ora locale di partenza del blocco.

use crate::calendario::TipoGiorno;
use crate::data::Data;
use crate::fuso::minuti_utc;

/// Viaggio o lavoro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TipoBlocco {
    ViaggioAndata,
    ViaggioRitorno,
    /// Spostamento durante la trasferta (es. tra due clienti).
    Viaggio,
    Lavoro,
}

impl TipoBlocco {
    pub const TUTTI: [TipoBlocco; 4] = [
        TipoBlocco::ViaggioAndata,
        TipoBlocco::Lavoro,
        TipoBlocco::Viaggio,
        TipoBlocco::ViaggioRitorno,
    ];

    pub fn e_viaggio(self) -> bool {
        self != TipoBlocco::Lavoro
    }

    pub fn codice(self) -> &'static str {
        match self {
            TipoBlocco::ViaggioAndata => "andata",
            TipoBlocco::ViaggioRitorno => "ritorno",
            TipoBlocco::Viaggio => "viaggio",
            TipoBlocco::Lavoro => "lavoro",
        }
    }

    pub fn da_codice(s: &str) -> TipoBlocco {
        match s {
            "andata" => TipoBlocco::ViaggioAndata,
            "ritorno" => TipoBlocco::ViaggioRitorno,
            "viaggio" => TipoBlocco::Viaggio,
            _ => TipoBlocco::Lavoro,
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            TipoBlocco::ViaggioAndata => "Viaggio andata",
            TipoBlocco::ViaggioRitorno => "Viaggio ritorno",
            TipoBlocco::Viaggio => "Viaggio",
            TipoBlocco::Lavoro => "Lavoro",
        }
    }
}

/// Un blocco orario: inizio e fine nell'ora locale, con lo scarto da UTC.
#[derive(Debug, Clone, PartialEq)]
pub struct Blocco {
    pub tipo: TipoBlocco,
    pub data_inizio: Data,
    /// Minuti dalla mezzanotte locale.
    pub inizio: u32,
    pub scarto_inizio: i32,
    pub data_fine: Data,
    pub fine: u32,
    pub scarto_fine: i32,
}

impl Blocco {
    /// Blocco nello stesso giorno e nello stesso fuso (il caso normale).
    pub fn semplice(tipo: TipoBlocco, data: Data, inizio: u32, fine: u32, scarto: i32) -> Blocco {
        Blocco {
            tipo,
            data_inizio: data,
            inizio,
            scarto_inizio: scarto,
            data_fine: data,
            fine,
            scarto_fine: scarto,
        }
    }

    pub fn utc_inizio(&self) -> i64 {
        minuti_utc(self.data_inizio, self.inizio, self.scarto_inizio)
    }

    pub fn utc_fine(&self) -> i64 {
        minuti_utc(self.data_fine, self.fine, self.scarto_fine)
    }

    /// Durata reale in minuti (tiene conto dei fusi).
    pub fn durata(&self) -> i64 {
        self.utc_fine() - self.utc_inizio()
    }
}

/// Soglie del contratto (tabella `regole_contratto`).
#[derive(Debug, Clone, PartialEq)]
pub struct Regole {
    /// Ore ordinarie del giorno feriale (minuti): 480.
    pub ordinarie: u32,
    /// Prime ore di straordinario con la loro maggiorazione (minuti): 120.
    pub prime_straordinario: u32,
    /// Inizio della fascia notturna (minuti dalla mezzanotte): 22:00.
    pub notte_da: u32,
    /// Fine della fascia notturna: 06:00. Prima di quest'ora nessuna ora è ordinaria.
    pub notte_a: u32,
}

impl Default for Regole {
    fn default() -> Self {
        Regole {
            ordinarie: 8 * 60,
            prime_straordinario: 2 * 60,
            notte_da: 22 * 60,
            notte_a: 6 * 60,
        }
    }
}

impl Regole {
    fn notte(&self, minuto: i64) -> bool {
        let m = minuto.rem_euclid(1440) as u32;
        m < self.notte_a || m >= self.notte_da
    }
}

/// Le voci del foglio ore di un giorno (o la somma di più giorni), in minuti.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ore {
    /// Lavoro nelle ore ordinarie (feriale).
    pub ordinarie_lavoro: u32,
    /// Viaggio nelle ore ordinarie (feriale).
    pub viaggio_entro: u32,
    /// Viaggio oltre le ore ordinarie o di notte (feriale).
    pub viaggio_oltre: u32,
    pub straordinario_prime: u32,
    pub straordinario_successive: u32,
    pub straordinario_notturno: u32,
    pub sabato_prime: u32,
    pub sabato_successive: u32,
    pub viaggio_sabato: u32,
    pub lavoro_festivo: u32,
    pub viaggio_festivo: u32,
    /// Di cui lavoro nella fascia notturna (qualunque giorno), per informazione.
    pub di_cui_notturno: u32,
}

impl Ore {
    pub fn ordinarie(&self) -> u32 {
        self.ordinarie_lavoro + self.viaggio_entro
    }

    pub fn lavoro(&self) -> u32 {
        self.ordinarie_lavoro
            + self.straordinario_prime
            + self.straordinario_successive
            + self.straordinario_notturno
            + self.sabato_prime
            + self.sabato_successive
            + self.lavoro_festivo
    }

    pub fn viaggio(&self) -> u32 {
        self.viaggio_entro + self.viaggio_oltre + self.viaggio_sabato + self.viaggio_festivo
    }

    pub fn totale(&self) -> u32 {
        self.lavoro() + self.viaggio()
    }

    /// Voci con nome, nell'ordine del foglio (per tabelle e report).
    pub fn voci(&self) -> [(&'static str, u32); 11] {
        [
            ("Ordinarie lavoro", self.ordinarie_lavoro),
            ("Viaggio entro le 8 h", self.viaggio_entro),
            ("Viaggio oltre le 8 h", self.viaggio_oltre),
            ("Straordinario prime 2 h", self.straordinario_prime),
            ("Straordinario ore successive", self.straordinario_successive),
            ("Straordinario notturno", self.straordinario_notturno),
            ("Sabato prime 2 h", self.sabato_prime),
            ("Sabato ore successive", self.sabato_successive),
            ("Viaggio sabato", self.viaggio_sabato),
            ("Lavoro festivo", self.lavoro_festivo),
            ("Viaggio festivo", self.viaggio_festivo),
        ]
    }
}

impl std::ops::AddAssign for Ore {
    fn add_assign(&mut self, o: Ore) {
        self.ordinarie_lavoro += o.ordinarie_lavoro;
        self.viaggio_entro += o.viaggio_entro;
        self.viaggio_oltre += o.viaggio_oltre;
        self.straordinario_prime += o.straordinario_prime;
        self.straordinario_successive += o.straordinario_successive;
        self.straordinario_notturno += o.straordinario_notturno;
        self.sabato_prime += o.sabato_prime;
        self.sabato_successive += o.sabato_successive;
        self.viaggio_sabato += o.viaggio_sabato;
        self.lavoro_festivo += o.lavoro_festivo;
        self.viaggio_festivo += o.viaggio_festivo;
        self.di_cui_notturno += o.di_cui_notturno;
    }
}

impl std::iter::Sum for Ore {
    fn sum<I: Iterator<Item = Ore>>(iter: I) -> Ore {
        let mut t = Ore::default();
        for o in iter {
            t += o;
        }
        t
    }
}

/// Errore nei blocchi di un giorno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroreOre {
    /// Fine prima dell'inizio (o durata nulla): indice del blocco.
    DurataNonValida(usize),
    /// Blocco più lungo di 24 ore.
    TroppoLungo(usize),
    /// Due blocchi sovrapposti.
    Sovrapposti(usize, usize),
}

impl std::fmt::Display for ErroreOre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroreOre::DurataNonValida(i) => {
                write!(f, "riga {}: la fine è prima dell'inizio", i + 1)
            }
            ErroreOre::TroppoLungo(i) => write!(f, "riga {}: blocco più lungo di 24 ore", i + 1),
            ErroreOre::Sovrapposti(a, b) => {
                write!(f, "le righe {} e {} si sovrappongono", a + 1, b + 1)
            }
        }
    }
}

/// Calcola le ore di un giorno. `giorno` è la data della giornata (i blocchi
/// iniziano quel giorno; un viaggio può finire il giorno dopo).
pub fn calcola_giorno(
    giorno: Data,
    tipo: TipoGiorno,
    blocchi: &[Blocco],
    regole: &Regole,
) -> Result<Ore, ErroreOre> {
    // controlli e ordine per istante di inizio
    let mut idx: Vec<usize> = (0..blocchi.len()).collect();
    for (i, b) in blocchi.iter().enumerate() {
        let d = b.durata();
        if d <= 0 {
            return Err(ErroreOre::DurataNonValida(i));
        }
        if d > 24 * 60 {
            return Err(ErroreOre::TroppoLungo(i));
        }
    }
    idx.sort_by_key(|&i| blocchi[i].utc_inizio());
    for w in idx.windows(2) {
        if blocchi[w[1]].utc_inizio() < blocchi[w[0]].utc_fine() {
            let (a, b) = (w[0].min(w[1]), w[0].max(w[1]));
            return Err(ErroreOre::Sovrapposti(a, b));
        }
    }

    let mut o = Ore::default();
    let mut ordinarie = 0u32;
    let mut straordinario = 0u32;
    for &i in &idx {
        let b = &blocchi[i];
        // posizione nella giornata, nell'ora locale di partenza
        let partenza = (b.data_inizio.giorni() - giorno.giorni()) * 1440 + b.inizio as i64;
        for m in partenza..partenza + b.durata() {
            let notte = regole.notte(m);
            if !b.tipo.e_viaggio() && notte {
                o.di_cui_notturno += 1;
            }
            match tipo {
                TipoGiorno::Feriale => {
                    let ordinaria = !notte && ordinarie < regole.ordinarie;
                    if ordinaria {
                        ordinarie += 1;
                        if b.tipo.e_viaggio() {
                            o.viaggio_entro += 1;
                        } else {
                            o.ordinarie_lavoro += 1;
                        }
                    } else if b.tipo.e_viaggio() {
                        o.viaggio_oltre += 1;
                    } else if notte {
                        o.straordinario_notturno += 1;
                    } else {
                        if straordinario < regole.prime_straordinario {
                            o.straordinario_prime += 1;
                        } else {
                            o.straordinario_successive += 1;
                        }
                        straordinario += 1;
                    }
                }
                TipoGiorno::Sabato => {
                    if b.tipo.e_viaggio() {
                        o.viaggio_sabato += 1;
                    } else {
                        if straordinario < regole.prime_straordinario {
                            o.sabato_prime += 1;
                        } else {
                            o.sabato_successive += 1;
                        }
                        straordinario += 1;
                    }
                }
                TipoGiorno::Festivo => {
                    if b.tipo.e_viaggio() {
                        o.viaggio_festivo += 1;
                    } else {
                        o.lavoro_festivo += 1;
                    }
                }
            }
        }
    }
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendario::Calendario;
    use crate::data::parse_ora;
    use crate::fuso::{Fuso, OraLegale};

    fn h(s: &str) -> u32 {
        parse_ora(s).unwrap()
    }

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    fn lavoro(data: Data, da: &str, a: &str) -> Blocco {
        Blocco::semplice(TipoBlocco::Lavoro, data, h(da), h(a), 60)
    }

    fn calcola(data: Data, blocchi: &[Blocco]) -> Ore {
        let tipo = Calendario::default().tipo(data);
        calcola_giorno(data, tipo, blocchi, &Regole::default()).unwrap()
    }

    /// Daily report settimana 41/2026, commessa 23018 (Shottonmill, Regno Unito).
    #[test]
    fn settimana_41_commessa_23018() {
        // lunedì 05/10: 07:00–12:30 e 13:00–19:00 = 11,5 h
        let lun = d(2026, 10, 5);
        let o = calcola(lun, &[lavoro(lun, "07:00", "12:30"), lavoro(lun, "13:00", "19:00")]);
        assert_eq!(o.ordinarie_lavoro, 480);
        assert_eq!(o.straordinario_prime, 120);
        assert_eq!(o.straordinario_successive, 90);
        assert_eq!(o.totale(), 690);

        // da martedì a venerdì: 07:00–12:30 e 13:00–18:00 = 10,5 h
        let mut settimana = o;
        for g in 6..=9 {
            let x = d(2026, 10, g);
            let o = calcola(x, &[lavoro(x, "07:00", "12:30"), lavoro(x, "13:00", "18:00")]);
            assert_eq!(o.ordinarie_lavoro, 480);
            assert_eq!(o.straordinario_prime, 120);
            assert_eq!(o.straordinario_successive, 30);
            settimana += o;
        }

        // sabato 10/10: rientro, partenza 07:00 a Londra (+1), arrivo 17:30 in Italia (+2)
        let sab = d(2026, 10, 10);
        let uk = Fuso {
            standard: 0,
            legale: OraLegale::Europa,
        };
        let rientro = Blocco {
            tipo: TipoBlocco::ViaggioRitorno,
            data_inizio: sab,
            inizio: h("07:00"),
            scarto_inizio: uk.scarto(sab, h("07:00")),
            data_fine: sab,
            fine: h("17:30"),
            scarto_fine: Fuso::ITALIA.scarto(sab, h("17:30")),
        };
        assert_eq!(rientro.durata(), 570); // 9,5 h come nel daily report
        let o = calcola(sab, &[rientro]);
        assert_eq!(o.viaggio_sabato, 570);
        settimana += o;

        // totali della settimana: 52 h di lavoro + 9,5 h di viaggio
        assert_eq!(settimana.lavoro(), 690 + 4 * 630);
        assert_eq!(settimana.viaggio(), 570);
        assert_eq!(settimana.ordinarie_lavoro, 5 * 480);
    }

    /// Esempio delle specifiche: viaggio 06:00–10:00 e lavoro 11:00–18:00.
    #[test]
    fn viaggio_e_lavoro_in_ordine_di_orario() {
        let x = d(2026, 10, 7);
        let o = calcola(
            x,
            &[
                Blocco::semplice(TipoBlocco::ViaggioAndata, x, h("06:00"), h("10:00"), 120),
                lavoro(x, "11:00", "18:00"),
            ],
        );
        assert_eq!(o.viaggio_entro, 240);
        assert_eq!(o.ordinarie_lavoro, 240);
        assert_eq!(o.viaggio_oltre, 0);
        assert_eq!(o.straordinario_prime, 120);
        assert_eq!(o.straordinario_successive, 60);
    }

    /// Prima delle 06:00 nessuna ora è ordinaria.
    #[test]
    fn prima_delle_sei() {
        let x = d(2026, 10, 7);
        let o = calcola(
            x,
            &[
                Blocco::semplice(TipoBlocco::ViaggioAndata, x, h("04:00"), h("10:00"), 120),
                lavoro(x, "11:00", "18:00"),
            ],
        );
        assert_eq!(o.viaggio_oltre, 120); // 04:00–06:00
        assert_eq!(o.viaggio_entro, 240); // 06:00–10:00
        assert_eq!(o.ordinarie_lavoro, 240); // 11:00–15:00
        assert_eq!(o.straordinario_prime, 120);
        assert_eq!(o.straordinario_successive, 60);
    }

    /// Esempio di Angelo: 08:00–12:00, 13:00–17:00, 19:00–22:00 (caso raro).
    #[test]
    fn tre_blocchi_e_sera() {
        let x = d(2026, 10, 7);
        let o = calcola(
            x,
            &[
                lavoro(x, "08:00", "12:00"),
                lavoro(x, "13:00", "17:00"),
                lavoro(x, "19:00", "23:00"),
            ],
        );
        assert_eq!(o.ordinarie_lavoro, 480);
        assert_eq!(o.straordinario_prime, 120); // 19:00–21:00
        assert_eq!(o.straordinario_successive, 60); // 21:00–22:00
        assert_eq!(o.straordinario_notturno, 60); // 22:00–23:00
        assert_eq!(o.di_cui_notturno, 60);
    }

    #[test]
    fn sabato_e_festivo() {
        let sab = d(2026, 10, 10);
        let o = calcola(sab, &[lavoro(sab, "08:00", "13:00")]);
        assert_eq!((o.sabato_prime, o.sabato_successive), (120, 180));
        let natale = d(2026, 12, 25);
        let o = calcola(
            natale,
            &[
                lavoro(natale, "08:00", "12:00"),
                Blocco::semplice(TipoBlocco::ViaggioRitorno, natale, h("14:00"), h("16:00"), 60),
            ],
        );
        assert_eq!((o.lavoro_festivo, o.viaggio_festivo), (240, 120));
    }

    #[test]
    fn viaggio_notturno_oltre_mezzanotte() {
        let x = d(2026, 10, 7);
        let b = Blocco {
            tipo: TipoBlocco::ViaggioRitorno,
            data_inizio: x,
            inizio: h("20:00"),
            scarto_inizio: 120,
            data_fine: x.piu_giorni(1),
            fine: h("02:00"),
            scarto_fine: 120,
        };
        let o = calcola(x, &[lavoro(x, "08:00", "16:00"), b]);
        assert_eq!(o.ordinarie_lavoro, 480);
        assert_eq!(o.viaggio_oltre, 360);
    }

    #[test]
    fn errori() {
        let x = d(2026, 10, 7);
        let r = Regole::default();
        let t = TipoGiorno::Feriale;
        assert_eq!(
            calcola_giorno(x, t, &[lavoro(x, "12:00", "08:00")], &r),
            Err(ErroreOre::DurataNonValida(0))
        );
        assert_eq!(
            calcola_giorno(x, t, &[lavoro(x, "08:00", "12:00"), lavoro(x, "11:00", "13:00")], &r),
            Err(ErroreOre::Sovrapposti(0, 1))
        );
    }
}
