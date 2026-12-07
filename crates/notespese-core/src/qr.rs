//! Lettura dei codici QR dalle foto (scontrini fiscali), senza librerie esterne.
//!
//! Il procedimento è quello classico (lo stesso di ZXing):
//!
//! 1. **bianco e nero**: soglia locale a blocchi di 8×8 pixel (regge le ombre);
//! 2. **i tre quadrati agli angoli** (finder): righe con le proporzioni
//!    1:1:3:1:1, controllate in verticale e in orizzontale;
//! 3. per ogni terna di quadrati che forma un angolo retto: dimensione del
//!    codice, **quadratino di allineamento** e trasformazione prospettica
//!    (la foto può essere storta);
//! 4. lettura dei moduli, **formato** (livello di correzione e maschera),
//!    parole di codice, **correzione degli errori** Reed-Solomon;
//! 5. testo: numeri, alfanumerico, byte (UTF-8 o Latin-1), ECI.
//!
//! Il kanji (giapponese in Shift-JIS) non è convertito: diventa `\u{FFFD}`.

use crate::immagine::Immagine;

// ----------------------------------------------------------------------
// immagine in bianco e nero
// ----------------------------------------------------------------------

struct Bit {
    w: usize,
    h: usize,
    nero: Vec<bool>,
}

impl Bit {
    fn get(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h && self.nero[y as usize * self.w + x as usize]
    }
}

fn grigi(img: &Immagine) -> Vec<u8> {
    img.rgba
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as u32;
            let l = (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8;
            ((l * a + 255 * (255 - a)) / 255) as u8
        })
        .collect()
}

/// Soglia locale (come l'HybridBinarizer di ZXing).
fn binarizza(g: &[u8], w: usize, h: usize) -> Bit {
    const B: usize = 8;
    let mut nero = vec![false; w * h];
    if w < 5 * B || h < 5 * B {
        let media = (g.iter().map(|&v| v as u64).sum::<u64>() / g.len().max(1) as u64) as u8;
        for (n, &v) in nero.iter_mut().zip(g) {
            *n = v < media;
        }
        return Bit { w, h, nero };
    }
    let (sw, sh) = (w.div_ceil(B), h.div_ceil(B));
    let mut punti = vec![0u32; sw * sh];
    for by in 0..sh {
        let y0 = (by * B).min(h - B);
        for bx in 0..sw {
            let x0 = (bx * B).min(w - B);
            let (mut somma, mut min, mut max) = (0u32, 255u8, 0u8);
            for y in y0..y0 + B {
                for &v in &g[y * w + x0..y * w + x0 + B] {
                    somma += v as u32;
                    min = min.min(v);
                    max = max.max(v);
                }
            }
            let mut media = somma >> 6;
            if max - min <= 24 {
                // blocco uniforme: è sfondo bianco, a meno che i vicini dicano altro
                media = min as u32 / 2;
                if by > 0 && bx > 0 {
                    let vicini = (punti[(by - 1) * sw + bx] + 2 * punti[by * sw + bx - 1] + punti[(by - 1) * sw + bx - 1]) / 4;
                    if (min as u32) < vicini {
                        media = vicini;
                    }
                }
            }
            punti[by * sw + bx] = media;
        }
    }
    for by in 0..sh {
        let y0 = (by * B).min(h - B);
        let cy = by.clamp(2, sh - 3);
        for bx in 0..sw {
            let x0 = (bx * B).min(w - B);
            let cx = bx.clamp(2, sw - 3);
            let mut s = 0;
            for yy in cy - 2..=cy + 2 {
                for xx in cx - 2..=cx + 2 {
                    s += punti[yy * sw + xx];
                }
            }
            let soglia = s / 25;
            for y in y0..y0 + B {
                for x in x0..x0 + B {
                    nero[y * w + x] = (g[y * w + x] as u32) <= soglia;
                }
            }
        }
    }
    Bit { w, h, nero }
}

// ----------------------------------------------------------------------
// quadrati agli angoli (finder pattern)
// ----------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Centro {
    x: f32,
    y: f32,
    modulo: f32,
    conta: u32,
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn croce_finder(c: &[u32; 5]) -> bool {
    let tot: u32 = c.iter().sum();
    if c.contains(&0) || tot < 7 {
        return false;
    }
    let m = tot as f32 / 7.0;
    let v = m / 2.0;
    (m - c[0] as f32).abs() < v
        && (m - c[1] as f32).abs() < v
        && (3.0 * m - c[2] as f32).abs() < 3.0 * v
        && (m - c[3] as f32).abs() < v
        && (m - c[4] as f32).abs() < v
}

fn centro_da_fine(c: &[u32; 5], fine: i32) -> f32 {
    fine as f32 - c[4] as f32 - c[3] as f32 - c[2] as f32 / 2.0
}

/// Controllo lungo una linea (verticale o orizzontale) attraverso il centro.
/// `pixel(k)` legge il k-esimo pixel della linea; `n` è la lunghezza.
fn controlla_linea(pixel: impl Fn(i32) -> bool, n: i32, inizio: i32, max: u32, totale_orig: u32) -> Option<f32> {
    let mut c = [0u32; 5];
    let mut i = inizio;
    while i >= 0 && pixel(i) {
        c[2] += 1;
        i -= 1;
    }
    if i < 0 {
        return None;
    }
    while i >= 0 && !pixel(i) && c[1] <= max {
        c[1] += 1;
        i -= 1;
    }
    if i < 0 || c[1] > max {
        return None;
    }
    while i >= 0 && pixel(i) && c[0] <= max {
        c[0] += 1;
        i -= 1;
    }
    if c[0] > max {
        return None;
    }
    i = inizio + 1;
    while i < n && pixel(i) {
        c[2] += 1;
        i += 1;
    }
    if i == n {
        return None;
    }
    while i < n && !pixel(i) && c[3] < max {
        c[3] += 1;
        i += 1;
    }
    if i == n || c[3] >= max {
        return None;
    }
    while i < n && pixel(i) && c[4] < max {
        c[4] += 1;
        i += 1;
    }
    if c[4] >= max {
        return None;
    }
    let tot: u32 = c.iter().sum();
    if 5 * (tot as i64 - totale_orig as i64).unsigned_abs() as u32 >= 2 * totale_orig {
        return None;
    }
    croce_finder(&c).then(|| centro_da_fine(&c, i))
}

