//! **Attiva questo PC** con il codice dato dall'amministratore del server:
//! il PC riceve l'utente del server (UUID e nome) e da quel momento è suo.
//! Si usa alla prima apertura e nelle Impostazioni.

use std::sync::mpsc::{channel, Receiver};

use eframe::egui::{self, RichText};
use notespese_core::db::Archivio;

use crate::ui::{Stato, Tema};

#[derive(Default)]
pub struct Attivazione {
    codice: String,
    /// Indirizzo del server in modifica (`None`: non caricato).
    url: Option<String>,
    in_corso: Option<Receiver<Result<(String, String), String>>>,
}

/// Nome di questo computer (lo vede l'amministratore).
fn nome_pc() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "PC".into())
}

impl Attivazione {
    /// Disegna server, codice e «Attiva». Ritorna true quando il PC è stato attivato.
    pub fn mostra(&mut self, ui: &mut egui::Ui, a: &Archivio, stato: &mut Stato) -> bool {
        let mut fatto = false;
        if let Some(rx) = &self.in_corso {
            match rx.try_recv() {
                Ok(Ok((uuid, nome))) => {
                    self.in_corso = None;
                    if let Some(u) = stato.esito(a.attiva_utente(&uuid, &nome), "") {
                        stato.ok(format!("PC attivato: l'utente è {}", u.nome));
                        self.codice.clear();
                        fatto = true;
                    }
                }
                Ok(Err(e)) => {
                    self.in_corso = None;
                    stato.errore(format!("Attivazione non riuscita: {e}"));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)),
                Err(_) => self.in_corso = None,
            }
        }
        let url = self.url.get_or_insert_with(|| a.server_url().unwrap_or_default());
        let mut attiva = false;
        egui::Grid::new("attivazione").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label("Server");
            ui.add(egui::TextEdit::singleline(url).desired_width(260.0));
            ui.end_row();
            ui.label("Codice");
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.codice)
                        .hint_text("es. 4K7P-92QM")
                        .desired_width(140.0)
                        .font(egui::TextStyle::Monospace),
                );
                attiva = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let pronto = self.codice.chars().filter(|c| c.is_ascii_alphanumeric()).count() == 8 && self.in_corso.is_none();
                attiva |= ui.add_enabled(pronto, egui::Button::new(RichText::new("Attiva").strong())).clicked();
                attiva &= pronto;
                if self.in_corso.is_some() {
                    ui.spinner();
                }
            });
            ui.end_row();
        });
        ui.label(
            RichText::new("Il codice lo crea l'amministratore sul server (Utenti e dispositivi › «Codice per attivare il PC»): vale 10 minuti e una volta sola.")
                .small()
                .color(Tema::INFO),
        );
        if attiva {
            let url = url.trim().trim_end_matches('/').to_string();
            if stato.esito(a.imposta_server_url(&url), "").is_some() {
                let (tx, rx) = channel();
                let (codice, disp, nome) = (self.codice.clone(), a.dispositivo.clone(), nome_pc());
                std::thread::spawn(move || {
                    let _ = tx.send(notespese_core::invio::attiva_dispositivo(&url, &codice, &disp, &nome));
                });
                self.in_corso = Some(rx);
                stato.ok("Attivazione in corso…");
            }
        }
        fatto
    }
}
