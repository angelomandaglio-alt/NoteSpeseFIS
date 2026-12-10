//! **Commesse del server** (master): uguali per tutti i tecnici. Le creano,
//! attivano e disattivano Responsabili e Amministrazione; a PC e telefono
//! arrivano con la sincronizzazione, come record della tabella `commesse`
//! con `server=1` (lì non si cambiano). Le commesse provvisorie create dai
//! tecnici compaiono come «proposte»: una persona le collega a una del
//! server (mai in automatico) o ne crea una da loro.

use notespese_core::data::adesso_utc;
use notespese_core::modelli::chiave_commessa;
use notespese_core::params;
use notespese_core::sincro::Record;
use notespese_core::sqlite::{Db, Value};

use crate::archivio::ArchivioServer;

#[derive(Debug, Clone, Default)]
pub struct Master {
    pub uuid: String,
    pub numero: String,
    pub cliente: String,
    pub luogo: String,
    pub paese: String,
    pub attiva: bool,
}

/// Commessa provvisoria di un tecnico (dal suo PC o telefono).
#[derive(Debug, Clone, Default)]
pub struct Proposta {
    pub utente: String,
    pub nome_utente: String,
    pub uuid: String,
    pub numero: String,
    pub cliente: String,
    pub luogo: String,
    pub paese: String,
    pub trasferte: usize,
    /// Commessa del server con lo stesso numero ripulito.
    pub simile: Option<Master>,
}

fn s(r: &[Value], i: usize) -> String {
    r[i].as_string()
}

/// Record della commessa del server per i dispositivi.
fn record_master(m: &Master, quando: &str) -> Record {
    let t = |x: &str| Value::Text(x.to_string());
    Record {
        tabella: "commesse".into(),
        uuid: m.uuid.clone(),
        modificato: quando.to_string(),
        campi: vec![
            ("uuid".into(), t(&m.uuid)),
            ("numero".into(), t(&m.numero)),
            ("cliente".into(), t(&m.cliente)),
            ("luogo".into(), t(&m.luogo)),
            ("paese".into(), t(&m.paese)),
            ("stato".into(), t(if m.attiva { "aperta" } else { "chiusa" })),
            ("note".into(), t("")),
            ("server".into(), Value::Int(1)),
            ("creato".into(), t(quando)),
            ("modificato".into(), t(quando)),
            ("autore".into(), t("server")),
            ("dispositivo".into(), t("server")),
            ("cancellato".into(), Value::Int(0)),
        ],
    }
}

/// Scrive un record nei dati di un utente (con una versione nuova).
fn scrivi_record(d: &Db, utente: &str, r: &Record) -> Result<(), String> {
    let versione = d.value("SELECT COALESCE(MAX(versione),0) FROM record", &[])?.as_i64() + 1;
    d.exec(
        "INSERT OR REPLACE INTO record(utente,tabella,uuid,modificato,dispositivo,dati,versione) VALUES(?1,?2,?3,?4,'server',?5,?6)",
        params![utente, &r.tabella, &r.uuid, &r.modificato, &r.codifica(), versione],
    )?;
    Ok(())
}

