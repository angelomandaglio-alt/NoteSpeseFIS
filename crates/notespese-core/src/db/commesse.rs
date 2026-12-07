//! Commesse e trasferte.

use super::*;

impl Archivio {
    // ------------------------------------------------------------------
    // commesse
    // ------------------------------------------------------------------

    pub fn commesse(&self, anche_chiuse: bool) -> Result<Vec<Commessa>, String> {
        let filtro = if anche_chiuse { "" } else { "AND stato='aperta'" };
        Ok(self
            .db
            .query(
                &format!(
                    "SELECT uuid,numero,cliente,luogo,paese,stato,note FROM commesse
                     WHERE cancellato=0 {filtro} ORDER BY numero DESC"
                ),
                &[],
            )?
            .iter()
            .map(|r| Commessa {
                uuid: s(r, 0),
                numero: s(r, 1),
                cliente: s(r, 2),
                luogo: s(r, 3),
                paese: s(r, 4),
                stato: StatoCommessa::da_codice(&s(r, 5)),
                note: s(r, 6),
            })
            .collect())
    }

    pub fn salva_commessa(&self, c: &mut Commessa) -> Result<(), String> {
        let numero = c.numero.trim().to_string();
        if numero.is_empty() {
            return Err("manca il numero della commessa".into());
        }
        let doppia = self.db.value(
            "SELECT COUNT(*) FROM commesse WHERE numero=?1 AND uuid<>?2 AND cancellato=0",
            params![&numero, &c.uuid],
        )?;
        if doppia.as_i64() > 0 {
            return Err(format!("la commessa {numero} c'è già"));
        }
        self.scrivi(
            "commesse",
            &mut c.uuid,
            &[
                ("numero", numero.into()),
                ("cliente", c.cliente.as_str().into()),
                ("luogo", c.luogo.trim().into()),
                ("paese", c.paese.trim().to_uppercase().into()),
                ("stato", c.stato.codice().into()),
                ("note", c.note.as_str().into()),
            ],
        )
    }

    /// Cancella la commessa con tutte le sue trasferte (e le loro spese e ore).
    pub fn elimina_commessa(&self, uuid: &str) -> Result<(), String> {
        self.db.transaction(|_| {
            for t in self.trasferte(uuid)? {
                self.elimina_trasferta(&t.uuid)?;
            }
            self.cancella("commesse", uuid)
        })
    }

    // ------------------------------------------------------------------
    // trasferte
    // ------------------------------------------------------------------

    pub(crate) fn trasferta_da_riga(r: &Row) -> Trasferta {
        Trasferta {
            uuid: s(r, 0),
            commessa: s(r, 1),
            persona: s(r, 2),
            partenza: data(r, 3),
            ritorno: Data::parse(&s(r, 4)),
            paese: s(r, 5),
            stato: StatoTrasferta::da_codice(&s(r, 6)),
            richiesta_intervento: s(r, 7),
            your_ref: s(r, 8),
            our_ref: s(r, 9),
            garanzia: r[10].as_bool(),
            natura: s(r, 11),
            lavori_svolti: s(r, 12),
        }
    }

    pub(crate) const COLONNE_TRASFERTE: &'static str = "uuid,commessa,persona,partenza,ritorno,paese,stato,
        richiesta_intervento,your_ref,our_ref,garanzia,natura,lavori_svolti";

    /// Trasferte di una commessa (le più recenti prima).
    pub fn trasferte(&self, commessa: &str) -> Result<Vec<Trasferta>, String> {
        Ok(self
            .db
            .query(
                &format!(
                    "SELECT {} FROM trasferte WHERE commessa=?1 AND cancellato=0 ORDER BY partenza DESC",
                    Self::COLONNE_TRASFERTE
                ),
                params![commessa],
            )?
            .iter()
            .map(Self::trasferta_da_riga)
            .collect())
    }

    /// Tutte le trasferte con il numero della loro commessa (le più recenti
    /// prima): per scegliere la trasferta nelle pagine Spese e Foglio ore.
    pub fn tutte_le_trasferte(&self, anche_chiuse: bool) -> Result<Vec<(Trasferta, String)>, String> {
        let filtro = if anche_chiuse { "" } else { "AND t.stato='aperta'" };
        let colonne: Vec<String> = Self::COLONNE_TRASFERTE
            .split(',')
            .map(|c| format!("t.{}", c.trim()))
            .collect();
        Ok(self
            .db
            .query(
                &format!(
                    "SELECT {}, c.numero FROM trasferte t JOIN commesse c ON c.uuid = t.commessa
                     WHERE t.cancellato=0 AND c.cancellato=0 {filtro} ORDER BY t.partenza DESC",
                    colonne.join(",")
                ),
                &[],
            )?
            .iter()
            .map(|r| (Self::trasferta_da_riga(r), s(r, 13)))
            .collect())
    }

