//! **Commesse e trasferte** dal telefono, con le stesse funzioni della parte
//! comune del PC: commesse del server (attive, non si cambiano) e provvisorie
//! (create qui se quella del server non c'è; si collegano poi a una del
//! server), nuova trasferta, modifica e cancellazione.

use notespese_core::data::{oggi, Data};
use notespese_core::db::Archivio;
use notespese_core::modelli::{Commessa, StatoCommessa, StatoTrasferta, Trasferta};

fn enc(t: &str) -> String {
    notespese_core::invio::codifica_url(t)
}

fn campo(a: &[(String, String)], k: &str) -> String {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.trim().to_string()).unwrap_or_default()
}

fn modulo(campi: &[(&str, String)]) -> String {
    campi.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
}

/// Esegue un comando di qui; `None` se il comando non è di qui.
pub fn esegui(ar: &Archivio, comando: &str, a: &[(String, String)]) -> Option<Result<String, String>> {
    let r = match comando {
        "commesse" => commesse(ar),
        "commessa" => commessa(ar, &campo(a, "uuid")),
        "salva_commessa" => salva_commessa(ar, a),
        "paesi" => paesi(ar),
        "commesse_scelta" => scelte(ar).map(|v| v.iter().map(|(u, t)| modulo(&[("valore", u.clone()), ("nome", t.clone())])).collect::<Vec<_>>().join("\n")),
        "nuova_trasferta" => nuova_trasferta(ar),
        "trasferta_campi" => trasferta_campi(ar, &campo(a, "uuid")),
        "salva_trasferta" => salva_trasferta(ar, a),
        "elimina_trasferta" => elimina_trasferta(ar, &campo(a, "uuid")),
        "commessa_simile" => simile(ar, &campo(a, "numero")),
        "collega_commessa" => ar.collega_commessa(&campo(a, "provvisoria"), &campo(a, "master")).map(|n| n.to_string()),
        _ => return None,
    };
    Some(r)
}

