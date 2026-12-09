//! Collegamento al server visto dal PC: indirizzo, invio della nota spese e
//! **registro delle note inviate** (tabella `note_server`): importi inviati,
//! stato dato dal server (approvata, da rimborsare, rimborsata, respinta),
//! la storia degli stati e la verifica del rimborso (es. in busta paga).
//! Il registro resta per sempre: è il resoconto dei rimborsi.

use super::*;
use crate::invio::StatoNota;

const CHIAVE_URL: &str = "server_url";
pub const SERVER_PREDEFINITO: &str = "http://localhost:8080";

/// Una nota inviata, come la ricorda il PC.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotaServer {
    pub trasferta: String,
    /// Numero della commessa e paese della trasferta.
    pub commessa: String,
    pub paese: String,
    pub partenza: Data,
    pub ritorno: Option<Data>,
    /// Primo invio (UTC).
    pub inviata: String,
    /// Centesimi inviati: da rimborsare e carta aziendale.
    pub rimborso: i64,
    pub carta: i64,
    pub stato: String,
    pub motivo: String,
    /// Ultimo cambio di stato (UTC, del server).
    pub aggiornata: String,
    /// Storia: (quando UTC, stato, motivo), dal più vecchio.
    pub storia: Vec<(String, String, String)>,
    /// Giorno in cui si è controllato di aver ricevuto il rimborso.
    pub verificata: Option<Data>,
}

impl NotaServer {
    /// Quando è diventata «Rimborsata» (UTC), se lo è.
    pub fn rimborsata_il(&self) -> Option<&str> {
        self.storia.iter().rev().find(|(_, s, _)| s == "Rimborsata").map(|(q, _, _)| q.as_str())
    }
}

fn pulito(t: &str) -> String {
    t.replace(['\t', '\n', '\r'], " ")
}

