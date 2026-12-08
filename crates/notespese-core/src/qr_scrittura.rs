//! **Scrittura dei codici QR** (per l'attivazione dei telefoni), senza
//! librerie esterne: modo byte (UTF-8), correzione M, versioni da 1 a 10
//! (fino a circa 210 caratteri), maschera scelta con le penalità standard.
//! Il risultato si rilegge con [`crate::qr`] (prove).

/// Per ogni versione (1..=10), correzione M: (parole totali, parole di
/// correzione per blocco, blocchi: [(quanti, parole di dati)]).
const TABELLA_M: [(usize, usize, &[(usize, usize)]); 10] = [
    (26, 10, &[(1, 16)]),
    (44, 16, &[(1, 28)]),
    (70, 26, &[(1, 44)]),
    (100, 18, &[(2, 32)]),
    (134, 24, &[(2, 43)]),
    (172, 16, &[(4, 27)]),
    (196, 18, &[(4, 31)]),
    (242, 22, &[(2, 38), (2, 39)]),
    (292, 22, &[(3, 36), (2, 37)]),
    (346, 26, &[(4, 43), (1, 44)]),
];

/// Centri dei quadratini di allineamento per versione.
const ALLINEAMENTO: [&[usize]; 10] = [&[], &[6, 18], &[6, 22], &[6, 26], &[6, 30], &[6, 34], &[6, 22, 38], &[6, 24, 42], &[6, 26, 46], &[6, 28, 50]];

// ---- Reed-Solomon in GF(256), polinomio 0x11D ----

fn gf_tabelle() -> ([u8; 256], [u8; 256]) {
    let mut esp = [0u8; 256];
    let mut log = [0u8; 256];
    let mut x: u16 = 1;
    for (i, e) in esp.iter_mut().enumerate().take(255) {
        *e = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11D;
        }
    }
    esp[255] = esp[0];
    (esp, log)
}

fn gf_mul(a: u8, b: u8, esp: &[u8; 256], log: &[u8; 256]) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    esp[(log[a as usize] as usize + log[b as usize] as usize) % 255]
}

/// Parole di correzione per un blocco di dati.
fn correzione(dati: &[u8], n: usize) -> Vec<u8> {
    let (esp, log) = gf_tabelle();
    // polinomio generatore (x - a^0)(x - a^1)…(x - a^(n-1))
    let mut g = vec![1u8];
    for i in 0..n {
        let mut nuovo = vec![0u8; g.len() + 1];
        for (j, &c) in g.iter().enumerate() {
            nuovo[j] ^= c;
            nuovo[j + 1] ^= gf_mul(c, esp[i], &esp, &log);
        }
        g = nuovo;
    }
    let mut resto = vec![0u8; n];
    for &d in dati {
        let f = d ^ resto[0];
        resto.remove(0);
        resto.push(0);
        for k in 0..n {
            resto[k] ^= gf_mul(g[k + 1], f, &esp, &log);
        }
    }
    resto
}

// ---- dati ----

fn bit_dati(testo: &[u8], versione: usize) -> Option<Vec<u8>> {
    let (_, _, blocchi) = TABELLA_M[versione - 1];
    let capacita: usize = blocchi.iter().map(|(n, d)| n * d).sum();
    let bit_conteggio = if versione <= 9 { 8 } else { 16 };
    let mut b: Vec<bool> = Vec::new();
    let metti = |v: u32, n: usize, b: &mut Vec<bool>| {
        for i in (0..n).rev() {
            b.push(v >> i & 1 == 1);
        }
    };
    metti(0b0100, 4, &mut b);
    if bit_conteggio == 8 && testo.len() > 255 {
        return None;
    }
    metti(testo.len() as u32, bit_conteggio, &mut b);
    for &c in testo {
        metti(c as u32, 8, &mut b);
    }
    if b.len() > capacita * 8 {
        return None;
    }
    let fine = (capacita * 8 - b.len()).min(4);
    metti(0, fine, &mut b);
    while b.len() % 8 != 0 {
        b.push(false);
    }
    let mut parole: Vec<u8> = b.chunks(8).map(|c| c.iter().fold(0u8, |a, &x| a << 1 | x as u8)).collect();
    let mut riempi = [0xECu8, 0x11].iter().cycle();
    while parole.len() < capacita {
        parole.push(*riempi.next().unwrap());
    }
    Some(parole)
}

/// Parole finali (dati e correzione intercalati).
fn parole_finali(dati: &[u8], versione: usize) -> Vec<u8> {
    let (_, ec, gruppi) = TABELLA_M[versione - 1];
    let mut blocchi: Vec<&[u8]> = Vec::new();
    let mut i = 0;
    for &(n, d) in gruppi {
        for _ in 0..n {
            blocchi.push(&dati[i..i + d]);
            i += d;
        }
    }
    let corr: Vec<Vec<u8>> = blocchi.iter().map(|b| correzione(b, ec)).collect();
    let mut out = Vec::new();
    let max = blocchi.iter().map(|b| b.len()).max().unwrap_or(0);
    for k in 0..max {
        for b in &blocchi {
            if k < b.len() {
                out.push(b[k]);
            }
        }
    }
    for k in 0..ec {
        for c in &corr {
            out.push(c[k]);
        }
    }
    out
}

