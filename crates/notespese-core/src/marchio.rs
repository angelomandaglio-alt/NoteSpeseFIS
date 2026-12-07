//! Il **marchio**: nome dell'azienda, sottotitolo, logo e progettista in un
//! posto solo (come in PERES).
//!
//! Per cambiarlo (vedi `Note Spese – file di assets (logo e icone).xlsx`):
//! * il logo è il file `assets/logo.jpg` (finestra, stampe PDF);
//! * nome, sottotitolo e progettista sono in `marchio_dati.rs`;
//! * le icone del programma sono `assets/notespese.ico` e `notespese_64.png`.
//! Poi si rilancia `build_windows.bat`.

pub use crate::marchio_dati::{ANNO_PROGETTO, AZIENDA, PROGETTISTA, SOTTOTITOLO};

/// Logo (JPEG), lo stesso di PERES.
pub const LOGO: &[u8] = include_bytes!("../../../assets/logo.jpg");

/// Titolo della finestra principale.
pub fn titolo_finestra(programma: &str) -> String {
    format!("{programma} – {SOTTOTITOLO}")
}

/// Riga del progettista, es. `Progettato da Angelo Mandaglio · 2026`.
pub fn progettato_da() -> String {
    format!("Progettato da {PROGETTISTA} · {ANNO_PROGETTO}")
}
