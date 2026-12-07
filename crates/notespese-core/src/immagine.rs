//! Classe [`Immagine`]: foto dei dispositivi (PNG o JPEG).

use crate::png::Rgba;

/// Formato di un file immagine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    Png,
    Jpeg,
    Sconosciuto,
}

impl Formato {
    pub fn di(dati: &[u8]) -> Formato {
        if dati.starts_with(&[0x89, b'P', b'N', b'G']) {
            Formato::Png
        } else if dati.starts_with(&[0xFF, 0xD8]) {
            Formato::Jpeg
        } else {
            Formato::Sconosciuto
        }
    }

    pub fn estensione(self) -> &'static str {
        match self {
            Formato::Png => "png",
            Formato::Jpeg => "jpg",
            Formato::Sconosciuto => "bin",
        }
    }
}

/// Immagine decodificata (RGBA, righe dall'alto).
#[derive(Debug, Clone, PartialEq)]
pub struct Immagine {
    pub larghezza: u32,
    pub altezza: u32,
    pub rgba: Vec<u8>,
}

impl Immagine {
    /// Decodifica PNG o JPEG.
    pub fn decodifica(dati: &[u8]) -> Result<Immagine, String> {
        let r: Rgba = match Formato::di(dati) {
            Formato::Png => crate::png::decode(dati).map_err(|e| e.to_string())?,
            Formato::Jpeg => crate::jpeg::decode(dati).map_err(|e| e.to_string())?,
            Formato::Sconosciuto => {
                return Err("formato non riconosciuto (servono PNG o JPEG)".into())
            }
        };
        Ok(Immagine {
            larghezza: r.width,
            altezza: r.height,
            rgba: r.pixels,
        })
    }

    /// Copia ridotta che sta in `max` × `max` (media dei pixel: niente scalettature).
    pub fn miniatura(&self, max: u32) -> Immagine {
        let (w, h) = (self.larghezza.max(1), self.altezza.max(1));
        if w <= max && h <= max {
            return self.clone();
        }
        let k = max as f64 / w.max(h) as f64;
        let nw = ((w as f64 * k).round() as u32).max(1);
        let nh = ((h as f64 * k).round() as u32).max(1);
        let mut out = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            let y0 = (y as u64 * h as u64 / nh as u64) as u32;
            let y1 = (((y + 1) as u64 * h as u64 / nh as u64) as u32)
                .max(y0 + 1)
                .min(h);
            for x in 0..nw {
                let x0 = (x as u64 * w as u64 / nw as u64) as u32;
                let x1 = (((x + 1) as u64 * w as u64 / nw as u64) as u32)
                    .max(x0 + 1)
                    .min(w);
                let mut acc = [0u64; 4];
                let mut n = 0u64;
                for yy in y0..y1 {
                    for xx in x0..x1 {
                        let i = ((yy * w + xx) * 4) as usize;
                        let a = self.rgba[i + 3] as u64;
                        // media pesata con l'alfa (i bordi trasparenti non diventano neri)
                        acc[0] += self.rgba[i] as u64 * a;
                        acc[1] += self.rgba[i + 1] as u64 * a;
                        acc[2] += self.rgba[i + 2] as u64 * a;
                        acc[3] += a;
                        n += 1;
                    }
                }
                let o = ((y * nw + x) * 4) as usize;
                if acc[3] > 0 {
                    out[o] = (acc[0] / acc[3]) as u8;
                    out[o + 1] = (acc[1] / acc[3]) as u8;
                    out[o + 2] = (acc[2] / acc[3]) as u8;
                }
                out[o + 3] = (acc[3] / n.max(1)) as u8;
            }
        }
        Immagine {
            larghezza: nw,
            altezza: nh,
            rgba: out,
        }
    }

    /// `true` se ci sono pixel trasparenti.
    pub fn ha_trasparenza(&self) -> bool {
        self.rgba.chunks_exact(4).any(|p| p[3] < 255)
    }

    /// Codifica in PNG (RGBA 8 bit).
    pub fn png(&self) -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, tipo: &[u8; 4], dati: &[u8]) {
            out.extend_from_slice(&(dati.len() as u32).to_be_bytes());
            let mut c = tipo.to_vec();
            c.extend_from_slice(dati);
            out.extend_from_slice(&c);
            out.extend_from_slice(&crate::deflate::crc32(&c).to_be_bytes());
        }
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&self.larghezza.to_be_bytes());
        ihdr.extend_from_slice(&self.altezza.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        let riga = self.larghezza as usize * 4;
        let mut raw = Vec::with_capacity((riga + 1) * self.altezza as usize);
        for y in 0..self.altezza as usize {
            raw.push(0);
            raw.extend_from_slice(&self.rgba[y * riga..(y + 1) * riga]);
        }
        chunk(&mut out, b"IDAT", &crate::deflate::zlib(&raw));
        chunk(&mut out, b"IEND", &[]);
        out
    }

    /// Foto pronta per il database: se è molto grande la si riduce (lato
    /// massimo `max`) e si salva in PNG; altrimenti si tengono i byte originali.
    pub fn prepara_foto(dati: Vec<u8>, max: u32) -> Result<Vec<u8>, String> {
        let img = Immagine::decodifica(&dati)?;
        if img.larghezza <= max && img.altezza <= max {
            return Ok(dati);
        }
        let m = img.miniatura(max);
        // un JPEG grande resta più piccolo come JPEG originale che come PNG ridotto?
        let png = m.png();
        if Formato::di(&dati) == Formato::Jpeg && dati.len() < png.len() {
            return Ok(dati);
        }
        Ok(png)
    }
}