impl Archivio {
    pub fn server_url(&self) -> Result<String, String> {
        Ok(self.impostazione(CHIAVE_URL)?.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| SERVER_PREDEFINITO.to_string()))
    }

    pub fn imposta_server_url(&self, url: &str) -> Result<(), String> {
        let url = url.trim().trim_end_matches('/');
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Err("l'indirizzo deve iniziare con http://".into());
        }
        self.imposta(CHIAVE_URL, url)
    }

    /// Le prime prove tenevano lo stato nelle impostazioni: si spostano nel registro.
    fn importa_stati_vecchi(&self) -> Result<(), String> {
        let vecchi = self.db.query("SELECT chiave, valore FROM impostazioni WHERE chiave LIKE 'server.nota.%'", &[])?;
        for r in vecchi {
            let chiave = s(&r, 0);
            let trasferta = chiave.trim_start_matches("server.nota.").to_string();
            let v = s(&r, 1);
            let f: Vec<&str> = v.split('\t').collect();
            let g = |i: usize| f.get(i).map(|x| x.to_string()).unwrap_or_default();
            let (rimborso, carta) = self.totali_spese(&trasferta).unwrap_or((0, 0));
            self.db.exec(
                "INSERT OR IGNORE INTO note_server(trasferta,inviata,rimborso,carta,stato,motivo,aggiornata,storia)
                 VALUES(?1,?2,?3,?4,?5,?6,?2,?7)",
                params![&trasferta, &g(2), rimborso, carta, &g(0), &g(1), &format!("{}\t{}\t{}", g(2), g(0), g(1))],
            )?;
            self.db.exec("DELETE FROM impostazioni WHERE chiave=?1", params![&chiave])?;
        }
        Ok(())
    }

    fn nota_server_da_riga(r: &Row) -> NotaServer {
        let storia = s(r, 7)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let g = |i: usize| f.get(i).map(|x| x.to_string()).unwrap_or_default();
                (g(0), g(1), g(2))
            })
            .collect();
        NotaServer {
            trasferta: s(r, 0),
            inviata: s(r, 1),
            rimborso: r[2].as_i64(),
            carta: r[3].as_i64(),
            stato: s(r, 4),
            motivo: s(r, 5),
            aggiornata: s(r, 6),
            storia,
            verificata: Data::parse(&s(r, 8)),
            ..Default::default()
        }
    }

    const COLONNE_NOTE_SERVER: &'static str = "trasferta,inviata,rimborso,carta,stato,motivo,aggiornata,storia,verificata";

    fn nota_server(&self, trasferta: &str) -> Result<Option<NotaServer>, String> {
        Ok(self
            .db
            .query_row(&format!("SELECT {} FROM note_server WHERE trasferta=?1", Self::COLONNE_NOTE_SERVER), params![trasferta])?
            .map(|r| Self::nota_server_da_riga(&r)))
    }

    /// Stato della nota sul server, se è stata inviata.
    pub fn stato_server(&self, trasferta: &str) -> Result<Option<StatoNota>, String> {
        self.importa_stati_vecchi()?;
        Ok(self.nota_server(trasferta)?.map(|n| StatoNota { trasferta: n.trasferta, stato: n.stato, motivo: n.motivo, quando: n.aggiornata }))
    }

    /// Nuovo stato: la storia si allunga solo se è cambiato.
    fn salva_stato_server(&self, st: &StatoNota, rimborso: Option<(i64, i64)>) -> Result<bool, String> {
        let esistente = self.nota_server(&st.trasferta)?;
        let cambiato = esistente.as_ref().map(|n| n.stato != st.stato || n.motivo != st.motivo).unwrap_or(true);
        let mut storia: Vec<String> =
            esistente.as_ref().map(|n| n.storia.iter().map(|(q, s, m)| format!("{q}\t{s}\t{m}")).collect()).unwrap_or_default();
        if cambiato {
            storia.push(format!("{}\t{}\t{}", pulito(&st.quando), pulito(&st.stato), pulito(&st.motivo)));
        }
        let (rimborso, carta) = match (rimborso, &esistente) {
            (Some(v), _) => v,
            (None, Some(n)) => (n.rimborso, n.carta),
            (None, None) => self.totali_spese(&st.trasferta).unwrap_or((0, 0)),
        };
        let inviata = esistente.as_ref().map(|n| n.inviata.clone()).unwrap_or_else(|| st.quando.clone());
        let verificata = esistente.and_then(|n| n.verificata).map(|d| d.to_string()).unwrap_or_default();
        self.db.exec(
            "INSERT OR REPLACE INTO note_server(trasferta,inviata,rimborso,carta,stato,motivo,aggiornata,storia,verificata)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![&st.trasferta, &inviata, rimborso, carta, &pulito(&st.stato), &pulito(&st.motivo), &st.quando, &storia.join("\n"), &verificata],
        )?;
        Ok(cambiato)
    }

    /// La nota è arrivata al server: la trasferta diventa «inviata» e la nota
    /// entra nel registro con gli importi inviati.
    pub fn segna_inviata(&self, trasferta: &str) -> Result<(), String> {
        self.db.transaction(|_| {
            self.importa_stati_vecchi()?;
            let mut t = self.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
            t.stato = StatoTrasferta::Inviata;
            self.salva_trasferta(&mut t)?;
            // l'utente ora è registrato sul server: il nome non si cambia più qui
            self.imposta(super::utente::CHIAVE_ATTIVATO, "1")?;
            let totali = self.totali_spese(trasferta)?;
            let st = StatoNota { trasferta: trasferta.into(), stato: "Inviata".into(), motivo: String::new(), quando: adesso_utc() };
            // inviata di nuovo dopo un rifiuto: la storia lo deve mostrare
            if self.nota_server(trasferta)?.is_some_and(|n| n.stato == "Inviata") {
                self.salva_stato_server(&StatoNota { stato: "Inviata di nuovo".into(), ..st.clone() }, Some(totali))?;
            }
            self.salva_stato_server(&st, Some(totali))?;
            Ok(())
        })
    }

    /// Note respinte dal server, da correggere: (trasferta, numero commessa, stato).
    pub fn note_respinte(&self) -> Result<Vec<(Trasferta, String, StatoNota)>, String> {
        let mut out = Vec::new();
        for (t, numero) in self.tutte_le_trasferte(true)? {
            if let Some(s) = self.stato_server(&t.uuid)?.filter(|s| s.stato == "Respinta") {
                out.push((t, numero, s));
            }
        }
        Ok(out)
    }

    /// Stati ricevuti dal server. Una nota respinta riapre la trasferta, così
    /// si corregge e si invia di nuovo. Ritorna quante note sono cambiate.
    pub fn applica_stati_server(&self, stati: &[StatoNota]) -> Result<usize, String> {
        self.db.transaction(|_| {
            self.importa_stati_vecchi()?;
            // il server conosce già delle note di questo utente: è registrato
            if !stati.is_empty() {
                self.imposta(super::utente::CHIAVE_ATTIVATO, "1")?;
            }
            let mut n = 0;
            for s in stati {
                let Some(mut t) = self.trasferta(&s.trasferta)? else { continue };
                if self.salva_stato_server(s, None)? {
                    n += 1;
                }
                if s.stato == "Respinta" && t.stato != StatoTrasferta::Aperta {
                    t.stato = StatoTrasferta::Aperta;
                    self.salva_trasferta(&mut t)?;
                }
            }
            Ok(n)
        })
    }

    /// Tutte le note inviate (anche rimborsate), dalla più recente.
    pub fn note_inviate(&self) -> Result<Vec<NotaServer>, String> {
        self.importa_stati_vecchi()?;
        let trasferte = self.tutte_le_trasferte(true)?;
        let verifiche = self.verifiche()?;
        let mut v: Vec<NotaServer> = self
            .db
            .query(&format!("SELECT {} FROM note_server", Self::COLONNE_NOTE_SERVER), &[])?
            .iter()
            .map(Self::nota_server_da_riga)
            .filter_map(|mut n| {
                let (t, numero) = trasferte.iter().find(|(t, _)| t.uuid == n.trasferta)?;
                if let Some(g) = verifiche.get(&n.trasferta) {
                    n.verificata = *g;
                }
                // nota inviata dall'altro dispositivo: gli importi dalle spese sincronizzate
                if n.rimborso == 0 && n.carta == 0 {
                    if let Ok((p, c)) = self.totali_spese(&n.trasferta) {
                        n.rimborso = p;
                        n.carta = c;
                    }
                }
                n.commessa = numero.clone();
                n.paese = t.paese.clone();
                n.partenza = t.partenza;
                n.ritorno = t.ritorno;
                Some(n)
            })
            .collect();
        v.sort_by(|a, b| b.partenza.cmp(&a.partenza));
        Ok(v)
    }

    /// Segna (o toglie) la verifica del rimborso ricevuto.
    pub fn segna_verificata(&self, trasferta: &str, giorno: Option<Data>) -> Result<(), String> {
        let testo = giorno.map(|d| d.to_string()).unwrap_or_default();
        self.db.exec("UPDATE note_server SET verificata=?2 WHERE trasferta=?1", params![trasferta, &testo])?;
        // anche nella tabella sincronizzata: il segno arriva all'altro dispositivo
        let mut uuid = self
            .db
            .query_row("SELECT uuid FROM verifiche_rimborso WHERE trasferta=?1", params![trasferta])?
            .map(|r| s(&r, 0))
            .unwrap_or_default();
        self.scrivi("verifiche_rimborso", &mut uuid, &[("trasferta", trasferta.into()), ("giorno", testo.as_str().into())])
    }

    /// Rimborsi ricevuti segnati (da questo o dall'altro dispositivo): trasferta → giorno.
    fn verifiche(&self) -> Result<std::collections::HashMap<String, Option<Data>>, String> {
        Ok(self
            .db
            .query("SELECT trasferta,giorno FROM verifiche_rimborso WHERE cancellato=0", &[])?
            .iter()
            .map(|r| (s(r, 0), Data::parse(&s(r, 1))))
            .collect())
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn stati_dal_server() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        assert_eq!(a.server_url().unwrap(), SERVER_PREDEFINITO);
        assert!(a.imposta_server_url("localhost:8080").is_err());
        a.imposta_server_url("http://localhost:8081/").unwrap();
        assert_eq!(a.server_url().unwrap(), "http://localhost:8081");
        let mut c = Commessa { numero: "23018".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 11, 28).unwrap(), "GB");
        a.salva_trasferta(&mut t).unwrap();
        let mut sp = Spesa::nuova(&t.uuid, Data::new(2026, 11, 30).unwrap());
        sp.importo = 21470;
        a.salva_spesa(&mut sp).unwrap();
        assert!(a.stato_server(&t.uuid).unwrap().is_none());
        a.segna_inviata(&t.uuid).unwrap();
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().stato, StatoTrasferta::Inviata);
        assert_eq!(a.stato_server(&t.uuid).unwrap().unwrap().stato, "Inviata");
        // registrato sul server: il nome non si cambia più dal PC
        assert!(a.utente_dal_server().unwrap());
        assert!(a.imposta_utente("Altro Nome").is_err());
        assert!(a.note_respinte().unwrap().is_empty());
        let st = |stato: &str, motivo: &str, quando: &str| StatoNota { trasferta: t.uuid.clone(), stato: stato.into(), motivo: motivo.into(), quando: quando.into() };
        let altra = StatoNota { trasferta: "non-mia".into(), stato: "Approvata".into(), ..Default::default() };
        assert_eq!(a.applica_stati_server(&[st("Respinta", "manca lo scontrino", "2026-12-07T13:57:42Z"), altra]).unwrap(), 1);
        assert_eq!(a.applica_stati_server(&[st("Respinta", "manca lo scontrino", "2026-12-07T13:57:42Z")]).unwrap(), 0);
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().stato, StatoTrasferta::Aperta);
        let r = a.note_respinte().unwrap();
        assert_eq!((r.len(), r[0].1.as_str(), r[0].2.motivo.as_str()), (1, "23018", "manca lo scontrino"));
        // corretta, inviata di nuovo, approvata e rimborsata: resta nel registro
        a.segna_inviata(&t.uuid).unwrap();
        a.applica_stati_server(&[st("Da rimborsare", "", "2026-12-07T14:18:47Z")]).unwrap();
        a.applica_stati_server(&[st("Rimborsata", "", "2026-12-08T09:00:00Z")]).unwrap();
        let n = &a.note_inviate().unwrap()[0];
        assert_eq!((n.commessa.as_str(), n.rimborso, n.stato.as_str()), ("23018", 2147, "Rimborsata"));
        assert_eq!(n.storia.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), vec!["Inviata", "Respinta", "Inviata", "Da rimborsare", "Rimborsata"]);
        assert_eq!(n.rimborsata_il(), Some("2026-12-08T09:00:00Z"));
        assert_eq!(n.verificata, None);
        a.segna_verificata(&t.uuid, Data::new(2027, 1, 27)).unwrap();
        assert_eq!(a.note_inviate().unwrap()[0].verificata, Data::new(2027, 1, 27));
        // un nuovo stato non cancella la verifica
        a.applica_stati_server(&[st("Rimborsata", "", "2026-12-08T09:00:00Z")]).unwrap();
        assert_eq!(a.note_inviate().unwrap()[0].verificata, Data::new(2027, 1, 27));
    }

    #[test]
    fn stati_delle_prime_prove() {
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa { numero: "prova".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 12, 5).unwrap(), "BY");
        a.salva_trasferta(&mut t).unwrap();
        a.imposta(&format!("server.nota.{}", t.uuid), "Approvata\t\t2026-12-07T14:18:47Z").unwrap();
        assert_eq!(a.stato_server(&t.uuid).unwrap().unwrap().stato, "Approvata");
        assert_eq!(a.impostazione(&format!("server.nota.{}", t.uuid)).unwrap(), None);
        assert_eq!(a.note_inviate().unwrap().len(), 1);
    }
}
