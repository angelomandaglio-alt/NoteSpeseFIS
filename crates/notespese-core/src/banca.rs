//! Lettura dell'**estratto conto della carta aziendale** (file Excel della
//! banca, «Lista Movimenti»): intestatario, numero della carta e movimenti.
//!
//! Le colonne si trovano dall'intestazione («Data contabile», «Data valuta»,
//! «Descrizione», «Addebiti in valuta», «Addebiti», «Accrediti…»), non dalla
//! posizione: se la banca aggiunge o sposta colonne, il file si legge lo stesso.

use crate::data::{giorni_da_civile, Data};
use crate::modelli::{parse_importo, MovimentoCarta};
use crate::xlsx_lettura::leggi_xlsx;

/// Quello che si legge da un estratto conto.
#[derive(Debug, Default)]
pub struct EstrattoConto {
    pub intestatario: String,
    /// Numero mascherato («4830 **** **** 8782»).
    pub carta: String,
    pub movimenti: Vec<MovimentoCarta>,
}

/// Data di una cella: numero di Excel (giorni dal 30/12/1899) o «gg/mm/aaaa».
pub fn data_cella(t: &str) -> Option<Data> {
    let t = t.trim();
    if let Ok(n) = t.parse::<f64>() {
        if (1.0..200_000.0).contains(&n) {
            return Some(Data::da_giorni(giorni_da_civile(1899, 12, 30) + n.floor() as i64));
        }
        return None;
    }
    let parti: Vec<&str> = t.split(['/', '-', '.']).collect();
    if parti.len() == 3 {
        let (g, m, a) = (parti[0].parse().ok()?, parti[1].parse().ok()?, parti[2].get(..4)?.parse().ok()?);
        return Data::new(a, m, g);
    }
    Data::parse(t)
}

/// Euro di una cella in centesimi: numero di Excel («31.2») o testo («1.291,82»).
pub fn centesimi_cella(t: &str) -> Option<i64> {
    let t = t.trim().trim_end_matches('€').trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(v) = t.parse::<f64>() {
        return Some((v * 100.0).round() as i64);
    }
    parse_importo(t).map(|m| (m + m.signum() * 5) / 10)
}

/// Importo in valuta («26,00 GBP», «GBP 26,00») → (millesimi, codice).
pub fn importo_valuta(t: &str) -> Option<(i64, String)> {
    let parole: Vec<&str> = t.split_whitespace().collect();
    let codice = parole.iter().find(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_alphabetic()))?;
    let numero: String = parole.iter().filter(|p| *p != codice).copied().collect::<Vec<_>>().join("");
    let v = if let Ok(f) = numero.parse::<f64>() { (f * 1000.0).round() as i64 } else { parse_importo(&numero)? };
    Some((v, codice.to_uppercase()))
}

