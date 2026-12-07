//! Voci delle tabelle di riferimento: elenco, ordine (frecce), rinomina e cancellazione con pulizia dei riferimenti.

use super::*;

/// Dove sono usate le voci di un elenco: (tabella, colonna).
pub(crate) fn riferimenti_voce(e: Elenco) -> &'static [(&'static str, &'static str)] {
    match e {
        Elenco::Categorie => &[("spese", "categoria")],
        Elenco::NatureIntervento => &[("trasferte", "natura")],
        Elenco::TipiAssenza => &[("assenze", "tipo")],
        Elenco::Mezzi => &[("blocchi_orari", "mezzo")],
        Elenco::Persone => &[("trasferte", "persona"), ("assenze", "persona"), ("carte", "persona"), ("veicoli", "persona")],
        Elenco::Clienti => &[("commesse", "cliente")],
    }
}

impl Archivio {
    // ------------------------------------------------------------------
    // voci delle tabelle di riferimento
    // ------------------------------------------------------------------

    pub fn voci(&self, e: Elenco) -> Result<Vec<Voce>, String> {
        Ok(self
            .db
            .query(
                &format!(
                    "SELECT uuid,nome,ordine,extra FROM {} WHERE cancellato=0 ORDER BY ordine, nome",
                    e.tabella()
                ),
                &[],
            )?
            .iter()
            .map(|r| Voce {
                uuid: s(r, 0),
                nome: s(r, 1),
                ordine: r[2].as_i64(),
                extra: s(r, 3),
            })
            .collect())
    }

    /// Nome della voce con questo UUID (vuoto se non c'è).
    pub fn nome_voce(&self, e: Elenco, uuid: &str) -> Result<String, String> {
        Ok(self
            .db
            .value(
                &format!("SELECT nome FROM {} WHERE uuid=?1", e.tabella()),
                params![uuid],
            )?
            .as_string())
    }

    /// Salva una voce; una voce nuova va in fondo all'elenco.
    pub fn salva_voce(&self, e: Elenco, v: &mut Voce) -> Result<(), String> {
        if v.uuid.is_empty() && v.ordine == 0 {
            v.ordine = self
                .db
                .value(
                    &format!("SELECT COALESCE(MAX(ordine)+1,0) FROM {} WHERE cancellato=0", e.tabella()),
                    &[],
                )?
                .as_i64();
        }
        self.scrivi(
            e.tabella(),
            &mut v.uuid,
            &[
                ("nome", v.nome.trim().into()),
                ("ordine", v.ordine.into()),
                ("extra", v.extra.trim().into()),
            ],
        )
    }

    /// Sposta una voce di un posto in su o in giù (frecce dell'elenco).
    pub fn sposta_voce(&self, e: Elenco, uuid: &str, su: bool) -> Result<(), String> {
        self.db.transaction(|_| {
            let mut voci = self.voci(e)?;
            let Some(i) = voci.iter().position(|v| v.uuid == uuid) else {
                return Ok(());
            };
            let j = if su { i.checked_sub(1) } else { (i + 1 < voci.len()).then_some(i + 1) };
            let Some(j) = j else { return Ok(()) };
            voci.swap(i, j);
            for (k, v) in voci.iter_mut().enumerate() {
                if v.ordine != k as i64 {
                    v.ordine = k as i64;
                    self.salva_voce(e, v)?;
                }
            }
            Ok(())
        })
    }

    /// Cancella una voce e **pulisce tutti i riferimenti** ad essa.
    pub fn elimina_voce(&self, e: Elenco, uuid: &str) -> Result<usize, String> {
        let riferimenti = riferimenti_voce(e);
        self.db.transaction(|d| {
            let mut toccati = 0;
            for (t, c) in riferimenti {
                let righe: Vec<String> = d
                    .query(&format!("SELECT uuid FROM {t} WHERE {c}=?1"), params![uuid])?
                    .iter()
                    .map(|r| s(r, 0))
                    .collect();
                for u in righe {
                    let (adesso, autore, disp) = self.meta();
                    d.exec(
                        &format!("UPDATE {t} SET {c}='', modificato=?2, autore=?3, dispositivo=?4 WHERE uuid=?1"),
                        params![&u, adesso, autore, disp],
                    )?;
                    self.registra(t, &u, "modificato")?;
                    toccati += 1;
                }
            }
            self.cancella(e.tabella(), uuid)?;
            Ok(toccati)
        })
    }

}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn frecce_su_giu() {
        let a = Archivio::memoria().unwrap();
        let v = a.voci(Elenco::NatureIntervento).unwrap();
        a.sposta_voce(Elenco::NatureIntervento, &v[1].uuid, true).unwrap();
        let w = a.voci(Elenco::NatureIntervento).unwrap();
        assert_eq!(w[0].nome, v[1].nome);
        assert_eq!(w[1].nome, v[0].nome);
    }

}
