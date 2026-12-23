//! Le pagine web del server, come nel prototipo approvato: accesso, note da
//! approvare (o da controllare), dettaglio della nota, archivio, utenti e
//! dispositivi. HTML fatto qui, senza script: ogni azione è un modulo.

use notespese_core::data::Data;

use crate::archivio::{ArchivioServer, Dispositivo, Nota, STATI};
use crate::ruoli::{Permesso, DI_SERIE};

/// Chi sta usando le pagine: il suo ruolo con i permessi della pagina Ruoli
/// (per ora il ruolo si sceglie all'accesso: prova).
#[derive(Debug, Clone, PartialEq)]
pub struct Ruolo {
    pub nome: String,
    pub permessi: Vec<Permesso>,
    /// Chi è entrato (uuid e nome): firma le approvazioni.
    pub utente: String,
    pub chi: String,
    /// Entrato con la password provvisoria: prima la cambia.
    pub provvisoria: bool,
}

impl Ruolo {
    /// Dal cookie (nome del ruolo, maiuscole indifferenti); `None` se non c'è
    /// o se non può entrare in nessuna pagina (es. Tecnico).
    #[cfg(test)]
    pub fn da_codice(a: &ArchivioServer, s: &str) -> Option<Ruolo> {
        let s = notespese_core::invio::campi_modulo(&format!("r={s}")).into_iter().next().map(|(_, v)| v).unwrap_or_default();
        let nome = a.ruoli().ok()?.into_iter().find(|r| r.eq_ignore_ascii_case(s.trim()))?;
        let permessi = a.permessi_di(&nome);
        (!permessi.is_empty()).then_some(Ruolo { chi: nome.clone(), nome, permessi, utente: String::new(), provvisoria: false })
    }
    /// L'utente entrato con la sua password: il ruolo è il suo (permessi
    /// della pagina Ruoli, sempre aggiornati). `None` se il ruolo non apre pagine.
    pub fn di_utente(a: &ArchivioServer, u: &crate::archivio::Utente) -> Option<Ruolo> {
        let permessi = a.permessi_di(&u.ruolo);
        (!permessi.is_empty()).then(|| Ruolo { nome: u.ruolo.clone(), permessi, utente: u.uuid.clone(), chi: u.nome.clone(), provvisoria: u.provvisoria })
    }
    pub fn nome(&self) -> &str {
        &self.nome
    }
    pub fn puo(&self, p: Permesso) -> bool {
        self.permessi.contains(&p)
    }
    /// Può vedere le note spese (Home, dettaglio, PDF)? Un ruolo come «IT»
    /// con solo Utenti e dispositivi no.
    pub fn vede_note(&self) -> bool {
        self.puo(Permesso::NoteVedi) || self.puo(Permesso::NoteApprova) || self.puo(Permesso::NoteRimborsa)
    }
    /// La prima pagina che può aprire (dopo l'accesso e per «/»).
    pub fn prima_pagina(&self) -> &'static str {
        if self.vede_note() {
            "/home"
        } else if self.puo(Permesso::Commesse) || self.puo(Permesso::Proposte) {
            "/commesse"
        } else if self.puo(Permesso::Ore) {
            "/ore"
        } else if self.puo(Permesso::Utenti) {
            "/utenti"
        } else if self.puo(Permesso::Ruoli) {
            "/ruoli"
        } else if self.puo(Permesso::Server) {
            "/server"
        } else {
            "/vpn"
        }
    }
    /// Stati delle note nella Home: da approvare e/o da rimborsare.
    pub fn stati_home(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if !self.vede_note() {
            return v;
        }
        if self.puo(Permesso::NoteApprova) || !self.puo(Permesso::NoteRimborsa) {
            v.push("Inviata");
        }
        if self.puo(Permesso::NoteRimborsa) {
            v.push("Da rimborsare");
        }
        v
    }
}