impl Immagine {
    /// Gira l'immagine di `quarti` × 90° in senso orario.
    pub fn ruota(&self, quarti: u8) -> Immagine {
        let q = quarti % 4;
        if q == 0 {
            return self.clone();
        }
        let (w, h) = (self.larghezza as usize, self.altezza as usize);
        let (nw, nh) = if q % 2 == 1 { (h, w) } else { (w, h) };
        let mut out = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (nx, ny) = match q {
                    1 => (h - 1 - y, x),
                    2 => (w - 1 - x, h - 1 - y),
                    _ => (y, w - 1 - x),
                };
                let s = (y * w + x) * 4;
                let d = (ny * nw + nx) * 4;
                out[d..d + 4].copy_from_slice(&self.rgba[s..s + 4]);
            }
        }
        Immagine {
            larghezza: nw as u32,
            altezza: nh as u32,
            rgba: out,
        }
    }

    /// Copia leggera di una foto (per il PDF e l'invio): girata di
    /// `quarti` × 90°, lato massimo `max` pixel, in JPEG. `None` se la foto
    /// non si riesce a leggere (per esempio un JPEG progressivo).
    pub fn copia_leggera(dati: &[u8], quarti: u8, max: u32, qualita: u8) -> Option<Vec<u8>> {
        let img = Immagine::decodifica(dati).ok()?;
        let img = img.miniatura(max).ruota(quarti);
        Some(crate::jpeg_codifica::codifica(&img, qualita))
    }
}

/// Orientamento scritto dal telefono nell'EXIF di un JPEG, in quarti di giro
/// orari da applicare per vederla dritta (0 se non c'è).
pub fn orientamento_exif(dati: &[u8]) -> u8 {
    let mut i = 2;
    while i + 4 < dati.len() && dati[0] == 0xFF && dati[1] == 0xD8 {
        if dati[i] != 0xFF {
            return 0;
        }
        let m = dati[i + 1];
        if m == 0xDA || m == 0xD9 {
            return 0;
        }
        let len = u16::from_be_bytes([dati[i + 2], dati[i + 3]]) as usize;
        if m == 0xE1 && dati.get(i + 4..i + 10) == Some(b"Exif\0\0".as_slice()) {
            return exif_orientamento(dati.get(i + 10..i + 2 + len).unwrap_or(&[]));
        }
        i += 2 + len;
    }
    0
}

