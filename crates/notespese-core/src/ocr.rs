//! Lettura del testo delle foto con **Tesseract** (programma esterno,
//! installato sul PC; sul telefono si userà il lettore di Android).
//!
//! La foto si prepara prima:
//! * girata come nel giustificativo, in grigio, portata a circa 2400 pixel
//!   sul lato lungo (ingrandita se piccola);
//! * una seconda copia in **bianco e nero** con soglia locale (media su
//!   31×31 pixel meno 15), che sulla carta termica legge righe che in grigio
//!   si perdono (per esempio il totale del San Carlo).
//!
//! Le due letture si passano insieme a [`crate::lettura::estrai`].

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::immagine::Immagine;

/// Tesseract trovato sul computer, con le lingue installate.
#[derive(Debug, Clone)]
pub struct Tesseract {
    pub programma: PathBuf,
    pub lingue: Vec<String>,
    /// C'è il riconoscimento dell'alfabeto (`osd`): la lingua si sceglie
    /// dallo scontrino, non solo dal paese scritto nella spesa.
    pub osd: bool,
}

fn comando(programma: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(programma);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: niente finestra nera
    }
    c
}

/// Dove si cerca Tesseract (oltre al percorso scelto nelle impostazioni).
fn candidati() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("tesseract")];
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Ok(p) = std::env::var(var) {
            v.push(Path::new(&p).join("Tesseract-OCR").join("tesseract.exe"));
        }
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA") {
        v.push(
            Path::new(&p)
                .join("Programs")
                .join("Tesseract-OCR")
                .join("tesseract.exe"),
        );
        v.push(Path::new(&p).join("Tesseract-OCR").join("tesseract.exe"));
    }
    v.push(PathBuf::from(
        r"C:\Program Files\Tesseract-OCR\tesseract.exe",
    ));
    v.push(PathBuf::from("/usr/bin/tesseract"));
    v.push(PathBuf::from("/usr/local/bin/tesseract"));
    v
}

impl Tesseract {
    /// Cerca Tesseract: prima `percorso` (impostazioni), poi i posti soliti.
    pub fn trova(percorso: Option<&str>) -> Option<Tesseract> {
        let mut c = Vec::new();
        if let Some(p) = percorso.filter(|p| !p.trim().is_empty()) {
            c.push(PathBuf::from(p.trim()));
        }
        c.extend(candidati());
        c.into_iter().find_map(|p| {
            let out = comando(&p).arg("--list-langs").output().ok()?;
            if !out.status.success() {
                return None;
            }
            let testo = String::from_utf8_lossy(&out.stdout).to_string()
                + &String::from_utf8_lossy(&out.stderr);
            let tutte: Vec<String> = testo
                .lines()
                .skip_while(|l| !l.contains("languages"))
                .skip(1)
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            let osd = tutte.iter().any(|l| l == "osd");
            let lingue = tutte.into_iter().filter(|l| l != "osd").collect();
            Some(Tesseract {
                programma: p,
                lingue,
                osd,
            })
        })
    }

    /// Lingue da usare per uno scontrino di quel paese (solo quelle installate).
    pub fn lingue_per(&self, paese: &str) -> String {
        self.lingue_tra(lingue_paese(paese))
    }

    fn lingue_tra(&self, scelte: &[&str]) -> String {
        let mut v: Vec<&str> = scelte.to_vec();
        v.push("eng");
        v.dedup();
        let v: Vec<&str> = v
            .into_iter()
            .filter(|l| self.lingue.iter().any(|x| x == l))
            .collect();
        if v.is_empty() {
            self.lingue.first().cloned().unwrap_or_else(|| "eng".into())
        } else {
            v.join("+")
        }
    }

    /// Alfabeto dello scontrino (Cyrillic, Arabic, Latin…), se Tesseract lo
    /// riconosce con abbastanza sicurezza.
    fn alfabeto(&self, png: &[u8]) -> Option<String> {
        if !self.osd {
            return None;
        }
        let testo = self.esegui(png, &["--psm", "0"]).ok()?;
        let valore = |chiave: &str| {
            testo
                .lines()
                .find_map(|l| l.strip_prefix(chiave).map(|v| v.trim().to_string()))
        };
        let fiducia: f32 = valore("Script confidence:")?.parse().ok()?;
        (fiducia >= 1.0).then(|| valore("Script:")).flatten()
    }

    /// Legge il testo di un'immagine già preparata (PNG).
    fn leggi_png(&self, png: &[u8], lingue: &str) -> Result<String, String> {
        self.esegui(png, &["-l", lingue, "--psm", "4"])
    }

