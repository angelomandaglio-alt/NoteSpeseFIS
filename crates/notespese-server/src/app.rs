//! **App dei telefoni dal server**: l'ultimo APK sta nella cartella
//! `app-telefono` accanto al database. Ci arriva con «Scarica da GitHub»
//! (pagina Server e backup) o copiandolo a mano. I telefoni, quando
//! sincronizzano, chiedono la versione e la scaricano dal server sulla rete
//! locale.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use notespese_core::app_telefono::versione_apk;

/// Dove GitHub pubblica l'ultima versione (release «ultima-versione»).
pub const URL_GITHUB: &str = "https://github.com/angelomandaglio-alt/NoteSpeseFIS/releases/download/ultima-versione/NoteSpeseFIS.apk";
const NOME: &str = "NoteSpeseFIS.apk";

/// L'APK pronto per i telefoni.
#[derive(Clone)]
pub struct Apk {
    pub codice: i64,
    pub nome: String,
    pub dati: Arc<Vec<u8>>,
    pub file: PathBuf,
}

pub fn cartella(database: &Path) -> PathBuf {
    database.parent().map(Path::to_path_buf).unwrap_or_default().join("app-telefono")
}

// letto una volta sola finché il file non cambia (data e dimensione)
static LETTO: Mutex<Option<(std::time::SystemTime, u64, Apk)>> = Mutex::new(None);

/// L'APK della cartella, se c'è ed è valido.
pub fn apk(database: &Path) -> Result<Option<Apk>, String> {
    let file = cartella(database).join(NOME);
    let Ok(m) = std::fs::metadata(&file) else { return Ok(None) };
    let quando = m.modified().map_err(|e| e.to_string())?;
    let mut g = LETTO.lock().map_err(|_| "app bloccata".to_string())?;
    if let Some((q, l, a)) = g.as_ref() {
        if *q == quando && *l == m.len() && a.file == file {
            return Ok(Some(a.clone()));
        }
    }
    let dati = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (codice, nome) = versione_apk(&dati).map_err(|e| format!("{}: {e}", file.display()))?;
    let a = Apk { codice, nome, dati: Arc::new(dati), file };
    *g = Some((quando, m.len(), a.clone()));
    Ok(Some(a))
}

/// Scarica l'ultima versione da GitHub con `curl` (c'è in Windows 10 e 11),
/// controlla che sia un'app valida e la mette al posto della vecchia.
pub fn scarica_da_github(database: &Path) -> Result<Apk, String> {
    let c = cartella(database);
    std::fs::create_dir_all(&c).map_err(|e| e.to_string())?;
    let nuovo = c.join("scaricato.tmp");
    let r = std::process::Command::new("curl")
        .args(["-sSfL", "--max-time", "600", "-o"])
        .arg(&nuovo)
        .arg(URL_GITHUB)
        .output()
        .map_err(|e| format!("curl non trovato: {e}"))?;
    if !r.status.success() {
        let _ = std::fs::remove_file(&nuovo);
        return Err(format!("download non riuscito: {}", String::from_utf8_lossy(&r.stderr).trim()));
    }
    let dati = std::fs::read(&nuovo).map_err(|e| e.to_string())?;
    if let Err(e) = versione_apk(&dati) {
        let _ = std::fs::remove_file(&nuovo);
        return Err(format!("il file scaricato non è l'app: {e}"));
    }
    std::fs::rename(&nuovo, c.join(NOME)).map_err(|e| e.to_string())?;
    apk(database)?.ok_or_else(|| "app non trovata dopo il download".into())
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn nessuna_app_o_app_sbagliata() {
        let d = std::env::temp_dir().join(format!("ns-app-{}", std::process::id()));
        let db = d.join("server.db");
        assert!(apk(&db).unwrap().is_none());
        std::fs::create_dir_all(cartella(&db)).unwrap();
        std::fs::write(cartella(&db).join(NOME), b"non sono un apk").unwrap();
        assert!(apk(&db).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
