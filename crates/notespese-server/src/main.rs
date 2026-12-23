//! **Server di Note Spese FIS** (prova sul PC).
//!
//! Riceve le note spese dai PC (`/api/nota`), restituisce il loro stato
//! (`/api/stati`) e mostra le pagine web per amministratore, responsabili e
//! amministrazione. Un solo programma, senza librerie esterne: il database è
//! SQLite come nell'app.
//!
//! Avvio: `notespese-server.exe [--porta 8080] [--db percorso\server.db]`,
//! poi nel browser `http://localhost:8080`. Ascolta su tutta la rete (i
//! telefoni sullo stesso Wi-Fi, sull'hotspot o col cavo lo trovano da soli,
//! con la ricerca UDP sulla porta 8079). Con `--solo-questo-pc` ascolta
//! solo su 127.0.0.1.

mod app;
mod archivio;
mod backup;
mod commesse;
mod http;
mod pagine;
mod password;
mod ore;
mod ruoli;

use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use archivio::ArchivioServer;
use http::{Richiesta, Risposta};
use notespese_core::invio::{codifica_stati, codifica_url, NotaInviata};
use pagine::Ruolo;
use ruoli::Permesso;

fn cartella_dati() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(p) => PathBuf::from(p).join("FIS").join("NoteSpeseServer"),
        None => PathBuf::from("."),
    }
}

fn main() {
    let argomenti: Vec<String> = std::env::args().collect();
    let valore = |nome: &str| argomenti.iter().position(|a| a == nome).and_then(|i| argomenti.get(i + 1)).cloned();
    // di base aperto alla rete (telefoni sul Wi-Fi, hotspot, cavo);
    // «--solo-questo-pc» lo chiude ai soli programmi di questo PC
    let rete = !argomenti.iter().any(|a| a == "--solo-questo-pc");
    let indirizzo_ascolto = if rete { "0.0.0.0" } else { "127.0.0.1" };
    let percorso = valore("--db").map(PathBuf::from).unwrap_or_else(|| cartella_dati().join("notespese-server.db"));
    if let Some(c) = percorso.parent() {
        let _ = std::fs::create_dir_all(c);
    }
    let archivio = match notespese_core::sqlite::Db::open(&percorso).and_then(ArchivioServer::apri) {
        Ok(mut a) => {
            a.percorso = percorso.clone();
            a
        }
        Err(e) => {
            eprintln!("Database non aperto ({}): {e}", percorso.display());
            std::process::exit(1);
        }
    };
    // password dimenticata da tutti: «--password-provvisoria "Nome Cognome"»
    // dà una provvisoria a quell'utente e chiude (il server può restare acceso)
    if let Some(nome) = valore("--password-provvisoria") {
        let u = archivio.utenti().unwrap_or_default().into_iter().find(|u| u.nome.eq_ignore_ascii_case(nome.trim()) || u.email.eq_ignore_ascii_case(nome.trim()));
        match u.map(|u| archivio.password_provvisoria(&u.uuid)) {
            Some(Ok((u, p))) => {
                println!("Password provvisoria di {}: {p}", u.nome);
                std::process::exit(0);
            }
            Some(Err(e)) => eprintln!("{e}"),
            None => eprintln!("Utente «{nome}» non trovato."),
        }
        std::process::exit(1);
    }
    // porta: «--porta» all'avvio, poi la variabile NOTESPESE_PORTA (container),
    // poi quella scelta nella pagina Server e backup; di base 8080
    let porta: u16 = valore("--porta")
        .or_else(|| std::env::var("NOTESPESE_PORTA").ok())
        .or_else(|| archivio.impostazione("porta_scelta"))
        .and_then(|p| p.trim().parse().ok())
        .filter(|p| *p > 0)
        .unwrap_or(8080);
    // servono alla pagina degli utenti per il QR dei telefoni
    let _ = archivio.imposta("ascolto_porta", &porta.to_string());
    let _ = archivio.imposta("ascolto_rete", if rete { "1" } else { "0" });
    let ascolto = match TcpListener::bind((indirizzo_ascolto, porta)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Porta {porta} non disponibile: {e}\nForse il server è già acceso, oppure la porta è usata da un altro programma: avvialo con --porta 8081 (poi la scegli nella pagina Server e backup).");
            std::process::exit(1);
        }
    };
    let indirizzo = format!("http://localhost:{porta}");
    println!("Note Spese FIS · server di prova");
    println!("Pagine:   {indirizzo}");
    if rete {
        println!("In rete:  {} (i telefoni lo trovano da soli: Impostazioni › Cerca il server)", pagine::indirizzo_telefoni(&archivio));
        rispondi_alle_ricerche(porta);
    } else {
        println!("Solo questo PC (--solo-questo-pc): i telefoni non lo raggiungono.");
    }
    println!("Database: {}", percorso.display());
    println!("Nell'app del PC: Impostazioni › Server = {indirizzo}");
    println!("Backup:   {} (uno al giorno)", backup::cartella(&percorso).display());
    println!("Per spegnerlo chiudi questa finestra.");
    backup::avvia_automatico(percorso.clone());
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", &indirizzo]).spawn();
    }
    for c in ascolto.incoming() {
        let Ok(mut s) = c else { continue };
        let _ = s.set_read_timeout(Some(Duration::from_secs(20)));
        servi(&archivio, &mut s);
    }
}

/// Risponde ai telefoni che cercano il server sulla rete (UDP).
fn rispondi_alle_ricerche(porta: u16) {
    let Ok(u) = std::net::UdpSocket::bind(("0.0.0.0", notespese_core::invio::PORTA_RICERCA)) else {
        eprintln!("Ricerca automatica non attiva (porta UDP {} occupata): sul telefono scrivi l'indirizzo a mano.", notespese_core::invio::PORTA_RICERCA);
        return;
    };
    println!("Ricerca:  attiva sulla porta UDP {}", notespese_core::invio::PORTA_RICERCA);
    std::thread::spawn(move || {
        let mut b = [0u8; 256];
        while let Ok((n, da)) = u.recv_from(&mut b) {
            // nel log: si vede se le ricerche dei telefoni arrivano (utile su Linux/container)
            match notespese_core::invio::rispondi_ricerca(&b[..n], porta) {
                Some(r) => match u.send_to(r.as_bytes(), da) {
                    Ok(_) => println!("Ricerca da {da}: risposto «{r}»"),
                    Err(e) => eprintln!("Ricerca da {da}: risposta non inviata ({e})"),
                },
                None => eprintln!("Pacchetto UDP da {da} ignorato (non è una ricerca di Note Spese)"),
            }
        }
    });
}

fn servi(a: &ArchivioServer, s: &mut TcpStream) {
    let risposta = match Richiesta::leggi(s) {
        // l'app per i telefoni (decine di MB): si manda in un filo a parte,
        // così intanto il server risponde agli altri
        Ok(r) if r.percorso == "/api/app/scarica" => match apk_per(a, &r.param("utente"), &r.param("dispositivo")) {
            Ok(apk) => {
                let Ok(mut s2) = s.try_clone() else { return };
                std::thread::spawn(move || {
                    let _ = s2.set_write_timeout(Some(Duration::from_secs(120)));
                    let _ = Risposta::apk(apk.dati.to_vec()).scrivi(&mut s2);
                });
                return;
            }
            Err(e) => Risposta::testo(403, &e),
        },
        Ok(r) => instrada(a, &r),
        Err(e) => Risposta::testo(400, &e),
    };
    let _ = risposta.scrivi(s);
}

/// L'app per un dispositivo attivato (non bloccato).
fn apk_per(a: &ArchivioServer, utente: &str, dispositivo: &str) -> Result<app::Apk, String> {
    a.controlla_dispositivo(dispositivo, utente)?;
    app::apk(&a.percorso)?.ok_or_else(|| "sul server non c'è l'app dei telefoni".to_string())
}