    fn esegui(&self, png: &[u8], opzioni: &[&str]) -> Result<String, String> {
        let file = std::env::temp_dir().join(format!("notespese_ocr_{}.png", crate::id::nuovo()));
        std::fs::write(&file, png).map_err(|e| e.to_string())?;
        let out = comando(&self.programma)
            .arg(&file)
            .arg("stdout")
            .args(opzioni)
            .output();
        let _ = std::fs::remove_file(&file);
        let out = out.map_err(|e| format!("Tesseract: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Tesseract: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }

    /// Le due letture della foto (in grigio e in bianco e nero), girata di
    /// `quarti` × 90° in senso orario.
    pub fn leggi(&self, dati: &[u8], quarti: u8, paese: &str) -> Result<Vec<String>, String> {
        let img = Immagine::decodifica(dati).map_err(|e| format!("foto non leggibile: {e}"))?;
        let (grigio, bn) = prepara(&img.ruota(quarti));
        let bn = bn.png();
        // la lingua dall'alfabeto dello scontrino (uno scontrino in cirillico
        // si legge in russo anche se nella spesa il paese non è ancora giusto)
        let lingue = match self.alfabeto(&bn).as_deref() {
            Some("Cyrillic") if !lingue_paese(paese).contains(&"rus") => self.lingue_tra(&["rus"]),
            Some("Arabic") if !lingue_paese(paese).contains(&"ara") => self.lingue_tra(&["ara"]),
            Some("Japanese") => self.lingue_tra(&["jpn"]),
            Some("Han") => self.lingue_tra(&["chi_sim"]),
            Some("Hangul") => self.lingue_tra(&["kor"]),
            Some("Devanagari") => self.lingue_tra(&["hin"]),
            Some("Greek") => self.lingue_tra(&["ell"]),
            Some("Latin")
                if lingue_paese(paese)
                    .iter()
                    .any(|l| ["rus", "ara", "jpn", "chi_sim", "kor", "hin", "ell"].contains(l)) =>
            {
                self.lingue_tra(&["ita", "fra", "deu", "spa"])
            }
            _ => self.lingue_per(paese),
        };
        let grigio_png = grigio.png();
        let mut testi = vec![
            self.leggi_png(&grigio_png, &lingue)?,
            self.leggi_png(&bn, &lingue)?,
        ];
        // data non trovata: si rileggono da sole, solo cifre, le righe con l'ora
        // o con la parola «data» (spesso la data è sbiadita accanto all'ora)
        let refs: Vec<&str> = testi.iter().map(String::as_str).collect();
        if crate::lettura::estrai(&refs, &crate::lettura::Contesto::default())
            .data
            .is_none()
        {
            let righe = self.righe_data(&grigio_png, &lingue, &grigio);
            if !righe.is_empty() {
                testi.push(righe);
            }
        }
        Ok(testi)
    }

    /// Rilettura delle righe dove di solito c'è la data: quelle con un'ora
    /// (12:34) o con «data / date / дата…». Ogni riga si ritaglia su tutta la
    /// larghezza, si ingrandisce e si legge come una riga sola di cifre.
    fn righe_data(&self, png: &[u8], lingue: &str, img: &Immagine) -> String {
        let Ok(tsv) = self.esegui(png, &["-l", lingue, "--psm", "4", "tsv"]) else {
            return String::new();
        };
        // riga → (sinistra, alto, larghezza, altezza, testo)
        let mut righe: Vec<((u32, u32, u32), [u32; 4], String)> = Vec::new();
        for l in tsv.lines().skip(1) {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 12 {
                continue;
            }
            let n = |i: usize| c[i].trim().parse::<u32>().unwrap_or(0);
            let chiave = (n(2), n(3), n(4));
            match n(0) {
                4 => righe.push((chiave, [n(6), n(7), n(8), n(9)], String::new())),
                5 => {
                    if let Some(r) = righe.iter_mut().rev().find(|r| r.0 == chiave) {
                        r.2.push(' ');
                        r.2.push_str(c[11].trim());
                    }
                }
                _ => {}
            }
        }
        let scelte: Vec<[u32; 4]> = righe
            .into_iter()
            .filter(|(_, _, t)| ha_ora(t) || parola_data(t))
            .map(|(_, b, _)| b)
            .take(4)
            .collect();
        let mut out = String::new();
        for [sx, top, larg, alto] in scelte {
            // un po' di margine: la data spesso è a sinistra, sbiadita e non vista
            let (mx, my) = (alto * 3, alto / 4 + 2);
            let (x0, x1) = (sx.saturating_sub(mx), (sx + larg + alto).min(img.larghezza));
            let (y0, y1) = (top.saturating_sub(my), (top + alto + my).min(img.altezza));
            if y1 <= y0 + 4 || x1 <= x0 + 4 {
                continue;
            }
            let pezzo = ritaglia(img, x0, y0, x1, y1);
            // più grandezze e lingue: ogni lettura sbaglia cifre diverse
            let w = pezzo.larghezza;
            let grande = ingrandisci(&pezzo, 2);
            // anche con i tratti ingrossati (i punti della stampante si uniscono:
            // lo «0» col puntino dentro non diventa «9») e in bianco e nero
            let copie = [
                pezzo.miniatura(w / 2),
                pezzo.miniatura(w * 3 / 4),
                ingrossa(&pezzo),
                ingrossa(&grande),
                prepara(&pezzo).1,
                grande,
            ];
            for c in copie.iter().chain(std::iter::once(&pezzo)) {
                let png = c.png();
                for l in ["eng", lingue] {
                    let r = self.esegui(&png, &["-l", l, "--psm", "7"]);
                    if let Ok(t) = r {
                        let t = t.trim();
                        if !t.is_empty() {
                            out.push_str(t);
                            out.push('\n');
                        }
                    }
                    if l == lingue {
                        break;
                    }
                }
            }
        }
        out
    }
}

/// C'è un'ora (12:34) nella riga.
fn ha_ora(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    (1..c.len().saturating_sub(2)).any(|i| {
        c[i] == ':'
            && c[i - 1].is_ascii_digit()
            && c[i + 1].is_ascii_digit()
            && c[i + 2].is_ascii_digit()
    })
}

/// La riga nomina la data.
fn parola_data(t: &str) -> bool {
    let t = t.to_lowercase();
    ["data", "date", "datum", "fecha", "дата", "tarih", "datë"]
        .iter()
        .any(|p| t.contains(p))
}

/// Tratti scuri più grossi (minimo su 3×3 pixel, immagine in grigio).
fn ingrossa(img: &Immagine) -> Immagine {
    let (w, h) = (img.larghezza as usize, img.altezza as usize);
    let mut rgba = img.rgba.clone();
    for y in 0..h {
        for x in 0..w {
            let mut v = 255u8;
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    v = v.min(img.rgba[(yy * w + xx) * 4]);
                }
            }
            rgba[(y * w + x) * 4..(y * w + x) * 4 + 3].copy_from_slice(&[v, v, v]);
        }
    }
    Immagine { larghezza: img.larghezza, altezza: img.altezza, rgba }
}

/// Pezzo rettangolare dell'immagine (x0..x1, y0..y1).
fn ritaglia(img: &Immagine, x0: u32, y0: u32, x1: u32, y1: u32) -> Immagine {
    let w = img.larghezza as usize;
    let mut rgba = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
    for y in y0 as usize..y1 as usize {
        rgba.extend_from_slice(&img.rgba[(y * w + x0 as usize) * 4..(y * w + x1 as usize) * 4]);
    }
    Immagine {
        larghezza: x1 - x0,
        altezza: y1 - y0,
        rgba,
    }
}

/// Lingue di Tesseract per paese.
fn lingue_paese(paese: &str) -> &'static [&'static str] {
    match paese {
        "IT" | "SM" | "VA" => &["ita"],
        "FR" | "BE" | "LU" | "MC" | "MA" | "TN" | "DZ" => &["fra"],
        "CH" => &["deu", "fra", "ita"],
        "DE" | "AT" => &["deu"],
        "ES" | "MX" | "AR" | "CL" | "CO" | "PE" | "VE" | "UY" | "EC" => &["spa"],
        "PT" | "BR" => &["por"],
        "NL" => &["nld"],
        "PL" => &["pol"],
        "CZ" => &["ces"],
        "HU" => &["hun"],
        "RO" => &["ron"],
        "GR" => &["ell"],
        "SE" => &["swe"],
        "NO" => &["nor"],
        "DK" => &["dan"],
        "FI" => &["fin"],
        "TR" => &["tur"],
        "RU" | "BY" | "KZ" | "UA" => &["rus"],
        "AE" | "SA" | "QA" | "KW" | "BH" | "OM" | "EG" | "JO" => &["ara"],
        "IN" => &["hin"],
        "JP" => &["jpn"],
        "CN" => &["chi_sim"],
        "KR" => &["kor"],
        _ => &[],
    }
}

