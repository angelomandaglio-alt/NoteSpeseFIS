//! Rimborsi chilometrici con l'auto propria: le auto dell'utente, la loro
//! tariffa ACI anno per anno e i percorsi delle trasferte.

use super::*;
use crate::aci::ModelloAci;
use crate::modelli::{Percorso, TariffaKm, Veicolo};

impl Archivio {
    // ------------------------------------------------------------------
    // auto propria
    // ------------------------------------------------------------------

    /// Le auto dell'utente di questo dispositivo.
    pub fn veicoli(&self) -> Result<Vec<Veicolo>, String> {
        Ok(self
            .db
            .query(
                "SELECT uuid,persona,descrizione,targa,id_aci,alimentazione,modello_aci,tag
                 FROM veicoli WHERE cancellato=0 ORDER BY descrizione",
                &[],
            )?
            .iter()
            .map(|r| Veicolo {
                uuid: s(r, 0),
                persona: s(r, 1),
                descrizione: s(r, 2),
                targa: s(r, 3),
                id_aci: s(r, 4),
                alimentazione: s(r, 5),
                modello_aci: s(r, 6),
                tag: s(r, 7),
            })
            .collect())
    }

    pub fn salva_veicolo(&self, v: &mut Veicolo) -> Result<(), String> {
        if v.descrizione.trim().is_empty() {
            return Err("scrivi marca e modello dell'auto".into());
        }
        if v.persona.is_empty() {
            if let Some(u) = self.utente()? {
                v.persona = u.uuid;
            }
        }
        self.scrivi(
            "veicoli",
            &mut v.uuid,
            &[
                ("persona", v.persona.as_str().into()),
                ("descrizione", v.descrizione.trim().into()),
                ("targa", v.targa.trim().to_uppercase().into()),
                ("id_aci", v.id_aci.trim().into()),
                ("alimentazione", v.alimentazione.trim().into()),
                ("modello_aci", v.modello_aci.trim().into()),
                ("tag", v.tag.trim().into()),
            ],
        )
    }

    pub fn elimina_veicolo(&self, uuid: &str) -> Result<(), String> {
        self.cancella("veicoli", uuid)
    }

    // ------------------------------------------------------------------
    // tariffe (una per auto e per anno)
    // ------------------------------------------------------------------

    /// Tariffe di un'auto, dalla più recente.
    pub fn tariffe(&self, veicolo: &str) -> Result<Vec<TariffaKm>, String> {
        Ok(self
            .db
            .query(
                "SELECT veicolo,anno,euro_km_10000,fonte FROM tariffe_veicoli
                 WHERE veicolo=?1 AND cancellato=0 ORDER BY anno DESC",
                params![veicolo],
            )?
            .iter()
            .map(|r| TariffaKm {
                veicolo: s(r, 0),
                anno: r[1].as_i64() as i32,
                euro_km_10000: r[2].as_i64(),
                fonte: s(r, 3),
            })
            .collect())
    }

    /// Tariffa da usare per un viaggio dell'anno `anno`: quella dell'anno,
    /// altrimenti la più recente prima (il flag dice se è di un altro anno).
    pub fn tariffa_per(&self, veicolo: &str, anno: i32) -> Result<Option<(TariffaKm, bool)>, String> {
        let t = self.tariffe(veicolo)?;
        if let Some(x) = t.iter().find(|x| x.anno == anno) {
            return Ok(Some((x.clone(), false)));
        }
        Ok(t.into_iter().find(|x| x.anno < anno).map(|x| (x, true)))
    }

    /// Scrive (o sostituisce) la tariffa di un'auto per un anno.
    pub fn salva_tariffa(&self, t: &TariffaKm) -> Result<(), String> {
        if t.euro_km_10000 <= 0 {
            return Err("la tariffa deve essere maggiore di zero".into());
        }
        let mut uuid = self
            .db
            .query_row(
                "SELECT uuid FROM tariffe_veicoli WHERE veicolo=?1 AND anno=?2 AND cancellato=0",
                params![t.veicolo.as_str(), t.anno as i64],
            )?
            .map(|r| s(&r, 0))
            .unwrap_or_default();
        self.scrivi(
            "tariffe_veicoli",
            &mut uuid,
            &[
                ("veicolo", t.veicolo.as_str().into()),
                ("anno", (t.anno as i64).into()),
                ("euro_km_10000", t.euro_km_10000.into()),
                ("fonte", t.fonte.as_str().into()),
            ],
        )
    }

