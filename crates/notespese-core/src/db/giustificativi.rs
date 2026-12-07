//! Giustificativi: le foto degli scontrini e delle ricevute allegate alle spese.
//!
//! * Il file si **copia** nella cartella dei dati
//!   (`giustificativi/<anno>/<uuid>.<estensione>`): l'originale scelto
//!   dall'utente può anche sparire.
//! * Si salva l'**impronta** SHA-256 del file: la stessa foto non si allega
//!   due volte, e si può sempre provare che il file non è cambiato.
//! * L'orientamento EXIF del telefono si legge subito (foto dritte); si può
//!   poi girare a mano.
//! * La cancellazione è logica, come per gli altri record: il file resta.

use super::*;
use crate::immagine::{orientamento_exif, Formato};
use crate::impronta::impronta;

/// Esito della verifica di un giustificativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatoFile {
    /// Il file c'è ed è quello allegato.
    Integro,
    /// Il file c'è ma è stato cambiato dopo l'allegato.
    Modificato,
    Mancante,
}

const COLONNE: &str = "uuid,spesa,tipo,file,impronta,testo,da_inviare,rotazione,nome_originale,qr";

fn giustificativo(r: &Row) -> Giustificativo {
    Giustificativo {
        uuid: s(r, 0),
        spesa: s(r, 1),
        tipo: TipoGiustificativo::da_codice(&s(r, 2)),
        file: s(r, 3),
        impronta: s(r, 4),
        testo: s(r, 5),
        da_inviare: r[6].as_i64() != 0,
        rotazione: (r[7].as_i64().rem_euclid(4)) as u8,
        nome_originale: s(r, 8),
        qr: s(r, 9),
    }
}

impl Archivio {
    // ------------------------------------------------------------------
    // giustificativi
    // ------------------------------------------------------------------

    /// Allega alla spesa il file `percorso` (PNG o JPEG).
    pub fn allega_file(
        &self,
        spesa: &str,
        percorso: &Path,
        tipo: TipoGiustificativo,
    ) -> Result<Giustificativo, String> {
        let dati = std::fs::read(percorso).map_err(|e| format!("{}: {e}", percorso.display()))?;
        let nome = percorso
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        self.allega(spesa, &dati, &nome, tipo)
    }

    /// Allega alla spesa un'immagine già letta.
    pub fn allega(
        &self,
        spesa: &str,
        dati: &[u8],
        nome_originale: &str,
        tipo: TipoGiustificativo,
    ) -> Result<Giustificativo, String> {
        let formato = Formato::di(dati);
        if formato == Formato::Sconosciuto {
            return Err(format!("{nome_originale}: servono foto JPEG o PNG"));
        }
        let sp = self
            .db
            .query_row("SELECT data FROM spese WHERE uuid=?1 AND cancellato=0", params![spesa])?
            .ok_or("salva prima la spesa")?;
        let anno = s(&sp, 0).get(0..4).unwrap_or("0000").to_string();
        let imp = impronta(dati);
        if let Some(r) = self.db.query_row(
            "SELECT s.data, s.esercente FROM giustificativi g JOIN spese s ON s.uuid = g.spesa
             WHERE g.impronta=?1 AND g.cancellato=0 AND s.cancellato=0 LIMIT 1",
            params![imp.as_str()],
        )? {
            let quando = Data::parse(&s(&r, 0)).map(|d| d.formato_it()).unwrap_or_default();
            let chi = s(&r, 1);
            return Err(format!(
                "{nome_originale}: questa foto è già allegata alla spesa del {quando}{}",
                if chi.is_empty() { String::new() } else { format!(" ({chi})") }
            ));
        }
        let mut g = Giustificativo {
            spesa: spesa.to_string(),
            tipo,
            impronta: imp,
            da_inviare: true,
            rotazione: if formato == Formato::Jpeg { orientamento_exif(dati) } else { 0 },
            nome_originale: nome_originale.to_string(),
            ..Default::default()
        };
        let uuid = id::nuovo();
        g.file = format!("giustificativi/{anno}/{uuid}.{}", formato.estensione());
        let dest = self.cartella.join(&g.file);
        if let Some(c) = dest.parent() {
            std::fs::create_dir_all(c).map_err(|e| format!("{}: {e}", c.display()))?;
        }
        std::fs::write(&dest, dati).map_err(|e| format!("{}: {e}", dest.display()))?;
        g.uuid = uuid;
        let r = self.db.transaction(|_| {
            // il record nasce con l'UUID già scelto (è anche il nome del file)
            let (adesso, autore, disp) = self.meta();
            self.db.exec(
                &format!(
                    "INSERT INTO giustificativi({COLONNE},creato,modificato,autore,dispositivo)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11,?12,?13)"
                ),
                params![
                    g.uuid.as_str(),
                    g.spesa.as_str(),
                    g.tipo.codice(),
                    g.file.as_str(),
                    g.impronta.as_str(),
                    g.testo.as_str(),
                    g.da_inviare,
                    g.rotazione as i64,
                    g.nome_originale.as_str(),
                    g.qr.as_str(),
                    adesso,
                    autore,
                    disp
                ],
            )?;
            self.registra("giustificativi", &g.uuid, "inserito")
        });
        if let Err(e) = r {
            let _ = std::fs::remove_file(&dest);
            return Err(e);
        }
        Ok(g)
    }

