//! Lettura di immagini **PNG** (solo libreria standard): decompressione
//! *deflate* (RFC 1951/1950) e decodifica PNG in RGBA a 8 bit.
//!
//! Supporta tutti i tipi di colore (grigio, RGB, palette, con o senza
//! alfa), profondità 1–16 bit e immagini interlacciate (Adam7).

use std::fmt;

/// Immagine RGBA a 8 bit per canale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` byte, righe dall'alto.
    pub pixels: Vec<u8>,
}

/// Errore di lettura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PngError {
    NotPng,
    Truncated,
    Unsupported(String),
    Corrupt(String),
}

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PngError::NotPng => write!(f, "il file non è un PNG"),
            PngError::Truncated => write!(f, "file incompleto"),
            PngError::Unsupported(s) => write!(f, "formato non supportato: {s}"),
            PngError::Corrupt(s) => write!(f, "file danneggiato: {s}"),
        }
    }
}

impl std::error::Error for PngError {}

// ----------------------------------------------------------------------
// Inflate (sul modello di "puff" di Mark Adler)
// ----------------------------------------------------------------------

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
    nbits: u32,
}

impl<'a> Bits<'a> {
    fn need(&mut self, n: u32) -> Result<u32, PngError> {
        let mut val = self.bit as u64;
        while self.nbits < n {
            let b = *self.data.get(self.pos).ok_or(PngError::Truncated)? as u64;
            self.pos += 1;
            val |= b << self.nbits;
            self.nbits += 8;
        }
        self.bit = (val >> n) as u32;
        self.nbits -= n;
        Ok((val & ((1u64 << n) - 1)) as u32)
    }

    fn align(&mut self) {
        self.bit = 0;
        self.nbits = 0;
    }
}

struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Self, PngError> {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        let mut left: i32 = 1;
        for c in count.iter().skip(1) {
            left <<= 1;
            left -= *c as i32;
            if left < 0 {
                return Err(PngError::Corrupt("codice Huffman non valido".into()));
            }
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + count[len];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Self { count, symbol })
    }

    fn decode(&self, bits: &mut Bits) -> Result<u16, PngError> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= bits.need(1)? as i32;
            let count = self.count[len] as i32;
            if code - count < first {
                return Ok(self.symbol[(index + (code - first)) as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(PngError::Corrupt("codice Huffman non trovato".into()))
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn codes(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    lit: &Huffman,
    dist: &Huffman,
) -> Result<(), PngError> {
    loop {
        let sym = lit.decode(bits)?;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let s = (sym - 257) as usize;
            if s >= 29 {
                return Err(PngError::Corrupt("lunghezza non valida".into()));
            }
            let len = LEN_BASE[s] as usize + bits.need(LEN_EXTRA[s] as u32)? as usize;
            let ds = dist.decode(bits)? as usize;
            if ds >= 30 {
                return Err(PngError::Corrupt("distanza non valida".into()));
            }
            let d = DIST_BASE[ds] as usize + bits.need(DIST_EXTRA[ds] as u32)? as usize;
            if d > out.len() {
                return Err(PngError::Corrupt("distanza troppo grande".into()));
            }
            let start = out.len() - d;
            for i in 0..len {
                let b = out[start + i];
                out.push(b);
            }
        }
    }
}

/// Decomprime dati *deflate* grezzi.
pub fn inflate(data: &[u8]) -> Result<Vec<u8>, PngError> {
    let mut bits = Bits {
        data,
        pos: 0,
        bit: 0,
        nbits: 0,
    };
    let mut out = Vec::new();
    // tabelle fisse
    let mut fixed_len = [0u8; 288];
    for (i, l) in fixed_len.iter_mut().enumerate() {
        *l = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let fixed_lit = Huffman::new(&fixed_len)?;
    let fixed_dist = Huffman::new(&[5u8; 30])?;
    loop {
        let last = bits.need(1)?;
        match bits.need(2)? {
            0 => {
                bits.align();
                let p = bits.pos;
                if p + 4 > data.len() {
                    return Err(PngError::Truncated);
                }
                let len = u16::from_le_bytes([data[p], data[p + 1]]) as usize;
                bits.pos = p + 4;
                let end = bits.pos + len;
                if end > data.len() {
                    return Err(PngError::Truncated);
                }
                out.extend_from_slice(&data[bits.pos..end]);
                bits.pos = end;
            }
            1 => codes(&mut bits, &mut out, &fixed_lit, &fixed_dist)?,
            2 => {
                let nlen = bits.need(5)? as usize + 257;
                let ndist = bits.need(5)? as usize + 1;
                let ncode = bits.need(4)? as usize + 4;
                const ORDER: [usize; 19] = [
                    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut cl = [0u8; 19];
                for &o in ORDER.iter().take(ncode) {
                    cl[o] = bits.need(3)? as u8;
                }
                let clh = Huffman::new(&cl)?;
                let mut lengths = vec![0u8; nlen + ndist];
                let mut i = 0;
                while i < nlen + ndist {
                    let sym = clh.decode(&mut bits)?;
                    match sym {
                        0..=15 => {
                            lengths[i] = sym as u8;
                            i += 1;
                        }
                        16 => {
                            if i == 0 {
                                return Err(PngError::Corrupt(
                                    "ripetizione senza lunghezza".into(),
                                ));
                            }
                            let prev = lengths[i - 1];
                            for _ in 0..3 + bits.need(2)? {
                                *lengths
                                    .get_mut(i)
                                    .ok_or(PngError::Corrupt("troppe lunghezze".into()))? = prev;
                                i += 1;
                            }
                        }
                        17 => i += 3 + bits.need(3)? as usize,
                        _ => i += 11 + bits.need(7)? as usize,
                    }
                }
                if i > nlen + ndist {
                    return Err(PngError::Corrupt("troppe lunghezze".into()));
                }
                let lit = Huffman::new(&lengths[..nlen])?;
                let dist = Huffman::new(&lengths[nlen..])?;
                codes(&mut bits, &mut out, &lit, &dist)?;
            }
            _ => return Err(PngError::Corrupt("tipo di blocco non valido".into())),
        }
        if last == 1 {
            return Ok(out);
        }
    }
}

/// Decomprime dati in formato zlib (intestazione di 2 byte + deflate).
pub fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, PngError> {
    if data.len() < 2 || data[0] & 0x0f != 8 || ((data[0] as u16) << 8 | data[1] as u16) % 31 != 0 {
        return Err(PngError::Corrupt("intestazione zlib".into()));
    }
    inflate(&data[2..])
}

// ----------------------------------------------------------------------
// PNG
// ----------------------------------------------------------------------

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let pa = (p - a as i16).abs();
    let pb = (p - b as i16).abs();
    let pc = (p - c as i16).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Toglie i filtri di una sotto-immagine; restituisce le righe pulite.
fn unfilter(
    data: &[u8],
    width: usize,
    height: usize,
    bits_pp: usize,
) -> Result<(Vec<u8>, usize), PngError> {
    let stride = (width * bits_pp).div_ceil(8);
    let bpp = bits_pp.div_ceil(8).max(1);
    let mut out = vec![0u8; stride * height];
    let mut pos = 0;
    for y in 0..height {
        let filter = *data.get(pos).ok_or(PngError::Truncated)?;
        pos += 1;
        let line = data.get(pos..pos + stride).ok_or(PngError::Truncated)?;
        pos += stride;
        let (prev, cur) = out.split_at_mut(y * stride);
        let prev = if y > 0 {
            &prev[(y - 1) * stride..]
        } else {
            &[][..]
        };
        let cur = &mut cur[..stride];
        for x in 0..stride {
            let a = if x >= bpp { cur[x - bpp] } else { 0 };
            let b = if y > 0 { prev[x] } else { 0 };
            let c = if y > 0 && x >= bpp { prev[x - bpp] } else { 0 };
            cur[x] = match filter {
                0 => line[x],
                1 => line[x].wrapping_add(a),
                2 => line[x].wrapping_add(b),
                3 => line[x].wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => line[x].wrapping_add(paeth(a, b, c)),
                f => return Err(PngError::Corrupt(format!("filtro {f}"))),
            };
        }
    }
    Ok((out, pos))
}

struct Header {
    width: usize,
    height: usize,
    depth: u8,
    color: u8,
    interlace: u8,
}

fn channels(color: u8) -> Result<usize, PngError> {
    Ok(match color {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        c => return Err(PngError::Unsupported(format!("tipo di colore {c}"))),
    })
}

/// Converte una riga decodificata in RGBA.
fn to_rgba(
    h: &Header,
    rows: &[u8],
    w: usize,
    hgt: usize,
    palette: &[[u8; 3]],
    trns: &[u8],
    mut put: impl FnMut(usize, usize, [u8; 4]),
) -> Result<(), PngError> {
    let ch = channels(h.color)?;
    let bits_pp = ch * h.depth as usize;
    let stride = (w * bits_pp).div_ceil(8);
    let depth = h.depth as usize;
    let max = (1u32 << depth.min(16)) - 1;
    let sample = |row: &[u8], i: usize| -> u32 {
        // i = indice del campione nella riga
        match depth {
            8 => row[i] as u32,
            16 => (row[i * 2] as u32) << 8 | row[i * 2 + 1] as u32,
            _ => {
                let bit = i * depth;
                let byte = row[bit / 8];
                let shift = 8 - depth - (bit % 8);
                ((byte >> shift) as u32) & max
            }
        }
    };
    let to8 = |v: u32| -> u8 {
        if depth == 16 {
            (v >> 8) as u8
        } else if depth == 8 {
            v as u8
        } else {
            (v * 255 / max) as u8
        }
    };
    let trns_key = |idx: usize| -> Option<u32> {
        if trns.len() >= idx * 2 + 2 {
            Some((trns[idx * 2] as u32) << 8 | trns[idx * 2 + 1] as u32)
        } else {
            None
        }
    };
    for y in 0..hgt {
        let row = &rows[y * stride..(y + 1) * stride];
        for x in 0..w {
            let px = match h.color {
                0 => {
                    let v = sample(row, x);
                    let a = if trns_key(0) == Some(v) { 0 } else { 255 };
                    let g = to8(v);
                    [g, g, g, a]
                }
                2 => {
                    let (r, g, b) = (
                        sample(row, x * 3),
                        sample(row, x * 3 + 1),
                        sample(row, x * 3 + 2),
                    );
                    let a = if trns_key(0) == Some(r)
                        && trns_key(1) == Some(g)
                        && trns_key(2) == Some(b)
                    {
                        0
                    } else {
                        255
                    };
                    [to8(r), to8(g), to8(b), a]
                }
                3 => {
                    let i = sample(row, x) as usize;
                    let c = palette.get(i).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(i).copied().unwrap_or(255);
                    [c[0], c[1], c[2], a]
                }
                4 => {
                    let g = to8(sample(row, x * 2));
                    [g, g, g, to8(sample(row, x * 2 + 1))]
                }
                _ => [
                    to8(sample(row, x * 4)),
                    to8(sample(row, x * 4 + 1)),
                    to8(sample(row, x * 4 + 2)),
                    to8(sample(row, x * 4 + 3)),
                ],
            };
            put(x, y, px);
        }
    }
    Ok(())
}

/// Decodifica un file PNG.
pub fn decode(data: &[u8]) -> Result<Rgba, PngError> {
    const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if data.len() < 8 || data[..8] != SIG {
        return Err(PngError::NotPng);
    }
    let mut pos = 8;
    let mut header = None;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat = Vec::new();
    while pos + 8 <= data.len() {
        let len =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let kind = &data[pos + 4..pos + 8];
        let body = data
            .get(pos + 8..pos + 8 + len)
            .ok_or(PngError::Truncated)?;
        pos += 12 + len;
        match kind {
            b"IHDR" => {
                if body.len() < 13 {
                    return Err(PngError::Corrupt("IHDR".into()));
                }
                let h = Header {
                    width: u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as usize,
                    height: u32::from_be_bytes([body[4], body[5], body[6], body[7]]) as usize,
                    depth: body[8],
                    color: body[9],
                    interlace: body[12],
                };
                if h.width == 0 || h.height == 0 || h.width * h.height > 40_000_000 {
                    return Err(PngError::Unsupported(format!(
                        "dimensioni {}×{}",
                        h.width, h.height
                    )));
                }
                if ![1, 2, 4, 8, 16].contains(&h.depth) {
                    return Err(PngError::Unsupported(format!("profondità {}", h.depth)));
                }
                channels(h.color)?;
                header = Some(h);
            }
            b"PLTE" => palette = body.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
    }
    let h = header.ok_or(PngError::Corrupt("manca IHDR".into()))?;
    let raw = zlib_decompress(&idat)?;
    let bits_pp = channels(h.color)? * h.depth as usize;
    let mut pixels = vec![0u8; h.width * h.height * 4];
    let (w, hh) = (h.width, h.height);
    let put_at = |ox: usize, oy: usize, sx: usize, sy: usize| {
        move |x: usize, y: usize, px: [u8; 4], pixels: &mut Vec<u8>| {
            let (fx, fy) = (ox + x * sx, oy + y * sy);
            let o = (fy * w + fx) * 4;
            pixels[o..o + 4].copy_from_slice(&px);
        }
    };
    if h.interlace == 0 {
        let (rows, _) = unfilter(&raw, w, hh, bits_pp)?;
        let put = put_at(0, 0, 1, 1);
        to_rgba(&h, &rows, w, hh, &palette, &trns, |x, y, px| {
            put(x, y, px, &mut pixels)
        })?;
    } else {
        // Adam7
        const PASSES: [(usize, usize, usize, usize); 7] = [
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ];
        let mut off = 0;
        for (ox, oy, sx, sy) in PASSES {
            let pw = if w > ox { (w - ox).div_ceil(sx) } else { 0 };
            let ph = if hh > oy { (hh - oy).div_ceil(sy) } else { 0 };
            if pw == 0 || ph == 0 {
                continue;
            }
            let (rows, used) =
                unfilter(raw.get(off..).ok_or(PngError::Truncated)?, pw, ph, bits_pp)?;
            off += used;
            let put = put_at(ox, oy, sx, sy);
            to_rgba(&h, &rows, pw, ph, &palette, &trns, |x, y, px| {
                put(x, y, px, &mut pixels)
            })?;
        }
    }
    Ok(Rgba {
        width: w as u32,
        height: hh as u32,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_block() {
        // blocco "stored" con "ciao"
        let data = [0x01, 0x04, 0x00, 0xfb, 0xff, b'c', b'i', b'a', b'o'];
        assert_eq!(inflate(&data).unwrap(), b"ciao");
    }

    #[test]
    fn not_png() {
        assert_eq!(decode(b"GIF89a"), Err(PngError::NotPng));
    }
}
