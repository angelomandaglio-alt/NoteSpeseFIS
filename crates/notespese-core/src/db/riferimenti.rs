//! Paesi, valute, festivi e regole del contratto.

use super::*;

impl Archivio {
    // ------------------------------------------------------------------
    // valute, paesi, festivi, regole del contratto
    // ------------------------------------------------------------------

    pub(crate) fn scrivi_valuta(&self, v: &Valuta) -> Result<(), String> {
        let (adesso, autore, disp) = self.meta();
        self.db.exec(
            "INSERT INTO valute(codice,nome,decimali,creato,modificato,autore,dispositivo) VALUES(?1,?2,?3,?4,?4,?5,?6)
             ON CONFLICT(codice) DO UPDATE SET nome=excluded.nome, decimali=excluded.decimali,
             modificato=excluded.modificato, autore=excluded.autore, dispositivo=excluded.dispositivo, cancellato=0",
            params![&v.codice, &v.nome, v.decimali, adesso, autore, disp],
        )?;
        self.registra("valute", &v.codice, "modificato")
    }

    pub fn valute(&self) -> Result<Vec<Valuta>, String> {
        Ok(self
            .db
            .query("SELECT codice,nome,decimali FROM valute WHERE cancellato=0 ORDER BY codice", &[])?
            .iter()
            .map(|r| Valuta {
                codice: s(r, 0),
                nome: s(r, 1),
                decimali: r[2].as_i64() as u32,
            })
            .collect())
    }

    pub(crate) fn scrivi_paese(&self, p: &Paese) -> Result<(), String> {
        let (adesso, autore, disp) = self.meta();
        self.db.exec(
            "INSERT INTO paesi(codice,nome,valuta,fuso_standard,ora_legale,alfabeto,creato,modificato,autore,dispositivo)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?7,?8,?9)
             ON CONFLICT(codice) DO UPDATE SET nome=excluded.nome, valuta=excluded.valuta,
             fuso_standard=excluded.fuso_standard, ora_legale=excluded.ora_legale, alfabeto=excluded.alfabeto,
             modificato=excluded.modificato, autore=excluded.autore, dispositivo=excluded.dispositivo, cancellato=0",
            params![
                &p.codice,
                &p.nome,
                &p.valuta,
                p.fuso.standard as i64,
                p.fuso.legale.codice(),
                &p.alfabeto,
                adesso,
                autore,
                disp
            ],
        )?;
        self.registra("paesi", &p.codice, "modificato")
    }

    pub fn salva_paese(&self, p: &Paese) -> Result<(), String> {
        self.scrivi_paese(p)
    }

    pub fn paesi(&self) -> Result<Vec<Paese>, String> {
        Ok(self
            .db
            .query(
                "SELECT codice,nome,valuta,fuso_standard,ora_legale,alfabeto FROM paesi WHERE cancellato=0 ORDER BY nome",
                &[],
            )?
            .iter()
            .map(|r| Paese {
                codice: s(r, 0),
                nome: s(r, 1),
                valuta: s(r, 2),
                fuso: Fuso {
                    standard: r[3].as_i64() as i32,
                    legale: OraLegale::da_codice(&s(r, 4)),
                },
                alfabeto: s(r, 5),
            })
            .collect())
    }

    /// Fuso del paese (Italia se il paese non c'è).
    pub fn fuso(&self, paese: &str) -> Result<Fuso, String> {
        Ok(self
            .paesi()?
            .into_iter()
            .find(|p| p.codice.eq_ignore_ascii_case(paese.trim()))
            .map(|p| p.fuso)
            .unwrap_or(Fuso::ITALIA))
    }

    pub fn calendario(&self) -> Result<Calendario, String> {
        Ok(Calendario {
            aggiunti: self
                .db
                .query(
                    "SELECT mese,giorno,anno,descrizione FROM festivi WHERE cancellato=0",
                    &[],
                )?
                .iter()
                .map(|r| FestivoAggiunto {
                    mese: r[0].as_i64() as u32,
                    giorno: r[1].as_i64() as u32,
                    anno: r[2].as_opt_i64().map(|a| a as i32),
                    descrizione: s(r, 3),
                })
                .collect(),
        })
    }

