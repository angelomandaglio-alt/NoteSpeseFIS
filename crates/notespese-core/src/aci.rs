//! **Tabelle ACI** dei costi chilometrici (per i rimborsi con l'auto
//! propria). L'ACI le pubblica ogni anno come file Excel sulla pagina
//! «Fringe benefit» (indirizzo cambiabile nelle impostazioni): il programma
//! legge la pagina, scarica i file dell'anno e ne ricava, per ogni modello,
//! il **costo al km a 15.000 km annui**.

use crate::xlsx_lettura::leggi_xlsx;

/// Pagina dell'ACI con i link ai file delle tabelle.
pub const PAGINA_PREDEFINITA: &str = "https://aci.gov.it/servizio/fringe-benefit/";

/// Un modello della tabella ACI di un anno.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelloAci {
    pub anno: i32,
    /// «ID Modello» della tabella.
    pub id: String,
    pub marca: String,
    pub modello: String,
    /// Dal nome del file o del foglio (Benzina, Gasolio, Ibrido benzina…).
    pub alimentazione: String,
    /// Costo al km a 15.000 km in decimillesimi di euro (0,4637 = 4637).
    pub euro_km_10000: i64,
}

impl ModelloAci {
    pub fn descrizione(&self) -> String {
        format!("{} {}", self.marca, self.modello)
    }
}

/// Anno scritto nel nome di un file («Autoveicoli-BZ-IN-2026.xlsx» → 2026).
pub fn anno_nel_nome(nome: &str) -> Option<i32> {
    let b = nome.as_bytes();
    (0..b.len().saturating_sub(3))
        .rev()
        .filter(|&i| b[i..i + 4].iter().all(u8::is_ascii_digit))
        .filter(|&i| (i == 0 || !b[i - 1].is_ascii_digit()) && b.get(i + 4).is_none_or(|c| !c.is_ascii_digit()))
        .filter_map(|i| nome[i..i + 4].parse().ok())
        .find(|a| (2015..=2100).contains(a))
}

/// Link ai file Excel delle tabelle trovati nella pagina: (anno, indirizzo).
pub fn link_tabelle(html: &str, pagina: &str) -> Vec<(i32, String)> {
    let origine = pagina.find("://").and_then(|i| pagina[i + 3..].find('/').map(|j| &pagina[..i + 3 + j])).unwrap_or(pagina);
    let mut out: Vec<(i32, String)> = Vec::new();
    let mut r = html;
    while let Some(i) = r.find("href=") {
        let dopo = &r[i + 5..];
        let (q, dopo) = match dopo.chars().next() {
            Some(c @ ('"' | '\'')) => (c, &dopo[1..]),
            _ => (' ', dopo),
        };
        let f = dopo.find([q, '>']).unwrap_or(dopo.len());
        let link = dopo[..f].trim().replace("&amp;", "&");
        r = &dopo[f..];
        let nome = link.rsplit('/').next().unwrap_or("");
        if !nome.to_lowercase().ends_with(".xlsx") {
            continue;
        }
        let Some(anno) = anno_nel_nome(nome) else { continue };
        let assoluto = if link.starts_with("http") {
            link.clone()
        } else if link.starts_with('/') {
            format!("{origine}{link}")
        } else {
            format!("{}/{link}", pagina.trim_end_matches('/'))
        };
        if !out.iter().any(|(_, u)| *u == assoluto) {
            out.push((anno, assoluto));
        }
    }
    out
}

