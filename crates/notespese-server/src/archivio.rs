//! Database del server (`notespese-server.db`): note spese ricevute, la loro
//! storia (chi ha approvato, respinto, rimborsato), utenti e dispositivi.

use notespese_core::data::adesso_utc;
use notespese_core::invio::{NotaInviata, RigaKm, RigaNota, StatoNota};
use notespese_core::params;
use notespese_core::sqlite::{Db, Row, Value};

/// Stati di una nota. Approvata dal responsabile diventa «Da rimborsare» se
/// c'è qualcosa da rimborsare (spese in contanti o carta personale, km),
/// altrimenti resta «Approvata» (solo carta aziendale: niente da pagare).
pub const STATI: [&str; 5] = ["Inviata", "Approvata", "Da rimborsare", "Rimborsata", "Respinta"];

/// Una nota come la tiene il server.
#[derive(Debug, Clone, Default)]
pub struct Nota {
    pub n: NotaInviata,
    pub stato: String,
    pub motivo: String,
    /// Prima ricezione e ultimo cambio di stato (UTC).
    pub ricevuta: String,
    pub aggiornata: String,
}

#[derive(Debug, Clone, Default)]
pub struct Utente {
    pub uuid: String,
    pub nome: String,
    /// Tecnico, Responsabile, Amministrazione, Amministratore o un ruolo aggiunto.
    pub ruolo: String,
    pub email: String,
    /// Spento = ha lasciato l'azienda: non entra e i suoi dispositivi sono bloccati.
    pub attivo: bool,
    /// Ha una password per le pagine del server.
    pub ha_password: bool,
    /// La password è quella provvisoria data dall'amministratore: al primo
    /// accesso si cambia.
    pub provvisoria: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Dispositivo {
    pub uuid: String,
    pub utente: String,
    /// PC o Telefono.
    pub tipo: String,
    /// Nome del computer (o modello del telefono).
    pub nome: String,
    pub bloccato: bool,
    pub attivato: String,
    pub ultima_sync: String,
    /// Collegamento sicuro (telefoni): chiave pubblica WireGuard del
    /// telefono, il suo indirizzo nel tunnel e se il peer è già nel WireGuard.
    pub wg_pubblica: String,
    pub wg_ip: String,
    pub wg_aggiunto: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Passaggio {
    pub quando: String,
    pub chi: String,
    pub azione: String,
    pub motivo: String,
}

pub struct ArchivioServer {
    pub db: Db,
    /// File del database (vuoto per quello in memoria delle prove).
    pub percorso: std::path::PathBuf,
}

fn s(r: &Row, i: usize) -> String {
    r[i].as_string()
}

/// Una sessione delle pagine scade dopo 10 ore senza usarle.
const DURATA_SESSIONE: i64 = 10 * 3600;

/// Quanto vale un codice di attivazione: il QR del telefono 30 secondi (si
/// inquadra subito), quello del PC 10 minuti (si ricopia a mano).
fn durata_codice(tipo: &str) -> i64 {
    if tipo == "Telefono" {
        // 30 a schermo più qualche secondo per la rete
        35
    } else {
        600
    }
}

/// Secondi dal 1970 (scadenza dei codici).
fn secondi() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl ArchivioServer {
    pub fn apri(db: Db) -> Result<ArchivioServer, String> {
        db.batch(
            "CREATE TABLE IF NOT EXISTS note (
                trasferta TEXT PRIMARY KEY,
                utente TEXT NOT NULL,
                dipendente TEXT NOT NULL DEFAULT '',
                dispositivo TEXT NOT NULL DEFAULT '',
                commessa TEXT NOT NULL DEFAULT '',
                luogo TEXT NOT NULL DEFAULT '',
                cliente TEXT NOT NULL DEFAULT '',
                paese TEXT NOT NULL DEFAULT '',
                periodo TEXT NOT NULL DEFAULT '',
                stato_commessa TEXT NOT NULL DEFAULT '',
                data_nota TEXT NOT NULL DEFAULT '',
                rimborso INTEGER NOT NULL DEFAULT 0,
                carta INTEGER NOT NULL DEFAULT 0,
                spese TEXT NOT NULL DEFAULT '',
                km TEXT NOT NULL DEFAULT '',
                pdf BLOB,
                stato TEXT NOT NULL DEFAULT 'Inviata',
                motivo TEXT NOT NULL DEFAULT '',
                ricevuta TEXT NOT NULL DEFAULT '',
                aggiornata TEXT NOT NULL DEFAULT '');
            CREATE INDEX IF NOT EXISTS i_note_utente ON note(utente);
            CREATE TABLE IF NOT EXISTS storia (
                trasferta TEXT NOT NULL,
                quando TEXT NOT NULL,
                chi TEXT NOT NULL DEFAULT '',
                azione TEXT NOT NULL,
                motivo TEXT NOT NULL DEFAULT '');
            CREATE INDEX IF NOT EXISTS i_storia ON storia(trasferta, quando);
            CREATE TABLE IF NOT EXISTS utenti (
                uuid TEXT PRIMARY KEY,
                nome TEXT NOT NULL,
                ruolo TEXT NOT NULL DEFAULT 'Tecnico');
            CREATE TABLE IF NOT EXISTS dispositivi (
                uuid TEXT PRIMARY KEY,
                utente TEXT NOT NULL,
                tipo TEXT NOT NULL DEFAULT 'PC',
                bloccato INTEGER NOT NULL DEFAULT 0,
                attivato TEXT NOT NULL DEFAULT '',
                ultima_sync TEXT NOT NULL DEFAULT '');
            -- prima l'amministrazione passava a mano da Approvata a Da rimborsare
            UPDATE note SET stato='Da rimborsare' WHERE stato='Approvata' AND rimborso>0;
            CREATE TABLE IF NOT EXISTS impostazioni (chiave TEXT PRIMARY KEY, valore TEXT NOT NULL DEFAULT '');
            -- dati sincronizzati dei dispositivi, per utente (vince la modifica più recente)
            CREATE TABLE IF NOT EXISTS record (
                utente TEXT NOT NULL,
                tabella TEXT NOT NULL,
                uuid TEXT NOT NULL,
                modificato TEXT NOT NULL DEFAULT '',
                dispositivo TEXT NOT NULL DEFAULT '',
                dati TEXT NOT NULL,
                versione INTEGER NOT NULL,
                PRIMARY KEY (utente, tabella, uuid));
            CREATE INDEX IF NOT EXISTS i_record_versione ON record(utente, versione);
            -- foto dei giustificativi, per impronta
            CREATE TABLE IF NOT EXISTS file (
                utente TEXT NOT NULL,
                impronta TEXT NOT NULL,
                dati BLOB NOT NULL,
                ricevuto TEXT NOT NULL DEFAULT '',
                PRIMARY KEY (utente, impronta));
            CREATE TABLE IF NOT EXISTS codici_attivazione (
                codice TEXT PRIMARY KEY,
                utente TEXT NOT NULL,
                tipo TEXT NOT NULL DEFAULT 'PC',
                scade INTEGER NOT NULL,
                usato INTEGER NOT NULL DEFAULT 0);",
        )?;
        // colonna aggiunta dopo le prime prove
        let ha_nome = db.query("PRAGMA table_info(dispositivi)", &[])?.iter().any(|r| r[1].as_string() == "nome");
        if !ha_nome {
            db.batch("ALTER TABLE dispositivi ADD COLUMN nome TEXT NOT NULL DEFAULT ''")?;
        }
        let colonne_utenti: Vec<String> = db.query("PRAGMA table_info(utenti)", &[])?.iter().map(|r| r[1].as_string()).collect();
        if !colonne_utenti.iter().any(|c| c == "email") {
            db.batch("ALTER TABLE utenti ADD COLUMN email TEXT NOT NULL DEFAULT ''")?;
        }
        if !colonne_utenti.iter().any(|c| c == "attivo") {
            db.batch("ALTER TABLE utenti ADD COLUMN attivo INTEGER NOT NULL DEFAULT 1")?;
        }
        // password delle pagine (solo l'impronta) e sessioni del browser
        if !colonne_utenti.iter().any(|c| c == "password") {
            db.batch("ALTER TABLE utenti ADD COLUMN password TEXT NOT NULL DEFAULT ''; ALTER TABLE utenti ADD COLUMN provvisoria INTEGER NOT NULL DEFAULT 0")?;
        }
        // qualifica per i clienti (Supervisor, Technician…): va nell'Excel delle ore
        if !colonne_utenti.iter().any(|c| c == "qualifica") {
            db.batch("ALTER TABLE utenti ADD COLUMN qualifica TEXT NOT NULL DEFAULT ''")?;
        }
        db.batch("CREATE TABLE IF NOT EXISTS sessioni (gettone TEXT PRIMARY KEY, utente TEXT NOT NULL, scade INTEGER NOT NULL)")?;
        // collegamento sicuro dei telefoni (WireGuard)
        let colonne_disp: Vec<String> = db.query("PRAGMA table_info(dispositivi)", &[])?.iter().map(|r| r[1].as_string()).collect();
        if !colonne_disp.iter().any(|c| c == "wg_pubblica") {
            db.batch(
                "ALTER TABLE dispositivi ADD COLUMN wg_pubblica TEXT NOT NULL DEFAULT '';
                 ALTER TABLE dispositivi ADD COLUMN wg_ip TEXT NOT NULL DEFAULT '';
                 ALTER TABLE dispositivi ADD COLUMN wg_aggiunto INTEGER NOT NULL DEFAULT 0",
            )?;
        }
        let a = ArchivioServer { db, percorso: Default::default() };
        a.crea_tabella_commesse()?;
        a.crea_tabelle_ruoli()?;
        a.sistema_ruolo_it()?;
        a.ripara_clienti()?;
        Ok(a)
    }

    /// Impostazione letta con una connessione qualsiasi (anche quella del backup).
    pub fn impostazione_da(db: &Db, chiave: &str) -> Option<String> {
        db.query_row("SELECT valore FROM impostazioni WHERE chiave=?1", params![chiave]).ok().flatten().map(|r| s(&r, 0))
    }

    pub fn impostazione(&self, chiave: &str) -> Option<String> {
        Self::impostazione_da(&self.db, chiave)
    }

    pub fn imposta(&self, chiave: &str, valore: &str) -> Result<(), String> {
        self.db.exec("INSERT OR REPLACE INTO impostazioni(chiave,valore) VALUES(?1,?2)", params![chiave, valore])?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // note
    // ------------------------------------------------------------------

    /// Riceve una nota da un dispositivo. Una nota già approvata non si
    /// cambia più; una respinta (o ancora in attesa) si sostituisce.
    pub fn ricevi(&self, n: &NotaInviata) -> Result<(), String> {
        self.db.transaction(|d| {
            let adesso = adesso_utc();
            // solo un dispositivo attivato dal server, del suo utente
            self.controlla_dispositivo(&n.dispositivo, &n.utente)?;
            d.exec("UPDATE dispositivi SET ultima_sync=?2 WHERE uuid=?1", params![&n.dispositivo, &adesso])?;
            // il nome del dipendente è quello del server, non quello del PC
            let mut n = n.clone();
            if let Some(u) = self.utenti()?.into_iter().find(|u| u.uuid == n.utente) {
                n.dipendente = u.nome;
            }
            let n = &n;
            let esistente = self.nota(&n.trasferta)?;
            if let Some(e) = &esistente {
                if e.n.utente != n.utente {
                    return Err("la nota è di un altro utente".into());
                }
                if !["Inviata", "Respinta"].contains(&e.stato.as_str()) {
                    return Err(format!("la nota è già «{}»: non si può più cambiare", e.stato.to_lowercase()));
                }
            }
            let spese = n
                .spese
                .iter()
                .map(|r| {
                    [&r.data, &r.esercente, &r.categoria, &r.pagamento, &r.importo, &r.euro.to_string(), &(r.scontrino as u8).to_string(), &(r.banca as u8).to_string()]
                        .map(|x| x.replace(['\t', '\n'], " "))
                        .join("\t")
                })
                .collect::<Vec<_>>()
                .join("\n");
            let km = n
                .km
                .iter()
                .map(|r| [&r.data, &r.percorso, &r.auto, &r.km.to_string(), &r.tariffa, &r.euro.to_string()].map(|x| x.replace(['\t', '\n'], " ")).join("\t"))
                .collect::<Vec<_>>()
                .join("\n");
            let ricevuta = esistente.as_ref().map(|e| e.ricevuta.clone()).unwrap_or_else(|| adesso.clone());
            d.exec(
                "INSERT OR REPLACE INTO note(trasferta,utente,dipendente,dispositivo,commessa,luogo,cliente,paese,periodo,stato_commessa,
                    data_nota,rimborso,carta,spese,km,pdf,stato,motivo,ricevuta,aggiornata)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,'Inviata','',?17,?18)",
                &[
                    n.trasferta.as_str().into(),
                    n.utente.as_str().into(),
                    n.dipendente.as_str().into(),
                    n.dispositivo.as_str().into(),
                    n.commessa.as_str().into(),
                    n.luogo.as_str().into(),
                    n.cliente.as_str().into(),
                    n.paese.as_str().into(),
                    n.periodo.as_str().into(),
                    n.stato_commessa.as_str().into(),
                    n.data_nota.as_str().into(),
                    n.rimborso.into(),
                    n.carta.into(),
                    spese.into(),
                    km.into(),
                    Value::from(n.pdf.as_slice()),
                    ricevuta.into(),
                    adesso.as_str().into(),
                ],
            )?;
            let azione = if esistente.is_some() { "Inviata di nuovo" } else { "Inviata" };
            d.exec(
                "INSERT INTO storia(trasferta,quando,chi,azione) VALUES(?1,?2,?3,?4)",
                params![&n.trasferta, &adesso, &n.dipendente, azione],
            )?;
            Ok(())
        })
    }