    /// Aggiunge un festivo (patrono, chiusura aziendale…).
    pub fn aggiungi_festivo(&self, f: &FestivoAggiunto) -> Result<String, String> {
        let mut u = String::new();
        self.scrivi(
            "festivi",
            &mut u,
            &[
                ("mese", f.mese.into()),
                ("giorno", f.giorno.into()),
                ("anno", f.anno.map(|a| a as i64).into()),
                ("descrizione", f.descrizione.as_str().into()),
            ],
        )?;
        Ok(u)
    }

    /// Festivi aggiunti (patrono, chiusure), con il loro UUID, in ordine di data.
    pub fn festivi_aggiunti(&self) -> Result<Vec<(String, FestivoAggiunto)>, String> {
        Ok(self
            .db
            .query(
                "SELECT uuid,mese,giorno,anno,descrizione FROM festivi WHERE cancellato=0 ORDER BY mese,giorno,anno",
                &[],
            )?
            .iter()
            .map(|r| {
                (
                    s(r, 0),
                    FestivoAggiunto {
                        mese: r[1].as_i64() as u32,
                        giorno: r[2].as_i64() as u32,
                        anno: r[3].as_opt_i64().map(|a| a as i32),
                        descrizione: s(r, 4),
                    },
                )
            })
            .collect())
    }

    /// Aggiunge un festivo controllando la data (es. il 7 dicembre, Sant'Ambrogio).
    pub fn nuovo_festivo(&self, f: &FestivoAggiunto) -> Result<String, String> {
        if f.descrizione.trim().is_empty() {
            return Err("scrivi il nome della festa (es. Sant'Ambrogio)".into());
        }
        // 29 febbraio ammesso solo se l'anno è indicato (e bisestile)
        if Data::new(f.anno.unwrap_or(2024), f.mese, f.giorno).is_none() {
            return Err("data non valida".into());
        }
        if self.festivi_aggiunti()?.iter().any(|(_, g)| g.mese == f.mese && g.giorno == f.giorno && (g.anno.is_none() || g.anno == f.anno)) {
            return Err("questo giorno è già tra i festivi aggiunti".into());
        }
        self.aggiungi_festivo(&FestivoAggiunto { descrizione: f.descrizione.trim().to_string(), ..f.clone() })
    }

    /// Toglie un festivo aggiunto.
    pub fn elimina_festivo(&self, uuid: &str) -> Result<(), String> {
        self.cancella("festivi", uuid)
    }

    /// Regole del contratto valide in una data (le più recenti non future).
    pub fn regole(&self, il: Data) -> Result<Regole, String> {
        Ok(self
            .db
            .query_row(
                "SELECT ordinarie,prime_straordinario,notte_da,notte_a FROM regole_contratto
                 WHERE cancellato=0 AND valida_dal<=?1 ORDER BY valida_dal DESC LIMIT 1",
                params![il.to_string()],
            )?
            .map(|r| Regole {
                ordinarie: r[0].as_i64() as u32,
                prime_straordinario: r[1].as_i64() as u32,
                notte_da: r[2].as_i64() as u32,
                notte_a: r[3].as_i64() as u32,
            })
            .unwrap_or_default())
    }

    /// Salva una valuta (nuova o modificata). Il codice è la chiave e non
    /// si cambia: per cambiarlo si cancella e si crea di nuovo.
    pub fn salva_valuta(&self, v: &Valuta) -> Result<(), String> {
        let c = v.codice.trim().to_uppercase();
        if c.len() != 3 || !c.chars().all(|x| x.is_ascii_alphabetic()) {
            return Err("il codice della valuta ha 3 lettere (es. EUR, GBP)".into());
        }
        if v.decimali > 3 {
            return Err("al massimo 3 decimali".into());
        }
        self.scrivi_valuta(&Valuta {
            codice: c,
            nome: v.nome.trim().to_string(),
            decimali: v.decimali,
        })
    }

    /// Cancella una valuta: la tolgono anche i paesi che la usano. Non si
    /// cancella se ci sono spese in quella valuta (gli importi non avrebbero
    /// più senso).
    pub fn elimina_valuta(&self, codice: &str) -> Result<usize, String> {
        let usata = self
            .db
            .value("SELECT COUNT(*) FROM spese WHERE valuta=?1 AND cancellato=0", params![codice])?
            .as_i64();
        if usata > 0 {
            return Err(format!("{codice} è usata in {usata} spese: non si può cancellare"));
        }
        self.db.transaction(|d| {
            let paesi: Vec<String> = d
                .query("SELECT codice FROM paesi WHERE valuta=?1 AND cancellato=0", params![codice])?
                .iter()
                .map(|r| s(r, 0))
                .collect();
            for p in &paesi {
                d.exec("UPDATE paesi SET valuta='' WHERE codice=?1", params![p])?;
                self.registra("paesi", p, "modificato")?;
            }
            let (adesso, autore, disp) = self.meta();
            d.exec(
                "UPDATE valute SET cancellato=1, modificato=?2, autore=?3, dispositivo=?4 WHERE codice=?1",
                params![codice, adesso, autore, disp],
            )?;
            self.registra("valute", codice, "cancellato")?;
            Ok(paesi.len())
        })
    }

