//! Foglio ore: blocchi orari, giorni interi, ore calcolate.

use super::*;

impl Archivio {
    // ------------------------------------------------------------------
    // foglio ore
    // ------------------------------------------------------------------

    pub fn blocchi(&self, trasferta: &str) -> Result<Vec<BloccoOrario>, String> {
        Ok(self
            .db
            .query(
                "SELECT uuid,trasferta,giorno,tipo,data_inizio,inizio,scarto_inizio,data_fine,fine,scarto_fine,km,mezzo,note
                 FROM blocchi_orari WHERE trasferta=?1 AND cancellato=0 ORDER BY giorno, data_inizio, inizio",
                params![trasferta],
            )?
            .iter()
            .map(|r| BloccoOrario {
                uuid: s(r, 0),
                trasferta: s(r, 1),
                giorno: data(r, 2),
                tipo: TipoBlocco::da_codice(&s(r, 3)),
                data_inizio: data(r, 4),
                inizio: r[5].as_i64() as u32,
                scarto_inizio: r[6].as_i64() as i32,
                data_fine: data(r, 7),
                fine: r[8].as_i64() as u32,
                scarto_fine: r[9].as_i64() as i32,
                km: r[10].as_i64().max(0) as u32,
                mezzo: s(r, 11),
                note: s(r, 12),
            })
            .collect())
    }

    pub fn salva_blocco(&self, b: &mut BloccoOrario) -> Result<(), String> {
        if b.blocco().durata() <= 0 {
            return Err("la fine è prima dell'inizio".into());
        }
        self.scrivi(
            "blocchi_orari",
            &mut b.uuid,
            &[
                ("trasferta", b.trasferta.as_str().into()),
                ("giorno", b.giorno.to_string().into()),
                ("tipo", b.tipo.codice().into()),
                ("data_inizio", b.data_inizio.to_string().into()),
                ("inizio", b.inizio.into()),
                ("scarto_inizio", (b.scarto_inizio as i64).into()),
                ("data_fine", b.data_fine.to_string().into()),
                ("fine", b.fine.into()),
                ("scarto_fine", (b.scarto_fine as i64).into()),
                ("km", b.km.into()),
                ("mezzo", b.mezzo.as_str().into()),
                ("note", b.note.as_str().into()),
            ],
        )
    }

    /// Salva tutte le righe di un giorno insieme (si compila il giorno intero
    /// e poi si salva). Le righe del giorno che non sono più nell'elenco si
    /// cancellano. Prima controlla che le righe stiano insieme (niente
    /// sovrapposizioni, fine dopo l'inizio): se no non salva niente.
    pub fn salva_giornata(
        &self,
        trasferta: &str,
        giorno: Data,
        righe: &mut [BloccoOrario],
    ) -> Result<(), String> {
        let blocchi: Vec<_> = righe.iter().map(|b| b.blocco()).collect();
        let tipo = self.calendario()?.tipo(giorno);
        crate::ore::calcola_giorno(giorno, tipo, &blocchi, &self.regole(giorno)?)
            .map_err(|e| e.to_string())?;
        self.db.transaction(|_| {
            let tenute: Vec<String> = righe
                .iter()
                .map(|b| b.uuid.clone())
                .filter(|u| !u.is_empty())
                .collect();
            for b in self.blocchi(trasferta)? {
                if b.giorno == giorno && !tenute.contains(&b.uuid) {
                    self.cancella("blocchi_orari", &b.uuid)?;
                }
            }
            for b in righe.iter_mut() {
                b.trasferta = trasferta.to_string();
                b.giorno = giorno;
                self.salva_blocco(b)?;
            }
            Ok(())
        })
    }

    /// Cancella tutte le righe di un giorno (e il lavoro svolto scritto).
    pub fn elimina_giornata(&self, trasferta: &str, giorno: Data) -> Result<(), String> {
        self.db.transaction(|_| {
            for b in self.blocchi(trasferta)? {
                if b.giorno == giorno {
                    self.cancella("blocchi_orari", &b.uuid)?;
                }
            }
            self.salva_lavoro_giorno(trasferta, giorno, "")
        })
    }

    // ------------------------------------------------------------------
    // lavoro svolto, giorno per giorno (va nel daily report per il cliente)
    // ------------------------------------------------------------------

    /// Lavoro svolto scritto per ogni giorno della trasferta.
    pub fn lavori_giorni(&self, trasferta: &str) -> Result<std::collections::BTreeMap<Data, String>, String> {
        Ok(self
            .db
            .query(
                "SELECT giorno, testo FROM lavori_giorno WHERE trasferta=?1 AND cancellato=0 ORDER BY giorno",
                params![trasferta],
            )?
            .iter()
            .filter(|r| !s(r, 1).trim().is_empty())
            .map(|r| (data(r, 0), s(r, 1)))
            .collect())
    }

