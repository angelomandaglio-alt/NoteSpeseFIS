//! Scrittura di file Excel (.xlsx) senza librerie esterne: un archivio ZIP
//! (compresso con [`crate::deflate`]) con i file XML del formato Office Open XML.
//!
//! È un writer piccolo, fatto per i resoconti del programma: un foglio,
//! testi, numeri, date, formule (con il risultato già calcolato), pochi stili
//! fissi, larghezza delle colonne e celle unite.

use crate::data::Data;
use crate::deflate::{crc32, deflate};

/// Stili disponibili (l'ordine è quello di `cellXfs` in `styles.xml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stile {
    Normale = 0,
    Grassetto = 1,
    /// Intestazione di tabella: bianco su blu.
    Testata = 2,
    /// Numero con due decimali: `1.234,56`.
    Importo = 3,
    /// Euro in grassetto: `1.234,56 €`.
    Euro = 4,
    /// Data `gg/mm/aaaa`.
    Data = 5,
    /// Cambio con quattro decimali.
    Cambio = 6,
    /// Titolo grande blu.
    Titolo = 7,
    /// Riga del totale: grassetto blu su azzurro.
    Totale = 8,
    /// Euro sulla riga del totale.
    TotaleEuro = 9,
    /// Etichetta grigia piccola.
    Etichetta = 10,
    /// Numero intero.
    Intero = 11,
    /// Euro normale (non grassetto).
    EuroNormale = 12,
    /// Testo dentro una tabella (con il bordo).
    Cella = 13,
    /// Titolo di sezione: grassetto blu.
    Sezione = 14,
}

#[derive(Debug, Clone)]
pub enum Valore {
    Vuoto,
    Testo(String),
    Numero(f64),
    Data(Data),
    /// Formula (senza `=`) e risultato già calcolato.
    Formula(String, f64),
}

#[derive(Debug, Clone)]
pub struct Cella {
    pub valore: Valore,
    pub stile: Stile,
}

/// Un foglio di lavoro: righe di celle, a partire dalla colonna A.
#[derive(Debug, Clone, Default)]
pub struct Foglio {
    pub nome: String,
    pub righe: Vec<Vec<Cella>>,
    /// Larghezza delle colonne in caratteri.
    pub colonne: Vec<f32>,
    /// Celle unite: (riga, colonna) iniziale e finale, contate da 0.
    pub unite: Vec<((usize, usize), (usize, usize))>,
    /// Orientamento orizzontale in stampa.
    pub orizzontale: bool,
}

impl Foglio {
    pub fn new(nome: &str) -> Foglio {
        Foglio { nome: nome.chars().take(31).collect(), ..Default::default() }
    }

    /// Aggiunge una riga e ne restituisce l'indice (da 0).
    pub fn riga(&mut self, celle: Vec<Cella>) -> usize {
        self.righe.push(celle);
        self.righe.len() - 1
    }

    /// Riga vuota.
    pub fn vuota(&mut self) -> usize {
        self.riga(Vec::new())
    }
}

/// Celle comode da scrivere.
pub fn t(s: impl Into<String>, stile: Stile) -> Cella {
    Cella { valore: Valore::Testo(s.into()), stile }
}
pub fn n(v: f64, stile: Stile) -> Cella {
    Cella { valore: Valore::Numero(v), stile }
}
pub fn d(v: Data, stile: Stile) -> Cella {
    Cella { valore: Valore::Data(v), stile }
}
pub fn f(formula: impl Into<String>, risultato: f64, stile: Stile) -> Cella {
    Cella { valore: Valore::Formula(formula.into(), risultato), stile }
}
pub fn vuota(stile: Stile) -> Cella {
    Cella { valore: Valore::Vuoto, stile }
}

