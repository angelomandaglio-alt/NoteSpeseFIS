//! Cambi di riferimento scaricati (BCE, banche centrali): solo su questo
//! computer, non si inviano al server.

use super::*;
use crate::cambi::{indicativo, Cambio};

/// Da dove viene il cambio proposto.
#[derive(Debug, Clone, PartialEq)]
pub enum OrigineCambio {
    /// L'ultimo scritto in una spesa con quella valuta.
    UltimoUsato,
    /// Cambio ufficiale del giorno (o del giorno lavorativo prima).
    Riferimento { giorno: Data, fonte: String },
    /// Cambio indicativo scritto nel programma (da controllare).
    Indicativo,
}

impl Archivio {
    /// Salva i cambi scaricati (sostituisce quelli dello stesso giorno).
    pub fn salva_cambi(&self, cambi: &[Cambio]) -> Result<usize, String> {
        self.db.transaction(|d| {
            for c in cambi {
                d.exec(
                    "INSERT OR REPLACE INTO cambi_riferimento(valuta, giorno, euro, fonte) VALUES(?1,?2,?3,?4)",
                    params![c.valuta.as_str(), c.giorno.to_string(), c.euro, c.fonte],
                )?;
            }
            Ok(cambi.len())
        })
    }

    /// Cambio ufficiale per `giorno`: quello del giorno o il più vicino prima
    /// (fine settimana, festivi); se non c'è, il più recente.
    pub fn cambio_riferimento(&self, valuta: &str, giorno: Data) -> Result<Option<(f64, Data, String)>, String> {
        let v = valuta.trim().to_uppercase();
        let r = self
            .db
            .query_row(
                "SELECT euro, giorno, fonte FROM cambi_riferimento WHERE valuta=?1 AND giorno<=?2
                 ORDER BY giorno DESC LIMIT 1",
                params![v.as_str(), giorno.to_string()],
            )?
            .or(self.db.query_row(
                "SELECT euro, giorno, fonte FROM cambi_riferimento WHERE valuta=?1 ORDER BY giorno DESC LIMIT 1",
                params![v.as_str()],
            )?);
        Ok(r.map(|r| (r[0].as_f64(), data(&r, 1), s(&r, 2))))
    }

    /// Cambio da proporre per una spesa: quello ufficiale del giorno (scaricato),
    /// altrimenti l'ultimo usato per quella valuta, altrimenti quello indicativo.
    /// `None` per l'euro.
    pub fn cambio_proposto(&self, valuta: &str, giorno: Data) -> Result<Option<(f64, OrigineCambio)>, String> {
        if valuta.trim().eq_ignore_ascii_case("EUR") {
            return Ok(None);
        }
        // prima il cambio ufficiale scaricato (BCE, NBRB…) di quel giorno o del
        // giorno lavorativo prima; l'ultimo usato solo se non c'è
        if let Some((c, g, f)) = self.cambio_riferimento(valuta, giorno)? {
            return Ok(Some((c, OrigineCambio::Riferimento { giorno: g, fonte: f })));
        }
        if let Some(c) = self.ultimo_cambio(valuta)? {
            return Ok(Some((c, OrigineCambio::UltimoUsato)));
        }
        Ok(indicativo(valuta).map(|c| (c, OrigineCambio::Indicativo)))
    }

    /// Ultimo giorno di cui ci sono cambi scaricati.
    pub fn ultimo_aggiornamento_cambi(&self) -> Result<Option<Data>, String> {
        Ok(self
            .db
            .query_row("SELECT MAX(giorno) FROM cambi_riferimento", &[])?
            .and_then(|r| Data::parse(&r[0].as_string())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposta() {
        let a = Archivio::memoria().unwrap();
        let g = Data::new(2026, 12, 7).unwrap();
        assert_eq!(a.cambio_proposto("EUR", g).unwrap(), None);
        assert_eq!(a.cambio_proposto("BYN", g).unwrap(), Some((0.27, OrigineCambio::Indicativo)));
        a.salva_cambi(&[
            Cambio { valuta: "BYN".into(), giorno: Data::new(2026, 12, 5).unwrap(), euro: 0.29, fonte: "NBRB" },
            Cambio { valuta: "BYN".into(), giorno: Data::new(2026, 12, 8).unwrap(), euro: 0.30, fonte: "NBRB" },
        ])
        .unwrap();
        // lunedì 7: vale quello di sabato 5
        let (c, o) = a.cambio_proposto("byn", g).unwrap().unwrap();
        assert_eq!(c, 0.29);
        assert!(matches!(o, OrigineCambio::Riferimento { .. }));
        assert_eq!(a.ultimo_aggiornamento_cambi().unwrap(), Data::new(2026, 12, 8));
    }
}
