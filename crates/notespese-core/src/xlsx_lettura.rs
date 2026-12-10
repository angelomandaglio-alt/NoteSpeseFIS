//! Lettura dei file **Excel .xlsx** (solo i valori delle celle): l'archivio
//! zip, le stringhe condivise e i fogli. Serve per le tabelle ACI e, più
//! avanti, per l'estratto conto della banca.

/// File contenuti in un archivio zip: (nome, contenuto).
pub fn apri_zip(dati: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    apri_zip_solo(dati, |_| true)
}

/// Come [`apri_zip`], ma estrae solo i file per cui `serve(nome)` è vero
/// (es. il manifest di un APK, senza scompattare tutto il resto).
pub fn apri_zip_solo(dati: &[u8], serve: impl Fn(&str) -> bool) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16le = |i: usize| -> Option<usize> { Some(u16::from_le_bytes(dati.get(i..i + 2)?.try_into().ok()?) as usize) };
    let u32le = |i: usize| -> Option<usize> { Some(u32::from_le_bytes(dati.get(i..i + 4)?.try_into().ok()?) as usize) };
    // fine della directory centrale (cercata dal fondo)
    let fine = (0..dati.len().saturating_sub(21))
        .rev()
        .find(|&i| dati[i..].starts_with(&[0x50, 0x4b, 0x05, 0x06]))
        .ok_or("non è un file Excel (.xlsx)")?;
    let n = u16le(fine + 10).ok_or("file incompleto")?;
    let mut p = u32le(fine + 16).ok_or("file incompleto")?;
    let mut out = Vec::new();
    for _ in 0..n {
        if !dati.get(p..).is_some_and(|d| d.starts_with(&[0x50, 0x4b, 0x01, 0x02])) {
            return Err("file danneggiato".into());
        }
        let metodo = u16le(p + 10).ok_or("file incompleto")?;
        let compresso = u32le(p + 20).ok_or("file incompleto")?;
        let ln = u16le(p + 28).ok_or("file incompleto")?;
        let le = u16le(p + 30).ok_or("file incompleto")?;
        let lc = u16le(p + 32).ok_or("file incompleto")?;
        let locale = u32le(p + 42).ok_or("file incompleto")?;
        let nome = String::from_utf8_lossy(dati.get(p + 46..p + 46 + ln).ok_or("file incompleto")?).to_string();
        p += 46 + ln + le + lc;
        // intestazione locale: i dati vengono dopo nome e campo extra
        let lnl = u16le(locale + 26).ok_or("file incompleto")?;
        let lel = u16le(locale + 28).ok_or("file incompleto")?;
        if !serve(&nome) {
            continue;
        }
        let inizio = locale + 30 + lnl + lel;
        let grezzi = dati.get(inizio..inizio + compresso).ok_or("file incompleto")?;
        let contenuto = match metodo {
            0 => grezzi.to_vec(),
            8 => crate::png::inflate(grezzi).map_err(|e| format!("{nome}: {e}"))?,
            _ => continue,
        };
        out.push((nome, contenuto));
    }
    Ok(out)
}

/// Testo XML con le entità sciolte (&amp; &lt; &gt; &quot; &apos; &#NN;).
fn testo_xml(t: &str) -> String {
    let mut o = String::new();
    let mut resto = t;
    while let Some(i) = resto.find('&') {
        o.push_str(&resto[..i]);
        let r = &resto[i..];
        let Some(f) = r.find(';') else {
            o.push_str(r);
            return o;
        };
        let ent = &r[1..f];
        match ent {
            "amp" => o.push('&'),
            "lt" => o.push('<'),
            "gt" => o.push('>'),
            "quot" => o.push('"'),
            "apos" => o.push('\''),
            _ => {
                let c = ent
                    .strip_prefix("#x")
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32);
                match c {
                    Some(c) => o.push(c),
                    None => o.push_str(&r[..=f]),
                }
            }
        }
        resto = &r[f + 1..];
    }
    o.push_str(resto);
    o
}

/// Tutto il testo dentro i tag `<t>` di un pezzo di XML.
fn testi_t(xml: &str) -> String {
    let mut o = String::new();
    let mut r = xml;
    while let Some(i) = r.find("<t") {
        let dopo = &r[i + 2..];
        // <t> o <t xml:space=…>, non <tc…>
        if !(dopo.starts_with('>') || dopo.starts_with(' ')) {
            r = dopo;
            continue;
        }
        let Some(a) = dopo.find('>') else { break };
        if dopo[..a].ends_with('/') {
            r = &dopo[a + 1..];
            continue;
        }
        let corpo = &dopo[a + 1..];
        let Some(c) = corpo.find("</t>") else { break };
        o.push_str(&testo_xml(&corpo[..c]));
        r = &corpo[c + 4..];
    }
    o
}

/// Valore di un attributo nel testo di un tag.
fn attributo<'a>(tag: &'a str, nome: &str) -> Option<&'a str> {
    let k = format!(" {nome}=\"");
    let i = tag.find(&k)? + k.len();
    let f = tag[i..].find('"')?;
    Some(&tag[i..i + f])
}

/// Colonna (0 = A) da un riferimento di cella («C12» → 2).
fn colonna(rif: &str) -> usize {
    rif.chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .fold(0, |n, c| n * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1))
        .saturating_sub(1)
}

