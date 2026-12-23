//! HTTP minimo (HTTP/1.1, una richiesta per collegamento): quanto basta per
//! le pagine del server e per l'invio delle note dai PC. Niente librerie.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;

use notespese_core::invio::{campi_modulo, decodifica_url};

/// Corpo massimo accettato (una nota con il PDF e le foto ridotte).
const CORPO_MASSIMO: usize = 64 * 1024 * 1024;

pub struct Richiesta {
    pub metodo: String,
    pub percorso: String,
    /// Parametri dopo `?`.
    pub query: Vec<(String, String)>,
    pub intestazioni: Vec<(String, String)>,
    pub corpo: Vec<u8>,
}

impl Richiesta {
    pub fn leggi(s: &mut TcpStream) -> Result<Richiesta, String> {
        let mut r = BufReader::new(s);
        let mut prima = String::new();
        r.read_line(&mut prima).map_err(|e| e.to_string())?;
        let mut parti = prima.split_whitespace();
        let metodo = parti.next().ok_or("richiesta vuota")?.to_string();
        let obiettivo = parti.next().ok_or("richiesta senza percorso")?.to_string();
        let mut intestazioni = Vec::new();
        loop {
            let mut riga = String::new();
            if r.read_line(&mut riga).map_err(|e| e.to_string())? == 0 {
                break;
            }
            let riga = riga.trim_end();
            if riga.is_empty() {
                break;
            }
            if let Some((k, v)) = riga.split_once(':') {
                intestazioni.push((k.trim().to_lowercase(), v.trim().to_string()));
            }
        }
        let lunghezza = intestazioni
            .iter()
            .find(|(k, _)| k == "content-length")
            .and_then(|(_, v)| v.parse::<usize>().ok())
            .unwrap_or(0);
        if lunghezza > CORPO_MASSIMO {
            return Err("richiesta troppo grande".into());
        }
        let mut corpo = vec![0; lunghezza];
        r.read_exact(&mut corpo).map_err(|e| e.to_string())?;
        let (percorso, q) = obiettivo.split_once('?').unwrap_or((&obiettivo, ""));
        Ok(Richiesta { metodo, percorso: decodifica_url(percorso), query: campi_modulo(q), intestazioni, corpo })
    }

    pub fn param(&self, nome: &str) -> String {
        self.query.iter().find(|(k, _)| k == nome).map(|(_, v)| v.clone()).unwrap_or_default()
    }

    /// Campi del modulo inviato (POST).
    pub fn modulo(&self) -> Vec<(String, String)> {
        campi_modulo(&String::from_utf8_lossy(&self.corpo))
    }

    pub fn cookie(&self, nome: &str) -> Option<String> {
        let c = self.intestazioni.iter().find(|(k, _)| k == "cookie")?.1.clone();
        c.split(';').filter_map(|p| p.trim().split_once('=')).find(|(k, _)| *k == nome).map(|(_, v)| decodifica_url(v))
    }
}

pub struct Risposta {
    pub codice: u16,
    pub tipo: &'static str,
    pub corpo: Vec<u8>,
    pub altre: Vec<(String, String)>,
}

impl Risposta {
    pub fn html(corpo: String) -> Risposta {
        Risposta { codice: 200, tipo: "text/html; charset=utf-8", corpo: corpo.into_bytes(), altre: Vec::new() }
    }

    pub fn testo(codice: u16, t: &str) -> Risposta {
        Risposta { codice, tipo: "text/plain; charset=utf-8", corpo: t.as_bytes().to_vec(), altre: Vec::new() }
    }

    pub fn pdf(dati: Vec<u8>, nome: &str) -> Risposta {
        Risposta {
            codice: 200,
            tipo: "application/pdf",
            corpo: dati,
            altre: vec![("Content-Disposition".into(), format!("inline; filename=\"{nome}\""))],
        }
    }

    /// File da scaricare (Excel…).
    pub fn file(dati: Vec<u8>, tipo: &'static str, nome: &str) -> Risposta {
        Risposta { codice: 200, tipo, corpo: dati, altre: vec![("Content-Disposition".into(), format!("attachment; filename=\"{nome}\""))] }
    }

    pub fn apk(dati: Vec<u8>) -> Risposta {
        Risposta {
            codice: 200,
            tipo: "application/vnd.android.package-archive",
            corpo: dati,
            altre: vec![("Content-Disposition".into(), "attachment; filename=\"NoteSpeseFIS.apk\"".into())],
        }
    }

    /// Torna a un'altra pagina (dopo un modulo).
    pub fn vai(dove: &str) -> Risposta {
        Risposta { codice: 303, tipo: "text/plain", corpo: Vec::new(), altre: vec![("Location".into(), dove.to_string())] }
    }

    pub fn con_cookie(mut self, nome: &str, valore: &str) -> Risposta {
        let scade = if valore.is_empty() { "; Max-Age=0" } else { "" };
        self.altre.push(("Set-Cookie".into(), format!("{nome}={valore}; Path=/; HttpOnly; SameSite=Strict{scade}")));
        self
    }

    pub fn scrivi(&self, s: &mut TcpStream) -> std::io::Result<()> {
        let stato = match self.codice {
            200 => "OK",
            303 => "See Other",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            409 => "Conflict",
            _ => "Error",
        };
        let mut t = format!(
            "HTTP/1.1 {} {stato}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
            self.codice,
            self.tipo,
            self.corpo.len()
        );
        for (k, v) in &self.altre {
            t.push_str(&format!("{k}: {v}\r\n"));
        }
        t.push_str("\r\n");
        s.write_all(t.as_bytes())?;
        s.write_all(&self.corpo)?;
        s.flush()
    }
}
