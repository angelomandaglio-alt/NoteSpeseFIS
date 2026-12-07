//! Scrittura di JPEG baseline (YCbCr 4:2:0, tabelle standard).
//!
//! Serve per la **copia leggera** delle foto dei giustificativi: la foto
//! originale del telefono (3–5 MB) resta intatta come prova, mentre nel PDF
//! della nota spese va una copia ridotta di poche centinaia di kB.

use crate::immagine::Immagine;

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

const Q_LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const Q_CROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_CROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_VAL: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
const AC_LUMA_VAL: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5,
    0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2,
    0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];

const AC_CROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
const AC_CROMA_VAL: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0,
    0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26,
    0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
    0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3,
    0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda,
    0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8,
    0xf9, 0xfa,
];

/// Codici di Huffman: per ogni simbolo (codice, lunghezza).
struct Huffman([(u16, u8); 256]);

impl Huffman {
    fn new(bits: &[u8; 16], valori: &[u8]) -> Huffman {
        let mut t = [(0u16, 0u8); 256];
        let mut codice = 0u16;
        let mut k = 0;
        for (l, &n) in bits.iter().enumerate() {
            for _ in 0..n {
                t[valori[k] as usize] = (codice, l as u8 + 1);
                codice += 1;
                k += 1;
            }
            codice <<= 1;
        }
        Huffman(t)
    }
}

struct Bit {
    out: Vec<u8>,
    acc: u32,
    n: u32,
}

impl Bit {
    fn scrivi(&mut self, valore: u32, lunghezza: u8) {
        if lunghezza == 0 {
            return;
        }
        self.acc = (self.acc << lunghezza) | (valore & ((1 << lunghezza) - 1));
        self.n += lunghezza as u32;
        while self.n >= 8 {
            let b = (self.acc >> (self.n - 8)) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0);
            }
            self.n -= 8;
        }
        self.acc &= (1 << self.n) - 1;
    }

    fn fine(&mut self) {
        if self.n > 0 {
            let r = 8 - self.n;
            self.scrivi((1 << r) - 1, r as u8);
        }
    }
}

fn categoria(v: i32) -> (u8, u32) {
    let a = v.unsigned_abs();
    let n = (32 - a.leading_zeros()) as u8;
    let bits = if v < 0 { (v - 1) as u32 } else { v as u32 };
    (n, bits)
}

fn tabella_q(base: &[u16; 64], qualita: u8) -> [u16; 64] {
    let q = qualita.clamp(1, 100) as u32;
    let s = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut t = [0u16; 64];
    for i in 0..64 {
        t[i] = ((base[i] as u32 * s + 50) / 100).clamp(1, 255) as u16;
    }
    t
}

