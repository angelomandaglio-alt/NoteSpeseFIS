//! Valori iniziali delle tabelle di riferimento (elenchi solo se vuoti; valute e
//! paesi: si aggiungono quelli nuovi delle versioni successive).

use super::*;

/// Contratto applicato da FIS Impianti: CCNL Unionmeccanica Confapi per la
/// piccola e media industria metalmeccanica e l'installazione di impianti
/// (rinnovo 4 giugno 2026, in vigore dal 1° gennaio 2025 al 31 dicembre 2028).
pub(crate) const CCNL_NOME: &str = "CCNL Unionmeccanica Confapi – PMI metalmeccaniche e installazione impianti";
pub(crate) const CCNL_DAL: &str = "2025-01-01";

impl Archivio {
    /// Valori iniziali delle tabelle di riferimento (solo se sono vuote).
    /// Non vanno nel registro delle modifiche: ogni dispositivo li crea da
    /// solo, non sono dati da inviare al server.
    pub(crate) fn semina(&self) -> Result<(), String> {
        let prima = self
            .db
            .value("SELECT COALESCE(MAX(seq),0) FROM registro_modifiche", &[])?
            .as_i64();
        self.semina_tabelle()?;
        self.db.exec("DELETE FROM registro_modifiche WHERE seq > ?1", params![prima])?;
        Ok(())
    }

    pub(crate) fn semina_tabelle(&self) -> Result<(), String> {
        self.db.transaction(|_| {
            let elenchi: [(Elenco, &[(&str, &str)]); 4] = [
                (
                    Elenco::Categorie,
                    &[
                        ("Pranzo", "ristorante restaurant pranzo lunch"),
                        ("Cena", "ristorante restaurant cena dinner"),
                        ("Alimentari", "supermercato supermarket market"),
                        ("Trasporto", "taxi treno train bus metro uber"),
                        ("Volo", "easyjet ryanair airline volo flight"),
                        ("Noleggio auto", "rent hertz avis europcar sixt"),
                        ("Carburante", "fuel benzina diesel shell esso bp"),
                        ("Pedaggi e parcheggi", "parking parcheggio toll pedaggio"),
                        ("Alloggio", "hotel hilton marriott b&b"),
                        ("Lavanderia", "laundry lavanderia"),
                        ("Strumenti e attrezzatura", "tools utensili hardware"),
                        ("Farmacia", "pharmacy farmacia chemist"),
                        ("Altro", ""),
                    ],
                ),
                (
                    Elenco::NatureIntervento,
                    &[
                        ("Installazione", ""),
                        ("Collaudo", ""),
                        ("Manutenzione", ""),
                        ("Riparazione", ""),
                        ("Supervisione", ""),
                    ],
                ),
                (
                    Elenco::TipiAssenza,
                    &[("Ferie", ""), ("Permesso", ""), ("PAR", ""), ("Visita medica", "")],
                ),
                (
                    Elenco::Mezzi,
                    &[
                        ("Auto aziendale", ""),
                        ("Auto propria", ""),
                        ("Auto a noleggio", ""),
                        ("Aereo", ""),
                        ("Treno", ""),
                        ("Taxi", ""),
                    ],
                ),
            ];
            for (e, voci) in elenchi {
                if self.conta(e.tabella())? > 0 {
                    continue;
                }
                for (i, (nome, extra)) in voci.iter().enumerate() {
                    let mut v = Voce {
                        uuid: String::new(),
                        nome: nome.to_string(),
                        ordine: i as i64,
                        extra: extra.to_string(),
                    };
                    self.salva_voce(e, &mut v)?;
                }
            }
            // valute e paesi: si aggiungono quelli nuovi delle versioni successive
            // (non quelli che l'utente ha cancellato: la riga c'è ancora)
            let manca = |tabella: &str, codice: &str| -> Result<bool, String> {
                Ok(self
                    .db
                    .query_row(&format!("SELECT 1 FROM {tabella} WHERE codice=?1"), params![codice])?
                    .is_none())
            };
            {
                for &(c, n, d) in VALUTE.iter().filter(|v| manca("valute", v.0).unwrap_or(false)) {
                    self.scrivi_valuta(&Valuta {
                        codice: c.into(),
                        nome: n.into(),
                        decimali: d,
                    })?;
                }
            }
            {
                for &(c, n, v, f, l, a) in PAESI.iter().filter(|p| manca("paesi", p.0).unwrap_or(false)) {
                    self.scrivi_paese(&Paese {
                        codice: c.into(),
                        nome: n.into(),
                        valuta: v.into(),
                        fuso: Fuso {
                            standard: f,
                            legale: OraLegale::da_codice(l),
                        },
                        alfabeto: a.into(),
                    })?;
                }
            }
            if self.conta("regole_contratto")? == 0 {
                let r = Regole::default();
                let u = id::nuovo();
                let (adesso, autore, disp) = self.meta();
                self.db.exec(
                    "INSERT INTO regole_contratto(uuid,nome,valida_dal,ordinarie,prime_straordinario,notte_da,notte_a,creato,modificato,autore,dispositivo)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8,?9,?10)",
                    params![
                        &u,
                        CCNL_NOME,
                        CCNL_DAL,
                        r.ordinarie,
                        r.prime_straordinario,
                        r.notte_da,
                        r.notte_a,
                        &adesso,
                        &autore,
                        &disp
                    ],
                )?;
                self.registra("regole_contratto", &u, "inserito")?;
            }
            // il contratto di FIS è il Confapi (21/12/2026): si corregge il nome
            // messo all'inizio (le soglie in ore sono le stesse)
            for r in self.db.query(
                "SELECT uuid FROM regole_contratto WHERE nome=?1",
                params!["CCNL Metalmeccanici Industria (da confermare)"],
            )? {
                let u = s(&r, 0);
                let (adesso, autore, disp) = self.meta();
                self.db.exec(
                    "UPDATE regole_contratto SET nome=?2,valida_dal=?3,modificato=?4,autore=?5,dispositivo=?6 WHERE uuid=?1",
                    params![&u, CCNL_NOME, CCNL_DAL, &adesso, &autore, &disp],
                )?;
                self.registra("regole_contratto", &u, "modificato")?;
            }
            Ok(())
        })
    }

}