/// Un foglio: nome e righe di celle (testo; i numeri come li scrive Excel).
pub struct FoglioLetto {
    pub nome: String,
    pub righe: Vec<Vec<String>>,
}

/// Legge tutti i fogli di un file .xlsx.
pub fn leggi_xlsx(dati: &[u8]) -> Result<Vec<FoglioLetto>, String> {
    let file = apri_zip(dati)?;
    let trova = |n: &str| file.iter().find(|(f, _)| f == n).map(|(_, d)| String::from_utf8_lossy(d).to_string());
    // stringhe condivise
    let mut condivise = Vec::new();
    if let Some(sst) = trova("xl/sharedStrings.xml") {
        let mut r = sst.as_str();
        while let Some(i) = r.find("<si") {
            let corpo = &r[i..];
            let f = corpo.find("</si>").map(|f| f + 5).unwrap_or(corpo.len());
            condivise.push(testi_t(&corpo[..f]));
            r = &corpo[f..];
        }
    }
    // nomi dei fogli, nell'ordine del libro (rId → file)
    let libro = trova("xl/workbook.xml").unwrap_or_default();
    let rel = trova("xl/_rels/workbook.xml.rels").unwrap_or_default();
    let mut fogli = Vec::new();
    let mut r = libro.as_str();
    while let Some(i) = r.find("<sheet ") {
        let tag = &r[i..i + r[i..].find('>').unwrap_or(0)];
        let nome = testo_xml(attributo(tag, "name").unwrap_or(""));
        let id = attributo(tag, "r:id").unwrap_or("");
        let mut percorso = String::new();
        let mut q = rel.as_str();
        while let Some(j) = q.find("<Relationship ") {
            let t = &q[j..j + q[j..].find('>').unwrap_or(0)];
            if attributo(t, "Id") == Some(id) {
                let target = attributo(t, "Target").unwrap_or("");
                percorso = match target.strip_prefix('/') {
                    Some(assoluto) => assoluto.to_string(),
                    None => format!("xl/{target}"),
                };
            }
            q = &q[j + 14..];
        }
        if let Some(xml) = trova(&percorso) {
            fogli.push(FoglioLetto { nome, righe: righe_foglio(&xml, &condivise) });
        }
        r = &r[i + 7..];
    }
    if fogli.is_empty() {
        return Err("nessun foglio nel file".into());
    }
    Ok(fogli)
}

fn righe_foglio(xml: &str, condivise: &[String]) -> Vec<Vec<String>> {
    let mut righe = Vec::new();
    let mut r = xml;
    while let Some(i) = r.find("<row") {
        let corpo = &r[i..];
        let f = match corpo.find("</row>") {
            Some(f) => f + 6,
            None => corpo.find("/>").map(|f| f + 2).unwrap_or(corpo.len()),
        };
        let riga_xml = &corpo[..f];
        let mut riga: Vec<String> = Vec::new();
        let mut c = riga_xml;
        while let Some(j) = c.find("<c ") {
            let cella = &c[j..];
            let fine_tag = cella.find('>').unwrap_or(cella.len());
            let tag = &cella[..fine_tag];
            let vuota = tag.ends_with('/');
            let fc = if vuota { fine_tag + 1 } else { cella.find("</c>").map(|x| x + 4).unwrap_or(cella.len()) };
            let col = colonna(attributo(tag, "r").unwrap_or("A"));
            let tipo = attributo(tag, "t").unwrap_or("");
            let interno = &cella[(fine_tag + 1).min(fc)..fc];
            let v = interno
                .find("<v>")
                .and_then(|a| interno[a + 3..].find("</v>").map(|b| testo_xml(&interno[a + 3..a + 3 + b])));
            let valore = match tipo {
                "s" => v.and_then(|k| k.trim().parse::<usize>().ok()).and_then(|k| condivise.get(k).cloned()),
                "inlineStr" => Some(testi_t(interno)),
                _ => v,
            }
            .unwrap_or_default();
            if riga.len() <= col {
                riga.resize(col + 1, String::new());
            }
            riga[col] = valore;
            c = &cella[fc..];
        }
        righe.push(riga);
        r = &corpo[f..];
    }
    righe
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn rilegge_un_xlsx_scritto_dal_programma() {
        use crate::xlsx::{n, t, Foglio, Stile};
        let mut fg = Foglio::new("Prova");
        fg.riga(vec![t("ID", Stile::Normale), t("Marca & co", Stile::Normale), n(0.4637, Stile::Normale)]);
        let x = crate::xlsx::scrivi(&[fg], "prova", "io");
        let fogli = leggi_xlsx(&x).unwrap();
        assert_eq!(fogli[0].nome, "Prova");
        assert_eq!(fogli[0].righe[0][1], "Marca & co");
        assert_eq!(fogli[0].righe[0][2].parse::<f64>().unwrap(), 0.4637);
        assert_eq!(colonna("AB12"), 27);
    }

    #[test]
    fn tabella_aci_vera() {
        let Ok(dati) = std::fs::read("/mnt/user-data/uploads/AppNoteSpese/Autoveicoli-BZ-IN-2026.xlsx") else { return };
        let fogli = leggi_xlsx(&dati).unwrap();
        let r = &fogli[0].righe;
        assert_eq!(r[0][3], "COSTO KM 15.000 KM");
        assert_eq!(r[1][1], "ALFA ROMEO");
        assert!(r.len() > 100);
    }
}
