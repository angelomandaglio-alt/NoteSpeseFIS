//! ApriNoteSpese.exe – per i responsabili e l'amministrazione: trova il server
//! di Note Spese e ne apre le pagine nel browser, senza scrivere l'indirizzo.
//!
//! 1. prova l'ultimo indirizzo trovato (funziona anche fuori sede, nella VPN);
//! 2. altrimenti cerca il server sulla rete dell'ufficio (come «Cerca il
//!    server» del telefono, porta UDP 8079);
//! 3. apre il browser; se non lo trova lo dice e permette di riprovare.
//!
//! Non si installa: si copia dove si vuole (es. sul Desktop) e si fa doppio clic.

#![cfg_attr(windows, windows_subsystem = "windows")]

use notespese_core::invio;
use std::path::PathBuf;
use std::time::Duration;

/// Dove si ricorda l'ultimo indirizzo trovato.
fn file_ultimo() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(base).join("FIS").join("NoteSpese").join("server-pagine.txt"))
}

fn ultimo() -> Option<String> {
    let t = std::fs::read_to_string(file_ultimo()?).ok()?;
    let t = t.trim().to_string();
    t.starts_with("http://").then_some(t)
}

fn ricorda(url: &str) {
    if let Some(f) = file_ultimo() {
        if let Some(c) = f.parent() {
            let _ = std::fs::create_dir_all(c);
        }
        let _ = std::fs::write(f, url);
    }
}

/// L'indirizzo del server: prima l'ultimo noto, poi la ricerca in rete.
fn trova() -> Option<String> {
    if let Some(u) = ultimo() {
        if invio::risponde(&u, Duration::from_millis(1500)) {
            return Some(u);
        }
    }
    let trovati = invio::cerca_server(&invio::broadcast_di_questo_pc(), Duration::from_millis(2500));
    let primo = trovati.into_iter().next()?;
    ricorda(&primo);
    Some(primo)
}

fn apri_browser(url: &str) -> bool {
    #[cfg(windows)]
    {
        // rundll32 apre il browser predefinito senza finestre nere
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn().is_ok()
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().is_ok()
    }
}

#[cfg(windows)]
mod finestra {
    use std::ffi::c_void;
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(h: *mut c_void, testo: *const u16, titolo: *const u16, tipo: u32) -> i32;
    }
    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    /// Messaggio con «Riprova» e «Annulla»: true se si sceglie Riprova.
    pub fn riprova(testo: &str) -> bool {
        const MB_RETRYCANCEL: u32 = 0x5;
        const MB_ICONINFORMATION: u32 = 0x40;
        const IDRETRY: i32 = 4;
        let (t, ti) = (w(testo), w("Note Spese FIS"));
        unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), ti.as_ptr(), MB_RETRYCANCEL | MB_ICONINFORMATION) == IDRETRY }
    }
}
#[cfg(not(windows))]
mod finestra {
    pub fn riprova(testo: &str) -> bool {
        eprintln!("{testo}");
        false
    }
}

const NON_TROVATO: &str = "Non trovo il server di Note Spese.\n\n\
In ufficio: il PC deve essere sulla rete aziendale e il server acceso.\n\
Fuori sede: accendi prima la VPN (WireGuard).\n\n\
Se non si trova ancora, chiedi l'indirizzo all'amministratore.";

fn main() {
    loop {
        match trova() {
            Some(url) => {
                if !apri_browser(&format!("{}/", url.trim_end_matches('/'))) {
                    finestra::riprova(&format!("Il server è {url}, ma non riesco ad aprire il browser: scrivi questo indirizzo nel browser."));
                }
                return;
            }
            None => {
                if !finestra::riprova(NON_TROVATO) {
                    return;
                }
            }
        }
    }
}
