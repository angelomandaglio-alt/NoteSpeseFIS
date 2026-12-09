//! **Carte aziendali** dell'utente: si conoscono solo le ultime 4 cifre.
//! Servono a capire da sole se una spesa è pagata con la carta aziendale
//! (ricevuta del POS, estratto conto, pagamento contactless) o è privata.

use super::*;
use crate::modelli::{CartaAziendale, Pagamento};

impl Archivio {
    pub fn carte(&self) -> Result<Vec<CartaAziendale>, String> {
        Ok(self
            .db
            .query("SELECT uuid,persona,intestatario,ultime4 FROM carte WHERE cancellato=0 ORDER BY ultime4", &[])?
            .iter()
            .map(|r| CartaAziendale { uuid: s(r, 0), persona: s(r, 1), intestatario: s(r, 2), ultime4: s(r, 3) })
            .collect())
    }

    /// Salva una carta (ultime 4 cifre, senza doppioni).
    pub fn salva_carta(&self, c: &mut CartaAziendale) -> Result<(), String> {
        let cifre: String = c.ultime4.chars().filter(|x| x.is_ascii_digit()).collect();
        if cifre.len() != 4 {
            return Err("scrivi le ultime 4 cifre della carta (es. 8782)".into());
        }
        if self.carte()?.iter().any(|x| x.ultime4 == cifre && x.uuid != c.uuid) {
            return Err(format!("la carta …{cifre} c'è già"));
        }
        if c.persona.is_empty() {
            if let Some(u) = self.utente()? {
                c.persona = u.uuid;
            }
        }
        c.ultime4 = cifre;
        self.scrivi(
            "carte",
            &mut c.uuid,
            &[
                ("persona", c.persona.as_str().into()),
                ("intestatario", c.intestatario.trim().into()),
                ("ultime4", c.ultime4.as_str().into()),
            ],
        )
    }

    pub fn elimina_carta(&self, uuid: &str) -> Result<(), String> {
        self.cancella("carte", uuid)
    }

    /// Aggiunge la carta se non c'è già (dall'estratto conto: «4830 **** **** 8782»).
    /// Ritorna true se l'ha aggiunta.
    pub fn ricorda_carta(&self, numero: &str, intestatario: &str) -> Result<bool, String> {
        let Some(cifre) = crate::lettura::ultime_cifre_carta(numero) else { return Ok(false) };
        if self.carte()?.iter().any(|x| x.ultime4 == cifre) {
            return Ok(false);
        }
        self.salva_carta(&mut CartaAziendale { intestatario: intestatario.to_string(), ultime4: cifre, ..Default::default() })?;
        Ok(true)
    }

    /// Pagamento dalle cifre lette: carta aziendale se sono di una delle
    /// carte, altrimenti la carta personale (finanze private). `None` se non
    /// è segnata nessuna carta aziendale (non si può sapere).
    pub fn pagamento_dalla_carta(&self, ultime4: &str) -> Result<Option<Pagamento>, String> {
        let carte = self.carte()?;
        if carte.is_empty() {
            return Ok(None);
        }
        Ok(Some(if carte.iter().any(|c| c.ultime4 == ultime4) { Pagamento::CartaAziendale } else { Pagamento::FinanzePrivate }))
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn carta_aziendale_o_privata() {
        let a = Archivio::memoria().unwrap();
        assert_eq!(a.pagamento_dalla_carta("8782").unwrap(), None);
        assert!(a.ricorda_carta("4830 **** **** 8782", "MANDAGLIO ANGELO").unwrap());
        assert!(!a.ricorda_carta("4830 **** **** 8782", "MANDAGLIO ANGELO").unwrap());
        assert_eq!(a.pagamento_dalla_carta("8782").unwrap(), Some(Pagamento::CartaAziendale));
        assert_eq!(a.pagamento_dalla_carta("6828").unwrap(), Some(Pagamento::FinanzePrivate));
        assert!(a.salva_carta(&mut CartaAziendale { ultime4: "12".into(), ..Default::default() }).is_err());
        assert!(a.salva_carta(&mut CartaAziendale { ultime4: "8782".into(), ..Default::default() }).is_err());
        let u = a.carte().unwrap()[0].uuid.clone();
        a.elimina_carta(&u).unwrap();
        assert!(a.carte().unwrap().is_empty());
    }
}
