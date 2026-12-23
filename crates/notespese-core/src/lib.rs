//! # notespese-core
//!
//! Libreria di **Note Spese FIS**: note spese e ore di trasferta.
//! Contiene tutto tranne l'interfaccia: si compila e si prova senza finestre,
//! e domani la stessa libreria andrà sul telefono Android.
//!
//! | Modulo          | Cosa contiene                                                  |
//! |-----------------|----------------------------------------------------------------|
//! | [`sqlite`]      | `Db`: accesso a SQLite (lo stesso di PERES, transazioni annidabili) |
//! | [`db`]          | `Archivio`: il file `notespese.db`, schema e versioni         |
//! | [`modelli`]     | Commessa, Trasferta, Spesa, BloccoOrario, Assenza, Voce…      |
//! | [`id`]          | Identificativi univoci universali (UUID)                       |
//! | [`data`]        | Date e orari senza librerie esterne                            |
//! | [`calendario`]  | Feriale, sabato o festivo (festività italiane, patrono)        |
//! | [`fuso`]        | Fusi orari e ora legale dei paesi                              |
//! | [`ore`]         | Calcolo del foglio ore (ordinarie, viaggio, straordinari…)     |
//! | [`riepilogo_ore`] | Ore e giorni di trasferta per lavoratore e periodo           |
//! | [`documenti`]   | Stampe PDF: daily report                                       |
//! | [`pdf`]         | `DocumentoPdf`: scrittura dei PDF (da PERES)                   |
//! | [`png`], [`jpeg`], [`immagine`], [`deflate`] | Immagini e compressione (da PERES) |
//! | [`impronta`]    | Impronta SHA-256 dei giustificativi                            |
//! | [`jpeg_codifica`] | Copia leggera delle foto in JPEG                             |
//! | [`qr`]          | Lettura dei codici QR dalle foto                               |
//! | [`qr_fiscale`]  | Dati fiscali nei QR degli scontrini (per paese)                |
//! | [`xlsx`]        | File Excel (nota spese)                                        |
//! | [`lettura`]     | Dati della spesa dal testo dello scontrino (OCR)              |
//! | [`ocr`]         | Lettura del testo delle foto con Tesseract                     |
//! | [`cambi`]       | Cambi di riferimento (BCE, banche centrali) e indicativi       |
//! | [`marchio`]     | Nome dell'azienda, sottotitolo, progettista                   |

// Su Windows e Android il motore SQLite viene da libsqlite3-sys (compilato dentro).
#[cfg(any(windows, target_os = "android"))]
extern crate libsqlite3_sys;

pub mod aci;
pub mod app_telefono;
pub mod banca;
pub mod calendario;
pub mod cambi;
pub mod data;
pub mod db;
pub mod deflate;
pub mod distanze;
pub mod documenti;
pub mod fuso;
pub mod id;
pub mod immagine;
pub mod impronta;
pub mod invio;
pub mod jpeg;
pub mod jpeg_codifica;
pub mod lettura;
pub mod marchio;
pub mod marchio_dati;
pub mod modelli;
pub mod ocr;
pub mod ore;
pub mod riepilogo_ore;
pub mod pdf;
pub mod png;
pub mod qr;
pub mod qr_scrittura;
pub mod qr_fiscale;
pub mod sincro;
pub mod sqlite;
pub mod wallet;
pub mod wireguard;
pub mod xlsx;
pub mod xlsx_lettura;

/// Nome del programma (provvisorio: il nome definitivo è un punto aperto).
pub const APP_NAME: &str = "Note Spese FIS";
/// Sottotitolo.
pub const APP_SUBTITLE: &str = marchio::SOTTOTITOLO;
/// Versione.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