    pub fn trasferta(&self, uuid: &str) -> Result<Option<Trasferta>, String> {
        Ok(self
            .db
            .query_row(
                &format!("SELECT {} FROM trasferte WHERE uuid=?1", Self::COLONNE_TRASFERTE),
                params![uuid],
            )?
            .map(|r| Self::trasferta_da_riga(&r)))
    }

    pub fn salva_trasferta(&self, t: &mut Trasferta) -> Result<(), String> {
        // la trasferta è dell'utente di questo dispositivo
        if t.persona.is_empty() {
            if let Some(u) = self.utente()? {
                t.persona = u.uuid;
            }
        }
        if let Some(r) = t.ritorno {
            if r < t.partenza {
                return Err("il ritorno è prima della partenza".into());
            }
        }
        self.scrivi(
            "trasferte",
            &mut t.uuid,
            &[
                ("commessa", t.commessa.as_str().into()),
                ("persona", t.persona.as_str().into()),
                ("partenza", t.partenza.to_string().into()),
                ("ritorno", t.ritorno.map(|d| d.to_string()).unwrap_or_default().into()),
                ("paese", t.paese.trim().to_uppercase().into()),
                ("stato", t.stato.codice().into()),
                ("richiesta_intervento", t.richiesta_intervento.as_str().into()),
                ("your_ref", t.your_ref.as_str().into()),
                ("our_ref", t.our_ref.as_str().into()),
                ("garanzia", t.garanzia.into()),
                ("natura", t.natura.as_str().into()),
                ("lavori_svolti", t.lavori_svolti.as_str().into()),
            ],
        )
    }

    /// Cancella la trasferta con le sue spese, i giustificativi e le ore.
    pub fn elimina_trasferta(&self, uuid: &str) -> Result<(), String> {
        self.db.transaction(|_| {
            for sp in self.cancella_dove("spese", "trasferta", uuid)? {
                self.cancella_dove("giustificativi", "spesa", &sp)?;
            }
            self.cancella_dove("blocchi_orari", "trasferta", uuid)?;
            self.cancella("trasferte", uuid)
        })
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    #[test]
    fn commesse_trasferte_e_cancellazioni() {
        let mut a = Archivio::memoria().unwrap();
        a.autore = "Angelo".into();
        let mut cliente = Voce {
            nome: "Shottonmill".into(),
            ..Default::default()
        };
        a.salva_voce(Elenco::Clienti, &mut cliente).unwrap();
        let mut c = Commessa {
            numero: "23018".into(),
            cliente: cliente.uuid.clone(),
            paese: "gb".into(),
            ..Default::default()
        };
        a.salva_commessa(&mut c).unwrap();
        assert!(id::valido(&c.uuid));
        // numero doppio
        let mut doppia = Commessa {
            numero: "23018".into(),
            ..Default::default()
        };
        assert!(a.salva_commessa(&mut doppia).is_err());

        let mut t = Trasferta::nuova(&c.uuid, "", d(2026, 10, 4), "GB");
        a.salva_trasferta(&mut t).unwrap();
        let mut sp = Spesa::nuova(&t.uuid, d(2026, 10, 6));
        sp.importo = 3_500; // 3,50 GBP
        sp.valuta = "GBP".into();
        sp.cambio = 1.1829;
        sp.pagamento = Pagamento::CartaAziendale;
        a.salva_spesa(&mut sp).unwrap();
        let mut sp2 = Spesa::nuova(&t.uuid, d(2026, 10, 7));
        sp2.importo = 12_000;
        a.salva_spesa(&mut sp2).unwrap();
        assert_eq!(a.totali_spese(&t.uuid).unwrap(), (1200, 414));

        // cancellare il cliente pulisce il riferimento nella commessa
        assert_eq!(a.elimina_voce(Elenco::Clienti, &cliente.uuid).unwrap(), 1);
        assert_eq!(a.commesse(true).unwrap()[0].cliente, "");

        // cancellare la commessa cancella trasferte e spese (logicamente)
        a.elimina_commessa(&c.uuid).unwrap();
        assert!(a.commesse(true).unwrap().is_empty());
        assert!(a.spese(&t.uuid).unwrap().is_empty());
        let righe = a.db.value("SELECT COUNT(*) FROM spese", &[]).unwrap().as_i64();
        assert_eq!(righe, 2); // restano, segnate come cancellate
        assert!(a.modifiche_da_inviare().unwrap() > 0);
        assert!(a.tutte_le_trasferte(true).unwrap().is_empty());
    }

    #[test]
    fn elenco_di_tutte_le_trasferte() {
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa {
            numero: "20041".into(),
            ..Default::default()
        };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", d(2026, 9, 1), "IN");
        a.salva_trasferta(&mut t).unwrap();
        let v = a.tutte_le_trasferte(false).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].1, "20041");
        assert_eq!(v[0].0.paese, "IN");
    }

}
