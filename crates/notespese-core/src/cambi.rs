//! Cambi di riferimento: quanti **euro per un'unità** di valuta, giorno per
//! giorno, per proporre il cambio delle spese in valuta.
//!
//! Da dove vengono (quando c'è internet, scaricati in sottofondo):
//! * **BCE** (Banca centrale europea): le valute principali, ultimi 90 giorni;
//! * **Banca nazionale della Bielorussia**: il rublo bielorusso (BYN);
//! * **Banca centrale russa**: il rublo russo (RUB), che la BCE non pubblica.
//!
//! Senza internet resta un elenco di cambi **indicativi** scritto nel
//! programma, da controllare. Per le spese con la carta aziendale il cambio
//! vero arriverà dall'estratto conto della banca.

use crate::data::Data;

/// Un cambio: valuta, giorno, euro per un'unità, fonte.
#[derive(Debug, Clone, PartialEq)]
pub struct Cambio {
    pub valuta: String,
    pub giorno: Data,
    pub euro: f64,
    pub fonte: &'static str,
}

/// Cambi indicativi (euro per un'unità), quando non ci sono quelli scaricati.
/// Valori di metà 2026: servono solo a non lasciare il campo vuoto.
pub const INDICATIVI: &[(&str, f64)] = &[
    ("GBP", 1.17),
    ("USD", 0.88),
    ("CHF", 1.06),
    ("JPY", 0.0060),
    ("CNY", 0.122),
    ("INR", 0.0103),
    ("RUB", 0.0110),
    ("BYN", 0.27),
    ("KZT", 0.0017),
    ("SAR", 0.235),
    ("AED", 0.24),
    ("QAR", 0.242),
    ("PLN", 0.235),
    ("CZK", 0.040),
    ("HUF", 0.0025),
    ("RON", 0.20),
    ("SEK", 0.091),
    ("NOK", 0.086),
    ("DKK", 0.134),
    ("TRY", 0.022),
    ("BRL", 0.16),
    ("MXN", 0.047),
    ("CAD", 0.64),
    ("AUD", 0.57),
    ("KRW", 0.00064),
    ("EGP", 0.018),
];

/// Cambio indicativo scritto nel programma.
pub fn indicativo(valuta: &str) -> Option<f64> {
    INDICATIVI.iter().find(|(v, _)| v.eq_ignore_ascii_case(valuta)).map(|(_, c)| *c)
}

fn attributo<'a>(t: &'a str, nome: &str) -> Option<&'a str> {
    let k = format!("{nome}=\"");
    let i = t.find(&k)? + k.len();
    let j = t[i..].find('"')?;
    Some(&t[i..i + j])
}

/// File dei cambi della BCE (`eurofxref-hist-90d.xml` o `eurofxref-daily.xml`):
/// `<Cube time="2026-12-04"><Cube currency="USD" rate="1.0789"/>…`.
/// La BCE dà le unità per un euro: qui si gira (euro per un'unità).
pub fn bce(xml: &str) -> Vec<Cambio> {
    let mut out = Vec::new();
    for giorno in xml.split("<Cube time=\"").skip(1) {
        let Some(d) = giorno.get(..10).and_then(Data::parse) else { continue };
        for c in giorno.split("<Cube currency=").skip(1) {
            let t = format!("currency={c}");
            let (Some(v), Some(r)) = (attributo(&t, "currency"), attributo(&t, "rate")) else { continue };
            if let Ok(r) = r.parse::<f64>() {
                if r > 0.0 {
                    out.push(Cambio { valuta: v.to_string(), giorno: d, euro: 1.0 / r, fonte: "BCE" });
                }
            }
        }
    }
    out
}