/// Valute iniziali: codice, nome, decimali.
pub(crate) const VALUTE: &[(&str, &str, u32)] = &[
    ("EUR", "Euro", 2),
    ("GBP", "Sterlina britannica", 2),
    ("CHF", "Franco svizzero", 2),
    ("USD", "Dollaro statunitense", 2),
    ("CAD", "Dollaro canadese", 2),
    ("MXN", "Peso messicano", 2),
    ("BRL", "Real brasiliano", 2),
    ("ARS", "Peso argentino", 2),
    ("CLP", "Peso cileno", 0),
    ("COP", "Peso colombiano", 2),
    ("PEN", "Sol peruviano", 2),
    ("PLN", "Złoty polacco", 2),
    ("RON", "Leu rumeno", 2),
    ("CZK", "Corona ceca", 2),
    ("HUF", "Fiorino ungherese", 2),
    ("SEK", "Corona svedese", 2),
    ("NOK", "Corona norvegese", 2),
    ("DKK", "Corona danese", 2),
    ("TRY", "Lira turca", 2),
    ("RUB", "Rublo russo", 2),
    ("BYN", "Rublo bielorusso", 2),
    ("AED", "Dirham degli Emirati", 2),
    ("SAR", "Riyal saudita", 2),
    ("QAR", "Riyal del Qatar", 2),
    ("KWD", "Dinaro kuwaitiano", 3),
    ("BHD", "Dinaro del Bahrein", 3),
    ("OMR", "Rial dell'Oman", 3),
    ("EGP", "Sterlina egiziana", 2),
    ("MAD", "Dirham marocchino", 2),
    ("INR", "Rupia indiana", 2),
    ("JPY", "Yen giapponese", 0),
    ("CNY", "Yuan cinese", 2),
];

