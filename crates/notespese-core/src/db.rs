//! [`Archivio`]: il database locale `notespese.db` (SQLite).
//!
//! Pensato da subito per la sincronizzazione con il server aziendale (fase 2):
//!
//! * ogni record ha un **UUID** come chiave;
//! * su ogni record: data di creazione e di modifica, autore, dispositivo;
//! * **cancellazione logica** (`cancellato = 1`): il record resta, così la
//!   cancellazione arriva anche al server e agli altri dispositivi;
//! * **registro delle modifiche** (`registro_modifiche`): la coda di quello
//!   che è cambiato e non è ancora stato inviato;
//! * transazioni annidabili (vedi [`crate::sqlite::Db::transaction`]).
//!
//! Le voci delle tabelle di riferimento si collegano con l'UUID: rinominare
//! una voce la rinomina ovunque; cancellarla pulisce tutti i riferimenti.

//!
//! Una classe sola (`Archivio`), divisa in un file per argomento:
//!
//! | File            | Cosa contiene                                          |
//! |-----------------|--------------------------------------------------------|
//! | `db.rs`         | apertura, metadati, registro, scrittura e cancellazione |
//! | `schema.rs`     | tabelle del database e versione dello schema           |
//! | `semi.rs`       | valori iniziali (categorie, valute, paesi…)            |
//! | `voci.rs`       | voci delle tabelle di riferimento (ordine, cancellazione) |
//! | `riferimenti.rs`| paesi, valute, festivi, regole del contratto           |
//! | `commesse.rs`   | commesse e trasferte                                   |
//! | `spese.rs`      | spese e loro totali                                    |
//! | `ore.rs`        | foglio ore (blocchi, giorni, ore calcolate)            |
//! | `assenze.rs`    | ferie e permessi                                       |
//! | `giustificativi.rs` | foto degli scontrini allegate alle spese           |
//! | `sincro.rs`     | record da inviare e ricevuti, foto (sincronizzazione)  |
//! | `server.rs`     | indirizzo del server e stato delle note inviate        |
//! | `banca.rs`      | movimenti della carta aziendale e abbinamento alle spese |

use std::path::{Path, PathBuf};

pub(crate) use crate::calendario::{Calendario, FestivoAggiunto};
pub(crate) use crate::data::{adesso_utc, Data};
pub(crate) use crate::fuso::{Fuso, OraLegale};
pub(crate) use crate::id;
pub(crate) use crate::modelli::*;
pub(crate) use crate::ore::{Regole, TipoBlocco};
pub(crate) use crate::params;
pub(crate) use crate::sqlite::{Db, Row, Value};

mod assenze;
mod banca;
mod cambi;
mod carte;
mod chilometri;
mod commesse;
mod giustificativi;
pub use cambi::OrigineCambio;
pub use giustificativi::StatoFile;
pub use pulizia::Pulizia;
pub use server::{NotaServer, SERVER_PREDEFINITO};
mod ore;
mod pulizia;
mod riferimenti;
mod schema;
mod semi;
mod server;
mod sincro;
mod spese;
mod utente;
mod voci;
mod wallet;
pub use wallet::PagamentoInAttesa;

/// Versione dello schema (PRAGMA user_version).
pub(crate) const VERSIONE_SCHEMA: i64 = 14;

/// Colonne comuni a tutte le tabelle di dati.
pub(crate) const META: &str = "creato TEXT NOT NULL DEFAULT '',
    modificato TEXT NOT NULL DEFAULT '',
    autore TEXT NOT NULL DEFAULT '',
    dispositivo TEXT NOT NULL DEFAULT '',
    cancellato INTEGER NOT NULL DEFAULT 0";

/// Il database dell'app.
pub struct Archivio {
    pub db: Db,
    /// Chi scrive (nome o UUID della persona), salvato su ogni record.
    pub autore: String,
    /// Identificativo di questo dispositivo (creato la prima volta).
    pub dispositivo: String,
    /// Cartella dei dati (quella del database): qui vanno i giustificativi.
    pub cartella: PathBuf,
}

pub(crate) fn s(r: &Row, i: usize) -> String {
    r[i].as_string()
}

pub(crate) fn data(r: &Row, i: usize) -> Data {
    Data::parse(&r[i].as_string()).unwrap_or(Data {
        anno: 1970,
        mese: 1,
        giorno: 1,
    })
}

impl Archivio {
    /// Apre (o crea) il database.
    pub fn apri(percorso: &Path) -> Result<Archivio, String> {
        let mut a = Self::da_db(Db::open(percorso)?)?;
        a.cartella = percorso.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok(a)
    }

    /// Database in memoria (prove).
    pub fn memoria() -> Result<Archivio, String> {
        let mut a = Self::da_db(Db::memory()?)?;
        a.cartella = std::env::temp_dir().join(format!("notespese-prova-{}", id::nuovo()));
        Ok(a)
    }

    fn da_db(db: Db) -> Result<Archivio, String> {
        db.batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let mut a = Archivio {
            db,
            autore: String::new(),
            dispositivo: String::new(),
            cartella: PathBuf::new(),
        };
        a.crea_schema()?;
        a.dispositivo = match a.impostazione("dispositivo")? {
            Some(d) if !d.is_empty() => d,
            _ => {
                let d = id::nuovo();
                a.imposta("dispositivo", &d)?;
                d
            }
        };
        a.semina()?;
        Ok(a)
    }