impl ArchivioServer {
    pub(crate) fn crea_tabella_commesse(&self) -> Result<(), String> {
        self.db.batch(
            "CREATE TABLE IF NOT EXISTS commesse_master (
                uuid TEXT PRIMARY KEY,
                numero TEXT NOT NULL,
                cliente TEXT NOT NULL DEFAULT '',
                luogo TEXT NOT NULL DEFAULT '',
                paese TEXT NOT NULL DEFAULT '',
                attiva INTEGER NOT NULL DEFAULT 1,
                modificata TEXT NOT NULL DEFAULT '');",
        )
    }

    pub fn commesse_master(&self) -> Result<Vec<Master>, String> {
        Ok(self
            .db
            .query("SELECT uuid,numero,cliente,luogo,paese,attiva FROM commesse_master ORDER BY attiva DESC, numero DESC", &[])?
            .iter()
            .map(|r| Master { uuid: s(r, 0), numero: s(r, 1), cliente: s(r, 2), luogo: s(r, 3), paese: s(r, 4), attiva: r[5].as_i64() != 0 })
            .collect())
    }

    /// La commessa del server a tutti gli utenti (anche quelli nuovi dopo).
    fn propaga(&self, d: &Db, m: &Master) -> Result<(), String> {
        let quando = adesso_utc();
        let r = record_master(m, &quando);
        for u in d.query("SELECT uuid FROM utenti", &[])? {
            scrivi_record(d, &s(&u, 0), &r)?;
        }
        Ok(())
    }

    /// Utente nuovo: riceve tutte le commesse del server.
    pub fn commesse_a_utente(&self, utente: &str) -> Result<(), String> {
        let quando = adesso_utc();
        for m in self.commesse_master()? {
            scrivi_record(&self.db, utente, &record_master(&m, &quando))?;
        }
        Ok(())
    }

    /// Nuova commessa del server (attiva). Niente doppioni sul numero ripulito.
    pub fn nuova_commessa(&self, numero: &str, cliente: &str, luogo: &str, paese: &str) -> Result<Master, String> {
        let k = chiave_commessa(numero);
        if k.is_empty() {
            return Err("scrivi il numero della commessa".into());
        }
        if let Some(c) = self.commesse_master()?.into_iter().find(|c| chiave_commessa(&c.numero) == k) {
            return Err(format!("c'è già la commessa {} – {}: non se ne possono avere due con lo stesso numero", c.numero, c.cliente));
        }
        let m = Master {
            uuid: notespese_core::id::nuovo(),
            numero: k,
            cliente: cliente.trim().to_string(),
            luogo: luogo.trim().to_string(),
            paese: paese.trim().to_uppercase(),
            attiva: true,
        };
        self.db.transaction(|d| {
            d.exec(
                "INSERT INTO commesse_master(uuid,numero,cliente,luogo,paese,attiva,modificata) VALUES(?1,?2,?3,?4,?5,1,?6)",
                params![&m.uuid, &m.numero, &m.cliente, &m.luogo, &m.paese, &adesso_utc()],
            )?;
            self.propaga(d, &m)
        })?;
        Ok(m)
    }

    /// Attiva o disattiva (solo dal server): le disattivate non si scelgono più.
    pub fn attiva_commessa(&self, uuid: &str, attiva: bool) -> Result<Master, String> {
        let mut m = self.commesse_master()?.into_iter().find(|c| c.uuid == uuid).ok_or("commessa non trovata")?;
        m.attiva = attiva;
        self.db.transaction(|d| {
            d.exec("UPDATE commesse_master SET attiva=?2, modificata=?3 WHERE uuid=?1", params![uuid, attiva, &adesso_utc()])?;
            self.propaga(d, &m)
        })?;
        Ok(m)
    }

    /// Record (vivi) di una tabella di un utente.
    fn record_di(&self, utente: &str, tabella: &str) -> Result<Vec<Record>, String> {
        Ok(self
            .db
            .query("SELECT dati FROM record WHERE utente=?1 AND tabella=?2", params![utente, tabella])?
            .iter()
            .filter_map(|r| Record::decodifica(&s(r, 0)))
            .filter(|r| r.testo("cancellato") != "1")
            .collect())
    }

    /// Commesse provvisorie dei tecnici (da collegare), con la simile del server.
    pub fn proposte(&self) -> Result<Vec<Proposta>, String> {
        let master = self.commesse_master()?;
        let mut v = Vec::new();
        for u in self.utenti()? {
            let trasferte = self.record_di(&u.uuid, "trasferte")?;
            for c in self.record_di(&u.uuid, "commesse")? {
                if c.testo("server") == "1" {
                    continue;
                }
                let numero = c.testo("numero");
                v.push(Proposta {
                    utente: u.uuid.clone(),
                    nome_utente: u.nome.clone(),
                    uuid: c.uuid.clone(),
                    cliente: c.testo("cliente"),
                    luogo: c.testo("luogo"),
                    paese: c.testo("paese"),
                    trasferte: trasferte.iter().filter(|t| t.testo("commessa") == c.uuid).count(),
                    simile: master.iter().find(|m| chiave_commessa(&m.numero) == chiave_commessa(&numero)).cloned(),
                    numero,
                });
            }
        }
        Ok(v)
    }

    /// Chi usa la commessa del server: «Angelo Mandaglio · 3 trasferte».
    pub fn uso_commessa(&self, master: &str) -> Result<String, String> {
        let mut parti = Vec::new();
        for u in self.utenti()? {
            let n = self.record_di(&u.uuid, "trasferte")?.iter().filter(|t| t.testo("commessa") == master).count();
            if n > 0 {
                parti.push(format!("{} · {}", u.nome, if n == 1 { "1 trasferta".to_string() } else { format!("{n} trasferte") }));
            }
        }
        Ok(if parti.is_empty() { "nessuna trasferta".into() } else { parti.join(" — ") })
    }

    /// Collega la commessa provvisoria di un tecnico a una del server: le sue
    /// trasferte passano lì, la provvisoria sparisce (anche dai suoi
    /// dispositivi alla prossima sincronizzazione). Ritorna quante trasferte.
    pub fn collega_commessa(&self, utente: &str, provvisoria: &str, master: &str) -> Result<usize, String> {
        if !self.commesse_master()?.iter().any(|m| m.uuid == master) {
            return Err("commessa del server non trovata".into());
        }
        let p = self.record_di(utente, "commesse")?.into_iter().find(|c| c.uuid == provvisoria).ok_or("commessa proposta non trovata")?;
        let quando = adesso_utc();
        self.db.transaction(|d| {
            let mut n = 0;
            for mut t in self.record_di(utente, "trasferte")?.into_iter().filter(|t| t.testo("commessa") == provvisoria) {
                for (k, v) in t.campi.iter_mut() {
                    if k == "commessa" {
                        *v = Value::Text(master.to_string());
                    }
                    if k == "modificato" {
                        *v = Value::Text(quando.clone());
                    }
                }
                t.modificato = quando.clone();
                scrivi_record(d, utente, &t)?;
                n += 1;
            }
            let mut p = p.clone();
            for (k, v) in p.campi.iter_mut() {
                if k == "cancellato" {
                    *v = Value::Int(1);
                }
                if k == "modificato" {
                    *v = Value::Text(quando.clone());
                }
            }
            p.modificato = quando.clone();
            scrivi_record(d, utente, &p)?;
            Ok(n)
        })
    }

    /// Crea la commessa del server dalla proposta di un tecnico e la collega.
    pub fn commessa_da_proposta(&self, utente: &str, provvisoria: &str) -> Result<Master, String> {
        let p = self.proposte()?.into_iter().find(|p| p.utente == utente && p.uuid == provvisoria).ok_or("commessa proposta non trovata")?;
        // il cliente sul PC è una voce dell'elenco: si prende il suo nome
        let cliente = self
            .record_di(utente, "voci")?
            .into_iter()
            .find(|v| v.uuid == p.cliente)
            .map(|v| v.testo("nome"))
            .unwrap_or(p.cliente.clone());
        let m = self.nuova_commessa(&p.numero, &cliente, &p.luogo, &p.paese)?;
        self.collega_commessa(utente, provvisoria, &m.uuid)?;
        Ok(m)
    }
}
