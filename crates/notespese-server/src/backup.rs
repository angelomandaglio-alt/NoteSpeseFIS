//! **Backup del database del server**, fatto dal server stesso:
//!
//! * una copia al giorno (e quando l'amministratore preme «Backup adesso»),
//!   con `VACUUM INTO`: copia coerente anche mentre il server lavora;
//! * nella cartella `backup` accanto al database, con la data nel nome
//!   (`notespese-server-2026-12-07.db`);
//! * si tengono gli ultimi 30 giorni e il primo di ogni mese per un anno;
//! * se è indicata, ogni copia va anche in una seconda cartella (es. un disco
//!   di rete incluso nei backup aziendali).

use std::path::{Path, PathBuf};

use notespese_core::data::{oggi, Data};
use notespese_core::sqlite::Db;

const PREFISSO: &str = "notespese-server-";

/// Giorni tenuti tutti; poi solo il primo del mese, fino a un anno.
const GIORNI: i64 = 30;
const GIORNI_MENSILI: i64 = 366;

/// Cartella dei backup accanto al database.
pub fn cartella(database: &Path) -> PathBuf {
    database.parent().map(Path::to_path_buf).unwrap_or_default().join("backup")
}

fn nome_file(d: Data) -> String {
    format!("{PREFISSO}{d}.db")
}

/// Data nel nome di un file di backup.
pub fn data_del_file(nome: &str) -> Option<Data> {
    Data::parse(nome.strip_prefix(PREFISSO)?.strip_suffix(".db")?)
}

/// Backup da tenere: ultimi 30 giorni, e il primo di ogni mese per un anno.
pub fn da_tenere(d: Data, oggi: Data) -> bool {
    let eta = oggi.giorni() - d.giorni();
    eta < GIORNI || (d.giorno == 1 && eta < GIORNI_MENSILI)
}

/// Un file di backup: data, percorso, dimensione.
pub struct Copia {
    pub data: Data,
    pub percorso: PathBuf,
    pub byte: u64,
}

/// I backup in una cartella, dal più recente.
pub fn elenco(cartella: &Path) -> Vec<Copia> {
    let mut v: Vec<Copia> = std::fs::read_dir(cartella)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let nome = e.file_name().to_string_lossy().to_string();
            let data = data_del_file(&nome)?;
            Some(Copia { data, percorso: e.path(), byte: e.metadata().map(|m| m.len()).unwrap_or(0) })
        })
        .collect();
    v.sort_by(|a, b| b.data.cmp(&a.data));
    v
}

/// Cancella i backup vecchi (secondo [`da_tenere`]). Ritorna quanti.
pub fn pulisci(cartella: &Path, oggi: Data) -> usize {
    elenco(cartella).into_iter().filter(|c| !da_tenere(c.data, oggi)).filter(|c| std::fs::remove_file(&c.percorso).is_ok()).count()
}

/// Fa il backup di oggi con la connessione `db` (sostituisce quello già
/// fatto oggi), lo copia nella seconda cartella e pulisce i vecchi.
/// Ritorna il file creato.
pub fn fai(db: &Db, database: &Path, seconda: Option<&Path>) -> Result<PathBuf, String> {
    let dir = cartella(database);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cartella dei backup non creata ({}): {e}", dir.display()))?;
    let oggi = oggi();
    let file = dir.join(nome_file(oggi));
    // VACUUM INTO vuole un file che non esiste: si scrive accanto e poi si sostituisce
    let temporaneo = dir.join(format!("{}.tmp", nome_file(oggi)));
    let _ = std::fs::remove_file(&temporaneo);
    let percorso = temporaneo.to_string_lossy().replace('\'', "''");
    db.batch(&format!("VACUUM INTO '{percorso}'"))?;
    if file.exists() {
        std::fs::remove_file(&file).map_err(|e| {
            let _ = std::fs::remove_file(&temporaneo);
            format!("il backup di oggi ({}) è aperto da un altro programma: chiudilo e riprova ({e})", file.display())
        })?;
    }
    std::fs::rename(&temporaneo, &file).map_err(|e| format!("backup non salvato: {e}"))?;
    if let Some(s) = seconda.filter(|s| !s.as_os_str().is_empty()) {
        std::fs::create_dir_all(s).map_err(|e| format!("seconda cartella non raggiungibile ({}): {e}", s.display()))?;
        std::fs::copy(&file, s.join(nome_file(oggi))).map_err(|e| format!("copia nella seconda cartella non riuscita ({}): {e}", s.display()))?;
        pulisci(s, oggi);
    }
    pulisci(&dir, oggi);
    Ok(file)
}