/// Una richiesta → la sua risposta.
pub fn instrada(a: &ArchivioServer, r: &Richiesta) -> Risposta {
    let modulo = r.modulo();
    let campo = |k: &str| modulo.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    // ---- collegamento dei PC e dei telefoni ----
    match (r.metodo.as_str(), r.percorso.as_str()) {
        ("POST", "/api/nota") => {
            return match NotaInviata::decodifica(&String::from_utf8_lossy(&r.corpo)).and_then(|n| a.ricevi(&n)) {
                Ok(()) => Risposta::testo(200, "ok"),
                Err(e) => Risposta::testo(409, &e),
            };
        }
        ("POST", "/api/stati") => {
            return match a.stati(&campo("utente"), &campo("dispositivo")) {
                Ok(st) => Risposta::testo(200, &codifica_stati(&st)),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        // collegamento sicuro: il telefono manda la sua chiave pubblica WireGuard
        ("POST", "/api/wireguard") => {
            return match a.registra_wireguard(&campo("utente"), &campo("dispositivo"), &campo("pubblica")) {
                Ok(Some(c)) => Risposta::testo(200, &c.codifica()),
                Ok(None) => Risposta::testo(200, "nessuno"),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        ("POST", "/api/attiva") => {
            return match a.attiva(&campo("codice"), &campo("dispositivo"), &campo("nome")) {
                Ok(u) => Risposta::testo(200, &format!("{}\t{}", u.uuid, u.nome)),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        // versione dell'app dei telefoni che il server ha pronta
        ("POST", "/api/app/versione") => {
            return match a.controlla_dispositivo(&campo("dispositivo"), &campo("utente")).and_then(|_| app::apk(&a.percorso)) {
                Ok(Some(x)) => Risposta::testo(200, &format!("codice={}&nome={}&byte={}", x.codice, codifica_url(&x.nome), x.dati.len())),
                Ok(None) => Risposta::testo(200, "codice=0"),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        ("POST", "/api/sincro/invia") => {
            return match a.ricevi_record(&campo("utente"), &campo("dispositivo"), &campo("record")) {
                Ok(n) => Risposta::testo(200, &n.to_string()),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        ("POST", "/api/sincro/ricevi") => {
            return match a.manda_record(&campo("utente"), &campo("dispositivo"), campo("dopo").parse().unwrap_or(0)) {
                Ok(t) => Risposta::testo(200, &t),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        ("POST", "/api/file/mancanti") => {
            return match a.file_mancanti(&campo("utente"), &campo("dispositivo"), &campo("impronte")) {
                Ok(t) => Risposta::testo(200, &t),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        ("POST", "/api/file/invia") => {
            let dati = notespese_core::invio::da_base64(&campo("dati")).unwrap_or_default();
            return match a.ricevi_file(&campo("utente"), &campo("dispositivo"), &campo("impronta"), &dati) {
                Ok(()) => Risposta::testo(200, "ok"),
                Err(e) => Risposta::testo(403, &e),
            };
        }
        ("POST", "/api/file/scarica") => {
            return match a.manda_file(&campo("utente"), &campo("dispositivo"), &campo("impronta")) {
                Ok(d) => Risposta::testo(200, &notespese_core::invio::base64(&d)),
                Err(e) => Risposta::testo(404, &e),
            };
        }
        ("POST", "/entra") => {
            let chi = campo("utente");
            return match a.accedi(&chi, &campo("password")) {
                Ok((gettone, u)) => match Ruolo::di_utente(a, &u) {
                    Some(ruolo) => Risposta::vai(if u.provvisoria { "/password" } else { ruolo.prima_pagina() }).con_cookie("sessione", &gettone),
                    None => {
                        a.esci(&gettone);
                        Risposta::html(pagine::accesso(&format!("Il ruolo «{}» non apre pagine del server (pagina Ruoli).", u.ruolo), &chi))
                    }
                },
                Err(e) => {
                    // un attimo di attesa: chi prova password a caso va piano
                    std::thread::sleep(Duration::from_millis(700));
                    Risposta::html(pagine::accesso(&e, &chi))
                }
            };
        }
        ("GET", "/esci") => {
            if let Some(g) = r.cookie("sessione") {
                a.esci(&g);
            }
            return Risposta::vai("/").con_cookie("sessione", "");
        }
        _ => {}
    }
    // ---- primo accesso: nessuno ha ancora una password per le pagine ----
    let primo = a.serve_primo_accesso();
    #[cfg(test)]
    let primo = primo && r.cookie("ruolo").map_or(true, |c| c.is_empty());
    if primo {
        if r.metodo == "POST" && r.percorso == "/primo" {
            return match a.primo_accesso(&campo("utente"), &campo("nome"), &campo("nuova"), &campo("ripeti")) {
                Ok((gettone, u)) => Risposta::vai(&format!(
                    "/utenti?avviso={}",
                    codifica_url(&format!("Benvenuto {}: d'ora in poi entri scrivendo «{}» e la tua password. Ora dai le password provvisorie agli altri (pulsante nella riga dell'utente).", u.nome, u.nome))
                ))
                .con_cookie("sessione", &gettone),
                Err(e) => Risposta::html(pagine::primo_accesso(&a.candidati_primo_accesso(), &e)),
            };
        }
        return Risposta::html(pagine::primo_accesso(&a.candidati_primo_accesso(), ""));
    }
    // ---- pagine: serve l'accesso (nome e password) ----
    let gettone = r.cookie("sessione").unwrap_or_default();
    let ruolo = a.sessione(&gettone).and_then(|u| Ruolo::di_utente(a, &u));
    // nelle prove automatiche si entra anche con il solo ruolo
    #[cfg(test)]
    let ruolo = ruolo.or_else(|| r.cookie("ruolo").and_then(|c| Ruolo::da_codice(a, &c)));
    let Some(ruolo) = ruolo else {
        return Risposta::html(pagine::accesso("", ""));
    };
    // con la password provvisoria si può solo cambiarla
    if ruolo.provvisoria && r.percorso != "/password" {
        return Risposta::vai("/password");
    }
    let chi = ruolo.chi.clone();
    let chi = chi.as_str();
    let puo = |p: Permesso| ruolo.puo(p);
    match (r.metodo.as_str(), r.percorso.as_str()) {
        ("GET", "/password") => Risposta::html(pagine::cambia_password(a, ruolo.clone(), &r.param("errore"), &r.param("avviso"))),
        ("POST", "/password") => match a.cambia_password(&ruolo.utente, &campo("attuale"), &campo("nuova"), &campo("ripeti"), &gettone) {
            Ok(()) => Risposta::vai(&format!("{}?avviso={}", ruolo.prima_pagina(), codifica_url("Password cambiata."))),
            Err(e) => Risposta::vai(&format!("/password?errore={}", codifica_url(&e))),
        },
        ("POST", "/utenti/password") if puo(Permesso::Utenti) => match a.password_provvisoria(&campo("id")) {
            Ok((u, p)) => Risposta::vai(&format!(
                "/utenti?avviso={}",
                codifica_url(&format!("Password provvisoria di {}: {p}  — dagliela tu (non si vedrà più); al primo accesso ne sceglie una sua.", u.nome))
            )),
            Err(e) => Risposta::vai(&format!("/utenti?errore={}", codifica_url(&e))),
        },
        ("GET", "/") => Risposta::vai(ruolo.prima_pagina()),
        // le note spese solo a chi ha un permesso sulle note (non, ad esempio, all'IT)
        ("GET", "/home" | "/nota" | "/nota/pdf" | "/nota/excel") if !ruolo.vede_note() => Risposta::vai(ruolo.prima_pagina()),
        ("GET", "/home") => Risposta::html(pagine::home(a, ruolo.clone(), &r.param("avviso"), &r.param("errore"))),
        ("GET", "/nota") => match pagine::dettaglio(a, ruolo.clone(), &r.param("id"), &r.param("errore")) {
            Some(p) => Risposta::html(p),
            None => Risposta::testo(404, "nota non trovata"),
        },
        ("GET", "/nota/excel") => match a.excel_nota(&r.param("id")) {
            Ok((dati, nome)) => Risposta::file(dati, "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", &nome.replace('"', "")),
            Err(e) => Risposta::vai(&format!("/nota?id={}&errore={}", codifica_url(&r.param("id")), codifica_url(&e))),
        },
        ("GET", "/nota/pdf") => match a.pdf(&r.param("id")) {
            Ok(Some(p)) if !p.is_empty() => Risposta::pdf(p, "nota-spese.pdf"),
            _ => Risposta::testo(404, "PDF non trovato"),
        },
        ("POST", "/nota/azione") => {
            let id = campo("id");
            let azione = campo("azione");
            let permesso = match azione.as_str() {
                "Approvata" => puo(Permesso::NoteApprova),
                "Rimborsata" => puo(Permesso::NoteRimborsa),
                "Respinta" => puo(Permesso::NoteApprova) || puo(Permesso::NoteRimborsa),
                _ => false,
            };
            if !permesso {
                return Risposta::testo(403, "azione non permessa per questo ruolo");
            }
            match a.cambia_stato(&id, &azione, chi, &campo("motivo")) {
                Ok(nuovo) => {
                    let n = a.nota(&id).ok().flatten();
                    let nome = n.map(|n| n.n.dipendente).unwrap_or_default();
                    let testo = match nuovo.as_str() {
                        "Approvata" => format!("Nota di {nome} approvata: solo carta aziendale, niente da rimborsare."),
                        "Da rimborsare" => format!("Nota di {nome} approvata: passa all'Amministrazione per il rimborso."),
                        "Respinta" => format!("Nota di {nome} respinta: la vedrà alla prossima sincronizzazione e la potrà correggere."),
                        _ => format!("Nota di {nome} rimborsata e chiusa."),
                    };
                    Risposta::vai(&format!("/home?avviso={}", codifica_url(&testo)))
                }
                Err(e) => Risposta::vai(&format!("/nota?id={}&errore={}", codifica_url(&id), codifica_url(&e))),
            }
        }
        ("GET", "/archivio") if puo(Permesso::NoteVedi) => Risposta::html(pagine::archivio(a, ruolo.clone(), &r.param("filtro"))),
        ("GET", "/utenti") if puo(Permesso::Utenti) => {
            Risposta::html(pagine::utenti(a, ruolo.clone(), &r.param("modifica"), &r.param("avviso"), &r.param("errore"), &r.param("codice"), &r.param("per"), &r.param("tipo"), &r.param("id")))
        }
        ("POST", "/utenti/codice") if puo(Permesso::Utenti) => {
            let id = campo("id");
            let nome = a.utenti().unwrap_or_default().into_iter().find(|u| u.uuid == id).map(|u| u.nome).unwrap_or_default();
            let tipo = if campo("tipo") == "Telefono" { "Telefono" } else { "PC" };
            match a.crea_codice(&id, tipo) {
                Ok(c) => Risposta::vai(&format!("/utenti?codice={}&per={}&tipo={tipo}&id={}", codifica_url(&c), codifica_url(&nome), codifica_url(&id))),
                Err(e) => Risposta::vai(&format!("/utenti?errore={}", codifica_url(&e))),
            }
        }
        ("POST", "/utenti/nuovo") if puo(Permesso::Utenti) => match a.nuovo_utente(&campo("nome"), &campo("ruolo")) {
            Ok(u) => Risposta::vai(&format!("/utenti?avviso={}", codifica_url(&format!("Utente {} creato.", u.nome)))),
            Err(e) => Risposta::vai(&format!("/utenti?errore={}", codifica_url(&e))),
        },
        // commesse del server: Responsabili e Amministrazione
        ("GET", "/commesse") if puo(Permesso::Commesse) || puo(Permesso::Proposte) => {
            Risposta::html(pagine::commesse(a, ruolo.clone(), &r.param("avviso"), &r.param("errore"), r.param("nuova") == "1", &r.param("modifica")))
        }
        ("POST", "/commesse/modifica") if puo(Permesso::Commesse) => {
            match a.modifica_commessa(&campo("id"), &campo("numero"), &campo("cliente"), &campo("luogo"), &campo("paese")) {
                Ok(m) => Risposta::vai(&format!("/commesse?avviso={}", codifica_url(&format!("Commessa {} salvata: i PC e i telefoni la aggiornano alla prossima sincronizzazione.", m.numero)))),
                Err(e) => Risposta::vai(&format!("/commesse?modifica={}&errore={}", codifica_url(&campo("id")), codifica_url(&e))),
            }
        }
        ("POST", "/commesse/nuova") if puo(Permesso::Commesse) => {
            match a.nuova_commessa(&campo("numero"), &campo("cliente"), &campo("luogo"), &campo("paese")) {
                Ok(m) => Risposta::vai(&format!("/commesse?avviso={}", codifica_url(&format!("Commessa {} creata e attiva: arriva ai PC e ai telefoni alla prossima sincronizzazione.", m.numero)))),
                Err(e) => Risposta::vai(&format!("/commesse?nuova=1&errore={}", codifica_url(&e))),
            }
        }
        ("POST", "/commesse/attiva") if puo(Permesso::Commesse) => match a.attiva_commessa(&campo("id"), campo("attiva") == "1") {
            Ok(m) => Risposta::vai(&format!(
                "/commesse?avviso={}",
                codifica_url(&if m.attiva {
                    format!("Commessa {} attiva: compare sul PC e sul telefono alla prossima sincronizzazione.", m.numero)
                } else {
                    format!("Commessa {} disattivata: non si sceglie più per le trasferte nuove (quelle fatte restano).", m.numero)
                })
            )),
            Err(e) => Risposta::vai(&format!("/commesse?errore={}", codifica_url(&e))),
        },
        ("POST", "/commesse/collega") if puo(Permesso::Proposte) => {
            if campo("master").is_empty() {
                Risposta::vai(&format!("/commesse?errore={}", codifica_url("scegli la commessa a cui collegarla")))
            } else {
                match a.collega_commessa(&campo("utente"), &campo("provvisoria"), &campo("master")) {
                    Ok(n) => Risposta::vai(&format!(
                        "/commesse?avviso={}",
                        codifica_url(&format!("Commessa collegata: {n} trasferte passano a quella del server alla prossima sincronizzazione."))
                    )),
                    Err(e) => Risposta::vai(&format!("/commesse?errore={}", codifica_url(&e))),
                }
            }
        }
        ("POST", "/commesse/da_proposta") if puo(Permesso::Proposte) => match a.commessa_da_proposta(&campo("utente"), &campo("provvisoria")) {
            Ok(m) => Risposta::vai(&format!("/commesse?avviso={}", codifica_url(&format!("Commessa {} creata dalla proposta e collegata.", m.numero)))),
            Err(e) => Risposta::vai(&format!("/commesse?errore={}", codifica_url(&e))),
        },
        ("GET", "/server") if puo(Permesso::Server) => Risposta::html(pagine::server(a, ruolo.clone(), &r.param("avviso"), &r.param("errore"))),
        ("POST", "/server/backup") if puo(Permesso::Server) => {
            let seconda = a.impostazione("backup_seconda").unwrap_or_default();
            let seconda = (!seconda.trim().is_empty()).then(|| PathBuf::from(seconda.trim()));
            match backup::fai(&a.db, &a.percorso, seconda.as_deref()) {
                Ok(f) => Risposta::vai(&format!("/server?avviso={}", codifica_url(&format!("Backup fatto: {}", f.display())))),
                Err(e) => Risposta::vai(&format!("/server?errore={}", codifica_url(&e))),
            }
        }
        ("POST", "/server/app") if puo(Permesso::Server) => match app::scarica_da_github(&a.percorso) {
            Ok(x) => Risposta::vai(&format!("/server?avviso={}", codifica_url(&format!("App dei telefoni {} pronta: i telefoni la propongono alla prossima sincronizzazione.", x.nome)))),
            Err(e) => Risposta::vai(&format!("/server?errore={}", codifica_url(&e))),
        },
        ("POST", "/server/seconda") if puo(Permesso::Server) => match a.imposta("backup_seconda", campo("cartella").trim()) {
            Ok(()) => Risposta::vai(&format!("/server?avviso={}", codifica_url("Seconda cartella dei backup salvata."))),
            Err(e) => Risposta::vai(&format!("/server?errore={}", codifica_url(&e))),
        },
        ("POST", "/server/porta") if puo(Permesso::Server) => {
            let p = campo("porta");
            let p = p.trim();
            match p.parse::<u16>() {
                Ok(n) if n >= 1024 => match a.imposta("porta_scelta", &n.to_string()) {
                    Ok(()) => Risposta::vai(&format!("/server?avviso={}", codifica_url(&format!("Porta {n} salvata: vale dal prossimo avvio del server. Riavvialo, poi usa il nuovo indirizzo nei PC e nei telefoni (la ricerca dei telefoni la trova da sola).")))),
                    Err(e) => Risposta::vai(&format!("/server?errore={}", codifica_url(&e))),
                },
                _ if p.is_empty() => match a.imposta("porta_scelta", "") {
                    Ok(()) => Risposta::vai(&format!("/server?avviso={}", codifica_url("Porta di base (8080) dal prossimo avvio del server."))),
                    Err(e) => Risposta::vai(&format!("/server?errore={}", codifica_url(&e))),
                },
                _ => Risposta::vai(&format!("/server?errore={}", codifica_url("La porta è un numero da 1024 a 65535 (es. 8081)."))),
            }
        }
        ("GET", "/ore") if puo(Permesso::Ore) => Risposta::html(pagine::ore(a, ruolo.clone(), &|k| r.param(k))),
        ("GET", "/ore/excel" | "/ore/pdf" | "/ore/cliente") if puo(Permesso::Ore) => {
            let oggi = notespese_core::data::oggi();
            let trasferte = a.trasferte_ore().unwrap_or_default();
            let periodo = ore::periodo(&|k| r.param(k), oggi);
            let persona = r.param("persona");
            let righe: Vec<_> = notespese_core::riepilogo_ore::calcola(&trasferte, &periodo, &|_| notespese_core::ore::Regole::default(), oggi)
                .into_iter()
                .filter(|x| persona.is_empty() || x.persona == persona)
                .collect();
            let titolo = notespese_core::riepilogo_ore::titolo(&periodo, &trasferte, oggi) + &if persona.is_empty() { String::new() } else { format!(" - {persona}") };
            if r.percorso == "/ore/cliente" {
                let q = a.qualifiche();
                let nome = match (&periodo, righe.as_slice()) {
                    (notespese_core::riepilogo_ore::Periodo::Trasferta(u), _) => trasferte.iter().find(|t| &t.uuid == u).map(|t| format!("Ore {}.xlsx", t.nome())).unwrap_or_else(|| "Ore.xlsx".into()),
                    _ => "Ore per il cliente.xlsx".into(),
                };
                Risposta::file(
                    notespese_core::riepilogo_ore::excel_cliente(&righe, &|p| q.get(p).cloned().unwrap_or_default()),
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                    &nome.replace(['/', '\\', '"'], "-"),
                )
            } else if r.percorso == "/ore/pdf" {
                Risposta::pdf(notespese_core::riepilogo_ore::pdf(&righe, &titolo), "ore-di-trasferta.pdf")
            } else {
                Risposta::file(notespese_core::riepilogo_ore::excel(&righe, &titolo), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "ore-di-trasferta.xlsx")
            }
        }
        ("GET", "/vpn") if puo(Permesso::Vpn) => Risposta::html(pagine::vpn(a, ruolo.clone(), &r.param("avviso"), &r.param("errore"))),
        ("POST", "/server/wireguard") if puo(Permesso::Server) || puo(Permesso::Vpn) => {
            let torna = if campo("torna") == "/vpn" && puo(Permesso::Vpn) || !puo(Permesso::Server) { "/vpn" } else { "/server" };
            match a.salva_wireguard(&campo("endpoint"), &campo("chiave"), &campo("reti"), &campo("pool")) {
                Ok(()) => Risposta::vai(&format!("{torna}?avviso={}", codifica_url("Collegamento sicuro salvato: i telefoni lo ricevono alla prossima sincronizzazione in ufficio."))),
                Err(e) => Risposta::vai(&format!("{torna}?errore={}", codifica_url(&e))),
            }
        }
        ("POST", "/server/indirizzo") if puo(Permesso::Server) => match a.imposta("indirizzo_telefoni", campo("indirizzo").trim()) {
            Ok(()) => Risposta::vai(&format!("/server?avviso={}", codifica_url("Indirizzo per i telefoni salvato."))),
            Err(e) => Risposta::vai(&format!("/server?errore={}", codifica_url(&e))),
        },
        ("POST", "/utenti/ruolo") if puo(Permesso::Utenti) => match a.imposta_ruolo(&campo("id"), &campo("ruolo")) {
            Ok(()) => Risposta::vai(&format!("/utenti?avviso={}", codifica_url("Ruolo salvato."))),
            Err(e) => Risposta::vai(&format!("/utenti?errore={}", codifica_url(&e))),
        },
        ("POST", "/dispositivi/wireguard") if puo(Permesso::Utenti) || puo(Permesso::Vpn) => {
            let aggiunto = campo("aggiunto") == "1";
            let torna = if campo("torna") == "/vpn" && puo(Permesso::Vpn) || !puo(Permesso::Utenti) { "/vpn" } else { "/utenti" };
            match a.segna_wireguard(&campo("id"), aggiunto) {
                Ok(()) => Risposta::vai(&format!(
                    "{torna}?avviso={}",
                    codifica_url(if aggiunto { "Telefono segnato come aggiunto al WireGuard: fuori sede si collega." } else { "Telefono segnato come tolto dal WireGuard." })
                )),
                Err(e) => Risposta::vai(&format!("{torna}?errore={}", codifica_url(&e))),
            }
        }
        ("POST", "/dispositivi/blocca") if puo(Permesso::Utenti) => {
            let blocca = campo("blocca") == "1";
            let vpn = a.dispositivo(&campo("id")).ok().flatten().filter(|d| blocca && d.wg_aggiunto);
            if vpn.is_some() {
                let _ = a.segna_wireguard(&campo("id"), false);
            }
            let testo = match (&vpn, blocca) {
                (Some(d), _) => format!("Dispositivo bloccato. Togli anche il suo peer dal WireGuard (indirizzo {}, impronta {}): da fuori sede non deve più entrare.", d.wg_ip, notespese_core::wireguard::impronta_chiave(&d.wg_pubblica)),
                (None, true) => "Dispositivo bloccato.".to_string(),
                (None, false) => "Dispositivo sbloccato.".to_string(),
            };
            match a.blocca(&campo("id"), blocca) {
                Ok(()) => Risposta::vai(&format!("/utenti?avviso={}", codifica_url(&testo))),
                Err(e) => Risposta::vai(&format!("/utenti?errore={}", codifica_url(&e))),
            }
        }
        ("POST", "/utenti/elimina") if puo(Permesso::Utenti) => match a.elimina_utente(&campo("id"), &ruolo.utente) {
            Ok(nome) => Risposta::vai(&format!("/utenti?avviso={}", codifica_url(&format!("Utente {nome} eliminato.")))),
            Err(e) => Risposta::vai(&format!("/utenti?modifica={}&errore={}", codifica_url(&campo("id")), codifica_url(&e))),
        },
        ("POST", "/utenti/modifica") if puo(Permesso::Utenti) => {
            let id = campo("id");
            match a.modifica_utente(&id, &campo("nome"), &campo("email"), &campo("ruolo"), campo("attivo") == "1").and_then(|u| a.imposta_qualifica(&id, &campo("qualifica")).map(|_| u)) {
                Ok(u) => Risposta::vai(&format!(
                    "/utenti?avviso={}",
                    codifica_url(&if u.attivo { format!("Utente {} salvato.", u.nome) } else { format!("{} disattivato: PC e telefono bloccati, le note restano in archivio.", u.nome) })
                )),
                Err(e) => Risposta::vai(&format!("/utenti?modifica={}&errore={}", codifica_url(&id), codifica_url(&e))),
            }
        }
        // ruoli e permessi (come in PERES)
        ("GET", "/ruoli") if puo(Permesso::Ruoli) => Risposta::html(pagine::ruoli(a, ruolo.clone(), &r.param("avviso"), &r.param("errore"))),
        ("POST", "/ruoli/salva") if puo(Permesso::Ruoli) => {
            let mut t = ruoli::Permessi::new();
            for nome in a.ruoli().unwrap_or_default() {
                for p in Permesso::TUTTI {
                    t.insert((nome.clone(), p), !campo(&format!("{nome}|{}", p.codice())).is_empty());
                }
            }
            match a.salva_permessi(&t) {
                Ok(()) => Risposta::vai(&format!("/ruoli?avviso={}", codifica_url("Permessi salvati: valgono da subito per tutti gli utenti."))),
                Err(e) => Risposta::vai(&format!("/ruoli?errore={}", codifica_url(&e))),
            }
        }
        ("POST", "/ruoli/predefiniti") if puo(Permesso::Ruoli) => match a.permessi_predefiniti() {
            Ok(()) => Risposta::vai(&format!("/ruoli?avviso={}", codifica_url("Tornati i permessi di partenza (i ruoli aggiunti restano, senza permessi)."))),
            Err(e) => Risposta::vai(&format!("/ruoli?errore={}", codifica_url(&e))),
        },
        ("POST", "/ruoli/aggiungi") if puo(Permesso::Ruoli) => match a.aggiungi_ruolo(&campo("nome")) {
            Ok(n) => Risposta::vai(&format!("/ruoli?avviso={}", codifica_url(&format!("Ruolo «{n}» aggiunto: spunta qui sotto cosa può fare e salva.")))),
            Err(e) => Risposta::vai(&format!("/ruoli?errore={}", codifica_url(&e))),
        },
        ("POST", "/ruoli/togli") if puo(Permesso::Ruoli) => match a.togli_ruolo(&campo("nome")) {
            Ok(()) => Risposta::vai("/ruoli"),
            Err(e) => Risposta::vai(&format!("/ruoli?errore={}", codifica_url(&e))),
        },
        ("POST", "/ruoli/sposta") if puo(Permesso::Ruoli) => match a.sposta_ruolo(&campo("nome"), campo("verso") == "su") {
            Ok(()) => Risposta::vai("/ruoli"),
            Err(e) => Risposta::vai(&format!("/ruoli?errore={}", codifica_url(&e))),
        },
        ("POST", "/dispositivi/togli") if puo(Permesso::Utenti) => match a.togli_dispositivo(&campo("id")) {
            Ok(()) => Risposta::vai(&format!("/utenti?avviso={}", codifica_url("Dispositivo tolto: per usarlo di nuovo va riattivato con un codice."))),
            Err(e) => Risposta::vai(&format!("/utenti?errore={}", codifica_url(&e))),
        },
        _ => Risposta::testo(404, "pagina non trovata"),
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use notespese_core::invio::{RigaNota, StatoNota};
    use std::io::{Read, Write};

    /// Server vero su una porta libera, in un thread.
    fn avvia() -> u16 {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let porta = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let a = ArchivioServer::apri(notespese_core::sqlite::Db::memory().unwrap()).unwrap();
            for c in l.incoming() {
                let Ok(mut s) = c else { continue };
                servi(&a, &mut s);
            }
        });
        porta
    }

    fn get(porta: u16, percorso: &str, ruolo: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", porta)).unwrap();
        write!(s, "GET {percorso} HTTP/1.1\r\nHost: x\r\nCookie: ruolo={ruolo}\r\n\r\n").unwrap();
        let mut r = String::new();
        s.read_to_string(&mut r).unwrap();
        let codice = r.split_whitespace().nth(1).unwrap().parse().unwrap();
        (codice, r)
    }

    fn post(porta: u16, percorso: &str, ruolo: &str, corpo: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", porta)).unwrap();
        write!(s, "POST {percorso} HTTP/1.1\r\nHost: x\r\nCookie: ruolo={ruolo}\r\nContent-Length: {}\r\n\r\n{corpo}", corpo.len()).unwrap();
        let mut r = String::new();
        s.read_to_string(&mut r).unwrap();
        let codice = r.split_whitespace().nth(1).unwrap().parse().unwrap();
        (codice, r)
    }

    /// Richiesta con un cookie qualsiasi (sessione vera, senza la scorciatoia del ruolo).
    fn chiedi(porta: u16, metodo: &str, percorso: &str, cookie: &str, corpo: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", porta)).unwrap();
        write!(s, "{metodo} {percorso} HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\nContent-Length: {}\r\n\r\n{corpo}", corpo.len()).unwrap();
        let mut r = String::new();
        s.read_to_string(&mut r).unwrap();
        r
    }

    #[test]
    fn password_delle_pagine() {
        let porta = avvia();
        // prima l'amministratore ha fatto il primo accesso
        assert!(chiedi(porta, "POST", "/primo", "", "utente=&nome=Angelo+Mandaglio&nuova=Cantiere%2026&ripeti=Cantiere%2026").contains("sessione="));
        post(porta, "/utenti/nuovo", "amministratore", "nome=Sara+Neri&ruolo=Responsabile");
        let pagina = get(porta, "/utenti", "amministratore").1;
        assert!(pagina.contains("nessuna password"), "{pagina}");
        let id = {
            let j = pagina.find("Sara Neri").unwrap();
            let k = pagina[..j].rfind("/utenti?modifica=").unwrap() + 17;
            pagina[k..].split('"').next().unwrap().to_string()
        };
        // l'amministratore dà la provvisoria: si vede una volta sola nell'avviso
        let r = post(porta, "/utenti/password", "amministratore", &format!("id={id}")).1;
        let avviso = notespese_core::invio::decodifica_url(r.split("avviso=").nth(1).unwrap().split_whitespace().next().unwrap());
        let provv = avviso.split(": ").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
        assert_eq!(provv.len(), 9, "{avviso}");
        // password sbagliata: non entra
        let r = chiedi(porta, "POST", "/entra", "", "utente=Sara+Neri&password=sbagliata");
        assert!(r.contains("nome o password sbagliati") && !r.contains("sessione="));
        // giusta: entra, ma prima deve cambiarla
        let r = chiedi(porta, "POST", "/entra", "", &format!("utente=sara+neri&password={}", codifica_url(&provv)));
        assert!(r.contains("Location: /password"), "{r}");
        let gettone = r.split("sessione=").nth(1).unwrap().split(';').next().unwrap().to_string();
        let cookie = format!("sessione={gettone}");
        assert!(chiedi(porta, "GET", "/home", &cookie, "").contains("Location: /password"));
        let r = chiedi(porta, "POST", "/password", &cookie, &format!("attuale={}&nuova=corta&ripeti=corta", codifica_url(&provv)));
        assert!(r.contains("errore="));
        let r = chiedi(porta, "POST", "/password", &cookie, &format!("attuale={}&nuova=Cantiere%2026&ripeti=Cantiere%2026", codifica_url(&provv)));
        assert!(r.contains("Location: /home"), "{r}");
        let home = chiedi(porta, "GET", "/home", &cookie, "");
        assert!(home.contains("Sara Neri") && home.contains("Note da approvare"), "{home}");
        // con la nuova password si entra; la provvisoria non vale più
        assert!(chiedi(porta, "POST", "/entra", "", "utente=Sara+Neri&password=Cantiere%2026").contains("Location: /home"));
        assert!(chiedi(porta, "POST", "/entra", "", &format!("utente=Sara+Neri&password={}", codifica_url(&provv))).contains("sbagliati"));
        // un utente IT (solo Utenti e dispositivi): provvisoria, cambio, poi la sua pagina
        post(porta, "/ruoli/aggiungi", "amministratore", "nome=IT");
        post(porta, "/ruoli/salva", "amministratore", "IT%7Cutenti=1&Amministratore%7Cutenti=1&Amministratore%7Cruoli=1&Amministratore%7Cserver=1&Responsabile%7Cnote_vedi=1&Responsabile%7Cnote_approva=1");
        post(porta, "/utenti/nuovo", "amministratore", "nome=Alessandro++Paina&ruolo=IT");
        let pagina = get(porta, "/utenti", "amministratore").1;
        let id = {
            let j = pagina.find("Alessandro").unwrap();
            let k = pagina[..j].rfind("/utenti?modifica=").unwrap() + 17;
            pagina[k..].split('"').next().unwrap().to_string()
        };
        let r = post(porta, "/utenti/password", "amministratore", &format!("id={id}")).1;
        let avviso = notespese_core::invio::decodifica_url(r.split("avviso=").nth(1).unwrap().split_whitespace().next().unwrap());
        let pit = avviso.split(": ").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
        let r = chiedi(porta, "POST", "/entra", "", &format!("utente=+alessandro+paina+&password={}", codifica_url(&pit)));
        assert!(r.contains("Location: /password"), "{r}");
        let c = format!("sessione={}", r.split("sessione=").nth(1).unwrap().split(';').next().unwrap());
        let r = chiedi(porta, "POST", "/password", &c, &format!("attuale={}&nuova=Server%2Bsicuro1&ripeti=Server%2Bsicuro1", codifica_url(&pit)));
        assert!(r.contains("Location: /utenti"), "{r}");
        assert!(chiedi(porta, "GET", "/home", &c, "").contains("Location: /utenti"));
        // esci: la sessione non vale più
        chiedi(porta, "GET", "/esci", &cookie, "");
        assert!(chiedi(porta, "GET", "/home", &cookie, "").contains("type=\"password\""));
        // utente creato per sbaglio: dalla matita, «Elimina utente»
        post(porta, "/utenti/nuovo", "amministratore", "nome=Da+Togliere&ruolo=Tecnico");
        let pagina = get(porta, "/utenti", "amministratore").1;
        let idt = {
            let j = pagina.find("Da Togliere").unwrap();
            let k = pagina[..j].rfind("/utenti?modifica=").unwrap() + 17;
            pagina[k..].split('"').next().unwrap().to_string()
        };
        assert!(get(porta, &format!("/utenti?modifica={idt}"), "amministratore").1.contains("Elimina utente"));
        let r = post(porta, "/utenti/elimina", "amministratore", &format!("id={idt}")).1;
        assert!(notespese_core::invio::decodifica_url(&r).contains("Da Togliere eliminato"), "{r}");
        assert!(!get(porta, "/utenti", "amministratore").1.contains("Da Togliere"));
        // un gettone inventato non entra
        assert!(chiedi(porta, "GET", "/utenti", &format!("sessione={}", "a".repeat(64)), "").contains("type=\"password\""));
    }

    #[test]
    fn ruolo_it_solo_vpn() {
        let porta = avvia();
        post(porta, "/ruoli/aggiungi", "amministratore", "nome=IT");
        // di serie l'IT ha solo il collegamento sicuro
        let (c, r) = get(porta, "/", "IT");
        assert!(c / 100 == 3 && r.contains("Location: /vpn"), "{r}");
        let pagina = get(porta, "/vpn", "IT").1;
        assert!(pagina.contains("Collegamento sicuro") && pagina.contains("Chiave PUBBLICA"), "{pagina}");
        assert!(!pagina.contains("Utenti e dispositivi") && !pagina.contains("Server e backup"), "nel menu solo la sua pagina");
        // utenti e server no: niente creazione di utenti
        assert!(!get(porta, "/utenti", "IT").1.contains("Nuovo utente"));
        assert!(!get(porta, "/server", "IT").1.contains("Porta del server"));
        post(porta, "/utenti/nuovo", "IT", "nome=Intruso&ruolo=Amministratore");
        assert!(!get(porta, "/utenti", "amministratore").1.contains("Intruso"));
        // i dati del WireGuard sì, e si torna alla sua pagina
        let k = "YhcMTe93x1gGRoieHCiKkzC0t9O46Tj8bKjFi7HoViM=";
        let r = post(porta, "/server/wireguard", "IT", &format!("torna=%2Fvpn&endpoint=vpn.fis.it%3A51820&chiave={}&reti=168.68.88.0%2F24&pool=10.10.1.20-10.10.1.99", codifica_url(k))).1;
        assert!(r.contains("Location: /vpn?avviso="), "{r}");
        // un IT creato prima (con Utenti) passa al solo collegamento sicuro
        let a = ArchivioServer::apri(notespese_core::sqlite::Db::memory().unwrap()).unwrap();
        a.db.exec("DELETE FROM impostazioni WHERE chiave='ruolo_it_vpn'", &[]).unwrap();
        a.aggiungi_ruolo("IT").unwrap();
        a.db.exec("INSERT OR REPLACE INTO permessi(ruolo,permesso,si) VALUES('IT','utenti',1)", &[]).unwrap();
        assert!(a.permessi_di("IT").contains(&Permesso::Utenti));
        a.sistema_ruolo_it().unwrap();
        assert_eq!(a.permessi_di("IT"), vec![Permesso::Vpn]);
    }

    #[test]
    fn pagina_delle_ore() {
        let porta = avvia();
        let p = get(porta, "/ore?modo=anno&anno=2026", "Amministrazione").1;
        assert!(p.contains("anno 2026") && p.contains("Nessun giorno di trasferta"), "{p}");
        assert!(p.contains("href=\"/ore\">Ore di trasferta"), "nel menu");
        // file: si leggono come byte
        let scarica = |percorso: &str, ruolo: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", porta)).unwrap();
            write!(s, "GET {percorso} HTTP/1.1\r\nHost: x\r\nCookie: ruolo={ruolo}\r\n\r\n").unwrap();
            let mut b = Vec::new();
            let _ = s.read_to_end(&mut b);
            String::from_utf8_lossy(&b).to_string()
        };
        assert!(scarica("/ore/pdf?modo=mese", "Amministrazione").contains("%PDF"));
        assert!(scarica("/ore/excel?modo=mese", "amministratore").contains("ore-di-trasferta.xlsx"));
        assert!(scarica("/ore/cliente?modo=mese", "Amministrazione").contains("PK"));
        assert!(p.contains("Excel per il cliente"));
        // chi non ha il permesso non la vede
        assert!(!get(porta, "/ore", "Responsabile").1.contains("Giorni di"));
        assert!(!get(porta, "/home", "Responsabile").1.contains("Ore di trasferta"));
    }

    #[test]
    fn pagine_del_collegamento_sicuro() {
        let porta = avvia();
        let url = format!("http://127.0.0.1:{porta}");
        let k = "YhcMTe93x1gGRoieHCiKkzC0t9O46Tj8bKjFi7HoViM=";
        // dati del WireGuard nella pagina Server e backup
        let r = post(porta, "/server/wireguard", "amministratore", &format!("endpoint=vpn.fis.it%3A51820&chiave={}&reti=168.68.88.0%2F24&pool=10.10.1.20-10.10.1.99", codifica_url(k))).1;
        assert!(r.contains("avviso="), "{r}");
        assert!(get(porta, "/server", "amministratore").1.contains("vpn.fis.it:51820"));
        // telefono attivato con il QR (pagina con il conto alla rovescia)
        post(porta, "/utenti/nuovo", "amministratore", "nome=Angelo+Mandaglio&ruolo=Tecnico");
        let pagina = get(porta, "/utenti", "amministratore").1;
        let id = {
            let j = pagina.find("Angelo Mandaglio").unwrap();
            let k = pagina[..j].rfind("/utenti?modifica=").unwrap() + 17;
            pagina[k..].split('"').next().unwrap().to_string()
        };
        let r = post(porta, "/utenti/codice", "amministratore", &format!("id={id}&tipo=Telefono")).1;
        let dove = r.lines().find(|l| l.starts_with("Location: ")).unwrap().trim_start_matches("Location: ").trim().to_string();
        let pagina = get(porta, &dove, "amministratore").1;
        assert!(pagina.contains("Scade tra") && pagina.contains("Nuovo QR"), "{pagina}");
        let codice = notespese_core::invio::decodifica_url(dove.split("codice=").nth(1).unwrap().split('&').next().unwrap());
        let (utente, _) = notespese_core::invio::attiva_dispositivo(&url, &codice, "tel-prova", "Samsung A54").unwrap();
        // il telefono manda la chiave pubblica e riceve il tunnel
        let c = notespese_core::wireguard::registra(&url, &utente, "tel-prova", k).unwrap().unwrap();
        assert_eq!(c.ip, "10.10.1.20");
        let pagina = get(porta, "/utenti", "amministratore").1;
        assert!(pagina.contains("VPN da aggiungere") && pagina.contains("AllowedIPs = 10.10.1.20/32") && pagina.contains(&notespese_core::wireguard::impronta_chiave(k)), "{pagina}");
        // aggiunto, poi bloccato: ricorda di togliere il peer
        let tel = pagina.split("action=\"/dispositivi/wireguard\"><input type=\"hidden\" name=\"torna\" value=\"/utenti\"><input type=\"hidden\" name=\"id\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        post(porta, "/dispositivi/wireguard", "amministratore", &format!("id={tel}&aggiunto=1"));
        assert!(notespese_core::wireguard::registra(&url, &utente, "tel-prova", k).unwrap().unwrap().aggiunto);
        let r = post(porta, "/dispositivi/blocca", "amministratore", &format!("id={tel}&blocca=1")).1;
        assert!(notespese_core::invio::decodifica_url(&r).contains("Togli anche il suo peer"), "{r}");
        // un telefono sconosciuto non riceve niente
        assert!(notespese_core::wireguard::registra(&url, &utente, "altro", k).is_err());
    }

    #[test]
    fn primo_accesso_e_tecnici() {
        let porta = avvia();
        // nessuna password: ogni pagina porta al primo accesso
        let r = chiedi(porta, "GET", "/home", "", "");
        assert!(r.contains("Primo accesso") && r.contains("name=\"nome\""), "{r}");
        let r = chiedi(porta, "POST", "/primo", "", "utente=&nome=Angelo+Mandaglio&nuova=Cantiere%2026&ripeti=Cantiere%2026");
        assert!(r.contains("Location: /utenti") && r.contains("sessione="), "{r}");
        // fatto una volta: poi si entra con nome e password
        let r = chiedi(porta, "POST", "/primo", "", "utente=&nome=Altro&nuova=Cantiere%2026&ripeti=Cantiere%2026");
        assert!(!r.contains("sessione=") && r.contains("type=\"password\""));
        assert!(chiedi(porta, "POST", "/entra", "", "utente=Angelo+Mandaglio&password=Cantiere%2026").contains("Location: /home"));
        // il nome scritto vale più dell'elenco (che parte dal primo della lista)
        let a = ArchivioServer::apri(notespese_core::sqlite::Db::memory().unwrap()).unwrap();
        let primo = a.nuovo_utente("Amministratore", "Amministratore").unwrap();
        a.nuovo_utente("Angelo Mandaglio", "Amministratore").unwrap();
        let (_, u) = a.primo_accesso(&primo.uuid, "angelo  mandaglio", "Cantiere 2026", "Cantiere 2026").unwrap();
        assert_eq!(u.nome, "Angelo Mandaglio");
        assert!(a.accedi("Angelo Mandaglio", "Cantiere 2026").is_ok());

        let a = ArchivioServer::apri(notespese_core::sqlite::Db::memory().unwrap()).unwrap();
        assert!(a.serve_primo_accesso());
        // solo password provvisorie (es. date dalla versione precedente): il primo accesso c'è ancora
        let x = a.nuovo_utente("Mario Bianchi", "Amministratore").unwrap();
        a.password_provvisoria(&x.uuid).unwrap();
        assert!(a.serve_primo_accesso());
        assert!(a.primo_accesso("", "Amministratore", "corta", "corta").is_err());
        let (_, admin) = a.primo_accesso("", "Amministratore", "Cantiere 2026", "Cantiere 2026").unwrap();
        assert_eq!(admin.ruolo, "Amministratore");
        assert!(!a.serve_primo_accesso());
        // un tecnico con la password non apre pagine (il ruolo non ne ha)
        let t = a.nuovo_utente("Mario Rossi", "Tecnico").unwrap();
        let (_, pt) = a.password_provvisoria(&t.uuid).unwrap();
        let (_, u) = a.accedi("Mario Rossi", &pt).unwrap();
        assert!(pagine::Ruolo::di_utente(&a, &u).is_none());
        // disattivato: la sessione cade
        let (g, _) = a.accedi("Mario Rossi", &pt).unwrap();
        assert!(a.sessione(&g).is_some());
        a.modifica_utente(&t.uuid, "Mario Rossi", "", "Tecnico", false).unwrap();
        assert!(a.sessione(&g).is_none());
        assert!(a.accedi("Mario Rossi", &pt).is_err());
    }

    #[test]
    fn dal_pc_al_rimborso() {
        let porta = avvia();
        let url = format!("http://127.0.0.1:{porta}");
        // l'amministratore crea l'utente e il codice; il PC si attiva
        post(porta, "/utenti/nuovo", "amministratore", "nome=Angelo+Mandaglio&ruolo=Tecnico");
        let pagina = get(porta, "/utenti", "amministratore").1;
        let i = pagina.find("name=\"id\" value=\"").unwrap() + 17;
        let uuid = pagina[i..i + 36].to_string();
        assert!(notespese_core::id::valido(&uuid));
        let (c, risposta) = post(porta, "/utenti/codice", "amministratore", &format!("id={uuid}"));
        assert_eq!(c, 303);
        let j = risposta.find("codice=").unwrap() + 7;
        let codice = &risposta[j..j + 9];
        assert!(get(porta, &format!("/utenti?codice={codice}&per=Angelo"), "amministratore").1.contains(codice));
        // telefono: la pagina mostra il QR con server, codice e utente
        let tel = get(porta, &format!("/utenti?codice={codice}&per=Angelo&tipo=Telefono"), "amministratore").1;
        assert!(tel.contains("<svg") && tel.contains("Inquadra il QR") && tel.contains(codice));
        assert!(get(porta, "/server", "amministratore").1.contains("Indirizzo per i telefoni"));
        // porta scelta dalla pagina (vale dal prossimo avvio)
        assert!(post(porta, "/server/porta", "amministratore", "porta=80").1.contains("errore="));
        assert!(post(porta, "/server/porta", "amministratore", "porta=8081").1.contains("avviso="));
        assert!(get(porta, "/server", "amministratore").1.contains("value=\"8081\""));
        post(porta, "/server/porta", "amministratore", "porta=");
        assert!(notespese_core::invio::attiva_dispositivo(&url, "ABCD-EFGH", "pc-114", "FIS-PC-114").is_err());
        let (u, nome) = notespese_core::invio::attiva_dispositivo(&url, codice, "pc-114", "FIS-PC-114").unwrap();
        assert_eq!((u.as_str(), nome.as_str()), (uuid.as_str(), "Angelo Mandaglio"));
        let nota = NotaInviata {
            trasferta: "t-chester".into(),
            utente: uuid.clone(),
            dipendente: "Angelo Mandaglio".into(),
            dispositivo: "pc-114".into(),
            commessa: "23018".into(),
            luogo: "Chester (GB)".into(),
            rimborso: 11567,
            carta: 28789,
            spese: vec![
                RigaNota { esercente: "Drive 4 You <noleggio>".into(), euro: 10000, ..Default::default() },
                RigaNota { data: "01/12/2026".into(), esercente: "Ясса".into(), importo: "74,00 BYN".into(), euro: 2252, ..Default::default() },
                RigaNota { data: "01/12/2026".into(), esercente: "Ясса".into(), importo: "74,00 BYN".into(), euro: 2252, ..Default::default() },
            ],
            pdf: b"%PDF-1.4".to_vec(),
            ..Default::default()
        };
        // il PC invia
        notespese_core::invio::invia_nota(&url, &nota).unwrap();
        // senza accesso: pagina di accesso
        assert!(get(porta, "/home", "").1.contains("type=\"password\""), "senza accesso: nome e password");
        // il responsabile la vede, con il testo protetto
        let (c, home) = get(porta, "/home", "responsabile");
        assert_eq!(c, 200);
        assert!(home.contains("Angelo Mandaglio") && home.contains("115,67 €"));
        let (_, det) = get(porta, "/nota?id=t-chester", "responsabile");
        assert!(det.contains("Drive 4 You &lt;noleggio&gt;") && det.contains("senza scontrino"));
        assert!(det.contains("2 spese hanno stessa data") && det.matches("doppione?").count() == 2);
        assert!(get(porta, "/nota/pdf?id=t-chester", "responsabile").1.ends_with("%PDF-1.4"));
        // l'amministratore non approva; il responsabile respinge senza motivo: errore
        assert_eq!(post(porta, "/nota/azione", "amministratore", "id=t-chester&azione=Approvata").0, 403);
        assert!(post(porta, "/nota/azione", "responsabile", "id=t-chester&azione=Respinta&motivo=").1.contains("errore="));
        post(porta, "/nota/azione", "responsabile", "id=t-chester&azione=Respinta&motivo=manca+lo+scontrino");
        // il PC chiede lo stato
        let st: Vec<StatoNota> = notespese_core::invio::stati_note(&url, &uuid, "pc-114").unwrap();
        assert_eq!((st[0].stato.as_str(), st[0].motivo.as_str()), ("Respinta", "manca lo scontrino"));
        // corregge e reinvia; approvata, controllata, rimborsata
        notespese_core::invio::invia_nota(&url, &nota).unwrap();
        post(porta, "/nota/azione", "responsabile", "id=t-chester&azione=Approvata");
        assert_eq!(notespese_core::invio::stati_note(&url, &uuid, "pc-114").unwrap()[0].stato, "Da rimborsare");
        assert!(get(porta, "/home", "amministrazione").1.contains("t-chester"));
        post(porta, "/nota/azione", "amministrazione", "id=t-chester&azione=Rimborsata");
        assert_eq!(notespese_core::invio::stati_note(&url, &uuid, "pc-114").unwrap()[0].stato, "Rimborsata");
        // approvata: non si reinvia più
        assert!(notespese_core::invio::invia_nota(&url, &nota).is_err());
        // l'amministratore blocca il PC: il PC non riceve più gli stati
        let (_, utenti) = get(porta, "/utenti", "amministratore");
        assert!(utenti.contains("pc-114") && utenti.contains("FIS-PC-114"));
        post(porta, "/dispositivi/blocca", "amministratore", "id=pc-114&blocca=1");
        assert!(notespese_core::invio::stati_note(&url, &uuid, "pc-114").is_err());
        // un responsabile non vede la pagina degli utenti
        assert_eq!(get(porta, "/utenti", "responsabile").0, 404);
        assert!(get(porta, "/server", "amministratore").1.contains("Backup adesso"));
        assert_eq!(get(porta, "/server", "responsabile").0, 404);
        assert!(get(porta, "/archivio?filtro=Rimborsata", "responsabile").1.contains("Angelo Mandaglio"));
    }

    /// PC e telefono dello stesso utente si scambiano i dati (e le foto)
    /// attraverso il server.
    #[test]
    fn sincronizzazione_pc_telefono() {
        use notespese_core::db::Archivio;
        use notespese_core::modelli::{Commessa, Spesa, TipoGiustificativo, Trasferta};
        let porta = avvia();
        let url = format!("http://127.0.0.1:{porta}");
        post(porta, "/utenti/nuovo", "amministratore", "nome=Angelo+Mandaglio&ruolo=Tecnico");
        let pagina = get(porta, "/utenti", "amministratore").1;
        let i = pagina.find("name=\"id\" value=\"").unwrap() + 17;
        let uuid = pagina[i..i + 36].to_string();
        let codice = |tipo: &str| {
            let r = post(porta, "/utenti/codice", "amministratore", &format!("id={uuid}&tipo={tipo}")).1;
            let j = r.find("codice=").unwrap() + 7;
            r[j..j + 9].to_string()
        };
        let cartella = std::env::temp_dir().join(format!("ns-sincro-{}", notespese_core::id::nuovo()));
        let attiva = |nome: &str, tipo: &str| {
            let a = Archivio::apri(&cartella.join(nome).join("notespese.db")).unwrap();
            let (u, n) = notespese_core::invio::attiva_dispositivo(&url, &codice(tipo), &a.dispositivo, nome).unwrap();
            a.attiva_utente(&u, &n).unwrap();
            a
        };
        for d in ["pc", "telefono"] {
            std::fs::create_dir_all(cartella.join(d)).unwrap();
        }
        let pc = attiva("pc", "PC");
        let tel = attiva("telefono", "Telefono");
        // app dei telefoni: sul server non c'è ancora → versione 0, niente download
        assert_eq!(notespese_core::invio::versione_app(&url, &tel.utente().unwrap().unwrap().uuid, &tel.dispositivo).unwrap().0, 0);
        assert!(notespese_core::invio::versione_app(&url, &tel.utente().unwrap().unwrap().uuid, "sconosciuto").is_err());
        // sul PC: trasferta, spesa con la foto
        let mut c = Commessa { numero: "23018".into(), ..Default::default() };
        pc.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", notespese_core::data::Data::new(2026, 11, 28).unwrap(), "GB");
        pc.salva_trasferta(&mut t).unwrap();
        let mut sp = Spesa::nuova(&t.uuid, notespese_core::data::Data::new(2026, 11, 30).unwrap());
        sp.esercente = "Made in Italy".into();
        sp.importo = 52000;
        pc.salva_spesa(&mut sp).unwrap();
        let foto = include_bytes!("../../../assets/icons/add.png");
        let g = pc.allega(&sp.uuid, foto, "scontrino.png", TipoGiustificativo::default()).unwrap();
        let percorso_pc = cartella.join("pc").join("notespese.db");
        let percorso_tel = cartella.join("telefono").join("notespese.db");
        let e = notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        assert!(e.inviati > 10 && e.file_inviati == 1, "{e:?}");
        // il telefono riceve tutto, anche la foto
        let e = notespese_core::sincro::sincronizza(&percorso_tel, &url).unwrap();
        assert!(e.ricevuti > 10 && e.file_ricevuti == 1, "{e:?}");
        assert_eq!(tel.spese(&t.uuid).unwrap()[0].esercente, "Made in Italy");
        assert_eq!(std::fs::read(cartella.join("telefono").join(&g.file)).unwrap(), foto);
        // il telefono cambia la spesa, il PC la riceve
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let mut s2 = tel.spese(&t.uuid).unwrap()[0].clone();
        s2.persone = 3;
        tel.salva_spesa(&mut s2).unwrap();
        let e = notespese_core::sincro::sincronizza(&percorso_tel, &url).unwrap();
        assert_eq!(e.inviati, 1, "{e:?}");
        let e = notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        assert!(e.ricevuti >= 1, "{e:?}");
        assert_eq!(pc.spese(&t.uuid).unwrap()[0].persone, 3);
        // di nuovo: niente da fare
        let e = notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        assert_eq!((e.inviati, e.file_inviati, e.file_ricevuti), (0, 0, 0), "{e:?}");
        // pulizia dei dati di prova: la commessa di prova (con la nota inviata)
        // sparisce dal PC, dal server e dal telefono; resta la 23018
        let mut cp = Commessa { numero: "PROVA-77".into(), ..Default::default() };
        pc.salva_commessa(&mut cp).unwrap();
        let mut tp = Trasferta::nuova(&cp.uuid, "", notespese_core::data::Data::new(2026, 12, 1).unwrap(), "IT");
        pc.salva_trasferta(&mut tp).unwrap();
        let mut spp = Spesa::nuova(&tp.uuid, notespese_core::data::Data::new(2026, 12, 2).unwrap());
        spp.esercente = "Bar di prova".into();
        spp.importo = 3000;
        pc.salva_spesa(&mut spp).unwrap();
        let nota = notespese_core::invio::nota_della_trasferta(&pc, &tp.uuid).unwrap();
        notespese_core::invio::invia_nota(&url, &nota).unwrap();
        pc.segna_inviata(&tp.uuid).unwrap();
        notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        notespese_core::sincro::sincronizza(&percorso_tel, &url).unwrap();
        assert!(get(porta, "/archivio", "amministratore").1.contains("PROVA-77"));
        assert_eq!(tel.tutte_le_trasferte(true).unwrap().len(), 2);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let via = pc.pulisci_tranne("23018").unwrap();
        assert_eq!((via.commesse.clone(), via.trasferte, via.spese), (vec!["PROVA-77".to_string()], 1, 1));
        notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        assert!(!get(porta, "/archivio", "amministratore").1.contains("PROVA-77"), "la nota di prova resta sul server");
        notespese_core::sincro::sincronizza(&percorso_tel, &url).unwrap();
        let rimaste: Vec<String> = tel.tutte_le_trasferte(true).unwrap().into_iter().map(|(_, n)| n).collect();
        assert_eq!(rimaste, vec!["23018".to_string()]);
        // commesse del server: il PC propone «23105_Deeside», l'ufficio crea la
        // 23105 e collega; PC e telefono passano alla commessa del server
        let mut prov = Commessa { numero: "23105_Deeside".into(), luogo: "Shotton".into(), paese: "GB".into(), ..Default::default() };
        pc.salva_commessa(&mut prov).unwrap();
        let mut tprov = Trasferta::nuova(&prov.uuid, "", notespese_core::data::Data::new(2026, 12, 9).unwrap(), "GB");
        pc.salva_trasferta(&mut tprov).unwrap();
        notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        let pagina = get(porta, "/commesse", "responsabile").1;
        assert!(pagina.contains("23105_Deeside") && pagina.contains("proposte dai tecnici"), "{pagina}");
        assert!(get(porta, "/commesse", "amministratore").0 != 200, "le commesse le gestiscono Responsabili e Amministrazione");
        post(porta, "/commesse/nuova", "responsabile", "numero=23105&cliente=Deeside&luogo=Shotton&paese=GB");
        let doppia = post(porta, "/commesse/nuova", "responsabile", "numero=23105%20-%20Deeside&cliente=X");
        assert!(doppia.1.contains("errore") || doppia.0 == 303, "{:?}", doppia.0);
        let pagina = get(porta, "/commesse", "responsabile").1;
        assert!(pagina.contains("Simile a: 23105"), "{pagina}");
        assert_eq!(pagina.matches("action=\"/commesse/attiva\"").count(), 1, "niente doppioni sul numero ripulito");
        // uuid della commessa del server, dal modulo «Attiva/Disattiva»
        let i = pagina.find("action=\"/commesse/attiva\"").unwrap();
        let j = pagina[i..].find("name=\"id\" value=\"").unwrap() + i + 17;
        let master_uuid = pagina[j..j + pagina[j..].find('"').unwrap()].to_string();
        struct M { uuid: String }
        let m = [M { uuid: master_uuid }];
        let utente = pc.utente().unwrap().unwrap().uuid;
        std::thread::sleep(std::time::Duration::from_millis(1100)); // le modifiche si confrontano al secondo
        post(porta, "/commesse/collega", "amministrazione", &format!("utente={utente}&provvisoria={}&master={}", prov.uuid, m[0].uuid));
        assert!(!get(porta, "/commesse", "responsabile").1.contains("23105_Deeside"));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        assert_eq!(pc.trasferta(&tprov.uuid).unwrap().unwrap().commessa, m[0].uuid);
        let mc = pc.commesse(true).unwrap().into_iter().find(|c| c.uuid == m[0].uuid).unwrap();
        assert!(mc.server && mc.cliente == "Deeside");
        assert!(pc.commesse(true).unwrap().iter().all(|c| c.uuid != prov.uuid), "la provvisoria sparisce");
        notespese_core::sincro::sincronizza(&percorso_tel, &url).unwrap();
        assert_eq!(tel.trasferta(&tprov.uuid).unwrap().unwrap().commessa, m[0].uuid);
        // disattivata: non si sceglie più per le trasferte nuove
        post(porta, "/commesse/attiva", "responsabile", &format!("id={}&attiva=0", m[0].uuid));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        assert!(pc.commesse(false).unwrap().iter().all(|c| c.uuid != m[0].uuid));
        // modificata dal server: il nuovo cliente arriva al PC
        post(porta, "/commesse/modifica", "responsabile", &format!("id={}&numero=23105&cliente=Deeside%20Paper&luogo=Shotton&paese=gb", m[0].uuid));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        let mc = pc.commesse(true).unwrap().into_iter().find(|c| c.uuid == m[0].uuid).unwrap();
        assert_eq!((mc.cliente.as_str(), mc.paese.as_str()), ("Deeside Paper", "GB"));
        // il cliente scelto dall'elenco del PC: sul server si vede il nome, non l'UUID
        let mut voce = notespese_core::modelli::Voce { nome: "ICT Industrie Cartiere Tronchetti".into(), ..Default::default() };
        pc.salva_voce(notespese_core::modelli::Elenco::Clienti, &mut voce).unwrap();
        let mut c2 = Commessa { numero: "23200".into(), cliente: voce.uuid.clone(), paese: "IT".into(), ..Default::default() };
        pc.salva_commessa(&mut c2).unwrap();
        notespese_core::sincro::sincronizza(&percorso_pc, &url).unwrap();
        let pagina = get(porta, "/commesse", "responsabile").1;
        assert!(pagina.contains("ICT Industrie Cartiere Tronchetti") && !pagina.contains(&voce.uuid), "{pagina}");
        post(porta, "/commesse/da_proposta", "responsabile", &format!("utente={utente}&provvisoria={}", c2.uuid));
        let pagina = get(porta, "/commesse", "responsabile").1;
        assert!(pagina.contains("<b>23200</b></td><td>ICT Industrie Cartiere Tronchetti"), "{pagina}");
        // un dispositivo bloccato non sincronizza
        post(porta, "/dispositivi/blocca", "amministratore", &format!("id={}&blocca=1", tel.dispositivo));
        assert!(notespese_core::sincro::sincronizza(&percorso_tel, &url).is_err());
        // bloccato: si toglie dall'elenco; un attivo no
        post(porta, "/dispositivi/togli", "amministratore", &format!("id={}", pc.dispositivo));
        assert!(get(porta, "/utenti", "amministratore").1.contains(&pc.dispositivo));
        post(porta, "/dispositivi/togli", "amministratore", &format!("id={}", tel.dispositivo));
        assert!(!get(porta, "/utenti", "amministratore").1.contains(&tel.dispositivo));
        // ruoli: solo chi ha il permesso Ruoli; un ruolo nuovo entra con i suoi permessi
        assert_eq!(get(porta, "/ruoli", "amministratore").0, 200);
        assert!(get(porta, "/ruoli", "responsabile").0 != 200);
        post(porta, "/ruoli/aggiungi", "amministratore", "nome=Capo+cantiere");
        post(porta, "/ruoli/aggiungi", "amministratore", "nome=IT");
        assert!(get(porta, "/", "Capo%20cantiere").1.contains("Accesso"), "senza permessi non entra");
        let mut corpo: Vec<String> = Vec::new();
        for (r, p) in [("Responsabile", "note_vedi"), ("Responsabile", "note_approva"), ("Amministrazione", "note_vedi"), ("Amministrazione", "note_rimborsa"), ("Amministratore", "server"), ("Capo cantiere", "note_vedi"), ("IT", "utenti")] {
            corpo.push(format!("{}={}", codifica_url(&format!("{r}|{p}")), "1"));
        }
        post(porta, "/ruoli/salva", "amministratore", &corpo.join("&"));
        assert_eq!(get(porta, "/archivio", "Capo%20cantiere").0, 200);
        // IT con solo «Utenti e dispositivi»: niente note spese, né in Home né aprendo una nota
        let (c, r) = get(porta, "/home", "IT");
        assert!(c / 100 == 3 && r.contains("Location: /utenti"), "{r}");
        assert!(get(porta, "/nota?id=x", "IT").1.contains("Location: /utenti"));
        let pagina = get(porta, "/utenti", "IT").1;
        assert!(!pagina.contains("Note da approvare") && !pagina.contains("Archivio note"), "{pagina}");
        assert!(get(porta, "/commesse", "responsabile").0 != 200, "tolto il permesso Commesse");
        assert_eq!(get(porta, "/utenti", "amministratore").0, 200, "Utenti resta sempre all'Amministratore");
        // utente disattivato: i suoi dispositivi si bloccano
        post(porta, "/utenti/modifica", "amministratore", &format!("id={utente}&nome=Angelo+Mandaglio&email=angelo%40fis.it&ruolo=Tecnico"));
        assert!(notespese_core::sincro::sincronizza(&percorso_pc, &url).is_err());
        assert!(get(porta, "/utenti", "amministratore").1.contains("Disattivato"));
        drop((pc, tel));
        let _ = std::fs::remove_dir_all(&cartella);
    }

    #[test]
    fn ora() {
        assert_eq!(pagine::ora_italiana("2026-12-07T13:05:00Z"), "07/12/2026 14:05");
        assert_eq!(pagine::ora_italiana("2026-07-01T23:30:00Z"), "02/07/2026 01:30");
    }
}
