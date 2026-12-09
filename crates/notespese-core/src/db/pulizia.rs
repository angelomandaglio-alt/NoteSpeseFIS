//! **Pulizia dei dati di prova**: si tiene una sola commessa (quella vera) e
//! si tolgono le altre con tutto quello che ne dipende (trasferte, spese,
//! foto, percorsi, foglio ore), più assenze e movimenti della carta di prova.
//! Le cancellazioni sono normali (segnate «cancellato»): con la
//! sincronizzazione arrivano al server e al telefono. Prima si fa una copia
//! del database ([`Archivio::copia_di_sicurezza`]).

use super::*;

/// Quante cose si tolgono (anteprima) o si sono tolte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pulizia {
    pub commesse: Vec<String>,
    pub trasferte: usize,
    pub spese: usize,
    pub foto: usize,
    pub percorsi: usize,
    pub ore: usize,
    pub assenze: usize,
    pub movimenti: usize,
}

impl Pulizia {
    pub fn testo(&self) -> String {
        format!(
            "{} commesse ({}), {} trasferte, {} spese, {} foto, {} percorsi, {} righe del foglio ore, {} assenze, {} movimenti della carta",
            self.commesse.len(),
            self.commesse.join(", "),
            self.trasferte,
            self.spese,
            self.foto,
            self.percorsi,
            self.ore,
            self.assenze,
            self.movimenti
        )
    }
}

impl Archivio {
    /// Copia completa del database in un file (per tornare indietro).
    pub fn copia_di_sicurezza(&self, dest: &std::path::Path) -> Result<(), String> {
        if dest.exists() {
            return Err(format!("{} c'è già", dest.display()));
        }
        self.db.exec("VACUUM INTO ?1", params![&dest.to_string_lossy().to_string()])?;
        Ok(())
    }

    fn uuid_dove(&self, sql: &str, p: &[Value]) -> Result<Vec<String>, String> {
        Ok(self.db.query(sql, p)?.iter().map(|r| s(r, 0)).collect())
    }