    // ------------------------------------------------------------------
    // tabelle ACI (copia locale, non si sincronizza)
    // ------------------------------------------------------------------

    /// Sostituisce i modelli ACI dell'anno con quelli letti e aggiorna le
    /// tariffe delle auto collegate. Restituisce quante tariffe ha scritto.
    pub fn salva_modelli_aci(&self, anno: i32, modelli: &[ModelloAci]) -> Result<usize, String> {
        self.db.transaction(|d| {
            // si sostituiscono solo i tipi caricati (un file per alimentazione)
            let mut tipi: Vec<&str> = modelli.iter().filter(|m| m.anno == anno).map(|m| m.alimentazione.as_str()).collect();
            tipi.sort_unstable();
            tipi.dedup();
            for t in tipi {
                d.exec("DELETE FROM modelli_aci WHERE anno=?1 AND alimentazione=?2", params![anno as i64, t])?;
            }
            for m in modelli.iter().filter(|m| m.anno == anno) {
                d.exec(
                    "INSERT OR REPLACE INTO modelli_aci(anno,id,alimentazione,marca,modello,euro_km_10000)
                     VALUES(?1,?2,?3,?4,?5,?6)",
                    params![anno as i64, m.id.as_str(), m.alimentazione.as_str(), m.marca.as_str(), m.modello.as_str(), m.euro_km_10000],
                )?;
            }
            Ok(())
        })?;
        self.tariffe_da_aci()
    }

    /// Anni delle tabelle ACI già scaricate, dal più recente.
    pub fn anni_aci(&self) -> Result<Vec<i32>, String> {
        Ok(self
            .db
            .query("SELECT DISTINCT anno FROM modelli_aci ORDER BY anno DESC", &[])?
            .iter()
            .map(|r| r[0].as_i64() as i32)
            .collect())
    }

    /// Anno in corso senza tabelle ACI, se c'è almeno un'auto: le tariffe
    /// sarebbero quelle di un altro anno. Da gennaio avvisa di scaricarle.
    pub fn anno_aci_mancante(&self) -> Result<Option<i32>, String> {
        if self.veicoli()?.is_empty() {
            return Ok(None);
        }
        let anno = crate::data::oggi().anno;
        Ok((!self.anni_aci()?.contains(&anno)).then_some(anno))
    }

    fn modello_aci_da_riga(r: &[crate::sqlite::Value]) -> ModelloAci {
        ModelloAci {
            anno: r[0].as_i64() as i32,
            id: r[1].as_string(),
            alimentazione: r[2].as_string(),
            marca: r[3].as_string(),
            modello: r[4].as_string(),
            euro_km_10000: r[5].as_i64(),
        }
    }

    /// Modelli ACI che contengono tutte le parole cercate (marca e modello),
    /// nella tabella più recente o in quella dell'anno dato.
    pub fn cerca_modelli_aci(&self, testo: &str, anno: Option<i32>, quanti: usize) -> Result<Vec<ModelloAci>, String> {
        let anno = match anno {
            Some(a) => a,
            None => match self.anni_aci()?.first() {
                Some(a) => *a,
                None => return Ok(Vec::new()),
            },
        };
        let parole: Vec<String> = testo.split_whitespace().map(|p| p.to_uppercase()).collect();
        Ok(self
            .db
            .query(
                "SELECT anno,id,alimentazione,marca,modello,euro_km_10000 FROM modelli_aci
                 WHERE anno=?1 ORDER BY marca, modello, alimentazione",
                params![anno as i64],
            )?
            .iter()
            .map(|r| Self::modello_aci_da_riga(r))
            .filter(|m| {
                let t = format!("{} {} {}", m.marca, m.modello, m.alimentazione).to_uppercase();
                parole.iter().all(|p| t.contains(p.as_str()))
            })
            .take(quanti)
            .collect())
    }