fn exif_orientamento(t: &[u8]) -> u8 {
    let le = match t.get(0..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return 0,
    };
    let u16_ = |o: usize| -> Option<u16> {
        let b = t.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let u32_ = |o: usize| -> Option<u32> {
        let b = t.get(o..o + 4)?;
        let a = [b[0], b[1], b[2], b[3]];
        Some(if le { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    };
    let Some(ifd) = u32_(4) else { return 0 };
    let ifd = ifd as usize;
    let n = u16_(ifd).unwrap_or(0) as usize;
    for k in 0..n.min(200) {
        let e = ifd + 2 + k * 12;
        if u16_(e) == Some(0x0112) {
            return match u16_(e + 8).unwrap_or(1) {
                3 | 4 => 2,
                5 | 6 => 1,
                7 | 8 => 3,
                _ => 0,
            };
        }
    }
    0
}

/// Dimensioni e componenti di un JPEG (per inserirlo nel PDF così com'è).
pub fn info_jpeg(dati: &[u8]) -> Option<(u32, u32, u8)> {
    let mut i = 2;
    while i + 9 < dati.len() {
        if dati[i] != 0xFF {
            i += 1;
            continue;
        }
        let m = dati[i + 1];
        if m == 0xD8 || m == 0x01 || (0xD0..=0xD7).contains(&m) || m == 0xFF {
            i += if m == 0xFF { 1 } else { 2 };
            continue;
        }
        let len = u16::from_be_bytes([dati[i + 2], dati[i + 3]]) as usize;
        // SOF0..SOF15 tranne DHT (C4), JPG (C8), DAC (CC)
        if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
            let h = u16::from_be_bytes([dati[i + 5], dati[i + 6]]) as u32;
            let w = u16::from_be_bytes([dati[i + 7], dati[i + 8]]) as u32;
            let c = dati[i + 9];
            return Some((w, h, c));
        }
        i += 2 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_e_miniatura() {
        let img = Immagine {
            larghezza: 40,
            altezza: 20,
            rgba: (0..40 * 20)
                .flat_map(|i| [(i % 255) as u8, 10, 200, 255])
                .collect(),
        };
        let png = img.png();
        let back = Immagine::decodifica(&png).unwrap();
        assert_eq!(back, img);
        let m = img.miniatura(10);
        assert_eq!((m.larghezza, m.altezza), (10, 5));
        assert!(!m.ha_trasparenza());
    }

    #[test]
    fn rotazione_ed_exif() {
        let img = Immagine {
            larghezza: 3,
            altezza: 2,
            rgba: (0..6u8).flat_map(|i| [i, 0, 0, 255]).collect(),
        };
        // 0 1 2      ruotata di 90° orari:  3 0
        // 3 4 5                             4 1
        //                                   5 2
        let r = img.ruota(1);
        assert_eq!((r.larghezza, r.altezza), (2, 3));
        let v: Vec<u8> = r.rgba.chunks(4).map(|p| p[0]).collect();
        assert_eq!(v, [3, 0, 4, 1, 5, 2]);
        assert_eq!(img.ruota(2).rgba.chunks(4).map(|p| p[0]).collect::<Vec<_>>(), [5, 4, 3, 2, 1, 0]);
        assert_eq!(img.ruota(3).ruota(1), img);
        // EXIF big-endian con orientamento 6 (foto fatta col telefono in verticale)
        let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
        tiff.extend_from_slice(&[0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0]);
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);
        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpg.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
        jpg.extend_from_slice(&app1);
        jpg.extend_from_slice(&[0xFF, 0xD9]);
        assert_eq!(orientamento_exif(&jpg), 1);
        assert_eq!(orientamento_exif(&img.png()), 0);
    }
}