// ---- matrice ----

struct Matrice {
    n: usize,
    nero: Vec<bool>,
    riservato: Vec<bool>,
}

impl Matrice {
    fn metti(&mut self, x: usize, y: usize, nero: bool) {
        self.nero[y * self.n + x] = nero;
        self.riservato[y * self.n + x] = true;
    }

    fn quadrato(&mut self, cx: i32, cy: i32) {
        for dy in -4..=4i32 {
            for dx in -4..=4i32 {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x >= self.n as i32 || y >= self.n as i32 {
                    continue;
                }
                let d = dx.abs().max(dy.abs());
                self.metti(x as usize, y as usize, d != 2 && d != 4);
            }
        }
    }
}

fn bch(valore: u32, poli: u32, bit_poli: u32) -> u32 {
    let mut v = valore << (bit_poli - 1);
    let alto = |x: u32| 32 - x.leading_zeros();
    while alto(v) >= bit_poli {
        v ^= poli << (alto(v) - bit_poli);
    }
    v
}

fn maschera(m: usize, x: usize, y: usize) -> bool {
    match m {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (y / 2 + x / 3) % 2 == 0,
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3) % 2 == 0,
        _ => ((x + y) % 2 + (x * y) % 3) % 2 == 0,
    }
}

fn base(versione: usize) -> Matrice {
    let n = 17 + 4 * versione;
    let mut m = Matrice { n, nero: vec![false; n * n], riservato: vec![false; n * n] };
    m.quadrato(3, 3);
    m.quadrato(n as i32 - 4, 3);
    m.quadrato(3, n as i32 - 4);
    for i in 8..n - 8 {
        m.metti(i, 6, i % 2 == 0);
        m.metti(6, i, i % 2 == 0);
    }
    let pos = ALLINEAMENTO[versione - 1];
    for &cy in pos {
        for &cx in pos {
            if (cx == 6 && cy == 6) || (cx == 6 && cy == n - 7) || (cx == n - 7 && cy == 6) {
                continue;
            }
            for dy in -2..=2i32 {
                for dx in -2..=2i32 {
                    let d = dx.abs().max(dy.abs());
                    m.metti((cx as i32 + dx) as usize, (cy as i32 + dy) as usize, d != 1);
                }
            }
        }
    }
    // zone del formato (riservate) e modulo scuro
    for i in 0..9 {
        m.riservato[8 * n + i] = true;
        m.riservato[i * n + 8] = true;
    }
    for i in 0..8 {
        m.riservato[8 * n + n - 1 - i] = true;
        m.riservato[(n - 1 - i) * n + 8] = true;
    }
    m.metti(8, n - 8, true);
    // informazioni di versione (7 e oltre)
    if versione >= 7 {
        let v = (versione as u32) << 12 | bch(versione as u32, 0x1F25, 13);
        for i in 0..18 {
            let bit = v >> i & 1 == 1;
            let (a, b) = (i / 3, i % 3 + n - 11);
            m.metti(a, b, bit);
            m.metti(b, a, bit);
        }
    }
    m
}

fn formato(m: &mut Matrice, mask: usize) {
    let n = m.n;
    // correzione M = 00
    let dati = mask as u32;
    let f = (dati << 10 | bch(dati, 0x537, 11)) ^ 0x5412;
    let bit = |i: u32| f >> i & 1 == 1;
    for i in 0..15u32 {
        let b = bit(i);
        // vicino al quadrato in alto a sinistra
        let (x, y) = match i {
            0..=5 => (8, i as usize),
            6 => (8, 7),
            7 => (8, 8),
            8 => (7, 8),
            _ => (14 - i as usize, 8),
        };
        m.nero[y * n + x] = b;
        // copia: in basso a sinistra e in alto a destra
        let (x2, y2) = if i < 8 { (n - 1 - i as usize, 8) } else { (8, n - 15 + i as usize) };
        m.nero[y2 * n + x2] = b;
    }
    m.nero[(n - 8) * n + 8] = true;
}

fn penalita(m: &Matrice) -> u32 {
    let n = m.n;
    let g = |x: usize, y: usize| m.nero[y * n + x];
    let mut p = 0u32;
    // 1: file di 5 o più dello stesso colore
    for verticale in [false, true] {
        for a in 0..n {
            let mut corsa = 1;
            for b in 1..n {
                let (c0, c1) = if verticale { (g(a, b - 1), g(a, b)) } else { (g(b - 1, a), g(b, a)) };
                if c0 == c1 {
                    corsa += 1;
                } else {
                    if corsa >= 5 {
                        p += corsa - 2;
                    }
                    corsa = 1;
                }
            }
            if corsa >= 5 {
                p += corsa - 2;
            }
        }
    }
    // 2: quadrati 2×2
    for y in 0..n - 1 {
        for x in 0..n - 1 {
            let c = g(x, y);
            if c == g(x + 1, y) && c == g(x, y + 1) && c == g(x + 1, y + 1) {
                p += 3;
            }
        }
    }
    // 3: motivo che somiglia ai quadrati degli angoli
    let motivo = [true, false, true, true, true, false, true, false, false, false, false];
    for y in 0..n {
        for x in 0..n.saturating_sub(10) {
            for verticale in [false, true] {
                let leggi = |k: usize| if verticale { g(y, x + k) } else { g(x + k, y) };
                if (0..11).all(|k| leggi(k) == motivo[k]) || (0..11).all(|k| leggi(k) == motivo[10 - k]) {
                    p += 40;
                }
            }
        }
    }
    // 4: equilibrio tra bianco e nero
    let neri = m.nero.iter().filter(|&&b| b).count();
    let perc = neri * 100 / (n * n);
    p += ((perc as i32 - 50).unsigned_abs() / 5 * 10) as u32;
    p
}