/// Testo sicuro dentro l'HTML.
pub fn h(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// Euro da centesimi: «1.291,82 €».
pub fn euro(c: i64) -> String {
    format!("{} €", notespese_core::modelli::formato_importo(c * 10, 2))
}

/// «2026-12-07T13:05:00Z» → «07/12/2026 14:05» (ora italiana).
pub fn ora_italiana(utc: &str) -> String {
    notespese_core::fuso::ora_italiana(utc)
}

/// Giorni passati da un istante UTC.
fn giorni_da(utc: &str) -> i64 {
    match Data::parse(utc.get(..10).unwrap_or("")) {
        Some(d) => notespese_core::data::oggi().giorni() - d.giorni(),
        None => 0,
    }
}

fn badge(stato: &str) -> String {
    let classe = match stato {
        "Inviata" => "b-inviata",
        "Approvata" => "b-approvata",
        "Da rimborsare" => "b-darimb",
        "Rimborsata" => "b-rimb",
        "Respinta" => "b-respinta",
        _ => "",
    };
    format!("<span class=\"badge {classe}\">{}</span>", h(stato))
}

const STILE: &str = r#"
*{box-sizing:border-box}
body{margin:0;background:#F3F5F8;font-family:Roboto,"Segoe UI",system-ui,sans-serif;color:#1B1F24;font-size:15px}
a{color:#1F5FA8;text-decoration:none}a:hover{color:#174A84}
button,.btn{font-family:inherit;cursor:pointer;height:40px;padding:0 16px;border-radius:8px;font-size:15px;font-weight:700;border:0;background:#1F5FA8;color:#fff;display:inline-flex;align-items:center}
.btn-bianco{background:#fff;color:#1B1F24;border:1px solid #C4CCD6;font-weight:400}
.btn-verde{background:#2E7D32}.btn-rosso{background:#fff;color:#5E3F96;border:1px solid #8E6FC0}.btn-rosso-pieno{background:#C62828}
.tutto{display:flex;flex-wrap:wrap;min-height:100vh}
nav{flex:1 1 230px;max-width:100%;background:#fff;border-right:1px solid #D5DCE5;padding:20px 14px;display:flex;flex-direction:column;gap:6px}
nav .voce{display:flex;justify-content:space-between;align-items:center;height:42px;padding:0 12px;border-radius:8px;color:#1B1F24}
nav .voce.attiva{background:#E3EEFA;color:#174A84;font-weight:700}
nav .conta{min-width:22px;padding:1px 7px;border-radius:999px;background:#C25A0E;color:#fff;font-size:12px;font-weight:700;text-align:center}
.marchio{font-size:12px;font-weight:700;color:#1F5FA8;letter-spacing:.06em;padding:0 10px}
main{flex:999 1 560px;min-width:0;padding:28px 32px 48px;display:flex;flex-direction:column;gap:18px}
h1{margin:0;font-size:28px}
.sotto{color:#4A5563}
.avviso{background:#E7F4E8;border:1px solid #A9D5AD;color:#1E5E25;border-radius:8px;padding:10px 14px;font-weight:500}
.errore{background:#FBE4E4;border:1px solid #E7A5A5;color:#A32020;border-radius:8px;padding:10px 14px;font-weight:500}
.riquadri{display:flex;flex-wrap:wrap;gap:14px}
.riquadro{flex:1 1 200px;background:#fff;border:1px solid #D5DCE5;border-radius:10px;padding:14px 16px}
.riquadro .t{font-size:13px;color:#4A5563}.riquadro .v{font-size:26px;font-weight:700}
.carta{background:#fff;border:1px solid #D5DCE5;border-radius:10px;overflow-x:auto}
table{border-collapse:collapse;width:100%;min-width:820px;font-size:14px}
th{background:#1F5FA8;color:#fff;text-align:left;padding:10px 12px;white-space:nowrap}
td{padding:11px 12px;border-bottom:1px solid #E3E8EE;vertical-align:top}
th.n,td.n{text-align:right}
.chiara th{background:#EEF3F9;color:#1B1F24}
.rimb{color:#A8470B;font-weight:700}
.badge{display:inline-block;padding:3px 10px;border-radius:999px;font-size:13px;font-weight:700;background:#EEF1F4;color:#33404F}
.b-inviata{background:#FFF1DC;color:#8A5300}.b-approvata{background:#E3EEFA;color:#174A84}.b-darimb{background:#EDE7FA;color:#4B2E8A}.b-rimb{background:#E7F4E8;color:#1E5E25}.b-respinta{background:#FBE4E4;color:#A32020}
.pill{padding:2px 8px;border-radius:999px;font-size:12px;font-weight:700;background:#EEF1F4;color:#33404F;margin-right:4px}
.p-senza{background:#FFF1DC;color:#8A5300}.p-doppia{background:#FBE4E4;color:#A32020}.p-banca{background:#E7F4E8;color:#1E5E25}
.griglia{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));background:#fff;border:1px solid #D5DCE5;border-radius:10px;overflow:hidden}
.griglia div{padding:10px 14px;border-right:1px solid #E3E8EE;border-bottom:1px solid #E3E8EE}
.griglia .t{font-size:12px;color:#4A5563}.griglia .v{font-weight:700}
.sezione{padding:12px 14px 6px;font-weight:700;color:#1F5FA8}
.azioni{background:#fff;border:1px solid #D5DCE5;border-radius:10px;padding:16px;display:flex;flex-wrap:wrap;gap:10px;align-items:center}
textarea,input,select{font-family:inherit;font-size:15px;border:1px solid #C4CCD6;border-radius:8px;padding:8px 10px}
.filtri{display:flex;flex-wrap:wrap;gap:8px}.filtri a{height:36px;padding:0 14px;border-radius:999px;border:1px solid #C4CCD6;background:#fff;color:#1B1F24;display:inline-flex;align-items:center}
.filtri a.su{background:#1F5FA8;color:#fff;border-color:#1F5FA8;font-weight:700}
.accesso{flex:1 1 100%;display:flex;align-items:center;justify-content:center;padding:48px 16px}
.scheda{width:100%;max-width:460px;background:#fff;border:1px solid #D5DCE5;border-radius:12px;padding:36px;display:flex;flex-direction:column;gap:18px}
.ok{color:#1E5E25;font-weight:700}.ko{color:#A32020;font-weight:700}.grigio{color:#4A5563;font-size:12px}
@media (max-width:700px){.griglia{grid-template-columns:repeat(2,minmax(0,1fr))}main{padding:20px 14px}}
"#;

fn pagina(titolo: &str, corpo: &str) -> String {
    format!(
        "<!doctype html><html lang=\"it\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{} · Note spese FIS</title><style>{STILE}</style></head><body>{corpo}</body></html>",
        h(titolo)
    )
}

/// Pagina con il menu a sinistra.
fn con_menu(a: &ArchivioServer, r: Ruolo, attiva: &str, titolo: &str, avviso: &str, errore: &str, contenuto: &str) -> String {
    let in_attesa = a.note(&r.stati_home()).map(|v| v.len()).unwrap_or(0);
    let mut voci = Vec::new();
    if r.vede_note() {
        voci.push(("home", "/home", titolo_home(&r).0, in_attesa));
    }
    if r.puo(Permesso::NoteVedi) {
        voci.push(("archivio", "/archivio", "Archivio note", 0));
    }
    // ogni pagina con il suo permesso (pagina Ruoli)
    if r.puo(Permesso::Commesse) || r.puo(Permesso::Proposte) {
        let proposte = if r.puo(Permesso::Proposte) { a.proposte().map(|v| v.len()).unwrap_or(0) } else { 0 };
        voci.push(("commesse", "/commesse", "Commesse", proposte));
    }
    if r.puo(Permesso::Ore) {
        voci.push(("ore", "/ore", "Ore di trasferta", 0));
    }
    if r.puo(Permesso::Utenti) {
        voci.push(("utenti", "/utenti", "Utenti e dispositivi", 0));
    }
    if r.puo(Permesso::Ruoli) {
        voci.push(("ruoli", "/ruoli", "Ruoli", 0));
    }
    if r.puo(Permesso::Server) {
        voci.push(("server", "/server", "Server e backup", 0));
    }
    if r.puo(Permesso::Vpn) {
        let da_aggiungere = a.dispositivi().unwrap_or_default().iter().filter(|d| !d.bloccato && !d.wg_pubblica.is_empty() && !d.wg_aggiunto).count();
        voci.push(("vpn", "/vpn", "Collegamento sicuro", da_aggiungere));
    }
    let menu: String = voci
        .iter()
        .map(|(id, url, nome, n)| {
            format!(
                "<a class=\"voce{}\" href=\"{url}\">{nome}{}</a>",
                if *id == attiva { " attiva" } else { "" },
                if *n > 0 { format!("<span class=\"conta\">{n}</span>") } else { String::new() }
            )
        })
        .collect();
    let mut messaggi = String::new();
    if !avviso.is_empty() {
        messaggi.push_str(&format!("<div class=\"avviso\">{}</div>", h(avviso)));
    }
    if !errore.is_empty() {
        messaggi.push_str(&format!("<div class=\"errore\">{}</div>", h(errore)));
    }
    pagina(
        titolo,
        &format!(
            "<div class=\"tutto\"><nav><span class=\"marchio\">FIS IMPIANTI</span><span style=\"font-size:18px;font-weight:700;padding:0 10px 12px\">Note spese</span>{menu}
            <div style=\"flex:1\"></div><div style=\"border-top:1px solid #E3E8EE;padding:12px 10px 0;display:flex;flex-direction:column;gap:2px\">
            <span style=\"font-weight:700;font-size:14px\">{}</span><span class=\"grigio\">{}</span>
            <a class=\"voce{}\" style=\"margin-top:6px\" href=\"/password\">Cambia password</a>
            <a class=\"btn btn-bianco\" style=\"margin-top:8px;justify-content:center\" href=\"/esci\">Esci</a></div></nav>
            <main>{messaggi}{contenuto}</main></div>",
            h(&r.chi),
            h(r.nome()),
            if attiva == "password" { " attiva" } else { "" }
        ),
    )
}

/// Primo accesso (nessuno ha ancora una password): si sceglie chi è
/// l'amministratore, o se ne crea uno, e la sua password. Si fa una volta sola.
pub fn primo_accesso(candidati: &[crate::archivio::Utente], errore: &str) -> String {
    let errore = if errore.is_empty() { String::new() } else { format!("<div class=\"errore\">{}</div>", h(errore)) };
    let scelta = if candidati.is_empty() {
        r#"<input type="hidden" name="utente" value="">"#.to_string()
    } else {
        let opzioni: String = candidati.iter().map(|u| format!("<option value=\"{}\">{} ({})</option>", h(&u.uuid), h(&u.nome), h(&u.ruolo))).collect();
        format!(
            r#"<label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Chi sei</span>
        <select name="utente">{opzioni}<option value="">Un altro: nuovo amministratore (scrivi il nome qui sotto)</option></select></label>
        <span style="font-size:13px;color:#4A5563;margin-top:-6px">Se scrivi il nome qui sotto, vale il nome scritto.</span>"#
        )
    };
    pagina(
        "Primo accesso",
        &format!(
            r#"<div class="tutto"><div class="accesso"><div class="scheda">
        <div><div class="marchio" style="padding:0">FIS IMPIANTI</div><h1 style="font-size:26px">Primo accesso</h1></div>
        <p style="margin:0;color:#4A5563;line-height:1.5">Nessuno ha ancora una password per queste pagine. Scegli l'amministratore e la sua password: si fa <b>una volta sola</b>, poi gli altri ricevono una password provvisoria dalla pagina Utenti.</p>
        {errore}
        <form method="post" action="/primo" style="display:flex;flex-direction:column;gap:12px">
        {scelta}
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Nome e cognome{}</span>
        <input name="nome" autocomplete="name" placeholder="es. Angelo Mandaglio"></label>
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Password (almeno 8 caratteri)</span>
        <input name="nuova" type="password" autocomplete="new-password" minlength="8" required></label>
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Ripeti la password</span>
        <input name="ripeti" type="password" autocomplete="new-password" minlength="8" required></label>
        <button class="btn-verde" style="height:44px">Salva ed entra</button></form>
        </div></div></div>"#,
            if candidati.is_empty() { "" } else { " (con questo entrerai)" }
        ),
    )
}

/// Pagina di accesso: nome (o email) e password.
pub fn accesso(errore: &str, chi: &str) -> String {
    let errore = if errore.is_empty() { String::new() } else { format!("<div class=\"errore\">{}</div>", h(errore)) };
    pagina(
        "Accesso",
        &format!(
            r#"<div class="tutto"><div class="accesso"><div class="scheda">
        <div><div class="marchio" style="padding:0">FIS IMPIANTI</div><h1 style="font-size:26px">Note spese · server</h1></div>
        {errore}
        <form method="post" action="/entra" style="display:flex;flex-direction:column;gap:12px">
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Nome e cognome, o email</span>
        <input name="utente" value="{}" autocomplete="username" required autofocus></label>
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Password</span>
        <input name="password" type="password" autocomplete="current-password" required></label>
        <button class="btn-verde" style="height:44px">Entra</button></form>
        <p style="margin:0;color:#4A5563;font-size:13px;line-height:1.5">Il nome va scritto come nella pagina Utenti (maiuscole e spazi non contano). Password dimenticata? Chiedi all'amministratore una password provvisoria.</p>
        </div></div></div>"#,
            h(chi)
        ),
    )
}

/// Cambio della password (obbligatorio con quella provvisoria).
pub fn cambia_password(a: &ArchivioServer, r: Ruolo, errore: &str, avviso: &str) -> String {
    let spiega = if r.provvisoria {
        "<p class=\"sotto\" style=\"margin:0\"><b>Stai usando la password provvisoria:</b> scegline una tua per continuare. La sai solo tu: nel server resta solo la sua impronta.</p>"
    } else {
        "<p class=\"sotto\" style=\"margin:0\">La password nuova vale da subito; gli altri browser in cui eri entrato si scollegano.</p>"
    };
    let contenuto = format!(
        r#"<div><h1>Cambia password</h1></div>{spiega}
        <form class="azioni" method="post" action="/password" style="flex-direction:column;align-items:stretch;max-width:420px">
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Password attuale{}</span><input name="attuale" type="password" autocomplete="current-password" required></label>
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Password nuova (almeno 8 caratteri)</span><input name="nuova" type="password" autocomplete="new-password" minlength="8" required></label>
        <label style="display:flex;flex-direction:column;gap:4px"><span style="font-size:13px;font-weight:700">Ripeti la password nuova</span><input name="ripeti" type="password" autocomplete="new-password" minlength="8" required></label>
        <button class="btn-verde" style="height:42px">Salva la password</button></form>"#,
        if r.provvisoria { " (la provvisoria)" } else { "" }
    );
    con_menu(a, r, "password", "Cambia password", avviso, errore, &contenuto)
}

fn riga_nota(n: &Nota, attesa: bool) -> String {
    let giorni = giorni_da(&n.aggiornata);
    let quando = if attesa {
        let colore = if giorni > 7 { "#A32020" } else { "#4A5563" };
        let testo = match giorni {
            0 => "oggi".to_string(),
            1 => "in attesa da 1 giorno".to_string(),
            g => format!("in attesa da {g} giorni"),
        };
        format!("<td>{}<br><span style=\"font-size:12px;color:{colore}\">{testo}</span></td>", h(&ora_italiana(&n.aggiornata)))
    } else {
        String::new()
    };
    format!(
        "<tr><td style=\"font-weight:500\">{}</td><td><b>{}</b> – {}</td><td>{}</td><td class=\"n rimb\">{}</td><td class=\"n\">{}</td>{quando}<td>{}</td><td><a class=\"btn\" href=\"/nota?id={}\">Apri</a></td></tr>",
        h(&n.n.dipendente),
        h(&n.n.commessa),
        h(&n.n.luogo),
        h(&n.n.periodo),
        euro(n.n.rimborso),
        euro(n.n.carta),
        badge(&n.stato),
        notespese_core::invio::codifica_url(&n.n.trasferta)
    )
}

/// Titolo e spiegazione della Home, secondo cosa può fare il ruolo.
fn titolo_home(r: &Ruolo) -> (&'static str, &'static str) {
    match (r.puo(Permesso::NoteApprova), r.puo(Permesso::NoteRimborsa)) {
        (true, true) => ("Note da approvare e rimborsare", "Note inviate dai tecnici da approvare, e approvate da rimborsare."),
        (true, false) => ("Note da approvare", "Note spese inviate dai tecnici, in attesa della tua approvazione."),
        (false, true) => ("Note da rimborsare", "Approvate dai responsabili, con spese in contanti, carta personale o chilometri da pagare al dipendente."),
        (false, false) => ("Note da approvare", "Vista di sola lettura: approvano i responsabili."),
    }
}

pub fn home(a: &ArchivioServer, r: Ruolo, avviso: &str, errore: &str) -> String {
    let note = a.note(&r.stati_home()).unwrap_or_default();
    let (titolo, sotto) = titolo_home(&r);
    let righe: String = note.iter().map(|n| riga_nota(n, true)).collect();
    let vuota = if note.is_empty() { "<div style=\"padding:28px;text-align:center;color:#4A5563\">Nessuna nota in attesa.</div>" } else { "" };
    let contenuto = format!(
        "<div><h1>{titolo}</h1><span class=\"sotto\">{sotto}</span></div>
        <div class=\"riquadri\"><div class=\"riquadro\"><div class=\"t\">Note in elenco</div><div class=\"v\">{}</div></div>
        <div class=\"riquadro\"><div class=\"t\">Da rimborsare ai dipendenti</div><div class=\"v rimb\">{}</div></div>
        <div class=\"riquadro\"><div class=\"t\">Pagato con la carta aziendale</div><div class=\"v\">{}</div></div></div>
        <div class=\"carta\"><table><tr><th>Dipendente</th><th>Commessa</th><th>Periodo</th><th class=\"n\">Da rimborsare</th><th class=\"n\">Carta az.</th><th>Inviata</th><th>Stato</th><th></th></tr>{righe}</table>{vuota}</div>",
        note.len(),
        euro(note.iter().map(|n| n.n.rimborso).sum()),
        euro(note.iter().map(|n| n.n.carta).sum()),
    );
    con_menu(a, r, "home", titolo, avviso, errore, &contenuto)
}

pub fn dettaglio(a: &ArchivioServer, r: Ruolo, id: &str, errore: &str) -> Option<String> {
    let n = a.nota(id).ok()??;
    let id_url = notespese_core::invio::codifica_url(id);
    // stessa data, stesso esercente e stesso importo: forse lo scontrino è inserito due volte
    let doppia = |s: &notespese_core::invio::RigaNota| {
        n.n.spese.iter().filter(|x| x.data == s.data && x.importo == s.importo && x.esercente.trim().eq_ignore_ascii_case(s.esercente.trim())).count() > 1
    };
    let doppie = n.n.spese.iter().filter(|s| doppia(s)).count();
    let avviso_doppie = if doppie > 0 {
        format!("<div class=\"errore\">Attenzione: {doppie} spese hanno stessa data, esercente e importo. Forse lo stesso scontrino è stato inserito due volte.</div>")
    } else {
        String::new()
    };
    let spese: String = n
        .n
        .spese
        .iter()
        .map(|s| {
            let doppione = if doppia(s) { "<span class=\"pill p-doppia\">doppione?</span>" } else { "" };
            let scontrino = if s.scontrino { "<span class=\"pill\">scontrino</span>" } else { "<span class=\"pill p-senza\">senza scontrino</span>" };
            let banca = if s.banca { "<span class=\"pill p-banca\">estratto conto ok</span>" } else { "" };
            format!(
                "<tr><td>{}</td><td style=\"font-weight:500\">{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td class=\"n\"><b>{}</b></td><td>{doppione}{scontrino}{banca}</td></tr>",
                h(&s.data),
                h(&s.esercente),
                h(&s.categoria),
                h(&s.pagamento),
                h(&s.importo),
                euro(s.euro)
            )
        })
        .collect();
    let km: String = n
        .n
        .km
        .iter()
        .map(|k| {
            format!(
                "<tr><td>{}</td><td>{}</td><td style=\"font-size:13px\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\"><b>{}</b></td></tr>",
                h(&k.data),
                h(&k.percorso),
                h(&k.auto),
                k.km,
                h(&k.tariffa),
                euro(k.euro)
            )
        })
        .collect();
    let tabella_km = if km.is_empty() {
        String::new()
    } else {
        format!("<div class=\"sezione\">Rimborsi chilometrici</div><table class=\"chiara\"><tr><th>Data</th><th>Percorso</th><th>Auto</th><th class=\"n\">Km</th><th class=\"n\">€/km</th><th class=\"n\">Euro</th></tr>{km}</table>")
    };
    let storia: String = a
        .storia(id)
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let motivo = if p.motivo.is_empty() { String::new() } else { format!(": «{}»", h(&p.motivo)) };
            format!("<li>{} · <b>{}</b> ({}){motivo}</li>", h(&ora_italiana(&p.quando)), h(&p.azione), h(&p.chi))
        })
        .collect();
    let azioni = match (n.stato.as_str(), r.puo(Permesso::NoteApprova), r.puo(Permesso::NoteRimborsa)) {
        ("Inviata", true, _) => format!(
            "<form class=\"azioni\" method=\"post\" action=\"/nota/azione\"><input type=\"hidden\" name=\"id\" value=\"{}\">
            <button class=\"btn-verde\" name=\"azione\" value=\"Approvata\" style=\"height:46px\">Approva</button>
            <label for=\"motivo\" style=\"flex:1 1 300px;display:flex;flex-direction:column;gap:4px\"><span style=\"font-size:13px;color:#4A5563\">Per respingerla scrivi il motivo (il dipendente lo legge e corregge)</span>
            <textarea id=\"motivo\" name=\"motivo\" rows=\"2\" placeholder=\"es. manca lo scontrino della cena del 30/11\"></textarea></label>
            <button class=\"btn-rosso\" name=\"azione\" value=\"Respinta\" style=\"height:46px\">Respingi</button></form>",
            h(id)
        ),
        ("Da rimborsare", _, true) => format!(
            "<form class=\"azioni\" method=\"post\" action=\"/nota/azione\"><input type=\"hidden\" name=\"id\" value=\"{}\">
            <button class=\"btn-verde\" name=\"azione\" value=\"Rimborsata\" style=\"height:46px\">Segna rimborsata ({})</button>
            <span class=\"sotto\" style=\"font-size:13px\">Chiude la nota: il dipendente la vede «rimborsata». Le spese con la carta aziendale vanno al dipartimento fiscale.</span>
            <span style=\"flex:1\"></span><input name=\"motivo\" placeholder=\"motivo, per respingerla\" style=\"min-width:240px\">
            <button class=\"btn-rosso\" name=\"azione\" value=\"Respinta\">Respingi</button></form>",
            h(id),
            euro(n.n.rimborso)
        ),
        _ => String::new(),
    };
    let motivo = if n.stato == "Respinta" && !n.motivo.is_empty() {
        format!("<div class=\"errore\">Respinta: «{}»</div>", h(&n.motivo))
    } else {
        String::new()
    };
    let contenuto = format!(
        "<div style=\"display:flex;flex-wrap:wrap;align-items:center;gap:12px\"><a class=\"btn btn-bianco\" href=\"/home\">‹ Indietro</a>
        <h1 style=\"font-size:26px;flex:1 1 300px\">Nota spese {} – {}</h1>{}</div>{motivo}{avviso_doppie}
        <div class=\"griglia\">
        <div><div class=\"t\">Dipendente</div><div class=\"v\">{}</div></div>
        <div><div class=\"t\">Cliente / Paese</div><div class=\"v\">{} · {}</div></div>
        <div><div class=\"t\">Periodo</div><div class=\"v\">{}</div></div>
        <div><div class=\"t\">Data nota · ricevuta</div><div class=\"v\">{} · {}</div></div>
        <div><div class=\"t\">Stato commessa</div><div class=\"v\">{}</div></div>
        <div><div class=\"t\">Da rimborsare</div><div class=\"v rimb\" style=\"font-size:18px\">{}</div></div>
        <div><div class=\"t\">Carta aziendale</div><div class=\"v\" style=\"font-size:18px\">{}</div></div>
        <div><div class=\"t\">Documento</div><a class=\"v\" href=\"/nota/pdf?id={id_url}\" target=\"_blank\">Apri il PDF della nota</a> · <a class=\"v\" href=\"/nota/excel?id={id_url}\">Scarica l'Excel</a></div></div>
        <div class=\"carta\"><div class=\"sezione\">Spese</div><table class=\"chiara\"><tr><th>Data</th><th>Esercente</th><th>Categoria</th><th>Pagamento</th><th class=\"n\">Importo</th><th class=\"n\">Euro</th><th>Controlli</th></tr>{spese}</table>{tabella_km}<div style=\"height:10px\"></div></div>
        {azioni}
        <div class=\"carta\" style=\"padding:4px 14px\"><div class=\"sezione\" style=\"padding-left:0\">Storia</div><ul style=\"margin:0 0 12px;padding-left:20px;line-height:1.7\">{storia}</ul></div>",
        h(&n.n.commessa),
        h(&n.n.luogo),
        badge(&n.stato),
        h(&n.n.dipendente),
        h(&n.n.cliente),
        h(&n.n.paese),
        h(&n.n.periodo),
        h(&n.n.data_nota),
        h(&ora_italiana(&n.ricevuta)),
        h(&n.n.stato_commessa),
        euro(n.n.rimborso),
        euro(n.n.carta),
    );
    Some(con_menu(a, r, "home", &format!("Nota {}", n.n.commessa), "", errore, &contenuto))
}

pub fn archivio(a: &ArchivioServer, r: Ruolo, filtro: &str) -> String {
    let filtro = if STATI.contains(&filtro) { filtro } else { "" };
    let note = a.note(if filtro.is_empty() { &[] } else { std::slice::from_ref(&filtro) }).unwrap_or_default();
    let mut filtri = format!("<a class=\"{}\" href=\"/archivio\">Tutte</a>", if filtro.is_empty() { "su" } else { "" });
    for s in STATI {
        filtri.push_str(&format!(
            "<a class=\"{}\" href=\"/archivio?filtro={}\">{s}</a>",
            if filtro == s { "su" } else { "" },
            notespese_core::invio::codifica_url(s)
        ));
    }
    let righe: String = note.iter().rev().map(|n| riga_nota(n, false)).collect();
    let contenuto = format!(
        "<h1>Archivio note spese</h1><div class=\"filtri\">{filtri}</div>
        <div class=\"carta\"><table><tr><th>Dipendente</th><th>Commessa</th><th>Periodo</th><th class=\"n\">Da rimborsare</th><th class=\"n\">Carta az.</th><th>Stato</th><th></th></tr>{righe}</table></div>"
    );
    con_menu(a, r, "archivio", "Archivio", "", "", &contenuto)
}

/// Collegamento sicuro del telefono: indirizzo, impronta e le righe [Peer]
/// da incollare nel WireGuard dell'azienda.
fn testo_wireguard(d: &Dispositivo, nome_utente: &str, torna: &str) -> String {
    if d.wg_pubblica.is_empty() || d.bloccato {
        return String::new();
    }
    let impronta = notespese_core::wireguard::impronta_chiave(&d.wg_pubblica);
    let peer = notespese_core::wireguard::ConfigWg::peer(&format!("{nome_utente} · {}", d.nome), &d.wg_pubblica, &d.wg_ip);
    let (stato, bottone) = if d.wg_aggiunto {
        ("<span class=\"ok\">VPN attiva</span>", ("0", "btn-bianco", "Segna come tolto dal WireGuard"))
    } else {
        ("<b style=\"color:#9A5B00\">VPN da aggiungere al WireGuard</b>", ("1", "btn-verde", "Fatto: aggiunto al WireGuard"))
    };
    format!(
        "<details style=\"margin-top:8px\"{}><summary style=\"cursor:pointer\">{stato} · {} · impronta <b style=\"font-family:Consolas,monospace\">{}</b></summary>
        <div style=\"display:flex;flex-direction:column;gap:6px;margin-top:6px;max-width:460px\">
        <span class=\"sotto\" style=\"font-size:12px\">Prima di incollare, controlla che l'impronta sia uguale a quella sul telefono (Impostazioni › Collegamento sicuro).</span>
        <pre style=\"margin:0;background:#F4F6F9;border:1px solid #D5DCE5;border-radius:8px;padding:10px;font-size:12px;white-space:pre-wrap;user-select:all\">{}</pre>
        <form method=\"post\" action=\"/dispositivi/wireguard\"><input type=\"hidden\" name=\"torna\" value=\"{}\"><input type=\"hidden\" name=\"id\" value=\"{}\"><input type=\"hidden\" name=\"aggiunto\" value=\"{}\"><button class=\"{}\" style=\"height:32px;font-size:13px\">{}</button></form></div></details>",
        if d.wg_aggiunto { "" } else { " open" },
        h(&d.wg_ip),
        h(&impronta),
        h(&peer),
        h(torna),
        h(&d.uuid),
        bottone.0,
        bottone.1,
        bottone.2
    )
}

/// Dati del WireGuard dell'azienda (pagine Server e backup e Collegamento sicuro).
fn modulo_wireguard(a: &ArchivioServer, torna: &str) -> String {
    let wv = |k: &str| h(&a.impostazione(k).unwrap_or_default());
    format!(
        "<form class=\"azioni\" method=\"post\" action=\"/server/wireguard\" style=\"align-items:flex-end\"><input type=\"hidden\" name=\"torna\" value=\"{}\">
        <span style=\"flex:1 1 100%;font-size:16px;font-weight:700\">Collegamento sicuro fuori sede (WireGuard dell'azienda) · {}</span>
        <span class=\"sotto\" style=\"flex:1 1 100%;font-size:13px\">Solo dati pubblici: la chiave privata del WireGuard non va scritta qui. I telefoni li ricevono quando si attivano o sincronizzano in ufficio; il peer di ogni telefono lo aggiungi tu (pagina Collegamento sicuro o Utenti). Tutto vuoto = spento.</span>
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 260px\"><span style=\"font-size:13px;font-weight:700\">Indirizzo pubblico e porta (Endpoint)</span><input name=\"endpoint\" value=\"{}\" placeholder=\"vpn.azienda.it:51820\"></label>
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 380px\"><span style=\"font-size:13px;font-weight:700\">Chiave PUBBLICA del WireGuard</span><input name=\"chiave\" value=\"{}\" placeholder=\"44 caratteri, finisce con =\" style=\"font-family:Consolas,monospace\"></label>
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 220px\"><span style=\"font-size:13px;font-weight:700\">Reti dell'ufficio da raggiungere</span><input name=\"reti\" value=\"{}\" placeholder=\"168.68.88.0/24\"></label>
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 220px\"><span style=\"font-size:13px;font-weight:700\">Indirizzi del tunnel per i telefoni</span><input name=\"pool\" value=\"{}\" placeholder=\"10.10.1.20-10.10.1.99\"></label>
        <button class=\"btn-verde\">Salva</button></form>",
        h(torna),
        if a.wireguard_azienda().is_some() { "<span class=\"ok\">acceso</span>" } else { "<span class=\"grigio\">spento</span>" },
        wv("wg_endpoint"),
        wv("wg_chiave"),
        wv("wg_reti"),
        wv("wg_pool")
    )
}

fn testo_dispositivo(d: &Dispositivo) -> String {
    let stato = if d.bloccato { "<span class=\"ko\">Bloccato</span>" } else { "<span class=\"ok\">Attivo</span>" };
    let sync = if d.ultima_sync.is_empty() { String::new() } else { format!("ultima sincronizzazione {}", ora_italiana(&d.ultima_sync)) };
    format!(
        "{stato} · {} <b>{}</b><br><span class=\"grigio\">{}</span>
        <form method=\"post\" action=\"/dispositivi/blocca\" style=\"margin-top:6px\"><input type=\"hidden\" name=\"id\" value=\"{}\"><input type=\"hidden\" name=\"blocca\" value=\"{}\">
        <button class=\"{}\" style=\"height:32px;font-size:13px\">{}</button></form>{}",
        h(&d.tipo),
        h(&d.nome),
        h(&sync),
        h(&d.uuid),
        if d.bloccato { "0" } else { "1" },
        if d.bloccato { "btn-bianco" } else { "btn-rosso" },
        if d.bloccato { "Sblocca" } else { "Blocca" },
        // un dispositivo bloccato (perso, sostituito) si può togliere dall'elenco
        if d.bloccato {
            format!(
                "<form method=\"post\" action=\"/dispositivi/togli\" style=\"margin-top:6px\"><input type=\"hidden\" name=\"id\" value=\"{}\">
                <button class=\"btn-bianco\" style=\"height:32px;font-size:13px\">Togli dall'elenco</button></form>",
                h(&d.uuid)
            )
        } else {
            String::new()
        }
    )
}

#[allow(clippy::too_many_arguments)]
pub fn utenti(a: &ArchivioServer, r: Ruolo, modifica: &str, avviso: &str, errore: &str, codice: &str, per: &str, tipo: &str, id_codice: &str) -> String {
    let dispositivi = a.dispositivi().unwrap_or_default();
    let tutti_ruoli = a.ruoli().unwrap_or_default();
    let opzioni_ruolo = |scelto: &str| -> String {
        tutti_ruoli.iter().map(|x| format!("<option{}>{}</option>", if x == scelto { " selected" } else { "" }, h(x))).collect()
    };
    let elenco = a.utenti().unwrap_or_default();
    // modifica dell'utente (matita a sinistra della riga)
    let modulo_modifica = match elenco.iter().find(|u| u.uuid == modifica) {
        Some(u) => format!(
            "<form class=\"azioni\" method=\"post\" action=\"/utenti/modifica\" style=\"align-items:flex-end;border:2px solid #1F5FA8\"><input type=\"hidden\" name=\"id\" value=\"{}\">
            <span style=\"flex:1 1 100%;font-size:16px;font-weight:700\">Modifica utente: {}</span>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 220px\"><span style=\"font-size:13px;font-weight:700\">Nome e cognome</span><input name=\"nome\" value=\"{}\" required></label>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 240px\"><span style=\"font-size:13px;font-weight:700\">Email</span><input name=\"email\" type=\"email\" value=\"{}\" placeholder=\"nome.cognome@fisimpianti.it\"></label>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:0 1 200px\"><span style=\"font-size:13px;font-weight:700\">Ruolo</span><select name=\"ruolo\">{}</select></label>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:0 1 220px\"><span style=\"font-size:13px;font-weight:700\">Qualifica per i clienti</span><input name=\"qualifica\" value=\"{}\" placeholder=\"es. Supervisor, Technician\"></label>
            <label style=\"display:flex;align-items:center;gap:8px;height:40px;font-size:15px\"><input type=\"checkbox\" name=\"attivo\" value=\"1\"{} style=\"width:20px;height:20px\">Utente attivo</label>
            <button class=\"btn-verde\">Salva</button><a class=\"btn-bianco\" href=\"/utenti\" style=\"display:inline-flex;align-items:center;padding:0 14px;height:40px;border-radius:8px;text-decoration:none\">Annulla</a>
            <span class=\"sotto\" style=\"flex:1 1 100%\">Togli «Utente attivo» per chi lascia l'azienda: non entra più, i suoi PC e telefoni si bloccano e le sue note restano in archivio.</span></form>
            <form class=\"azioni\" method=\"post\" action=\"/utenti/elimina\" onsubmit=\"return confirm('Eliminare {}? Non si torna indietro.')\" style=\"margin-top:-6px\"><input type=\"hidden\" name=\"id\" value=\"{}\">
            <span class=\"sotto\" style=\"flex:1 1 300px\">Creato per sbaglio o mai usato? Si elimina solo se non ha note, dati sincronizzati né PC o telefoni attivati.</span>
            <button class=\"btn-rosso\">Elimina utente</button></form>",
            h(&u.uuid), h(&u.nome), h(&u.nome), h(&u.email), opzioni_ruolo(&u.ruolo), h(&a.qualifica(&u.uuid)), if u.attivo { " checked" } else { "" },
            h(&u.nome.replace('\'', " ")), h(&u.uuid)
        ),
        None => String::new(),
    };
    let righe: String = elenco
        .iter()
        .map(|u| {
            let suoi: Vec<&Dispositivo> = dispositivi.iter().filter(|d| d.utente == u.uuid).collect();
            let pc: String = suoi.iter().filter(|d| d.tipo == "PC").map(|d| testo_dispositivo(d)).collect::<Vec<_>>().join("<hr style=\"border:0;border-top:1px solid #E3E8EE\">");
            let tel: String = suoi.iter().filter(|d| d.tipo != "PC").map(|d| format!("{}{}", testo_dispositivo(d), testo_wireguard(d, &u.nome, "/utenti"))).collect();
            let attiva = format!(
                "<form method=\"post\" action=\"/utenti/codice\" style=\"margin-top:6px\"><input type=\"hidden\" name=\"id\" value=\"{}\"><button style=\"height:32px;font-size:13px\">Codice per attivare il PC</button></form>",
                h(&u.uuid)
            );
            let attiva_tel = format!(
                "<form method=\"post\" action=\"/utenti/codice\" style=\"margin-top:6px\"><input type=\"hidden\" name=\"id\" value=\"{}\"><input type=\"hidden\" name=\"tipo\" value=\"Telefono\"><button style=\"height:32px;font-size:13px\">Codice per attivare il telefono</button></form>",
                h(&u.uuid)
            );
            // password delle pagine: solo per i ruoli che aprono pagine del server
            let pw = if u.attivo && !a.permessi_di(&u.ruolo).is_empty() {
                format!(
                    "<br><span class=\"grigio\" style=\"font-size:12px\">Pagine: {}</span><form method=\"post\" action=\"/utenti/password\" style=\"margin-top:6px\"><input type=\"hidden\" name=\"id\" value=\"{}\"><button style=\"height:32px;font-size:13px\">{}</button></form>",
                    if !u.ha_password { "nessuna password" } else if u.provvisoria { "password provvisoria, da cambiare" } else { "password personale" },
                    h(&u.uuid),
                    if u.ha_password { "Nuova password provvisoria" } else { "Password provvisoria" }
                )
            } else {
                String::new()
            };
            format!(
                "<tr><td style=\"width:44px\"><a href=\"/utenti?modifica={}\" title=\"Modifica l'utente\" aria-label=\"Modifica l'utente\" style=\"display:inline-flex;align-items:center;justify-content:center;width:36px;height:32px;border:1px solid #B9C0C8;border-radius:8px;background:#fff\"><svg width=\"18\" height=\"18\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#1F5FA8\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M4 20h4L19 9l-4-4L4 16z\"></path><path d=\"M13.5 6.5l4 4\"></path></svg></a></td>
                <td><b style=\"{}\">{}</b><br><span class=\"grigio\">{}</span><br><span class=\"grigio\">{} dati e {} foto sincronizzati</span></td><td>{}{}</td><td>{}</td><td>{}</td></tr>",
                h(&u.uuid),
                if u.attivo { "" } else { "color:#8A94A3;text-decoration:line-through" },
                h(&u.nome),
                h(&u.email),
                a.conta_record(&u.uuid).0,
                a.conta_record(&u.uuid).1,
                h(&u.ruolo),
                format!("{}{pw}", if u.attivo { "" } else { "<br><b class=\"grigio\" style=\"font-size:12px\">Disattivato</b>" }),
                format!("{}{attiva}", if pc.is_empty() { "<span class=\"grigio\">nessun PC attivato</span>".to_string() } else { pc }),
                format!("{}{attiva_tel}", if tel.is_empty() { "<span class=\"grigio\">nessun telefono attivato</span>".to_string() } else { tel }),
            )
        })
        .collect();
    let riquadro_codice = if codice.is_empty() {
        String::new()
    } else if tipo == "Telefono" && a.secondi_codice(codice) <= 5 {
        // il QR è scaduto (anche se la pagina si ricarica): se ne fa un altro
        format!(
            "<form class=\"azioni\" method=\"post\" action=\"/utenti/codice\" style=\"border:2px solid #1F5FA8\"><input type=\"hidden\" name=\"id\" value=\"{}\"><input type=\"hidden\" name=\"tipo\" value=\"Telefono\">
            <span style=\"font-size:16px;font-weight:700;flex:1 1 300px\">QR del telefono di {} scaduto: non vale più, anche se qualcuno l'ha fotografato.</span>
            <button class=\"btn-verde\">Nuovo QR</button></form>",
            h(id_codice),
            h(per)
        )
    } else if tipo == "Telefono" {
        // telefono: il QR porta indirizzo del server, codice e utente; resta 30 secondi
        let restano = (a.secondi_codice(codice) - 5).clamp(0, 30);
        let server = indirizzo_telefoni(a);
        let qr = notespese_core::qr_scrittura::svg(&notespese_core::invio::qr_attivazione(&server, codice, per), 240).unwrap_or_default();
        let solo_qui = if a.impostazione("ascolto_rete").as_deref() == Some("1") {
            String::new()
        } else {
            "<span style=\"color:#9A5B00;font-weight:700\">Il server ascolta solo su questo PC: è stato acceso con --solo-questo-pc: per il telefono va acceso senza.</span>".to_string()
        };
        format!(
            "<div class=\"azioni\" style=\"border:2px solid #1F5FA8;align-items:flex-start\"><div id=\"qr-attiva\" style=\"display:flex;flex-direction:column;align-items:center;gap:6px\"><div style=\"background:#fff;padding:6px;border:1px solid #D0D7E2;border-radius:8px\">{qr}</div>
            <b id=\"qr-secondi\" style=\"font-size:22px;color:#174A84\">Scade tra {restano} s</b>
            <div style=\"width:240px;height:8px;border-radius:4px;background:#E3E8EE;overflow:hidden\"><div id=\"qr-barra\" style=\"height:8px;background:#1F5FA8;width:100%\"></div></div></div>
            <form id=\"qr-scaduto\" method=\"post\" action=\"/utenti/codice\" style=\"display:none;width:240px;height:240px;border:2px dashed #C4CCD6;border-radius:8px;flex-direction:column;align-items:center;justify-content:center;gap:10px;text-align:center;padding:12px;box-sizing:border-box\">
            <input type=\"hidden\" name=\"id\" value=\"{}\"><input type=\"hidden\" name=\"tipo\" value=\"Telefono\"><b>QR scaduto</b><span style=\"font-size:13px;color:#4A5563\">Il codice non vale più, anche se qualcuno l'ha fotografato.</span><button class=\"btn-verde\">Nuovo QR</button></form>
            <script>(function(){{var n={restano},t=n,s=document.getElementById('qr-secondi'),b=document.getElementById('qr-barra');var f=function(){{if(t<=0){{document.getElementById('qr-attiva').style.display='none';document.getElementById('qr-scaduto').style.display='flex';return;}}s.textContent='Scade tra '+t+' s';b.style.width=(t*100/30)+'%';t--;setTimeout(f,1000);}};f();}})();</script>
            <div style=\"display:flex;flex-direction:column;gap:6px;flex:1 1 300px\">
            <span style=\"font-size:18px;font-weight:700\">Attivazione del telefono di {}</span>
            <span style=\"font-size:15px\">Nell'app del telefono tocca <b>Inquadra il QR</b> e inquadra questo codice: il telefono prende da solo l'indirizzo del server, il codice e il nome.</span>
            <span style=\"font-size:14px\">Server: <b style=\"font-family:Consolas,monospace\">{}</b> · <a href=\"/server\">cambia</a></span>
            <span style=\"font-size:14px\">Codice, se lo scrivi a mano: <b style=\"font-size:22px;letter-spacing:.12em;font-family:Consolas,monospace;color:#174A84\">{}</b></span>
            {solo_qui}
            <span class=\"sotto\">Il telefono deve essere sulla rete dell'ufficio. Il QR resta a schermo 30 secondi e vale una volta sola: aprilo quando il telefono è pronto. Se l'utente aveva già un telefono, quello viene bloccato.</span></div></div>",
            h(id_codice),
            h(per),
            h(&server),
            h(codice)
        )
    } else {
        format!(
            "<div class=\"azioni\" style=\"border:2px solid #1F5FA8\"><div style=\"display:flex;flex-direction:column;gap:6px\">
            <span style=\"font-size:18px;font-weight:700\">Codice di attivazione per {}</span>
            <span style=\"font-size:40px;font-weight:700;letter-spacing:.12em;font-family:Consolas,monospace;color:#174A84\">{}</span>
            <span class=\"sotto\">Si scrive nell'app del PC (alla prima apertura o in Impostazioni › Attiva questo PC). Vale 10 minuti e una volta sola. Se l'utente aveva già un PC, quello viene bloccato.</span></div></div>",
            h(per),
            h(codice)
        )
    };
    let contenuto = format!(
        "<h1>Utenti e dispositivi</h1>{riquadro_codice}
        <span class=\"sotto\" style=\"font-size:14px\">Un utente, un PC e un telefono. Gli utenti si creano qui; il PC si attiva con il codice. Un dispositivo bloccato non può più inviare né ricevere.</span>
        <form class=\"azioni\" method=\"post\" action=\"/utenti/nuovo\"><label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 240px\"><span style=\"font-size:13px;font-weight:700\">Nome e cognome</span><input name=\"nome\" placeholder=\"es. Giulia Neri\"></label>
        <label style=\"display:flex;flex-direction:column;gap:4px\"><span style=\"font-size:13px;font-weight:700\">Ruolo</span><select name=\"ruolo\">{}</select></label>
        <button class=\"btn-verde\">+ Nuovo utente</button></form>{modulo_modifica}
        <div class=\"carta\"><table><tr><th></th><th>Utente</th><th>Ruolo</th><th>PC</th><th>Telefono</th></tr>{righe}</table></div>",
        opzioni_ruolo("Tecnico")
    );
    con_menu(a, r, "utenti", "Utenti", avviso, errore, &contenuto)
}

/// Pagina «Ruoli» (come in PERES): ruoli aggiunti con frecce e X, poi la
/// tabella un permesso per riga e un ruolo per colonna, con «Salva» in alto.
pub fn ruoli(a: &ArchivioServer, r: Ruolo, avviso: &str, errore: &str) -> String {
    let ruoli = a.ruoli().unwrap_or_default();
    let t = a.permessi().unwrap_or_default();
    let aggiunti: Vec<&String> = ruoli.iter().filter(|x| !DI_SERIE.contains(&x.as_str())).collect();
    let freccia = |d: &str| format!("<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#33404F\" stroke-width=\"2.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"{d}\"></path></svg>");
    let piccolo = "width:32px;height:32px;display:inline-flex;align-items:center;justify-content:center;border:1px solid #C4CCD6;border-radius:6px;background:#fff;padding:0";
    let elenco_aggiunti: String = aggiunti
        .iter()
        .enumerate()
        .map(|(k, n)| {
            let modulo = |azione: &str, verso: &str, etichetta: &str, icona: String, spento: bool| {
                format!(
                    "<form method=\"post\" action=\"/ruoli/{azione}\" style=\"display:inline\"><input type=\"hidden\" name=\"nome\" value=\"{}\"><input type=\"hidden\" name=\"verso\" value=\"{verso}\"><button aria-label=\"{etichetta}\" title=\"{etichetta}\" style=\"{piccolo}\"{}>{icona}</button></form>",
                    h(n),
                    if spento { " disabled" } else { "" }
                )
            };
            format!(
                "<div style=\"display:flex;align-items:center;gap:6px\">{}{}{}<span style=\"font-size:15px;padding-left:6px\">{}</span></div>",
                modulo("sposta", "su", "Sposta su", freccia("M6 15l6-6 6 6"), k == 0),
                modulo("sposta", "giu", "Sposta giù", freccia("M6 9l6 6 6-6"), k + 1 == aggiunti.len()),
                modulo("togli", "", "Togli il ruolo", freccia("M6 6l12 12M18 6L6 18"), false),
                h(n)
            )
        })
        .collect();
    let intestazione: String = ruoli.iter().map(|n| format!("<th style=\"text-align:center\">{}</th>", h(n))).collect();
    let righe: String = Permesso::TUTTI
        .iter()
        .map(|p| {
            let celle: String = ruoli
                .iter()
                .map(|n| {
                    let si = t.get(&(n.clone(), *p)).copied().unwrap_or(false);
                    let fisso = p.fisso(n);
                    format!(
                        "<td style=\"text-align:center\"><input type=\"checkbox\" form=\"permessi\" name=\"{}|{}\" value=\"1\" aria-label=\"{}: {}\"{}{}{} style=\"width:20px;height:20px\"></td>",
                        h(n),
                        p.codice(),
                        h(n),
                        p.testo(),
                        if si { " checked" } else { "" },
                        if fisso { " disabled" } else { "" },
                        if fisso { " title=\"L'Amministratore ha sempre questo permesso\"" } else { "" }
                    )
                })
                .collect();
            format!("<tr><td>{}</td>{celle}</tr>", p.testo())
        })
        .collect();
    let contenuto = format!(
        "<div style=\"display:flex;flex-wrap:wrap;align-items:center;gap:12px\"><h1 style=\"flex:1 1 300px;margin:0\">Ruoli</h1>
        <form id=\"permessi\" method=\"post\" action=\"/ruoli/salva\"><button class=\"btn-verde\">Salva</button></form>
        <form method=\"post\" action=\"/ruoli/predefiniti\"><button class=\"btn-bianco\">Permessi predefiniti</button></form></div>
        <p class=\"grigio\" style=\"margin:0\">Per ogni ruolo si sceglie cosa può fare nelle pagine del server. Le regole valgono per tutti; ogni utente ha un ruolo (pagina Utenti). L'Amministratore ha sempre Utenti e Ruoli, così nessuno resta chiuso fuori. I tecnici usano il PC e il telefono: le pagine del server non servono loro.</p>
        <form class=\"azioni\" method=\"post\" action=\"/ruoli/aggiungi\" style=\"align-items:flex-end\"><label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 240px\"><span style=\"font-size:13px;font-weight:700\">Nuovo ruolo</span><input name=\"nome\" placeholder=\"es. Capo cantiere\" required></label>
        <button>+ Aggiungi ruolo</button></form>
        {}
        <div class=\"carta\" style=\"overflow-x:auto\"><table><tr><th>Permesso</th>{intestazione}</tr>{righe}</table></div>",
        if aggiunti.is_empty() { String::new() } else { format!("<div class=\"azioni\" style=\"flex-direction:column;align-items:flex-start;gap:6px\"><span style=\"font-size:13px;font-weight:700\">Ruoli aggiunti</span>{elenco_aggiunti}</div>") }
    );
    con_menu(a, r, "ruoli", "Ruoli", avviso, errore, &contenuto)
}

/// Indirizzo del server come lo vedono i telefoni: quello scritto in «Server
/// e backup», altrimenti l'indirizzo di rete di questo PC con la porta.
pub fn indirizzo_telefoni(a: &ArchivioServer) -> String {
    if let Some(i) = a.impostazione("indirizzo_telefoni").filter(|i| !i.trim().is_empty()) {
        return i;
    }
    let porta = a.impostazione("ascolto_porta").unwrap_or_else(|| "8080".into());
    format!("http://{}:{porta}", ip_di_questo_pc())
}

/// Indirizzo IP con cui questo PC esce sulla rete (non manda niente: chiede
/// solo al sistema quale scheda userebbe).
pub fn ip_di_questo_pc() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|u| {
            u.connect("10.254.254.254:9")?;
            u.local_addr()
        })
        .map(|a| a.ip().to_string())
        .ok()
        .filter(|ip| ip != "0.0.0.0")
        .unwrap_or_else(|| "localhost".into())
}

/// Pagina «Server e backup» (amministratore): dove sono database e backup,
/// seconda cartella, «Backup adesso» e l'elenco delle copie.
pub fn server(a: &ArchivioServer, r: Ruolo, avviso: &str, errore: &str) -> String {
    let cartella = crate::backup::cartella(&a.percorso);
    let seconda = a.impostazione("backup_seconda").unwrap_or_default();
    let copie = crate::backup::elenco(&cartella);
    let ultimo = copie.first().map(|c| c.data.formato_it()).unwrap_or_else(|| "nessuno".into());
    let righe: String = copie
        .iter()
        .map(|c| {
            let tipo = if c.data.giorno == 1 { "mensile (tenuto un anno)" } else { "giornaliero (tenuto 30 giorni)" };
            format!("<tr><td>{}</td><td class=\"n\">{:.1} MB</td><td>{tipo}</td><td class=\"grigio\">{}</td></tr>", c.data.formato_it(), c.byte as f64 / 1_048_576.0, h(&c.percorso.display().to_string()))
        })
        .collect();
    // app dei telefoni: versione pronta e «Scarica da GitHub»
    let pronta = match crate::app::apk(&a.percorso) {
        Ok(Some(x)) => format!("pronta la versione <b>{}</b> ({:.1} MB)", h(&x.nome), x.dati.len() as f64 / 1_048_576.0),
        Ok(None) => "nessuna app ancora: scaricala da GitHub".into(),
        Err(e) => format!("<span style=\"color:#9A5B00\">{}</span>", h(&e)),
    };
    let app = format!(
        "<form class=\"azioni\" method=\"post\" action=\"/server/app\"><div style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 360px\">
        <span style=\"font-size:13px;font-weight:700\">App dei telefoni: {pronta}</span>
        <span class=\"sotto\" style=\"font-size:13px\">I telefoni, quando sincronizzano, vedono se c'è una versione nuova e la scaricano da qui sulla rete locale. Si può anche copiare a mano NoteSpeseFIS.apk in {}</span></div>
        <button class=\"btn-bianco\">Scarica l'ultima da GitHub</button></form>",
        h(&crate::app::cartella(&a.percorso).display().to_string())
    );
    let wireguard = modulo_wireguard(a, "/server");
    let porta_scelta = h(&a.impostazione("porta_scelta").unwrap_or_default());
    let porta_ora = h(&a.impostazione("ascolto_porta").unwrap_or_else(|| "8080".into()));
    let contenuto = format!(
        "<h1>Server e backup</h1>
        <div class=\"griglia\" style=\"grid-template-columns:repeat(2,minmax(0,1fr))\">
        <div><div class=\"t\">Database</div><div class=\"v\" style=\"font-weight:400\">{}</div></div>
        <div><div class=\"t\">Ultimo backup</div><div class=\"v\">{}</div></div>
        <div><div class=\"t\">Cartella dei backup</div><div class=\"v\" style=\"font-weight:400\">{}</div></div>
        <div><div class=\"t\">Regola</div><div class=\"v\" style=\"font-weight:400\">uno al giorno; si tengono 30 giorni e il primo di ogni mese per un anno</div></div></div>
        <form class=\"azioni\" method=\"post\" action=\"/server/backup\"><button class=\"btn-verde\" style=\"height:46px\">Backup adesso</button>
        <span class=\"sotto\" style=\"font-size:13px\">Il backup si fa anche da solo, una volta al giorno, finché il server è acceso.</span></form>
        <form class=\"azioni\" method=\"post\" action=\"/server/seconda\"><label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 360px\"><span style=\"font-size:13px;font-weight:700\">Seconda cartella (es. un disco di rete nei backup aziendali)</span>
        <input name=\"cartella\" value=\"{}\" placeholder=\"es. \\\\server\\backup\\notespese\"></label><button class=\"btn-bianco\">Salva</button></form>
        {wireguard}
        <form class=\"azioni\" method=\"post\" action=\"/server/porta\"><label style=\"display:flex;flex-direction:column;gap:4px;flex:0 1 200px\"><span style=\"font-size:13px;font-weight:700\">Porta del server</span>
        <input name=\"porta\" value=\"{porta_scelta}\" placeholder=\"8080\" inputmode=\"numeric\"></label><button class=\"btn-bianco\">Salva</button>
        <span class=\"sotto\" style=\"font-size:13px\">Ora in ascolto sulla porta {porta_ora}. Vuoto = 8080. Se in azienda la porta è già usata, scegline un'altra: vale dal prossimo avvio.</span></form>
        <form class=\"azioni\" method=\"post\" action=\"/server/indirizzo\"><label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 360px\"><span style=\"font-size:13px;font-weight:700\">Indirizzo per i telefoni (va nel QR di attivazione)</span>
        <input name=\"indirizzo\" value=\"{}\" placeholder=\"{}\"></label><button class=\"btn-bianco\">Salva</button>
        <span class=\"sotto\" style=\"font-size:13px\">Vuoto = l'indirizzo di questo PC, trovato da solo ({}).</span></form>
        {app}
        <div class=\"carta\"><table><tr><th>Data</th><th class=\"n\">Dimensione</th><th>Tipo</th><th>File</th></tr>{righe}</table></div>",
        h(&a.percorso.display().to_string()),
        h(&ultimo),
        h(&cartella.display().to_string()),
        h(&seconda),
        h(&a.impostazione("indirizzo_telefoni").unwrap_or_default()),
        h(&format!("http://{}:{}", ip_di_questo_pc(), a.impostazione("ascolto_porta").unwrap_or_else(|| "8080".into()))),
        h(&format!("http://{}:{}", ip_di_questo_pc(), a.impostazione("ascolto_porta").unwrap_or_else(|| "8080".into()))),
    );
    con_menu(a, r, "server", "Server e backup", avviso, errore, &contenuto)
}


/// Pagina «Commesse» (Responsabili e Amministrazione): commesse del server,
/// attive e disattivate, e commesse proposte dai tecnici da collegare.
pub fn commesse(a: &ArchivioServer, r: Ruolo, avviso: &str, errore: &str, nuova: bool, modifica: &str) -> String {
    let master = a.commesse_master().unwrap_or_default();
    let proposte = a.proposte().unwrap_or_default();
    // modifica di una commessa del server (matita a sinistra della riga)
    let modulo_modifica = match master.iter().find(|m| m.uuid == modifica) {
        Some(m) => format!(
            "<form class=\"azioni\" method=\"post\" action=\"/commesse/modifica\" style=\"align-items:flex-end;border:2px solid #1F5FA8\"><input type=\"hidden\" name=\"id\" value=\"{}\">
            <span style=\"flex:1 1 100%;font-size:16px;font-weight:700\">Modifica la commessa {}</span>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:0 1 140px\"><span style=\"font-size:13px;font-weight:700\">Numero</span><input name=\"numero\" value=\"{}\" required></label>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 220px\"><span style=\"font-size:13px;font-weight:700\">Cliente / impianto</span><input name=\"cliente\" value=\"{}\"></label>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 180px\"><span style=\"font-size:13px;font-weight:700\">Località</span><input name=\"luogo\" value=\"{}\"></label>
            <label style=\"display:flex;flex-direction:column;gap:4px;flex:0 1 110px\"><span style=\"font-size:13px;font-weight:700\">Paese</span><input name=\"paese\" value=\"{}\" maxlength=\"2\"></label>
            <button class=\"btn-verde\">Salva</button><a class=\"btn-bianco\" href=\"/commesse\" style=\"display:inline-flex;align-items:center;padding:0 14px;height:40px;border-radius:8px;text-decoration:none\">Annulla</a>
            <span class=\"sotto\" style=\"flex:1 1 100%\">Il nuovo nome arriva a tutti i PC e telefoni con la prossima sincronizzazione; le trasferte restano collegate.</span></form>",
            h(&m.uuid), h(&m.numero), h(&m.numero), h(&m.cliente), h(&m.luogo), h(&m.paese)
        ),
        None => String::new(),
    };
    let modulo_nuova = if nuova {
        "<form class=\"azioni\" method=\"post\" action=\"/commesse/nuova\" style=\"align-items:flex-end\">
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:0 1 140px\"><span style=\"font-size:13px;font-weight:700\">Numero</span><input name=\"numero\" placeholder=\"es. 23105\" required></label>
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 220px\"><span style=\"font-size:13px;font-weight:700\">Cliente / impianto</span><input name=\"cliente\" placeholder=\"es. Shottonmill\"></label>
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:1 1 180px\"><span style=\"font-size:13px;font-weight:700\">Località</span><input name=\"luogo\" placeholder=\"es. Chester\"></label>
        <label style=\"display:flex;flex-direction:column;gap:4px;flex:0 1 110px\"><span style=\"font-size:13px;font-weight:700\">Paese</span><input name=\"paese\" placeholder=\"GB\" maxlength=\"2\"></label>
        <button class=\"btn-verde\">Crea e attiva</button></form>".to_string()
    } else {
        String::new()
    };
    let opzioni: String = master
        .iter()
        .map(|m| format!("<option value=\"{}\">{} – {}{}</option>", h(&m.uuid), h(&m.numero), h(&m.cliente), if m.attiva { "" } else { " (disattivata)" }))
        .collect();
    let riquadro_proposte = if proposte.is_empty() {
        String::new()
    } else {
        let righe: String = proposte
            .iter()
            .map(|p| {
                let testo = [p.numero.clone(), p.cliente.clone(), p.luogo.clone()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
                let nascosti = format!("<input type=\"hidden\" name=\"utente\" value=\"{}\"><input type=\"hidden\" name=\"provvisoria\" value=\"{}\">", h(&p.utente), h(&p.uuid));
                let simile = match &p.simile {
                    Some(m) => format!(
                        "<span class=\"ok\" style=\"font-size:13px\">Simile a: {} – {} ({})</span></div>
                        <form method=\"post\" action=\"/commesse/collega\">{nascosti}<input type=\"hidden\" name=\"master\" value=\"{}\"><button style=\"height:34px;font-size:13px\">Collega a {}</button></form>",
                        h(&m.numero), h(&m.cliente), h(&m.luogo), h(&m.uuid), h(&m.numero)
                    ),
                    None => "</div>".to_string(),
                };
                format!(
                    "<div style=\"background:#fff;border:1px solid #E3E8EE;border-radius:8px;padding:10px 12px;display:flex;flex-wrap:wrap;gap:10px;align-items:center\">
                    <div style=\"flex:1 1 280px;display:flex;flex-direction:column;gap:2px\"><span style=\"font-size:16px;font-weight:700\">{} ({})</span>
                    <span class=\"grigio\">{} · {}</span>{simile}
                    <form method=\"post\" action=\"/commesse/collega\" style=\"display:flex;gap:6px\">{nascosti}<select name=\"master\" aria-label=\"Collega a un'altra commessa\" style=\"height:34px\"><option value=\"\">Collega a…</option>{opzioni}</select><button class=\"btn-bianco\" style=\"height:34px;font-size:13px\">Collega</button></form>
                    <form method=\"post\" action=\"/commesse/da_proposta\">{nascosti}<button class=\"btn-bianco\" style=\"height:34px;font-size:13px\">Crea commessa da questa</button></form></div>",
                    h(&testo),
                    h(&p.paese),
                    h(&p.nome_utente),
                    if p.trasferte == 1 { "1 trasferta".to_string() } else { format!("{} trasferte", p.trasferte) },
                )
            })
            .collect();
        format!(
            "<div style=\"background:#FFF8EC;border:1px solid #E8C98F;border-radius:10px;padding:14px 16px;display:flex;flex-direction:column;gap:10px\">
            <span style=\"font-size:18px;font-weight:700;color:#6B4200\">Commesse proposte dai tecnici ({})</span>
            <span style=\"font-size:14px;color:#6B4200\">Create sul PC o sul telefono perché non c'era ancora quella del server. Collegale a quella giusta (le loro trasferte passano lì e prendono il nome del server), oppure crea la commessa da quella proposta.</span>{righe}</div>",
            proposte.len()
        )
    };
    let righe: String = master
        .iter()
        .map(|m| {
            format!(
                "<tr><td style=\"width:44px\"><a href=\"/commesse?modifica={}\" title=\"Modifica la commessa\" aria-label=\"Modifica la commessa\" style=\"display:inline-flex;align-items:center;justify-content:center;width:36px;height:32px;border:1px solid #B9C0C8;border-radius:8px;background:#fff\"><svg width=\"18\" height=\"18\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#1F5FA8\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M4 20h4L19 9l-4-4L4 16z\"></path><path d=\"M13.5 6.5l4 4\"></path></svg></a></td><td><b>{}</b></td><td>{}</td><td>{}</td><td>{}</td><td class=\"grigio\">{}</td><td>{}</td>
                <td><form method=\"post\" action=\"/commesse/attiva\"><input type=\"hidden\" name=\"id\" value=\"{}\"><input type=\"hidden\" name=\"attiva\" value=\"{}\"><button class=\"{}\" style=\"height:32px;font-size:13px\">{}</button></form></td></tr>",
                h(&m.uuid),
                h(&m.numero),
                h(&m.cliente),
                h(&m.luogo),
                h(&m.paese),
                h(&a.uso_commessa(&m.uuid).unwrap_or_default()),
                if m.attiva { "<span class=\"ok\">Attiva</span>" } else { "<span class=\"grigio\">Disattivata</span>" },
                h(&m.uuid),
                if m.attiva { "0" } else { "1" },
                if m.attiva { "btn-bianco" } else { "btn-verde" },
                if m.attiva { "Disattiva" } else { "Attiva" },
            )
        })
        .collect();
    let vuota = if master.is_empty() { "<p class=\"grigio\" style=\"padding:0 14px\">Nessuna commessa del server: premi «+ Nuova commessa» o crea quelle proposte dai tecnici.</p>" } else { "" };
    let contenuto = format!(
        "<div style=\"display:flex;flex-wrap:wrap;align-items:center;gap:12px\"><h1 style=\"flex:1 1 300px;margin:0\">Commesse</h1>
        <a class=\"btn\" href=\"/commesse?nuova=1\">+ Nuova commessa</a></div>
        <p class=\"grigio\" style=\"margin:0\">Le commesse valgono per tutti i tecnici. Sul PC e sul telefono si vedono solo quelle <b>attive</b>; il nome è sempre quello scritto qui e lì non si cambia. Modificarle (matita), attivarle e disattivarle si fa solo qui.</p>
        {modulo_modifica}{modulo_nuova}{riquadro_proposte}
        <div class=\"carta\"><table><tr><th></th><th>Numero</th><th>Cliente / impianto</th><th>Località</th><th>Paese</th><th>Tecnici e trasferte</th><th>Stato</th><th></th></tr>{righe}</table>{vuota}</div>"
    );
    con_menu(a, r, "commesse", "Commesse", avviso, errore, &contenuto)
}

/// Collegamento sicuro (per l'IT): i dati del WireGuard dell'azienda e i
/// telefoni da aggiungere, con impronta e [Peer]. Niente utenti né server.
pub fn vpn(a: &ArchivioServer, r: Ruolo, avviso: &str, errore: &str) -> String {
    let utenti = a.utenti().unwrap_or_default();
    let nome = |id: &str| utenti.iter().find(|u| u.uuid == id).map(|u| u.nome.clone()).unwrap_or_default();
    let mut telefoni: Vec<Dispositivo> = a.dispositivi().unwrap_or_default().into_iter().filter(|d| d.tipo != "PC" && !d.bloccato && !d.wg_pubblica.is_empty()).collect();
    // prima quelli da aggiungere
    telefoni.sort_by_key(|d| (d.wg_aggiunto, nome(&d.utente)));
    let righe: String = telefoni
        .iter()
        .map(|d| {
            format!(
                "<tr><td><b>{}</b><br><span class=\"grigio\">{}</span></td><td>{}</td></tr>",
                h(&nome(&d.utente)),
                h(&d.nome),
                testo_wireguard(d, &nome(&d.utente), "/vpn")
            )
        })
        .collect();
    let elenco = if telefoni.is_empty() {
        "<p class=\"sotto\">Nessun telefono ha ancora mandato la sua chiave: succede alla prima sincronizzazione in ufficio dopo che i dati del WireGuard sono salvati qui sopra.</p>".to_string()
    } else {
        format!("<table><thead><tr><th style=\"width:240px\">Utente e telefono</th><th>Collegamento sicuro</th></tr></thead><tbody>{righe}</tbody></table>")
    };
    let contenuto = format!(
        "<div><h1>Collegamento sicuro</h1><p class=\"sotto\" style=\"margin:4px 0 0\">Per ogni telefono: confronta l'impronta con quella sul telefono (Impostazioni › Collegamento sicuro), incolla il [Peer] nel WireGuard, poi premi «Fatto».</p></div>
        {}
        {elenco}",
        modulo_wireguard(a, "/vpn")
    );
    con_menu(a, r, "vpn", "Collegamento sicuro", avviso, errore, &contenuto)
}

/// Ore di trasferta di tutti i lavoratori (permesso «Ore»): per mese, anno,
/// trasferta o periodo a scelta, con il dettaglio giorno per giorno.
pub fn ore(a: &ArchivioServer, r: Ruolo, q: &dyn Fn(&str) -> String) -> String {
    use notespese_core::riepilogo_ore::{self as ro, Periodo};
    let oggi = notespese_core::data::oggi();
    let trasferte = a.trasferte_ore().unwrap_or_default();
    let periodo = crate::ore::periodo(q, oggi);
    let persona = q("persona");
    let aperto = q("aperto");
    let righe: Vec<ro::RigaPersona> = ro::calcola(&trasferte, &periodo, &|_| notespese_core::ore::Regole::default(), oggi)
        .into_iter()
        .filter(|x| persona.is_empty() || x.persona == persona)
        .collect();
    let modo = match &periodo {
        Periodo::Mese(..) => "mese",
        Periodo::Anno(_) => "anno",
        Periodo::Trasferta(_) => "trasferta",
        Periodo::Intervallo(..) => "periodo",
    };
    // i parametri della pagina, per i collegamenti (Dettaglio, Excel, modi)
    let base = |aggiunte: &[(&str, &str)]| -> String {
        let mut v: Vec<(String, String)> = ["modo", "mese", "anno", "trasferta", "dal", "al", "persona"]
            .iter()
            .map(|k| (k.to_string(), if *k == "modo" { modo.to_string() } else { q(k) }))
            .filter(|(_, x)| !x.is_empty())
            .collect();
        for (k, x) in aggiunte {
            v.retain(|(kk, _)| kk != k);
            v.push((k.to_string(), x.to_string()));
        }
        v.iter().map(|(k, x)| format!("{k}={}", notespese_core::invio::codifica_url(x))).collect::<Vec<_>>().join("&amp;")
    };
    const MESI: [&str; 12] = [
        "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre",
    ];
    // mesi e anni in cui c'è una trasferta, più quello di oggi
    let mut mesi: Vec<(i32, u32)> = vec![(oggi.anno, oggi.mese)];
    for t in &trasferte {
        let mut d = Data::new(t.partenza.anno, t.partenza.mese, 1).unwrap_or(t.partenza);
        let fine = t.fine(oggi);
        while d <= fine && mesi.len() < 600 {
            mesi.push((d.anno, d.mese));
            d = if d.mese == 12 { Data::new(d.anno + 1, 1, 1) } else { Data::new(d.anno, d.mese + 1, 1) }.unwrap_or(fine.piu_giorni(1));
        }
    }
    mesi.sort();
    mesi.dedup();
    mesi.reverse();
    let mut anni: Vec<i32> = mesi.iter().map(|m| m.0).collect();
    anni.dedup();
    let opzione = |valore: &str, testo: &str, scelto: bool| format!("<option value=\"{}\"{}>{}</option>", h(valore), if scelto { " selected" } else { "" }, h(testo));
    let campo = |etichetta: &str, dentro: String| format!("<label style=\"display:flex;flex-direction:column;gap:4px\"><span style=\"font-size:13px;font-weight:700\">{etichetta}</span>{dentro}</label>");
    let scelta = match &periodo {
        Periodo::Mese(aa, mm) => campo(
            "Mese",
            format!(
                "<select name=\"mese\" onchange=\"this.form.submit()\" style=\"min-width:200px\">{}</select>",
                mesi.iter().map(|(x, y)| opzione(&format!("{x}-{y:02}"), &format!("{} {x}", MESI[*y as usize - 1]), (x, y) == (aa, mm))).collect::<String>()
            ),
        ),
        Periodo::Anno(aa) => campo(
            "Anno",
            format!("<select name=\"anno\" onchange=\"this.form.submit()\" style=\"min-width:140px\">{}</select>", anni.iter().map(|x| opzione(&x.to_string(), &x.to_string(), x == aa)).collect::<String>()),
        ),
        Periodo::Trasferta(u) => campo(
            "Trasferta",
            format!(
                "<select name=\"trasferta\" onchange=\"this.form.submit()\" style=\"min-width:380px\">{}</select>",
                trasferte.iter().map(|t| opzione(&t.uuid, &format!("{} · dal {} · {}", t.nome(), t.partenza.formato_it(), t.persona), &t.uuid == u)).collect::<String>()
            ),
        ),
        Periodo::Intervallo(da, al) => format!(
            "{}{}",
            campo("Dal", format!("<input type=\"date\" name=\"dal\" value=\"{da}\">")),
            campo("Al", format!("<input type=\"date\" name=\"al\" value=\"{al}\">"))
        ),
    };
    let mut persone: Vec<String> = trasferte.iter().map(|t| t.persona.clone()).collect();
    persone.sort_by_key(|p| p.to_lowercase());
    persone.dedup();
    let scelta_persona = campo(
        "Lavoratore",
        format!(
            "<select name=\"persona\" onchange=\"this.form.submit()\" style=\"min-width:220px\">{}{}</select>",
            opzione("", "Tutti i lavoratori", persona.is_empty()),
            persone.iter().map(|p| opzione(p, p, *p == persona)).collect::<String>()
        ),
    );
    let prima_trasferta = trasferte.first().map(|t| t.uuid.clone()).unwrap_or_default();
    let modi: String = [("mese", "Mese"), ("anno", "Anno"), ("trasferta", "Trasferta"), ("periodo", "Periodo a scelta")]
        .iter()
        .map(|(id, nome)| {
            let extra: Vec<(&str, &str)> = if *id == "trasferta" && q("trasferta").is_empty() { vec![("modo", id), ("trasferta", prima_trasferta.as_str())] } else { vec![("modo", id)] };
            format!("<a class=\"{}\" href=\"/ore?{}\">{nome}</a>", if *id == modo { "su" } else { "" }, base(&extra))
        })
        .collect();
    let n = |m: u32| format!("<td class=\"n\">{}</td>", ro::hm(m));
    let mut corpo = String::new();
    for x in &righe {
        let su = x.persona == aperto;
        let errori = x.errori();
        corpo.push_str(&format!(
            "<tr{}><td class=\"no-stampa\"><a class=\"btn btn-bianco\" style=\"height:30px;padding:0 10px;font-size:13px\" href=\"/ore?{}\">{}</a></td><td><b>{}</b>{}</td><td class=\"n\"><b>{}</b></td><td class=\"n\">{}</td>{}<td class=\"n\"><b>{}</b></td></tr>",
            if su { " style=\"background:#E3EEFA\"" } else { "" },
            base(&[("aperto", if su { "" } else { x.persona.as_str() })]),
            if su { "Chiudi" } else { "Dettaglio" },
            h(&x.persona),
            if errori > 0 { format!("<br><span style=\"font-size:12px;color:#8A5300\">{errori} {} con orari da correggere</span>", if errori == 1 { "giorno" } else { "giorni" }) } else { String::new() },
            x.giorni,
            x.lavorati,
            x.voci.valori().iter().map(|m| n(*m)).collect::<String>(),
            ro::hm(x.voci.totale())
        ));
        if su {
            const SETT: [&str; 7] = ["lun", "mar", "mer", "gio", "ven", "sab", "dom"];
            for g in &x.giornate {
                let nota = match (&g.errore, g.lavorata) {
                    (Some(e), _) => format!("<br><span style=\"color:#8A5300\">orari da correggere: {}</span>", h(e)),
                    _ => String::new(),
                };
                corpo.push_str(&format!(
                    "<tr style=\"background:#F7F9FB;font-size:13px\"><td class=\"no-stampa\"></td><td style=\"padding-left:24px\"><b>{} {}</b> · {}{nota}</td><td class=\"n grigio\">{}</td><td class=\"n grigio\">{}</td>{}<td class=\"n\"><b>{}</b></td></tr>",
                    SETT[g.data.settimana() as usize],
                    &g.data.formato_it()[..5],
                    h(&g.nome_trasferta),
                    ro::nome_tipo(g.tipo),
                    if g.lavorata { "sì" } else { "riposo" },
                    g.voci.valori().iter().map(|m| n(*m)).collect::<String>(),
                    ro::hm(g.voci.totale())
                ));
            }
        }
    }
    let (tg, tl, tv) = ro::totale(&righe);
    let tabella = if righe.is_empty() {
        "<p class=\"sotto\" style=\"padding:14px\">Nessun giorno di trasferta in questo periodo.</p>".to_string()
    } else {
        format!(
            "<table style=\"min-width:1180px\"><tr><th class=\"no-stampa\"></th><th style=\"min-width:200px\">Lavoratore</th><th class=\"n\">Giorni di<br>trasferta</th><th class=\"n\">di cui<br>lavorati</th>{}<th class=\"n\">Totale ore</th></tr>{corpo}
            <tr style=\"background:#EEF3F9;font-weight:700\"><td class=\"no-stampa\"></td><td>Totale</td><td class=\"n\">{tg}</td><td class=\"n\">{tl}</td>{}<td class=\"n\">{}</td></tr></table>",
            ro::COLONNE.iter().map(|c| format!("<th class=\"n\" style=\"white-space:normal\">{}</th>", h(c))).collect::<String>(),
            tv.valori().iter().map(|m| n(*m)).collect::<String>(),
            ro::hm(tv.totale())
        )
    };
    let titolo = ro::titolo(&periodo, &trasferte, oggi) + &if persona.is_empty() { String::new() } else { format!(" · {persona}") };
    let contenuto = format!(
        "<style>@media print{{nav,.no-stampa{{display:none!important}}main{{padding:0}}.carta{{border:0}}table{{min-width:0!important;font-size:11px}}}}</style>
        <div><h1>Ore di trasferta</h1><p class=\"sotto no-stampa\" style=\"margin:4px 0 0\">Le ore del foglio ore di ogni lavoratore, già divise come vuole il contratto (Confapi metalmeccanico): le stesse che vede lui sul PC.</p></div>
        <div class=\"azioni no-stampa\" style=\"flex-direction:column;align-items:stretch\">
        <div class=\"filtri\" style=\"align-items:center\"><span style=\"font-weight:700;margin-right:6px\">Mostra le ore per</span>{modi}</div>
        <form method=\"get\" action=\"/ore\" style=\"display:flex;flex-wrap:wrap;gap:12px;align-items:flex-end\">
        <input type=\"hidden\" name=\"modo\" value=\"{modo}\">{scelta}{scelta_persona}<button>Mostra</button><span style=\"flex:1\"></span>
        <a class=\"btn btn-bianco\" style=\"font-weight:700;color:#1F5FA8;border-color:#1F5FA8\" href=\"/ore/excel?{}\">Scarica Excel</a>
        <a class=\"btn btn-bianco\" style=\"font-weight:700;color:#1F5FA8;border-color:#1F5FA8\" href=\"/ore/cliente?{}\" title=\"Un foglio per lavoratore: giorno, numero progressivo e ore di lavoro e viaggio (o day off). La qualifica si scrive in Utenti.\">Excel per il cliente</a>
        <a class=\"btn btn-bianco\" style=\"font-weight:700;color:#1F5FA8;border-color:#1F5FA8\" target=\"_blank\" href=\"/ore/pdf?{}\">Stampa PDF</a></form></div>
        <div style=\"font-size:18px;font-weight:700;color:#174A84\">{}</div>
        <div class=\"carta\">{tabella}</div>
        <p class=\"sotto no-stampa\" style=\"font-size:13px;margin:0\">Ore in ore:minuti. «Giorni di trasferta»: tutti i giorni fuori sede, dalla partenza al rientro (o a oggi se è in corso), anche quelli di riposo. «di cui lavorati»: quelli con ore di lavoro o di viaggio. Il viaggio di sabato e nei festivi è nella sua colonna. «Stampa PDF» apre il riepilogo con le giornate di ognuno. «Excel per il cliente»: un foglio per lavoratore con le ore di lavoro e viaggio di ogni giorno, in inglese; la qualifica (es. Supervisor) si scrive nella pagina Utenti.</p>",
        base(&[]),
        base(&[]),
        base(&[]),
        h(&titolo)
    );
    con_menu(a, r, "ore", "Ore di trasferta", "", "", &contenuto)
}