    /// Marche presenti nella tabella ACI dell'anno (la più recente se `None`),
    /// in ordine alfabetico: tutti i file caricati (benzina, gasolio, ibride…).
    pub fn marche_aci(&self, anno: Option<i32>) -> Result<Vec<String>, String> {
        let Some(anno) = anno.or(self.anni_aci()?.first().copied()) else { return Ok(Vec::new()) };
        Ok(self
            .db
            .query("SELECT DISTINCT marca FROM modelli_aci WHERE anno=?1 ORDER BY marca", params![anno as i64])?
            .iter()
            .map(|r| s(r, 0))
            .collect())
    }

    /// Tutti i modelli di una marca (vuota: tutte) che contengono le parole
    /// del filtro, in ogni alimentazione; senza limite di numero.
    pub fn modelli_aci(&self, marca: &str, filtro: &str, anno: Option<i32>) -> Result<Vec<ModelloAci>, String> {
        let Some(anno) = anno.or(self.anni_aci()?.first().copied()) else { return Ok(Vec::new()) };
        let parole: Vec<String> = filtro.split_whitespace().map(|p| p.to_uppercase()).collect();
        Ok(self
            .db
            .query(
                "SELECT anno,id,alimentazione,marca,modello,euro_km_10000 FROM modelli_aci
                 WHERE anno=?1 AND (?2='' OR marca=?2) ORDER BY marca, modello, alimentazione",
                params![anno as i64, marca],
            )?
            .iter()
            .map(|r| Self::modello_aci_da_riga(r))
            .filter(|m| {
                let t = format!("{} {}", m.modello, m.alimentazione).to_uppercase();
                parole.iter().all(|p| t.contains(p.as_str()))
            })
            .collect())
    }

    /// Alimentazioni caricate per l'anno, con il numero di modelli: per
    /// vedere se manca qualche file.
    pub fn tipi_aci(&self, anno: i32) -> Result<Vec<(String, usize)>, String> {
        Ok(self
            .db
            .query(
                "SELECT alimentazione, COUNT(*) FROM modelli_aci WHERE anno=?1 GROUP BY alimentazione ORDER BY alimentazione",
                params![anno as i64],
            )?
            .iter()
            .map(|r| (s(r, 0), r[1].as_i64() as usize))
            .collect())
    }

    /// Scrive le tariffe «aci» delle auto collegate a un modello ACI, per
    /// ogni anno di tabella scaricato (le tariffe scritte a mano restano).
    pub fn tariffe_da_aci(&self) -> Result<usize, String> {
        let mut n = 0;
        let tutte = self.db.query("SELECT anno,id,alimentazione,marca,modello,euro_km_10000 FROM modelli_aci", &[])?;
        let modelli: Vec<ModelloAci> = tutte.iter().map(|r| Self::modello_aci_da_riga(r)).collect();
        for v in self.veicoli()?.into_iter().filter(|v| !v.id_aci.is_empty() || !v.modello_aci.is_empty()) {
            let esistenti = self.tariffe(&v.uuid)?;
            for anno in self.anni_aci()? {
                // stesso codice (e alimentazione); se il codice cambia, stessa descrizione
                let m = modelli
                    .iter()
                    .filter(|m| m.anno == anno)
                    .find(|m| m.id == v.id_aci && (v.alimentazione.is_empty() || m.alimentazione == v.alimentazione))
                    .or_else(|| {
                        let nome = if v.modello_aci.is_empty() { &v.descrizione } else { &v.modello_aci };
                        modelli.iter().filter(|m| m.anno == anno).find(|m| m.descrizione() == *nome)
                    });
                let Some(m) = m else { continue };
                match esistenti.iter().find(|t| t.anno == anno) {
                    Some(t) if t.fonte != "aci" || t.euro_km_10000 == m.euro_km_10000 => continue,
                    _ => {}
                }
                self.salva_tariffa(&TariffaKm {
                    veicolo: v.uuid.clone(),
                    anno,
                    euro_km_10000: m.euro_km_10000,
                    fonte: "aci".into(),
                })?;
                n += 1;
            }
        }
        Ok(n)
    }

    // ------------------------------------------------------------------
    // percorsi
    // ------------------------------------------------------------------

