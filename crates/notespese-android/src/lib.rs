//! **Ponte tra l'app Android e la libreria comune** (`notespese-core`).
//!
//! L'app (Kotlin, Compose) chiama una sola funzione nativa:
//! `Nucleo.chiama(comando, argomenti): String`. Gli argomenti sono in
//! formato modulo (`chiave=valore&…`, codifica URL); la risposta è
//! `ok` oppure `errore` sulla prima riga, poi il contenuto.
//!
//! Così tutto quello che fa il PC (database, sincronizzazione, regole,
//! PDF, lettura degli scontrini) gira uguale sul telefono, senza riscriverlo
//! in Kotlin. Il ponte JNI è scritto a mano (tre funzioni della JVM), senza
//! librerie in più.

mod commesse;
mod impostazioni;
mod nota;
mod percorsi;
mod spese;

use std::path::PathBuf;
use std::sync::Mutex;

use notespese_core::db::Archivio;
use notespese_core::invio::campi_modulo;

/// L'archivio aperto. SQLite è sicuro tra i thread; il `Mutex` fa passare
/// una chiamata alla volta.
struct Aperto {
    archivio: Archivio,
    database: PathBuf,
}
unsafe impl Send for Aperto {}

static APERTO: Mutex<Option<Aperto>> = Mutex::new(None);

fn campo(campi: &[(String, String)], nome: &str) -> String {
    campi.iter().find(|(k, _)| k == nome).map(|(_, v)| v.clone()).unwrap_or_default()
}

/// Esegue un comando e ritorna la risposta (`ok\n…` o `errore\n…`).
pub fn esegui(comando: &str, argomenti: &str) -> String {
    match esegui_comando(comando, &campi_modulo(argomenti)) {
        Ok(t) => format!("ok\n{t}"),
        Err(e) => format!("errore\n{e}"),
    }
}

fn esegui_comando(comando: &str, a: &[(String, String)]) -> Result<String, String> {
    let mut g = APERTO.lock().map_err(|_| "archivio bloccato".to_string())?;
    if comando == "apri" {
        let cartella = PathBuf::from(campo(a, "cartella"));
        std::fs::create_dir_all(&cartella).map_err(|e| e.to_string())?;
        let database = cartella.join("notespese.db");
        let mut archivio = Archivio::apri(&database)?;
        if let Some(u) = archivio.utente()? {
            archivio.autore = u.uuid;
        }
        *g = Some(Aperto { archivio, database });
        return Ok(String::new());
    }
    // QR di attivazione inquadrato: server, codice, utente
    if comando == "leggi_qr" {
        let q = notespese_core::invio::leggi_qr_attivazione(&campo(a, "testo"))
            .ok_or("questo QR non è di Note Spese: inquadra quello nella pagina Utenti e dispositivi del server")?;
        return Ok(format!("server={}&codice={}&utente={}", enc(&q.server), enc(&q.codice), enc(&q.utente)));
    }
    let ap = g.as_mut().ok_or("archivio non aperto")?;
    let ar = &mut ap.archivio;
    match comando {
        // chi è, se è attivato, server
        "stato" => {
            let u = ar.utente()?;
            Ok(format!(
                "nome={}&uuid={}&attivato={}&server={}&dispositivo={}",
                enc(&u.as_ref().map(|u| u.nome.clone()).unwrap_or_default()),
                enc(&u.map(|u| u.uuid).unwrap_or_default()),
                if ar.utente_dal_server()? { "1" } else { "0" },
                enc(&ar.server_url()?),
                enc(&ar.dispositivo),
            ))
        }
        // attivazione con il codice dato dall'amministratore
        "attiva" => {
            let server = campo(a, "server");
            ar.imposta_server_url(&server)?;
            let url = ar.server_url()?;
            let (uuid, nome) = notespese_core::invio::attiva_dispositivo(&url, &campo(a, "codice"), &ar.dispositivo, &campo(a, "nome"))?;
            let u = ar.attiva_utente(&uuid, &nome)?;
            ar.autore = u.uuid.clone();
            Ok(format!("nome={}", enc(&u.nome)))
        }
        // trasferte: una per riga, campi separati da TAB
        "trasferte" => {
            let mut out = String::new();
            for (t, numero) in ar.tutte_le_trasferte(true)? {
                let spese = ar.spese(&t.uuid)?;
                let (privato, carta) = ar.totali_spese(&t.uuid)?;
                let luogo = ar.commesse(true)?.into_iter().find(|c| c.uuid == t.commessa).map(|c| c.luogo).unwrap_or_default();
                out.push_str(
                    &[
                        t.uuid.clone(),
                        numero,
                        luogo,
                        t.paese.clone(),
                        t.partenza.formato_it(),
                        t.ritorno.map(|r| r.formato_it()).unwrap_or_default(),
                        t.stato.nome().to_string(),
                        spese.len().to_string(),
                        (privato + carta).to_string(),
                        ar.stato_server(&t.uuid)?.map(|s| s.stato).unwrap_or_default(),
                    ]
                    .map(|x| x.replace(['\t', '\n'], " "))
                    .join("\t"),
                );
                out.push('\n');
            }
            Ok(out)
        }
        // sincronizzazione completa (dati, foto, stato delle note)
        "sincronizza" => {
            let url = ar.server_url()?;
            let database = ap.database.clone();
            // la sincronizzazione apre una sua connessione: si lascia il lucchetto
            drop(g);
            let e = notespese_core::sincro::sincronizza(&database, &url)?;
            Ok(e.testo())
        }
        // invio della nota spese al server (come «Invia al server» sul PC)
        "invia_nota" => {
            let trasferta = campo(a, "trasferta");
            if let Some(perche) = nota::perche_non_inviabile(ar, &trasferta)? {
                return Err(perche);
            }
            let url = ar.server_url()?;
            let n = notespese_core::invio::nota_della_trasferta(ar, &trasferta)?;
            // la rete senza il lucchetto: intanto l'app resta usabile
            drop(g);
            notespese_core::invio::invia_nota(&url, &n)?;
            let g = APERTO.lock().map_err(|_| "archivio bloccato".to_string())?;
            let ap = g.as_ref().ok_or("archivio non aperto")?;
            ap.archivio.segna_inviata(&trasferta)?;
            Ok(String::new())
        }
        altro => spese::esegui(ar, altro, a)
            .or_else(|| nota::esegui(ar, altro, a))
            .or_else(|| impostazioni::esegui(ar, altro, a))
            .or_else(|| commesse::esegui(ar, altro, a))
            .or_else(|| percorsi::esegui(ar, altro, a))
            .unwrap_or_else(|| Err(format!("comando sconosciuto: {altro}"))),
    }
}