/// Copia in grigio (lato lungo circa 2400 pixel) e copia in bianco e nero.
pub fn prepara(img: &Immagine) -> (Immagine, Immagine) {
    let lato = img.larghezza.max(img.altezza);
    let base = if lato > 2400 {
        img.miniatura(2400)
    } else if lato < 1400 {
        ingrandisci(img, 2)
    } else {
        img.clone()
    };
    let (w, h) = (base.larghezza as usize, base.altezza as usize);
    let g: Vec<u8> = base
        .rgba
        .chunks_exact(4)
        .map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8)
        .collect();
    let grigio = Immagine {
        larghezza: w as u32,
        altezza: h as u32,
        rgba: g.iter().flat_map(|&v| [v, v, v, 255]).collect(),
    };
    // soglia locale con l'immagine integrale
    let mut integ = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut riga = 0u64;
        for x in 0..w {
            riga += g[y * w + x] as u64;
            integ[(y + 1) * (w + 1) + x + 1] = integ[y * (w + 1) + x + 1] + riga;
        }
    }
    let r = 15usize;
    let mut bn = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let s = integ[y1 * (w + 1) + x1] + integ[y0 * (w + 1) + x0]
                - integ[y0 * (w + 1) + x1]
                - integ[y1 * (w + 1) + x0];
            let n = ((y1 - y0) * (x1 - x0)) as u64;
            let soglia = (s / n) as i32 - 15;
            let v = if (g[y * w + x] as i32) > soglia {
                255
            } else {
                0
            };
            bn.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let bn = Immagine {
        larghezza: w as u32,
        altezza: h as u32,
        rgba: bn,
    };
    (grigio, bn)
}