fn trova_finder(b: &Bit) -> Vec<Centro> {
    let mut centri: Vec<Centro> = Vec::new();
    let passo = 2;
    let mut y = passo - 1;
    while y < b.h {
        let mut c = [0u32; 5];
        let mut stato = 0usize;
        let yi = y as i32;
        let prova = |c: &[u32; 5], fine: i32, centri: &mut Vec<Centro>| -> bool {
            let tot: u32 = c.iter().sum();
            let cx = centro_da_fine(c, fine);
            let Some(cy) = controlla_linea(|k| b.get(cx as i32, k), b.h as i32, yi, c[2], tot) else {
                return false;
            };
            let Some(cx) = controlla_linea(|k| b.get(k, cy as i32), b.w as i32, cx as i32, c[2], tot) else {
                return false;
            };
            let m = tot as f32 / 7.0;
            for e in centri.iter_mut() {
                if (cy - e.y).abs() <= m && (cx - e.x).abs() <= m {
                    let d = (m - e.modulo).abs();
                    if d <= 1.0 || d <= e.modulo {
                        let n = e.conta as f32;
                        e.x = (e.x * n + cx) / (n + 1.0);
                        e.y = (e.y * n + cy) / (n + 1.0);
                        e.modulo = (e.modulo * n + m) / (n + 1.0);
                        e.conta += 1;
                        return true;
                    }
                }
            }
            centri.push(Centro { x: cx, y: cy, modulo: m, conta: 1 });
            true
        };
        for x in 0..b.w {
            if b.get(x as i32, yi) {
                if stato & 1 == 1 {
                    stato += 1;
                }
                c[stato] += 1;
            } else if stato & 1 == 0 {
                if stato == 4 {
                    if croce_finder(&c) && prova(&c, x as i32, &mut centri) {
                        c = [0; 5];
                        stato = 0;
                    } else {
                        c = [c[2], c[3], c[4], 1, 0];
                        stato = 3;
                    }
                } else {
                    stato += 1;
                    c[stato] += 1;
                }
            } else {
                c[stato] += 1;
            }
        }
        if croce_finder(&c) {
            prova(&c, b.w as i32, &mut centri);
        }
        y += passo;
    }
    centri
}

/// Centro più preciso: baricentro del quadrato nero interno (3×3 moduli),
/// che non dipende da come è girato il codice. Se il quadrato tocca
/// l'anello esterno (foto sfocata) si tiene il centro di partenza.
fn raffina(b: &Bit, c: Centro) -> Centro {
    let (x0, y0) = (c.x as i32, c.y as i32);
    if !b.get(x0, y0) {
        return c;
    }
    let max = (16.0 * c.modulo * c.modulo) as usize + 16;
    let raggio = (3.0 * c.modulo) as i32 + 2;
    let mut visto = std::collections::HashSet::new();
    let mut coda = vec![(x0, y0)];
    visto.insert((x0, y0));
    let (mut sx, mut sy) = (0f64, 0f64);
    while let Some((x, y)) = coda.pop() {
        sx += x as f64;
        sy += y as f64;
        if visto.len() > max {
            return c;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (x + dx, y + dy);
            if (nx - x0).abs() > raggio || (ny - y0).abs() > raggio {
                return c; // esce dal quadrato: si è attaccato all'anello
            }
            if b.get(nx, ny) && visto.insert((nx, ny)) {
                coda.push((nx, ny));
            }
        }
    }
    let n = visto.len() as f64;
    if n < 4.0 * (c.modulo as f64).powi(2) {
        return c;
    }
    Centro { x: (sx / n) as f32 + 0.5, y: (sy / n) as f32 + 0.5, ..c }
}

// ----------------------------------------------------------------------
// quadratino di allineamento
// ----------------------------------------------------------------------

fn croce_allineamento(c: &[u32; 3], m: f32) -> bool {
    let v = m / 2.0;
    c.iter().all(|&k| (m - k as f32).abs() < v)
}

fn trova_allineamento(b: &Bit, m: f32, ex: f32, ey: f32, fattore: f32) -> Option<(f32, f32)> {
    let margine = (fattore * m) as i32;
    let sx = 0.max(ex as i32 - margine);
    let dx = (b.w as i32 - 1).min(ex as i32 + margine);
    let sy = 0.max(ey as i32 - margine);
    let gy = (b.h as i32 - 1).min(ey as i32 + margine);
    if ((dx - sx) as f32) < m * 3.0 || ((gy - sy) as f32) < m * 3.0 {
        return None;
    }
    let (larg, alt) = (dx - sx, gy - sy);
    let mezzo = sy + alt / 2;
    let mut trovati: Vec<(f32, f32, f32)> = Vec::new();
    let verifica = |c: &[u32; 3], i: i32, fine: i32, trovati: &mut Vec<(f32, f32, f32)>| -> Option<(f32, f32)> {
        let tot: u32 = c.iter().sum();
        let cx = fine as f32 - c[2] as f32 - c[1] as f32 / 2.0;
        // verticale
        let max = 2 * c[1];
        let px = |k: i32| b.get(cx as i32, k);
        let mut v = [0u32; 3];
        let mut k = i;
        while k >= 0 && px(k) && v[1] <= max {
            v[1] += 1;
            k -= 1;
        }
        if k < 0 || v[1] > max {
            return None;
        }
        while k >= 0 && !px(k) && v[0] <= max {
            v[0] += 1;
            k -= 1;
        }
        if v[0] > max {
            return None;
        }
        k = i + 1;
        let n = b.h as i32;
        while k < n && px(k) && v[1] <= max {
            v[1] += 1;
            k += 1;
        }
        if k == n || v[1] > max {
            return None;
        }
        while k < n && !px(k) && v[2] <= max {
            v[2] += 1;
            k += 1;
        }
        if v[2] > max {
            return None;
        }
        let tv: u32 = v.iter().sum();
        if 5 * (tv as i64 - tot as i64).unsigned_abs() as u32 >= 2 * tot || !croce_allineamento(&v, m) {
            return None;
        }
        let cy = k as f32 - v[2] as f32 - v[1] as f32 / 2.0;
        let stima = tot as f32 / 3.0;
        for t in trovati.iter() {
            if (cy - t.1).abs() <= stima && (cx - t.0).abs() <= stima {
                let d = (stima - t.2).abs();
                if d <= 1.0 || d <= t.2 {
                    return Some(((t.0 + cx) / 2.0, (t.1 + cy) / 2.0));
                }
            }
        }
        trovati.push((cx, cy, stima));
        None
    };
    for ig in 0..alt {
        let i = mezzo + if ig & 1 == 0 { (ig + 1) / 2 } else { -((ig + 1) / 2) };
        let mut c = [0u32; 3];
        let mut j = sx;
        while j < sx + larg && !b.get(j, i) {
            j += 1;
        }
        let mut stato = 0usize;
        while j < sx + larg {
            if b.get(j, i) {
                if stato == 1 {
                    c[1] += 1;
                } else if stato == 2 {
                    if croce_allineamento(&c, m) {
                        if let Some(p) = verifica(&c, i, j, &mut trovati) {
                            return Some(p);
                        }
                    }
                    c = [c[2], 1, 0];
                    stato = 1;
                } else {
                    stato += 1;
                    c[stato] += 1;
                }
            } else {
                if stato == 1 {
                    stato += 1;
                }
                c[stato] += 1;
            }
            j += 1;
        }
        if croce_allineamento(&c, m) {
            if let Some(p) = verifica(&c, i, sx + larg, &mut trovati) {
                return Some(p);
            }
        }
    }
    trovati.first().map(|t| (t.0, t.1))
}