/// Paesi iniziali: codice, nome, valuta, scarto standard (minuti), ora legale, alfabeto.
pub(crate) const PAESI: &[(&str, &str, &str, i32, &str, &str)] = &[
    ("IT", "Italia", "EUR", 60, "EU", "latino"),
    ("GB", "Regno Unito", "GBP", 0, "EU", "latino"),
    ("IE", "Irlanda", "EUR", 0, "EU", "latino"),
    ("PT", "Portogallo", "EUR", 0, "EU", "latino"),
    ("FR", "Francia", "EUR", 60, "EU", "latino"),
    ("DE", "Germania", "EUR", 60, "EU", "latino"),
    ("ES", "Spagna", "EUR", 60, "EU", "latino"),
    ("CH", "Svizzera", "CHF", 60, "EU", "latino"),
    ("AT", "Austria", "EUR", 60, "EU", "latino"),
    ("BE", "Belgio", "EUR", 60, "EU", "latino"),
    ("NL", "Paesi Bassi", "EUR", 60, "EU", "latino"),
    ("PL", "Polonia", "PLN", 60, "EU", "latino"),
    ("CZ", "Repubblica Ceca", "CZK", 60, "EU", "latino"),
    ("HU", "Ungheria", "HUF", 60, "EU", "latino"),
    ("SE", "Svezia", "SEK", 60, "EU", "latino"),
    ("NO", "Norvegia", "NOK", 60, "EU", "latino"),
    ("DK", "Danimarca", "DKK", 60, "EU", "latino"),
    ("RO", "Romania", "RON", 120, "EU", "latino"),
    ("GR", "Grecia", "EUR", 120, "EU", "greco"),
    ("FI", "Finlandia", "EUR", 120, "EU", "latino"),
    ("TR", "Turchia", "TRY", 180, "", "latino"),
    ("RU", "Russia (Mosca)", "RUB", 180, "", "cirillico"),
    ("BY", "Bielorussia", "BYN", 180, "", "cirillico"),
    ("AE", "Emirati Arabi Uniti", "AED", 240, "", "arabo"),
    ("SA", "Arabia Saudita", "SAR", 180, "", "arabo"),
    ("QA", "Qatar", "QAR", 180, "", "arabo"),
    ("KW", "Kuwait", "KWD", 180, "", "arabo"),
    ("BH", "Bahrein", "BHD", 180, "", "arabo"),
    ("OM", "Oman", "OMR", 240, "", "arabo"),
    ("EG", "Egitto", "EGP", 120, "", "arabo"),
    ("MA", "Marocco", "MAD", 60, "", "arabo"),
    ("IN", "India", "INR", 330, "", "indiani"),
    ("JP", "Giappone", "JPY", 540, "", "giapponese"),
    ("CN", "Cina", "CNY", 480, "", "cinese"),
    ("US", "Stati Uniti (Est)", "USD", -300, "NA", "latino"),
    ("CA", "Canada (Est)", "CAD", -300, "NA", "latino"),
    ("MX", "Messico", "MXN", -360, "", "latino"),
    ("BR", "Brasile (San Paolo)", "BRL", -180, "", "latino"),
    ("AR", "Argentina", "ARS", -180, "", "latino"),
    ("CL", "Cile", "CLP", -240, "", "latino"),
    ("CO", "Colombia", "COP", -300, "", "latino"),
    ("PE", "Perù", "PEN", -300, "", "latino"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    #[test]
    fn schema_e_semi() {
        let a = Archivio::memoria().unwrap();
        assert!(id::valido(&a.dispositivo));
        assert!(a.voci(Elenco::Categorie).unwrap().len() >= 10);
        assert_eq!(a.fuso("in").unwrap().standard, 330);
        assert_eq!(a.valute().unwrap().iter().find(|v| v.codice == "JPY").unwrap().decimali, 0);
        assert_eq!(a.regole(d(2026, 10, 5)).unwrap(), Regole::default());
        assert_eq!(a.modifiche_da_inviare().unwrap(), 0);
    }

    #[test]
    fn contratto_confapi() {
        let a = Archivio::memoria().unwrap();
        let nome = |a: &Archivio| a.db.query("SELECT nome FROM regole_contratto", &[]).unwrap().iter().map(|r| s(r, 0)).collect::<Vec<_>>();
        assert_eq!(nome(&a), vec![CCNL_NOME.to_string()]);
        // archivi già esistenti: il nome provvisorio si corregge all'avvio
        a.db.exec("UPDATE regole_contratto SET nome='CCNL Metalmeccanici Industria (da confermare)'", &[]).unwrap();
        a.semina_tabelle().unwrap();
        assert_eq!(nome(&a), vec![CCNL_NOME.to_string()]);
        assert_eq!(a.regole(d(2026, 10, 5)).unwrap(), Regole::default());
    }

}
