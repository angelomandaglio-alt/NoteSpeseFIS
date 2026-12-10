//! **Rimborsi** e **Impostazioni** dell'app del telefono.
//!
//! * Rimborsi: le note inviate con il loro stato; «Ricevuto» si segna anche
//!   sul PC (tabella sincronizzata `verifiche_rimborso`).
//! * Impostazioni: persona e server (dall'attivazione), la mia auto e le
//!   carte aziendali (dal PC), indirizzi email e contatti WhatsApp per
//!   mandare il PDF (solo su questo telefono).

use notespese_core::data::{oggi, Data};
use notespese_core::db::Archivio;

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
    let intero = (c.abs() / 100).to_string();
    let mut g = String::new();
    for (i, ch) in intero.chars().enumerate() {
        if i > 0 && (intero.len() - i) % 3 == 0 {
            g.push('.');
        }
        g.push(ch);
    }
    format!("{}{g},{:02} €", if c < 0 { "-" } else { "" }, c.abs() % 100)
}

const EMAIL: &str = "telefono.email";
const WHATSAPP: &str = "telefono.whatsapp";

fn elenco(ar: &Archivio, chiave: &str) -> Result<Vec<String>, String> {
    Ok(ar.impostazione(chiave)?.unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).map(String::from).collect())
}

/// Esegue un comando di qui; `None` se il comando non è di qui.
pub fn esegui(ar: &Archivio, comando: &str, a: &[(String, String)]) -> Option<Result<String, String>> {
    let r = match comando {
        "rimborsi" => rimborsi(ar),
        "ricevuto" => {
            let giorno = (campo(a, "si") == "1").then(oggi);
            ar.segna_verificata(&campo(a, "trasferta"), giorno).map(|_| String::new())
        }
        "impostazioni" => impostazioni(ar),
        "imposta_server" => ar.imposta_server_url(&campo(a, "server")).map(|_| String::new()),
        "email_aggiungi" => aggiungi_email(ar, &campo(a, "email")),
        "whatsapp_aggiungi" => aggiungi_whatsapp(ar, &campo(a, "nome"), &campo(a, "numero")),
        "togli" => togli(ar, &campo(a, "tipo"), &campo(a, "valore")),
        // festivi aziendali (patrono…), come Impostazioni › Festivi aziendali sul PC
        "festivo_aggiungi" => {
            let n = |k: &str| campo(a, k).trim().parse::<i64>().ok();
            match (n("giorno"), n("mese")) {
                (Some(g), Some(m)) => ar
                    .nuovo_festivo(&notespese_core::calendario::FestivoAggiunto {
                        mese: m as u32,
                        giorno: g as u32,
                        anno: if campo(a, "ogni_anno") == "1" { None } else { n("anno").map(|x| x as i32) },
                        descrizione: campo(a, "descrizione"),
                    })
                    .map(|_| String::new()),
                _ => Err("scegli il giorno".into()),
            }
        }
        "festivo_togli" => ar.elimina_festivo(&campo(a, "uuid")).map(|_| String::new()),
        _ => return None,
    };
    Some(r)
}

/// Prima riga: in attesa, da verificare, ricevuti; poi una nota per riga.
fn rimborsi(ar: &Archivio) -> Result<String, String> {
    let commesse = ar.commesse(true)?;
    let trasferte = ar.tutte_le_trasferte(true)?;
    let note = ar.note_inviate()?;
    let (mut attesa, mut verificare, mut ricevuti) = (0, 0, 0);
    let mut righe = Vec::new();
    for n in &note {
        let rimborsata = n.stato == "Rimborsata";
        match (rimborsata, n.verificata.is_some()) {
            (true, true) => ricevuti += n.rimborso,
            (true, false) => verificare += n.rimborso,
            _ if n.stato != "Respinta" => attesa += n.rimborso,
            _ => {}
        }
        let luogo = trasferte
            .iter()
            .find(|(t, _)| t.uuid == n.trasferta)
            .and_then(|(t, _)| commesse.iter().find(|c| c.uuid == t.commessa))
            .map(|c| c.luogo.clone())
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| n.paese.clone());
        let periodo = match n.ritorno {
            Some(r) => format!("{} – {}", n.partenza.formato_it(), r.formato_it()),
            None => format!("dal {}", n.partenza.formato_it()),
        };
        let inviata = n.inviata.get(..10).and_then(Data::parse).map(|d| d.formato_it()).unwrap_or_else(|| n.inviata.clone());
        righe.push(modulo(&[
            ("trasferta", n.trasferta.clone()),
            ("nome", format!("{} - {}", n.commessa, luogo)),
            ("periodo", periodo),
            ("inviata", inviata),
            ("stato", n.stato.clone()),
            ("motivo", n.motivo.clone()),
            // tutto con la carta aziendale: niente da rimborsare
            ("importo", if n.rimborso == 0 { "nulla da rimborsare".into() } else { euro(n.rimborso) }),
            ("zero", if n.rimborso == 0 { "1" } else { "0" }.into()),
            ("verificabile", if rimborsata { "1" } else { "0" }.into()),
            ("ricevuto", n.verificata.map(|d| d.formato_it()).unwrap_or_default()),
        ]));
    }
    let mut out = vec![modulo(&[("attesa", euro(attesa)), ("verificare", euro(verificare)), ("ricevuti", euro(ricevuti))])];
    out.extend(righe);
    Ok(out.join("\n"))
}