    pub fn percorsi(&self, trasferta: &str) -> Result<Vec<Percorso>, String> {
        Ok(self
            .db
            .query(
                "SELECT uuid,trasferta,giorno,partenza,arrivo,km,andata_ritorno,veicolo,motivo,km_suggeriti
                 FROM percorsi WHERE trasferta=?1 AND cancellato=0 ORDER BY giorno, creato",
                params![trasferta],
            )?
            .iter()
            .map(|r| Percorso {
                uuid: s(r, 0),
                trasferta: s(r, 1),
                giorno: data(r, 2),
                partenza: s(r, 3),
                arrivo: s(r, 4),
                km: r[5].as_i64().max(0) as u32,
                andata_ritorno: r[6].as_bool(),
                veicolo: s(r, 7),
                motivo: s(r, 8),
                km_suggeriti: r[9].as_i64().max(0) as u32,
            })
            .collect())
    }

    pub fn salva_percorso(&self, p: &mut Percorso) -> Result<(), String> {
        if p.km == 0 {
            return Err("scrivi i km".into());
        }
        if p.veicolo.is_empty() {
            return Err("scegli l'auto".into());
        }
        if p.partenza.trim().is_empty() || p.arrivo.trim().is_empty() {
            return Err("scrivi partenza e arrivo".into());
        }
        self.scrivi(
            "percorsi",
            &mut p.uuid,
            &[
                ("trasferta", p.trasferta.as_str().into()),
                ("giorno", p.giorno.to_string().into()),
                ("partenza", p.partenza.trim().into()),
                ("arrivo", p.arrivo.trim().into()),
                ("km", (p.km as i64).into()),
                ("andata_ritorno", p.andata_ritorno.into()),
                ("veicolo", p.veicolo.as_str().into()),
                ("motivo", p.motivo.trim().into()),
                ("km_suggeriti", (p.km_suggeriti as i64).into()),
            ],
        )
    }

    pub fn elimina_percorso(&self, uuid: &str) -> Result<(), String> {
        self.cancella("percorsi", uuid)
    }