/// Alimentazione dal nome del file o del foglio delle tabelle ACI.
pub fn alimentazione(nome: &str) -> String {
    let n = nome.to_uppercase().replace(['_', ' '], "-");
    let tipo = if n.contains("PLUG") {
        "Ibrido plug-in"
    } else if n.contains("ELETTR") {
        "Elettrico"
    } else if n.contains("IBR-GA") || n.contains("IBRIDO-GASOLIO") {
        "Ibrido gasolio"
    } else if n.contains("IBR-BZ-GPL") || n.contains("BZ-GPL-E-IBR") {
        "Benzina-GPL"
    } else if n.contains("IBR-BZ") || n.contains("IBRIDO-BENZINA") {
        "Ibrido benzina"
    } else if n.contains("METANO") {
        "Benzina-GPL / metano"
    } else if n.contains("GPL") {
        "Benzina-GPL"
    } else if n.contains("-GA-") || n.contains("GASOLIO") {
        "Gasolio"
    } else if n.contains("-BZ-") || n.contains("BENZINA") {
        "Benzina"
    } else if n.contains("MOTO") {
        "Moto"
    } else if n.contains("CARAVAN") {
        "Autocaravan"
    } else {
        ""
    };
    let prod = if n.contains("-OUT") || n.contains("FUORI") {
        " (fuori produzione)"
    } else if n.contains("-IN-") || n.contains("IN-PRODUZIONE") {
        ""
    } else {
        ""
    };
    format!("{tipo}{prod}")
}

/// Numero scritto da Excel («0.90110000000000001» o «0,9011») in decimillesimi.
fn decimillesimi(t: &str) -> Option<i64> {
    let v: f64 = t.trim().replace(',', ".").parse().ok()?;
    (0.01..10.0).contains(&v).then(|| (v * 10000.0).round() as i64)
}

/// Modelli di un file Excel delle tabelle ACI. Le colonne si cercano per
/// nome nella riga d'intestazione (ID, Marca, Modello, Costo km 15.000).
pub fn leggi_tabella(dati: &[u8], nome_file: &str, anno: i32) -> Result<Vec<ModelloAci>, String> {
    let mut out = Vec::new();
    for foglio in leggi_xlsx(dati)? {
        let mut colonne: Option<[usize; 4]> = None;
        let alim = {
            // prima il nome del file (un tipo per file), poi quello del foglio
            let a = alimentazione(nome_file);
            if a.is_empty() { alimentazione(&foglio.nome) } else { a }
        };
        for riga in &foglio.righe {
            let cerca = |p: &dyn Fn(&str) -> bool| riga.iter().position(|c| p(&c.to_uppercase()));
            if let (Some(id), Some(marca), Some(modello), Some(costo)) = (
                cerca(&|c| c.starts_with("ID")),
                cerca(&|c| c.trim() == "MARCA"),
                cerca(&|c| c.trim() == "MODELLO"),
                cerca(&|c| c.contains("COSTO") && c.contains("KM")),
            ) {
                colonne = Some([id, marca, modello, costo]);
                continue;
            }
            let Some([ci, cm, cmo, cc]) = colonne else { continue };
            let cella = |i: usize| riga.get(i).map(|s| s.trim()).unwrap_or("");
            let id = cella(ci);
            let Some(costo) = decimillesimi(cella(cc)) else { continue };
            if id.is_empty() || cella(cmo).is_empty() {
                continue;
            }
            out.push(ModelloAci {
                anno,
                id: id.trim_end_matches(".0").to_string(),
                marca: cella(cm).to_string(),
                modello: cella(cmo).split_whitespace().collect::<Vec<_>>().join(" "),
                alimentazione: alim.clone(),
                euro_km_10000: costo,
            });
        }
    }
    if out.is_empty() {
        return Err(format!("{nome_file}: nessun modello trovato (la tabella è cambiata?)"));
    }
    Ok(out)
}

/// Il sito dell'ACI rifiuta i programmi che non si presentano come un browser.
const AGENTE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

/// Scarica un file (binario) con curl.
pub fn scarica_file(url: &str) -> Result<Vec<u8>, String> {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new("curl");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c
        .args(["-s", "-L", "--fail", "--max-time", "60", "-A", AGENTE, "-H", "Accept-Language: it-IT,it;q=0.9", url])
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!("{url}: non raggiungibile"));
    }
    Ok(out.stdout)
}

