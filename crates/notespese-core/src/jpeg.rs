//! Lettura di immagini **JPEG** baseline e **progressive** (Huffman, 8 bit):
//! le foto dei telefoni e quelle salvate da WhatsApp o dal web. Scala di
//! grigi e YCbCr con qualsiasi sottocampionamento, intervalli di restart.

use crate::png::{PngError, Rgba};

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

fn bad<T>(s: &str) -> Result<T, PngError> {
    Err(PngError::Corrupt(format!("JPEG: {s}")))
}

#[derive(Clone, Default)]
struct Huff {
    maxcode: [i32; 18],
    valptr: [i32; 17],
    mincode: [i32; 17],
    values: Vec<u8>,
}

impl Huff {
    fn new(counts: &[u8; 16], values: Vec<u8>) -> Self {
        let mut h = Huff {
            values,
            ..Default::default()
        };
        let mut code = 0i32;
        let mut k = 0i32;
        for l in 1..=16 {
            let n = counts[l - 1] as i32;
            if n == 0 {
                h.maxcode[l] = -1;
            } else {
                h.valptr[l] = k;
                h.mincode[l] = code;
                code += n;
                k += n;
                h.maxcode[l] = code - 1;
            }
            code <<= 1;
        }
        h.maxcode[17] = i32::MAX;
        h
    }
}

#[derive(Clone)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    td: usize,
    ta: usize,
    /// Larghezza/altezza del piano in blocchi.
    bw: usize,
    bh: usize,
    /// Coefficienti di tutti i blocchi (in ordine zigzag, non dequantizzati):
    /// servono per i JPEG progressivi, che li completano scansione dopo scansione.
    coef: Vec<i16>,
    pred: i32,
}

impl Component {
    fn blocco(&mut self, bx: usize, by: usize) -> Option<&mut [i16]> {
        if bx < self.bw && by < self.bh {
            let i = (by * self.bw + bx) * 64;
            Some(&mut self.coef[i..i + 64])
        } else {
            None
        }
    }
}

/// Parametri di una scansione (per i JPEG progressivi).
#[derive(Clone, Copy)]
struct Scansione {
    ss: usize,
    se: usize,
    ah: u32,
    al: u32,
    progressivo: bool,
}

struct BitReader<'a> {
    d: &'a [u8],
    p: usize,
    acc: u32,
    n: u32,
}

impl<'a> BitReader<'a> {
    fn fill(&mut self) {
        while self.n <= 24 {
            let mut b = 0u32;
            if self.p < self.d.len() {
                let x = self.d[self.p];
                if x == 0xFF {
                    let nx = self.d.get(self.p + 1).copied().unwrap_or(0);
                    if nx == 0x00 {
                        self.p += 2;
                        b = 0xFF;
                    } else {
                        // marcatore: si danno zeri senza avanzare
                        b = 0;
                    }
                } else {
                    self.p += 1;
                    b = x as u32;
                }
            }
            self.acc |= b << (24 - self.n);
            self.n += 8;
        }
    }

    fn bits(&mut self, k: u32) -> u32 {
        if k == 0 {
            return 0;
        }
        self.fill();
        let v = self.acc >> (32 - k);
        self.acc <<= k;
        self.n -= k;
        v
    }

    fn bit(&mut self) -> i32 {
        self.bits(1) as i32
    }

    fn decode(&mut self, h: &Huff) -> Result<u8, PngError> {
        let mut code = self.bit();
        let mut l = 1;
        while l <= 16 && code > h.maxcode[l] {
            code = (code << 1) | self.bit();
            l += 1;
        }
        if l > 16 {
            return bad("codice Huffman");
        }
        let i = (h.valptr[l] + code - h.mincode[l]) as usize;
        h.values
            .get(i)
            .copied()
            .ok_or(PngError::Corrupt("JPEG: valore Huffman".into()))
    }

    fn receive_extend(&mut self, s: u32) -> i32 {
        if s == 0 {
            return 0;
        }
        let v = self.bits(s) as i32;
        if v < (1 << (s - 1)) {
            v - (1 << s) + 1
        } else {
            v
        }
    }

