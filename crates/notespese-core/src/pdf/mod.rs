//! Classe [`DocumentoPdf`]: scrittura dei PDF delle stampe (da PERES).
//!
//! * coordinate in **millimetri**, origine in alto a sinistra;
//! * testi con l'Arial di Windows incorporato (solo i glifi usati), quindi
//!   anche russo e simboli come © e ®; senza Arial si usa l'Helvetica del PDF;
//! * rettangoli, linee, colori, immagini PNG e JPEG (le foto uguali si
//!   incorporano una volta sola).

pub mod ttf;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use crate::immagine::{info_jpeg, Formato, Immagine};
pub use ttf::FontTtf;

/// Colore RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colore(pub u8, pub u8, pub u8);

impl Colore {
    pub const NERO: Colore = Colore(0, 0, 0);
    pub const BIANCO: Colore = Colore(255, 255, 255);
    pub const GRIGIO: Colore = Colore(120, 120, 120);
    pub const GRIGIO_CHIARO: Colore = Colore(225, 225, 225);
    /// Blu FIS del logo.
    pub const BLU_FIS: Colore = Colore(0, 90, 160);
    pub const AZZURRO_FIS: Colore = Colore(170, 200, 235);

    fn pdf(self) -> String {
        format!(
            "{:.3} {:.3} {:.3}",
            self.0 as f32 / 255.0,
            self.1 as f32 / 255.0,
            self.2 as f32 / 255.0
        )
    }
}

const MM: f32 = 72.0 / 25.4;

/// Larghezze Helvetica 32..126 (per quando manca l'Arial).
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Carattere usato nel documento (normale o grassetto).
struct Carattere {
    ttf: Option<FontTtf>,
    usati: BTreeSet<u16>,
    unicode: BTreeMap<u16, char>,
}

impl Carattere {
    fn larghezza_char(&self, c: char, grassetto: bool) -> f32 {
        match &self.ttf {
            Some(f) => {
                let g = f.glifo(c);
                f.larghezza(g)
            }
            None => {
                let u = c as u32;
                let w = if (32..127).contains(&u) {
                    HELVETICA[(u - 32) as usize] as f32
                } else {
                    556.0
                };
                w * if grassetto { 1.06 } else { 1.0 }
            }
        }
    }

    /// Testo codificato per l'operatore `Tj`.
    fn codifica(&mut self, testo: &str) -> String {
        match &self.ttf {
            Some(f) => {
                let mut s = String::from("<");
                for c in testo.chars() {
                    let g = f.glifo(c);
                    let g = if g == 0 { f.glifo('?') } else { g };
                    self.usati.insert(g);
                    self.unicode.entry(g).or_insert(c);
                    let _ = write!(s, "{g:04X}");
                }
                s.push('>');
                s
            }
            None => {
                let mut s = String::from("(");
                for c in testo.chars() {
                    let b = cp1252(c).unwrap_or(b'?');
                    match b {
                        b'(' | b')' | b'\\' => {
                            s.push('\\');
                            s.push(b as char);
                        }
                        32..=126 => s.push(b as char),
                        _ => {
                            let _ = write!(s, "\\{b:03o}");
                        }
                    }
                }
                s.push(')');
                s
            }
        }
    }
}

fn cp1252(c: char) -> Option<u8> {
    let u = c as u32;
    if u < 0x80 || (0xA0..=0xFF).contains(&u) {
        return Some(u as u8);
    }
    let t = [
        ('€', 0x80),
        ('‚', 0x82),
        ('„', 0x84),
        ('…', 0x85),
        ('‘', 0x91),
        ('’', 0x92),
        ('“', 0x93),
        ('”', 0x94),
        ('•', 0x95),
        ('–', 0x96),
        ('—', 0x97),
        ('™', 0x99),
    ];
    t.iter().find(|(k, _)| *k == c).map(|(_, v)| *v)
}

struct ImmaginePdf {
    larghezza: u32,
    altezza: u32,
    /// `/DCTDecode` (JPEG così com'è) o `/FlateDecode` (RGB compresso).
    jpeg: bool,
    componenti: u8,
    dati: Vec<u8>,
    alfa: Option<Vec<u8>>,
}

