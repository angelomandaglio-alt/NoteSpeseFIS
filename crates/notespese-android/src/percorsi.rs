//! Comandi dei **percorsi in auto** per l'app del telefono. Sul telefono
//! arrivano dal PC solo le auto dell'utente e le loro tariffe (le tabelle
//! ACI restano sul PC): qui si scrivono i percorsi e si vede l'importo.
//! I km suggeriti dalla mappa li cerca l'app (servono collegamenti https).

use notespese_core::data::{oggi, Data};
use notespese_core::db::Archivio;
use notespese_core::modelli::{Percorso, Veicolo};

fn enc(t: &str) -> String {
    notespese_core::invio::codifica_url(t)
}

fn campo(a: &[(String, String)], k: &str) -> String {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default()
}

fn modulo(campi: &[(&str, String)]) -> String {
    campi.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
}

fn euro(centesimi: i64) -> String {
    format!("{},{:02} €", centesimi / 100, centesimi % 100)
}

fn tariffa_testo(t: i64) -> String {
    format!("{},{:04}", t / 10_000, t % 10_000)
}

/// L'auto da proporre: quella dell'ultimo percorso, poi quella con il tag
/// «Mia», poi la prima.
fn auto_proposta(ar: &Archivio, trasferta: &str) -> Result<Option<Veicolo>, String> {
    let auto = ar.veicoli()?;
    let ultimo = ar.percorsi(trasferta)?.last().map(|p| p.veicolo.clone());
    Ok(ultimo
        .and_then(|u| auto.iter().find(|v| v.uuid == u).cloned())
        .or_else(|| auto.iter().find(|v| v.tag.trim().eq_ignore_ascii_case("mia")).cloned())
        .or_else(|| auto.first().cloned()))
}

/// Nome, tariffa e note di un'auto per un anno.
fn descrivi_auto(ar: &Archivio, v: &Veicolo, anno: i32) -> Result<Vec<(&'static str, String)>, String> {
    let t = ar.tariffa_per(&v.uuid, anno)?;
    let mut nota = String::new();
    if v.equivalente() {
        nota = format!("tariffa del modello equivalente {}", v.modello_aci);
    }
    if let Some((t, true)) = &t {
        nota = format!("{}tariffa del {} (manca quella del {anno})", if nota.is_empty() { String::new() } else { format!("{nota} · ") }, t.anno);
    }
    Ok(vec![
        ("auto", v.uuid.clone()),
        ("nome_auto", v.nome()),
        ("tariffa", t.as_ref().map(|(t, _)| tariffa_testo(t.euro_km_10000)).unwrap_or_default()),
        ("nota_auto", if t.is_none() { "Nessuna tariffa per quest'auto: si mette sul PC (Impostazioni › Auto propria)".into() } else { nota }),
    ])
}

/// Esegue un comando dei percorsi; `None` se il comando non è di qui.
pub fn esegui(ar: &Archivio, comando: &str, a: &[(String, String)]) -> Option<Result<String, String>> {
    let r = match comando {
        "percorsi" => percorsi(ar, &campo(a, "trasferta")),
        "auto" => auto(ar, &campo(a, "trasferta")),
        "nuovo_percorso" => nuovo(ar, &campo(a, "trasferta")),
        "percorso" => percorso(ar, &campo(a, "uuid"), &campo(a, "trasferta")),
        "importo_percorso" => percorso_da_campi(a).and_then(|p| importo(ar, &p)),
        "salva_percorso" => salva(ar, a),
        "elimina_percorso" => elimina(ar, &campo(a, "uuid"), &campo(a, "trasferta")),
        _ => return None,
    };
    Some(r)
}

/// Prima riga: l'auto proposta; poi un percorso per riga.
fn percorsi(ar: &Archivio, trasferta: &str) -> Result<String, String> {
    let auto = ar.veicoli()?;
    let mut righe = Vec::new();
    righe.push(match auto_proposta(ar, trasferta)? {
        Some(v) => modulo(&descrivi_auto(ar, &v, oggi().anno)?),
        None => modulo(&[("auto", String::new()), ("nota_auto", "Nessuna auto: si mette sul PC (Impostazioni › Auto propria e tabelle ACI)".into())]),
    });
    for p in ar.percorsi(trasferta)? {
        let nome = auto.iter().find(|v| v.uuid == p.veicolo).map(|v| v.nome()).unwrap_or_default();
        let importo = ar.importo_percorso(&p)?.map(|(c, _, _)| euro(c)).unwrap_or_else(|| "senza tariffa".into());
        let mut dettaglio = format!("{} km", p.km);
        if p.andata_ritorno {
            dettaglio = format!("{} km × 2 (andata e ritorno)", p.km);
        }
        if !p.motivo.trim().is_empty() {
            dettaglio.push_str(&format!(" · {}", p.motivo.trim()));
        }
        righe.push(modulo(&[
            ("uuid", p.uuid.clone()),
            ("data", p.giorno.formato_it()),
            ("tragitto", format!("{} → {}", p.partenza, p.arrivo)),
            ("dettaglio", dettaglio),
            ("auto", nome),
            ("euro", importo),
        ]));
    }
    Ok(righe.join("\n"))
}