/// Ingrandimento bilineare di `k` volte (foto piccole: Tesseract legge meglio).
fn ingrandisci(img: &Immagine, k: u32) -> Immagine {
    let (w, h) = (img.larghezza as usize, img.altezza as usize);
    let (nw, nh) = (w * k as usize, h * k as usize);
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let fy = ((y as f32 + 0.5) / k as f32 - 0.5).max(0.0);
        let (y0, ty) = (fy as usize, fy.fract());
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..nw {
            let fx = ((x as f32 + 0.5) / k as f32 - 0.5).max(0.0);
            let (x0, tx) = (fx as usize, fx.fract());
            let x1 = (x0 + 1).min(w - 1);
            for c in 0..4 {
                let p = |xx: usize, yy: usize| img.rgba[(yy * w + xx) * 4 + c] as f32;
                let v = p(x0, y0) * (1.0 - tx) * (1.0 - ty)
                    + p(x1, y0) * tx * (1.0 - ty)
                    + p(x0, y1) * (1.0 - tx) * ty
                    + p(x1, y1) * tx * ty;
                out[(y * nw + x) * 4 + c] = v.round() as u8;
            }
        }
    }
    Immagine {
        larghezza: nw as u32,
        altezza: nh as u32,
        rgba: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prova con le foto vere (cartella in `NOTESPESE_SCONTRINI`), se
    /// Tesseract c'è: stampa i dati estratti.
    #[test]
    fn scontrini_veri() {
        let Ok(dir) = std::env::var("NOTESPESE_SCONTRINI") else {
            return;
        };
        let Some(t) = Tesseract::trova(None) else {
            return;
        };
        let ctx = crate::lettura::Contesto {
            paese: "GB".into(),
            valuta: "GBP".into(),
            dal: crate::data::Data::new(2026, 11, 30),
            al: crate::data::Data::new(2026, 12, 11),
            categorie: vec![
                ("Pranzo".into(), "ristorante restaurant".into()),
                ("Cena".into(), "ristorante restaurant".into()),
            ],
            oggi: std::env::var("NS_OGGI")
                .ok()
                .and_then(|_| crate::data::Data::new(2026, 12, 5)),
        };
        let mut voci: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        voci.sort();
        for p in voci {
            let dati = std::fs::read(&p).unwrap();
            let inizio = std::time::Instant::now();
            let testi = t
                .leggi(&dati, crate::immagine::orientamento_exif(&dati), "GB")
                .unwrap();
            if std::env::var("NS_TESTO").is_ok() {
                for t in &testi {
                    println!("-----\n{t}");
                }
            }
            if std::env::var("NS_RIGHE").is_ok() {
                let img = Immagine::decodifica(&dati)
                    .unwrap()
                    .ruota(crate::immagine::orientamento_exif(&dati));
                let (g, _) = prepara(&img);
                println!("RIGHE:\n{}", t.righe_data(&g.png(), "rus+eng", &g));
            }
            let refs: Vec<&str> = testi.iter().map(String::as_str).collect();
            let d = crate::lettura::estrai(&refs, &ctx);
            println!(
                "{} ({:.1} s): {}",
                p.display(),
                inizio.elapsed().as_secs_f32(),
                d.riassunto()
            );
        }
    }
}