// ----------------------------------------------------------------------
// prospettiva
// ----------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Prospettiva([f32; 9]); // a11 a21 a31 a12 a22 a32 a13 a23 a33

impl Prospettiva {
    fn da_quadrato(p: [(f32, f32); 4]) -> Prospettiva {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = p;
        let dx3 = x0 - x1 + x2 - x3;
        let dy3 = y0 - y1 + y2 - y3;
        if dx3.abs() < 1e-6 && dy3.abs() < 1e-6 {
            return Prospettiva([x1 - x0, x2 - x1, x0, y1 - y0, y2 - y1, y0, 0.0, 0.0, 1.0]);
        }
        let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
        let den = dx1 * dy2 - dx2 * dy1;
        let a13 = (dx3 * dy2 - dx2 * dy3) / den;
        let a23 = (dx1 * dy3 - dx3 * dy1) / den;
        Prospettiva([
            x1 - x0 + a13 * x1,
            x3 - x0 + a23 * x3,
            x0,
            y1 - y0 + a13 * y1,
            y3 - y0 + a23 * y3,
            y0,
            a13,
            a23,
            1.0,
        ])
    }

    fn aggiunta(&self) -> Prospettiva {
        let [a11, a21, a31, a12, a22, a32, a13, a23, a33] = self.0;
        Prospettiva([
            a22 * a33 - a23 * a32,
            a23 * a31 - a21 * a33,
            a21 * a32 - a22 * a31,
            a13 * a32 - a12 * a33,
            a11 * a33 - a13 * a31,
            a12 * a31 - a11 * a32,
            a12 * a23 - a13 * a22,
            a13 * a21 - a11 * a23,
            a11 * a22 - a12 * a21,
        ])
    }

    fn per(&self, o: &Prospettiva) -> Prospettiva {
        let [a11, a21, a31, a12, a22, a32, a13, a23, a33] = self.0;
        let [b11, b21, b31, b12, b22, b32, b13, b23, b33] = o.0;
        Prospettiva([
            a11 * b11 + a21 * b12 + a31 * b13,
            a11 * b21 + a21 * b22 + a31 * b23,
            a11 * b31 + a21 * b32 + a31 * b33,
            a12 * b11 + a22 * b12 + a32 * b13,
            a12 * b21 + a22 * b22 + a32 * b23,
            a12 * b31 + a22 * b32 + a32 * b33,
            a13 * b11 + a23 * b12 + a33 * b13,
            a13 * b21 + a23 * b22 + a33 * b23,
            a13 * b31 + a23 * b32 + a33 * b33,
        ])
    }

    fn quad_a_quad(da: [(f32, f32); 4], a: [(f32, f32); 4]) -> Prospettiva {
        Prospettiva::da_quadrato(a).per(&Prospettiva::da_quadrato(da).aggiunta())
    }

    fn punto(&self, x: f32, y: f32) -> (f32, f32) {
        let [a11, a21, a31, a12, a22, a32, a13, a23, a33] = self.0;
        let d = a13 * x + a23 * y + a33;
        ((a11 * x + a21 * y + a31) / d, (a12 * x + a22 * y + a32) / d)
    }
}

// ----------------------------------------------------------------------
// rilevamento: dai tre quadrati alla griglia dei moduli
// ----------------------------------------------------------------------

/// Pixel di una corsa nero-bianco-nero da `da` verso `a` (Bresenham).
fn corsa(b: &Bit, da: (i32, i32), a: (i32, i32)) -> f32 {
    let (mut fx, mut fy, mut tx, mut ty) = (da.0, da.1, a.0, a.1);
    let ripido = (ty - fy).abs() > (tx - fx).abs();
    if ripido {
        std::mem::swap(&mut fx, &mut fy);
        std::mem::swap(&mut tx, &mut ty);
    }
    let dx = (tx - fx).abs();
    let dy = (ty - fy).abs();
    let mut errore = -dx / 2;
    let xs = if fx < tx { 1 } else { -1 };
    let ys = if fy < ty { 1 } else { -1 };
    let mut stato = 0;
    let limite = tx + xs;
    let (mut x, mut y) = (fx, fy);
    while x != limite {
        let (rx, ry) = if ripido { (y, x) } else { (x, y) };
        if (stato == 1) == b.get(rx, ry) {
            if stato == 2 {
                return dist((x as f32, y as f32), (fx as f32, fy as f32));
            }
            stato += 1;
        }
        errore += dy;
        if errore > 0 {
            if y == ty {
                break;
            }
            y += ys;
            errore -= dx;
        }
        x += xs;
    }
    if stato == 2 {
        return dist(((tx + xs) as f32, ty as f32), (fx as f32, fy as f32));
    }
    f32::NAN
}

fn corsa_due_versi(b: &Bit, da: (i32, i32), a: (i32, i32)) -> f32 {
    let mut r = corsa(b, da, a);
    let (w, h) = (b.w as f32, b.h as f32);
    let mut scala = 1.0;
    let mut ox = (da.0 - (a.0 - da.0)) as f32;
    if ox < 0.0 {
        scala = da.0 as f32 / (da.0 as f32 - ox);
        ox = 0.0;
    } else if ox >= w {
        scala = (w - 1.0 - da.0 as f32) / (ox - da.0 as f32);
        ox = w - 1.0;
    }
    let mut oy = da.1 as f32 - (a.1 - da.1) as f32 * scala;
    scala = 1.0;
    if oy < 0.0 {
        scala = da.1 as f32 / (da.1 as f32 - oy);
        oy = 0.0;
    } else if oy >= h {
        scala = (h - 1.0 - da.1 as f32) / (oy - da.1 as f32);
        oy = h - 1.0;
    }
    ox = da.0 as f32 + (ox - da.0 as f32) * scala;
    r += corsa(b, da, (ox as i32, oy as i32));
    r - 1.0
}