/// Il backup di oggi c'è già?
pub fn fatto_oggi(database: &Path) -> bool {
    cartella(database).join(nome_file(oggi())).exists()
}

/// Thread che fa il backup una volta al giorno, con una sua connessione al
/// database. `seconda` si rilegge ogni volta (si cambia dalle pagine).
pub fn avvia_automatico(database: PathBuf) {
    std::thread::spawn(move || loop {
        if !fatto_oggi(&database) {
            match Db::open(&database) {
                Ok(db) => {
                    let seconda = crate::archivio::ArchivioServer::impostazione_da(&db, "backup_seconda").unwrap_or_default();
                    let seconda = (!seconda.trim().is_empty()).then(|| PathBuf::from(seconda.trim()));
                    match fai(&db, &database, seconda.as_deref()) {
                        Ok(f) => println!("Backup fatto: {}", f.display()),
                        Err(e) => eprintln!("Backup non riuscito: {e}"),
                    }
                }
                Err(e) => eprintln!("Backup non riuscito: {e}"),
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(3600));
    });
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn quali_tenere() {
        let oggi = Data::new(2026, 12, 7).unwrap();
        assert!(da_tenere(Data::new(2026, 12, 7).unwrap(), oggi));
        assert!(da_tenere(Data::new(2026, 11, 8).unwrap(), oggi));
        assert!(!da_tenere(Data::new(2026, 11, 2).unwrap(), oggi));
        assert!(da_tenere(Data::new(2026, 1, 1).unwrap(), oggi));
        assert!(!da_tenere(Data::new(2025, 12, 1).unwrap(), oggi));
        assert_eq!(data_del_file("notespese-server-2026-12-07.db"), Data::new(2026, 12, 7));
        assert_eq!(data_del_file("altro.db"), None);
    }

    #[test]
    fn backup_vero() {
        let dir = std::env::temp_dir().join(format!("ns-backup-{}", notespese_core::id::nuovo()));
        std::fs::create_dir_all(&dir).unwrap();
        let database = dir.join("notespese-server.db");
        let db = Db::open(&database).unwrap();
        db.batch("CREATE TABLE t(x); INSERT INTO t VALUES(42);").unwrap();
        // un backup vecchio da cancellare e uno mensile da tenere
        std::fs::create_dir_all(cartella(&database)).unwrap();
        let vecchio = cartella(&database).join(nome_file(oggi().piu_giorni(-40)));
        std::fs::write(&vecchio, b"x").unwrap();
        let seconda = dir.join("rete");
        let f = fai(&db, &database, Some(&seconda)).unwrap();
        assert!(fatto_oggi(&database));
        let copia = Db::open(&f).unwrap();
        assert_eq!(copia.value("SELECT x FROM t", &[]).unwrap().as_i64(), 42);
        // su Windows un file aperto non si può sostituire: si chiude prima
        drop(copia);
        assert!(seconda.join(f.file_name().unwrap()).exists());
        assert_eq!(vecchio.exists(), da_tenere(oggi().piu_giorni(-40), oggi()));
        // di nuovo lo stesso giorno: sostituisce
        fai(&db, &database, None).unwrap();
        assert_eq!(elenco(&cartella(&database)).iter().filter(|c| c.data == oggi()).count(), 1);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