    /// Usa l'identificativo fisso dell'apparecchio (vedi `id::da_apparecchio`),
    /// solo finché questo archivio non è attivato: un dispositivo già attivato
    /// tiene il suo, se no il server non lo riconoscerebbe più.
    pub fn usa_apparecchio(&mut self, identificativo: &str) -> Result<(), String> {
        if identificativo.trim().is_empty() || self.utente_dal_server()? {
            return Ok(());
        }
        let d = id::da_apparecchio(identificativo);
        if d != self.dispositivo {
            self.imposta("dispositivo", &d)?;
            self.dispositivo = d;
        }
        Ok(())
    }

    pub(crate) fn conta(&self, tabella: &str) -> Result<i64, String> {
        Ok(self
            .db
            .value(&format!("SELECT COUNT(*) FROM {tabella} WHERE cancellato = 0"), &[])?
            .as_i64())
    }

    // ------------------------------------------------------------------
    // metadati, registro, impostazioni
    // ------------------------------------------------------------------

    pub(crate) fn meta(&self) -> (String, String, String) {
        (adesso_utc(), self.autore.clone(), self.dispositivo.clone())
    }

    /// Mette una modifica nella coda da inviare al server.
    pub(crate) fn registra(&self, tabella: &str, chiave: &str, operazione: &str) -> Result<(), String> {
        self.db.exec(
            "INSERT INTO registro_modifiche(tabella,chiave,operazione,quando) VALUES(?1,?2,?3,?4)",
            params![tabella, chiave, operazione, adesso_utc()],
        )?;
        Ok(())
    }

    /// Modifiche non ancora inviate al server.
    pub fn modifiche_da_inviare(&self) -> Result<i64, String> {
        Ok(self
            .db
            .value("SELECT COUNT(*) FROM registro_modifiche WHERE inviato = 0", &[])?
            .as_i64())
    }

    pub fn impostazione(&self, chiave: &str) -> Result<Option<String>, String> {
        Ok(self
            .db
            .query_row("SELECT valore FROM impostazioni WHERE chiave=?1", params![chiave])?
            .map(|r| s(&r, 0)))
    }

    pub fn imposta(&self, chiave: &str, valore: &str) -> Result<(), String> {
        self.db.exec(
            "INSERT INTO impostazioni(chiave,valore) VALUES(?1,?2)
             ON CONFLICT(chiave) DO UPDATE SET valore=excluded.valore",
            params![chiave, valore],
        )?;
        Ok(())
    }

    /// Scrive un record: nuovo se `uuid` è vuoto (lo crea), altrimenti
    /// aggiorna. `campi` sono le colonne (senza uuid e metadati).
    pub(crate) fn scrivi(
        &self,
        tabella: &str,
        uuid: &mut String,
        campi: &[(&str, Value)],
    ) -> Result<(), String> {
        let (adesso, autore, disp) = self.meta();
        let nuovo = uuid.is_empty();
        if nuovo {
            *uuid = id::nuovo();
            let nomi: Vec<&str> = campi.iter().map(|c| c.0).collect();
            let segni: Vec<String> = (0..campi.len()).map(|i| format!("?{}", i + 6)).collect();
            let sql = format!(
                "INSERT INTO {tabella}(uuid,creato,modificato,autore,dispositivo,{}) VALUES(?1,?2,?3,?4,?5,{})",
                nomi.join(","),
                segni.join(",")
            );
            let mut p: Vec<Value> = vec![
                uuid.clone().into(),
                adesso.clone().into(),
                adesso.into(),
                autore.into(),
                disp.into(),
            ];
            p.extend(campi.iter().map(|c| c.1.clone()));
            self.db.exec(&sql, &p)?;
        } else {
            let set: Vec<String> = campi
                .iter()
                .enumerate()
                .map(|(i, c)| format!("{}=?{}", c.0, i + 5))
                .collect();
            let sql = format!(
                "UPDATE {tabella} SET modificato=?2, autore=?3, dispositivo=?4, {} WHERE uuid=?1",
                set.join(",")
            );
            let mut p: Vec<Value> = vec![uuid.clone().into(), adesso.into(), autore.into(), disp.into()];
            p.extend(campi.iter().map(|c| c.1.clone()));
            if self.db.exec(&sql, &p)? == 0 {
                return Err(format!("{tabella}: record {uuid} non trovato"));
            }
        }
        self.registra(tabella, uuid, if nuovo { "inserito" } else { "modificato" })
    }

    /// Cancellazione logica di un record.
    pub(crate) fn cancella(&self, tabella: &str, uuid: &str) -> Result<(), String> {
        let (adesso, autore, disp) = self.meta();
        self.db.exec(
            &format!(
                "UPDATE {tabella} SET cancellato=1, modificato=?2, autore=?3, dispositivo=?4 WHERE uuid=?1"
            ),
            params![uuid, adesso, autore, disp],
        )?;
        self.registra(tabella, uuid, "cancellato")
    }

    /// Cancella tutti i record di `tabella` con `colonna = valore`.
    pub(crate) fn cancella_dove(&self, tabella: &str, colonna: &str, valore: &str) -> Result<Vec<String>, String> {
        let uuid: Vec<String> = self
            .db
            .query(
                &format!("SELECT uuid FROM {tabella} WHERE {colonna}=?1 AND cancellato=0"),
                params![valore],
            )?
            .iter()
            .map(|r| s(r, 0))
            .collect();
        for u in &uuid {
            self.cancella(tabella, u)?;
        }
        Ok(uuid)
    }

}