    /// Salta al marcatore RST successivo.
    fn restart(&mut self) {
        self.acc = 0;
        self.n = 0;
        while self.p + 1 < self.d.len() {
            if self.d[self.p] == 0xFF && (0xD0..=0xD7).contains(&self.d[self.p + 1]) {
                self.p += 2;
                return;
            }
            self.p += 1;
        }
    }
}

struct Idct {
    c: [[f32; 8]; 8],
}

impl Idct {
    fn new() -> Self {
        let mut c = [[0f32; 8]; 8];
        for (x, row) in c.iter_mut().enumerate() {
            for (u, v) in row.iter_mut().enumerate() {
                let cu = if u == 0 {
                    std::f32::consts::FRAC_1_SQRT_2
                } else {
                    1.0
                };
                *v = cu * (((2 * x + 1) as f32 * u as f32 * std::f32::consts::PI) / 16.0).cos();
            }
        }
        Self { c }
    }

    fn run(&self, coef: &[i32; 64], out: &mut [u8], stride: usize) {
        let mut tmp = [0f32; 64];
        // righe: tmp[y][x] = sum_u c[x][u] * coef[y][u]
        for y in 0..8 {
            for x in 0..8 {
                let mut s = 0.0;
                for u in 0..8 {
                    s += self.c[x][u] * coef[y * 8 + u] as f32;
                }
                tmp[y * 8 + x] = s / 2.0;
            }
        }
        for x in 0..8 {
            for y in 0..8 {
                let mut s = 0.0;
                for v in 0..8 {
                    s += self.c[y][v] * tmp[v * 8 + x];
                }
                out[y * stride + x] = (s / 2.0 + 128.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Un blocco di una scansione: tutti i coefficienti (baseline) o solo una
/// parte (progressivo: DC, AC da Ss a Se, prima passata o raffinamento).
#[allow(clippy::too_many_arguments)]
fn blocco(
    br: &mut BitReader,
    c: &mut Component,
    bx: usize,
    by: usize,
    sc: Scansione,
    dc: &[Huff; 4],
    ac: &[Huff; 4],
    eobrun: &mut u32,
) -> Result<(), PngError> {
    let mut tmp = [0i16; 64];
    let (td, ta) = (c.td, c.ta);
    let mut pred = c.pred;
    let b: &mut [i16] = match c.blocco(bx, by) {
        Some(b) => b,
        None => &mut tmp, // blocchi fuori dall'immagine: si leggono e si buttano
    };
    if !sc.progressivo {
        let t = br.decode(&dc[td])? as u32;
        pred += br.receive_extend(t);
        b[0] = pred as i16;
        let mut k = 1;
        while k < 64 {
            let rs = br.decode(&ac[ta])?;
            let (r, s) = ((rs >> 4) as usize, (rs & 15) as u32);
            if s == 0 {
                if r == 15 {
                    k += 16;
                    continue;
                }
                break;
            }
            k += r;
            if k > 63 {
                break;
            }
            b[k] = br.receive_extend(s) as i16;
            k += 1;
        }
        c.pred = pred;
        return Ok(());
    }
    if sc.ss == 0 {
        // DC
        if sc.ah == 0 {
            let t = br.decode(&dc[td])? as u32;
            pred += br.receive_extend(t);
            b[0] = (pred << sc.al) as i16;
            c.pred = pred;
        } else if br.bit() != 0 {
            b[0] |= 1 << sc.al;
        }
        return Ok(());
    }
    if sc.ah == 0 {
        // AC, prima passata
        if *eobrun > 0 {
            *eobrun -= 1;
            return Ok(());
        }
        let mut k = sc.ss;
        while k <= sc.se {
            let rs = br.decode(&ac[ta])?;
            let (r, s) = ((rs >> 4) as u32, (rs & 15) as u32);
            if s == 0 {
                if r < 15 {
                    *eobrun = (1 << r) - 1;
                    if r > 0 {
                        *eobrun += br.bits(r);
                    }
                    break;
                }
                k += 16;
                continue;
            }
            k += r as usize;
            if k > 63 {
                break;
            }
            b[k] = (br.receive_extend(s) * (1 << sc.al)) as i16;
            k += 1;
        }
        return Ok(());
    }
    // AC, raffinamento
    let p1: i16 = 1 << sc.al;
    let m1: i16 = -p1;
    let mut k = sc.ss;
    let raffina = |br: &mut BitReader, v: &mut i16| {
        if br.bit() != 0 && (*v & p1) == 0 {
            *v += if *v >= 0 { p1 } else { m1 };
        }
    };
    if *eobrun == 0 {
        while k <= sc.se {
            let rs = br.decode(&ac[ta])?;
            let (mut r, s) = ((rs >> 4) as i32, (rs & 15) as u32);
            let mut valore: i16 = 0;
            if s == 0 {
                if r < 15 {
                    *eobrun = 1 << r;
                    if r > 0 {
                        *eobrun += br.bits(r as u32);
                    }
                    break;
                }
            } else {
                valore = if br.bit() != 0 { p1 } else { m1 };
            }
            while k <= sc.se {
                if b[k] != 0 {
                    raffina(br, &mut b[k]);
                } else {
                    if r == 0 {
                        if valore != 0 {
                            b[k] = valore;
                        }
                        k += 1;
                        break;
                    }
                    r -= 1;
                }
                k += 1;
            }
        }
    }
    if *eobrun > 0 {
        while k <= sc.se {
            if b[k] != 0 {
                raffina(br, &mut b[k]);
            }
            k += 1;
        }
        *eobrun -= 1;
    }
    Ok(())
}

/// Decodifica un JPEG baseline o progressivo (Huffman, 8 bit).
pub fn decode(data: &[u8]) -> Result<Rgba, PngError> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return bad("non è un JPEG");
    }
    let mut qt = [[0u16; 64]; 4];
    let mut dc: [Huff; 4] = Default::default();
    let mut ac: [Huff; 4] = Default::default();
    let mut comps: Vec<Component> = Vec::new();
    let (mut width, mut height) = (0usize, 0usize);
    let (mut hmax, mut vmax) = (1usize, 1usize);
    let mut restart = 0usize;
    let mut adobe_transform: Option<u8> = None;
    let idct = Idct::new();
    let mut p = 2;
    let mut frame_seen = false;
    let mut progressivo = false;

    while p + 4 <= data.len() {
        if data[p] != 0xFF {
            p += 1;
            continue;
        }
        let marker = data[p + 1];
        if marker == 0xFF || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            p += if marker == 0xFF { 1 } else { 2 };
            continue;
        }
        if marker == 0xD9 {
            break;
        }
        let len = u16::from_be_bytes([data[p + 2], data[p + 3]]) as usize;
        let seg = data.get(p + 4..p + 2 + len).ok_or(PngError::Truncated)?;
        p += 2 + len;
        match marker {
            0xDB => {
                let mut i = 0;
                while i < seg.len() {
                    let pq = seg[i] >> 4;
                    let tq = (seg[i] & 15) as usize;
                    i += 1;
                    for k in 0..64 {
                        qt[tq & 3][k] = if pq == 0 {
                            *seg.get(i + k).unwrap_or(&1) as u16
                        } else {
                            u16::from_be_bytes([
                                *seg.get(i + 2 * k).unwrap_or(&0),
                                *seg.get(i + 2 * k + 1).unwrap_or(&1),
                            ])
                        };
                    }
                    i += if pq == 0 { 64 } else { 128 };
                }
            }
            0xC4 => {
                let mut i = 0;
                while i + 17 <= seg.len() {
                    let class = seg[i] >> 4;
                    let th = (seg[i] & 15) as usize & 3;
                    let mut counts = [0u8; 16];
                    counts.copy_from_slice(&seg[i + 1..i + 17]);
                    let total: usize = counts.iter().map(|c| *c as usize).sum();
                    let vals = seg
                        .get(i + 17..i + 17 + total)
                        .ok_or(PngError::Truncated)?
                        .to_vec();
                    let h = Huff::new(&counts, vals);
                    if class == 0 {
                        dc[th] = h;
                    } else {
                        ac[th] = h;
                    }
                    i += 17 + total;
                }
            }
            0xDD => restart = u16::from_be_bytes([seg[0], seg[1]]) as usize,
            0xEE => {
                if seg.len() >= 12 && &seg[..5] == b"Adobe" {
                    adobe_transform = Some(seg[11]);
                }
            }
            0xC0 | 0xC1 | 0xC2 => {
                progressivo = marker == 0xC2;
                if seg[0] != 8 {
                    return Err(PngError::Unsupported("JPEG a 12 bit".into()));
                }
                height = u16::from_be_bytes([seg[1], seg[2]]) as usize;
                width = u16::from_be_bytes([seg[3], seg[4]]) as usize;
                let n = seg[5] as usize;
                if width == 0 || height == 0 || width * height > 40_000_000 || !(n == 1 || n == 3) {
                    return Err(PngError::Unsupported(format!(
                        "JPEG {width}×{height} con {n} componenti"
                    )));
                }
                for i in 0..n {
                    let b = &seg[6 + i * 3..9 + i * 3];
                    comps.push(Component {
                        id: b[0],
                        h: (b[1] >> 4).max(1) as usize,
                        v: (b[1] & 15).max(1) as usize,
                        tq: (b[2] & 3) as usize,
                        td: 0,
                        ta: 0,
                        bw: 0,
                        bh: 0,
                        coef: Vec::new(),
                        pred: 0,
                    });
                }
                hmax = comps.iter().map(|c| c.h).max().unwrap_or(1);
                vmax = comps.iter().map(|c| c.v).max().unwrap_or(1);
                let mcux = width.div_ceil(8 * hmax);
                let mcuy = height.div_ceil(8 * vmax);
                for c in comps.iter_mut() {
                    c.bw = mcux * c.h;
                    c.bh = mcuy * c.v;
                    c.coef = vec![0; c.bw * c.bh * 64];
                }
                frame_seen = true;
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Err(PngError::Unsupported(
                    "JPEG senza perdita o aritmetico: salvalo come PNG o JPEG standard".into(),
                ));
            }
            0xDA => {
                if !frame_seen {
                    return bad("scansione prima del frame");
                }
                let ns = seg[0] as usize;
                let mut scomp = Vec::new();
                for i in 0..ns {
                    let id = seg[1 + i * 2];
                    let t = seg[2 + i * 2];
                    let ci = comps
                        .iter()
                        .position(|c| c.id == id)
                        .ok_or(PngError::Corrupt("JPEG: componente".into()))?;
                    comps[ci].td = (t >> 4) as usize & 3;
                    comps[ci].ta = (t & 15) as usize & 3;
                    scomp.push(ci);
                }
                let coda = &seg[1 + 2 * ns..];
                let sc = Scansione {
                    ss: *coda.first().unwrap_or(&0) as usize,
                    se: (*coda.get(1).unwrap_or(&63) as usize).min(63),
                    ah: (*coda.get(2).unwrap_or(&0) >> 4) as u32,
                    al: (*coda.get(2).unwrap_or(&0) & 15) as u32,
                    progressivo,
                };
                // dati entropici fino al prossimo marcatore (non RST)
                let start = p;
                let mut e = p;
                while e + 1 < data.len() {
                    if data[e] == 0xFF && data[e + 1] != 0 && !(0xD0..=0xD7).contains(&data[e + 1])
                    {
                        break;
                    }
                    e += 1;
                }
                p = e;
                let mut br = BitReader {
                    d: &data[start..e],
                    p: 0,
                    acc: 0,
                    n: 0,
                };
                for c in comps.iter_mut() {
                    c.pred = 0;
                }
                let mut eobrun = 0u32;
                let mut count = 0usize;
                if ns == 1 {
                    // scansione non interlacciata: blocchi del solo componente
                    let ci = scomp[0];
                    let c = &mut comps[ci];
                    let bw = (width * c.h).div_ceil(8 * hmax);
                    let bh = (height * c.v).div_ceil(8 * vmax);
                    for by in 0..bh {
                        for bx in 0..bw {
                            if restart > 0 && count > 0 && count % restart == 0 {
                                br.restart();
                                c.pred = 0;
                                eobrun = 0;
                            }
                            blocco(&mut br, c, bx, by, sc, &dc, &ac, &mut eobrun)?;
                            count += 1;
                        }
                    }
                } else {
                    let mcux = width.div_ceil(8 * hmax);
                    let mcuy = height.div_ceil(8 * vmax);
                    for my in 0..mcuy {
                        for mx in 0..mcux {
                            if restart > 0 && count > 0 && count % restart == 0 {
                                br.restart();
                                for c in comps.iter_mut() {
                                    c.pred = 0;
                                }
                                eobrun = 0;
                            }
                            for &ci in &scomp {
                                let c = &mut comps[ci];
                                for v in 0..c.v {
                                    for h in 0..c.h {
                                        blocco(&mut br, c, mx * c.h + h, my * c.v + v, sc, &dc, &ac, &mut eobrun)?;
                                    }
                                }
                            }
                            count += 1;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if !frame_seen {
        return bad("frame mancante");
    }
    // coefficienti → pixel (dequantizzazione e IDCT), un piano per componente
    let mut piani: Vec<Vec<u8>> = Vec::with_capacity(comps.len());
    for c in &comps {
        let stride = c.bw * 8;
        let mut piano = vec![0u8; stride * c.bh * 8];
        let q = &qt[c.tq];
        let mut nat = [0i32; 64];
        for by in 0..c.bh {
            for bx in 0..c.bw {
                let b = &c.coef[(by * c.bw + bx) * 64..][..64];
                for k in 0..64 {
                    nat[ZIGZAG[k]] = b[k] as i32 * q[k] as i32;
                }
                idct.run(&nat, &mut piano[by * 8 * stride + bx * 8..], stride);
            }
        }
        piani.push(piano);
    }
    // conversione colore
    let mut pixels = vec![0u8; width * height * 4];
    let rgb_direct = adobe_transform == Some(0);
    for y in 0..height {
        for x in 0..width {
            let sample = |i: usize| -> f32 {
                let c = &comps[i];
                let sx = (x * c.h / hmax).min(c.bw * 8 - 1);
                let sy = (y * c.v / vmax).min(c.bh * 8 - 1);
                piani[i][sy * c.bw * 8 + sx] as f32
            };
            let o = (y * width + x) * 4;
            if comps.len() == 1 {
                let g = sample(0) as u8;
                pixels[o..o + 4].copy_from_slice(&[g, g, g, 255]);
            } else {
                let (a, b, c) = (sample(0), sample(1), sample(2));
                let (r, g, bl) = if rgb_direct {
                    (a, b, c)
                } else {
                    (
                        a + 1.402 * (c - 128.0),
                        a - 0.344_136 * (b - 128.0) - 0.714_136 * (c - 128.0),
                        a + 1.772 * (b - 128.0),
                    )
                };
                let cl = |v: f32| v.round().clamp(0.0, 255.0) as u8;
                pixels[o..o + 4].copy_from_slice(&[cl(r), cl(g), cl(bl), 255]);
            }
        }
    }
    Ok(Rgba {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}


#[cfg(test)]
#[path = "jpeg_prova.rs"]
mod prova;

#[cfg(test)]
mod prove_progressivo {
    /// JPEG progressivo (come quelli salvati da WhatsApp o dal web): i pixel
    /// devono essere quelli di un decodificatore di riferimento (Pillow).
    #[test]
    fn progressivo_come_riferimento() {
        let j = &super::prova::PROGRESSIVO;
        assert_eq!(&j[..2], &[0xFF, 0xD8]);
        assert!(j.windows(2).any(|w| w == [0xFF, 0xC2]), "deve essere progressivo");
        let r = crate::png::decode(&super::prova::PROGRESSIVO_ATTESO).unwrap();
        let d = super::decode(j.as_slice()).unwrap();
        assert_eq!((d.width, d.height), (r.width, r.height));
        let err: f64 = d.pixels.iter().zip(&r.pixels).map(|(a, b)| (*a as f64 - *b as f64).abs()).sum::<f64>() / d.pixels.len() as f64;
        assert!(err < 1.0, "errore medio {err}");
    }
}