/// Le auto dell'utente (per cambiarla nel percorso, se ne ha più d'una).
fn auto(ar: &Archivio, _trasferta: &str) -> Result<String, String> {
    let righe: Vec<String> = ar.veicoli()?.iter().map(|v| modulo(&[("valore", v.uuid.clone()), ("nome", v.nome())])).collect();
    Ok(righe.join("\n"))
}

fn campi_percorso(ar: &Archivio, p: &Percorso) -> Result<Vec<(&'static str, String)>, String> {
    let mut c = vec![
        ("uuid", p.uuid.clone()),
        ("trasferta", p.trasferta.clone()),
        ("data", p.giorno.formato_it()),
        ("partenza", p.partenza.clone()),
        ("arrivo", p.arrivo.clone()),
        ("km", if p.km > 0 { p.km.to_string() } else { String::new() }),
        ("ar", if p.andata_ritorno { "1" } else { "0" }.into()),
        ("motivo", p.motivo.clone()),
        ("suggeriti", if p.km_suggeriti > 0 { p.km_suggeriti.to_string() } else { String::new() }),
    ];
    let v = ar.veicoli()?.into_iter().find(|v| v.uuid == p.veicolo);
    if let Some(v) = v {
        c.extend(descrivi_auto(ar, &v, p.giorno.anno)?);
    } else {
        c.push(("auto", String::new()));
    }
    Ok(c)
}

fn modificabile(ar: &Archivio, trasferta: &str) -> Result<bool, String> {
    let t = ar.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
    let inviata = ar.stato_server(trasferta)?.map(|s| s.stato != "Respinta").unwrap_or(false);
    Ok(t.stato == notespese_core::modelli::StatoTrasferta::Aperta && !inviata)
}

fn nuovo(ar: &Archivio, trasferta: &str) -> Result<String, String> {
    if !modificabile(ar, trasferta)? {
        return Err("nota spese già inviata o trasferta chiusa: non si aggiungono percorsi".into());
    }
    let mut p = Percorso::nuovo(trasferta, oggi());
    p.veicolo = auto_proposta(ar, trasferta)?.map(|v| v.uuid).unwrap_or_default();
    let mut c = campi_percorso(ar, &p)?;
    c.push(("modificabile", "1".into()));
    Ok(modulo(&c))
}

fn percorso(ar: &Archivio, uuid: &str, trasferta: &str) -> Result<String, String> {
    let p = ar.percorsi(trasferta)?.into_iter().find(|p| p.uuid == uuid).ok_or("percorso non trovato")?;
    let mut c = campi_percorso(ar, &p)?;
    c.push(("modificabile", if modificabile(ar, trasferta)? { "1" } else { "0" }.into()));
    Ok(modulo(&c))
}

fn percorso_da_campi(a: &[(String, String)]) -> Result<Percorso, String> {
    let giorno = Data::parse(&campo(a, "data")).ok_or("data non valida (gg/mm/aaaa)")?;
    let mut p = Percorso::nuovo(&campo(a, "trasferta"), giorno);
    p.uuid = campo(a, "uuid");
    p.partenza = campo(a, "partenza").trim().to_string();
    p.arrivo = campo(a, "arrivo").trim().to_string();
    let km = campo(a, "km");
    p.km = if km.trim().is_empty() { 0 } else { km.trim().parse().map_err(|_| "km: scrivi un numero intero".to_string())? };
    p.andata_ritorno = campo(a, "ar") == "1";
    p.veicolo = campo(a, "auto");
    p.motivo = campo(a, "motivo");
    p.km_suggeriti = campo(a, "suggeriti").trim().parse().unwrap_or(0);
    Ok(p)
}