/// Nome di colonna Excel: 0 → A, 25 → Z, 26 → AA.
pub fn colonna(mut c: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Riferimento di cella: (0, 0) → `A1`.
pub fn rif(riga: usize, col: usize) -> String {
    format!("{}{}", colonna(col), riga + 1)
}

fn xml(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\n' => o.push_str("&#10;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

/// Numero di serie di Excel per una data (1 = 1/1/1900, con il finto 29/2/1900).
fn seriale(g: Data) -> i64 {
    g.giorni() - Data::new(1899, 12, 30).expect("data base").giorni()
}

fn numero(v: f64) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "0".into()
    }
}

fn foglio_xml(fg: &Foglio) -> String {
    let mut s = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    );
    s.push_str(r#"<sheetPr><pageSetUpPr fitToPage="1"/></sheetPr>"#);
    s.push_str(r#"<sheetViews><sheetView workbookViewId="0" showGridLines="0"/></sheetViews>"#);
    if !fg.colonne.is_empty() {
        s.push_str("<cols>");
        for (i, w) in fg.colonne.iter().enumerate() {
            s.push_str(&format!(r#"<col min="{0}" max="{0}" width="{1:.1}" customWidth="1"/>"#, i + 1, w));
        }
        s.push_str("</cols>");
    }
    s.push_str("<sheetData>");
    for (r, riga) in fg.righe.iter().enumerate() {
        s.push_str(&format!(r#"<row r="{}">"#, r + 1));
        for (c, cella) in riga.iter().enumerate() {
            let rr = rif(r, c);
            let st = cella.stile as u8;
            match &cella.valore {
                Valore::Vuoto => {
                    if st != 0 {
                        s.push_str(&format!(r#"<c r="{rr}" s="{st}"/>"#));
                    }
                }
                Valore::Testo(x) => s.push_str(&format!(
                    r#"<c r="{rr}" s="{st}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                    xml(x)
                )),
                Valore::Numero(v) => s.push_str(&format!(r#"<c r="{rr}" s="{st}"><v>{}</v></c>"#, numero(*v))),
                Valore::Data(g) => s.push_str(&format!(r#"<c r="{rr}" s="{st}"><v>{}</v></c>"#, seriale(*g))),
                Valore::Formula(fm, v) => s.push_str(&format!(
                    r#"<c r="{rr}" s="{st}"><f>{}</f><v>{}</v></c>"#,
                    xml(fm),
                    numero(*v)
                )),
            }
        }
        s.push_str("</row>");
    }
    s.push_str("</sheetData>");
    if !fg.unite.is_empty() {
        s.push_str(&format!(r#"<mergeCells count="{}">"#, fg.unite.len()));
        for ((r1, c1), (r2, c2)) in &fg.unite {
            s.push_str(&format!(r#"<mergeCell ref="{}:{}"/>"#, rif(*r1, *c1), rif(*r2, *c2)));
        }
        s.push_str("</mergeCells>");
    }
    s.push_str(r#"<pageMargins left="0.5" right="0.5" top="0.6" bottom="0.6" header="0.3" footer="0.3"/>"#);
    s.push_str(&format!(
        r#"<pageSetup paperSize="9" orientation="{}" fitToWidth="1" fitToHeight="0"/>"#,
        if fg.orizzontale { "landscape" } else { "portrait" }
    ));
    s.push_str("</worksheet>");
    s
}

const STILI: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<numFmts count="3">
<numFmt numFmtId="164" formatCode="#,##0.00\ &quot;€&quot;"/>
<numFmt numFmtId="165" formatCode="dd/mm/yyyy"/>
<numFmt numFmtId="166" formatCode="0.0000"/>
</numFmts>
<fonts count="7">
<font><sz val="10"/><name val="Arial"/><family val="2"/></font>
<font><b/><sz val="10"/><name val="Arial"/><family val="2"/></font>
<font><b/><sz val="10"/><color rgb="FFFFFFFF"/><name val="Arial"/><family val="2"/></font>
<font><b/><sz val="16"/><color rgb="FF005AA0"/><name val="Arial"/><family val="2"/></font>
<font><b/><sz val="10"/><color rgb="FF005AA0"/><name val="Arial"/><family val="2"/></font>
<font><sz val="8"/><color rgb="FF808080"/><name val="Arial"/><family val="2"/></font>
<font><b/><sz val="11"/><color rgb="FF005AA0"/><name val="Arial"/><family val="2"/></font>
</fonts>
<fills count="4">
<fill><patternFill patternType="none"/></fill>
<fill><patternFill patternType="gray125"/></fill>
<fill><patternFill patternType="solid"><fgColor rgb="FF005AA0"/><bgColor indexed="64"/></patternFill></fill>
<fill><patternFill patternType="solid"><fgColor rgb="FFDCE8F6"/><bgColor indexed="64"/></patternFill></fill>
</fills>
<borders count="2">
<border><left/><right/><top/><bottom/><diagonal/></border>
<border><left style="thin"><color rgb="FFAAAAAA"/></left><right style="thin"><color rgb="FFAAAAAA"/></right><top style="thin"><color rgb="FFAAAAAA"/></top><bottom style="thin"><color rgb="FFAAAAAA"/></bottom><diagonal/></border>
</borders>
<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
<cellXfs count="15">
<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/>
<xf numFmtId="0" fontId="2" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1"><alignment vertical="center"/></xf>
<xf numFmtId="4" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1"/>
<xf numFmtId="164" fontId="1" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyBorder="1"/>
<xf numFmtId="165" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1" applyAlignment="1"><alignment horizontal="left"/></xf>
<xf numFmtId="166" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1"/>
<xf numFmtId="0" fontId="3" fillId="0" borderId="0" xfId="0" applyFont="1"/>
<xf numFmtId="0" fontId="4" fillId="3" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/>
<xf numFmtId="164" fontId="1" fillId="3" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1"/>
<xf numFmtId="0" fontId="5" fillId="0" borderId="0" xfId="0" applyFont="1"/>
<xf numFmtId="1" fontId="0" fillId="0" borderId="1" xfId="0" applyNumberFormat="1" applyBorder="1" applyAlignment="1"><alignment horizontal="center"/></xf>
<xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>
<xf numFmtId="0" fontId="0" fillId="0" borderId="1" xfId="0" applyBorder="1"/>
<xf numFmtId="0" fontId="6" fillId="0" borderId="0" xfId="0" applyFont="1"/>
</cellXfs>
<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>
</styleSheet>"##;

/// Crea il file .xlsx con i fogli dati.
pub fn scrivi(fogli: &[Foglio], titolo: &str, autore: &str) -> Vec<u8> {
    let mut file: Vec<(String, Vec<u8>)> = Vec::new();
    let mut tipi = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
    );
    let mut fogli_wb = String::new();
    let mut rel_wb = String::new();
    for (i, fg) in fogli.iter().enumerate() {
        let k = i + 1;
        tipi.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{k}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
        fogli_wb.push_str(&format!(r#"<sheet name="{}" sheetId="{k}" r:id="rId{k}"/>"#, xml(&fg.nome)));
        rel_wb.push_str(&format!(
            r#"<Relationship Id="rId{k}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{k}.xml"/>"#
        ));
        file.push((format!("xl/worksheets/sheet{k}.xml"), foglio_xml(fg).into_bytes()));
    }
    tipi.push_str("</Types>");
    let n = fogli.len() + 1;
    rel_wb.push_str(&format!(
        r#"<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#
    ));
    file.insert(0, ("[Content_Types].xml".into(), tipi.into_bytes()));
    file.insert(
        1,
        (
            "_rels/.rels".into(),
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
                .to_vec(),
        ),
    );
    file.push((
        "xl/workbook.xml".into(),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><bookViews><workbookView/></bookViews><sheets>{fogli_wb}</sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>"#
        )
        .into_bytes(),
    ));
    file.push((
        "xl/_rels/workbook.xml.rels".into(),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rel_wb}</Relationships>"#
        )
        .into_bytes(),
    ));
    file.push(("xl/styles.xml".into(), STILI.as_bytes().to_vec()));
    file.push((
        "docProps/core.xml".into(),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>"#,
            xml(titolo),
            xml(autore)
        )
        .into_bytes(),
    ));
    zip(&file)
}

/// Archivio ZIP con i file compressi (deflate).
fn zip(file: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut centrale = Vec::new();
    // data fissa 1/1/2026 00:00 in formato DOS
    let (ora, data) = (0u16, ((2026 - 1980) << 9 | 1 << 5 | 1) as u16);
    for (nome, dati) in file {
        let compressi = deflate(dati);
        let crc = crc32(dati);
        let posizione = out.len() as u32;
        let campi = |sig: u32, v: &mut Vec<u8>, centrale: bool| {
            v.extend_from_slice(&sig.to_le_bytes());
            if centrale {
                v.extend_from_slice(&20u16.to_le_bytes()); // versione che ha creato
            }
            v.extend_from_slice(&20u16.to_le_bytes()); // versione richiesta
            v.extend_from_slice(&0x0800u16.to_le_bytes()); // nomi in UTF-8
            v.extend_from_slice(&8u16.to_le_bytes()); // deflate
            v.extend_from_slice(&ora.to_le_bytes());
            v.extend_from_slice(&data.to_le_bytes());
            v.extend_from_slice(&crc.to_le_bytes());
            v.extend_from_slice(&(compressi.len() as u32).to_le_bytes());
            v.extend_from_slice(&(dati.len() as u32).to_le_bytes());
            v.extend_from_slice(&(nome.len() as u16).to_le_bytes());
            v.extend_from_slice(&0u16.to_le_bytes()); // extra
        };
        campi(0x0403_4b50, &mut out, false);
        out.extend_from_slice(nome.as_bytes());
        out.extend_from_slice(&compressi);

        campi(0x0201_4b50, &mut centrale, true);
        centrale.extend_from_slice(&0u16.to_le_bytes()); // commento
        centrale.extend_from_slice(&0u16.to_le_bytes()); // disco
        centrale.extend_from_slice(&0u16.to_le_bytes()); // attributi interni
        centrale.extend_from_slice(&0u32.to_le_bytes()); // attributi esterni
        centrale.extend_from_slice(&posizione.to_le_bytes());
        centrale.extend_from_slice(nome.as_bytes());
    }
    let inizio = out.len() as u32;
    out.extend_from_slice(&centrale);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(file.len() as u16).to_le_bytes());
    out.extend_from_slice(&(file.len() as u16).to_le_bytes());
    out.extend_from_slice(&(centrale.len() as u32).to_le_bytes());
    out.extend_from_slice(&inizio.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colonne_e_riferimenti() {
        assert_eq!(colonna(0), "A");
        assert_eq!(colonna(25), "Z");
        assert_eq!(colonna(26), "AA");
        assert_eq!(colonna(27), "AB");
        assert_eq!(colonna(701), "ZZ");
        assert_eq!(colonna(702), "AAA");
        assert_eq!(rif(0, 0), "A1");
        assert_eq!(rif(9, 2), "C10");
        assert_eq!(seriale(Data::new(2026, 12, 2).unwrap()), 46358);
    }

    #[test]
    fn file_valido() {
        let mut fg = Foglio::new("Prova");
        fg.colonne = vec![14.0, 30.0, 12.0];
        fg.riga(vec![t("Titolo <prova> & \"altro\"", Stile::Titolo)]);
        fg.riga(vec![t("Data", Stile::Testata), t("Testo", Stile::Testata), t("Euro", Stile::Testata)]);
        fg.riga(vec![d(Data::new(2026, 12, 2).unwrap(), Stile::Data), t("àèìòù €", Stile::Cella), n(12.5, Stile::Euro)]);
        fg.riga(vec![t("Totale", Stile::Totale), vuota(Stile::Totale), f("SUM(C3:C3)", 12.5, Stile::TotaleEuro)]);
        fg.unite.push(((0, 0), (0, 2)));
        let b = scrivi(&[fg], "Prova", "FIS");
        assert!(b.starts_with(b"PK\x03\x04"));
        if std::env::var("NOTESPESE_PDF").is_ok() {
            std::fs::write("/tmp/prova.xlsx", &b).unwrap();
        }
    }
}