/// Coseni della DCT: `C[x][u] = c(u) · cos((2x+1)uπ/16) / 2`.
fn coseni() -> [[f32; 8]; 8] {
    let mut c = [[0f32; 8]; 8];
    for (x, riga) in c.iter_mut().enumerate() {
        for (u, v) in riga.iter_mut().enumerate() {
            let cu = if u == 0 { std::f32::consts::FRAC_1_SQRT_2 } else { 1.0 };
            *v = cu * ((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI / 16.0).cos() / 2.0;
        }
    }
    c
}

struct Codificatore {
    cos: [[f32; 8]; 8],
    q: [[u16; 64]; 2],
    dc: [Huffman; 2],
    ac: [Huffman; 2],
    bit: Bit,
}

impl Codificatore {
    fn blocco(&mut self, b: &[f32; 64], t: usize, prec: &mut i32) {
        // DCT separabile: righe, poi colonne
        let mut tmp = [0f32; 64];
        for y in 0..8 {
            for u in 0..8 {
                let mut s = 0.0;
                for x in 0..8 {
                    s += b[y * 8 + x] * self.cos[x][u];
                }
                tmp[y * 8 + u] = s;
            }
        }
        let mut z = [0i32; 64];
        for u in 0..8 {
            for v in 0..8 {
                let mut s = 0.0;
                for y in 0..8 {
                    s += tmp[y * 8 + u] * self.cos[y][v];
                }
                let i = v * 8 + u;
                z[i] = (s / self.q[t][i] as f32).round() as i32;
            }
        }
        // DC
        let diff = z[0] - *prec;
        *prec = z[0];
        let (n, bits) = categoria(diff);
        let (c, l) = self.dc[t].0[n as usize];
        self.bit.scrivi(c as u32, l);
        self.bit.scrivi(bits, n);
        // AC
        let mut zeri = 0;
        for &pos in &ZIGZAG[1..] {
            let v = z[pos];
            if v == 0 {
                zeri += 1;
                continue;
            }
            while zeri >= 16 {
                let (c, l) = self.ac[t].0[0xF0];
                self.bit.scrivi(c as u32, l);
                zeri -= 16;
            }
            let (n, bits) = categoria(v);
            let (c, l) = self.ac[t].0[(zeri << 4 | n as usize) & 0xFF];
            self.bit.scrivi(c as u32, l);
            self.bit.scrivi(bits, n);
            zeri = 0;
        }
        if zeri > 0 {
            let (c, l) = self.ac[t].0[0];
            self.bit.scrivi(c as u32, l);
        }
    }
}

fn segmento(out: &mut Vec<u8>, marcatore: u8, dati: &[u8]) {
    out.extend_from_slice(&[0xFF, marcatore]);
    out.extend_from_slice(&((dati.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(dati);
}

/// Codifica un'immagine in JPEG baseline (`qualita` 1–100). Le parti
/// trasparenti diventano bianche.
pub fn codifica(img: &Immagine, qualita: u8) -> Vec<u8> {
    let (w, h) = (img.larghezza.max(1) as usize, img.altezza.max(1) as usize);
    // YCbCr a piena risoluzione
    let mut yy = vec![0f32; w * h];
    let mut cb = vec![0f32; w * h];
    let mut cr = vec![0f32; w * h];
    for i in 0..(w * h).min(img.rgba.len() / 4) {
        let p = &img.rgba[i * 4..i * 4 + 4];
        let a = p[3] as f32 / 255.0;
        let [r, g, b] = [0, 1, 2].map(|k| p[k] as f32 * a + 255.0 * (1.0 - a));
        yy[i] = 0.299 * r + 0.587 * g + 0.114 * b - 128.0;
        cb[i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
        cr[i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
    }
    let qy = tabella_q(&Q_LUMA, qualita);
    let qc = tabella_q(&Q_CROMA, qualita);

    let mut out = vec![0xFF, 0xD8];
    segmento(&mut out, 0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    let mut dqt = Vec::with_capacity(130);
    for (id, q) in [(0u8, &qy), (1, &qc)] {
        dqt.push(id);
        dqt.extend(ZIGZAG.iter().map(|&i| q[i] as u8));
    }
    segmento(&mut out, 0xDB, &dqt);
    let mut sof = vec![8];
    sof.extend_from_slice(&(h as u16).to_be_bytes());
    sof.extend_from_slice(&(w as u16).to_be_bytes());
    sof.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    segmento(&mut out, 0xC0, &sof);
    let mut dht = Vec::new();
    for (classe, bits, val) in [
        (0x00u8, &DC_LUMA_BITS, &DC_VAL[..]),
        (0x10, &AC_LUMA_BITS, &AC_LUMA_VAL[..]),
        (0x01, &DC_CROMA_BITS, &DC_VAL[..]),
        (0x11, &AC_CROMA_BITS, &AC_CROMA_VAL[..]),
    ] {
        let n: usize = bits.iter().map(|&b| b as usize).sum();
        dht.push(classe);
        dht.extend_from_slice(bits);
        dht.extend_from_slice(&val[..n]);
    }
    segmento(&mut out, 0xC4, &dht);
    segmento(&mut out, 0xDA, &[3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);

    let mut c = Codificatore {
        cos: coseni(),
        q: [qy, qc],
        dc: [Huffman::new(&DC_LUMA_BITS, &DC_VAL), Huffman::new(&DC_CROMA_BITS, &DC_VAL)],
        ac: [Huffman::new(&AC_LUMA_BITS, &AC_LUMA_VAL), Huffman::new(&AC_CROMA_BITS, &AC_CROMA_VAL)],
        bit: Bit { out: Vec::with_capacity(w * h / 4), acc: 0, n: 0 },
    };
    let px = |piano: &[f32], x: usize, y: usize| piano[y.min(h - 1) * w + x.min(w - 1)];
    let mut prec = [0i32; 3];
    let mut b = [0f32; 64];
    for my in (0..h).step_by(16) {
        for mx in (0..w).step_by(16) {
            for (bx, by) in [(0, 0), (8, 0), (0, 8), (8, 8)] {
                for y in 0..8 {
                    for x in 0..8 {
                        b[y * 8 + x] = px(&yy, mx + bx + x, my + by + y);
                    }
                }
                c.blocco(&b, 0, &mut prec[0]);
            }
            for (k, piano) in [&cb, &cr].into_iter().enumerate() {
                for y in 0..8 {
                    for x in 0..8 {
                        let (sx, sy) = (mx + 2 * x, my + 2 * y);
                        b[y * 8 + x] = (px(piano, sx, sy)
                            + px(piano, sx + 1, sy)
                            + px(piano, sx, sy + 1)
                            + px(piano, sx + 1, sy + 1))
                            / 4.0;
                    }
                }
                c.blocco(&b, 1, &mut prec[k + 1]);
            }
        }
    }
    c.bit.fine();
    out.extend_from_slice(&c.bit.out);
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabelle_complete() {
        assert_eq!(AC_LUMA_BITS.iter().map(|&b| b as usize).sum::<usize>(), 162);
        assert_eq!(AC_CROMA_BITS.iter().map(|&b| b as usize).sum::<usize>(), 162);
    }

    #[test]
    fn codifica_e_rilegge() {
        // sfumatura con un rettangolo scuro, dimensioni non multiple di 16
        let (w, h) = (101u32, 67u32);
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let dentro = (20..60).contains(&x) && (10..40).contains(&y);
                let v = if dentro { 30 } else { (x * 2 + y) as u8 };
                rgba.extend_from_slice(&[v, 255 - v, (y * 3) as u8, 255]);
            }
        }
        let img = Immagine { larghezza: w, altezza: h, rgba };
        let jpg = codifica(&img, 90);
        let back = crate::jpeg::decode(&jpg).expect("il JPEG scritto si rilegge");
        assert_eq!((back.width, back.height), (w, h));
        let errore: f64 = img
            .rgba
            .iter()
            .zip(back.pixels.iter())
            .enumerate()
            .filter(|(i, _)| i % 4 != 3)
            .map(|(_, (a, b))| (*a as f64 - *b as f64).abs())
            .sum::<f64>()
            / (w * h * 3) as f64;
        assert!(errore < 6.0, "errore medio {errore}");
        if std::env::var("NOTESPESE_PDF").is_ok() {
            std::fs::write("/tmp/prova_codifica.jpg", &jpg).unwrap();
        }
    }
}
