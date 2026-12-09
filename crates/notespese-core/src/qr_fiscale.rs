//! Dati fiscali nei codici QR degli scontrini.
//!
//! Ogni paese ha il suo formato. Quelli riconosciuti:
//!
//! | Paese            | Formato                                                        |
//! |------------------|----------------------------------------------------------------|
//! | Russia           | `t=20261130T1442&s=69.08&fn=…&i=…&fp=…&n=1` (ФНС)             |
//! | Arabia Saudita   | ZATCA: TLV in base64 (esercente, partita IVA, data, totale, IVA) |
//! | India            | fattura elettronica GST: JWT firmato con i dati in JSON        |
//! | India            | pagamento UPI: `upi://pay?pn=…&am=…&cu=INR`                    |
//! | Portogallo       | ATCUD: `A:NIF*…*F:20261130*…*O:12.30`                          |
//! | Spagna           | VeriFactu / TicketBAI: link con `fecha` e `importe`            |
//! | Croazia          | link `porezna.gov.hr` con `datv` e `izn`                       |
//! | Austria          | RKSV: `_R1-AT…_cassa_scontrino_2026-11-30T14:42:00_10,00_…`   |
//! | Messico          | CFDI: link SAT con `tt` (totale) e `re` (RFC)                  |
//! | altri            | link con parametri come `total`, `amount`, `date`             |
//!
//! Il risultato è sempre una **proposta**: chi compila la spesa la controlla.

use crate::data::Data;
use crate::modelli::Millesimi;

/// Dati letti dal codice QR di uno scontrino.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DatiQr {
    /// Formato riconosciuto (per esempio «Russia – ФНС»).
    pub formato: String,
    /// Codice ISO del paese, se il formato lo dice.
    pub paese: Option<String>,
    pub data: Option<Data>,
    /// Minuti dalla mezzanotte.
    pub ora: Option<u32>,
    pub importo: Option<Millesimi>,
    pub valuta: Option<String>,
    pub esercente: Option<String>,
    pub partita_iva: Option<String>,
    /// IVA compresa nel totale.
    pub iva: Option<Millesimi>,
    /// Categoria proposta (nome della voce), dal testo dello scontrino.
    pub categoria: Option<String>,
    /// Sembra la ricevuta del pagamento con la carta (POS).
    pub ricevuta_carta: bool,
    /// Il totale non è scritto come tale: è ricostruito (da controllare bene).
    pub importo_incerto: bool,
    /// Ultime 4 cifre della carta con cui si è pagato (ricevute del POS).
    pub carta: Option<String>,
}

impl DatiQr {
    /// C'è almeno un dato utile per la spesa?
    pub fn utile(&self) -> bool {
        self.data.is_some() || self.importo.is_some()
    }

    /// Completa i dati mancanti con quelli di un'altra lettura (per esempio
    /// il QR prima, poi il testo dello scontrino).
    pub fn completa(&mut self, altro: &DatiQr) {
        macro_rules! se_manca {
            ($($c:ident),*) => {$(
                if self.$c.is_none() {
                    self.$c = altro.$c.clone();
                }
            )*};
        }
        se_manca!(paese, data, ora, valuta, esercente, partita_iva, iva, categoria, carta);
        if self.importo.is_none() {
            self.importo = altro.importo;
            self.importo_incerto = altro.importo_incerto;
        }
        self.ricevuta_carta |= altro.ricevuta_carta;
    }

    /// Riassunto in una riga: «30/11/2026 14:42 · 69,08 RUB · Russia – ФНС».
    pub fn riassunto(&self) -> String {
        let mut p = Vec::new();
        if let Some(d) = self.data {
            p.push(match self.ora {
                Some(o) => format!("{} {}", d.formato_it(), crate::data::formato_ora(o)),
                None => d.formato_it(),
            });
        }
        if let Some(i) = self.importo {
            let v = self.valuta.clone().unwrap_or_default();
            p.push(format!("{} {v}", crate::modelli::formato_importo(i, if ["JPY", "KRW", "VND", "CLP", "ISK"].contains(&v.as_str()) { 0 } else { 2 })).trim().to_string());
        }
        if let Some(e) = &self.esercente {
            p.push(e.clone());
        }
        p.push(self.formato.clone());
        p.join(" · ")
    }
}

