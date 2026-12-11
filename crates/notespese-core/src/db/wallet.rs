//! **Pagamenti con Google Wallet «da assegnare»**: restano sul telefono
//! finché non li metti in una trasferta (diventano una spesa) o li scarti.

use super::*;
use crate::modelli::{Origine, Pagamento};
use crate::wallet::PagamentoWallet;

/// Un pagamento in attesa di una trasferta.
#[derive(Debug, Clone, PartialEq)]
pub struct PagamentoInAttesa {
    pub uuid: String,
    pub data: Data,
    pub ora: u32,
    pub esercente: String,
    pub importo: Millesimi,
    pub valuta: String,
    pub ultime4: String,
}

impl Archivio {
    /// Registra un pagamento letto da Wallet. `None` se non va registrato:
    /// carta che non è aziendale (le cifre ci sono e non sono di una carta
    /// aziendale) o lo stesso pagamento già registrato (notifica ripetuta).
    pub fn registra_pagamento_wallet(&self, p: &PagamentoWallet, data: Data, ora: u32, testo: &str) -> Result<Option<String>, String> {
        if let Some(u4) = &p.ultime4 {
            let carte = self.carte()?;
            if !carte.is_empty() && !carte.iter().any(|c| &c.ultime4 == u4) {
                return Ok(None);
            }
        }
        let gia = self.db.query(
            "SELECT ora FROM pagamenti_wallet WHERE data=?1 AND importo=?2 AND valuta=?3 AND esercente=?4",
            params![data.to_string(), p.importo, p.valuta.as_str(), p.esercente.as_str()],
        )?;
        if gia.iter().any(|r| (r[0].as_i64() - ora as i64).abs() <= 3) {
            return Ok(None);
        }
        let uuid = crate::id::nuovo();
        self.db.exec(
            "INSERT INTO pagamenti_wallet(uuid,quando,data,ora,esercente,importo,valuta,ultime4,testo) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                uuid.as_str(),
                crate::data::adesso_utc(),
                data.to_string(),
                ora as i64,
                p.esercente.as_str(),
                p.importo,
                p.valuta.as_str(),
                p.ultime4.clone().unwrap_or_default(),
                testo
            ],
        )?;
        Ok(Some(uuid))
    }

    pub fn pagamenti_da_assegnare(&self) -> Result<Vec<PagamentoInAttesa>, String> {
        Ok(self
            .db
            .query("SELECT uuid,data,ora,esercente,importo,valuta,ultime4 FROM pagamenti_wallet WHERE stato='attesa' ORDER BY data, ora", &[])?
            .iter()
            .map(|r| PagamentoInAttesa {
                uuid: s(r, 0),
                data: Data::parse(&s(r, 1)).unwrap_or_default(),
                ora: r[2].as_i64() as u32,
                esercente: s(r, 3),
                importo: r[4].as_i64(),
                valuta: s(r, 5),
                ultime4: s(r, 6),
            })
            .collect())
    }

    /// «Non è di lavoro»: non finisce in nessuna nota spese.
    pub fn scarta_pagamento(&self, uuid: &str) -> Result<(), String> {
        self.db.exec("UPDATE pagamenti_wallet SET stato='scartato' WHERE uuid=?1", params![uuid]).map(|_| ())
    }

    /// Mette il pagamento nella trasferta: diventa una spesa pagata con la
    /// carta aziendale, da controllare (manca lo scontrino). `cambio`: euro
    /// per 1 unità di valuta. Ritorna l'UUID della spesa.
    pub fn assegna_pagamento(&self, uuid: &str, trasferta: &str, cambio: f64) -> Result<String, String> {
        let p = self.pagamenti_da_assegnare()?.into_iter().find(|p| p.uuid == uuid).ok_or("pagamento non trovato (già assegnato?)")?;
        let t = self.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
        let mut sp = Spesa::nuova(trasferta, p.data);
        sp.ora = Some(p.ora);
        sp.esercente = p.esercente.clone();
        sp.paese = t.paese.clone();
        sp.importo = p.importo;
        sp.valuta = p.valuta.clone();
        sp.cambio = cambio;
        sp.pagamento = Pagamento::CartaAziendale;
        sp.origine = Origine::NotificaWallet;
        sp.note = if p.ultime4.is_empty() { "Da Google Wallet".into() } else { format!("Da Google Wallet, carta …{}", p.ultime4) };
        self.db.transaction(|_| {
            self.salva_spesa(&mut sp)?;
            self.db.exec("UPDATE pagamenti_wallet SET stato='assegnato', spesa=?2 WHERE uuid=?1", params![uuid, sp.uuid.as_str()])?;
            Ok(())
        })?;
        Ok(sp.uuid)
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::modelli::{CartaAziendale, Commessa, Trasferta};

    #[test]
    fn da_assegnare_poi_spesa() {
        let a = Archivio::memoria().unwrap();
        a.salva_carta(&mut CartaAziendale { ultime4: "4821".into(), ..Default::default() }).unwrap();
        let oggi = Data::new(2026, 12, 2).unwrap();
        let p = crate::wallet::leggi_notifica("Tesco", "£23.40 with Visa ••4821").unwrap();
        let u = a.registra_pagamento_wallet(&p, oggi, 13 * 60 + 12, "Tesco £23.40").unwrap().unwrap();
        // la stessa notifica ripetuta, o una carta personale: niente
        assert!(a.registra_pagamento_wallet(&p, oggi, 13 * 60 + 13, "").unwrap().is_none());
        let personale = crate::wallet::leggi_notifica("Bar", "€ 3,00 con Visa ••1111").unwrap();
        assert!(a.registra_pagamento_wallet(&personale, oggi, 9 * 60, "").unwrap().is_none());
        assert_eq!(a.pagamenti_da_assegnare().unwrap().len(), 1);
        // nella trasferta: spesa con la carta aziendale
        let mut c = Commessa { numero: "23018".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 11, 30).unwrap(), "GB");
        a.salva_trasferta(&mut t).unwrap();
        let s = a.assegna_pagamento(&u, &t.uuid, 1.15).unwrap();
        let sp = a.spesa(&s).unwrap().unwrap();
        assert_eq!((sp.importo, sp.valuta.as_str(), sp.pagamento, sp.origine), (23_400, "GBP", Pagamento::CartaAziendale, Origine::NotificaWallet));
        assert!(a.pagamenti_da_assegnare().unwrap().is_empty());
        // scartato
        let altro = crate::wallet::leggi_notifica("Costa", "£4.20 with Visa ••4821").unwrap();
        let u2 = a.registra_pagamento_wallet(&altro, oggi, 8 * 60, "").unwrap().unwrap();
        a.scarta_pagamento(&u2).unwrap();
        assert!(a.pagamenti_da_assegnare().unwrap().is_empty());
    }
}