/// Prima riga: persona, server, auto; poi carte, email, contatti (una per riga).
fn impostazioni(ar: &Archivio) -> Result<String, String> {
    let u = ar.utente()?;
    let auto = ar.veicoli()?;
    let mia = auto.iter().find(|v| v.tag.trim().eq_ignore_ascii_case("mia")).or(auto.first());
    let (auto_nome, auto_tariffa, auto_nota) = match mia {
        Some(v) => {
            let t = ar.tariffa_per(&v.uuid, oggi().anno)?;
            let tariffa = t.as_ref().map(|(t, _)| format!("{},{:04}", t.euro_km_10000 / 10_000, t.euro_km_10000 % 10_000)).unwrap_or_default();
            let mut nota = String::new();
            if v.equivalente() {
                nota = format!("modello equivalente {}", v.modello_aci);
            }
            if t.is_none() {
                nota = "manca la tariffa: si mette sul PC".into();
            }
            (v.nome(), tariffa, nota)
        }
        None => (String::new(), String::new(), String::new()),
    };
    let mut righe = vec![modulo(&[
        ("persona", u.map(|u| u.nome).unwrap_or_default()),
        ("server", ar.server_url()?),
        ("dispositivo", ar.dispositivo.clone()),
        ("auto", auto_nome),
        ("tariffa", auto_tariffa),
        ("nota_auto", auto_nota),
        ("altre_auto", auto.len().saturating_sub(1).to_string()),
    ])];
    for c in ar.carte()? {
        righe.push(modulo(&[("tipo", "carta".into()), ("valore", c.ultime4), ("nome", c.intestatario)]));
    }
    const MESI: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
    for (uuid, f) in ar.festivi_aggiunti()? {
        let mese = MESI.get((f.mese as usize).wrapping_sub(1)).copied().unwrap_or("?");
        let quando = match f.anno {
            Some(a) => format!("{} {mese} {a}", f.giorno),
            None => format!("{} {mese} · ogni anno", f.giorno),
        };
        righe.push(modulo(&[("tipo", "festivo".into()), ("valore", uuid), ("nome", f.descrizione), ("quando", quando)]));
    }
    for e in elenco(ar, EMAIL)? {
        righe.push(modulo(&[("tipo", "email".into()), ("valore", e.clone()), ("nome", e)]));
    }
    for w in elenco(ar, WHATSAPP)? {
        let (nome, numero) = w.split_once('\t').unwrap_or(("", &w));
        righe.push(modulo(&[("tipo", "whatsapp".into()), ("valore", w.clone()), ("nome", nome.into()), ("numero", numero.into())]));
    }
    Ok(righe.join("\n"))
}

fn aggiungi_email(ar: &Archivio, email: &str) -> Result<String, String> {
    let e = email.trim().to_lowercase();
    let ok = e.split_once('@').is_some_and(|(n, d)| !n.is_empty() && d.contains('.') && !d.starts_with('.') && !e.contains(' '));
    if !ok {
        return Err("indirizzo email non valido (es. nome@azienda.it)".into());
    }
    let mut v = elenco(ar, EMAIL)?;
    if v.contains(&e) {
        return Err("indirizzo già presente".into());
    }
    v.push(e);
    ar.imposta(EMAIL, &v.join("\n"))?;
    Ok(String::new())
}

fn aggiungi_whatsapp(ar: &Archivio, nome: &str, numero: &str) -> Result<String, String> {
    let cifre: String = numero.chars().filter(|c| c.is_ascii_digit()).collect();
    if cifre.len() < 8 {
        return Err("numero non valido: scrivilo con il prefisso (es. +39 333 1234567)".into());
    }
    let numero = format!("+{}", if numero.trim().starts_with('+') { cifre } else if cifre.starts_with("00") { cifre[2..].to_string() } else { format!("39{cifre}") });
    let nome = if nome.trim().is_empty() { numero.clone() } else { nome.trim().to_string() };
    let mut v = elenco(ar, WHATSAPP)?;
    if v.iter().any(|w| w.ends_with(&format!("\t{numero}"))) {
        return Err("numero già presente".into());
    }
    v.push(format!("{nome}\t{numero}"));
    ar.imposta(WHATSAPP, &v.join("\n"))?;
    Ok(String::new())
}