fn modulo_un_verso(b: &Bit, p: (f32, f32), q: (f32, f32)) -> f32 {
    let a = corsa_due_versi(b, (p.0 as i32, p.1 as i32), (q.0 as i32, q.1 as i32));
    let c = corsa_due_versi(b, (q.0 as i32, q.1 as i32), (p.0 as i32, p.1 as i32));
    match (a.is_nan(), c.is_nan()) {
        (true, true) => f32::NAN,
        (true, false) => c / 7.0,
        (false, true) => a / 7.0,
        _ => (a + c) / 14.0,
    }
}

/// Matrice dei moduli letti (vero = nero).
struct Matrice {
    n: usize,
    m: Vec<bool>,
}

impl Matrice {
    fn get(&self, x: usize, y: usize) -> bool {
        self.m[y * self.n + x]
    }
}

/// Angoli in basso a destra da provare, con la loro posizione nella griglia:
/// il quadratino di allineamento (se si trova) e il parallelogramma.
fn angoli_br(b: &Bit, tl: (f32, f32), tr: (f32, f32), bl: (f32, f32), dim: usize, m: f32) -> Vec<((f32, f32), f32)> {
    let d3 = dim as f32 - 3.5;
    let br = (tr.0 - tl.0 + bl.0, tr.1 - tl.1 + bl.1);
    let mut v = Vec::new();
    if dim > 21 {
        let corr = 1.0 - 3.0 / (dim as f32 - 7.0);
        let ex = tl.0 + corr * (br.0 - tl.0);
        let ey = tl.1 + corr * (br.1 - tl.1);
        // per confronto col disegno atteso (regge le foto girate e storte)
        let n = dim as f32 - 7.0;
        let u = ((tr.0 - tl.0 + br.0 - bl.0) / (2.0 * n), (tr.1 - tl.1 + br.1 - bl.1) / (2.0 * n));
        let w = ((bl.0 - tl.0 + br.0 - tr.0) / (2.0 * n), (bl.1 - tl.1 + br.1 - tr.1) / (2.0 * n));
        // la prospettiva può allontanarlo dalla stima e cambiarne la grandezza
        for k in [1.0f32, 0.8, 1.25] {
            let (uk, wk) = ((u.0 * k, u.1 * k), (w.0 * k, w.1 * k));
            if let Some(p) = cerca_allineamento(b, (ex, ey), uk, wk, 10.0 * m) {
                if !v.iter().any(|(q, _)| dist(*q, p) < m) {
                    v.push((p, d3 - 3.0));
                }
            }
        }
        for f in [4.0, 8.0, 16.0] {
            if let Some(p) = trova_allineamento(b, m, ex, ey, f) {
                // troppo lontano dalla stima: è un altro disegno
                if dist(p, (ex, ey)) <= f * m && !v.iter().any(|(q, _)| dist(*q, p) < m) {
                    v.push((p, d3 - 3.0));
                }
                break;
            }
        }
    }
    v.push((br, d3));
    v
}

/// Quanti moduli delle due righe di temporizzazione (riga e colonna 6) sono
/// giusti con questa trasformazione.
fn punteggio_temporizzazione(b: &Bit, t: &Prospettiva, dim: usize) -> i32 {
    let mut p = 0;
    for k in 8..dim - 8 {
        let atteso = k % 2 == 0;
        for (x, y) in [(k, 6), (6, k)] {
            let (px, py) = t.punto(x as f32 + 0.5, y as f32 + 0.5);
            if b.get(px as i32, py as i32) == atteso {
                p += 1;
            }
        }
    }
    p
}

/// Cerca il quadratino di allineamento confrontando, punto per punto vicino
/// alla stima, i 5×5 moduli attesi (anello nero, anello bianco, centro nero).
/// `u` e `w` sono i passi di un modulo in orizzontale e in verticale.
fn cerca_allineamento(b: &Bit, stima: (f32, f32), u: (f32, f32), w: (f32, f32), raggio: f32) -> Option<(f32, f32)> {
    let r = raggio as i32;
    let mut migliore = (0, 0i32, (0.0f32, 0.0f32));
    for dy in -r..=r {
        for dx in -r..=r {
            let c = (stima.0 + dx as f32, stima.1 + dy as f32);
            let mut p = 0;
            for j in -2i32..=2 {
                for i in -2i32..=2 {
                    let nero = i.abs().max(j.abs()) != 1;
                    let x = c.0 + i as f32 * u.0 + j as f32 * w.0;
                    let y = c.1 + i as f32 * u.1 + j as f32 * w.1;
                    if b.get(x as i32, y as i32) == nero {
                        p += 1;
                    }
                }
            }
            let lontano = dx * dx + dy * dy;
            if p > migliore.0 || (p == migliore.0 && lontano < migliore.1) {
                migliore = (p, lontano, c);
            }
        }
    }
    (migliore.0 >= 24).then_some(migliore.2)
}

fn griglia(b: &Bit, tl: (f32, f32), tr: (f32, f32), br: (f32, f32), bl: (f32, f32), dim: usize, sorgente_br: f32) -> Option<Matrice> {
    let d3 = dim as f32 - 3.5;
    let t = Prospettiva::quad_a_quad(
        [(3.5, 3.5), (d3, 3.5), (sorgente_br, sorgente_br), (3.5, d3)],
        [tl, tr, br, bl],
    );
    let mut out = vec![false; dim * dim];
    for y in 0..dim {
        for x in 0..dim {
            let (px, py) = t.punto(x as f32 + 0.5, y as f32 + 0.5);
            if !(px >= -1.0 && py >= -1.0 && px <= b.w as f32 && py <= b.h as f32) {
                return None;
            }
            out[y * dim + x] = b.get(px as i32, py as i32);
        }
    }
    Some(Matrice { n: dim, m: out })
}

fn dimensioni(tl: (f32, f32), tr: (f32, f32), bl: (f32, f32), m: f32) -> Vec<usize> {
    let a = (dist(tl, tr) / m).round() as i64;
    let c = (dist(tl, bl) / m).round() as i64;
    let d = (a + c) / 2 + 7;
    let base = match d & 3 {
        0 => vec![d + 1],
        2 => vec![d - 1],
        3 => vec![d - 2, d + 2],
        _ => vec![d],
    };
    let mut v: Vec<usize> = Vec::new();
    let vicino = base[0];
    for d in base.iter().copied().chain([vicino + 4, vicino - 4, vicino + 8, vicino - 8]) {
        if (21..=177).contains(&d) && (d - 17) % 4 == 0 && !v.contains(&(d as usize)) {
            v.push(d as usize);
        }
    }
    v
}