    /// Importo di un percorso in centesimi e tariffa usata (None: l'auto
    /// non ha ancora una tariffa).
    pub fn importo_percorso(&self, p: &Percorso) -> Result<Option<(i64, TariffaKm, bool)>, String> {
        Ok(self
            .tariffa_per(&p.veicolo, p.giorno.anno)?
            .map(|(t, altro_anno)| (p.centesimi(t.euro_km_10000), t, altro_anno)))
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn rimborso_chilometrico() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo").unwrap();
        let mut v = Veicolo { descrizione: "SKODA KAMIQ 1.0 TSI 95CV".into(), targa: "ab123cd".into(), ..Default::default() };
        a.salva_veicolo(&mut v).unwrap();
        assert_eq!(a.veicoli().unwrap()[0].targa, "AB123CD");
        let t25 = TariffaKm { veicolo: v.uuid.clone(), anno: 2025, euro_km_10000: 4500, fonte: "aci".into() };
        a.salva_tariffa(&t25).unwrap();
        // 2026 senza tariffa: si usa quella del 2025, segnalata
        let (t, altro) = a.tariffa_per(&v.uuid, 2026).unwrap().unwrap();
        assert_eq!((t.anno, altro), (2025, true));
        a.salva_tariffa(&TariffaKm { anno: 2026, euro_km_10000: 4637, ..t25.clone() }).unwrap();
        a.salva_tariffa(&TariffaKm { anno: 2026, euro_km_10000: 4640, ..t25.clone() }).unwrap(); // sostituisce
        assert_eq!(a.tariffe(&v.uuid).unwrap().len(), 2);
        let mut c = Commessa { numero: "1".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut tr = Trasferta::nuova(&c.uuid, "", Data::new(2026, 12, 1).unwrap(), "IT");
        a.salva_trasferta(&mut tr).unwrap();
        let mut p = Percorso::nuovo(&tr.uuid, Data::new(2026, 12, 1).unwrap());
        p.partenza = "Milano".into();
        p.arrivo = "Torino".into();
        p.km = 143;
        p.andata_ritorno = true;
        assert!(a.salva_percorso(&mut p).is_err()); // manca l'auto
        p.veicolo = v.uuid.clone();
        a.salva_percorso(&mut p).unwrap();
        let (cent, t, altro) = a.importo_percorso(&a.percorsi(&tr.uuid).unwrap()[0]).unwrap().unwrap();
        // 286 km × 0,4640 = 132,70 €
        assert_eq!((cent, t.anno, altro), (13270, 2026, false));
    }

    #[test]
    fn tabelle_aci_e_tariffe() {
        let a = Archivio::memoria().unwrap();
        let m = |anno, id: &str, modello: &str, v| ModelloAci {
            anno,
            id: id.into(),
            marca: "SKODA".into(),
            modello: modello.into(),
            alimentazione: "Benzina".into(),
            euro_km_10000: v,
        };
        a.salva_modelli_aci(2026, &[m(2026, "28691", "KAMIQ 1.0 TSI 95CV", 4637), m(2026, "31052", "KAMIQ 1.0 TSI 115CV", 4800)]).unwrap();
        let adesso = crate::data::oggi().anno;
        assert_eq!(a.anno_aci_mancante().unwrap(), None); // nessuna auto: niente avviso
        let trovati = a.cerca_modelli_aci("kamiq 95", None, 10).unwrap();
        assert_eq!(trovati.len(), 1);
        let mut v = Veicolo {
            descrizione: trovati[0].descrizione(),
            id_aci: trovati[0].id.clone(),
            alimentazione: trovati[0].alimentazione.clone(),
            ..Default::default()
        };
        a.salva_veicolo(&mut v).unwrap();
        assert_eq!(a.tariffe_da_aci().unwrap(), 1);
        assert_eq!(a.anno_aci_mancante().unwrap(), (adesso != 2026).then_some(adesso));
        assert_eq!(a.tariffa_per(&v.uuid, 2026).unwrap().unwrap().0.euro_km_10000, 4637);
        // anno vecchio scaricato dopo: si aggiunge; una tariffa scritta a mano non si tocca
        a.salva_tariffa(&TariffaKm { veicolo: v.uuid.clone(), anno: 2025, euro_km_10000: 4400, fonte: "manuale".into() }).unwrap();
        assert_eq!(a.salva_modelli_aci(2025, &[m(2025, "28691", "KAMIQ 1.0 TSI 95CV", 4500)]).unwrap(), 0);
        assert_eq!(a.tariffa_per(&v.uuid, 2025).unwrap().unwrap().0.euro_km_10000, 4400);
        assert_eq!(a.anni_aci().unwrap(), vec![2026, 2025]);
        // un altro file dello stesso anno non cancella il primo
        let mut g = m(2026, "27168", "GIULIA 2.2 TD 160CV", 6776);
        g.alimentazione = "Gasolio".into();
        a.salva_modelli_aci(2026, &[g]).unwrap();
        assert_eq!(a.cerca_modelli_aci("", Some(2026), 99).unwrap().len(), 3);
        assert_eq!(a.marche_aci(None).unwrap(), vec!["SKODA".to_string()]);
        assert_eq!(a.modelli_aci("SKODA", "", None).unwrap().len(), 3);
        assert_eq!(a.modelli_aci("SKODA", "kamiq tsi", None).unwrap().len(), 2);
        assert_eq!(a.tipi_aci(2026).unwrap(), vec![("Benzina".to_string(), 2), ("Gasolio".to_string(), 1)]);
        // auto non più in tabella: tariffa da un modello equivalente
        let mut cx3 = Veicolo {
            descrizione: "MAZDA CX-3 1.5 SKYACTIV-D 105CV 2016".into(),
            modello_aci: "SKODA KAMIQ 1.0 TSI 115CV".into(),
            ..Default::default()
        };
        assert!(cx3.equivalente());
        cx3.tag = " Mia ".into();
        a.salva_veicolo(&mut cx3).unwrap();
        assert_eq!(a.veicoli().unwrap().iter().find(|x| x.uuid == cx3.uuid).unwrap().modello_aci, "SKODA KAMIQ 1.0 TSI 115CV");
        let letta = a.veicoli().unwrap().into_iter().find(|x| x.uuid == cx3.uuid).unwrap();
        assert_eq!(letta.nome(), "Mia · MAZDA CX-3 1.5 SKYACTIV-D 105CV 2016");
        a.tariffe_da_aci().unwrap();
        assert_eq!(a.tariffa_per(&cx3.uuid, 2026).unwrap().unwrap().0.euro_km_10000, 4800);
        assert!(!Veicolo { descrizione: "x".into(), modello_aci: "X".into(), ..Default::default() }.equivalente());
    }
}