/// Risposta della Banca nazionale della Bielorussia per l'euro
/// (`api.nbrb.by/exrates/rates/EUR?parammode=2`):
/// `{"Date":"2026-12-05T00:00:00","Cur_Abbreviation":"EUR","Cur_Scale":1,"Cur_OfficialRate":3.4567}`.
pub fn nbrb(json: &str) -> Option<Cambio> {
    let campo = |k: &str| -> Option<&str> {
        let i = json.find(&format!("\"{k}\""))? + k.len() + 2;
        let r = json[i..].trim_start().strip_prefix(':')?.trim_start();
        let r = r.strip_prefix('"').unwrap_or(r);
        Some(r[..r.find(['"', ',', '}'])?].trim())
    };
    if campo("Cur_Abbreviation")? != "EUR" {
        return None;
    }
    let giorno = Data::parse(campo("Date")?.get(..10)?)?;
    let scala: f64 = campo("Cur_Scale")?.parse().ok()?;
    let byn: f64 = campo("Cur_OfficialRate")?.parse().ok()?;
    (byn > 0.0).then(|| Cambio { valuta: "BYN".into(), giorno, euro: scala / byn, fonte: "Banca nazionale della Bielorussia" })
}

/// File della Banca centrale russa (`cbr.ru/scripts/XML_daily.asp`):
/// `<ValCurs Date="05.12.2026">…<CharCode>EUR</CharCode><Nominal>1</Nominal>…<Value>98,1234</Value>`.
pub fn cbr(xml: &str) -> Option<Cambio> {
    let giorno = attributo(xml, "Date").and_then(|d| {
        let p: Vec<u32> = d.split('.').filter_map(|x| x.parse().ok()).collect();
        (p.len() == 3).then(|| Data::new(p[2] as i32, p[1], p[0])).flatten()
    })?;
    let eur = xml.split("<Valute").find(|v| v.contains("<CharCode>EUR</CharCode>"))?;
    let tag = |n: &str| -> Option<f64> {
        let a = format!("<{n}>");
        let i = eur.find(&a)? + a.len();
        let j = eur[i..].find('<')?;
        eur[i..i + j].trim().replace(',', ".").parse().ok()
    };
    let (nominale, valore) = (tag("Nominal")?, tag("Value")?);
    // valore = rubli per `nominale` euro
    (valore > 0.0).then(|| Cambio { valuta: "RUB".into(), giorno, euro: nominale / valore, fonte: "Banca centrale russa" })
}

