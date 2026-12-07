//! Classe [`Stato`]: il messaggio nella barra in basso.

/// Messaggio nella barra in basso (esito dell'ultima operazione).
#[derive(Default)]
pub struct Stato {
    pub testo: String,
    pub errore: bool,
}

impl Stato {
    pub fn ok(&mut self, t: impl Into<String>) {
        self.testo = t.into();
        self.errore = false;
    }

    pub fn errore(&mut self, t: impl Into<String>) {
        self.testo = t.into();
        self.errore = true;
    }

    /// Mostra l'esito di un'operazione: messaggio `ok` o l'errore.
    pub fn esito<T>(&mut self, r: Result<T, String>, ok: &str) -> Option<T> {
        match r {
            Ok(v) => {
                self.ok(ok);
                Some(v)
            }
            Err(e) => {
                self.errore(e);
                None
            }
        }
    }
}