/// Legge l'estratto conto (.xlsx) della carta.
pub fn leggi_estratto_conto(dati: &[u8]) -> Result<EstrattoConto, String> {
    let fogli = leggi_xlsx(dati)?;
    let mut out = EstrattoConto::default();
    for foglio in &fogli {
        let righe = &foglio.righe;
        // dati della carta: etichetta e valore nella cella dopo
        for r in righe {
            for (i, c) in r.iter().enumerate() {
                let etichetta = c.trim().to_lowercase();
                let valore = r.iter().skip(i + 1).find(|v| !v.trim().is_empty()).map(|v| v.trim().to_string());
                if etichetta.starts_with("intestatario") {
                    out.intestatario = valore.unwrap_or_default();
                } else if etichetta.starts_with("numero carta") {
                    out.carta = valore.unwrap_or_default();
                }
            }
        }
        // intestazione dei movimenti
        let Some(ri) = righe.iter().position(|r| {
            let l: Vec<String> = r.iter().map(|c| c.trim().to_lowercase()).collect();
            l.iter().any(|c| c == "descrizione") && l.iter().any(|c| c.starts_with("data")) && l.iter().any(|c| c.starts_with("addebiti"))
        }) else {
            continue;
        };
        let testata: Vec<String> = righe[ri].iter().map(|c| c.trim().to_lowercase()).collect();
        let col = |nome: &str| testata.iter().position(|c| c == nome);
        let (Some(c_desc), Some(c_add)) = (col("descrizione"), col("addebiti")) else {
            return Err("nel file mancano le colonne «Descrizione» o «Addebiti»".into());
        };
        let c_valuta = col("data valuta");
        let c_contabile = col("data contabile");
        let c_add_val = col("addebiti in valuta");
        let c_acc = col("accrediti");
        let c_acc_val = col("accrediti in valuta");
        let cella = |r: &Vec<String>, c: Option<usize>| c.and_then(|c| r.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
        for r in &righe[ri + 1..] {
            let contabile = data_cella(&cella(r, c_contabile));
            let valuta_data = data_cella(&cella(r, c_valuta));
            // finiti i movimenti (righe dei totali o vuote)
            let Some(giorno) = valuta_data.or(contabile) else {
                if r.iter().all(|c| c.trim().is_empty()) {
                    continue;
                }
                break;
            };
            let descrizione = cella(r, Some(c_desc));
            let (euro, in_valuta) = match centesimi_cella(&cella(r, Some(c_add))) {
                Some(e) => (e, cella(r, c_add_val)),
                None => match centesimi_cella(&cella(r, c_acc)) {
                    // accredito (rimborso): negativo
                    Some(e) => (-e, format!("-{}", cella(r, c_acc_val))),
                    None => continue,
                },
            };
            let (importo, valuta) = match importo_valuta(in_valuta.trim_start_matches('-')) {
                Some((v, c)) => (if euro < 0 { -v } else { v }, c),
                None => (euro * 10, "EUR".to_string()),
            };
            out.movimenti.push(MovimentoCarta {
                data: giorno,
                contabile: contabile.unwrap_or(giorno),
                descrizione,
                importo,
                valuta,
                euro,
                carta: out.carta.clone(),
                ..Default::default()
            });
        }
    }
    if out.movimenti.is_empty() {
        return Err("nessun movimento trovato: è l'estratto conto della carta (Lista Movimenti)?".into());
    }
    Ok(out)
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn celle() {
        assert_eq!(data_cella("46358"), Data::new(2026, 12, 2));
        assert_eq!(data_cella("02/12/2026"), Data::new(2026, 12, 2));
        assert_eq!(centesimi_cella("31.2"), Some(3120));
        assert_eq!(centesimi_cella("4.1399999999999997"), Some(414));
        assert_eq!(centesimi_cella("1.291,82"), Some(129182));
        assert_eq!(importo_valuta("26,00 GBP"), Some((26000, "GBP".into())));
        assert_eq!(importo_valuta("1091,70 GBP"), Some((1091700, "GBP".into())));
        assert_eq!(importo_valuta(""), None);
    }

    #[test]
    fn file_della_banca() {
        let Ok(dati) = std::fs::read("/mnt/user-data/uploads/AppNoteSpese/Movimenti_Carta_07122026.xlsx") else {
            return; // il file d'esempio c'è solo sul PC di prova
        };
        let e = leggi_estratto_conto(&dati).unwrap();
        assert_eq!(e.intestatario, "MANDAGLIO ANGELO");
        assert_eq!(e.carta, "4830 **** **** 8782");
        assert_eq!(e.movimenti.len(), 12);
        let m = &e.movimenti[0];
        assert_eq!((m.data, m.contabile), (Data::new(2026, 12, 2).unwrap(), Data::new(2026, 12, 3).unwrap()));
        assert_eq!((m.descrizione.as_str(), m.importo, m.valuta.as_str(), m.euro), ("MOXY CHESTER FOH", 26000, "GBP", 3120));
        let drive = &e.movimenti[2];
        assert_eq!((drive.importo, drive.valuta.as_str(), drive.euro), (100000, "EUR", 10000));
        assert_eq!(e.movimenti.iter().map(|m| m.euro).sum::<i64>(), 28789 + 174618);
    }
}