    /// Giustificativi di una spesa, nell'ordine in cui sono stati allegati.
    pub fn giustificativi(&self, spesa: &str) -> Result<Vec<Giustificativo>, String> {
        Ok(self
            .db
            .query(
                &format!(
                    "SELECT {COLONNE} FROM giustificativi WHERE spesa=?1 AND cancellato=0
                     ORDER BY creato, rowid"
                ),
                params![spesa],
            )?
            .iter()
            .map(giustificativo)
            .collect())
    }

    /// Quanti giustificativi ha ogni spesa della trasferta (uuid spesa → numero).
    pub fn conta_giustificativi(
        &self,
        trasferta: &str,
    ) -> Result<std::collections::HashMap<String, usize>, String> {
        Ok(self
            .db
            .query(
                "SELECT g.spesa, COUNT(*) FROM giustificativi g JOIN spese s ON s.uuid = g.spesa
                 WHERE s.trasferta=?1 AND g.cancellato=0 AND s.cancellato=0 GROUP BY g.spesa",
                params![trasferta],
            )?
            .iter()
            .map(|r| (s(r, 0), r[1].as_i64().max(0) as usize))
            .collect())
    }

    /// Salva tipo, "da inviare", rotazione, testo letto e QR.
    pub fn salva_giustificativo(&self, g: &mut Giustificativo) -> Result<(), String> {
        if g.uuid.is_empty() {
            return Err("giustificativo non ancora allegato".into());
        }
        self.scrivi(
            "giustificativi",
            &mut g.uuid,
            &[
                ("tipo", g.tipo.codice().into()),
                ("da_inviare", g.da_inviare.into()),
                ("rotazione", ((g.rotazione % 4) as i64).into()),
                ("testo", g.testo.as_str().into()),
                ("qr", g.qr.as_str().into()),
            ],
        )
    }

    pub fn elimina_giustificativo(&self, uuid: &str) -> Result<(), String> {
        self.cancella("giustificativi", uuid)
    }

    /// Percorso completo del file.
    pub fn percorso_giustificativo(&self, g: &Giustificativo) -> PathBuf {
        self.cartella.join(&g.file)
    }

    /// Legge il file e controlla l'impronta.
    pub fn leggi_giustificativo(&self, g: &Giustificativo) -> (StatoFile, Option<Vec<u8>>) {
        match std::fs::read(self.percorso_giustificativo(g)) {
            Ok(d) if impronta(&d) == g.impronta => (StatoFile::Integro, Some(d)),
            Ok(d) => (StatoFile::Modificato, Some(d)),
            Err(_) => (StatoFile::Mancante, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::immagine::Immagine;

    fn foto(colore: u8) -> Vec<u8> {
        Immagine {
            larghezza: 4,
            altezza: 6,
            rgba: (0..24).flat_map(|_| [colore, 10, 10, 255]).collect(),
        }
        .png()
    }

    #[test]
    fn allega_controlla_e_cancella() {
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa { numero: "1".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", Data::new(2026, 12, 1).unwrap(), "GB");
        a.salva_trasferta(&mut t).unwrap();
        let mut sp = Spesa::nuova(&t.uuid, Data::new(2026, 12, 1).unwrap());
        sp.importo = 12_500;
        sp.esercente = "Pub".into();
        a.salva_spesa(&mut sp).unwrap();

        assert!(a.allega(&sp.uuid, b"testo", "nota.txt", TipoGiustificativo::Altro).is_err());
        let g1 = a.allega(&sp.uuid, &foto(1), "a.png", TipoGiustificativo::ScontrinoFiscale).unwrap();
        assert!(g1.file.starts_with("giustificativi/2026/"));
        assert!(a.percorso_giustificativo(&g1).exists());
        let mut g2 = a.allega(&sp.uuid, &foto(2), "b.png", TipoGiustificativo::RicevutaCarta).unwrap();
        // la stessa foto non si allega due volte
        let e = a.allega(&sp.uuid, &foto(1), "a copia.png", TipoGiustificativo::Altro).unwrap_err();
        assert!(e.contains("01/12/2026") && e.contains("Pub"), "{e}");

        g2.da_inviare = false;
        g2.rotazione = 5;
        g2.qr = "t=20261201T1230&s=12.50&fn=1".into();
        a.salva_giustificativo(&mut g2).unwrap();
        let tutti = a.giustificativi(&sp.uuid).unwrap();
        assert_eq!(tutti.len(), 2);
        assert_eq!(tutti[0].tipo, TipoGiustificativo::ScontrinoFiscale);
        assert!(!tutti[1].da_inviare);
        assert_eq!(tutti[1].rotazione, 1);
        assert_eq!(tutti[1].qr, "t=20261201T1230&s=12.50&fn=1");
        assert_eq!(a.conta_giustificativi(&t.uuid).unwrap()[&sp.uuid], 2);

        assert_eq!(a.leggi_giustificativo(&g1).0, StatoFile::Integro);
        std::fs::write(a.percorso_giustificativo(&g1), foto(9)).unwrap();
        assert_eq!(a.leggi_giustificativo(&g1).0, StatoFile::Modificato);

        a.elimina_giustificativo(&g1.uuid).unwrap();
        assert_eq!(a.giustificativi(&sp.uuid).unwrap().len(), 1);
        // tolta dalla spesa, la stessa foto si può allegare di nuovo
        a.allega(&sp.uuid, &foto(1), "a.png", TipoGiustificativo::ScontrinoFiscale).unwrap();
        a.elimina_spesa(&sp.uuid).unwrap();
        assert!(a.giustificativi(&sp.uuid).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&a.cartella);
    }
}