fn enc(t: &str) -> String {
    notespese_core::invio::codifica_url(t)
}

// ----------------------------------------------------------------------
// JNI: `it.fis.notespese.Nucleo.chiama(String, String): String`
// ----------------------------------------------------------------------

#[cfg(target_os = "android")]
mod jni {
    use std::ffi::{c_char, c_void, CStr, CString};

    type Env = *mut *const *const c_void;
    type JString = *mut c_void;

    // posizioni nella tabella delle funzioni della JVM (JNINativeInterface)
    const NEW_STRING_UTF: usize = 167;
    const GET_STRING_UTF_CHARS: usize = 169;
    const RELEASE_STRING_UTF_CHARS: usize = 170;

    unsafe fn funzione(env: Env, i: usize) -> *const c_void {
        *(*env).add(i)
    }

    unsafe fn leggi(env: Env, s: JString) -> String {
        if s.is_null() {
            return String::new();
        }
        let get: extern "system" fn(Env, JString, *mut u8) -> *const c_char = std::mem::transmute(funzione(env, GET_STRING_UTF_CHARS));
        let rel: extern "system" fn(Env, JString, *const c_char) = std::mem::transmute(funzione(env, RELEASE_STRING_UTF_CHARS));
        let p = get(env, s, std::ptr::null_mut());
        if p.is_null() {
            return String::new();
        }
        let t = CStr::from_ptr(p).to_string_lossy().to_string();
        rel(env, s, p);
        t
    }

    unsafe fn nuova(env: Env, t: &str) -> JString {
        let new: extern "system" fn(Env, *const c_char) -> JString = std::mem::transmute(funzione(env, NEW_STRING_UTF));
        let c = CString::new(t.replace('\0', " ")).unwrap_or_default();
        new(env, c.as_ptr())
    }

    #[no_mangle]
    pub unsafe extern "system" fn Java_it_fis_notespese_Nucleo_chiama(env: Env, _classe: *mut c_void, comando: JString, argomenti: JString) -> JString {
        let c = leggi(env, comando);
        let a = leggi(env, argomenti);
        let r = std::panic::catch_unwind(|| super::esegui(&c, &a)).unwrap_or_else(|_| "errore\nerrore interno".to_string());
        nuova(env, &r)
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn comandi() {
        assert!(esegui("stato", "").starts_with("errore"));
        let dir = std::env::temp_dir().join(format!("ns-android-{}", notespese_core::id::nuovo()));
        let r = esegui("apri", &format!("cartella={}", notespese_core::invio::codifica_url(&dir.to_string_lossy())));
        assert_eq!(r, "ok\n");
        let s = esegui("stato", "");
        assert!(s.starts_with("ok\n") && s.contains("attivato=0"), "{s}");
        assert_eq!(esegui("trasferte", ""), "ok\n");
        assert!(esegui("sincronizza", "").starts_with("errore"));
        assert!(esegui("boh", "").starts_with("errore\ncomando sconosciuto"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
