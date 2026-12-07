//! Classe [`FontTtf`]: lettura di un carattere TrueType (Arial di Windows) per
//! scrivere nei PDF anche in russo, con il sottoinsieme dei soli glifi usati.

use std::collections::{BTreeMap, BTreeSet, HashMap};

fn u16be(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2)
        .map(|s| u16::from_be_bytes([s[0], s[1]]))
        .unwrap_or(0)
}
fn i16be(b: &[u8], i: usize) -> i16 {
    u16be(b, i) as i16
}
fn u32be(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .unwrap_or(0)
}

/// Carattere TrueType letto.
#[derive(Debug, Clone)]
pub struct FontTtf {
    pub nome: String,
    dati: Vec<u8>,
    tabelle: BTreeMap<String, (usize, usize)>,
    pub unita_em: u16,
    pub ascendente: i16,
    pub discendente: i16,
    pub riquadro: [i16; 4],
    mappa: HashMap<u32, u16>,
    larghezze: Vec<u16>,
    num_glifi: u16,
    loca_lunga: bool,
}

impl FontTtf {
    pub fn leggi(dati: Vec<u8>, nome: &str) -> Result<FontTtf, String> {
        let ver = u32be(&dati, 0);
        if ver != 0x0001_0000 && ver != 0x7472_7565 {
            return Err("non è un carattere TrueType".into());
        }
        let n = u16be(&dati, 4) as usize;
        let mut tabelle = BTreeMap::new();
        for i in 0..n {
            let r = 12 + i * 16;
            let tag = String::from_utf8_lossy(&dati[r..r + 4]).into_owned();
            let off = u32be(&dati, r + 8) as usize;
            let len = u32be(&dati, r + 12) as usize;
            if off + len > dati.len() {
                return Err("carattere rovinato".into());
            }
            tabelle.insert(tag, (off, len));
        }
        let t = |n: &str| {
            tabelle
                .get(n)
                .copied()
                .ok_or_else(|| format!("tabella {n} mancante"))
        };
        let (head, _) = t("head")?;
        let (hhea, _) = t("hhea")?;
        let (maxp, _) = t("maxp")?;
        let (hmtx, _) = t("hmtx")?;
        let (cmap, _) = t("cmap")?;
        t("glyf")?;
        t("loca")?;
        let unita_em = u16be(&dati, head + 18);
        let riquadro = [
            i16be(&dati, head + 36),
            i16be(&dati, head + 38),
            i16be(&dati, head + 40),
            i16be(&dati, head + 42),
        ];
        let loca_lunga = i16be(&dati, head + 50) == 1;
        let ascendente = i16be(&dati, hhea + 4);
        let discendente = i16be(&dati, hhea + 6);
        let num_hmetrics = u16be(&dati, hhea + 34) as usize;
        let num_glifi = u16be(&dati, maxp + 4);
        let mut larghezze = Vec::with_capacity(num_glifi as usize);
        let mut ultima = 0;
        for g in 0..num_glifi as usize {
            if g < num_hmetrics {
                ultima = u16be(&dati, hmtx + g * 4);
            }
            larghezze.push(ultima);
        }
        // cmap: formato 12 (completo) o 4 (BMP), Unicode
        let mut mappa = HashMap::new();
        let nsub = u16be(&dati, cmap + 2) as usize;
        let mut scelta: Option<(usize, u16)> = None;
        for i in 0..nsub {
            let r = cmap + 4 + i * 8;
            let (pid, eid) = (u16be(&dati, r), u16be(&dati, r + 2));
            let off = cmap + u32be(&dati, r + 4) as usize;
            let fmt = u16be(&dati, off);
            let unicode = pid == 0 || (pid == 3 && (eid == 1 || eid == 10));
            if unicode && (fmt == 12 || (fmt == 4 && scelta.map(|s| s.1 != 12).unwrap_or(true))) {
                scelta = Some((off, fmt));
            }
        }
        let (off, fmt) = scelta.ok_or("cmap Unicode mancante")?;
        if fmt == 4 {
            let segx2 = u16be(&dati, off + 6) as usize;
            let ends = off + 14;
            let starts = ends + segx2 + 2;
            let deltas = starts + segx2;
            let ranges = deltas + segx2;
            for s in 0..segx2 / 2 {
                let end = u16be(&dati, ends + s * 2) as u32;
                let start = u16be(&dati, starts + s * 2) as u32;
                let delta = u16be(&dati, deltas + s * 2);
                let ro = u16be(&dati, ranges + s * 2) as usize;
                if start == 0xFFFF {
                    continue;
                }
                for c in start..=end {
                    let g = if ro == 0 {
                        (c as u16).wrapping_add(delta)
                    } else {
                        let p = ranges + s * 2 + ro + (c - start) as usize * 2;
                        let g = u16be(&dati, p);
                        if g == 0 {
                            0
                        } else {
                            g.wrapping_add(delta)
                        }
                    };
                    if g != 0 {
                        mappa.insert(c, g);
                    }
                }
            }
        } else {
            let ngroups = u32be(&dati, off + 12) as usize;
            for i in 0..ngroups {
                let r = off + 16 + i * 12;
                let (s, e, g) = (u32be(&dati, r), u32be(&dati, r + 4), u32be(&dati, r + 8));
                for c in s..=e.min(s + 0x10000) {
                    mappa.insert(c, (g + c - s) as u16);
                }
            }
        }
        Ok(FontTtf {
            nome: nome.to_string(),
            dati,
            tabelle,
            unita_em,
            ascendente,
            discendente,
            riquadro,
            mappa,
            larghezze,
            num_glifi,
            loca_lunga,
        })
    }