/// Documento PDF in costruzione.
pub struct DocumentoPdf {
    /// Dimensioni della pagina in mm.
    pub larghezza: f32,
    pub altezza: f32,
    pagine: Vec<String>,
    font: [Carattere; 2],
    immagini: Vec<ImmaginePdf>,
    gia_viste: HashMap<u64, Option<usize>>,
    corrente: Option<usize>,
    pub titolo: String,
}

impl DocumentoPdf {
    /// A4 verticale o orizzontale. Cerca l'Arial di Windows.
    pub fn a4(orizzontale: bool) -> DocumentoPdf {
        Self::con_font(
            orizzontale,
            ttf::carattere_di_sistema(false),
            ttf::carattere_di_sistema(true),
        )
    }

    pub fn con_font(
        orizzontale: bool,
        normale: Option<FontTtf>,
        grassetto: Option<FontTtf>,
    ) -> DocumentoPdf {
        let (w, h) = if orizzontale {
            (297.0, 210.0)
        } else {
            (210.0, 297.0)
        };
        // se manca il grassetto si usa il normale (e viceversa)
        let grassetto = grassetto.or_else(|| normale.clone());
        DocumentoPdf {
            larghezza: w,
            altezza: h,
            pagine: Vec::new(),
            font: [
                Carattere {
                    ttf: normale,
                    usati: BTreeSet::new(),
                    unicode: BTreeMap::new(),
                },
                Carattere {
                    ttf: grassetto,
                    usati: BTreeSet::new(),
                    unicode: BTreeMap::new(),
                },
            ],
            immagini: Vec::new(),
            gia_viste: HashMap::new(),
            corrente: None,
            titolo: String::new(),
        }
    }

    /// Nuova pagina (le operazioni seguenti vanno su questa).
    pub fn nuova_pagina(&mut self) {
        self.pagine.push(String::new());
        self.corrente = None;
    }

    pub fn numero_pagine(&self) -> usize {
        self.pagine.len()
    }

    /// Sceglie la pagina su cui disegnare (da 0), per esempio per scrivere
    /// "pagina 1/3" alla fine. `nuova_pagina` torna all'ultima.
    pub fn vai_a_pagina(&mut self, i: usize) {
        if i < self.pagine.len() {
            self.corrente = Some(i);
        }
    }

    fn pagina(&mut self) -> &mut String {
        if self.pagine.is_empty() {
            self.pagine.push(String::new());
        }
        let n = self
            .corrente
            .filter(|&i| i < self.pagine.len())
            .unwrap_or(self.pagine.len() - 1);
        &mut self.pagine[n]
    }

    // ------------------------------------------------------------------
    // misure dei testi
    // ------------------------------------------------------------------

    /// Larghezza di un testo in mm.
    pub fn larghezza_testo(&self, testo: &str, dimensione: f32, grassetto: bool) -> f32 {
        let f = &self.font[grassetto as usize];
        let w: f32 = testo.chars().map(|c| f.larghezza_char(c, grassetto)).sum();
        w / 1000.0 * dimensione / MM
    }

    /// Divide un testo in righe larghe al massimo `larghezza` mm (rispetta gli a capo).
    pub fn a_capo(
        &self,
        testo: &str,
        larghezza: f32,
        dimensione: f32,
        grassetto: bool,
    ) -> Vec<String> {
        let mut righe = Vec::new();
        for par in testo.split('\n') {
            let mut riga = String::new();
            for parola in par.split(' ') {
                let prova = if riga.is_empty() {
                    parola.to_string()
                } else {
                    format!("{riga} {parola}")
                };
                if self.larghezza_testo(&prova, dimensione, grassetto) <= larghezza
                    || riga.is_empty()
                {
                    riga = prova;
                } else {
                    righe.push(std::mem::take(&mut riga));
                    riga = parola.to_string();
                }
                // parola più lunga della riga: si spezza
                while self.larghezza_testo(&riga, dimensione, grassetto) > larghezza
                    && riga.chars().count() > 1
                {
                    let mut taglio = String::new();
                    for c in riga.chars() {
                        if self.larghezza_testo(&format!("{taglio}{c}"), dimensione, grassetto)
                            > larghezza
                            && !taglio.is_empty()
                        {
                            break;
                        }
                        taglio.push(c);
                    }
                    let resto: String = riga.chars().skip(taglio.chars().count()).collect();
                    if resto.is_empty() {
                        break;
                    }
                    righe.push(taglio);
                    riga = resto;
                }
            }
            righe.push(riga.trim_end().to_string());
        }
        while righe.len() > 1 && righe.last().map(|r| r.is_empty()).unwrap_or(false) {
            righe.pop();
        }
        righe
    }