    /// Cancella un paese e lo toglie da commesse, trasferte e spese.
    pub fn elimina_paese(&self, codice: &str) -> Result<usize, String> {
        self.db.transaction(|d| {
            let mut toccati = 0;
            for t in ["commesse", "trasferte", "spese"] {
                let righe: Vec<String> = d
                    .query(&format!("SELECT uuid FROM {t} WHERE paese=?1"), params![codice])?
                    .iter()
                    .map(|r| s(r, 0))
                    .collect();
                for u in righe {
                    let (adesso, autore, disp) = self.meta();
                    d.exec(
                        &format!("UPDATE {t} SET paese='', modificato=?2, autore=?3, dispositivo=?4 WHERE uuid=?1"),
                        params![&u, adesso, autore, disp],
                    )?;
                    self.registra(t, &u, "modificato")?;
                    toccati += 1;
                }
            }
            let (adesso, autore, disp) = self.meta();
            d.exec(
                "UPDATE paesi SET cancellato=1, modificato=?2, autore=?3, dispositivo=?4 WHERE codice=?1",
                params![codice, adesso, autore, disp],
            )?;
            self.registra("paesi", codice, "cancellato")?;
            Ok(toccati)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paesi_e_valute() {
        let a = Archivio::memoria().unwrap();
        assert!(a.salva_valuta(&Valuta { codice: "eu".into(), nome: "x".into(), decimali: 2 }).is_err());
        a.salva_valuta(&Valuta { codice: "sgd".into(), nome: "Dollaro di Singapore".into(), decimali: 2 }).unwrap();
        a.salva_paese(&Paese {
            codice: "SG".into(),
            nome: "Singapore".into(),
            valuta: "SGD".into(),
            fuso: Fuso { standard: 480, legale: OraLegale::Nessuna },
            alfabeto: "latino".into(),
        })
        .unwrap();
        let mut c = Commessa { numero: "1".into(), paese: "SG".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        // valuta usata da un paese: si cancella e il paese resta senza valuta
        assert_eq!(a.elimina_valuta("SGD").unwrap(), 1);
        assert_eq!(a.paesi().unwrap().iter().find(|p| p.codice == "SG").unwrap().valuta, "");
        // paese usato da una commessa: si cancella e la commessa resta senza paese
        assert_eq!(a.elimina_paese("SG").unwrap(), 1);
        assert_eq!(a.commesse(true).unwrap()[0].paese, "");
        // valuta usata da una spesa: non si cancella
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 1, 5).unwrap(), "");
        a.salva_trasferta(&mut t).unwrap();
        let mut sp = Spesa::nuova(&t.uuid, Data::new(2026, 1, 5).unwrap());
        sp.importo = 1000;
        sp.valuta = "GBP".into();
        sp.cambio = 1.2;
        a.salva_spesa(&mut sp).unwrap();
        assert!(a.elimina_valuta("GBP").is_err());
    }
}

#[cfg(test)]
mod prove_festivi {
    use super::*;
    use crate::calendario::TipoGiorno;

    #[test]
    fn patrono_aggiunto_e_tolto() {
        let a = Archivio::memoria().unwrap();
        let f = FestivoAggiunto { mese: 12, giorno: 7, anno: None, descrizione: "Sant'Ambrogio".into() };
        let u = a.nuovo_festivo(&f).unwrap();
        assert!(a.nuovo_festivo(&f).is_err());
        assert!(a.nuovo_festivo(&FestivoAggiunto { giorno: 31, mese: 11, ..f.clone() }).is_err());
        let lunedi = Data::new(2026, 12, 7).unwrap();
        assert_eq!(a.calendario().unwrap().tipo(lunedi), TipoGiorno::Festivo);
        a.elimina_festivo(&u).unwrap();
        assert!(a.festivi_aggiunti().unwrap().is_empty());
        assert_eq!(a.calendario().unwrap().tipo(lunedi), TipoGiorno::Feriale);
    }
}
