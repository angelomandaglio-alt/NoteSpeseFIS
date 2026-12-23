//! Comandi delle **spese** per l'app del telefono: trasferta, elenco delle
//! spese, nuova spesa, lettura dello scontrino (QR e testo letto dalla foto
//! sul telefono), cambio proposto, salvataggio, foto allegate.
//!
//! I campi viaggiano come testo, così come si scrivono nei campi dell'app
//! (data `gg/mm/aaaa`, ora `hh:mm`, importo `12,50`, cambio `1,149`).

use notespese_core::data::{formato_ora, oggi, parse_ora, Data};
use notespese_core::db::Archivio;
use notespese_core::lettura::{estrai, Contesto};
use notespese_core::modelli::{formato_importo, parse_importo, Elenco, Origine, Pagamento, Spesa, StatoTrasferta, TipoGiustificativo};
use notespese_core::qr_fiscale::{interpreta, DatiQr};

fn enc(t: &str) -> String {
    notespese_core::invio::codifica_url(t)
}

fn campo(a: &[(String, String)], k: &str) -> String {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default()
}

fn modulo(campi: &[(&str, String)]) -> String {
    campi.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
}

/// Decimali della valuta (2 se sconosciuta).
pub(crate) fn decimali(ar: &Archivio, valuta: &str) -> u32 {
    ar.valute().ok().and_then(|v| v.into_iter().find(|x| x.codice.eq_ignore_ascii_case(valuta)).map(|x| x.decimali)).unwrap_or(2)
}

