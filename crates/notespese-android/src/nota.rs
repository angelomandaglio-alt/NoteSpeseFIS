//! **Nota spese** dal telefono: riepilogo (per categoria e per pagamento),
//! PDF uguale a quello del PC, invio al server. L'invio vero e proprio
//! (rete) lo fa `lib.rs` senza tenere il lucchetto dell'archivio.

use notespese_core::db::Archivio;
use notespese_core::modelli::{Elenco, Pagamento, StatoTrasferta};

fn enc(t: &str) -> String {
    notespese_core::invio::codifica_url(t)
}

fn campo(a: &[(String, String)], k: &str) -> String {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default()
}

fn modulo(campi: &[(&str, String)]) -> String {
    campi.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
}

fn euro(c: i64) -> String {
    let segno = if c < 0 { "-" } else { "" };
    let c = c.abs();
    let intero = (c / 100).to_string();
    let mut g = String::new();
    for (i, ch) in intero.chars().enumerate() {
        if i > 0 && (intero.len() - i) % 3 == 0 {
            g.push('.');
        }
        g.push(ch);
    }
    format!("{segno}{g},{:02} €", c % 100)
}

/// Si può inviare? (`None` = sì, altrimenti il perché no).
pub fn perche_non_inviabile(ar: &Archivio, trasferta: &str) -> Result<Option<String>, String> {
    let t = ar.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
    if ar.spese(trasferta)?.is_empty() && ar.percorsi(trasferta)?.is_empty() {
        return Ok(Some("nessuna spesa né percorso: non c'è niente da inviare".into()));
    }
    if let Some(s) = ar.stato_server(trasferta)? {
        if s.stato != "Respinta" && !s.stato.is_empty() {
            return Ok(Some(format!("già inviata (stato: {}): si invia di nuovo solo se viene respinta", s.stato)));
        }
    }
    if t.stato == StatoTrasferta::Chiusa {
        return Ok(Some("trasferta chiusa".into()));
    }
    Ok(None)
}

/// Esegue un comando della nota; `None` se il comando non è di qui.
pub fn esegui(ar: &Archivio, comando: &str, a: &[(String, String)]) -> Option<Result<String, String>> {
    let r = match comando {
        "nota" => riepilogo(ar, &campo(a, "trasferta")),
        "pdf_nota" => pdf(ar, &campo(a, "trasferta"), &campo(a, "cartella")),
        _ => return None,
    };
    Some(r)
}

/// Prima riga: totali e stato; poi una riga per categoria.
fn riepilogo(ar: &Archivio, trasferta: &str) -> Result<String, String> {
    let categorie = ar.voci(Elenco::Categorie)?;
    let spese = ar.spese(trasferta)?;
    let mut per_cat: Vec<(String, i64)> = Vec::new();
    let mut carta = 0;
    for s in &spese {
        let nome = categorie.iter().find(|v| v.uuid == s.categoria).map(|v| v.nome.clone()).unwrap_or_else(|| "Altro".into());
        let c = s.euro_centesimi();
        match per_cat.iter_mut().find(|(n, _)| *n == nome) {
            Some(x) => x.1 += c,
            None => per_cat.push((nome, c)),
        }
        if s.pagamento == Pagamento::CartaAziendale {
            carta += c;
        }
    }
    let mut km = 0;
    for p in ar.percorsi(trasferta)? {
        km += ar.importo_percorso(&p)?.map(|(c, _, _)| c).unwrap_or(0);
    }
    if km > 0 {
        per_cat.push(("Rimborso chilometrico".into(), km));
    }
    let (privato, aziendale) = ar.totali_spese(trasferta)?;
    let stato = ar.stato_server(trasferta)?;
    let blocco = perche_non_inviabile(ar, trasferta)?;
    let foto = ar.conta_giustificativi(trasferta)?;
    let senza_foto = spese.iter().filter(|s| foto.get(&s.uuid).copied().unwrap_or(0) == 0).count();
    let mut righe = vec![modulo(&[
        ("totale", euro(privato + aziendale)),
        ("carta", euro(carta)),
        ("mie", euro(privato)),
        ("spese", spese.len().to_string()),
        ("senza_foto", senza_foto.to_string()),
        ("stato", stato.as_ref().map(|s| s.stato.clone()).unwrap_or_default()),
        ("motivo", stato.map(|s| s.motivo).unwrap_or_default()),
        ("inviabile", if blocco.is_none() { "1" } else { "0" }.into()),
        ("perche", blocco.unwrap_or_default()),
        ("server", ar.server_url()?),
    ])];
    for (n, c) in per_cat {
        righe.push(modulo(&[("categoria", n), ("euro", euro(c))]));
    }
    Ok(righe.join("\n"))
}

/// Il PDF della nota spese (uguale a quello del PC) nella cartella data.
fn pdf(ar: &Archivio, trasferta: &str, cartella: &str) -> Result<String, String> {
    let dati = notespese_core::documenti::nota_spese(ar, trasferta)?;
    let nome = notespese_core::documenti::nome_file_nota_spese(ar, trasferta);
    let dir = std::path::PathBuf::from(cartella);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(&nome);
    std::fs::write(&file, dati).map_err(|e| format!("PDF non scritto: {e}"))?;
    Ok(modulo(&[("file", file.to_string_lossy().to_string()), ("nome", nome)]))
}

#[cfg(test)]
mod prove {
    use super::*;
    use notespese_core::data::oggi;
    use notespese_core::modelli::{Commessa, Spesa, Trasferta};

    #[test]
    fn riepilogo_e_pdf() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let mut c = Commessa { numero: "25-114".into(), luogo: "Chester".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, &a.utente().unwrap().unwrap().uuid, oggi().piu_giorni(-2), "IT");
        a.salva_trasferta(&mut t).unwrap();
        let campi = |t: &str| notespese_core::invio::campi_modulo(t);
        let r = riepilogo(&a, &t.uuid).unwrap();
        assert_eq!(campo(&campi(r.lines().next().unwrap()), "inviabile"), "0");

        let cat = a.voci(Elenco::Categorie).unwrap()[0].clone();
        let mut s = Spesa::nuova(&t.uuid, oggi());
        s.esercente = "Bar Centrale".into();
        s.categoria = cat.uuid.clone();
        s.importo = 12_500;
        s.valuta = "EUR".into();
        s.pagamento = Pagamento::FinanzePrivate;
        a.salva_spesa(&mut s).unwrap();
        let r = riepilogo(&a, &t.uuid).unwrap();
        let prima = campi(r.lines().next().unwrap());
        assert_eq!(campo(&prima, "inviabile"), "1", "{prima:?}");
        assert_eq!(campo(&prima, "mie"), "12,50 €");
        assert_eq!(campo(&prima, "senza_foto"), "1");
        assert!(r.lines().nth(1).unwrap().contains("12%2C50") || r.lines().nth(1).unwrap().contains("12,50"));

        let dir = std::env::temp_dir().join(format!("nota-prova-{}", std::process::id()));
        let p = campi(&pdf(&a, &t.uuid, &dir.to_string_lossy()).unwrap());
        let dati = std::fs::read(campo(&p, "file")).unwrap();
        assert!(dati.starts_with(b"%PDF"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