/// Moduli del QR del testo (`true` = nero), lato `n`. `None` se il testo è
/// troppo lungo (oltre la versione 10).
pub fn codifica(testo: &str) -> Option<(usize, Vec<bool>)> {
    let byte = testo.as_bytes();
    let versione = (1..=10).find(|&v| bit_dati(byte, v).is_some())?;
    let dati = bit_dati(byte, versione)?;
    let parole = parole_finali(&dati, versione);
    let bits: Vec<bool> = parole.iter().flat_map(|w| (0..8).rev().map(move |i| w >> i & 1 == 1)).collect();
    let modello = base(versione);
    let n = modello.n;
    // posizioni dei dati: a zigzag da destra, due colonne alla volta
    let mut posti = Vec::new();
    let mut x = n as i32 - 1;
    let mut su = true;
    while x > 0 {
        if x == 6 {
            x -= 1;
        }
        for k in 0..n {
            let y = if su { n - 1 - k } else { k };
            for dx in 0..2 {
                let xx = (x - dx) as usize;
                if !modello.riservato[y * n + xx] {
                    posti.push((xx, y));
                }
            }
        }
        su = !su;
        x -= 2;
    }
    let mut migliore: Option<(u32, Matrice)> = None;
    for mask in 0..8 {
        let mut m = Matrice { n, nero: modello.nero.clone(), riservato: modello.riservato.clone() };
        for (i, &(x, y)) in posti.iter().enumerate() {
            let b = bits.get(i).copied().unwrap_or(false);
            m.nero[y * n + x] = b ^ maschera(mask, x, y);
        }
        formato(&mut m, mask);
        let p = penalita(&m);
        if migliore.as_ref().map_or(true, |(q, _)| p < *q) {
            migliore = Some((p, m));
        }
    }
    let m = migliore?.1;
    Some((n, m.nero))
}

/// Il QR come disegno SVG (con il margine bianco di 4 moduli), lato `px` pixel.
pub fn svg(testo: &str, px: u32) -> Option<String> {
    let (n, nero) = codifica(testo)?;
    let lato = n + 8;
    let mut d = String::new();
    for y in 0..n {
        for x in 0..n {
            if nero[y * n + x] {
                d.push_str(&format!("M{},{}h1v1h-1z", x + 4, y + 4));
            }
        }
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{px}\" height=\"{px}\" viewBox=\"0 0 {lato} {lato}\" shape-rendering=\"crispEdges\" role=\"img\" aria-label=\"Codice QR\"><rect width=\"{lato}\" height=\"{lato}\" fill=\"#fff\"/><path d=\"{d}\" fill=\"#000\"/></svg>"
    ))
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::immagine::Immagine;

    /// Disegna il QR in un'immagine e lo rilegge con il lettore del programma.
    fn rileggi(testo: &str) -> Vec<String> {
        let (n, nero) = codifica(testo).unwrap();
        let scala = 6;
        let lato = (n + 8) * scala;
        let mut rgba = vec![255u8; lato * lato * 4];
        for y in 0..n {
            for x in 0..n {
                if nero[y * n + x] {
                    for dy in 0..scala {
                        for dx in 0..scala {
                            let i = (((y + 4) * scala + dy) * lato + (x + 4) * scala + dx) * 4;
                            rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
                        }
                    }
                }
            }
        }
        crate::qr::leggi(&Immagine { larghezza: lato as u32, altezza: lato as u32, rgba })
    }

    #[test]
    fn si_rilegge() {
        for testo in [
            "ciao",
            "notespese:attiva?server=http%3A%2F%2F10.105.197.132%3A8080&codice=4K7P-92QM",
            "notespese:attiva?v=1&server=http%3A%2F%2F10.105.197.132%3A8080&codice=4K7P-92QM&azienda=FIS%20Impianti&wg_endpoint=vpn.fis.it%3A51820&wg_chiave=Abcdefghijklmnopqrstuvwxyz0123456789ABCDEFG%3D&wg_ip=10.8.0.23%2F32",
            "Ясса – 74,00 BYN",
        ] {
            assert_eq!(rileggi(testo), vec![testo.to_string()], "{testo}");
        }
        assert!(codifica(&"x".repeat(400)).is_none());
        assert!(svg("ciao", 200).unwrap().starts_with("<svg"));
    }
}