/// Commesse: prima quelle del server (solo attive), poi le provvisorie;
/// con quante trasferte le usano e, per le provvisorie, la simile del server.
fn commesse(ar: &Archivio) -> Result<String, String> {
    let trasferte = ar.tutte_le_trasferte(true)?;
    let mut v: Vec<Commessa> = ar.commesse(true)?.into_iter().filter(|c| !c.server || c.stato == StatoCommessa::Aperta).collect();
    v.sort_by(|x, y| (!x.server, &x.numero).cmp(&(!y.server, &y.numero)));
    Ok(v.iter()
        .map(|c| {
            let n = trasferte.iter().filter(|(t, _)| t.commessa == c.uuid).count();
            let simile = if c.server { None } else { ar.commessa_simile(&c.numero, &c.uuid).ok().flatten().filter(|m| m.server && m.stato == StatoCommessa::Aperta) };
            modulo(&[
                ("uuid", c.uuid.clone()),
                ("numero", c.numero.clone()),
                ("cliente", ar.nome_cliente(c)),
                ("server", if c.server { "1" } else { "0" }.into()),
                ("simile", simile.as_ref().map(|m| m.uuid.clone()).unwrap_or_default()),
                ("simile_nome", simile.map(|m| format!("{} – {}", m.numero, ar.nome_cliente(&m))).unwrap_or_default()),
                ("luogo", c.luogo.clone()),
                ("paese", c.paese.clone()),
                ("aperta", if c.stato == StatoCommessa::Aperta { "1" } else { "0" }.into()),
                ("uso", match n { 0 => "nessuna trasferta".into(), 1 => "1 trasferta".into(), n => format!("{n} trasferte") }),
            ])
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

fn commessa(ar: &Archivio, uuid: &str) -> Result<String, String> {
    let c = ar.commesse(true)?.into_iter().find(|c| c.uuid == uuid).ok_or("commessa non trovata")?;
    Ok(modulo(&[
        ("server", if c.server { "1" } else { "0" }.into()),
        ("cliente", ar.nome_cliente(&c)),
        ("uuid", c.uuid),
        ("numero", c.numero),
        ("luogo", c.luogo),
        ("paese", c.paese),
        ("aperta", if c.stato == StatoCommessa::Aperta { "1" } else { "0" }.into()),
        ("note", c.note),
    ]))
}

fn salva_commessa(ar: &Archivio, a: &[(String, String)]) -> Result<String, String> {
    let uuid = campo(a, "uuid");
    let mut c = if uuid.is_empty() {
        Commessa::default()
    } else {
        ar.commesse(true)?.into_iter().find(|c| c.uuid == uuid).ok_or("commessa non trovata")?
    };
    c.numero = campo(a, "numero");
    c.cliente = campo(a, "cliente");
    c.luogo = campo(a, "luogo");
    c.paese = campo(a, "paese");
    c.note = campo(a, "note");
    // «Inviata» resta tale; altrimenti aperta o chiusa come scelto
    if c.stato != StatoCommessa::Inviata {
        c.stato = if campo(a, "aperta") == "0" { StatoCommessa::Chiusa } else { StatoCommessa::Aperta };
    }
    ar.salva_commessa(&mut c)?;
    Ok(modulo(&[("uuid", c.uuid)]))
}

fn paesi(ar: &Archivio) -> Result<String, String> {
    let mut v = ar.paesi()?;
    v.sort_by(|x, y| x.nome.cmp(&y.nome));
    Ok(v.iter().map(|p| modulo(&[("valore", p.codice.clone()), ("nome", format!("{} ({})", p.nome, p.codice))])).collect::<Vec<_>>().join("\n"))
}

/// Trasferta nuova: dal giorno di oggi, paese dell'ultima trasferta.
fn nuova_trasferta(ar: &Archivio) -> Result<String, String> {
    let ultima = ar.tutte_le_trasferte(true)?.into_iter().map(|(t, _)| t).max_by_key(|t| t.partenza);
    let commessa = scelte(ar)?.first().map(|c| c.0.clone()).unwrap_or_default();
    Ok(modulo(&[
        ("uuid", String::new()),
        ("dal", oggi().formato_it()),
        ("al", String::new()),
        ("paese", ultima.map(|t| t.paese).unwrap_or_else(|| "IT".into())),
        ("commessa", commessa),
        ("modificabile", "1".into()),
    ]))
}

/// Si può modificare: aperta e non inviata (o respinta).
fn modificabile(ar: &Archivio, t: &Trasferta) -> Result<bool, String> {
    let inviata = ar.stato_server(&t.uuid)?.map(|s| s.stato != "Respinta").unwrap_or(false);
    Ok(t.stato == StatoTrasferta::Aperta && !inviata)
}

fn trasferta_campi(ar: &Archivio, uuid: &str) -> Result<String, String> {
    let t = ar.trasferta(uuid)?.ok_or("trasferta non trovata")?;
    let spese = ar.spese(uuid)?.len() + ar.percorsi(uuid)?.len();
    Ok(modulo(&[
        ("uuid", t.uuid.clone()),
        ("dal", t.partenza.formato_it()),
        ("al", t.ritorno.map(|r| r.formato_it()).unwrap_or_default()),
        ("paese", t.paese.clone()),
        ("commessa", t.commessa.clone()),
        ("modificabile", if modificabile(ar, &t)? { "1" } else { "0" }.into()),
        ("spese", spese.to_string()),
    ]))
}

/// Salva la trasferta; con `commessa` vuota e `c_numero` scritto crea anche la commessa.
fn salva_trasferta(ar: &Archivio, a: &[(String, String)]) -> Result<String, String> {
    let dal = Data::parse(&campo(a, "dal")).ok_or("data di partenza non valida")?;
    let al = match campo(a, "al") {
        x if x.is_empty() => None,
        x => Some(Data::parse(&x).ok_or("data di ritorno non valida")?),
    };
    let paese = campo(a, "paese").to_uppercase();
    if paese.is_empty() {
        return Err("scegli il paese".into());
    }
    let uuid = campo(a, "uuid");
    let mut t = if uuid.is_empty() {
        Trasferta::nuova("", "", dal, &paese)
    } else {
        let t = ar.trasferta(&uuid)?.ok_or("trasferta non trovata")?;
        if !modificabile(ar, &t)? {
            return Err("nota spese già inviata o trasferta chiusa: non si modifica".into());
        }
        t
    };
    // spese e percorsi devono restare dentro le date
    if !uuid.is_empty() {
        let fuori = ar.spese(&uuid)?.iter().map(|s| s.data).chain(ar.percorsi(&uuid)?.iter().map(|p| p.giorno)).find(|g| *g < dal || al.is_some_and(|r| *g > r));
        if let Some(g) = fuori {
            return Err(format!("c'è una spesa o un percorso del {}: fuori dalle date nuove", g.formato_it()));
        }
    }
    ar.db.transaction(|_| {
        let mut commessa = campo(a, "commessa");
        if commessa.is_empty() {
            let numero = campo(a, "c_numero");
            if numero.is_empty() {
                return Err("scegli la commessa, o scrivi il numero di quella nuova".into());
            }
            let mut c = Commessa { numero, cliente: campo(a, "c_cliente"), luogo: campo(a, "c_luogo"), paese: paese.clone(), ..Default::default() };
            ar.salva_commessa(&mut c)?;
            commessa = c.uuid;
        }
        t.commessa = commessa;
        t.partenza = dal;
        t.ritorno = al;
        t.paese = paese.clone();
        ar.salva_trasferta(&mut t)
    })?;
    Ok(modulo(&[("uuid", t.uuid)]))
}

fn elimina_trasferta(ar: &Archivio, uuid: &str) -> Result<String, String> {
    let t = ar.trasferta(uuid)?.ok_or("trasferta non trovata")?;
    if !modificabile(ar, &t)? {
        return Err("nota spese già inviata: la trasferta non si cancella".into());
    }
    ar.elimina_trasferta(uuid)?;
    Ok(String::new())
}

#[cfg(test)]
mod prove {
    use super::*;
    use notespese_core::invio::campi_modulo;

    fn c(t: &str) -> Vec<(String, String)> {
        campi_modulo(t)
    }
    fn coppie(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect()
    }

    #[test]
    fn trasferta_con_commessa_nuova() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let n = c(&esegui(&a, "nuova_trasferta", &[]).unwrap().unwrap());
        assert_eq!(campo(&n, "paese"), "IT");
        let dal = oggi().piu_giorni(-2).formato_it();
        // senza commessa: errore chiaro
        assert!(esegui(&a, "salva_trasferta", &coppie(&[("dal", &dal), ("paese", "GB")])).unwrap().is_err());
        let u = campo(
            &c(&esegui(&a, "salva_trasferta", &coppie(&[("dal", &dal), ("paese", "GB"), ("c_numero", "23105"), ("c_cliente", "Shottonmill"), ("c_luogo", "Chester")]))
                .unwrap()
                .unwrap()),
            "uuid",
        );
        let el = esegui(&a, "commesse", &[]).unwrap().unwrap();
        assert!(el.contains("23105") && el.contains("1%20trasferta") || el.contains("1 trasferta"), "{el}");
        let tr = a.trasferta(&u).unwrap().unwrap();
        assert_eq!(tr.paese, "GB");
        // numero doppio: errore
        assert!(esegui(&a, "salva_trasferta", &coppie(&[("dal", &dal), ("paese", "GB"), ("c_numero", "23105")])).unwrap().is_err());
        // modifica: ritorno prima della partenza → errore
        let ieri = oggi().piu_giorni(-3).formato_it();
        let mut m = c(&esegui(&a, "trasferta_campi", &coppie(&[("uuid", &u)])).unwrap().unwrap());
        m.retain(|(k, _)| k != "al");
        m.push(("al".into(), ieri));
        assert!(esegui(&a, "salva_trasferta", &m).unwrap().is_err());
        // commessa provvisoria chiusa: non si sceglie più
        let cm = c(&esegui(&a, "commessa", &coppie(&[("uuid", &tr.commessa)])).unwrap().unwrap());
        let mut cm2 = cm.clone();
        cm2.retain(|(k, _)| k != "aperta");
        cm2.push(("aperta".into(), "0".into()));
        esegui(&a, "salva_commessa", &cm2).unwrap().unwrap();
        assert!(a.commesse(false).unwrap().is_empty());
        cm2.retain(|(k, _)| k != "aperta");
        cm2.push(("aperta".into(), "1".into()));
        esegui(&a, "salva_commessa", &cm2).unwrap().unwrap();
        // commessa del server: c'è già → niente doppione; la provvisoria si collega
        a.db.exec("INSERT INTO commesse(uuid,numero,cliente,luogo,paese,stato,server) VALUES('m1','23018','Shottonmill','Chester','GB','aperta',1)", &[]).unwrap();
        let sim = c(&esegui(&a, "commessa_simile", &coppie(&[("numero", "23018_Shottonmill")])).unwrap().unwrap());
        assert_eq!(campo(&sim, "server"), "1");
        assert!(esegui(&a, "salva_trasferta", &coppie(&[("dal", &dal), ("paese", "GB"), ("c_numero", "23018 - Shottonmill")])).unwrap().is_err());
        let sc = esegui(&a, "commesse_scelta", &[]).unwrap().unwrap();
        assert!(sc.lines().next().unwrap().contains("m1"), "prima quelle del server: {sc}");
        let mut m = c(&esegui(&a, "commessa", &coppie(&[("uuid", "m1")])).unwrap().unwrap());
        m.retain(|(k, _)| k != "luogo");
        m.push(("luogo".into(), "Altrove".into()));
        assert!(esegui(&a, "salva_commessa", &m).unwrap().is_err(), "quella del server non si cambia");
        assert_eq!(esegui(&a, "collega_commessa", &coppie(&[("provvisoria", &tr.commessa), ("master", "m1")])).unwrap().unwrap(), "1");
        assert_eq!(a.trasferta(&u).unwrap().unwrap().commessa, "m1");
        // cancellazione
        esegui(&a, "elimina_trasferta", &coppie(&[("uuid", &u)])).unwrap().unwrap();
        assert!(a.tutte_le_trasferte(true).unwrap().iter().all(|(t, _)| t.uuid != u));
    }
}

/// La commessa che c'è già con lo stesso numero ripulito (per «C'è già: … Usa questa»).
fn simile(ar: &Archivio, numero: &str) -> Result<String, String> {
    Ok(match ar.commessa_simile(numero, "")? {
        Some(c) => modulo(&[
            ("uuid", c.uuid.clone()),
            ("server", if c.server { "1" } else { "0" }.into()),
            ("testo", format!("{} – {}{}", c.numero, ar.nome_cliente(&c), if c.luogo.is_empty() { String::new() } else { format!(" ({})", c.luogo) })),
        ]),
        None => String::new(),
    })
}

/// Commesse da scegliere per una trasferta: quelle del server attive, poi le provvisorie aperte.
pub fn scelte(ar: &Archivio) -> Result<Vec<(String, String)>, String> {
    let mut v: Vec<Commessa> = ar.commesse(false)?;
    v.sort_by(|x, y| (!x.server, &x.numero).cmp(&(!y.server, &y.numero)));
    Ok(v.iter()
        .map(|c| {
            let luogo = if c.luogo.is_empty() { String::new() } else { format!(" · {}", c.luogo) };
            (c.uuid.clone(), format!("{} – {}{}{}", c.numero, ar.nome_cliente(c), luogo, if c.server { "" } else { " (provvisoria)" }))
        })
        .collect())
}