    /// Lavoro svolto di un giorno (vuoto se non è scritto).
    pub fn lavoro_giorno(&self, trasferta: &str, giorno: Data) -> Result<String, String> {
        Ok(self
            .db
            .query_row(
                "SELECT testo FROM lavori_giorno WHERE trasferta=?1 AND giorno=?2 AND cancellato=0 LIMIT 1",
                params![trasferta, giorno.to_string()],
            )?
            .map(|r| s(&r, 0))
            .unwrap_or_default())
    }

    /// Scrive il lavoro svolto di un giorno; testo vuoto = lo toglie.
    pub fn salva_lavoro_giorno(&self, trasferta: &str, giorno: Data, testo: &str) -> Result<(), String> {
        let testo = testo.trim_end();
        let esiste = self.db.query_row(
            "SELECT uuid, testo FROM lavori_giorno WHERE trasferta=?1 AND giorno=?2 AND cancellato=0 LIMIT 1",
            params![trasferta, giorno.to_string()],
        )?;
        match esiste {
            Some(r) if testo.is_empty() => self.cancella("lavori_giorno", &s(&r, 0)),
            Some(r) if s(&r, 1) == testo => Ok(()),
            None if testo.is_empty() => Ok(()),
            r => {
                let mut uuid = r.map(|r| s(&r, 0)).unwrap_or_default();
                self.scrivi(
                    "lavori_giorno",
                    &mut uuid,
                    &[
                        ("trasferta", trasferta.into()),
                        ("giorno", giorno.to_string().into()),
                        ("testo", testo.into()),
                    ],
                )
            }
        }
    }

    pub fn elimina_blocco(&self, uuid: &str) -> Result<(), String> {
        self.cancella("blocchi_orari", uuid)
    }

    /// Ore calcolate di ogni giornata della trasferta, in ordine di data.
    pub fn ore_trasferta(
        &self,
        trasferta: &str,
    ) -> Result<Vec<(Data, Result<crate::ore::Ore, crate::ore::ErroreOre>)>, String> {
        let cal = self.calendario()?;
        let blocchi = self.blocchi(trasferta)?;
        let mut giorni: Vec<Data> = blocchi.iter().map(|b| b.giorno).collect();
        giorni.dedup();
        let mut out = Vec::new();
        for g in giorni {
            let del_giorno: Vec<_> = blocchi
                .iter()
                .filter(|b| b.giorno == g)
                .map(|b| b.blocco())
                .collect();
            let regole = self.regole(g)?;
            out.push((g, crate::ore::calcola_giorno(g, cal.tipo(g), &del_giorno, &regole)));
        }
        Ok(out)
    }

    /// Le trasferte di questo PC con i loro blocchi orari, per il riepilogo
    /// delle ore (pagina «Ore di trasferta»): la persona è l'utente.
    pub fn trasferte_ore(&self) -> Result<Vec<crate::riepilogo_ore::TrasfertaOre>, String> {
        let persona = self.utente()?.map(|v| v.nome).unwrap_or_default();
        let calendario = self.calendario()?;
        let mut out = Vec::new();
        for (t, numero) in self.tutte_le_trasferte(true)? {
            let luogo = self
                .db
                .query_row("SELECT luogo FROM commesse WHERE uuid=?1", params![&t.commessa])?
                .map(|r| s(&r, 0))
                .filter(|l| !l.is_empty())
                .map(|l| if t.paese.is_empty() { l } else { format!("{l} ({})", t.paese) })
                .unwrap_or_else(|| t.paese.clone());
            out.push(crate::riepilogo_ore::TrasfertaOre {
                blocchi: self.blocchi(&t.uuid)?,
                uuid: t.uuid,
                persona: persona.clone(),
                commessa: numero,
                luogo,
                partenza: t.partenza,
                ritorno: t.ritorno,
                calendario: calendario.clone(),
            });
        }
        Ok(out)
    }

