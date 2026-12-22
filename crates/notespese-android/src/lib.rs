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
mod wallet;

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
/// Identificativo fisso del telefono (ANDROID_ID), dato all'apertura.
static APPARECCHIO: Mutex<String> = Mutex::new(String::new());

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
        if let Ok(mut x) = APPARECCHIO.lock() {
            *x = campo(a, "apparecchio");
        }
        let mut archivio = Archivio::apri(&database)?;
        archivio.usa_apparecchio(&campo(a, "apparecchio"))?;
        if let Some(u) = archivio.utente()? {
            archivio.autore = u.uuid;
        }
        *g = Some(Aperto { archivio, database });
        return Ok(String::new());
    }
    // collegamento sicuro: conti che non toccano l'archivio
    if comando == "impronta_chiave" {
        return Ok(notespese_core::wireguard::impronta_chiave(&campo(a, "chiave")));
    }
    if comando == "wireguard_config" {
        let c = notespese_core::wireguard::ConfigWg::decodifica(&campo(a, "config")).ok_or("dati del collegamento sicuro non validi")?;
        return Ok(c.wg_quick(&campo(a, "privata")));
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
                let commessa = ar.commesse(true)?.into_iter().find(|c| c.uuid == t.commessa);
                let luogo = commessa.as_ref().map(|c| c.luogo.clone()).unwrap_or_default();
                let cliente = match &commessa { Some(c) => ar.nome_cliente(c), None => String::new() };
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
                        cliente,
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
            let dispositivo = ar.dispositivo.clone();
            drop(g);
            let mut esito = notespese_core::sincro::sincronizza(&database, &url);
            // server non trovato (es. indirizzo dell'hotspot cambiato): lo si cerca
            // sulla rete e, se è da un'altra parte, si riprova lì
            let mut nuovo = String::new();
            if esito.as_ref().is_err_and(|e| notespese_core::invio::server_non_raggiungibile(e)) {
                let trovati = notespese_core::invio::cerca_server(&broadcast(a), std::time::Duration::from_millis(1500));
                if let Some(t) = trovati.into_iter().find(|t| *t != url) {
                    esito = notespese_core::sincro::sincronizza(&database, &t);
                    if esito.is_ok() {
                        let g = APERTO.lock().map_err(|_| "archivio bloccato".to_string())?;
                        if let Some(ap) = g.as_ref() {
                            ap.archivio.imposta_server_url(&t)?;
                        }
                        nuovo = t;
                    }
                }
            }
            match esito {
                Ok(e) if !nuovo.is_empty() => Ok(format!("{} (server trovato in rete: {nuovo})", e.testo())),
                Ok(e) => Ok(e.testo()),
                // l'ufficio ha bloccato il telefono (perso, o attivato su uno
                // nuovo): via i dati dal telefono, quelli inviati restano sul server
                Err(e) if notespese_core::invio::dispositivo_bloccato(&e) => {
                    let mut g = APERTO.lock().map_err(|_| "archivio bloccato".to_string())?;
                    *g = None;
                    let cartella = database.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
                    cancella_dati(&cartella)?;
                    let mut archivio = Archivio::apri(&database)?;
                    archivio.usa_apparecchio(&APPARECCHIO.lock().map(|x| x.clone()).unwrap_or_default())?;
                    *g = Some(Aperto { archivio, database });
                    Err(format!("bloccato:{}", id_breve(&dispositivo)))
                }
                Err(e) => Err(e),
            }
        }
        // c'è una versione dell'app più nuova sul server?
        "versione_app" => {
            let url = ar.server_url()?;
            let utente = ar.utente()?.map(|u| u.uuid).unwrap_or_default();
            let dispositivo = ar.dispositivo.clone();
            drop(g);
            let (codice, nome, scarica) = notespese_core::invio::versione_app(&url, &utente, &dispositivo)?;
            Ok(format!("codice={codice}&nome={}&scarica={}", enc(&nome), enc(&scarica)))
        }
        // collegamento sicuro: la chiave pubblica del telefono al server, i dati del tunnel indietro
        "wireguard_registra" => {
            let url = ar.server_url()?;
            let utente = ar.utente()?.map(|u| u.uuid).unwrap_or_default();
            if utente.is_empty() {
                return Err("telefono non attivato".into());
            }
            let dispositivo = ar.dispositivo.clone();
            drop(g);
            Ok(match notespese_core::wireguard::registra(&url, &utente, &dispositivo, &campo(a, "pubblica"))? {
                Some(c) => c.codifica(),
                None => "nessuno".into(),
            })
        }
        // cerca il server sulla rete e, se lo trova, ne salva l'indirizzo
        "cerca_server" => {
            drop(g);
            let trovati = notespese_core::invio::cerca_server(&broadcast(a), std::time::Duration::from_millis(2000));
            let primo = trovati.first().cloned().ok_or(
                "nessun server trovato su questa rete: il PC del server deve essere acceso e sulla stessa rete (stesso Wi-Fi, hotspot del telefono o cavo). Se la rete isola i dispositivi, usa l'hotspot del telefono",
            )?;
            let g = APERTO.lock().map_err(|_| "archivio bloccato".to_string())?;
            g.as_ref().ok_or("archivio non aperto")?.archivio.imposta_server_url(&primo)?;
            Ok(format!("server={}&altri={}", enc(&primo), trovati.len() - 1))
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
            .or_else(|| wallet::esegui(ar, altro, a))
            .unwrap_or_else(|| Err(format!("comando sconosciuto: {altro}"))),
    }
}

/// Cancella tutto quello che c'è nella cartella dei dati (database, foto).
fn cancella_dati(cartella: &std::path::Path) -> Result<(), String> {
    if cartella.as_os_str().is_empty() {
        return Err("cartella dei dati sconosciuta".into());
    }
    for v in std::fs::read_dir(cartella).map_err(|e| e.to_string())?.flatten() {
        let p = v.path();
        let r = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        r.map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

/// ID del dispositivo da leggere al telefono con l'ufficio (es. NS-7F3A-21C9).
fn id_breve(uuid: &str) -> String {
    let h: String = uuid.chars().filter(char::is_ascii_hexdigit).take(8).collect::<String>().to_uppercase();
    if h.len() < 8 { return uuid.to_string(); }
    format!("NS-{}-{}", &h[..4], &h[4..])
}

/// Indirizzi di broadcast delle reti locali, dati dall'app (es. Wi-Fi).
fn broadcast(a: &[(String, String)]) -> Vec<String> {
    campo(a, "broadcast").split(',').filter(|s| !s.trim().is_empty()).map(str::to_string).collect()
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

#[cfg(test)]
mod prove_blocco {
    #[test]
    fn telefono_bloccato_cancella_i_dati() {
        assert_eq!(super::id_breve("7f3a21c9-0000-4000-8000-000000000000"), "NS-7F3A-21C9");
        let c = std::env::temp_dir().join(format!("ns-blocco-{}", std::process::id()));
        std::fs::create_dir_all(c.join("foto")).unwrap();
        std::fs::write(c.join("notespese.db"), b"x").unwrap();
        std::fs::write(c.join("foto").join("a.jpg"), b"x").unwrap();
        super::cancella_dati(&c).unwrap();
        assert_eq!(std::fs::read_dir(&c).unwrap().count(), 0);
        assert!(super::cancella_dati(std::path::Path::new("")).is_err());
        std::fs::remove_dir_all(&c).unwrap();
    }
}
