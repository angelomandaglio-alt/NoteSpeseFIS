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
                    "SELECT uuid,numero,cliente,luogo,paese,stato,note,server FROM commesse
                     WHERE cancellato=0 {filtro} ORDER BY server DESC, numero DESC"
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
                server: r[7].as_i64() != 0,
            })
            .collect())
    }

    /// Nome da mostrare per il cliente della commessa: sul PC è una voce
    /// dell'elenco Clienti, nelle commesse del server è già il nome.
    pub fn nome_cliente(&self, c: &Commessa) -> String {
        self.voci(Elenco::Clienti)
            .ok()
            .and_then(|v| v.into_iter().find(|x| x.uuid == c.cliente).map(|x| x.nome))
            .unwrap_or_else(|| c.cliente.clone())
    }

    /// La commessa che c'è già con lo stesso numero ripulito (quella del
    /// server prima), esclusa `tranne`.
    pub fn commessa_simile(&self, numero: &str, tranne: &str) -> Result<Option<Commessa>, String> {
        let k = chiave_commessa(numero);
        if k.is_empty() {
            return Ok(None);
        }
        Ok(self.commesse(true)?.into_iter().find(|c| c.uuid != tranne && chiave_commessa(&c.numero) == k))
    }

    pub fn salva_commessa(&self, c: &mut Commessa) -> Result<(), String> {
        let numero = c.numero.trim().to_string();
        if numero.is_empty() {
            return Err("manca il numero della commessa".into());
        }
        // le commesse del server si cambiano solo dall'ufficio
        let gia_server = !c.uuid.is_empty()
            && self.db.value("SELECT COALESCE(MAX(server),0) FROM commesse WHERE uuid=?1", params![&c.uuid])?.as_i64() != 0;
        if gia_server || c.server {
            return Err("commessa del server: il nome lo decide l'ufficio, qui non si cambia".into());
        }
        // niente doppioni: «23018_Shottonmill» e «23018 - Shottonmill» sono la stessa
        if let Some(d) = self.commessa_simile(&numero, &c.uuid)? {
            let dove = if d.server { "dal server: sceglila dall'elenco" } else { "tra le tue" };
            return Err(format!("c'è già la commessa {} {} ({dove})", d.numero, self.nome_cliente(&d)));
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

    /// Collega una commessa provvisoria a una del server: le sue trasferte
    /// passano a quella del server (che dà il nome) e la provvisoria sparisce.
    /// Lo stesso che fa l'ufficio dalla pagina Commesse del server.
    pub fn collega_commessa(&self, provvisoria: &str, master: &str) -> Result<usize, String> {
        let tutte = self.commesse(true)?;
        let p = tutte.iter().find(|c| c.uuid == provvisoria).ok_or("commessa provvisoria non trovata")?;
        let m = tutte.iter().find(|c| c.uuid == master).ok_or("commessa del server non trovata")?;
        if p.server {
            return Err("è già una commessa del server".into());
        }
        if !m.server {
            return Err("si collega solo a una commessa del server".into());
        }
        self.db.transaction(|_| {
            let mut n = 0;
            for mut t in self.trasferte(provvisoria)? {
                t.commessa = master.to_string();
                self.salva_trasferta(&mut t)?;
                n += 1;
            }
            self.cancella("commesse", provvisoria)?;
            Ok(n)
        })
    }

    /// Cancella la commessa con tutte le sue trasferte (e le loro spese e ore).
    pub fn elimina_commessa(&self, uuid: &str) -> Result<(), String> {
        if self.commesse(true)?.iter().any(|c| c.uuid == uuid && c.server) {
            return Err("commessa del server: si disattiva solo dall'ufficio".into());
        }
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

    /// Una trasferta aperta senza spese né percorsi in auto (es. creata dal PC
    /// solo per il foglio ore) si chiude senza mandare la nota spese: non c'è
    /// niente da rimborsare. Uguale su PC e telefono.
    pub fn chiudi_senza_spese(&self, uuid: &str) -> Result<(), String> {
        let mut t = self.trasferta(uuid)?.ok_or("trasferta non trovata")?;
        if t.stato != StatoTrasferta::Aperta {
            return Err("la trasferta non è aperta".into());
        }
        if !self.spese(uuid)?.is_empty() || !self.percorsi(uuid)?.is_empty() {
            return Err("la trasferta ha spese o percorsi: si chiude inviando la nota spese".into());
        }
        t.stato = StatoTrasferta::Chiusa;
        self.salva_trasferta(&mut t)
    }

    /// Riapre una trasferta chiusa senza nota spese (chiusa per sbaglio).
    /// Con la nota inviata (e non respinta) no: decide l'ufficio.
    pub fn riapri_trasferta(&self, uuid: &str) -> Result<(), String> {
        let mut t = self.trasferta(uuid)?.ok_or("trasferta non trovata")?;
        if self.stato_server(uuid)?.is_some_and(|s| s.stato != "Respinta") {
            return Err("la nota spese è già all'ufficio: non si riapre da qui".into());
        }
        if t.stato != StatoTrasferta::Chiusa {
            return Err("la trasferta non è chiusa".into());
        }
        t.stato = StatoTrasferta::Aperta;
        self.salva_trasferta(&mut t)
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
            // anche percorsi, lavori del giorno e «rimborso ricevuto» (prima restavano)
            self.cancella_dove("percorsi", "trasferta", uuid)?;
            self.cancella_dove("lavori_giorno", "trasferta", uuid)?;
            self.cancella_dove("verifiche_rimborso", "trasferta", uuid)?;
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
    fn chiusa_senza_spese() {
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa { numero: "24010".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        // trasferta solo per il foglio ore: si chiude senza nota spese, e si riapre
        let mut t = Trasferta::nuova(&c.uuid, "", d(2026, 12, 15), "IT");
        a.salva_trasferta(&mut t).unwrap();
        a.chiudi_senza_spese(&t.uuid).unwrap();
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().stato, StatoTrasferta::Chiusa);
        assert!(a.chiudi_senza_spese(&t.uuid).is_err(), "già chiusa");
        a.riapri_trasferta(&t.uuid).unwrap();
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().stato, StatoTrasferta::Aperta);
        // con una spesa no: si chiude inviando la nota
        let mut sp = Spesa::nuova(&t.uuid, d(2026, 12, 15));
        sp.importo = 1000;
        a.salva_spesa(&mut sp).unwrap();
        assert!(a.chiudi_senza_spese(&t.uuid).unwrap_err().contains("nota spese"));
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


    #[test]
    fn commesse_del_server_e_provvisorie() {
        assert_eq!(chiave_commessa("23018 - Shottonmill"), "23018");
        assert_eq!(chiave_commessa("23018_Shottonmill"), "23018");
        assert_eq!(chiave_commessa(" 23018 Shottonmill"), "23018");
        assert_eq!(chiave_commessa("c-77"), "C");
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo").unwrap();
        // commessa del server (come arriva dalla sincronizzazione)
        a.db.exec("INSERT INTO commesse(uuid,numero,cliente,luogo,paese,stato,server) VALUES('m1','23018','Shottonmill','Chester','GB','aperta',1)", &[]).unwrap();
        let mut doppia = Commessa { numero: "23018_Shottonmill".into(), ..Default::default() };
        let e = a.salva_commessa(&mut doppia).unwrap_err();
        assert!(e.contains("23018") && e.contains("server"), "{e}");
        let mut m = a.commesse(true).unwrap()[0].clone();
        assert!(m.server);
        m.luogo = "Altrove".into();
        assert!(a.salva_commessa(&mut m).is_err(), "quella del server non si cambia");
        assert!(a.elimina_commessa("m1").is_err());
        // provvisoria (es. «23105») con una trasferta, poi collegata
        let mut p = Commessa { numero: "23105_Deeside".into(), cliente: "Deeside".into(), ..Default::default() };
        a.salva_commessa(&mut p).unwrap();
        let mut t = Trasferta::nuova(&p.uuid, "", d(2026, 12, 9), "GB");
        a.salva_trasferta(&mut t).unwrap();
        assert!(a.collega_commessa("m1", &p.uuid).is_err(), "si collega una provvisoria a una del server");
        assert_eq!(a.collega_commessa(&p.uuid, "m1").unwrap(), 1);
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().commessa, "m1");
        assert!(a.commesse(true).unwrap().iter().all(|c| c.uuid != p.uuid));
    }

}