    /// Taglia con "…" per stare in `larghezza` mm.
    pub fn adatta(&self, testo: &str, larghezza: f32, dimensione: f32, grassetto: bool) -> String {
        if self.larghezza_testo(testo, dimensione, grassetto) <= larghezza {
            return testo.to_string();
        }
        let mut s: String = testo.to_string();
        while !s.is_empty()
            && self.larghezza_testo(&format!("{s}…"), dimensione, grassetto) > larghezza
        {
            s.pop();
        }
        format!("{s}…")
    }

    // ------------------------------------------------------------------
    // disegno
    // ------------------------------------------------------------------

    /// Testo con la linea di base a `y` mm dall'alto.
    pub fn testo(
        &mut self,
        x: f32,
        y: f32,
        dimensione: f32,
        grassetto: bool,
        colore: Colore,
        testo: &str,
    ) {
        if testo.is_empty() {
            return;
        }
        let codificato = self.font[grassetto as usize].codifica(testo);
        let h = self.altezza;
        let nome = if grassetto { "F2" } else { "F1" };
        let p = self.pagina();
        let _ = writeln!(
            p,
            "BT {} rg /{nome} {dimensione:.2} Tf {:.2} {:.2} Td {codificato} Tj ET",
            colore.pdf(),
            x * MM,
            (h - y) * MM
        );
    }

    /// Testo allineato a destra (finisce a `x`).
    pub fn testo_destra(
        &mut self,
        x: f32,
        y: f32,
        dimensione: f32,
        grassetto: bool,
        colore: Colore,
        testo: &str,
    ) {
        let w = self.larghezza_testo(testo, dimensione, grassetto);
        self.testo(x - w, y, dimensione, grassetto, colore, testo);
    }

    /// Testo centrato su `x`.
    pub fn testo_centro(
        &mut self,
        x: f32,
        y: f32,
        dimensione: f32,
        grassetto: bool,
        colore: Colore,
        testo: &str,
    ) {
        let w = self.larghezza_testo(testo, dimensione, grassetto);
        self.testo(x - w / 2.0, y, dimensione, grassetto, colore, testo);
    }

    /// Rettangolo pieno e/o bordato.
    pub fn rettangolo(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        riempi: Option<Colore>,
        bordo: Option<(Colore, f32)>,
    ) {
        let a = self.altezza;
        let p = self.pagina();
        let r = format!(
            "{:.2} {:.2} {:.2} {:.2} re",
            x * MM,
            (a - y - h) * MM,
            w * MM,
            h * MM
        );
        match (riempi, bordo) {
            (Some(f), Some((c, lw))) => {
                let _ = writeln!(p, "{} rg {} RG {:.2} w {r} B", f.pdf(), c.pdf(), lw * MM);
            }
            (Some(f), None) => {
                let _ = writeln!(p, "{} rg {r} f", f.pdf());
            }
            (None, Some((c, lw))) => {
                let _ = writeln!(p, "{} RG {:.2} w {r} S", c.pdf(), lw * MM);
            }
            (None, None) => {}
        }
    }

    /// Linea (spessore in mm).
    pub fn linea(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, spessore: f32, colore: Colore) {
        let a = self.altezza;
        let p = self.pagina();
        let _ = writeln!(
            p,
            "{} RG {:.2} w {:.2} {:.2} m {:.2} {:.2} l S",
            colore.pdf(),
            spessore * MM,
            x0 * MM,
            (a - y0) * MM,
            x1 * MM,
            (a - y1) * MM
        );
    }