/// Importo del percorso in modifica (per il riquadro in fondo alla scheda).
fn importo(ar: &Archivio, p: &Percorso) -> Result<String, String> {
    let r = ar.importo_percorso(p)?;
    Ok(modulo(&[
        ("km_totali", p.km_totali().to_string()),
        ("tariffa", r.as_ref().map(|(_, t, _)| tariffa_testo(t.euro_km_10000)).unwrap_or_default()),
        ("euro", r.map(|(c, _, _)| euro(c)).unwrap_or_else(|| "—".into())),
    ]))
}

fn salva(ar: &Archivio, a: &[(String, String)]) -> Result<String, String> {
    let mut p = percorso_da_campi(a)?;
    if !modificabile(ar, &p.trasferta)? {
        return Err("nota spese già inviata o trasferta chiusa: il percorso non si può modificare".into());
    }
    if p.giorno > oggi() {
        return Err("un percorso non può essere nel futuro".into());
    }
    let t = ar.trasferta(&p.trasferta)?.ok_or("trasferta non trovata")?;
    if p.giorno < t.partenza || t.ritorno.is_some_and(|r| p.giorno > r) {
        return Err("la data è fuori dalla trasferta".into());
    }
    ar.salva_percorso(&mut p)?;
    Ok(modulo(&[("uuid", p.uuid)]))
}

fn elimina(ar: &Archivio, uuid: &str, trasferta: &str) -> Result<String, String> {
    if !modificabile(ar, trasferta)? {
        return Err("nota spese già inviata: il percorso non si può cancellare".into());
    }
    ar.elimina_percorso(uuid)?;
    Ok(String::new())
}

#[cfg(test)]
mod prove {
    use super::*;
    use notespese_core::modelli::{Commessa, TariffaKm, Trasferta};

    fn coppie(t: &str) -> Vec<(String, String)> {
        notespese_core::invio::campi_modulo(t)
    }

    #[test]
    fn percorso_con_la_mia_auto() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let mut moglie = Veicolo { descrizione: "FIAT PANDA 1.0".into(), targa: "XY111ZZ".into(), tag: "Moglie".into(), ..Default::default() };
        a.salva_veicolo(&mut moglie).unwrap();
        let mut mia = Veicolo { descrizione: "MAZDA CX-3 2.0".into(), targa: "AB123CD".into(), tag: "Mia".into(), ..Default::default() };
        a.salva_veicolo(&mut mia).unwrap();
        a.salva_tariffa(&TariffaKm { veicolo: mia.uuid.clone(), anno: oggi().anno, euro_km_10000: 4637, fonte: "aci".into() }).unwrap();
        let mut c = Commessa { numero: "25-114".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, &a.utente().unwrap().unwrap().uuid, oggi().piu_giorni(-2), "IT");
        a.salva_trasferta(&mut t).unwrap();

        let n = coppie(&esegui(&a, "nuovo_percorso", &[("trasferta".into(), t.uuid.clone())]).unwrap().unwrap());
        assert_eq!(campo(&n, "auto"), mia.uuid, "si propone l'auto «Mia»");
        assert_eq!(campo(&n, "tariffa"), "0,4637");

        let mut f = n.clone();
        for (k, v) in [("partenza", "Triuggio, via Kennedy"), ("arrivo", "Aeroporto di Malpensa"), ("km", "61"), ("ar", "1"), ("motivo", "volo")] {
            f.retain(|(x, _)| x != k);
            f.push((k.into(), v.into()));
        }
        let imp = coppie(&esegui(&a, "importo_percorso", &f).unwrap().unwrap());
        assert_eq!(campo(&imp, "km_totali"), "122");
        assert_eq!(campo(&imp, "euro"), "56,57 €");
        let u = campo(&coppie(&esegui(&a, "salva_percorso", &f).unwrap().unwrap()), "uuid");

        let el = esegui(&a, "percorsi", &[("trasferta".into(), t.uuid.clone())]).unwrap().unwrap();
        let righe: Vec<_> = el.lines().collect();
        assert_eq!(righe.len(), 2);
        assert_eq!(campo(&coppie(righe[1]), "euro"), "56,57 €");
        let p = coppie(&esegui(&a, "percorso", &[("uuid".into(), u.clone()), ("trasferta".into(), t.uuid.clone())]).unwrap().unwrap());
        assert_eq!(campo(&p, "ar"), "1");
        // il totale della trasferta comprende il rimborso chilometrico
        assert_eq!(a.totali_spese(&t.uuid).unwrap().0, 5657);
        esegui(&a, "elimina_percorso", &[("uuid".into(), u), ("trasferta".into(), t.uuid.clone())]).unwrap().unwrap();
        assert!(a.percorsi(&t.uuid).unwrap().is_empty());
    }
}