    fn nota_da_riga(r: &Row) -> Nota {
        let spese = s(r, 13)
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let g = |i: usize| f.get(i).map(|x| x.to_string()).unwrap_or_default();
                RigaNota {
                    data: g(0),
                    esercente: g(1),
                    categoria: g(2),
                    pagamento: g(3),
                    importo: g(4),
                    euro: g(5).parse().unwrap_or(0),
                    scontrino: g(6) == "1",
                    banca: g(7) == "1",
                }
            })
            .collect();
        let km = s(r, 14)
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let g = |i: usize| f.get(i).map(|x| x.to_string()).unwrap_or_default();
                RigaKm { data: g(0), percorso: g(1), auto: g(2), km: g(3).parse().unwrap_or(0), tariffa: g(4), euro: g(5).parse().unwrap_or(0) }
            })
            .collect();
        Nota {
            n: NotaInviata {
                trasferta: s(r, 0),
                utente: s(r, 1),
                dipendente: s(r, 2),
                dispositivo: s(r, 3),
                commessa: s(r, 4),
                luogo: s(r, 5),
                cliente: s(r, 6),
                paese: s(r, 7),
                periodo: s(r, 8),
                stato_commessa: s(r, 9),
                data_nota: s(r, 10),
                rimborso: r[11].as_i64(),
                carta: r[12].as_i64(),
                spese,
                km,
                pdf: Vec::new(),
            },
            stato: s(r, 15),
            motivo: s(r, 16),
            ricevuta: s(r, 17),
            aggiornata: s(r, 18),
        }
    }

    const COLONNE: &'static str = "trasferta,utente,dipendente,dispositivo,commessa,luogo,cliente,paese,periodo,stato_commessa,
        data_nota,rimborso,carta,spese,km,stato,motivo,ricevuta,aggiornata";

    /// Note con uno di questi stati (tutte se vuoto), le più vecchie prima.
    pub fn note(&self, stati: &[&str]) -> Result<Vec<Nota>, String> {
        let tutte: Vec<Nota> = self
            .db
            .query(&format!("SELECT {} FROM note ORDER BY ricevuta", Self::COLONNE), &[])?
            .iter()
            .map(Self::nota_da_riga)
            .collect();
        Ok(tutte.into_iter().filter(|n| stati.is_empty() || stati.contains(&n.stato.as_str())).collect())
    }

    pub fn nota(&self, trasferta: &str) -> Result<Option<Nota>, String> {
        Ok(self
            .db
            .query_row(&format!("SELECT {} FROM note WHERE trasferta=?1", Self::COLONNE), params![trasferta])?
            .map(|r| Self::nota_da_riga(&r)))
    }

    pub fn pdf(&self, trasferta: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.db.query_row("SELECT pdf FROM note WHERE trasferta=?1", params![trasferta])?.and_then(|r| r.into_iter().next()).and_then(|v| v.into_blob()))
    }

    /// Cambia lo stato: solo nell'ordine giusto (Inviata → Approvata o
    /// Respinta; Da rimborsare → Rimborsata o Respinta). Approvata con
    /// qualcosa da rimborsare diventa subito «Da rimborsare». Ritorna lo stato nuovo.
    pub fn cambia_stato(&self, trasferta: &str, nuovo: &str, chi: &str, motivo: &str) -> Result<String, String> {
        let n = self.nota(trasferta)?.ok_or("nota non trovata")?;
        let nuovo = if nuovo == "Approvata" && n.n.rimborso > 0 { "Da rimborsare" } else { nuovo };
        let ammesso = matches!(
            (n.stato.as_str(), nuovo),
            ("Inviata", "Approvata") | ("Inviata", "Da rimborsare") | ("Inviata", "Respinta") | ("Da rimborsare", "Rimborsata") | ("Da rimborsare", "Respinta")
        );
        if !ammesso {
            return Err(format!("la nota è «{}»: non può diventare «{}»", n.stato, nuovo));
        }
        if nuovo == "Respinta" && motivo.trim().is_empty() {
            return Err("scrivi perché la respingi".into());
        }
        let adesso = adesso_utc();
        self.db.transaction(|d| {
            d.exec(
                "UPDATE note SET stato=?2, motivo=?3, aggiornata=?4 WHERE trasferta=?1",
                params![trasferta, nuovo, motivo.trim(), &adesso],
            )?;
            let azione = if nuovo == "Da rimborsare" && n.stato == "Inviata" { "Approvata: da rimborsare" } else { nuovo };
            d.exec(
                "INSERT INTO storia(trasferta,quando,chi,azione,motivo) VALUES(?1,?2,?3,?4,?5)",
                params![trasferta, &adesso, chi, azione, motivo.trim()],
            )?;
            Ok(nuovo.to_string())
        })
    }

    pub fn storia(&self, trasferta: &str) -> Result<Vec<Passaggio>, String> {
        Ok(self
            .db
            .query("SELECT quando,chi,azione,motivo FROM storia WHERE trasferta=?1 ORDER BY quando", params![trasferta])?
            .iter()
            .map(|r| Passaggio { quando: s(r, 0), chi: s(r, 1), azione: s(r, 2), motivo: s(r, 3) })
            .collect())
    }

    /// Il dispositivo può parlare con il server: attivato, non bloccato,
    /// dell'utente che dice di essere.
    pub fn controlla_dispositivo(&self, dispositivo: &str, utente: &str) -> Result<(), String> {
        match self.dispositivo(dispositivo)? {
            None => Err("questo PC non è attivato: chiedi il codice di attivazione all'amministratore".into()),
            Some(d) if d.bloccato => Err(notespese_core::invio::DISPOSITIVO_BLOCCATO.into()),
            Some(d) if d.utente != utente => Err("il dispositivo è di un altro utente".into()),
            Some(_) => Ok(()),
        }
    }

    /// Stati delle note di un utente (per il suo PC o telefono).
    pub fn stati(&self, utente: &str, dispositivo: &str) -> Result<Vec<StatoNota>, String> {
        self.controlla_dispositivo(dispositivo, utente)?;
        self.db.exec("UPDATE dispositivi SET ultima_sync=?2 WHERE uuid=?1", params![dispositivo, &adesso_utc()])?;
        Ok(self
            .db
            .query("SELECT trasferta,stato,motivo,aggiornata FROM note WHERE utente=?1", params![utente])?
            .iter()
            .map(|r| StatoNota { trasferta: s(r, 0), stato: s(r, 1), motivo: s(r, 2), quando: s(r, 3) })
            .collect())
    }

    // ------------------------------------------------------------------
    // sincronizzazione dei dati
    // ------------------------------------------------------------------

    /// Record mandati da un dispositivo: si tengono quelli più recenti di
    /// quelli che ci sono. Ritorna quanti.
    pub fn ricevi_record(&self, utente: &str, dispositivo: &str, righe: &str) -> Result<usize, String> {
        self.controlla_dispositivo(dispositivo, utente)?;
        self.db.transaction(|d| {
            let mut versione = d.value("SELECT COALESCE(MAX(versione),0) FROM record", &[])?.as_i64();
            let mut n = 0;
            for riga in righe.lines().filter(|l| !l.trim().is_empty()) {
                let Some(r) = notespese_core::sincro::Record::decodifica(riga) else { continue };
                let vecchio = d.query_row(
                    "SELECT modificato FROM record WHERE utente=?1 AND tabella=?2 AND uuid=?3",
                    params![utente, &r.tabella, &r.uuid],
                )?;
                if vecchio.is_some_and(|v| s(&v, 0) >= r.modificato) {
                    continue;
                }
                versione += 1;
                d.exec(
                    "INSERT OR REPLACE INTO record(utente,tabella,uuid,modificato,dispositivo,dati,versione) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![utente, &r.tabella, &r.uuid, &r.modificato, dispositivo, riga, versione],
                )?;
                // trasferta cancellata (es. pulizia dei dati di prova): via anche la sua nota
                let cancellata = r.campi.iter().any(|(k, v)| k == "cancellato" && matches!(v, Value::Int(1)));
                if r.tabella == "trasferte" && cancellata {
                    d.exec("DELETE FROM note WHERE trasferta=?1 AND utente=?2", params![&r.uuid, utente])?;
                    d.exec("DELETE FROM storia WHERE trasferta=?1", params![&r.uuid])?;
                }
                n += 1;
            }
            d.exec("UPDATE dispositivi SET ultima_sync=?2 WHERE uuid=?1", params![dispositivo, &adesso_utc()])?;
            Ok(n)
        })
    }

    /// Record dell'utente con versione più alta di `dopo`, come testo
    /// (`versione\t<n>` e poi un record per riga).
    pub fn manda_record(&self, utente: &str, dispositivo: &str, dopo: i64) -> Result<String, String> {
        self.controlla_dispositivo(dispositivo, utente)?;
        let righe = self.db.query("SELECT dati, versione FROM record WHERE utente=?1 AND versione>?2 ORDER BY versione", params![utente, dopo])?;
        let ultima = righe.last().map(|r| r[1].as_i64()).unwrap_or(dopo);
        let mut t = format!("versione\t{ultima}\n");
        for r in &righe {
            t.push_str(&s(r, 0));
            t.push('\n');
        }
        Ok(t)
    }

    /// Quante righe di dati ha l'utente sul server (per la pagina utenti).
    pub fn conta_record(&self, utente: &str) -> (i64, i64) {
        // solo quelli arrivati dai suoi PC e telefoni: le commesse che il server
        // dà a ogni utente non contano
        let r = self.db.value("SELECT COUNT(*) FROM record WHERE utente=?1 AND dispositivo<>'server'", params![utente]).map(|v| v.as_i64()).unwrap_or(0);
        let f = self.db.value("SELECT COUNT(*) FROM file WHERE utente=?1", params![utente]).map(|v| v.as_i64()).unwrap_or(0);
        (r, f)
    }

    /// Delle impronte date (una per riga), quelle che il server non ha.
    pub fn file_mancanti(&self, utente: &str, dispositivo: &str, impronte: &str) -> Result<String, String> {
        self.controlla_dispositivo(dispositivo, utente)?;
        let mut out = String::new();
        for imp in impronte.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if self.db.query_row("SELECT 1 FROM file WHERE utente=?1 AND impronta=?2", params![utente, imp])?.is_none() {
                out.push_str(imp);
                out.push('\n');
            }
        }
        Ok(out)
    }

    /// Una foto: l'impronta deve corrispondere ai dati.
    pub fn ricevi_file(&self, utente: &str, dispositivo: &str, impronta: &str, dati: &[u8]) -> Result<(), String> {
        self.controlla_dispositivo(dispositivo, utente)?;
        if notespese_core::impronta::impronta(dati) != impronta {
            return Err("foto arrivata rovinata (impronta diversa): riprova".into());
        }
        self.db.exec(
            "INSERT OR IGNORE INTO file(utente,impronta,dati,ricevuto) VALUES(?1,?2,?3,?4)",
            &[utente.into(), impronta.into(), Value::from(dati), adesso_utc().into()],
        )?;
        Ok(())
    }

    pub fn manda_file(&self, utente: &str, dispositivo: &str, impronta: &str) -> Result<Vec<u8>, String> {
        self.controlla_dispositivo(dispositivo, utente)?;
        self.db
            .query_row("SELECT dati FROM file WHERE utente=?1 AND impronta=?2", params![utente, impronta])?
            .and_then(|r| r.into_iter().next())
            .and_then(|v| v.into_blob())
            .ok_or_else(|| "foto non trovata sul server".to_string())
    }

    // ------------------------------------------------------------------
    // utenti e dispositivi
    // ------------------------------------------------------------------

    pub fn utenti(&self) -> Result<Vec<Utente>, String> {
        Ok(self
            .db
            .query("SELECT uuid,nome,ruolo,email,attivo,password<>'',provvisoria FROM utenti ORDER BY attivo DESC, nome", &[])?
            .iter()
            .map(|r| Utente {
                uuid: s(r, 0),
                nome: s(r, 1),
                ruolo: s(r, 2),
                email: s(r, 3),
                attivo: r[4].as_i64() != 0,
                ha_password: r[5].as_i64() != 0,
                provvisoria: r[6].as_i64() != 0,
            })
            .collect())
    }

    pub fn nuovo_utente(&self, nome: &str, ruolo: &str) -> Result<Utente, String> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err("scrivi nome e cognome".into());
        }
        if self.utenti()?.iter().any(|u| u.nome.eq_ignore_ascii_case(nome)) {
            return Err(format!("c'è già un utente «{nome}»"));
        }
        let ruolo = if ruolo.trim().is_empty() { "Tecnico" } else { ruolo.trim() };
        if !self.ruoli()?.iter().any(|r| r == ruolo) {
            return Err(format!("il ruolo «{ruolo}» non c'è (pagina Ruoli)"));
        }
        let u = Utente { uuid: notespese_core::id::nuovo(), nome: nome.to_string(), ruolo: ruolo.to_string(), email: String::new(), attivo: true, ha_password: false, provvisoria: false };
        self.db.exec("INSERT INTO utenti(uuid,nome,ruolo) VALUES(?1,?2,?3)", params![&u.uuid, &u.nome, &u.ruolo])?;
        // le commesse del server arrivano anche a lui
        self.commesse_a_utente(&u.uuid)?;
        Ok(u)
    }

    pub fn imposta_ruolo(&self, utente: &str, ruolo: &str) -> Result<(), String> {
        if !self.ruoli()?.iter().any(|r| r == ruolo) {
            return Err(format!("il ruolo «{ruolo}» non c'è (pagina Ruoli)"));
        }
        self.db.exec("UPDATE utenti SET ruolo=?2 WHERE uuid=?1", params![utente, ruolo])?;
        Ok(())
    }

    /// Nome, email, ruolo e se è attivo. Disattivato (ha lasciato l'azienda):
    /// tutti i suoi PC e telefoni si bloccano; le note restano in archivio.
    /// Qualifica per i clienti (es. «Supervisor»).
    pub fn qualifica(&self, utente: &str) -> String {
        self.db.query_row("SELECT qualifica FROM utenti WHERE uuid=?1", params![utente]).ok().flatten().map(|r| s(&r, 0)).unwrap_or_default()
    }

    pub fn imposta_qualifica(&self, utente: &str, qualifica: &str) -> Result<(), String> {
        let q = qualifica.split_whitespace().collect::<Vec<_>>().join(" ");
        self.db.exec("UPDATE utenti SET qualifica=?2 WHERE uuid=?1", params![utente, q.as_str()]).map(|_| ())
    }

    /// Qualifica di ogni utente, per nome.
    pub fn qualifiche(&self) -> std::collections::HashMap<String, String> {
        self.db
            .query("SELECT nome, qualifica FROM utenti", &[])
            .map(|v| v.iter().map(|r| (s(r, 0), s(r, 1))).collect())
            .unwrap_or_default()
    }

    /// Excel della nota spese, uguale a quello del PC: si ricostruisce
    /// l'archivio del dipendente (in memoria) dai record che ha sincronizzato.
    pub fn excel_nota(&self, trasferta: &str) -> Result<(Vec<u8>, String), String> {
        let n = self.nota(trasferta)?.ok_or("nota non trovata")?;
        let mut record = Vec::new();
        for r in self.db.query("SELECT dati FROM record WHERE utente=?1", params![n.n.utente.as_str()])? {
            if let Some(x) = notespese_core::sincro::Record::decodifica(&s(&r, 0)) {
                record.push(x);
            }
        }
        let a = notespese_core::db::Archivio::memoria()?;
        a.applica_record(&record)?;
        if a.trasferta(trasferta)?.is_none() {
            return Err("i dati di questa trasferta non sono ancora sincronizzati: il dipendente deve sincronizzare il PC o il telefono".into());
        }
        let nome = notespese_core::documenti::nome_file_nota_spese_excel(&a, trasferta);
        Ok((notespese_core::documenti::nota_spese_excel(&a, trasferta)?, nome))
    }

    pub fn modifica_utente(&self, utente: &str, nome: &str, email: &str, ruolo: &str, attivo: bool) -> Result<Utente, String> {
        let nome = nome.split_whitespace().collect::<Vec<_>>().join(" ");
        if nome.is_empty() {
            return Err("scrivi nome e cognome".into());
        }
        let tutti = self.utenti()?;
        let prima = tutti.iter().find(|u| u.uuid == utente).ok_or("utente non trovato")?.clone();
        if tutti.iter().any(|u| u.uuid != utente && u.nome.eq_ignore_ascii_case(&nome)) {
            return Err(format!("c'è già un utente «{nome}»"));
        }
        let email = email.trim();
        if !email.is_empty() && (!email.contains('@') || email.contains(' ')) {
            return Err(format!("l'email «{email}» non è valida"));
        }
        if !self.ruoli()?.iter().any(|r| r == ruolo) {
            return Err(format!("il ruolo «{ruolo}» non c'è (pagina Ruoli)"));
        }
        // l'ultimo amministratore attivo non si toglie: resterebbero tutti fuori
        let era_admin = prima.attivo && prima.ruolo == "Amministratore";
        let resta_admin = attivo && ruolo == "Amministratore";
        if era_admin && !resta_admin && !tutti.iter().any(|u| u.uuid != utente && u.attivo && u.ruolo == "Amministratore") {
            return Err("è l'unico Amministratore attivo: prima dai il ruolo a qualcun altro".into());
        }
        self.db.transaction(|d| {
            d.exec("UPDATE utenti SET nome=?2, email=?3, ruolo=?4, attivo=?5 WHERE uuid=?1", params![utente, nome.as_str(), email, ruolo, attivo])?;
            if !attivo {
                d.exec("UPDATE dispositivi SET bloccato=1 WHERE utente=?1", params![utente])?;
                d.exec("DELETE FROM sessioni WHERE utente=?1", params![utente])?;
            }
            Ok(())
        })?;
        Ok(Utente { uuid: utente.to_string(), nome, ruolo: ruolo.to_string(), email: email.to_string(), attivo, ..prima })
    }

    fn dispositivo_da_riga(r: &Row) -> Dispositivo {
        Dispositivo {
            uuid: s(r, 0),
            utente: s(r, 1),
            tipo: s(r, 2),
            bloccato: r[3].as_i64() != 0,
            attivato: s(r, 4),
            ultima_sync: s(r, 5),
            nome: s(r, 6),
            wg_pubblica: s(r, 7),
            wg_ip: s(r, 8),
            wg_aggiunto: r[9].as_i64() != 0,
        }
    }

    /// Elimina un utente creato per sbaglio o mai usato: solo se non ha né
    /// note, né dati sincronizzati, né PC o telefoni attivati (altrimenti si
    /// disattiva, così l'archivio resta). Non sé stessi, non l'ultimo
    /// Amministratore.
    pub fn elimina_utente(&self, utente: &str, chi: &str) -> Result<String, String> {
        let tutti = self.utenti()?;
        let u = tutti.iter().find(|u| u.uuid == utente).ok_or("utente non trovato")?;
        if !chi.is_empty() && utente == chi {
            return Err("non puoi eliminare te stesso".into());
        }
        if u.ruolo == "Amministratore" && u.attivo && !tutti.iter().any(|x| x.uuid != utente && x.attivo && x.ruolo == "Amministratore") {
            return Err("è l'unico Amministratore attivo: prima dai il ruolo a qualcun altro".into());
        }
        let note = self.db.value("SELECT COUNT(*) FROM note WHERE utente=?1", params![utente]).map(|v| v.as_i64()).unwrap_or(0);
        let (record, file) = self.conta_record(utente);
        let dispositivi = self.dispositivi()?.iter().filter(|d| d.utente == utente).count();
        if note + record + file > 0 || dispositivi > 0 {
            return Err(format!(
                "{} ha già {}: non si elimina, così l'archivio resta completo. Per chi non lavora più, apri la matita e togli «Utente attivo».",
                u.nome,
                [(note > 0).then(|| format!("{note} note spese")), (record + file > 0).then(|| "dati sincronizzati".to_string()), (dispositivi > 0).then(|| format!("{dispositivi} PC o telefoni attivati"))]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let nome = u.nome.clone();
        self.db.transaction(|d| {
            d.exec("DELETE FROM sessioni WHERE utente=?1", params![utente])?;
            d.exec("DELETE FROM codici_attivazione WHERE utente=?1", params![utente])?;
            // le copie delle commesse che il server gli aveva dato
            d.exec("DELETE FROM record WHERE utente=?1", params![utente])?;
            d.exec("DELETE FROM utenti WHERE uuid=?1", params![utente])?;
            Ok(())
        })?;
        Ok(nome)
    }

    // ---- password e sessioni delle pagine ----

    /// Dà all'utente una password provvisoria (la dice l'amministratore): la
    /// cambierà al primo accesso. Chiude le sue sessioni aperte.
    pub fn password_provvisoria(&self, utente: &str) -> Result<(Utente, String), String> {
        let u = self.utenti()?.into_iter().find(|u| u.uuid == utente).ok_or("utente non trovato")?;
        if !u.attivo {
            return Err(format!("{} è disattivato: prima riattivalo (matita)", u.nome));
        }
        let p = crate::password::provvisoria();
        let h = crate::password::impronta(&p);
        self.db.transaction(|d| {
            d.exec("UPDATE utenti SET password=?2, provvisoria=1 WHERE uuid=?1", params![utente, h.as_str()])?;
            d.exec("DELETE FROM sessioni WHERE utente=?1", params![utente])?;
            Ok(())
        })?;
        Ok((u, p))
    }

    /// Accesso alle pagine con nome (o email) e password: il gettone della sessione.
    pub fn accedi(&self, chi: &str, password: &str) -> Result<(String, Utente), String> {
        // nomi confrontati senza badare a maiuscole e spazi (anche quelli
        // rimasti nel nome salvato); con due utenti omonimi vale quello della password
        let pulito = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let chi = pulito(chi);
        let sbagliato = || "nome o password sbagliati".to_string();
        let candidati: Vec<Utente> = self.utenti()?.into_iter().filter(|u| u.attivo && (pulito(&u.nome) == chi || (!u.email.is_empty() && pulito(&u.email) == chi))).collect();
        if candidati.is_empty() {
            eprintln!("Accesso non riuscito: nessun utente attivo si chiama «{chi}»");
            // stesso tempo di una password sbagliata: non si capisce se il nome esiste
            let _ = crate::password::verifica(password, &crate::password::impronta("x"));
            return Err(sbagliato());
        }
        let mut trovato = None;
        for c in &candidati {
            let r = self.db.query("SELECT password FROM utenti WHERE uuid=?1", params![c.uuid.as_str()])?;
            let salvata = r.first().map(|r| s(r, 0)).unwrap_or_default();
            if !salvata.is_empty() && crate::password::verifica(password, &salvata) {
                trovato = Some(c.clone());
                break;
            }
        }
        let Some(u) = trovato else {
            let senza = candidati.iter().all(|c| !c.ha_password);
            eprintln!("Accesso non riuscito per «{}»: {}", candidati[0].nome, if senza { "non ha ancora una password (pagina Utenti › Password provvisoria)" } else { "password sbagliata" });
            return Err(sbagliato());
        };
        let uuid = u.uuid.clone();
        let g = crate::password::gettone();
        let adesso = secondi();
        self.db.transaction(|d| {
            d.exec("DELETE FROM sessioni WHERE scade<?1", params![adesso])?;
            d.exec("INSERT INTO sessioni(gettone,utente,scade) VALUES(?1,?2,?3)", params![g.as_str(), uuid.as_str(), adesso + DURATA_SESSIONE])?;
            Ok(())
        })?;
        Ok((g, u))
    }

    /// Chi è collegato con quel gettone (sessione valida e utente attivo).
    /// La sessione si allunga a ogni pagina: scade dopo 10 ore ferma.
    pub fn sessione(&self, gettone: &str) -> Option<Utente> {
        if gettone.len() != 64 {
            return None;
        }
        let adesso = secondi();
        let r = self.db.query("SELECT utente FROM sessioni WHERE gettone=?1 AND scade>=?2", params![gettone, adesso]).ok()?;
        let uuid = s(r.first()?, 0);
        let u = self.utenti().ok()?.into_iter().find(|u| u.uuid == uuid && u.attivo)?;
        let _ = self.db.exec("UPDATE sessioni SET scade=?2 WHERE gettone=?1", params![gettone, adesso + DURATA_SESSIONE]);
        Some(u)
    }

    pub fn esci(&self, gettone: &str) {
        let _ = self.db.exec("DELETE FROM sessioni WHERE gettone=?1", params![gettone]);
    }

    /// Cambio della password da parte dell'utente: serve quella attuale
    /// (anche se provvisoria). Le altre sue sessioni si chiudono.
    pub fn cambia_password(&self, utente: &str, attuale: &str, nuova: &str, ripeti: &str, gettone: &str) -> Result<(), String> {
        let r = self.db.query("SELECT password FROM utenti WHERE uuid=?1", params![utente])?;
        let salvata = r.first().map(|r| s(r, 0)).unwrap_or_default();
        if !crate::password::verifica(attuale, &salvata) {
            return Err("la password attuale non è giusta".into());
        }
        if nuova != ripeti {
            return Err("le due password nuove non sono uguali".into());
        }
        crate::password::controlla_nuova(nuova)?;
        if nuova == attuale {
            return Err("scegli una password diversa da quella attuale".into());
        }
        let h = crate::password::impronta(nuova);
        self.db.transaction(|d| {
            d.exec("UPDATE utenti SET password=?2, provvisoria=0 WHERE uuid=?1", params![utente, h.as_str()])?;
            d.exec("DELETE FROM sessioni WHERE utente=?1 AND gettone<>?2", params![utente, gettone])?;
            Ok(())
        })
    }

    /// Nessuno ha ancora una password sua per le pagine (al massimo
    /// provvisorie mai cambiate): le pagine mostrano il primo accesso, dove si
    /// sceglie l'amministratore e la sua password.
    pub fn serve_primo_accesso(&self) -> bool {
        self.utenti().map(|v| !v.iter().any(|u| u.attivo && u.ha_password && !u.provvisoria)).unwrap_or(false)
    }

    /// Chi può fare il primo accesso: gli utenti attivi che gestiscono gli utenti.
    pub fn candidati_primo_accesso(&self) -> Vec<Utente> {
        self.utenti()
            .unwrap_or_default()
            .into_iter()
            .filter(|u| u.attivo && self.permessi_di(&u.ruolo).contains(&crate::ruoli::Permesso::Utenti))
            .collect()
    }

    /// Primo accesso dalla pagina web: l'amministratore (uno di quelli che ci
    /// sono, o uno nuovo con il nome scritto) sceglie la sua password ed entra.
    /// Vale una volta sola: appena qualcuno ha una password, non si fa più.
    pub fn primo_accesso(&self, utente: &str, nome_nuovo: &str, nuova: &str, ripeti: &str) -> Result<(String, Utente), String> {
        if !self.serve_primo_accesso() {
            return Err("il primo accesso è già stato fatto: entra con nome e password".into());
        }
        if nuova != ripeti {
            return Err("le due password non sono uguali".into());
        }
        crate::password::controlla_nuova(nuova)?;
        // il nome scritto vale più della scelta nell'elenco (che parte dal primo)
        let nome_nuovo = nome_nuovo.split_whitespace().collect::<Vec<_>>().join(" ");
        let u = if !nome_nuovo.is_empty() {
            match self.utenti()?.into_iter().find(|u| u.attivo && u.nome.eq_ignore_ascii_case(&nome_nuovo)) {
                Some(u) if self.permessi_di(&u.ruolo).contains(&crate::ruoli::Permesso::Utenti) => u,
                Some(u) => return Err(format!("{} c'è già, con il ruolo {} che non gestisce gli utenti: scegli un amministratore nell'elenco", u.nome, u.ruolo)),
                None => self.nuovo_utente(&nome_nuovo, "Amministratore")?,
            }
        } else if utente.is_empty() {
            return Err("scrivi il tuo nome e cognome".into());
        } else {
            self.candidati_primo_accesso().into_iter().find(|u| u.uuid == utente).ok_or("scegli chi è l'amministratore")?
        };
        let h = crate::password::impronta(nuova);
        self.db.exec("UPDATE utenti SET password=?2, provvisoria=0 WHERE uuid=?1", params![u.uuid.as_str(), h.as_str()])?;
        self.accedi(&u.nome, nuova)
    }

    /// Codice per attivare un dispositivo dell'utente: vale 10 minuti e una volta.
    pub fn crea_codice(&self, utente: &str, tipo: &str) -> Result<String, String> {
        match self.utenti()?.into_iter().find(|u| u.uuid == utente) {
            None => return Err("utente non trovato".into()),
            Some(u) if !u.attivo => return Err(format!("{} è disattivato: prima riattivalo (matita)", u.nome)),
            Some(_) => {}
        }
        let codice = notespese_core::id::codice_breve();
        self.db.exec(
            "INSERT INTO codici_attivazione(codice,utente,tipo,scade) VALUES(?1,?2,?3,?4)",
            params![&codice, utente, tipo, secondi() + durata_codice(tipo)],
        )?;
        Ok(codice)
    }

    /// Secondi che restano al codice (0 se scaduto, usato o sconosciuto).
    pub fn secondi_codice(&self, codice: &str) -> i64 {
        let codice = notespese_core::id::normalizza_codice(codice);
        self.db
            .query("SELECT scade,usato FROM codici_attivazione WHERE codice=?1", params![&codice])
            .ok()
            .and_then(|r| r.first().map(|r| if r[1].as_i64() != 0 { 0 } else { (r[0].as_i64() - secondi()).max(0) }))
            .unwrap_or(0)
    }

    // ---- collegamento sicuro fuori sede (WireGuard dell'azienda) ----

    /// Dati del WireGuard dell'azienda: endpoint, chiave pubblica, reti, pool.
    /// `None` finché non sono scritti nella pagina Server e backup.
    pub fn wireguard_azienda(&self) -> Option<(String, String, String, String)> {
        let v = |k: &str| self.impostazione(k).unwrap_or_default();
        let (e, c, r, p) = (v("wg_endpoint"), v("wg_chiave"), v("wg_reti"), v("wg_pool"));
        (!e.is_empty() && !c.is_empty() && !r.is_empty() && !p.is_empty()).then_some((e, c, r, p))
    }

    pub fn salva_wireguard(&self, endpoint: &str, chiave: &str, reti: &str, pool: &str) -> Result<(), String> {
        use notespese_core::wireguard as wg;
        let (endpoint, chiave, reti, pool) = (endpoint.trim(), chiave.trim(), reti.trim(), pool.trim());
        if endpoint.is_empty() && chiave.is_empty() && reti.is_empty() && pool.is_empty() {
            // tutto vuoto: collegamento sicuro spento
            for k in ["wg_endpoint", "wg_chiave", "wg_reti", "wg_pool"] {
                self.imposta(k, "")?;
            }
            return Ok(());
        }
        let porta_ok = endpoint.rsplit_once(':').is_some_and(|(h, p)| !h.is_empty() && p.parse::<u16>().is_ok_and(|p| p > 0));
        if !porta_ok {
            return Err("indirizzo pubblico e porta come «vpn.azienda.it:51820» o «85.12.34.56:51820»".into());
        }
        if !wg::chiave_valida(chiave) {
            return Err("la chiave pubblica del WireGuard è di 44 caratteri e finisce con «=» (la PUBBLICA, non la privata)".into());
        }
        if !wg::reti_valide(reti) {
            return Err("reti dell'ufficio come «168.68.88.0/24» (più reti separate da virgola)".into());
        }
        if wg::indirizzi_pool(pool).is_empty() {
            return Err("indirizzi per i telefoni come «10.10.1.20-10.10.1.99»".into());
        }
        self.imposta("wg_endpoint", endpoint)?;
        self.imposta("wg_chiave", chiave)?;
        self.imposta("wg_reti", reti)?;
        self.imposta("wg_pool", &pool.replace('–', "-").split_whitespace().collect::<String>())
    }

    /// Il telefono manda la sua chiave pubblica: riceve il suo indirizzo nel
    /// tunnel e i dati pubblici del WireGuard. `None` se non configurato.
    /// Una chiave nuova (telefono riattivato) torna «da aggiungere».
    pub fn registra_wireguard(&self, utente: &str, dispositivo: &str, pubblica: &str) -> Result<Option<notespese_core::wireguard::ConfigWg>, String> {
        use notespese_core::wireguard as wg;
        self.controlla_dispositivo(dispositivo, utente)?;
        let Some((endpoint, chiave, reti, pool)) = self.wireguard_azienda() else { return Ok(None) };
        let pubblica = pubblica.trim();
        if !wg::chiave_valida(pubblica) {
            return Err("chiave del telefono non valida".into());
        }
        let d = self.dispositivo(dispositivo)?.ok_or("dispositivo non trovato")?;
        let indirizzi = wg::indirizzi_pool(&pool);
        let ip = if !d.wg_ip.is_empty() && indirizzi.contains(&d.wg_ip) {
            d.wg_ip.clone()
        } else {
            let usati: Vec<String> = self.dispositivi()?.into_iter().filter(|x| x.uuid != d.uuid).map(|x| x.wg_ip).collect();
            indirizzi.into_iter().find(|i| !usati.contains(i)).ok_or("indirizzi del tunnel finiti: allarga l'intervallo nella pagina Server e backup")?
        };
        let stessa = d.wg_pubblica == pubblica && d.wg_ip == ip;
        if !stessa {
            self.db.exec("UPDATE dispositivi SET wg_pubblica=?2, wg_ip=?3, wg_aggiunto=0 WHERE uuid=?1", params![dispositivo, pubblica, ip.as_str()])?;
        }
        Ok(Some(wg::ConfigWg { ip, endpoint, chiave_server: chiave, reti, aggiunto: stessa && d.wg_aggiunto }))
    }

    /// Chi gestisce la VPN segna il peer del telefono come aggiunto (o tolto).
    pub fn segna_wireguard(&self, dispositivo: &str, aggiunto: bool) -> Result<(), String> {
        self.db.exec("UPDATE dispositivi SET wg_aggiunto=?2 WHERE uuid=?1", params![dispositivo, aggiunto as i64]).map(|_| ())
    }

    /// Attiva il dispositivo con il codice: diventa dell'utente del codice. Un
    /// altro dispositivo dello stesso tipo di quell'utente viene bloccato (un
    /// utente, un PC). Ritorna l'utente.
    pub fn attiva(&self, codice: &str, dispositivo: &str, nome: &str) -> Result<Utente, String> {
        let codice = notespese_core::id::normalizza_codice(codice);
        if dispositivo.trim().is_empty() {
            return Err("dispositivo senza identificativo".into());
        }
        self.db.transaction(|d| {
            let r = d
                .query_row("SELECT utente,tipo,scade,usato FROM codici_attivazione WHERE codice=?1", params![&codice])?
                .ok_or("codice sbagliato: controlla di averlo ricopiato bene")?;
            if r[3].as_i64() != 0 {
                return Err("codice già usato: chiedine uno nuovo all'amministratore".into());
            }
            if r[2].as_i64() < secondi() {
                return Err("codice scaduto (il QR del telefono vale 30 secondi, il codice del PC 10 minuti): chiedine uno nuovo all'amministratore".into());
            }
            let (utente, tipo) = (s(&r, 0), s(&r, 1));
            if let Some(x) = self.dispositivo(dispositivo)? {
                if x.utente != utente {
                    return Err("questo dispositivo è già attivato per un altro utente: l'amministratore deve prima toglierlo".into());
                }
            }
            let adesso = adesso_utc();
            d.exec("UPDATE codici_attivazione SET usato=1 WHERE codice=?1", params![&codice])?;
            d.exec(
                "UPDATE dispositivi SET bloccato=1 WHERE utente=?1 AND tipo=?2 AND uuid<>?3",
                params![&utente, &tipo, dispositivo],
            )?;
            d.exec(
                "INSERT INTO dispositivi(uuid,utente,tipo,nome,bloccato,attivato,ultima_sync) VALUES(?1,?2,?3,?4,0,?5,?5)
                 ON CONFLICT(uuid) DO UPDATE SET bloccato=0, nome=excluded.nome, attivato=excluded.attivato",
                params![dispositivo, &utente, &tipo, nome.trim(), &adesso],
            )?;
            self.utenti()?.into_iter().find(|u| u.uuid == utente).ok_or_else(|| "utente non trovato".to_string())
        })
    }

    pub fn dispositivo(&self, uuid: &str) -> Result<Option<Dispositivo>, String> {
        Ok(self
            .db
            .query_row("SELECT uuid,utente,tipo,bloccato,attivato,ultima_sync,nome,wg_pubblica,wg_ip,wg_aggiunto FROM dispositivi WHERE uuid=?1", params![uuid])?
            .map(|r| Self::dispositivo_da_riga(&r)))
    }

    pub fn dispositivi(&self) -> Result<Vec<Dispositivo>, String> {
        Ok(self
            .db
            .query("SELECT uuid,utente,tipo,bloccato,attivato,ultima_sync,nome,wg_pubblica,wg_ip,wg_aggiunto FROM dispositivi ORDER BY tipo", &[])?
            .iter()
            .map(Self::dispositivo_da_riga)
            .collect())
    }

    /// Toglie un dispositivo dall'elenco: solo se è bloccato.
    pub fn togli_dispositivo(&self, dispositivo: &str) -> Result<(), String> {
        match self.dispositivo(dispositivo)? {
            Some(d) if d.bloccato => self.db.exec("DELETE FROM dispositivi WHERE uuid=?1", params![dispositivo]).map(|_| ()),
            Some(_) => Err("prima bloccalo: si tolgono solo i dispositivi bloccati".into()),
            None => Ok(()),
        }
    }

    pub fn blocca(&self, dispositivo: &str, blocca: bool) -> Result<(), String> {
        self.db.exec("UPDATE dispositivi SET bloccato=?2 WHERE uuid=?1", params![dispositivo, blocca])?;
        Ok(())
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn nota(trasferta: &str) -> NotaInviata {
        NotaInviata {
            trasferta: trasferta.into(),
            utente: "u1".into(),
            dipendente: "Angelo Mandaglio".into(),
            dispositivo: "pc1".into(),
            commessa: "23018".into(),
            rimborso: 11567,
            carta: 28789,
            spese: vec![RigaNota { esercente: "Made in Italy".into(), euro: 6240, scontrino: true, banca: true, ..Default::default() }],
            pdf: b"%PDF".to_vec(),
            ..Default::default()
        }
    }

    /// Utente creato sul server e PC attivato con il codice.
    pub fn attivato(a: &ArchivioServer) {
        let u = a.nuovo_utente("Angelo Mandaglio", "Tecnico").unwrap();
        a.db.exec("UPDATE utenti SET uuid='u1' WHERE uuid=?1", params![&u.uuid]).unwrap();
        let c = a.crea_codice("u1", "PC").unwrap();
        assert_eq!(a.attiva(&c.to_lowercase().replace('-', " "), "pc1", "FIS-PC-114").unwrap().uuid, "u1");
    }

    #[test]
    fn excel_della_nota_dai_record() {
        use notespese_core::modelli::{Commessa, Trasferta};
        let a = ArchivioServer::apri(Db::memory().unwrap()).unwrap();
        attivato(&a);
        // il PC sincronizza commessa e trasferta, poi manda la nota
        let pc = notespese_core::db::Archivio::memoria().unwrap();
        let mut c = Commessa { numero: "23018".into(), luogo: "Chester".into(), ..Default::default() };
        pc.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", notespese_core::data::Data::new(2026, 12, 1).unwrap(), "GB");
        pc.salva_trasferta(&mut t).unwrap();
        assert!(a.excel_nota(&t.uuid).unwrap_err().contains("non trovata"));
        let (record, _) = pc.record_da_inviare().unwrap();
        let righe: Vec<String> = record.iter().map(|r| r.codifica()).collect();
        a.ricevi_record("u1", "pc1", &righe.join("\n")).unwrap();
        a.ricevi(&nota(&t.uuid)).unwrap();
        let (x, nome) = a.excel_nota(&t.uuid).unwrap();
        assert!(x.starts_with(b"PK") && nome.ends_with(".xlsx"), "{nome}");
        // qualifica per l'Excel delle ore del cliente
        a.imposta_qualifica("u1", "  Supervisor ").unwrap();
        assert_eq!(a.qualifica("u1"), "Supervisor");
        assert_eq!(a.qualifiche().get("Angelo Mandaglio").map(String::as_str), Some("Supervisor"));
    }

    #[test]
    fn attivazione() {
        let a = ArchivioServer::apri(Db::memory().unwrap()).unwrap();
        // PC non attivato: non invia
        assert!(a.ricevi(&nota("t1")).unwrap_err().contains("non è attivato"));
        attivato(&a);
        assert_eq!(a.dispositivo("pc1").unwrap().unwrap().nome, "FIS-PC-114");
        // il codice vale una volta sola
        let c = a.crea_codice("u1", "PC").unwrap();
        a.attiva(&c, "pc2", "PC nuovo").unwrap();
        assert!(a.attiva(&c, "pc3", "x").unwrap_err().contains("già usato"));
        // un utente, un PC: il vecchio è bloccato
        assert!(a.dispositivo("pc1").unwrap().unwrap().bloccato);
        assert!(a.attiva("ZZZZ-ZZZZ", "pc3", "x").unwrap_err().contains("sbagliato"));
        // scaduto
        let c = a.crea_codice("u1", "PC").unwrap();
        a.db.exec("UPDATE codici_attivazione SET scade=0 WHERE codice=?1", params![&c]).unwrap();
        assert!(a.attiva(&c, "pc3", "x").unwrap_err().contains("scaduto"));
        // un PC di un altro utente non si prende con un codice
        let b = a.nuovo_utente("Luca Bianchi", "Tecnico").unwrap();
        let c = a.crea_codice(&b.uuid, "PC").unwrap();
        assert!(a.attiva(&c, "pc2", "x").unwrap_err().contains("altro utente"));
        assert!(a.crea_codice("nessuno", "PC").is_err());
    }

    #[test]
    fn elimina_utente() {
        let a = ArchivioServer::apri(Db::memory().unwrap()).unwrap();
        // le commesse del server arrivano a ogni utente nuovo: non sono «dati sincronizzati»
        a.db.exec("INSERT INTO commesse_master(uuid,numero,cliente) VALUES('c1','23018','')", &[]).unwrap();
        let x = a.nuovo_utente("Prova Uno", "Tecnico").unwrap();
        a.commesse_a_utente(&x.uuid).unwrap();
        assert!(a.db.value("SELECT COUNT(*) FROM record WHERE utente=?1", params![x.uuid.as_str()]).unwrap().as_i64() > 0);
        assert_eq!(a.conta_record(&x.uuid), (0, 0));
        a.crea_codice(&x.uuid, "PC").unwrap();
        assert_eq!(a.elimina_utente(&x.uuid, "").unwrap(), "Prova Uno");
        assert!(a.utenti().unwrap().iter().all(|u| u.uuid != x.uuid));
        assert_eq!(a.db.value("SELECT COUNT(*) FROM record WHERE utente=?1", params![x.uuid.as_str()]).unwrap().as_i64(), 0);
        // con un PC attivato (o note, o dati) non si elimina: si disattiva
        attivato(&a);
        assert!(a.elimina_utente("u1", "").unwrap_err().contains("attivati"));
        // non sé stessi, non l'unico Amministratore
        let ad = a.nuovo_utente("Capo", "Amministratore").unwrap();
        assert!(a.elimina_utente(&ad.uuid, &ad.uuid).unwrap_err().contains("te stesso"));
        if a.utenti().unwrap().iter().filter(|u| u.attivo && u.ruolo == "Amministratore").count() == 1 {
            assert!(a.elimina_utente(&ad.uuid, "").unwrap_err().contains("unico Amministratore"));
        }
    }

    #[test]
    fn collegamento_sicuro() {
        let a = ArchivioServer::apri(Db::memory().unwrap()).unwrap();
        attivato(&a);
        // QR del telefono: 30 secondi (più qualche secondo per la rete); PC 10 minuti
        let c = a.crea_codice("u1", "Telefono").unwrap();
        assert!((30..=35).contains(&a.secondi_codice(&c)));
        assert!(a.secondi_codice(&a.crea_codice("u1", "PC").unwrap()) > 500);
        a.attiva(&c, "tel1", "Samsung A54").unwrap();
        assert_eq!(a.secondi_codice(&c), 0, "usato");
        let k1 = "Vb8nX0pQ2rT6yHc1LmZ4sKe9WfA7uJd3gN5oR2iE0Bw=";
        let k2 = "YhcMTe93x1gGRoieHCiKkzC0t9O46Tj8bKjFi7HoViM=";
        // WireGuard non configurato: niente tunnel
        assert_eq!(a.registra_wireguard("u1", "tel1", k1).unwrap(), None);
        assert!(a.salva_wireguard("vpn.fis.it", k1, "168.68.88.0/24", "10.10.1.20-10.10.1.21").unwrap_err().contains("porta"));
        assert!(a.salva_wireguard("vpn.fis.it:51820", "privata?", "168.68.88.0/24", "10.10.1.20-10.10.1.21").unwrap_err().contains("PUBBLICA"));
        a.salva_wireguard("vpn.fis.it:51820", k2, "168.68.88.0/24", "10.10.1.20 – 10.10.1.21").unwrap();
        let c1 = a.registra_wireguard("u1", "tel1", k1).unwrap().unwrap();
        assert_eq!((c1.ip.as_str(), c1.endpoint.as_str(), c1.chiave_server.as_str(), c1.aggiunto), ("10.10.1.20", "vpn.fis.it:51820", k2, false));
        // chi gestisce la VPN lo aggiunge: alla sincronizzazione dopo il telefono lo sa
        a.segna_wireguard("tel1", true).unwrap();
        assert!(a.registra_wireguard("u1", "tel1", k1).unwrap().unwrap().aggiunto);
        // chiave nuova (telefono riattivato): stesso indirizzo, di nuovo da aggiungere
        let c2 = a.registra_wireguard("u1", "tel1", k2).unwrap().unwrap();
        assert_eq!((c2.ip.as_str(), c2.aggiunto), ("10.10.1.20", false));
        // un altro telefono prende l'indirizzo dopo; finiti gli indirizzi, errore chiaro
        let b = a.nuovo_utente("Luca Bianchi", "Tecnico").unwrap();
        let c = a.crea_codice(&b.uuid, "Telefono").unwrap();
        a.attiva(&c, "tel2", "Pixel").unwrap();
        assert_eq!(a.registra_wireguard(&b.uuid, "tel2", k1).unwrap().unwrap().ip, "10.10.1.21");
        let d = a.nuovo_utente("Sara Neri", "Tecnico").unwrap();
        let c = a.crea_codice(&d.uuid, "Telefono").unwrap();
        a.attiva(&c, "tel3", "Moto").unwrap();
        assert!(a.registra_wireguard(&d.uuid, "tel3", k1).unwrap_err().contains("finiti"));
        // un telefono di un altro utente o bloccato non registra niente
        assert!(a.registra_wireguard("u1", "tel2", k1).is_err());
        a.blocca("tel2", true).unwrap();
        assert!(a.registra_wireguard(&b.uuid, "tel2", k1).is_err());
        // tutto vuoto: spento
        a.salva_wireguard("", "", "", "").unwrap();
        assert!(a.wireguard_azienda().is_none());
    }

    #[test]
    fn giro_di_una_nota() {
        let a = ArchivioServer::apri(Db::memory().unwrap()).unwrap();
        attivato(&a);
        a.ricevi(&nota("t1")).unwrap();
        assert_eq!(a.note(&["Inviata"]).unwrap().len(), 1);
        assert_eq!(a.nota("t1").unwrap().unwrap().n.spese[0].esercente, "Made in Italy");
        assert_eq!(a.pdf("t1").unwrap().unwrap(), b"%PDF");
        assert_eq!(a.utenti().unwrap()[0].nome, "Angelo Mandaglio");
        // respinta senza motivo: no
        assert!(a.cambia_stato("t1", "Respinta", "Sara", "").is_err());
        assert_eq!(a.cambia_stato("t1", "Respinta", "Sara", "manca lo scontrino").unwrap(), "Respinta");
        let st = a.stati("u1", "pc1").unwrap();
        assert_eq!((st[0].stato.as_str(), st[0].motivo.as_str()), ("Respinta", "manca lo scontrino"));
        // corretta e inviata di nuovo
        a.ricevi(&nota("t1")).unwrap();
        // c'è da rimborsare: approvata diventa subito «Da rimborsare»
        assert_eq!(a.cambia_stato("t1", "Approvata", "Sara", "").unwrap(), "Da rimborsare");
        assert!(a.ricevi(&nota("t1")).is_err()); // approvata: non si cambia più
        assert_eq!(a.cambia_stato("t1", "Rimborsata", "Amm", "").unwrap(), "Rimborsata");
        assert_eq!(a.storia("t1").unwrap().len(), 5);
        // solo carta aziendale: resta «Approvata», non c'è niente da pagare
        let mut solo_carta = nota("t3");
        solo_carta.rimborso = 0;
        a.ricevi(&solo_carta).unwrap();
        assert_eq!(a.cambia_stato("t3", "Approvata", "Sara", "").unwrap(), "Approvata");
        assert!(a.cambia_stato("t3", "Rimborsata", "Amm", "").is_err());
        // dispositivo bloccato: non invia e non riceve gli stati
        a.blocca("pc1", true).unwrap();
        assert!(a.ricevi(&nota("t2")).is_err_and(|e| notespese_core::invio::dispositivo_bloccato(&e)));
        assert!(a.stati("u1", "pc1").is_err());
        // un altro utente non può usare quel PC né quella nota
        a.blocca("pc1", false).unwrap();
        let mut altra = nota("t1");
        altra.utente = "u2".into();
        assert!(a.ricevi(&altra).is_err());
        assert!(a.stati("u2", "pc1").is_err());
        assert!(a.nuovo_utente("Sara Neri", "Responsabile").is_ok());
        assert!(a.nuovo_utente("sara neri", "Responsabile").is_err());
    }
}