    /// Cosa si toglie tenendo solo la commessa `tieni` (numero), con gli UUID.
    fn da_togliere(&self, tieni: &str) -> Result<(Pulizia, Vec<(&'static str, Vec<String>)>), String> {
        let tieni = tieni.trim();
        let tutte = self.commesse(true)?;
        if !tutte.iter().any(|c| c.numero.trim().eq_ignore_ascii_case(tieni)) {
            return Err(format!("la commessa {tieni} non c'è: non tolgo niente"));
        }
        let via: Vec<_> = tutte.iter().filter(|c| !c.numero.trim().eq_ignore_ascii_case(tieni)).collect();
        let mut trasferte = Vec::new();
        for c in &via {
            trasferte.extend(self.uuid_dove("SELECT uuid FROM trasferte WHERE commessa=?1 AND cancellato=0", params![&c.uuid])?);
        }
        let mut spese = Vec::new();
        let mut percorsi = Vec::new();
        let mut blocchi = Vec::new();
        let mut lavori = Vec::new();
        let mut verifiche = Vec::new();
        for t in &trasferte {
            spese.extend(self.uuid_dove("SELECT uuid FROM spese WHERE trasferta=?1 AND cancellato=0", params![t])?);
            percorsi.extend(self.uuid_dove("SELECT uuid FROM percorsi WHERE trasferta=?1 AND cancellato=0", params![t])?);
            blocchi.extend(self.uuid_dove("SELECT uuid FROM blocchi_orari WHERE trasferta=?1 AND cancellato=0", params![t])?);
            lavori.extend(self.uuid_dove("SELECT uuid FROM lavori_giorno WHERE trasferta=?1 AND cancellato=0", params![t])?);
            verifiche.extend(self.uuid_dove("SELECT uuid FROM verifiche_rimborso WHERE trasferta=?1 AND cancellato=0", params![t])?);
        }
        let mut foto = Vec::new();
        for sp in &spese {
            foto.extend(self.uuid_dove("SELECT uuid FROM giustificativi WHERE spesa=?1 AND cancellato=0", params![sp])?);
        }
        let assenze = self.uuid_dove("SELECT uuid FROM assenze WHERE cancellato=0", &[])?;
        // movimenti della carta: restano quelli delle spese tenute o dei giorni
        // delle trasferte tenute
        let tenute: Vec<Trasferta> = self
            .tutte_le_trasferte(true)?
            .into_iter()
            .map(|(t, _)| t)
            .filter(|t| !trasferte.contains(&t.uuid))
            .collect();
        let spese_tenute: Vec<String> = tenute.iter().flat_map(|t| self.spese(&t.uuid).unwrap_or_default()).map(|s| s.uuid).collect();
        let movimenti: Vec<String> = self
            .movimenti_carta()?
            .into_iter()
            .filter(|m| {
                let sua = !m.spesa.is_empty() && spese_tenute.contains(&m.spesa);
                let nel_periodo = tenute.iter().any(|t| m.data >= t.partenza && t.ritorno.map_or(true, |r| m.data <= r));
                !sua && !nel_periodo
            })
            .map(|m| m.uuid)
            .collect();
        let p = Pulizia {
            commesse: via.iter().map(|c| c.numero.clone()).collect(),
            trasferte: trasferte.len(),
            spese: spese.len(),
            foto: foto.len(),
            percorsi: percorsi.len(),
            ore: blocchi.len() + lavori.len(),
            assenze: assenze.len(),
            movimenti: movimenti.len(),
        };
        let gruppi = vec![
            ("giustificativi", foto),
            ("spese", spese),
            ("percorsi", percorsi),
            ("blocchi_orari", blocchi),
            ("lavori_giorno", lavori),
            ("verifiche_rimborso", verifiche),
            ("trasferte", trasferte),
            ("commesse", via.iter().map(|c| c.uuid.clone()).collect()),
            ("assenze", assenze),
            ("movimenti_carta", movimenti),
        ];
        Ok((p, gruppi))
    }

    /// Anteprima: cosa si toglierebbe tenendo solo la commessa `tieni`.
    pub fn anteprima_pulizia(&self, tieni: &str) -> Result<Pulizia, String> {
        Ok(self.da_togliere(tieni)?.0)
    }

    /// Toglie tutto tranne la commessa `tieni` (vedi il modulo). Tutto o niente.
    pub fn pulisci_tranne(&self, tieni: &str) -> Result<Pulizia, String> {
        self.db.transaction(|_| {
            let (p, gruppi) = self.da_togliere(tieni)?;
            for (tabella, uuid) in &gruppi {
                for u in uuid {
                    self.cancella(tabella, u)?;
                }
                if *tabella == "trasferte" {
                    for u in uuid {
                        self.db.exec("DELETE FROM note_server WHERE trasferta=?1", params![u])?;
                    }
                }
            }
            Ok(p)
        })
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::data::oggi;
    use crate::modelli::{Commessa, Spesa};

    #[test]
    fn tiene_solo_la_commessa_vera() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let persona = a.utente().unwrap().unwrap().uuid;
        let mut vera = Commessa { numero: "23018".into(), ..Default::default() };
        a.salva_commessa(&mut vera).unwrap();
        let mut prova = Commessa { numero: "cologno".into(), ..Default::default() };
        a.salva_commessa(&mut prova).unwrap();
        let cat = a.voci(Elenco::Categorie).unwrap()[0].uuid.clone();
        let trasf = |c: &str| {
            let mut t = Trasferta::nuova(c, &persona, oggi().piu_giorni(-3), "IT");
            a.salva_trasferta(&mut t).unwrap();
            let mut s = Spesa::nuova(&t.uuid, oggi().piu_giorni(-2));
            s.esercente = "Bar".into();
            s.categoria = cat.clone();
            s.importo = 5_000;
            s.valuta = "EUR".into();
            a.salva_spesa(&mut s).unwrap();
            t.uuid
        };
        let t_vera = trasf(&vera.uuid);
        let t_prova = trasf(&prova.uuid);
        a.segna_inviata(&t_prova).unwrap();

        assert!(a.anteprima_pulizia("99999").is_err(), "commessa che non c'è: non si tocca niente");
        let ant = a.anteprima_pulizia("23018").unwrap();
        assert_eq!((ant.commesse.clone(), ant.trasferte, ant.spese), (vec!["cologno".to_string()], 1, 1));

        let dir = std::env::temp_dir().join(format!("pulizia-{}", crate::id::nuovo()));
        std::fs::create_dir_all(&dir).unwrap();
        a.copia_di_sicurezza(&dir.join("copia.db")).unwrap();
        assert!(dir.join("copia.db").exists());

        let fatto = a.pulisci_tranne("23018").unwrap();
        assert_eq!(fatto, ant);
        let rimaste: Vec<String> = a.tutte_le_trasferte(true).unwrap().into_iter().map(|(t, _)| t.uuid).collect();
        assert_eq!(rimaste, vec![t_vera.clone()]);
        assert!(a.spese(&t_prova).unwrap().is_empty());
        assert!(a.note_inviate().unwrap().is_empty());
        // le cancellazioni vanno al server
        assert!(a.record_da_inviare().unwrap().0.iter().any(|r| r.tabella == "commesse" && r.uuid == prova.uuid));
        let _ = std::fs::remove_dir_all(dir);
    }
}