    /// Glifo di un carattere (0 = mancante).
    pub fn glifo(&self, c: char) -> u16 {
        self.mappa.get(&(c as u32)).copied().unwrap_or(0)
    }

    /// Larghezza di un glifo in millesimi di em.
    pub fn larghezza(&self, g: u16) -> f32 {
        self.larghezze.get(g as usize).copied().unwrap_or(0) as f32 * 1000.0
            / self.unita_em.max(1) as f32
    }

    fn tabella(&self, n: &str) -> &[u8] {
        match self.tabelle.get(n) {
            Some(&(o, l)) => &self.dati[o..o + l],
            None => &[],
        }
    }

    fn loca(&self, g: usize) -> (usize, usize) {
        let l = self.tabella("loca");
        if self.loca_lunga {
            (u32be(l, g * 4) as usize, u32be(l, g * 4 + 4) as usize)
        } else {
            (
                u16be(l, g * 2) as usize * 2,
                u16be(l, g * 2 + 2) as usize * 2,
            )
        }
    }

    /// File TrueType con i soli glifi usati (gli altri vuoti, gli id restano uguali).
    pub fn sottoinsieme(&self, usati: &BTreeSet<u16>) -> Vec<u8> {
        let glyf = self.tabella("glyf");
        // aggiunge i componenti dei glifi composti
        let mut tutti: BTreeSet<u16> = usati.clone();
        tutti.insert(0);
        let mut da_vedere: Vec<u16> = tutti.iter().copied().collect();
        while let Some(g) = da_vedere.pop() {
            let (a, b) = self.loca(g as usize);
            if b <= a || b > glyf.len() {
                continue;
            }
            let gd = &glyf[a..b];
            if i16be(gd, 0) >= 0 {
                continue;
            }
            let mut p = 10;
            loop {
                let flags = u16be(gd, p);
                let comp = u16be(gd, p + 2);
                if tutti.insert(comp) {
                    da_vedere.push(comp);
                }
                p += 4;
                p += if flags & 1 != 0 { 4 } else { 2 };
                if flags & 8 != 0 {
                    p += 2;
                } else if flags & 0x40 != 0 {
                    p += 4;
                } else if flags & 0x80 != 0 {
                    p += 8;
                }
                if flags & 0x20 == 0 || p >= gd.len() {
                    break;
                }
            }
        }
        let mut nuovo_glyf = Vec::new();
        let mut nuova_loca = Vec::with_capacity((self.num_glifi as usize + 1) * 4);
        for g in 0..self.num_glifi as usize {
            nuova_loca.extend_from_slice(&(nuovo_glyf.len() as u32).to_be_bytes());
            if tutti.contains(&(g as u16)) {
                let (a, b) = self.loca(g);
                if b > a && b <= glyf.len() {
                    nuovo_glyf.extend_from_slice(&glyf[a..b]);
                    while nuovo_glyf.len() % 4 != 0 {
                        nuovo_glyf.push(0);
                    }
                }
            }
        }
        nuova_loca.extend_from_slice(&(nuovo_glyf.len() as u32).to_be_bytes());
        let mut head = self.tabella("head").to_vec();
        if head.len() >= 52 {
            head[50] = 0;
            head[51] = 1; // loca lunga
            head[8..12].copy_from_slice(&[0, 0, 0, 0]);
        }
        let tenere = [
            "OS/2", "cmap", "cvt ", "fpgm", "head", "hhea", "hmtx", "maxp", "name", "post", "prep",
            "glyf", "loca",
        ];
        let mut tab: Vec<(String, Vec<u8>)> = Vec::new();
        for t in tenere {
            let d = match t {
                "glyf" => nuovo_glyf.clone(),
                "loca" => nuova_loca.clone(),
                "head" => head.clone(),
                _ => {
                    if !self.tabelle.contains_key(t) {
                        continue;
                    }
                    self.tabella(t).to_vec()
                }
            };
            tab.push((t.to_string(), d));
        }
        tab.sort_by(|a, b| a.0.cmp(&b.0));
        let n = tab.len() as u16;
        let mut es = 0u16;
        while (1u16 << (es + 1)) <= n {
            es += 1;
        }
        let sr = (1u16 << es) * 16;
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&n.to_be_bytes());
        out.extend_from_slice(&sr.to_be_bytes());
        out.extend_from_slice(&es.to_be_bytes());
        out.extend_from_slice(&(n * 16 - sr).to_be_bytes());
        let mut offset = 12 + 16 * tab.len();
        let mut corpo = Vec::new();
        for (t, d) in &tab {
            let mut sum = 0u32;
            for ch in d.chunks(4) {
                let mut w = [0u8; 4];
                w[..ch.len()].copy_from_slice(ch);
                sum = sum.wrapping_add(u32::from_be_bytes(w));
            }
            out.extend_from_slice(t.as_bytes());
            out.extend_from_slice(&sum.to_be_bytes());
            out.extend_from_slice(&(offset as u32).to_be_bytes());
            out.extend_from_slice(&(d.len() as u32).to_be_bytes());
            corpo.extend_from_slice(d);
            while corpo.len() % 4 != 0 {
                corpo.push(0);
            }
            offset = 12 + 16 * tab.len() + corpo.len();
        }
        out.extend_from_slice(&corpo);
        out
    }
}

/// Cerca un carattere di sistema: Arial su Windows, Liberation/DejaVu su Linux.
pub fn carattere_di_sistema(grassetto: bool) -> Option<FontTtf> {
    let mut candidati: Vec<std::path::PathBuf> = Vec::new();
    let win = std::env::var("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| "C:\\Windows".into());
    let (a, l, d) = if grassetto {
        (
            "arialbd.ttf",
            "LiberationSans-Bold.ttf",
            "DejaVuSans-Bold.ttf",
        )
    } else {
        ("arial.ttf", "LiberationSans-Regular.ttf", "DejaVuSans.ttf")
    };
    candidati.push(win.join("Fonts").join(a));
    candidati.push(format!("/usr/share/fonts/truetype/liberation/{l}").into());
    candidati.push(format!("/usr/share/fonts/truetype/dejavu/{d}").into());
    for c in candidati {
        if let Ok(b) = std::fs::read(&c) {
            if let Ok(f) = FontTtf::leggi(b, if grassetto { "Arial-Bold" } else { "Arial" }) {
                return Some(f);
            }
        }
    }
    None
}
