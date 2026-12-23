//! Una classe per pagina.
//!
//! | Classe              | File           | Pagina                                   |
//! |---------------------|----------------|------------------------------------------|
//! | [`PaginaCommesse`]  | `commesse.rs`  | Commesse e loro trasferte (note spese)   |
//! | [`PaginaSpese`]     | `spese.rs`     | Spese della trasferta                    |
//! | `Allegati`          | `giustificativi.rs` | Foto degli scontrini della spesa    |
//! | [`PaginaCarta`]     | `carta.rs`     | Estratto conto della carta aziendale     |
//! | [`PaginaRimborsi`]  | `rimborsi.rs`  | Resoconto delle note inviate e dei rimborsi |
//! | `SezioneChilometri` | `chilometri.rs`| Rimborsi chilometrici (auto propria)     |
//! | `PaginaAuto`        | `auto.rs`      | Impostazioni: auto propria e tabelle ACI |
//! | [`PaginaFoglioOre`] | `foglio_ore.rs`| Viaggi, lavoro e ore calcolate           |
//! | [`PaginaOreTrasferta`] | `ore_trasferta.rs` | Ore e giorni di trasferta per periodo |
//! | [`PaginaAssenze`]   | `assenze.rs`   | Ferie e permessi                         |
//! | [`PaginaElenchi`]   | `elenchi.rs`   | Impostazioni: tabelle di riferimento     |
//! | `PaginaCodici`      | `paesi_valute.rs` | Impostazioni: paesi e valute          |
//! | [`scegli_trasferta`]| `scelta_trasferta.rs` | Tendina della trasferta           |
//! | [`Conferma`]        | `conferma.rs`  | Domanda Sì/No prima di cancellare         |

mod assenze;
mod attivazione;
mod auto;
mod carta;
mod chilometri;
mod commesse;
mod conferma;
mod elenchi;
mod carte_aziendali;
mod festivi;
mod pulizia;
mod foglio_ore;
mod ore_trasferta;
mod giustificativi;
mod paesi_valute;
mod rimborsi;
mod scelta_trasferta;
mod spese;

pub use assenze::PaginaAssenze;
pub use attivazione::Attivazione;
pub use carta::PaginaCarta;
pub use commesse::PaginaCommesse;
pub use elenchi::PaginaElenchi;
pub use foglio_ore::PaginaFoglioOre;
pub use ore_trasferta::PaginaOreTrasferta;
pub use rimborsi::PaginaRimborsi;
pub use spese::PaginaSpese;

pub use conferma::{finestra_conferma, Conferma};
pub use scelta_trasferta::scegli_trasferta;