fn togli(ar: &Archivio, tipo: &str, valore: &str) -> Result<String, String> {
    let chiave = match tipo {
        "email" => EMAIL,
        "whatsapp" => WHATSAPP,
        _ => return Err("si tolgono solo indirizzi email e contatti WhatsApp: le carte sul PC".into()),
    };
    let v: Vec<String> = elenco(ar, chiave)?.into_iter().filter(|x| x != valore).collect();
    ar.imposta(chiave, &v.join("\n"))?;
    Ok(String::new())
}

#[cfg(test)]
mod prove {
    use super::*;
    use notespese_core::invio::{campi_modulo, StatoNota};
    use notespese_core::modelli::{Commessa, Pagamento, Spesa, Trasferta};

    #[test]
    fn rimborsi_e_impostazioni() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let mut c = Commessa { numero: "25-114".into(), luogo: "Chester".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, &a.utente().unwrap().unwrap().uuid, oggi().piu_giorni(-5), "GB");
        a.salva_trasferta(&mut t).unwrap();
        let cat = a.voci(notespese_core::modelli::Elenco::Categorie).unwrap()[0].uuid.clone();
        let mut s = Spesa::nuova(&t.uuid, oggi().piu_giorni(-4));
        s.esercente = "Taxi".into();
        s.categoria = cat;
        s.importo = 40_000;
        s.valuta = "EUR".into();
        s.pagamento = Pagamento::FinanzePrivate;
        a.salva_spesa(&mut s).unwrap();
        a.segna_inviata(&t.uuid).unwrap();
        a.applica_stati_server(&[StatoNota { trasferta: t.uuid.clone(), stato: "Rimborsata".into(), motivo: String::new(), quando: "2026-12-09T10:00:00Z".into() }]).unwrap();

        let r = rimborsi(&a).unwrap();
        let tot = campi_modulo(r.lines().next().unwrap());
        assert_eq!(campo(&tot, "verificare"), "40,00 €", "{r}");
        let riga = campi_modulo(r.lines().nth(1).unwrap());
        assert_eq!(campo(&riga, "nome"), "25-114 - Chester");
        assert_eq!(campo(&riga, "verificabile"), "1");

        // «Ricevuto»: va nella tabella sincronizzata
        esegui(&a, "ricevuto", &[("trasferta".into(), t.uuid.clone()), ("si".into(), "1".into())]).unwrap().unwrap();
        let tot = campi_modulo(rimborsi(&a).unwrap().lines().next().unwrap());
        assert_eq!(campo(&tot, "ricevuti"), "40,00 €");
        assert!(a.record_da_inviare().unwrap().0.iter().any(|r| r.tabella == "verifiche_rimborso"));

        // impostazioni: email e contatti
        assert!(esegui(&a, "email_aggiungi", &[("email".into(), "sbagliata".into())]).unwrap().is_err());
        esegui(&a, "email_aggiungi", &[("email".into(), "Ufficio@FIS.it".into())]).unwrap().unwrap();
        esegui(&a, "whatsapp_aggiungi", &[("nome".into(), "Amministrazione".into()), ("numero".into(), "333 123 4567".into())]).unwrap().unwrap();
        let i = impostazioni(&a).unwrap();
        assert!(i.contains("ufficio%40fis.it") || i.contains("ufficio@fis.it"), "{i}");
        assert!(i.contains("%2B393331234567") || i.contains("+393331234567"), "{i}");
        esegui(&a, "togli", &[("tipo".into(), "email".into()), ("valore".into(), "ufficio@fis.it".into())]).unwrap().unwrap();
        assert!(!impostazioni(&a).unwrap().contains("fis.it"));

        // festivi aziendali: il patrono ogni anno, sincronizzato col PC
        let f = |v: &[(&str, &str)]| v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect::<Vec<_>>();
        esegui(&a, "festivo_aggiungi", &f(&[("giorno", "7"), ("mese", "12"), ("ogni_anno", "1"), ("descrizione", "Sant'Ambrogio")])).unwrap().unwrap();
        assert!(esegui(&a, "festivo_aggiungi", &f(&[("giorno", "7"), ("mese", "12"), ("ogni_anno", "1"), ("descrizione", "doppio")])).unwrap().is_err());
        let i = impostazioni(&a).unwrap();
        assert!(i.contains("ogni%20anno") || i.contains("ogni+anno"), "{i}");
        assert!(a.record_da_inviare().unwrap().0.iter().any(|r| r.tabella == "festivi"));
        let uuid = a.festivi_aggiunti().unwrap()[0].0.clone();
        esegui(&a, "festivo_togli", &f(&[("uuid", &uuid)])).unwrap().unwrap();
        assert!(a.festivi_aggiunti().unwrap().is_empty());
    }
}