    /// Registra un'immagine (PNG o JPEG); `None` se non si può leggere.
    pub fn aggiungi_immagine(&mut self, dati: &[u8]) -> Option<usize> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        dati.hash(&mut h);
        let k = h.finish();
        if let Some(v) = self.gia_viste.get(&k) {
            return *v;
        }
        let r = self.prepara_immagine(dati);
        self.gia_viste.insert(k, r);
        r
    }

    fn prepara_immagine(&mut self, dati: &[u8]) -> Option<usize> {
        let img = match Formato::di(dati) {
            Formato::Jpeg => {
                let (w, h, c) = info_jpeg(dati)?;
                if c != 1 && c != 3 {
                    // CMYK e simili: si decodifica
                    let d = Immagine::decodifica(dati).ok()?;
                    rgb(d)
                } else {
                    ImmaginePdf {
                        larghezza: w,
                        altezza: h,
                        jpeg: true,
                        componenti: c,
                        dati: dati.to_vec(),
                        alfa: None,
                    }
                }
            }
            Formato::Png => {
                let d = Immagine::decodifica(dati).ok()?;
                // le foto molto grandi si riducono: il PDF resta leggero
                let d = if d.larghezza > 400 || d.altezza > 400 {
                    d.miniatura(400)
                } else {
                    d
                };
                rgb(d)
            }
            Formato::Sconosciuto => return None,
        };
        self.immagini.push(img);
        Some(self.immagini.len() - 1)
    }

    /// Proporzioni (larghezza/altezza) di un'immagine registrata.
    pub fn proporzioni(&self, id: usize) -> f32 {
        self.immagini
            .get(id)
            .map(|i| i.larghezza as f32 / i.altezza.max(1) as f32)
            .unwrap_or(1.0)
    }

    /// Disegna un'immagine dentro il riquadro, centrata e senza deformarla.
    pub fn immagine(&mut self, id: usize, x: f32, y: f32, w: f32, h: f32) {
        if id >= self.immagini.len() {
            return;
        }
        let k = self.proporzioni(id);
        let (mut iw, mut ih) = (w, w / k);
        if ih > h {
            ih = h;
            iw = h * k;
        }
        let (ix, iy) = (x + (w - iw) / 2.0, y + (h - ih) / 2.0);
        let a = self.altezza;
        let p = self.pagina();
        let _ = writeln!(
            p,
            "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /Im{id} Do Q",
            iw * MM,
            ih * MM,
            ix * MM,
            (a - iy - ih) * MM
        );
    }

    /// Come [`immagine`](Self::immagine), ma girata di `quarti` × 90° in senso
    /// orario (le foto dei telefoni che non si riescono a decodificare).
    pub fn immagine_ruotata(&mut self, id: usize, x: f32, y: f32, w: f32, h: f32, quarti: u8) {
        let q = quarti % 4;
        if q == 0 {
            return self.immagine(id, x, y, w, h);
        }
        if id >= self.immagini.len() {
            return;
        }
        let mut k = self.proporzioni(id);
        if q % 2 == 1 {
            k = 1.0 / k;
        }
        let (mut iw, mut ih) = (w, w / k);
        if ih > h {
            ih = h;
            iw = h * k;
        }
        let (bx, by) = ((x + (w - iw) / 2.0) * MM, (self.altezza - (y + (h - ih) / 2.0) - ih) * MM);
        let (bw, bh) = (iw * MM, ih * MM);
        let m = match q {
            1 => [0.0, -bh, bw, 0.0, bx, by + bh],
            2 => [-bw, 0.0, 0.0, -bh, bx + bw, by + bh],
            _ => [0.0, bh, -bw, 0.0, bx + bw, by],
        };
        let p = self.pagina();
        let _ = writeln!(
            p,
            "q {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} cm /Im{id} Do Q",
            m[0], m[1], m[2], m[3], m[4], m[5]
        );
    }

    // ------------------------------------------------------------------
    // file
    // ------------------------------------------------------------------

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut oggetti: Vec<Vec<u8>> = Vec::new();
        // 1 catalogo, 2 pagine, 3 info: si riempiono alla fine
        oggetti.push(Vec::new());
        oggetti.push(Vec::new());
        oggetti.push(Vec::new());
        let aggiungi = |o: Vec<u8>, ogg: &mut Vec<Vec<u8>>| -> usize {
            ogg.push(o);
            ogg.len()
        };
        // font
        let mut font_ref = [0usize; 2];
        for (i, f) in self.font.iter().enumerate() {
            font_ref[i] = match &f.ttf {
                None => aggiungi(
                    format!(
                        "<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>",
                        if i == 1 { "Helvetica-Bold" } else { "Helvetica" }
                    )
                    .into_bytes(),
                    &mut oggetti,
                ),
                Some(t) => {
                    let sub = t.sottoinsieme(&f.usati);
                    let file = aggiungi(flusso(&format!("/Length1 {}", sub.len()), &sub, true), &mut oggetti);
                    let scala = 1000.0 / t.unita_em.max(1) as f32;
                    let nome = format!("PERES{}+{}", if i == 1 { "B" } else { "A" }, t.nome.replace(' ', ""));
                    let descr = aggiungi(
                        format!(
                            "<< /Type /FontDescriptor /FontName /{nome} /Flags 32 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV {} /FontFile2 {file} 0 R >>",
                            (t.riquadro[0] as f32 * scala) as i32,
                            (t.riquadro[1] as f32 * scala) as i32,
                            (t.riquadro[2] as f32 * scala) as i32,
                            (t.riquadro[3] as f32 * scala) as i32,
                            (t.ascendente as f32 * scala) as i32,
                            (t.discendente as f32 * scala) as i32,
                            (t.ascendente as f32 * scala * 0.7) as i32,
                            if i == 1 { 140 } else { 80 }
                        )
                        .into_bytes(),
                        &mut oggetti,
                    );
                    let mut w = String::from("[");
                    for g in &f.usati {
                        let _ = write!(w, " {g} [{:.0}]", t.larghezza(*g));
                    }
                    w.push_str(" ]");
                    let cid = aggiungi(
                        format!(
                            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{nome} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {descr} 0 R /DW 500 /W {w} /CIDToGIDMap /Identity >>"
                        )
                        .into_bytes(),
                        &mut oggetti,
                    );
                    let cmap = to_unicode(&f.unicode);
                    let tu = aggiungi(flusso("", cmap.as_bytes(), true), &mut oggetti);
                    aggiungi(
                        format!(
                            "<< /Type /Font /Subtype /Type0 /BaseFont /{nome} /Encoding /Identity-H /DescendantFonts [{cid} 0 R] /ToUnicode {tu} 0 R >>"
                        )
                        .into_bytes(),
                        &mut oggetti,
                    )
                }
            };
        }
        // immagini
        let mut img_ref = Vec::new();
        for im in &self.immagini {
            let smask = im.alfa.as_ref().map(|a| {
                aggiungi(
                    flusso(
                        &format!(
                            "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8",
                            im.larghezza, im.altezza
                        ),
                        a,
                        true,
                    ),
                    &mut oggetti,
                )
            });
            let cs = if im.componenti == 1 {
                "/DeviceGray"
            } else {
                "/DeviceRGB"
            };
            let extra = smask
                .map(|s| format!(" /SMask {s} 0 R"))
                .unwrap_or_default();
            let dict = format!(
                "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {cs} /BitsPerComponent 8{extra}{}",
                im.larghezza,
                im.altezza,
                if im.jpeg { " /Filter /DCTDecode" } else { "" }
            );
            img_ref.push(aggiungi(flusso(&dict, &im.dati, !im.jpeg), &mut oggetti));
        }
        let mut risorse = format!(
            "<< /Font << /F1 {} 0 R /F2 {} 0 R >>",
            font_ref[0], font_ref[1]
        );
        if !img_ref.is_empty() {
            risorse.push_str(" /XObject <<");
            for (i, r) in img_ref.iter().enumerate() {
                let _ = write!(risorse, " /Im{i} {r} 0 R");
            }
            risorse.push_str(" >>");
        }
        risorse.push_str(" >>");
        let mut kids = Vec::new();
        let pagine: Vec<&String> = if self.pagine.is_empty() {
            vec![]
        } else {
            self.pagine.iter().collect()
        };
        let vuota = String::new();
        let pagine = if pagine.is_empty() {
            vec![&vuota]
        } else {
            pagine
        };
        for c in pagine {
            let cont = aggiungi(flusso("", c.as_bytes(), true), &mut oggetti);
            kids.push(aggiungi(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources {risorse} /Contents {cont} 0 R >>",
                    self.larghezza * MM,
                    self.altezza * MM
                )
                .into_bytes(),
                &mut oggetti,
            ));
        }
        oggetti[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
        oggetti[1] = format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.iter()
                .map(|k| format!("{k} 0 R"))
                .collect::<Vec<_>>()
                .join(" "),
            kids.len()
        )
        .into_bytes();
        oggetti[2] = format!(
            "<< /Producer (Note Spese FIS {}) /Title {} >>",
            crate::APP_VERSION,
            testo_pdf(&self.titolo)
        )
        .into_bytes();

        let mut out = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offs = Vec::new();
        for (i, o) in oggetti.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", oggetti.len() + 1).as_bytes(),
        );
        for o in offs {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                oggetti.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

fn rgb(d: Immagine) -> ImmaginePdf {
    let mut dati = Vec::with_capacity((d.larghezza * d.altezza * 3) as usize);
    let mut alfa = Vec::with_capacity((d.larghezza * d.altezza) as usize);
    for p in d.rgba.chunks_exact(4) {
        dati.extend_from_slice(&p[..3]);
        alfa.push(p[3]);
    }
    let trasparente = alfa.iter().any(|&a| a < 255);
    ImmaginePdf {
        larghezza: d.larghezza,
        altezza: d.altezza,
        jpeg: false,
        componenti: 3,
        dati,
        alfa: trasparente.then_some(alfa),
    }
}

/// Oggetto flusso (compresso se `comprimi`).
fn flusso(dict: &str, dati: &[u8], comprimi: bool) -> Vec<u8> {
    let (corpo, filtro) = if comprimi {
        (crate::deflate::zlib(dati), " /Filter /FlateDecode")
    } else {
        (dati.to_vec(), "")
    };
    let mut o = format!("<< {dict} /Length {}{filtro} >>\nstream\n", corpo.len()).into_bytes();
    o.extend_from_slice(&corpo);
    o.extend_from_slice(b"\nendstream");
    o
}

/// Testo PDF in UTF-16 (per titolo e metadati).
fn testo_pdf(s: &str) -> String {
    let mut h = String::from("<FEFF");
    for u in s.encode_utf16() {
        let _ = write!(h, "{u:04X}");
    }
    h.push('>');
    h
}

fn to_unicode(m: &BTreeMap<u16, char>) -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let v: Vec<(&u16, &char)> = m.iter().collect();
    for blocco in v.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", blocco.len());
        for (g, c) in blocco {
            let mut u = String::new();
            let mut buf = [0u16; 2];
            for x in c.encode_utf16(&mut buf) {
                let _ = write!(u, "{x:04X}");
            }
            let _ = writeln!(s, "<{g:04X}> <{u}>");
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documento() {
        let mut d = DocumentoPdf::a4(true);
        d.titolo = "Prova".into();
        d.nuova_pagina();
        d.testo(
            10.0,
            20.0,
            12.0,
            true,
            Colore::BLU_FIS,
            "Colonnine luminose – ZONA ©",
        );
        d.testo(10.0, 30.0, 10.0, false, Colore::NERO, "Световые колонны");
        d.rettangolo(
            10.0,
            40.0,
            50.0,
            10.0,
            Some(Colore::GRIGIO_CHIARO),
            Some((Colore::NERO, 0.2)),
        );
        let img = Immagine {
            larghezza: 2,
            altezza: 2,
            rgba: vec![255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 0, 0, 0, 0],
        };
        let id = d.aggiungi_immagine(&img.png()).unwrap();
        assert_eq!(d.aggiungi_immagine(&img.png()), Some(id));
        d.immagine(id, 100.0, 40.0, 20.0, 20.0);
        d.nuova_pagina();
        d.vai_a_pagina(0);
        d.testo(10.0, 200.0, 8.0, false, Colore::GRIGIO, "1/2");
        let b = d.to_bytes();
        assert!(b.starts_with(b"%PDF-1.5"));
        let righe = d.a_capo(
            "Selettore luminoso bianco a due posizioni\nPulsante",
            30.0,
            9.0,
            false,
        );
        assert!(righe.len() >= 3);
        if std::env::var("PERES_PDF_OUT").is_ok() {
            std::fs::write("/tmp/prova.pdf", &b).unwrap();
        }
    }

    #[test]
    fn immagine_girata() {
        // 30×10 con un angolo rosso in alto a sinistra
        let img = Immagine {
            larghezza: 30,
            altezza: 10,
            rgba: (0..300)
                .flat_map(|i| if i % 30 < 6 && i / 30 < 4 { [255, 0, 0, 255] } else { [0, 0, 255, 255] })
                .collect(),
        };
        let mut d = DocumentoPdf::a4(false);
        d.nuova_pagina();
        let id = d.aggiungi_immagine(&img.png()).unwrap();
        for q in 0..4u8 {
            d.immagine_ruotata(id, 10.0 + q as f32 * 48.0, 20.0, 40.0, 40.0, q);
        }
        let b = d.to_bytes();
        assert!(b.starts_with(b"%PDF"));
        if std::env::var("NOTESPESE_PDF").is_ok() {
            std::fs::write("/tmp/girate.pdf", &b).unwrap();
        }
    }
}