    /// Riepilogo delle proprie ore di trasferta (le stesse del server).
    pub fn riepilogo_ore(&self, periodo: &crate::riepilogo_ore::Periodo) -> Result<(Vec<crate::riepilogo_ore::TrasfertaOre>, Vec<crate::riepilogo_ore::RigaPersona>), String> {
        let trasferte = self.trasferte_ore()?;
        let mut regole = std::collections::BTreeMap::new();
        let oggi = crate::data::oggi();
        if let Some((da, a)) = crate::riepilogo_ore::intervallo(periodo, &trasferte, oggi) {
            // le regole del contratto possono cambiare nel tempo: una per giorno
            let mut d = da;
            while d <= a && regole.len() < 4000 {
                regole.insert(d, self.regole(d)?);
                d = d.piu_giorni(1);
            }
        }
        let righe = crate::riepilogo_ore::calcola(&trasferte, periodo, &|d| regole.get(&d).cloned().unwrap_or_default(), oggi);
        Ok((trasferte, righe))
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    #[test]
    fn ore_di_una_trasferta() {
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa {
            numero: "23018".into(),
            ..Default::default()
        };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", d(2026, 10, 5), "GB");
        a.salva_trasferta(&mut t).unwrap();
        let lun = d(2026, 10, 5);
        for (da, al) in [(420, 750), (780, 1140)] {
            let mut b = BloccoOrario {
                uuid: String::new(),
                trasferta: t.uuid.clone(),
                giorno: lun,
                tipo: TipoBlocco::Lavoro,
                data_inizio: lun,
                inizio: da,
                scarto_inizio: 60,
                data_fine: lun,
                fine: al,
                scarto_fine: 60,
                km: 0,
                mezzo: String::new(),
                note: String::new(),
            };
            a.salva_blocco(&mut b).unwrap();
        }
        let ore = a.ore_trasferta(&t.uuid).unwrap();
        assert_eq!(ore.len(), 1);
        // salvare il giorno intero: una riga tolta, una sovrapposta rifiutata
        let mut righe = a.blocchi(&t.uuid).unwrap();
        righe.pop();
        a.salva_giornata(&t.uuid, lun, &mut righe).unwrap();
        assert_eq!(a.blocchi(&t.uuid).unwrap().len(), 1);
        let mut doppia = righe.clone();
        let mut b2 = doppia[0].clone();
        b2.uuid.clear();
        doppia.push(b2);
        assert!(a.salva_giornata(&t.uuid, lun, &mut doppia).is_err());
        assert_eq!(a.blocchi(&t.uuid).unwrap().len(), 1);
        a.elimina_giornata(&t.uuid, lun).unwrap();
        assert!(a.blocchi(&t.uuid).unwrap().is_empty());
        // riepilogo: la trasferta è ancora in corso, i giorni arrivano a oggi
        t.ritorno = Some(d(2026, 10, 9));
        a.salva_trasferta(&mut t).unwrap();
        let mut b = BloccoOrario { uuid: String::new(), trasferta: t.uuid.clone(), giorno: lun, tipo: TipoBlocco::Lavoro, data_inizio: lun, inizio: 480, scarto_inizio: 60, data_fine: lun, fine: 1020, scarto_fine: 60, km: 0, mezzo: String::new(), note: String::new() };
        a.salva_blocco(&mut b).unwrap();
        let (tr, righe) = a.riepilogo_ore(&crate::riepilogo_ore::Periodo::Mese(2026, 10)).unwrap();
        assert_eq!(tr.len(), 1);
        assert_eq!(tr[0].nome(), "23018 GB");
        assert_eq!((righe[0].giorni, righe[0].lavorati, righe[0].voci.ordinarie), (5, 1, 480));
        let ore = vec![ore[0].clone()];
        let o = ore[0].1.as_ref().unwrap();
        assert_eq!((o.ordinarie_lavoro, o.straordinario_prime, o.straordinario_successive), (480, 120, 90));
    }


    #[test]
    fn lavoro_svolto_del_giorno() {
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa { numero: "1".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", d(2026, 12, 1), "GB");
        a.salva_trasferta(&mut t).unwrap();
        a.salva_lavoro_giorno(&t.uuid, d(2026, 12, 1), "Messa in servizio linea 2").unwrap();
        a.salva_lavoro_giorno(&t.uuid, d(2026, 12, 2), "Prove PLC").unwrap();
        a.salva_lavoro_giorno(&t.uuid, d(2026, 12, 1), "Messa in servizio linea 2\nTaratura").unwrap();
        assert_eq!(a.lavoro_giorno(&t.uuid, d(2026, 12, 1)).unwrap(), "Messa in servizio linea 2\nTaratura");
        assert_eq!(a.lavori_giorni(&t.uuid).unwrap().len(), 2);
        a.elimina_giornata(&t.uuid, d(2026, 12, 2)).unwrap();
        assert_eq!(a.lavori_giorni(&t.uuid).unwrap().len(), 1);
        a.salva_lavoro_giorno(&t.uuid, d(2026, 12, 1), "  ").unwrap();
        assert!(a.lavori_giorni(&t.uuid).unwrap().is_empty());
    }
}