/// Riconosce il formato del testo di un QR e ne estrae i dati.
/// `None` se non è un QR fiscale conosciuto (per esempio un link per pagare).
pub fn interpreta(testo: &str) -> Option<DatiQr> {
    let t = testo.trim();
    russia(t)
        .or_else(|| upi(t))
        .or_else(|| portogallo(t))
        .or_else(|| austria(t))
        .or_else(|| india_gst(t))
        .or_else(|| zatca(t))
        .or_else(|| link(t))
        .filter(DatiQr::utile)
}

// ----------------------------------------------------------------------
// aiuti
// ----------------------------------------------------------------------

/// Parametri `chiave=valore` separati da `&` (dopo l'eventuale `?`).
fn parametri(t: &str) -> Vec<(String, String)> {
    let q = t.split_once('?').map(|(_, q)| q).unwrap_or(t);
    q.split(['&', ';'])
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), decodifica_url(v.trim())))
        .collect()
}

fn decodifica_url(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => o.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        o.push(v);
                        i += 2;
                    }
                    Err(_) => o.push(b'%'),
                }
            }
            c => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).to_string()
}

fn par<'a>(p: &'a [(String, String)], chiavi: &[&str]) -> Option<&'a str> {
    chiavi.iter().find_map(|k| p.iter().find(|(c, _)| c == k).map(|(_, v)| v.as_str()))
}

/// Importo con punto o virgola decimale (anche con migliaia): «1.234,56», «1234.56».
fn importo(s: &str) -> Option<Millesimi> {
    let s: String = s.trim().chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-').collect();
    if s.is_empty() {
        return None;
    }
    // l'ultimo separatore è decimale, tranne «1.234» o «1.234.567» (migliaia)
    let (intera, dec) = match s.rfind(['.', ',']) {
        Some(i) => {
            let dopo = s.len() - i - 1;
            let sep = &s[i..i + 1];
            let prima = &s[..i];
            let migliaia = dopo == 3 && (!prima.contains(['.', ',']) || prima.contains(sep));
            if migliaia {
                (s.as_str(), "")
            } else {
                (prima, &s[i + 1..])
            }
        }
        None => (s.as_str(), ""),
    };
    let intera: String = intera.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect();
    let mut dec = dec.to_string();
    while dec.len() < 3 {
        dec.push('0');
    }
    let v: i64 = intera.parse::<i64>().ok()? * 1000 + dec[..3].parse::<i64>().ok()?;
    (v > 0).then_some(v)
}

/// Data e ora in molti formati: `20261130T1442`, `2026-11-30T14:42:00`,
/// `30/11/2026`, `30-11-2026`, `20261130_1442`, `20261130`.
fn data_ora(s: &str) -> (Option<Data>, Option<u32>) {
    let s = s.trim();
    // 20261130 → 2026 11 30; dopo la data: 1442 → 14 42, 144200 → 14 42 00
    let mut cifre: Vec<u32> = Vec::new();
    for p in s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()) {
        let n = |a: usize, b: usize| p[a..b].parse::<u32>().unwrap_or(u32::MAX);
        match p.len() {
            8 if cifre.is_empty() => cifre.extend([n(0, 4), n(4, 6), n(6, 8)]),
            4 | 6 if cifre.len() >= 3 => {
                cifre.extend([n(0, 2), n(2, 4)]);
                if p.len() == 6 {
                    cifre.push(n(4, 6));
                }
            }
            _ => cifre.push(p.parse().unwrap_or(u32::MAX)),
        }
    }
    if cifre.len() < 3 {
        return (None, None);
    }
    let d = if cifre[0] >= 1900 {
        Data::new(cifre[0] as i32, cifre[1], cifre[2])
    } else if cifre[2] >= 1900 {
        Data::new(cifre[2] as i32, cifre[1], cifre[0])
    } else if cifre[2] < 100 {
        Data::new(2000 + cifre[2] as i32, cifre[1], cifre[0])
    } else {
        None
    };
    let ora = (cifre.len() >= 5 && cifre[3] < 24 && cifre[4] < 60).then(|| cifre[3] * 60 + cifre[4]);
    (d, if d.is_some() { ora } else { None })
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut n) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
            acc &= (1 << n) - 1;
        }
    }
    Some(out)
}