// ----------------------------------------------------------------------
// Reed-Solomon su GF(256)
// ----------------------------------------------------------------------

struct Gf {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Gf {
    fn new() -> Gf {
        let mut g = Gf { exp: [0; 512], log: [0; 256] };
        let mut x: u16 = 1;
        for i in 0..255 {
            g.exp[i] = x as u8;
            g.log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= 0x11D;
            }
        }
        for i in 255..512 {
            g.exp[i] = g.exp[i - 255];
        }
        g
    }
    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }
    fn div(&self, a: u8, b: u8) -> u8 {
        if a == 0 {
            0
        } else {
            self.exp[(self.log[a as usize] as usize + 255 - self.log[b as usize] as usize) % 255]
        }
    }
    fn pow(&self, x: u8, p: i32) -> u8 {
        self.exp[((self.log[x as usize] as i32 * p).rem_euclid(255)) as usize]
    }
    fn inv(&self, x: u8) -> u8 {
        self.exp[255 - self.log[x as usize] as usize]
    }
    fn valuta(&self, p: &[u8], x: u8) -> u8 {
        let mut y = p[0];
        for &c in &p[1..] {
            y = self.mul(y, x) ^ c;
        }
        y
    }
    fn scala(&self, p: &[u8], k: u8) -> Vec<u8> {
        p.iter().map(|&c| self.mul(c, k)).collect()
    }
    fn somma(&self, p: &[u8], q: &[u8]) -> Vec<u8> {
        let n = p.len().max(q.len());
        let mut r = vec![0u8; n];
        for (i, &c) in p.iter().enumerate() {
            r[i + n - p.len()] = c;
        }
        for (i, &c) in q.iter().enumerate() {
            r[i + n - q.len()] ^= c;
        }
        r
    }
    fn prodotto(&self, p: &[u8], q: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; p.len() + q.len() - 1];
        for (j, &b) in q.iter().enumerate() {
            for (i, &a) in p.iter().enumerate() {
                r[i + j] ^= self.mul(a, b);
            }
        }
        r
    }
}

/// Corregge in place un blocco (dati + `nsym` simboli di correzione).
fn correggi(gf: &Gf, msg: &mut [u8], nsym: usize) -> bool {
    let sindromi: Vec<u8> = (0..nsym).map(|i| gf.valuta(msg, gf.pow(2, i as i32))).collect();
    if sindromi.iter().all(|&s| s == 0) {
        return true;
    }
    // Berlekamp-Massey
    let synd: Vec<u8> = std::iter::once(0).chain(sindromi.iter().copied()).collect();
    let mut loc = vec![1u8];
    let mut vecchio = vec![1u8];
    for i in 0..nsym {
        let k = i + 1;
        let mut delta = synd[k];
        for j in 1..loc.len() {
            delta ^= gf.mul(loc[loc.len() - 1 - j], synd[k - j]);
        }
        vecchio.push(0);
        if delta != 0 {
            if vecchio.len() > loc.len() {
                let nuovo = gf.scala(&vecchio, delta);
                vecchio = gf.scala(&loc, gf.inv(delta));
                loc = nuovo;
            }
            loc = gf.somma(&loc, &gf.scala(&vecchio, delta));
        }
    }
    while loc.len() > 1 && loc[0] == 0 {
        loc.remove(0);
    }
    let errori = loc.len() - 1;
    if errori * 2 > nsym {
        return false;
    }
    // Chien: posizioni degli errori
    let n = msg.len();
    let rov: Vec<u8> = loc.iter().rev().copied().collect();
    let mut pos = Vec::new();
    for i in 0..n {
        if gf.valuta(&rov, gf.pow(2, i as i32)) == 0 {
            pos.push(n - 1 - i);
        }
    }
    if pos.len() != errori {
        return false;
    }
    // Forney
    let coef: Vec<usize> = pos.iter().map(|&p| n - 1 - p).collect();
    let mut eloc = vec![1u8];
    for &c in &coef {
        eloc = gf.prodotto(&eloc, &[gf.pow(2, c as i32), 1]);
    }
    // valutatore: (S(x) * Λ(x)) mod x^(nsym)
    let s_rev: Vec<u8> = synd.iter().rev().copied().collect();
    let prod = gf.prodotto(&s_rev, &eloc);
    let tagli = eloc.len(); // resto della divisione per x^len(Λ): gli ultimi coefficienti
    let resto: Vec<u8> = prod[prod.len().saturating_sub(tagli)..].to_vec();
    let eval: Vec<u8> = resto.iter().rev().copied().collect();
    let x: Vec<u8> = coef.iter().map(|&c| gf.pow(2, c as i32)).collect();
    for (i, &xi) in x.iter().enumerate() {
        let xi_inv = gf.inv(xi);
        let mut prime = 1u8;
        for (j, &xj) in x.iter().enumerate() {
            if j != i {
                prime = gf.mul(prime, 1 ^ gf.mul(xi_inv, xj));
            }
        }
        if prime == 0 {
            return false;
        }
        let ev_rev: Vec<u8> = eval.iter().rev().copied().collect();
        let y = gf.mul(xi, gf.valuta(&ev_rev, xi_inv));
        msg[pos[i]] ^= gf.div(y, prime);
    }
    (0..nsym).all(|i| gf.valuta(msg, gf.pow(2, i as i32)) == 0)
}

// ----------------------------------------------------------------------
// struttura del codice
// ----------------------------------------------------------------------

