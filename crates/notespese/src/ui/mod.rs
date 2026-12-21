//! Classi comuni dell'interfaccia (riprese da PERES dove possibile).
//!
//! | Classe / funzione   | File           | Cosa fa                                           |
//! |---------------------|----------------|---------------------------------------------------|
//! | [`Tema`]            | `tema.rs`      | Colori (blu FIS) e stile – da PERES               |
//! | [`Icone`]           | `icone.rs`     | Icone dei pulsanti e logo FIS – da PERES          |
//! | [`Tabella`]         | `tabella.rs`   | Tabelle con colonne regolabili e frecce – da PERES|
//! | [`CambiaMaiuscole`] | `maiuscole.rs` | MAIUSC+F3 come in Word – da PERES                 |
//! | [`tendina`]         | `tendina.rs`   | Tendine dalle tabelle di riferimento con il +     |
//! | [`copia`]           | `copia.rs`     | Copia e incolla dei codici (come in PERES)        |
//! | [`PulsanteModifica`] | `modifica.rs` | Penna a sinistra delle righe: apre la modifica    |
//! | [`campo_data`]      | `data.rs`      | Data scritta o scelta dal calendario              |
//! | [`Stato`]           | `stato.rs`     | Messaggio nella barra in basso                    |
//! | [`titolo`], [`riquadro`] | `riquadro.rs` | Titolo di pagina, riquadro di compilazione    |
//! | [`sezione`], [`Divisore`] | `divisore.rs` | Parti della pagina in riquadri, altezza regolabile |
//! | [`salva_e_apri_pdf`] | `stampa.rs`   | "Salva con nome" dei PDF e dei file Excel e apertura |
//! | [`pdf_foto`]        | `pdf_foto.rs`  | PDF allegati: ogni pagina diventa una foto (Windows) |

pub mod copia;
mod data;
mod disegni;
mod divisore;
// riprese da PERES: alcune funzioni serviranno nelle prossime pagine
#[allow(dead_code)]
mod icone;
mod maiuscole;
mod modifica;
pub mod pdf_foto;
mod riquadro;
mod stampa;
mod stato;
#[allow(dead_code)]
mod tabella;
#[allow(dead_code)]
mod tema;
pub mod tendina;

pub use data::campo_data;
pub use divisore::{sezione, titolo_sezione, Divisore};
pub use icone::{Icona, Icone};
pub use maiuscole::CambiaMaiuscole;
pub use modifica::PulsanteModifica;
pub use riquadro::{riquadro, titolo};
pub use stampa::{salva_e_apri_excel, salva_e_apri_pdf};
pub use stato::Stato;
pub use tabella::{carica_larghezze, larghezze_da_salvare, AzioneRiga, Tabella};
pub use tema::{grassetto, Tema};