/// Scarica un indirizzo con `curl` (c'è in Windows 10 e 11). Senza internet
/// dà errore dopo qualche secondo.
pub fn scarica(url: &str) -> Result<String, String> {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c
        .args(["-s", "-L", "--max-time", "20", "-A", "NoteSpeseFIS", url])
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!("{url}: non raggiungibile"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Indirizzi da cui si scaricano i cambi di oggi (BCE e banche centrali).
pub const URL_TUTTI: [&str; 3] = [
    "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist-90d.xml",
    "https://api.nbrb.by/exrates/rates/EUR?parammode=2",
    "https://www.cbr.ru/scripts/XML_daily.asp",
];

/// Indirizzo del cambio ufficiale di un giorno preciso, per le valute che la
/// BCE non ha (rublo bielorusso e russo: le banche centrali danno anche i
/// giorni passati). `None` per le altre valute.
pub fn url_giorno(valuta: &str, giorno: Data) -> Option<String> {
    match valuta.to_uppercase().as_str() {
        "BYN" => Some(format!(
            "https://api.nbrb.by/exrates/rates/EUR?parammode=2&ondate={:04}-{:02}-{:02}",
            giorno.anno, giorno.mese, giorno.giorno
        )),
        "RUB" => Some(format!(
            "https://www.cbr.ru/scripts/XML_daily.asp?date_req={:02}/{:02}/{:04}",
            giorno.giorno, giorno.mese, giorno.anno
        )),
        _ => None,
    }
}

/// Cambi contenuti nella risposta di uno degli indirizzi qui sopra (lo stesso
/// per il PC, che scarica con `curl`, e per il telefono, che scarica da sé).
pub fn leggi_risposta(url: &str, testo: &str) -> Vec<Cambio> {
    if url.contains("ecb.europa.eu") {
        bce(testo)
    } else if url.contains("nbrb.by") {
        nbrb(testo).into_iter().collect()
    } else if url.contains("cbr.ru") {
        cbr(testo).into_iter().collect()
    } else {
        Vec::new()
    }
}

/// Cambio ufficiale di un giorno preciso (BYN e RUB), scaricato.
pub fn scarica_giorno(valuta: &str, giorno: Data) -> Option<Cambio> {
    let url = url_giorno(valuta, giorno)?;
    let t = scarica(&url).ok()?;
    leggi_risposta(&url, &t).into_iter().next()
}

/// Scarica i cambi da tutte le fonti (quelle che rispondono).
pub fn scarica_tutti() -> (Vec<Cambio>, Vec<String>) {
    let mut cambi = Vec::new();
    let mut errori = Vec::new();
    for url in URL_TUTTI {
        match scarica(url) {
            Ok(t) => cambi.extend(leggi_risposta(url, &t)),
            Err(e) => errori.push(e),
        }
    }
    (cambi, errori)
}

/// Il cambio proposto non è del giorno della spesa (o è indicativo) e la
/// banca centrale dà anche i giorni passati: indirizzo da cui chiederlo.
/// Stessa regola per PC e telefono.
pub fn da_chiedere(valuta: &str, giorno: Data, origine: Option<&crate::db::OrigineCambio>) -> Option<String> {
    use crate::db::OrigineCambio;
    let altro_giorno = match origine {
        Some(OrigineCambio::Riferimento { giorno: g, .. }) => *g != giorno,
        // senza cambio ufficiale (ultimo usato, indicativo): lo si scarica
        Some(OrigineCambio::Indicativo) | Some(OrigineCambio::UltimoUsato) | None => true,
    };
    if altro_giorno { url_giorno(valuta, giorno) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formati() {
        let x = r#"<gesmes:Envelope><Cube><Cube time="2026-12-04"><Cube currency="USD" rate="1.0800"/><Cube currency="GBP" rate="0.8500"/></Cube><Cube time="2026-12-03"><Cube currency="USD" rate="1.0700"/></Cube></Cube></gesmes:Envelope>"#;
        let c = bce(x);
        assert_eq!(c.len(), 3);
        assert_eq!(c[1].valuta, "GBP");
        assert_eq!(c[1].giorno, Data::new(2026, 12, 4).unwrap());
        assert!((c[1].euro - 1.0 / 0.85).abs() < 1e-9);

        let j = r#"{"Cur_ID":451,"Date":"2026-12-05T00:00:00","Cur_Abbreviation":"EUR","Cur_Scale":1,"Cur_Name":"Евро","Cur_OfficialRate":3.4567}"#;
        let c = nbrb(j).unwrap();
        assert_eq!((c.valuta.as_str(), c.giorno), ("BYN", Data::new(2026, 12, 5).unwrap()));
        assert!((c.euro - 1.0 / 3.4567).abs() < 1e-9);

        let r = r#"<?xml version="1.0" encoding="windows-1251"?><ValCurs Date="05.12.2026" name="Foreign Currency Market"><Valute ID="R01235"><NumCode>840</NumCode><CharCode>USD</CharCode><Nominal>1</Nominal><Value>90,1000</Value></Valute><Valute ID="R01239"><NumCode>978</NumCode><CharCode>EUR</CharCode><Nominal>1</Nominal><Value>98,0000</Value></Valute></ValCurs>"#;
        let c = cbr(r).unwrap();
        assert_eq!((c.valuta.as_str(), c.giorno), ("RUB", Data::new(2026, 12, 5).unwrap()));
        assert!((c.euro - 1.0 / 98.0).abs() < 1e-9);
        assert_eq!(indicativo("byn"), Some(0.27));
    }
}
