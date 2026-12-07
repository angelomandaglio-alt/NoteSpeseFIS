//! L'**utente di questo dispositivo**: ogni app (PC o telefono) è di una
//! sola persona. Gli utenti si creano solo nel server; finché il server non
//! c'è, il nome si scrive una volta nelle impostazioni.

use super::*;

/// Chiave dell'impostazione con l'UUID della persona (tabella `persone`).
const CHIAVE: &str = "utente";
/// Impostazione messa dall'attivazione del server: il nome non si cambia più qui.
pub(crate) const CHIAVE_ATTIVATO: &str = "utente_attivato";

impl Archivio {
    /// L'utente di questo dispositivo, se c'è. Con un database di prima
    /// (persona scelta a mano) lo ricava: l'unica persona, oppure quella
    /// delle trasferte; e lo ricorda.
    pub fn utente(&self) -> Result<Option<Voce>, String> {
        let persone = self.voci(Elenco::Persone)?;
        if let Some(u) = self.impostazione(CHIAVE)? {
            if let Some(v) = persone.iter().find(|v| v.uuid == u) {
                return Ok(Some(v.clone()));
            }
        }
        let trovata = if persone.len() == 1 {
            Some(persone[0].clone())
        } else {
            // la persona con più trasferte
            let r = self.db.query_row(
                "SELECT persona FROM trasferte WHERE cancellato=0 AND persona<>''
                 GROUP BY persona ORDER BY COUNT(*) DESC LIMIT 1",
                &[],
            )?;
            r.and_then(|r| {
                let u = s(&r, 0);
                persone.iter().find(|v| v.uuid == u).cloned()
            })
        };
        if let Some(v) = &trovata {
            self.imposta(CHIAVE, &v.uuid)?;
        }
        Ok(trovata)
    }

    /// Scrive il nome dell'utente di questo dispositivo: rinomina quello che
    /// c'è o lo crea. Le trasferte e le assenze senza persona diventano sue.
    pub fn imposta_utente(&self, nome: &str) -> Result<Voce, String> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err("scrivi nome e cognome".into());
        }
        if self.utente_dal_server()? {
            return Err("l'utente è registrato sul server: si cambia solo dal server".into());
        }
        let mut v = match self.utente()? {
            Some(v) => v,
            None => Voce { uuid: String::new(), nome: String::new(), ordine: 0, extra: String::new() },
        };
        v.nome = nome.to_string();
        self.salva_voce(Elenco::Persone, &mut v)?;
        self.imposta(CHIAVE, &v.uuid)?;
        self.db.exec(
            "UPDATE trasferte SET persona=?1 WHERE persona='' AND cancellato=0",
            params![v.uuid.as_str()],
        )?;
        self.db.exec(
            "UPDATE assenze SET persona=?1 WHERE persona='' AND cancellato=0",
            params![v.uuid.as_str()],
        )?;
        Ok(v)
    }

    /// Attivazione dal server: l'utente di questo dispositivo diventa quello
    /// del server (stesso UUID e nome). Se qui c'era già un utente con un
    /// altro UUID, le sue trasferte, assenze, carte e auto passano al nuovo.
    pub fn attiva_utente(&self, uuid: &str, nome: &str) -> Result<Voce, String> {
        if !crate::id::valido(uuid) || nome.trim().is_empty() {
            return Err("utente del server non valido".into());
        }
        self.db.transaction(|d| {
            let vecchio = self.utente()?;
            match &vecchio {
                Some(v) if v.uuid != uuid => {
                    for (tabella, colonna) in [("trasferte", "persona"), ("assenze", "persona"), ("carte", "persona"), ("veicoli", "persona")] {
                        d.exec(&format!("UPDATE {tabella} SET {colonna}=?1 WHERE {colonna}=?2"), params![uuid, v.uuid.as_str()])?;
                    }
                    self.cancella("persone", &v.uuid)?;
                }
                _ => {}
            }
            let mut v = self.voci(Elenco::Persone)?.into_iter().find(|v| v.uuid == uuid).unwrap_or(Voce {
                uuid: String::new(),
                nome: String::new(),
                ordine: 0,
                extra: String::new(),
            });
            v.nome = nome.trim().to_string();
            if v.uuid.is_empty() {
                // nuova voce con l'UUID del server
                d.exec("INSERT INTO persone(uuid,nome) VALUES(?1,?2)", params![uuid, v.nome.as_str()])?;
                v.uuid = uuid.to_string();
            }
            self.salva_voce(Elenco::Persone, &mut v)?;
            self.imposta(CHIAVE, uuid)?;
            self.imposta(CHIAVE_ATTIVATO, "1")?;
            d.exec("UPDATE trasferte SET persona=?1 WHERE persona='' AND cancellato=0", params![uuid])?;
            Ok(v)
        })
    }

    /// L'utente è stato dato dal server (attivazione): qui non si cambia.
    pub fn utente_dal_server(&self) -> Result<bool, String> {
        Ok(self.impostazione(CHIAVE_ATTIVATO)?.as_deref() == Some("1"))
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn utente_unico() {
        let a = Archivio::memoria().unwrap();
        assert!(a.utente().unwrap().is_none());
        let v = a.imposta_utente("  Angelo Rossi ").unwrap();
        assert_eq!(a.utente().unwrap().unwrap().nome, "Angelo Rossi");
        // rinomina, non ne crea un altro
        a.imposta_utente("Angelo R.").unwrap();
        let p = a.voci(Elenco::Persone).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].uuid, v.uuid);
        assert!(a.imposta_utente("  ").is_err());
        // trasferta senza persona: diventa dell'utente
        let mut c = Commessa { numero: "1".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 12, 1).unwrap(), "GB");
        a.salva_trasferta(&mut t).unwrap();
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().persona, v.uuid);
    }

    #[test]
    fn utente_da_database_vecchio() {
        let a = Archivio::memoria().unwrap();
        let mut p = Voce { uuid: String::new(), nome: "Mario".into(), ordine: 0, extra: String::new() };
        a.salva_voce(Elenco::Persone, &mut p).unwrap();
        assert_eq!(a.utente().unwrap().unwrap().uuid, p.uuid);
        assert_eq!(a.impostazione("utente").unwrap().as_deref(), Some(p.uuid.as_str()));
    }
}

#[cfg(test)]
mod prova_attivazione {
    use super::*;

    #[test]
    fn utente_dal_server() {
        let a = Archivio::memoria().unwrap();
        let vecchio = a.imposta_utente("Angelo").unwrap();
        let mut c = Commessa { numero: "23018".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 11, 28).unwrap(), "GB");
        a.salva_trasferta(&mut t).unwrap();
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().persona, vecchio.uuid);
        let server = crate::id::nuovo();
        a.attiva_utente(&server, "Angelo Mandaglio").unwrap();
        let u = a.utente().unwrap().unwrap();
        assert_eq!((u.uuid.as_str(), u.nome.as_str()), (server.as_str(), "Angelo Mandaglio"));
        assert_eq!(a.trasferta(&t.uuid).unwrap().unwrap().persona, server);
        assert!(a.utente_dal_server().unwrap());
        assert!(a.imposta_utente("Altro").is_err());
        assert_eq!(a.voci(Elenco::Persone).unwrap().len(), 1);
        // stesso UUID (PC già registrato): solo il nome
        a.attiva_utente(&server, "Angelo M.").unwrap();
        assert_eq!(a.utente().unwrap().unwrap().nome, "Angelo M.");
        assert!(a.attiva_utente("non-uuid", "x").is_err());
    }
}