const ECC_PER_BLOCCO: [[u8; 41]; 4] = [
    // L
    [0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    // M
    [0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
    // Q
    [0, 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    // H
    [0, 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
];

const BLOCCHI: [[u8; 41]; 4] = [
    [0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    [0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49],
    [0, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
    [0, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81],
];

fn moduli_dati(v: usize) -> usize {
    let mut r = (16 * v + 128) * v + 64;
    if v >= 2 {
        let a = v / 7 + 2;
        r -= (25 * a - 10) * a - 55;
        if v >= 7 {
            r -= 36;
        }
    }
    r
}

fn allineamenti(v: usize) -> Vec<usize> {
    if v == 1 {
        return Vec::new();
    }
    let n = v / 7 + 2;
    let size = 4 * v + 17;
    let passo = if v == 32 { 26 } else { (v * 4 + n * 2 + 1) / (n * 2 - 2) * 2 };
    let mut r = vec![0; n];
    r[0] = 6;
    let mut p = size - 7;
    for i in (1..n).rev() {
        r[i] = p;
        p -= passo;
    }
    r
}

fn bch(dati: u32, gen: u32, bit_gen: u32) -> u32 {
    let mut r = dati << (bit_gen - 1);
    for i in (bit_gen - 1..32).rev() {
        if r & (1 << i) != 0 && i >= bit_gen - 1 {
            r ^= gen << (i - (bit_gen - 1));
        }
    }
    (dati << (bit_gen - 1)) | r
}

/// Livello di correzione (indice nelle tabelle: L, M, Q, H) e maschera.
fn formato(mx: &Matrice) -> Option<(usize, u8)> {
    let n = mx.n;
    let leggi = |x: usize, y: usize, b: &mut u32| *b = (*b << 1) | mx.get(x, y) as u32;
    let mut f1 = 0;
    for i in 0..6 {
        leggi(i, 8, &mut f1);
    }
    leggi(7, 8, &mut f1);
    leggi(8, 8, &mut f1);
    leggi(8, 7, &mut f1);
    for j in (0..6).rev() {
        leggi(8, j, &mut f1);
    }
    let mut f2 = 0;
    for j in (n - 7..n).rev() {
        leggi(8, j, &mut f2);
    }
    for i in n - 8..n {
        leggi(i, 8, &mut f2);
    }
    let mut migliore = (99, 0u32);
    for d in 0..32u32 {
        let c = bch(d, 0x537, 11) ^ 0x5412;
        for f in [f1, f2] {
            let dd = (c ^ f).count_ones();
            if dd < migliore.0 {
                migliore = (dd, d);
            }
        }
    }
    if migliore.0 > 3 {
        return None;
    }
    let d = migliore.1;
    // bit del livello: L=01 M=00 Q=11 H=10
    let livello = match d >> 3 {
        1 => 0,
        0 => 1,
        3 => 2,
        _ => 3,
    };
    Some((livello, (d & 7) as u8))
}

fn mascherato(maschera: u8, i: usize, j: usize) -> bool {
    match maschera {
        0 => (i + j) % 2 == 0,
        1 => i % 2 == 0,
        2 => j % 3 == 0,
        3 => (i + j) % 3 == 0,
        4 => (i / 2 + j / 3) % 2 == 0,
        5 => (i * j) % 2 + (i * j) % 3 == 0,
        6 => ((i * j) % 2 + (i * j) % 3) % 2 == 0,
        _ => ((i + j) % 2 + (i * j) % 3) % 2 == 0,
    }
}

fn funzionali(v: usize) -> Vec<bool> {
    let n = 4 * v + 17;
    let mut f = vec![false; n * n];
    let mut area = |x: usize, y: usize, w: usize, h: usize| {
        for yy in y..(y + h).min(n) {
            for xx in x..(x + w).min(n) {
                f[yy * n + xx] = true;
            }
        }
    };
    area(0, 0, 9, 9);
    area(n - 8, 0, 8, 9);
    area(0, n - 8, 9, 8);
    let al = allineamenti(v);
    for &x in &al {
        for &y in &al {
            if (x == 6 && y == 6) || (x == 6 && y == n - 7) || (x == n - 7 && y == 6) {
                continue;
            }
            area(x - 2, y - 2, 5, 5);
        }
    }
    area(6, 9, 1, n - 17);
    area(9, 6, n - 17, 1);
    if v > 6 {
        area(n - 11, 0, 3, 6);
        area(0, n - 11, 6, 3);
    }
    f
}

/// Dalla matrice dei moduli ai byte dei dati (corretti).
fn parole(mx: &Matrice, gf: &Gf) -> Option<(usize, Vec<u8>)> {
    let n = mx.n;
    let v = (n - 17) / 4;
    let (livello, maschera) = formato(mx)?;
    let funz = funzionali(v);
    let mut cod = Vec::new();
    let (mut byte, mut bit) = (0u8, 0);
    let mut su = true;
    let mut j = n as i32 - 1;
    while j > 0 {
        if j == 6 {
            j -= 1;
        }
        for k in 0..n {
            let i = if su { n - 1 - k } else { k };
            for c in 0..2 {
                let x = (j - c) as usize;
                if !funz[i * n + x] {
                    let b = mx.get(x, i) ^ mascherato(maschera, i, x);
                    byte = (byte << 1) | b as u8;
                    bit += 1;
                    if bit == 8 {
                        cod.push(byte);
                        byte = 0;
                        bit = 0;
                    }
                }
            }
        }
        su = !su;
        j -= 2;
    }
    let totale = moduli_dati(v) / 8;
    if cod.len() < totale {
        return None;
    }
    cod.truncate(totale);
    let ecc = ECC_PER_BLOCCO[livello][v] as usize;
    let nb = BLOCCHI[livello][v] as usize;
    let corto = totale / nb;
    let n_corti = nb - totale % nb;
    // si leggono a turno: prima i dati di tutti i blocchi, poi le correzioni
    let mut blocchi: Vec<Vec<u8>> = (0..nb).map(|b| vec![0u8; if b < n_corti { corto } else { corto + 1 }]).collect();
    let mut k = 0;
    for i in 0..=corto - ecc {
        for bl in blocchi.iter_mut() {
            if i < bl.len() - ecc {
                bl[i] = cod[k];
                k += 1;
            }
        }
    }
    for i in 0..ecc {
        for bl in blocchi.iter_mut() {
            let d = bl.len() - ecc;
            bl[d + i] = cod[k];
            k += 1;
        }
    }
    let mut dati = Vec::new();
    for bl in blocchi.iter_mut() {
        if !correggi(gf, bl, ecc) {
            return None;
        }
        dati.extend_from_slice(&bl[..bl.len() - ecc]);
    }
    Some((v, dati))
}

// ----------------------------------------------------------------------
// dai byte al testo
// ----------------------------------------------------------------------

struct Lettore<'a> {
    d: &'a [u8],
    pos: usize,
}

impl Lettore<'_> {
    fn rimasti(&self) -> usize {
        self.d.len() * 8 - self.pos
    }
    fn leggi(&mut self, n: usize) -> Option<u32> {
        if n > self.rimasti() {
            return None;
        }
        let mut v = 0u32;
        for _ in 0..n {
            let b = (self.d[self.pos / 8] >> (7 - self.pos % 8)) & 1;
            v = (v << 1) | b as u32;
            self.pos += 1;
        }
        Some(v)
    }
}

fn testo(dati: &[u8], v: usize) -> Option<String> {
    const ALFA: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    let fascia = if v <= 9 { 0 } else if v <= 26 { 1 } else { 2 };
    let mut l = Lettore { d: dati, pos: 0 };
    let mut out = String::new();
    let mut byte_utf8 = true; // senza ECI si prova UTF-8, poi Latin-1
    loop {
        if l.rimasti() < 4 {
            break;
        }
        let modo = l.leggi(4)?;
        match modo {
            0 => break,
            1 => {
                let mut n = l.leggi([10, 12, 14][fascia])? as usize;
                while n >= 3 {
                    let g = l.leggi(10)?;
                    if g >= 1000 {
                        return None;
                    }
                    out.push_str(&format!("{g:03}"));
                    n -= 3;
                }
                if n == 2 {
                    out.push_str(&format!("{:02}", l.leggi(7)?));
                } else if n == 1 {
                    out.push_str(&format!("{}", l.leggi(4)?));
                }
            }
            2 => {
                let mut n = l.leggi([9, 11, 13][fascia])? as usize;
                while n >= 2 {
                    let g = l.leggi(11)? as usize;
                    out.push(*ALFA.get(g / 45)? as char);
                    out.push(*ALFA.get(g % 45)? as char);
                    n -= 2;
                }
                if n == 1 {
                    out.push(*ALFA.get(l.leggi(6)? as usize)? as char);
                }
            }
            4 => {
                let n = l.leggi([8, 16, 16][fascia])? as usize;
                let mut b = Vec::with_capacity(n);
                for _ in 0..n {
                    b.push(l.leggi(8)? as u8);
                }
                match (byte_utf8, std::str::from_utf8(&b)) {
                    (true, Ok(s)) => out.push_str(s),
                    _ => out.extend(b.iter().map(|&c| c as char)),
                }
            }
            7 => {
                let p = l.leggi(8)?;
                let eci = if p & 0x80 == 0 {
                    p
                } else if p & 0xC0 == 0x80 {
                    ((p & 0x3F) << 8) | l.leggi(8)?
                } else {
                    ((p & 0x1F) << 16) | l.leggi(16)?
                };
                byte_utf8 = eci == 26 || eci == 0;
            }
            8 => {
                let n = l.leggi([8, 10, 12][fascia])? as usize;
                for _ in 0..n {
                    l.leggi(13)?;
                    out.push('\u{FFFD}');
                }
            }
            3 => {
                l.leggi(16)?; // structured append
            }
            5 => {}
            9 => {
                l.leggi(8)?;
            }
            _ => return None,
        }
    }
    Some(out)
}

// ----------------------------------------------------------------------
// tutto insieme
// ----------------------------------------------------------------------

fn leggi_bit(b: &Bit, gf: &Gf, trovati: &mut Vec<String>) {
    let mut centri = trova_finder(b);
    let debug = std::env::var("QR_DEBUG").is_ok();
    if debug {
        eprintln!("centri {:?}", centri);
    }
    centri.retain(|c| c.conta >= 2);
    for c in centri.iter_mut() {
        *c = raffina(b, *c);
    }
    centri.sort_by(|a, b| b.conta.cmp(&a.conta));
    centri.truncate(15);
    // terne che formano un angolo retto, le più regolari prima
    let mut terne: Vec<(f32, [usize; 3])> = Vec::new();
    let n = centri.len();
    for i in 0..n {
        for j in i + 1..n {
            for k in j + 1..n {
                let t = [centri[i], centri[j], centri[k]];
                let (mn, mx) = t.iter().fold((f32::MAX, 0f32), |(a, b), c| (a.min(c.modulo), b.max(c.modulo)));
                if mx / mn > 1.5 {
                    continue;
                }
                let p = |c: &Centro| (c.x, c.y);
                let mut d = [
                    (dist(p(&t[1]), p(&t[2])), 0),
                    (dist(p(&t[0]), p(&t[2])), 1),
                    (dist(p(&t[0]), p(&t[1])), 2),
                ];
                d.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (a, b, c) = (d[0].0, d[1].0, d[2].0);
                let mm = (mn + mx) / 2.0;
                if a / mm < 8.0 || b / a > 1.6 {
                    continue;
                }
                let r = c * c / (a * a + b * b);
                if (r - 1.0).abs() > 0.35 {
                    continue;
                }
                terne.push(((b / a - 1.0) + (r - 1.0).abs(), [i, j, k]));
            }
        }
    }
    terne.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut usati: Vec<usize> = Vec::new();
    for (_, idx) in terne.into_iter().take(40) {
        if idx.iter().any(|i| usati.contains(i)) {
            continue;
        }
        let t: Vec<(f32, f32)> = idx.iter().map(|&i| (centri[i].x, centri[i].y)).collect();
        // l'angolo (in alto a sinistra) è opposto al lato più lungo
        let d01 = dist(t[0], t[1]);
        let d02 = dist(t[0], t[2]);
        let d12 = dist(t[1], t[2]);
        let (mut a, angolo, mut c) = if d12 >= d01 && d12 >= d02 {
            (t[1], t[0], t[2])
        } else if d02 >= d01 && d02 >= d12 {
            (t[0], t[1], t[2])
        } else {
            (t[0], t[2], t[1])
        };
        if (c.0 - angolo.0) * (a.1 - angolo.1) - (c.1 - angolo.1) * (a.0 - angolo.0) < 0.0 {
            std::mem::swap(&mut a, &mut c);
        }
        let (bl, tl, tr) = (a, angolo, c);
        let m = idx.iter().map(|&i| centri[i].modulo).sum::<f32>() / 3.0;
        let m_vero = (modulo_un_verso(b, tl, tr) + modulo_un_verso(b, tl, bl)) / 2.0;
        let m = if m_vero.is_finite() && m_vero >= 1.0 { m_vero } else { m };
        'dim: for dim in dimensioni(tl, tr, bl, m) {
            let angoli = angoli_br(b, tl, tr, bl, dim, m);
            // dimensione sbagliata: il formato non si legge con nessun angolo
            let leggibile = angoli.iter().any(|&(br, sorgente)| {
                griglia(b, tl, tr, br, bl, dim, sorgente).is_some_and(|mx| {
                    if debug {
                        eprintln!("terna {tl:?} {tr:?} {bl:?} br {br:?} m {m} dim {dim} formato {:?}", formato(&mx));
                        if let Ok(f) = std::env::var("QR_DUMP") {
                            let t: String = (0..dim).map(|y| (0..dim).map(|x| if mx.get(x, y) { '1' } else { '0' }).collect::<String>() + "\n").collect();
                            std::fs::write(format!("{f}_{dim}.txt"), t).unwrap();
                        }
                    }
                    formato(&mx).is_some()
                })
            });
            if !leggibile {
                continue;
            }
            // la prospettiva sposta l'angolo stimato: si cerca l'angolo che fa
            // tornare le righe di temporizzazione (moduli alternati bianco/nero)
            let mut prove: Vec<(i32, (f32, f32), f32)> = Vec::new();
            for &(br, sorgente) in &angoli {
                for iy in -12..=12 {
                    for ix in -12..=12 {
                        let p = (br.0 + ix as f32 * m * 0.5, br.1 + iy as f32 * m * 0.5);
                        let t = Prospettiva::quad_a_quad(
                            [(3.5, 3.5), (dim as f32 - 3.5, 3.5), (sorgente, sorgente), (3.5, dim as f32 - 3.5)],
                            [tl, tr, p, bl],
                        );
                        let lontano = ix * ix + iy * iy;
                        prove.push((punteggio_temporizzazione(b, &t, dim) * 10_000 - lontano, p, sorgente));
                    }
                }
            }
            prove.sort_by(|a, b| b.0.cmp(&a.0));
            // codici piccoli: si provano tutti (il controllo Reed-Solomon scarta quelli sbagliati)
            let quante = if dim <= 25 { prove.len() } else { 12 };
            for &(_, br, sorgente) in prove.iter().take(quante) {
                let Some(mx) = griglia(b, tl, tr, br, bl, dim, sorgente) else { continue };
                if let Some((v, dati)) = parole(&mx, gf) {
                    if let Some(s) = testo(&dati, v) {
                        if !trovati.contains(&s) {
                            trovati.push(s);
                        }
                        usati.extend_from_slice(&idx);
                        break 'dim;
                    }
                }
            }
        }
    }
}

fn dimezza(g: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = (w / 2, h / 2);
    let mut o = vec![0u8; nw * nh];
    for y in 0..nh {
        for x in 0..nw {
            let s = g[2 * y * w + 2 * x] as u32
                + g[2 * y * w + 2 * x + 1] as u32
                + g[(2 * y + 1) * w + 2 * x] as u32
                + g[(2 * y + 1) * w + 2 * x + 1] as u32;
            o[y * nw + x] = (s / 4) as u8;
        }
    }
    (o, nw, nh)
}

/// Tutti i codici QR leggibili nell'immagine (testo di ognuno).
pub fn leggi(img: &Immagine) -> Vec<String> {
    let gf = Gf::new();
    let mut trovati = Vec::new();
    let (mut g, mut w, mut h) = (grigi(img), img.larghezza as usize, img.altezza as usize);
    // a piena risoluzione, poi a metà (il rumore della foto si attenua)
    for giro in 0..3 {
        if w < 21 || h < 21 {
            break;
        }
        leggi_bit(&binarizza(&g, w, h), &gf, &mut trovati);
        if !trovati.is_empty() && giro > 0 {
            break;
        }
        if w.max(h) < 600 {
            break;
        }
        (g, w, h) = dimezza(&g, w, h);
    }
    trovati
}

/// Come [`leggi`], da un file JPEG o PNG.
pub fn leggi_file(dati: &[u8]) -> Vec<String> {
    match Immagine::decodifica(dati) {
        Ok(img) => leggi(&img),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabelle_coerenti() {
        // dati + correzioni = moduli disponibili, per ogni versione e livello
        for v in 1..=40 {
            let tot = moduli_dati(v) / 8;
            for l in 0..4 {
                let nb = BLOCCHI[l][v] as usize;
                let ecc = ECC_PER_BLOCCO[l][v] as usize;
                assert!(tot > nb * ecc, "v{v} l{l}");
            }
        }
        assert_eq!(moduli_dati(1) / 8, 26);
        assert_eq!(moduli_dati(40) / 8, 3706);
        assert_eq!(allineamenti(2), vec![6, 18]);
        assert_eq!(allineamenti(7), vec![6, 22, 38]);
        assert_eq!(allineamenti(32), vec![6, 34, 60, 86, 112, 138]);
        assert_eq!(bch(0b00101, 0x537, 11) ^ 0x5412, 0b100000011001110);
    }

    #[test]
    fn reed_solomon() {
        let gf = Gf::new();
        // codifica: resto della divisione per il generatore
        let ecc = 10;
        let mut gen = vec![1u8];
        for i in 0..ecc {
            gen = gf.prodotto(&gen, &[1, gf.pow(2, i)]);
        }
        let dati: Vec<u8> = (0..20u8).map(|i| i.wrapping_mul(37).wrapping_add(5)).collect();
        let mut msg = dati.clone();
        msg.extend(vec![0; ecc as usize]);
        let mut resto = msg.clone();
        for i in 0..dati.len() {
            let c = resto[i];
            if c != 0 {
                for j in 1..gen.len() {
                    resto[i + j] ^= gf.mul(gen[j], c);
                }
            }
        }
        msg[dati.len()..].copy_from_slice(&resto[dati.len()..]);
        let buono = msg.clone();
        assert!(correggi(&gf, &mut msg.clone(), ecc as usize));
        for errori in [&[3usize][..], &[0, 7, 15], &[1, 2, 3, 4, 29]] {
            let mut m = buono.clone();
            for &p in errori {
                m[p] ^= 0x5A ^ p as u8;
            }
            assert!(correggi(&gf, &mut m, ecc as usize), "{errori:?}");
            assert_eq!(m, buono);
        }
        let mut m = buono.clone();
        for p in 0..6 {
            m[p * 4] ^= 0xFF;
        }
        assert!(!correggi(&gf, &mut m, ecc as usize) || m != buono);
    }

    /// Codici generati con OpenCV (cartella `qr_prove`, se c'è): il nome del
    /// file accanto `.txt` contiene il testo atteso.
    #[test]
    fn codici_di_prova() {
        let Ok(dir) = std::env::var("NOTESPESE_QR") else { return };
        let mut ok = 0;
        let mut ko = Vec::new();
        let mut voci: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
        voci.sort();
        for p in voci {
            if p.extension().and_then(|e| e.to_str()) != Some("png") && p.extension().and_then(|e| e.to_str()) != Some("jpg") {
                continue;
            }
            let atteso = std::fs::read_to_string(p.with_extension("txt")).unwrap_or_default();
            let letti = leggi_file(&std::fs::read(&p).unwrap());
            if letti.iter().any(|l| *l == atteso) || (atteso.is_empty() && !letti.is_empty()) {
                ok += 1;
            } else {
                ko.push(format!("{} → {:?}", p.display(), letti));
            }
        }
        println!("letti {ok}, non letti {}:\n{}", ko.len(), ko.join("\n"));
        assert!(ko.is_empty());
    }
}
#[cfg(test)]
mod debug {
    #[test]
    fn uno() {
        let Ok(f) = std::env::var("QR_FILE") else { return };
        let r = super::leggi_file(&std::fs::read(f).unwrap());
        eprintln!("{r:?}");
    }
}