/// Scarica le tabelle di un anno (`None`: il più recente sulla pagina).
/// Restituisce l'anno, i modelli e i file che non si sono letti.
pub fn scarica_tabelle(pagina: &str, anno: Option<i32>) -> Result<(i32, Vec<ModelloAci>, Vec<String>), String> {
    let html = String::from_utf8_lossy(&scarica_file(pagina)?).to_string();
    let link = link_tabelle(&html, pagina);
    let anno = match anno {
        Some(a) => a,
        None => link.iter().map(|(a, _)| *a).max().ok_or("nella pagina non ci sono file Excel delle tabelle ACI")?,
    };
    let mut modelli = Vec::new();
    let mut errori = Vec::new();
    for (_, url) in link.iter().filter(|(a, _)| *a == anno) {
        let nome = url.rsplit('/').next().unwrap_or(url);
        match scarica_file(url).and_then(|d| leggi_tabella(&d, nome, anno)) {
            Ok(m) => modelli.extend(m),
            Err(e) => errori.push(e),
        }
    }
    if modelli.is_empty() {
        return Err(format!("nessuna tabella ACI {anno} letta{}", if errori.is_empty() { String::new() } else { format!(": {}", errori.join("; ")) }));
    }
    Ok((anno, modelli, errori))
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn nomi_e_link() {
        assert_eq!(anno_nel_nome("Autoveicoli-BZ-IN-2026.xlsx"), Some(2026));
        assert_eq!(anno_nel_nome("Fringe_Benefit_2023.xlsx"), Some(2023));
        assert_eq!(anno_nel_nome("tabella.xlsx"), None);
        assert_eq!(alimentazione("Autoveicoli-GA-OUT-2026.xlsx"), "Gasolio (fuori produzione)");
        assert_eq!(alimentazione("Autoveicoli-IBR-BZ-IN-2026.xlsx"), "Ibrido benzina");
        assert_eq!(alimentazione("Autoveicoli-BZ-GPL-e-IBR-BZ-GPL-IN-2026.xlsx"), "Benzina-GPL");
        assert_eq!(alimentazione("Autoveicoli-Plug-in-OUT-2026.xlsx"), "Ibrido plug-in (fuori produzione)");
        let html = r#"<a href="https://aci.gov.it//app/uploads/2025/12/Autoveicoli-BZ-IN-2026.xlsx">Benzina</a>
            <a href='/app/uploads/2026/01/Fringe-Benefit-2025.xlsx'>2025</a> <a href="/servizio/altro/">x</a>
            <a href="https://aci.gov.it//app/uploads/2024/06/Fringe_Benefit_2022.xls">2022</a>"#;
        let l = link_tabelle(html, PAGINA_PREDEFINITA);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], (2026, "https://aci.gov.it//app/uploads/2025/12/Autoveicoli-BZ-IN-2026.xlsx".to_string()));
        assert_eq!(l[1], (2025, "https://aci.gov.it/app/uploads/2026/01/Fringe-Benefit-2025.xlsx".to_string()));
    }

    #[test]
    fn tabelle_vere() {
        let cartella = "/mnt/user-data/uploads/AppNoteSpese";
        let Ok(dati) = std::fs::read(format!("{cartella}/Autoveicoli-BZ-IN-2026.xlsx")) else { return };
        let m = leggi_tabella(&dati, "Autoveicoli-BZ-IN-2026.xlsx", 2026).unwrap();
        let giulia = &m[0];
        assert_eq!((giulia.id.as_str(), giulia.marca.as_str(), giulia.euro_km_10000), ("23383", "ALFA ROMEO", 9011));
        assert_eq!(giulia.alimentazione, "Benzina");
        assert!(m.iter().any(|x| x.modello.starts_with("KAMIQ 1.0 TSI 95CV") && x.euro_km_10000 == 4637));
        let d = std::fs::read(format!("{cartella}/Autoveicoli-IBR-BZ-IN-2026.xlsx")).unwrap();
        assert_eq!(leggi_tabella(&d, "Autoveicoli-IBR-BZ-IN-2026.xlsx", 2026).unwrap()[0].alimentazione, "Ibrido benzina");
        for f in ["Autoveicoli-GA-IN-2026.xlsx", "Autoveicoli-GA-OUT-2026.xlsx", "Autoveicoli-IBR-BZ-IN-2026.xlsx"] {
            let d = std::fs::read(format!("{cartella}/{f}")).unwrap();
            let m = leggi_tabella(&d, f, 2026).unwrap();
            assert!(m.len() > 20, "{f}: {}", m.len());
            println!("{f}: {} modelli, primo {:?}", m.len(), m[0]);
        }
    }
}