fn testo_cambio(c: f64) -> String {
    format!("{c:.6}").trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

fn euro(centesimi: i64) -> String {
    let segno = if centesimi < 0 { "-" } else { "" };
    let c = centesimi.abs();
    let intero = (c / 100).to_string();
    let mut gruppi = String::new();
    for (i, ch) in intero.chars().enumerate() {
        if i > 0 && (intero.len() - i) % 3 == 0 {
            gruppi.push('.');
        }
        gruppi.push(ch);
    }
    format!("{segno}{gruppi},{:02} €", c % 100)
}

/// La trasferta si può ancora modificare (aperta e non inviata).
fn modificabile(ar: &Archivio, uuid: &str) -> Result<bool, String> {
    let t = ar.trasferta(uuid)?.ok_or("trasferta non trovata")?;
    let inviata = ar.stato_server(uuid)?.map(|s| s.stato != "Respinta").unwrap_or(false);
    Ok(t.stato == StatoTrasferta::Aperta && !inviata)
}

/// Indirizzo da cui chiedere il cambio ufficiale del giorno (BYN, RUB),
/// se quello proposto non è di quel giorno: stessa regola del PC.
fn da_chiedere(ar: &Archivio, valuta: &str, giorno: Data) -> String {
    if valuta.eq_ignore_ascii_case("EUR") {
        return String::new();
    }
    let origine = ar.cambio_proposto(valuta, giorno).ok().flatten().map(|(_, o)| o);
    notespese_core::cambi::da_chiedere(valuta, giorno, origine.as_ref()).unwrap_or_default()
}

/// Cambio proposto e da dove arriva (per la nota sotto il campo).
pub(crate) fn cambio(ar: &Archivio, valuta: &str, giorno: Data) -> (String, String, bool) {
    if valuta.eq_ignore_ascii_case("EUR") {
        return ("1".into(), String::new(), false);
    }
    use notespese_core::db::OrigineCambio;
    match ar.cambio_proposto(valuta, giorno).ok().flatten() {
        Some((c, OrigineCambio::UltimoUsato)) => (testo_cambio(c), "Proposto: l'ultimo che hai usato".into(), false),
        Some((c, OrigineCambio::Riferimento { giorno: g, fonte })) => (testo_cambio(c), format!("Proposto: {fonte} del {}", g.formato_it()), false),
        Some((c, OrigineCambio::Indicativo)) => (testo_cambio(c), "Indicativo: controlla quello della banca".into(), true),
        None => (String::new(), "Scrivi il cambio: euro per 1 unità".into(), true),
    }
}

/// Campi di una spesa come testo (quelli dei campi dell'app).
fn campi_spesa(ar: &Archivio, s: &Spesa) -> Vec<(&'static str, String)> {
    let dec = decimali(ar, &s.valuta);
    vec![
        ("uuid", s.uuid.clone()),
        ("trasferta", s.trasferta.clone()),
        ("data", s.data.formato_it()),
        ("ora", s.ora.map(formato_ora).unwrap_or_default()),
        ("esercente", s.esercente.clone()),
        ("paese", s.paese.clone()),
        ("categoria", s.categoria.clone()),
        ("importo", if s.importo > 0 { formato_importo(s.importo, dec) } else { String::new() }),
        ("valuta", s.valuta.clone()),
        ("cambio", testo_cambio(s.cambio)),
        ("pagamento", s.pagamento.codice().to_string()),
        ("persone", s.persone.to_string()),
        ("note", s.note.clone()),
        ("origine", s.origine.codice().to_string()),
    ]
}

/// Spesa dai campi scritti nell'app (con i controlli).
fn spesa_da_campi(a: &[(String, String)]) -> Result<Spesa, String> {
    let data = Data::parse(&campo(a, "data")).ok_or("data non valida (gg/mm/aaaa)")?;
    if data > oggi() {
        return Err("una spesa non può essere nel futuro".into());
    }
    let ora = campo(a, "ora");
    let ora = if ora.trim().is_empty() { None } else { Some(parse_ora(&ora).ok_or("ora non valida (hh:mm)")?) };
    let importo = parse_importo(&campo(a, "importo")).ok_or("scrivi l'importo (es. 12,50)")?;
    let valuta = campo(a, "valuta").trim().to_uppercase();
    let cambio = if valuta == "EUR" {
        1.0
    } else {
        campo(a, "cambio").trim().replace(',', ".").parse::<f64>().map_err(|_| "scrivi il cambio: euro per 1 unità (es. 0,3012)".to_string())?
    };
    let persone = campo(a, "persone").trim().parse::<u32>().unwrap_or(1).max(1);
    let mut s = Spesa::nuova(&campo(a, "trasferta"), data);
    s.uuid = campo(a, "uuid");
    s.ora = ora;
    s.esercente = campo(a, "esercente").trim().to_string();
    s.paese = campo(a, "paese").trim().to_uppercase();
    s.categoria = campo(a, "categoria");
    s.importo = importo;
    s.valuta = valuta;
    s.cambio = cambio;
    s.pagamento = Pagamento::da_codice(&campo(a, "pagamento"));
    s.persone = persone;
    s.note = campo(a, "note");
    s.origine = Origine::da_codice(&campo(a, "origine"));
    if s.esercente.is_empty() {
        return Err("scrivi l'esercente (il nome del locale)".into());
    }
    Ok(s)
}

/// Esegue un comando delle spese; `None` se il comando non è di qui.
pub fn esegui(ar: &Archivio, comando: &str, a: &[(String, String)]) -> Option<Result<String, String>> {
    let r = match comando {
        "trasferta" => trasferta(ar, &campo(a, "uuid")),
        "spese" => spese(ar, &campo(a, "trasferta")),
        "opzioni" => opzioni(ar),
        "nuova_spesa" => nuova_spesa(ar, &campo(a, "trasferta")),
        "spesa" => spesa(ar, &campo(a, "uuid")),
        "leggi_scontrino" => leggi_scontrino(ar, a),
        "cambio" => {
            let giorno = Data::parse(&campo(a, "data")).unwrap_or_else(oggi);
            let valuta = campo(a, "valuta");
            let (c, nota, controlla) = cambio(ar, &valuta, giorno);
            Ok(modulo(&[
                ("cambio", c),
                ("nota", nota),
                ("controlla", if controlla { "1" } else { "0" }.into()),
                ("scarica", da_chiedere(ar, &valuta, giorno)),
            ]))
        }
        // cambi di oggi da scaricare (una volta al giorno, come il PC all'avvio)
        "cambi_da_aggiornare" => {
            let fatto = ar.ultimo_aggiornamento_cambi().ok().flatten().is_some_and(|d| d >= oggi());
            Ok(if fatto { String::new() } else { notespese_core::cambi::URL_TUTTI.join("\n") })
        }
        // risposta scaricata dal telefono: si legge e si salva come sul PC
        "cambi_ricevuti" => {
            let c = notespese_core::cambi::leggi_risposta(&campo(a, "url"), &campo(a, "testo"));
            ar.salva_cambi(&c).map(|n| n.to_string())
        }
        "foto_aggiunta" => Ok(foto_aggiunta(ar, a)),
        "salva_spesa" => salva_spesa(ar, a),
        "elimina_spesa" => elimina_spesa(ar, &campo(a, "uuid")),
        "allega" => allega(ar, a),
        "elimina_foto" => elimina_foto(ar, &campo(a, "uuid")),
        // trasferta senza spese (es. solo foglio ore dal PC): si chiude senza nota
        "chiudi_senza_spese" => ar.chiudi_senza_spese(&campo(a, "uuid")).map(|_| String::new()),
        "riapri_trasferta" => ar.riapri_trasferta(&campo(a, "uuid")).map(|_| String::new()),
        _ => return None,
    };
    Some(r)
}

fn trasferta(ar: &Archivio, uuid: &str) -> Result<String, String> {
    let (t, numero) = ar.tutte_le_trasferte(true)?.into_iter().find(|(t, _)| t.uuid == uuid).ok_or("trasferta non trovata")?;
    let luogo = ar.commesse(true)?.into_iter().find(|c| c.uuid == t.commessa).map(|c| c.luogo).unwrap_or_default();
    let (privato, carta) = ar.totali_spese(uuid)?;
    let stato = ar.stato_server(uuid)?;
    Ok(modulo(&[
        ("uuid", t.uuid.clone()),
        ("commessa", numero),
        ("luogo", luogo),
        ("paese", t.paese.clone()),
        ("dal", t.partenza.formato_it()),
        ("al", t.ritorno.map(|r| r.formato_it()).unwrap_or_default()),
        ("modificabile", if modificabile(ar, uuid)? { "1" } else { "0" }.into()),
        // chiusa senza nota (si può riaprire)
        ("chiusa", if t.stato == notespese_core::modelli::StatoTrasferta::Chiusa && stato.as_ref().map_or(true, |s| s.stato == "Respinta") { "1" } else { "0" }.into()),
        ("spese", ar.spese(uuid)?.len().to_string()),
        ("percorsi", ar.percorsi(uuid)?.len().to_string()),
        ("totale", euro(privato + carta)),
        ("rimborso", euro(privato)),
        ("stato", stato.as_ref().map(|s| s.stato.clone()).unwrap_or_default()),
        ("motivo", stato.map(|s| s.motivo).unwrap_or_default()),
    ]))
}

/// Spese della trasferta, una per riga, dalla più recente.
fn spese(ar: &Archivio, trasferta: &str) -> Result<String, String> {
    let categorie = ar.voci(Elenco::Categorie)?;
    let foto = ar.conta_giustificativi(trasferta)?;
    let mut elenco = ar.spese(trasferta)?;
    elenco.sort_by(|x, y| (y.data, y.ora).cmp(&(x.data, x.ora)));
    let righe: Vec<String> = elenco
        .iter()
        .map(|s| {
            let cat = categorie.iter().find(|v| v.uuid == s.categoria).map(|v| v.nome.clone()).unwrap_or_default();
            let dec = decimali(ar, &s.valuta);
            modulo(&[
                ("uuid", s.uuid.clone()),
                ("data", s.data.formato_it()),
                ("ora", s.ora.map(formato_ora).unwrap_or_default()),
                ("esercente", s.esercente.clone()),
                ("categoria", cat),
                ("importo", format!("{} {}", formato_importo(s.importo, dec), s.valuta)),
                ("euro", if s.valuta == "EUR" { String::new() } else { euro(s.euro_centesimi()) }),
                ("rimborso", if s.pagamento == Pagamento::FinanzePrivate { "1" } else { "0" }.into()),
                ("foto", foto.get(&s.uuid).copied().unwrap_or(0).to_string()),
            ])
        })
        .collect();
    Ok(righe.join("\n"))
}

/// Scelte dei campi: categorie, valute, pagamenti (una per riga).
fn opzioni(ar: &Archivio) -> Result<String, String> {
    let mut righe = Vec::new();
    for v in ar.voci(Elenco::Categorie)? {
        righe.push(modulo(&[("tipo", "categoria".into()), ("valore", v.uuid), ("nome", v.nome)]));
    }
    for v in ar.valute()? {
        righe.push(modulo(&[("tipo", "valuta".into()), ("valore", v.codice.clone()), ("nome", format!("{} – {}", v.codice, v.nome))]));
    }
    for p in [Pagamento::FinanzePrivate, Pagamento::CartaAziendale] {
        righe.push(modulo(&[("tipo", "pagamento".into()), ("valore", p.codice().into()), ("nome", p.nome().into())]));
    }
    Ok(righe.join("\n"))
}

/// Valuta del paese (EUR se sconosciuto).
fn valuta_del_paese(ar: &Archivio, paese: &str) -> String {
    ar.paesi().ok().and_then(|v| v.into_iter().find(|p| p.codice.eq_ignore_ascii_case(paese)).map(|p| p.valuta)).filter(|v| !v.is_empty()).unwrap_or_else(|| "EUR".into())
}

/// Spesa nuova: oggi, paese e valuta della trasferta, cambio proposto.
fn nuova_spesa(ar: &Archivio, trasferta: &str) -> Result<String, String> {
    if !modificabile(ar, trasferta)? {
        return Err("nota spese già inviata o trasferta chiusa: non si aggiungono spese".into());
    }
    let t = ar.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
    let mut s = Spesa::nuova(trasferta, oggi());
    // come sul PC: di base pagata con la carta aziendale (si cambia se serve)
    s.pagamento = Pagamento::CartaAziendale;
    s.paese = t.paese.clone();
    s.valuta = valuta_del_paese(ar, &t.paese);
    let (c, nota, controlla) = cambio(ar, &s.valuta, s.data);
    let mut campi = campi_spesa(ar, &s);
    campi.retain(|(k, _)| *k != "cambio");
    campi.push(("cambio", c));
    campi.push(("nota_cambio", nota));
    let mut marche = vec!["data"];
    if controlla {
        marche.push("cambio");
    }
    campi.push(("marche", marche.join(",")));
    Ok(modulo(&campi))
}

/// Una spesa con le sue foto (prima riga i campi, poi una riga per foto).
fn spesa(ar: &Archivio, uuid: &str) -> Result<String, String> {
    let s = ar.spesa(uuid)?.ok_or("spesa non trovata")?;
    let mut campi = campi_spesa(ar, &s);
    campi.push(("modificabile", if modificabile(ar, &s.trasferta)? { "1" } else { "0" }.into()));
    let mut righe = vec![modulo(&campi)];
    for g in ar.giustificativi(uuid)? {
        let file = ar.percorso_giustificativo(&g);
        righe.push(modulo(&[
            ("foto", g.uuid.clone()),
            ("file", file.to_string_lossy().to_string()),
            ("c_e", if file.exists() { "1" } else { "0" }.into()),
            ("rotazione", g.rotazione.to_string()),
            ("testo", g.testo.clone()),
        ]));
    }
    Ok(righe.join("\n"))
}

/// Legge i dati dello scontrino: il QR (se c'è) e il testo letto dalla foto.
/// Aggiorna i campi della spesa in modifica; dice quali campi arrivano dal QR
/// e quali sono da controllare.
fn leggi_scontrino(ar: &Archivio, a: &[(String, String)]) -> Result<String, String> {
    let trasferta = campo(a, "trasferta");
    let t = ar.trasferta(&trasferta)?.ok_or("trasferta non trovata")?;
    let mut f: Vec<(String, String)> = a.to_vec();
    let metti = |f: &mut Vec<(String, String)>, k: &str, v: String| {
        match f.iter_mut().find(|(n, _)| n == k) {
            Some(x) => x.1 = v,
            None => f.push((k.to_string(), v)),
        }
    };
    let categorie = ar.voci(Elenco::Categorie)?;
    let paese = campo(a, "paese");
    let ctx = Contesto {
        paese: paese.clone(),
        valuta: campo(a, "valuta"),
        dal: Some(t.partenza),
        al: Some(t.ritorno.unwrap_or_else(oggi)),
        categorie: categorie.iter().map(|v| (v.nome.clone(), v.extra.clone())).collect(),
        oggi: Some(oggi()),
    };
    // QR: quello inquadrato dal vivo, altrimenti si cerca nella foto
    let mut qr = campo(a, "qr");
    if qr.trim().is_empty() {
        if let Ok(dati) = std::fs::read(campo(a, "file")) {
            qr = notespese_core::qr::leggi_file(&dati).join("\n");
        }
    }
    let dal_qr: DatiQr = qr.lines().find_map(interpreta).unwrap_or_default();
    let testo = campo(a, "testo");
    let dal_testo: DatiQr = if testo.trim().is_empty() { DatiQr::default() } else { estrai(&[testo.as_str()], &ctx) };
    let mut qr_campi: Vec<&'static str> = Vec::new();
    let mut marche: Vec<&'static str> = Vec::new();
    // valori prima della lettura e campi già da controllare
    let prima: Vec<(String, String)> = a.to_vec();
    let gia_marcati: Vec<String> = campo(a, "marche").split(',').filter(|x| !x.is_empty()).map(String::from).collect();
    // prima il QR (sicuro), poi il testo (da controllare)
    for (d, sicuro) in [(&dal_qr, true), (&dal_testo, false)] {
        let mut letti: Vec<(&'static str, String)> = Vec::new();
        if let Some(v) = &d.valuta {
            letti.push(("valuta", v.clone()));
        }
        if let Some(g) = d.data {
            letti.push(("data", g.formato_it()));
        }
        if let Some(o) = d.ora {
            letti.push(("ora", formato_ora(o)));
        }
        if let Some(i) = d.importo {
            let v = d.valuta.clone().unwrap_or_else(|| campo(&f, "valuta"));
            letti.push(("importo", formato_importo(i, decimali(ar, &v))));
        }
        if let Some(e) = &d.esercente {
            letti.push(("esercente", e.clone()));
        }
        if let Some(v) = d.categoria.as_ref().and_then(|c| categorie.iter().find(|v| v.nome.eq_ignore_ascii_case(c))) {
            letti.push(("categoria", v.uuid.clone()));
        }
        if let Some(p) = &d.paese {
            if !qr_campi.contains(&"paese") {
                metti(&mut f, "paese", p.clone());
                if sicuro {
                    qr_campi.push("paese");
                }
            }
        }
        for (k, v) in letti {
            if qr_campi.contains(&k) {
                continue; // il QR vince sul testo
            }
            metti(&mut f, k, v.clone());
            if sicuro {
                qr_campi.push(k);
            } else if !marche.contains(&k) && (campo(&prima, k) != v || gia_marcati.iter().any(|x| x == k)) {
                // da controllare solo se la lettura l'ha cambiato (come sul PC)
                marche.push(k);
            }
        }
        if !sicuro && d.importo_incerto && !marche.contains(&"importo") && !qr_campi.contains(&"importo") {
            marche.push("importo");
        }
    }
    // data non letta: resta quella di oggi, da controllare
    if !qr_campi.contains(&"data") && !marche.contains(&"data") && gia_marcati.iter().any(|x| x == "data") {
        marche.push("data");
    }
    // gli altri campi già da controllare restano tali (se non arrivano dal QR)
    for k in ["ora", "esercente", "categoria", "importo", "valuta", "pagamento"] {
        if gia_marcati.iter().any(|x| x == k) && !qr_campi.contains(&k) && !marche.contains(&k) {
            marche.push(k);
        }
    }
    // cambio del giorno giusto per la valuta letta
    let valuta = campo(&f, "valuta");
    let giorno = Data::parse(&campo(&f, "data")).unwrap_or_else(oggi);
    let (c, nota, controlla) = cambio(ar, &valuta, giorno);
    metti(&mut f, "cambio", c);
    metti(&mut f, "nota_cambio", nota);
    if controlla && !marche.contains(&"cambio") {
        marche.push("cambio");
    }
    // pagamento dalle ultime 4 cifre della carta (ricevuta del POS)
    if let Some(cifre) = dal_testo.carta.as_ref().or(dal_qr.carta.as_ref()) {
        if let Some(p) = ar.pagamento_dalla_carta(cifre)? {
            if campo(&prima, "pagamento") != p.codice() {
                marche.push("pagamento");
            }
            metti(&mut f, "pagamento", p.codice().into());
            metti(&mut f, "nota_pagamento", format!("carta …{cifre}: {}", if p == Pagamento::CartaAziendale { "è la carta aziendale" } else { "non è una carta aziendale" }));
        }
    }
    metti(&mut f, "origine", Origine::Foto.codice().into());
    if dal_testo.ricevuta_carta && dal_qr.importo.is_none() {
        metti(&mut f, "avviso", "Sembra la ricevuta del POS: se c'è, fotografa anche lo scontrino.".into());
    }
    let letti = !dal_qr.utile() && !dal_testo.utile() && dal_testo.esercente.is_none();
    if letti {
        metti(&mut f, "avviso", "Non sono riuscito a leggere lo scontrino: scrivi i dati a mano.".into());
    }
    metti(&mut f, "qr_letto", qr);
    metti(&mut f, "marche", marche.join(","));
    metti(&mut f, "dal_qr", qr_campi.join(","));
    f.retain(|(k, _)| !["qr", "testo"].contains(&k.as_str()));
    Ok(f.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&"))
}

/// Foto aggiunta a una spesa: se è la ricevuta del POS, la spesa è pagata
/// con la carta (aziendale, da controllare). Ritorna i campi da cambiare.
fn foto_aggiunta(ar: &Archivio, a: &[(String, String)]) -> String {
    let testo = campo(a, "testo");
    // le cifre della carta decidono, se le carte aziendali sono segnate
    if let Some(cifre) = notespese_core::lettura::ultime_cifre_carta(&testo) {
        if let Ok(Some(p)) = ar.pagamento_dalla_carta(&cifre) {
            if campo(a, "pagamento") == p.codice() {
                return String::new();
            }
            let avviso = if p == Pagamento::CartaAziendale {
                format!("Ricevuta della carta aziendale …{cifre}: pagamento messo a «Carta aziendale».")
            } else {
                format!("La carta …{cifre} non è tra le carte aziendali: pagamento messo a «Finanze private».")
            };
            return modulo(&[("pagamento", p.codice().into()), ("marca", "pagamento".into()), ("avviso", avviso)]);
        }
    }
    if dal_testo_ricevuta(&testo) && campo(a, "pagamento") != Pagamento::CartaAziendale.codice() {
        return modulo(&[
            ("pagamento", Pagamento::CartaAziendale.codice().into()),
            ("marca", "pagamento".into()),
            ("avviso", "La foto sembra la ricevuta della carta: pagamento messo a «Carta aziendale». Se era la tua carta, cambialo.".into()),
        ]);
    }
    String::new()
}

fn salva_spesa(ar: &Archivio, a: &[(String, String)]) -> Result<String, String> {
    let mut s = spesa_da_campi(a)?;
    if !modificabile(ar, &s.trasferta)? {
        return Err("nota spese già inviata o trasferta chiusa: la spesa non si può modificare".into());
    }
    let t = ar.trasferta(&s.trasferta)?.ok_or("trasferta non trovata")?;
    if s.data < t.partenza {
        return Err(format!("la spesa è prima della partenza ({})", t.partenza.formato_it()));
    }
    if let Some(r) = t.ritorno {
        if s.data > r {
            return Err(format!("la spesa è dopo il ritorno ({})", r.formato_it()));
        }
    }
    if s.categoria.is_empty() {
        return Err("scegli la categoria".into());
    }
    ar.salva_spesa(&mut s)?;
    Ok(modulo(&[("uuid", s.uuid)]))
}

fn elimina_spesa(ar: &Archivio, uuid: &str) -> Result<String, String> {
    let s = ar.spesa(uuid)?.ok_or("spesa non trovata")?;
    if !modificabile(ar, &s.trasferta)? {
        return Err("nota spese già inviata: la spesa non si può cancellare".into());
    }
    ar.elimina_spesa(uuid)?;
    Ok(String::new())
}

/// Allega una foto (file sul telefono) alla spesa, con il testo e i QR letti.
fn allega(ar: &Archivio, a: &[(String, String)]) -> Result<String, String> {
    let spesa = campo(a, "spesa");
    let percorso = std::path::PathBuf::from(campo(a, "file"));
    let mut g = ar.allega_file(&spesa, &percorso, TipoGiustificativo::ScontrinoFiscale)?;
    g.testo = campo(a, "testo");
    g.qr = campo(a, "qr");
    if dal_testo_ricevuta(&g.testo) {
        g.tipo = TipoGiustificativo::RicevutaCarta;
    }
    ar.salva_giustificativo(&mut g)?;
    Ok(modulo(&[("uuid", g.uuid)]))
}

fn dal_testo_ricevuta(testo: &str) -> bool {
    !testo.trim().is_empty() && estrai(&[testo], &Contesto::default()).ricevuta_carta
}

fn elimina_foto(ar: &Archivio, uuid: &str) -> Result<String, String> {
    ar.elimina_giustificativo(uuid)?;
    Ok(String::new())
}

#[cfg(test)]
mod prove {
    use super::*;
    use notespese_core::modelli::{Commessa, Trasferta};

    fn coppie(t: &str) -> Vec<(String, String)> {
        notespese_core::invio::campi_modulo(t)
    }

    #[test]
    fn dallo_scontrino_alla_spesa() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let mut c = Commessa { numero: "25-114".into(), luogo: "Minsk".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, &a.utente().unwrap().unwrap().uuid, oggi().piu_giorni(-3), "BY");
        a.salva_trasferta(&mut t).unwrap();

        // nuova spesa: oggi, valuta del paese, data da controllare
        let n = coppie(&esegui(&a, "nuova_spesa", &[("trasferta".into(), t.uuid.clone())]).unwrap().unwrap());
        assert_eq!(campo(&n, "valuta"), "BYN");
        assert_eq!(campo(&n, "pagamento"), "aziendale");
        // seconda foto: la ricevuta del POS fa diventare la spesa «carta aziendale»
        let pos = "NEXI\nACQUISTO\nVISA CONTACTLESS\nPAN ************6529\nSTAN 009130\nTRANSAZIONE AUTORIZZATA\nIMPORTO EUR 32,50";
        let r = coppie(&esegui(&a, "foto_aggiunta", &[("testo".into(), pos.into()), ("pagamento".into(), "privato".into())]).unwrap().unwrap());
        assert_eq!(campo(&r, "pagamento"), "aziendale", "{r:?}");
        assert!(esegui(&a, "foto_aggiunta", &[("testo".into(), "RISTORANTE\nTOTALE 32,50".into()), ("pagamento".into(), "privato".into())]).unwrap().unwrap().is_empty());
        assert!(campo(&n, "marche").contains("data"));

        // testo letto dalla foto
        let mut f = n.clone();
        let ieri = oggi().piu_giorni(-1).formato_it();
        f.push(("qr".into(), String::new()));
        f.push(("testo".into(), format!("RESTORAN VASILKI\nMINSK\n{ieri} 13:05\nИТОГО 74,00\n")));
        let l = coppie(&esegui(&a, "leggi_scontrino", &f).unwrap().unwrap());
        assert_eq!(campo(&l, "data"), ieri, "{l:?}");
        assert_eq!(campo(&l, "importo"), "74,00", "{l:?}");
        assert!(campo(&l, "marche").contains("importo"));
        assert_eq!(campo(&l, "origine"), "foto");

        // trasferta in sterline, scontrino italiano senza «€» letto bene:
        // la ricevuta del POS aggiunta dopo porta l'euro
        let mut g = n.clone();
        g.retain(|(k, _)| k != "valuta");
        g.push(("valuta".into(), "GBP".into()));
        g.push(("qr".into(), String::new()));
        g.push(("testo".into(), "AUTOGRILL\nAEROPORTO LINATE\nTOTALE 11,40".into()));
        let solo = coppie(&esegui(&a, "leggi_scontrino", &g).unwrap().unwrap());
        assert!(!campo(&solo, "marche").split(',').any(|x| x == "valuta"), "valuta non cambiata: non da controllare {solo:?}");
        let mut g2 = solo.clone();
        g2.push(("qr".into(), String::new()));
        g2.push(("testo".into(), "AUTOGRILL\nAEROPORTO LINATE\nTOTALE 11,40\nNEXI\nACQUISTO\nVISA CONTACTLESS\nPAN ************6529\nTRANSAZIONE AUTORIZZATA\nIMPORTO EUR 11,40".into()));
        let tutte = coppie(&esegui(&a, "leggi_scontrino", &g2).unwrap().unwrap());
        assert_eq!(campo(&tutte, "valuta"), "EUR", "{tutte:?}");
        assert!(campo(&tutte, "marche").split(',').any(|x| x == "valuta"));

        // carte aziendali: le cifre della ricevuta decidono il pagamento
        a.ricorda_carta("4830 **** **** 8782", "").unwrap();
        let mio = coppie(&esegui(&a, "foto_aggiunta", &[("testo".into(), "PAN ************6828\nTRANSAZIONE ESEGUITA".into()), ("pagamento".into(), "aziendale".into())]).unwrap().unwrap());
        assert_eq!(campo(&mio, "pagamento"), "privato", "{mio:?}");
        let mut g3 = solo.clone();
        g3.retain(|(k, _)| k != "pagamento");
        g3.push(("pagamento".into(), "privato".into()));
        g3.push(("qr".into(), String::new()));
        g3.push(("testo".into(), "AUTOGRILL\nTOTALE 11,40\nPAN ************8782\nIMPORTO EUR 11,40".into()));
        let az = coppie(&esegui(&a, "leggi_scontrino", &g3).unwrap().unwrap());
        assert_eq!(campo(&az, "pagamento"), "aziendale", "{az:?}");
        assert!(campo(&az, "marche").contains("pagamento"));

        // cambio: senza cambi scaricati è indicativo e si chiede quello del giorno
        let giorno = oggi().piu_giorni(-1).formato_it();
        let c = coppie(&esegui(&a, "cambio", &[("valuta".into(), "BYN".into()), ("data".into(), giorno.clone())]).unwrap().unwrap());
        assert!(campo(&c, "scarica").contains("nbrb.by"), "{c:?}");
        let url = campo(&c, "scarica");
        let risposta = r#"{"Cur_ID":451,"Date":"DATAT00:00:00","Cur_Abbreviation":"EUR","Cur_Scale":1,"Cur_Name":"Евро","Cur_OfficialRate":3.4567}"#
            .replace("DATA", &oggi().piu_giorni(-1).to_string());
        esegui(&a, "cambi_ricevuti", &[("url".into(), url), ("testo".into(), risposta)]).unwrap().unwrap();
        let c = coppie(&esegui(&a, "cambio", &[("valuta".into(), "BYN".into()), ("data".into(), giorno)]).unwrap().unwrap());
        assert!(campo(&c, "nota").contains("del"), "ora è quello ufficiale del giorno: {c:?}");
        assert!(campo(&c, "scarica").is_empty());
        assert!(!esegui(&a, "cambi_da_aggiornare", &[]).unwrap().unwrap().is_empty());

        // salvataggio: serve la categoria
        let mut s = l.clone();
        assert!(esegui(&a, "salva_spesa", &s).unwrap().is_err());
        let cat = a.voci(Elenco::Categorie).unwrap()[0].uuid.clone();
        s.retain(|(k, _)| k != "categoria");
        s.push(("categoria".into(), cat));
        let u = campo(&coppie(&esegui(&a, "salva_spesa", &s).unwrap().unwrap()), "uuid");
        assert!(!u.is_empty());

        // elenco e trasferta
        let el = esegui(&a, "spese", &[("trasferta".into(), t.uuid.clone())]).unwrap().unwrap();
        assert!(el.contains("74%2C00%20BYN") || el.contains("74,00"), "{el}");
        let tr = coppie(&esegui(&a, "trasferta", &[("uuid".into(), t.uuid.clone())]).unwrap().unwrap());
        assert_eq!(campo(&tr, "spese"), "1");
        assert_eq!(campo(&tr, "modificabile"), "1");

        // la spesa riaperta ha gli stessi dati
        let sp = esegui(&a, "spesa", &[("uuid".into(), u.clone())]).unwrap().unwrap();
        let prima = coppie(sp.lines().next().unwrap());
        assert_eq!(campo(&prima, "esercente"), campo(&l, "esercente"));

        // opzioni
        let o = esegui(&a, "opzioni", &[]).unwrap().unwrap();
        assert!(o.contains("tipo=pagamento") && o.contains("tipo=valuta") && o.contains("tipo=categoria"));

        esegui(&a, "elimina_spesa", &[("uuid".into(), u)]).unwrap().unwrap();
        assert!(a.spese(&t.uuid).unwrap().is_empty());
    }
}
