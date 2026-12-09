//! Spese delle trasferte e loro totali.

use super::*;

impl Archivio {
    // ------------------------------------------------------------------
    // spese
    // ------------------------------------------------------------------

    pub fn spese(&self, trasferta: &str) -> Result<Vec<Spesa>, String> {
        Ok(self
            .db
            .query(
                "SELECT uuid,trasferta,data,ora,esercente,paese,importo_millesimi,valuta,cambio,
                        categoria,pagamento,persone,origine,note
                 FROM spese WHERE trasferta=?1 AND cancellato=0 ORDER BY data, ora",
                params![trasferta],
            )?
            .iter()
            .map(Self::spesa_da_riga)
            .collect())
    }

    /// Una spesa dal suo UUID (`None` se non c'è o è cancellata).
    pub fn spesa(&self, uuid: &str) -> Result<Option<Spesa>, String> {
        Ok(self
            .db
            .query_row(&format!("SELECT {} FROM spese WHERE uuid=?1 AND cancellato=0", Self::COLONNE_SPESE), params![uuid])?
            .map(|r| Self::spesa_da_riga(&r)))
    }

    pub(crate) const COLONNE_SPESE: &'static str = "uuid,trasferta,data,ora,esercente,paese,importo_millesimi,valuta,cambio,
                        categoria,pagamento,persone,origine,note";

    pub(crate) fn spesa_da_riga(r: &Row) -> Spesa {
        Spesa {
            uuid: s(r, 0),
            trasferta: s(r, 1),
            data: data(r, 2),
            ora: r[3].as_opt_i64().map(|o| o as u32),
            esercente: s(r, 4),
            paese: s(r, 5),
            importo: r[6].as_i64(),
            valuta: s(r, 7),
            cambio: r[8].as_f64(),
            categoria: s(r, 9),
            pagamento: Pagamento::da_codice(&s(r, 10)),
            persone: r[11].as_i64().max(1) as u32,
            origine: Origine::da_codice(&s(r, 12)),
            note: s(r, 13),
        }
    }

    pub fn salva_spesa(&self, sp: &mut Spesa) -> Result<(), String> {
        if sp.importo <= 0 {
            return Err("l'importo deve essere maggiore di zero".into());
        }
        if sp.cambio <= 0.0 {
            return Err("il cambio deve essere maggiore di zero".into());
        }
        self.scrivi(
            "spese",
            &mut sp.uuid,
            &[
                ("trasferta", sp.trasferta.as_str().into()),
                ("data", sp.data.to_string().into()),
                ("ora", sp.ora.map(|o| o as i64).into()),
                ("esercente", sp.esercente.trim().into()),
                ("paese", sp.paese.trim().to_uppercase().into()),
                ("importo_millesimi", sp.importo.into()),
                ("valuta", sp.valuta.trim().to_uppercase().into()),
                ("cambio", sp.cambio.into()),
                ("categoria", sp.categoria.as_str().into()),
                ("pagamento", sp.pagamento.codice().into()),
                ("persone", sp.persone.max(1).into()),
                ("origine", sp.origine.codice().into()),
                ("note", sp.note.as_str().into()),
            ],
        )
    }

    pub fn elimina_spesa(&self, uuid: &str) -> Result<(), String> {
        self.db.transaction(|_| {
            self.cancella_dove("giustificativi", "spesa", uuid)?;
            // il movimento della carta abbinato torna libero
            self.scollega_spesa_dai_movimenti(uuid)?;
            self.cancella("spese", uuid)
        })
    }

    /// Totali in centesimi di euro: (da rimborsare, carta aziendale).
    pub fn totali_spese(&self, trasferta: &str) -> Result<(i64, i64), String> {
        let mut privato = 0;
        let mut aziendale = 0;
        for sp in self.spese(trasferta)? {
            match sp.pagamento {
                Pagamento::FinanzePrivate => privato += sp.euro_centesimi(),
                Pagamento::CartaAziendale => aziendale += sp.euro_centesimi(),
            }
        }
        // i rimborsi chilometrici si rimborsano al dipendente
        for p in self.percorsi(trasferta)? {
            if let Some((cent, _, _)) = self.importo_percorso(&p)? {
                privato += cent;
            }
        }
        Ok((privato, aziendale))
    }

    /// Ultimo cambio scritto per una valuta (la spesa modificata per ultima),
    /// da proporre nelle spese nuove. `None` per l'euro o se non c'è.
    pub fn ultimo_cambio(&self, valuta: &str) -> Result<Option<f64>, String> {
        if valuta.eq_ignore_ascii_case("EUR") {
            return Ok(None);
        }
        Ok(self
            .db
            .query_row(
                "SELECT cambio FROM spese WHERE valuta=?1 AND cancellato=0 AND cambio>0
                 ORDER BY modificato DESC, rowid DESC LIMIT 1",
                params![valuta.trim().to_uppercase()],
            )?
            .map(|r| r[0].as_f64()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ultimo_cambio_della_valuta() {
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa { numero: "1".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 12, 1).unwrap(), "GB");
        a.salva_trasferta(&mut t).unwrap();
        assert_eq!(a.ultimo_cambio("GBP").unwrap(), None);
        for cambio in [1.18, 1.1833] {
            let mut sp = Spesa::nuova(&t.uuid, Data::new(2026, 12, 1).unwrap());
            sp.importo = 1000;
            sp.valuta = "GBP".into();
            sp.cambio = cambio;
            a.salva_spesa(&mut sp).unwrap();
        }
        assert_eq!(a.ultimo_cambio("gbp").unwrap(), Some(1.1833));
        assert_eq!(a.ultimo_cambio("EUR").unwrap(), None);
    }
}