/// Valore di un campo in un JSON semplice (`"Chiave": valore`), senza librerie.
fn json(t: &str, chiave: &str) -> Option<String> {
    let k = format!("\"{chiave}\"");
    let i = t.find(&k)? + k.len();
    let r = t[i..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(r) = r.strip_prefix('"') {
        Some(r[..r.find('"')?].to_string())
    } else {
        Some(r[..r.find([',', '}']).unwrap_or(r.len())].trim().to_string())
    }
}

// ----------------------------------------------------------------------
// formati
// ----------------------------------------------------------------------

fn russia(t: &str) -> Option<DatiQr> {
    let p = parametri(t);
    let (tt, s) = (par(&p, &["t"])?, par(&p, &["s"])?);
    par(&p, &["fn"])?;
    let (data, ora) = data_ora(tt);
    Some(DatiQr {
        carta: None,
        formato: "Russia – ФНС".into(),
        paese: Some("RU".into()),
        data,
        ora,
        importo: importo(s),
        valuta: Some("RUB".into()),
        ..Default::default()
    })
}

fn upi(t: &str) -> Option<DatiQr> {
    if !t.to_ascii_lowercase().starts_with("upi://") {
        return None;
    }
    let p = parametri(t);
    Some(DatiQr {
        carta: None,
        formato: "India – UPI".into(),
        paese: Some("IN".into()),
        importo: par(&p, &["am"]).and_then(importo),
        valuta: Some(par(&p, &["cu"]).unwrap_or("INR").to_uppercase()),
        esercente: par(&p, &["pn"]).map(str::to_string),
        ..Default::default()
    })
}

fn portogallo(t: &str) -> Option<DatiQr> {
    if !t.starts_with("A:") || !t.contains("*B:") {
        return None;
    }
    let campi: Vec<(&str, &str)> = t.split('*').filter_map(|c| c.split_once(':')).collect();
    let c = |k: &str| campi.iter().find(|(a, _)| *a == k).map(|(_, v)| *v);
    let (data, _) = data_ora(c("F")?);
    Some(DatiQr {
        carta: None,
        formato: "Portogallo – ATCUD".into(),
        paese: Some(c("C").filter(|p| p.len() == 2).unwrap_or("PT").to_string()),
        data,
        importo: c("O").and_then(importo),
        valuta: Some("EUR".into()),
        partita_iva: c("A").map(str::to_string),
        iva: c("N").and_then(importo),
        ..Default::default()
    })
}

fn austria(t: &str) -> Option<DatiQr> {
    // _R1-AT0_cassa_scontrino_2026-11-30T14:42:00_10,00_0,00_0,00_0,00_0,00_…
    let p: Vec<&str> = t.split('_').collect();
    if p.len() < 10 || !p[1].starts_with("R1-AT") {
        return None;
    }
    let (data, ora) = data_ora(p[4]);
    let totale: i64 = p[5..10].iter().filter_map(|v| importo(v)).sum();
    Some(DatiQr {
        carta: None,
        formato: "Austria – RKSV".into(),
        paese: Some("AT".into()),
        data,
        ora,
        importo: (totale > 0).then_some(totale),
        valuta: Some("EUR".into()),
        ..Default::default()
    })
}

fn india_gst(t: &str) -> Option<DatiQr> {
    let parti: Vec<&str> = t.split('.').collect();
    if parti.len() != 3 || parti[1].len() < 20 {
        return None;
    }
    let corpo = String::from_utf8(base64(parti[1])?).ok()?;
    let corpo = corpo.replace("\\\"", "\"");
    if !corpo.contains("SellerGstin") {
        return None;
    }
    let (data, _) = data_ora(&json(&corpo, "DocDt")?);
    Some(DatiQr {
        carta: None,
        formato: "India – fattura GST".into(),
        paese: Some("IN".into()),
        data,
        importo: json(&corpo, "TotInvVal").and_then(|v| importo(&v)),
        valuta: Some("INR".into()),
        partita_iva: json(&corpo, "SellerGstin"),
        ..Default::default()
    })
}

fn zatca(t: &str) -> Option<DatiQr> {
    if t.len() < 20 || t.contains(['&', '=', ':', ' ']) && !t.ends_with('=') {
        return None;
    }
    let b = base64(t)?;
    // TLV: tag (1 byte), lunghezza (1 byte), valore
    let mut campi = std::collections::HashMap::new();
    let mut i = 0;
    while i + 2 <= b.len() {
        let (tag, len) = (b[i], b[i + 1] as usize);
        let v = b.get(i + 2..i + 2 + len)?;
        campi.insert(tag, String::from_utf8_lossy(v).to_string());
        i += 2 + len;
    }
    if i != b.len() || !(campi.contains_key(&1) && campi.contains_key(&3) && campi.contains_key(&4)) {
        return None;
    }
    let (data, ora) = data_ora(&campi[&3]);
    Some(DatiQr {
        carta: None,
        formato: "Arabia Saudita – ZATCA".into(),
        paese: Some("SA".into()),
        data,
        ora,
        importo: importo(&campi[&4]),
        valuta: Some("SAR".into()),
        esercente: campi.get(&1).cloned(),
        partita_iva: campi.get(&2).cloned(),
        iva: campi.get(&5).and_then(|v| importo(v)),
        ..Default::default()
    })
}

/// Link con i dati nei parametri (Spagna, Croazia, Messico e altri).
fn link(t: &str) -> Option<DatiQr> {
    let basso = t.to_ascii_lowercase();
    if !basso.starts_with("http") || !t.contains('?') {
        return None;
    }
    let p = parametri(t);
    let (formato, paese, valuta) = if basso.contains("agenciatributaria.gob.es") || basso.contains("ticketbai") || basso.contains("batuz") {
        ("Spagna – VeriFactu/TicketBAI", Some("ES"), Some("EUR"))
    } else if basso.contains("porezna") || basso.contains("purs.gov.si") || basso.contains("fu.gov.si") {
        if basso.contains(".hr") {
            ("Croazia – fiscalizzazione", Some("HR"), Some("EUR"))
        } else {
            ("Slovenia – fiscalizzazione", Some("SI"), Some("EUR"))
        }
    } else if basso.contains("sat.gob.mx") {
        ("Messico – CFDI", Some("MX"), Some("MXN"))
    } else {
        ("link con importo", None, None)
    };
    let imp = par(&p, &["importe", "izn", "tt", "total", "totale", "amount", "amt", "sum", "s", "importo", "betrag"]).and_then(importo);
    let (data, ora) = par(&p, &["fecha", "datv", "fe", "date", "data", "datum", "dt"]).map(data_ora).unwrap_or((None, None));
    if formato == "link con importo" && imp.is_none() {
        return None;
    }
    Some(DatiQr {
        carta: None,
        formato: formato.into(),
        paese: paese.map(str::to_string),
        data,
        ora,
        importo: imp,
        valuta: valuta.map(str::to_string).or_else(|| par(&p, &["cu", "currency", "valuta", "cur"]).map(|v| v.to_uppercase())),
        partita_iva: par(&p, &["nif", "re", "oib"]).map(str::to_string),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, g: u32) -> Option<Data> {
        Data::new(a, m, g)
    }

    #[test]
    fn importi() {
        assert_eq!(importo("69.08"), Some(69_080));
        assert_eq!(importo("1.234,56"), Some(1_234_560));
        assert_eq!(importo("1,234.56"), Some(1_234_560));
        assert_eq!(importo("0000001234.560000"), Some(1_234_560));
        assert_eq!(importo("12"), Some(12_000));
        assert_eq!(importo("3,5"), Some(3_500));
        assert_eq!(importo("1.234"), Some(1_234_000));
        assert_eq!(importo("abc"), None);
    }

    #[test]
    fn date() {
        assert_eq!(data_ora("20261130T1442"), (d(2026, 11, 30), Some(14 * 60 + 42)));
        assert_eq!(data_ora("2026-11-30T14:42:00Z"), (d(2026, 11, 30), Some(14 * 60 + 42)));
        assert_eq!(data_ora("30-11-2026"), (d(2026, 11, 30), None));
        assert_eq!(data_ora("20261130_1442"), (d(2026, 11, 30), Some(14 * 60 + 42)));
        assert_eq!(data_ora("20261130"), (d(2026, 11, 30), None));
    }

    #[test]
    fn formati() {
        let r = interpreta("t=20261130T1442&s=69.08&fn=7380440700076549&i=31234&fp=2412569874&n=1").unwrap();
        assert_eq!((r.paese.as_deref(), r.data, r.ora, r.importo, r.valuta.as_deref()), (Some("RU"), d(2026, 11, 30), Some(882), Some(69_080), Some("RUB")));

        let r = interpreta("A:509442013*B:999999990*C:PT*D:FS*E:N*F:20261201*G:FS 01/123*H:CSDF7T5H-123*I1:PT*I7:10.00*I8:2.30*N:2.30*O:12.30*Q:abcd*R:1234").unwrap();
        assert_eq!((r.data, r.importo, r.iva, r.partita_iva.as_deref()), (d(2026, 12, 1), Some(12_300), Some(2_300), Some("509442013")));

        // ZATCA: costruito come lo fa la cassa
        let mut tlv = Vec::new();
        for (tag, v) in [(1u8, "San Carlo"), (2, "300075588700003"), (3, "2026-11-30T14:42:00Z"), (4, "69.08"), (5, "7.68")] {
            tlv.push(tag);
            tlv.push(v.len() as u8);
            tlv.extend_from_slice(v.as_bytes());
        }
        let b64 = codifica_base64(&tlv);
        let r = interpreta(&b64).unwrap();
        assert_eq!((r.esercente.as_deref(), r.data, r.importo, r.iva, r.valuta.as_deref()), (Some("San Carlo"), d(2026, 11, 30), Some(69_080), Some(7_680), Some("SAR")));

        let r = interpreta("upi://pay?pa=shop@okaxis&pn=Chai%20Point&am=240.00&cu=INR").unwrap();
        assert_eq!((r.esercente.as_deref(), r.importo), (Some("Chai Point"), Some(240_000)));

        let r = interpreta("https://www2.agenciatributaria.gob.es/wlpl/TIKE-CONT/ValidarQR?nif=89890001K&numserie=12345678-G33&fecha=01-12-2026&importe=241.4").unwrap();
        assert_eq!((r.paese.as_deref(), r.data, r.importo), (Some("ES"), d(2026, 12, 1), Some(241_400)));

        let r = interpreta("https://porezna.gov.hr/rn?jir=6ce2a4b5-0000&datv=20261201_1230&izn=1234").unwrap();
        assert_eq!((r.paese.as_deref(), r.data, r.ora, r.importo), (Some("HR"), d(2026, 12, 1), Some(750), Some(1_234_000)));

        let r = interpreta("_R1-AT0_Kasse01_83469_2026-11-30T14:42:00_10,00_5,50_0,00_0,00_0,00_xyz_abc_def").unwrap();
        assert_eq!((r.data, r.importo), (d(2026, 11, 30), Some(15_500)));

        let json = r#"{"data":"{\"SellerGstin\":\"29AAAAA0000A1Z5\",\"DocNo\":\"INV-1\",\"DocDt\":\"30/11/2026\",\"TotInvVal\":11800.5}","iss":"NIC"}"#;
        let jwt = format!("eyJhbGciOiJSUzI1NiJ9.{}.firma", codifica_base64(json.as_bytes()).trim_end_matches('='));
        let r = interpreta(&jwt).unwrap();
        assert_eq!((r.data, r.importo, r.partita_iva.as_deref()), (d(2026, 11, 30), Some(11_800_500), Some("29AAAAA0000A1Z5")));

        // link per pagare al tavolo (San Carlo): non è fiscale, niente importo
        assert!(interpreta("https://pay.sancarlo.co.uk/b/6531").is_none());
        assert!(interpreta("ciao").is_none());
    }

    fn codifica_base64(b: &[u8]) -> String {
        const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut o = String::new();
        for c in b.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for k in 0..4 {
                if k <= c.len() {
                    o.push(A[(n >> (18 - 6 * k)) as usize & 63] as char);
                } else {
                    o.push('=');
                }
            }
        }
        o
    }
}
