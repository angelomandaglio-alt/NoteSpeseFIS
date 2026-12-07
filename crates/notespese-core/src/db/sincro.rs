//! Il database visto dalla sincronizzazione (`crate::sincro`): record da
//! inviare, record ricevuti da applicare, foto dei giustificativi.

use std::path::PathBuf;

use super::*;
use crate::sincro::{Record, TABELLE};

impl Archivio {
    /// Colonne di una tabella.
    fn colonne(&self, tabella: &str) -> Result<Vec<String>, String> {
        Ok(self.db.query(&format!("PRAGMA table_info({tabella})"), &[])?.iter().map(|r| s(r, 1)).collect())
    }

    fn record_da_riga(tabella: &str, colonne: &[String], r: Row) -> Record {
        let campi: Vec<(String, Value)> = colonne.iter().cloned().zip(r).collect();
        let g = |k: &str| campi.iter().find(|(c, _)| c == k).map(|(_, v)| v.as_string()).unwrap_or_default();
        Record { tabella: tabella.to_string(), uuid: g("uuid"), modificato: g("modificato"), campi }
    }

    /// Record da mandare al server e ultimo numero del registro compreso.
    /// La prima volta tutti (anche le voci iniziali, che non sono nel
    /// registro), poi solo quelli cambiati.
    pub fn record_da_inviare(&self) -> Result<(Vec<Record>, i64), String> {
        let fino_a = self.db.value("SELECT COALESCE(MAX(seq),0) FROM registro_modifiche", &[])?.as_i64();
        let completo = self.impostazione("sincro.completo")?.as_deref() == Some("1");
        let mut out = Vec::new();
        for t in TABELLE {
            let colonne = self.colonne(t)?;
            let righe = if completo {
                self.db.query(
                    &format!(
                        "SELECT * FROM {t} WHERE uuid IN (SELECT DISTINCT chiave FROM registro_modifiche
                         WHERE tabella=?1 AND inviato=0 AND seq<=?2)"
                    ),
                    params![t, fino_a],
                )?
            } else {
                self.db.query(&format!("SELECT * FROM {t}"), &[])?
            };
            out.extend(righe.into_iter().map(|r| Self::record_da_riga(t, &colonne, r)));
        }
        Ok((out, fino_a))
    }

    /// I record fino a `fino_a` sono arrivati al server.
    pub fn segna_record_inviati(&self, fino_a: i64) -> Result<(), String> {
        self.db.exec("UPDATE registro_modifiche SET inviato=1 WHERE seq<=?1", params![fino_a])?;
        self.imposta("sincro.completo", "1")
    }

    /// Applica i record ricevuti: vince la modifica più recente. Non vanno
    /// nel registro (sono già sul server). Ritorna quanti sono cambiati qui.
    pub fn applica_record(&self, record: &[Record]) -> Result<usize, String> {
        let mut ordinati: Vec<&Record> = record.iter().collect();
        ordinati.sort_by_key(|r| TABELLE.iter().position(|t| *t == r.tabella).unwrap_or(usize::MAX));
        self.db.transaction(|d| {
            let mut n = 0;
            let mut colonne_di: std::collections::HashMap<String, Vec<String>> = Default::default();
            for r in ordinati {
                if !TABELLE.contains(&r.tabella.as_str()) {
                    continue;
                }
                let t = r.tabella.as_str();
                if !colonne_di.contains_key(t) {
                    colonne_di.insert(t.to_string(), self.colonne(t)?);
                }
                let colonne = &colonne_di[t];
                let locale = d.query_row(&format!("SELECT modificato FROM {t} WHERE uuid=?1"), params![r.uuid.as_str()])?;
                match &locale {
                    // qui c'è una modifica uguale o più recente
                    Some(l) if s(l, 0) >= r.modificato => continue,
                    Some(_) => {}
                    None => self.unisci_voce_uguale(t, r)?,
                }
                let campi: Vec<&(String, Value)> = r.campi.iter().filter(|(c, _)| colonne.contains(c)).collect();
                if !campi.iter().any(|(c, _)| c == "uuid") {
                    continue;
                }
                let nomi: Vec<&str> = campi.iter().map(|(c, _)| c.as_str()).collect();
                let segni: Vec<String> = (1..=campi.len()).map(|i| format!("?{i}")).collect();
                let aggiorna: Vec<String> = nomi.iter().filter(|c| **c != "uuid").map(|c| format!("{c}=excluded.{c}")).collect();
                let sql = format!(
                    "INSERT INTO {t}({}) VALUES({}) ON CONFLICT(uuid) DO UPDATE SET {}",
                    nomi.join(","),
                    segni.join(","),
                    aggiorna.join(",")
                );
                let valori: Vec<Value> = campi.iter().map(|(_, v)| v.clone()).collect();
                d.exec(&sql, &valori)?;
                n += 1;
            }
            Ok(n)
        })
    }

    /// Una voce arriva da un altro dispositivo e qui ce n'è una con lo
    /// stesso nome ma un altro UUID (le voci iniziali le crea ogni
    /// dispositivo da solo): si tiene quella che arriva e i riferimenti
    /// passano a lei.
    fn unisci_voce_uguale(&self, tabella: &str, r: &Record) -> Result<(), String> {
        let Some(e) = Elenco::TUTTI.into_iter().find(|e| e.tabella() == tabella) else { return Ok(()) };
        let nome = r.testo("nome");
        if nome.trim().is_empty() {
            return Ok(());
        }
        let doppie: Vec<String> = self
            .db
            .query(
                &format!("SELECT uuid FROM {tabella} WHERE lower(trim(nome))=lower(trim(?1)) AND uuid<>?2"),
                params![nome.as_str(), r.uuid.as_str()],
            )?
            .iter()
            .map(|x| s(x, 0))
            .collect();
        for vecchia in doppie {
            for (t, c) in super::voci::riferimenti_voce(e) {
                self.db.exec(&format!("UPDATE {t} SET {c}=?1 WHERE {c}=?2"), params![r.uuid.as_str(), vecchia.as_str()])?;
            }
            if e == Elenco::Persone && self.impostazione("utente")?.as_deref() == Some(vecchia.as_str()) {
                self.imposta("utente", &r.uuid)?;
            }
            self.db.exec(&format!("DELETE FROM {tabella} WHERE uuid=?1"), params![vecchia.as_str()])?;
        }
        Ok(())
    }

    /// Impronte e file delle foto dei giustificativi che ci sono qui.
    pub fn impronte_giustificativi(&self) -> Result<Vec<(String, PathBuf)>, String> {
        Ok(self
            .db
            .query("SELECT impronta, file FROM giustificativi WHERE cancellato=0 AND impronta<>'' AND file<>''", &[])?
            .iter()
            .map(|r| (s(r, 0), self.cartella.join(s(r, 1))))
            .filter(|(_, p)| p.exists())
            .collect())
    }

    /// Giustificativi arrivati da un altro dispositivo senza il file qui.
    pub fn giustificativi_senza_file(&self) -> Result<Vec<(String, PathBuf)>, String> {
        Ok(self
            .db
            .query("SELECT impronta, file FROM giustificativi WHERE cancellato=0 AND impronta<>'' AND file<>''", &[])?
            .iter()
            .map(|r| (s(r, 0), self.cartella.join(s(r, 1))))
            .filter(|(_, p)| !p.exists())
            .collect())
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    /// Due dispositivi dello stesso utente, il «server» è un vettore di record.
    #[test]
    fn due_dispositivi() {
        let pc = Archivio::memoria().unwrap();
        let tel = Archivio::memoria().unwrap();
        let u = pc.imposta_utente("Angelo Mandaglio").unwrap();
        // il PC ha una commessa, una trasferta e una spesa con categoria iniziale
        let mut c = Commessa { numero: "23018".into(), ..Default::default() };
        pc.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 11, 28).unwrap(), "GB");
        pc.salva_trasferta(&mut t).unwrap();
        let pranzo_pc = pc.voci(Elenco::Categorie).unwrap().into_iter().find(|v| v.nome == "Pranzo").unwrap();
        let mut sp = Spesa::nuova(&t.uuid, Data::new(2026, 11, 30).unwrap());
        sp.importo = 15000;
        sp.categoria = pranzo_pc.uuid.clone();
        pc.salva_spesa(&mut sp).unwrap();
        // prima volta: tutto
        let (tutti, fino_a) = pc.record_da_inviare().unwrap();
        assert!(tutti.iter().any(|r| r.tabella == "categorie") && tutti.iter().any(|r| r.uuid == sp.uuid));
        pc.segna_record_inviati(fino_a).unwrap();
        assert!(pc.record_da_inviare().unwrap().0.is_empty());
        // il telefono li riceve: le sue voci iniziali si uniscono a quelle del PC
        let n = tel.applica_record(&tutti).unwrap();
        assert!(n >= 4);
        assert_eq!(tel.voci(Elenco::Categorie).unwrap().iter().filter(|v| v.nome == "Pranzo").count(), 1);
        let spese_tel = tel.spese(&t.uuid).unwrap();
        assert_eq!((spese_tel.len(), spese_tel[0].categoria.as_str()), (1, pranzo_pc.uuid.as_str()));
        assert_eq!(tel.trasferta(&t.uuid).unwrap().unwrap().persona, u.uuid);
        // di nuovo gli stessi: niente da cambiare
        assert_eq!(tel.applica_record(&tutti).unwrap(), 0);
        // il telefono cambia la spesa: arriva al PC solo quella
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let mut s2 = spese_tel[0].clone();
        s2.esercente = "Made in Italy".into();
        tel.salva_spesa(&mut s2).unwrap();
        tel.imposta("sincro.completo", "1").unwrap();
        let (cambiati, _) = tel.record_da_inviare().unwrap();
        assert_eq!(cambiati.len(), 1);
        assert_eq!(pc.applica_record(&cambiati).unwrap(), 1);
        assert_eq!(pc.spese(&t.uuid).unwrap()[0].esercente, "Made in Italy");
        // una modifica più vecchia non sovrascrive
        let mut vecchia = cambiati[0].clone();
        vecchia.modificato = "2020-01-01T00:00:00Z".into();
        assert_eq!(pc.applica_record(&[vecchia]).unwrap(), 0);
        // i record ricevuti non tornano indietro
        assert!(pc.record_da_inviare().unwrap().0.is_empty());
    }
}
