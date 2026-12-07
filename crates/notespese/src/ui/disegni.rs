//! Icone **disegnate dal programma** (niente file PNG): forme semplici con
//! sfumature e bordi lisci, nello stesso stile lucido delle altre icone.
//!
//! * [`auto`]: l'auto vista di lato (rimborsi chilometrici, «Nuovo percorso»).

/// Lato delle icone, come i PNG (96×96).
pub const LATO: usize = 96;

type Colore = [f32; 4];

fn mescola(a: Colore, b: Colore, t: f32) -> Colore {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

fn rgb(r: u8, g: u8, b: u8) -> Colore {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// Punto dentro un poligono (regola pari-dispari).
fn nel_poligono(x: f32, y: f32, p: &[(f32, f32)]) -> bool {
    let mut dentro = false;
    let mut j = p.len() - 1;
    for i in 0..p.len() {
        let (xi, yi) = p[i];
        let (xj, yj) = p[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            dentro = !dentro;
        }
        j = i;
    }
    dentro
}

/// Rettangolo con gli angoli arrotondati.
fn nel_rettangolo(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    x >= x0 && x <= x1 && y >= y0 && y <= y1 && (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

fn nel_cerchio(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> bool {
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

/// Disegna con 4×4 campioni per pixel: `colore(x, y)` dà il colore del punto
/// (trasparente fuori dal disegno). Ritorna i pixel RGBA.
fn disegna(colore: impl Fn(f32, f32) -> Colore) -> Vec<u8> {
    const N: usize = 4;
    let mut out = vec![0u8; LATO * LATO * 4];
    for py in 0..LATO {
        for px in 0..LATO {
            let mut somma = [0.0f32; 4];
            for sy in 0..N {
                for sx in 0..N {
                    let x = px as f32 + (sx as f32 + 0.5) / N as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / N as f32;
                    let c = colore(x, y);
                    // colori premoltiplicati per mediare i bordi
                    somma[0] += c[0] * c[3];
                    somma[1] += c[1] * c[3];
                    somma[2] += c[2] * c[3];
                    somma[3] += c[3];
                }
            }
            let a = somma[3] / (N * N) as f32;
            let i = (py * LATO + px) * 4;
            if a > 0.0 {
                for k in 0..3 {
                    out[i + k] = ((somma[k] / somma[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                out[i + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    out
}

/// Sovrappone `sopra` a `sotto`.
fn sopra(sotto: Colore, sopra: Colore) -> Colore {
    let a = sopra[3] + sotto[3] * (1.0 - sopra[3]);
    if a <= 0.0 {
        return [0.0; 4];
    }
    let c = |k: usize| (sopra[k] * sopra[3] + sotto[k] * sotto[3] * (1.0 - sopra[3])) / a;
    [c(0), c(1), c(2), a]
}

/// L'auto vista di lato, lilla e lucida, con l'ombra sotto.
pub fn auto() -> Vec<u8> {
    // lilla: tranquilla, non deve sembrare un allarme
    let carrozzeria_alta = rgb(0xC9, 0xB3, 0xE8);
    let carrozzeria_bassa = rgb(0x7A, 0x5C, 0xA8);
    let vetro_alto = rgb(0xE3, 0xF2, 0xFD);
    let vetro_basso = rgb(0x64, 0xA6, 0xD8);
    let cabina = [(22.0, 46.0), (33.0, 27.0), (40.0, 24.5), (63.0, 24.5), (69.0, 27.0), (81.0, 46.0)];
    let vetro_dietro = [(30.0, 44.0), (37.5, 30.5), (48.5, 30.5), (48.5, 44.0)];
    let vetro_davanti = [(52.5, 44.0), (52.5, 30.5), (64.5, 30.5), (73.5, 44.0)];
    let ruote = [(27.0, 68.0), (71.0, 68.0)];
    disegna(|x, y| {
        let mut c: Colore = [0.0; 4];
        // ombra sotto l'auto
        let ombra = ((x - 49.0) / 42.0).powi(2) + ((y - 79.0) / 4.5).powi(2);
        if ombra <= 1.0 {
            c = [0.0, 0.0, 0.0, 0.28 * (1.0 - ombra)];
        }
        // carrozzeria: parte bassa e cabina
        let in_corpo = nel_rettangolo(x, y, 6.0, 42.0, 91.0, 70.0, 9.0) || nel_poligono(x, y, &cabina);
        if in_corpo {
            let t = (y - 24.0) / 46.0;
            let mut k = mescola(carrozzeria_alta, carrozzeria_bassa, t);
            // riflesso lungo la fiancata
            if (47.0..51.5).contains(&y) && x > 12.0 && x < 86.0 {
                k = mescola(k, [1.0, 1.0, 1.0, 1.0], 0.35);
            }
            // linea della portiera
            if (x - 50.5).abs() < 0.6 && y > 30.0 && y < 64.0 {
                k = mescola(k, [0.25, 0.15, 0.4, 1.0], 0.5);
            }
            c = sopra(c, k);
        }
        // vetri
        if nel_poligono(x, y, &vetro_dietro) || nel_poligono(x, y, &vetro_davanti) {
            let mut v = mescola(vetro_alto, vetro_basso, (y - 30.0) / 14.0);
            // riflesso obliquo sul vetro
            if (x - y * 0.6 - 35.0).abs() < 2.0 || (x - y * 0.6 - 50.0).abs() < 1.5 {
                v = mescola(v, [1.0, 1.0, 1.0, 1.0], 0.55);
            }
            c = sopra(c, v);
        }
        // faro davanti, luce dietro
        if nel_rettangolo(x, y, 84.0, 49.0, 91.0, 55.0, 2.5) {
            c = sopra(c, mescola(rgb(0xFF, 0xF9, 0xC4), rgb(0xFF, 0xC1, 0x07), (y - 49.0) / 6.0));
        }
        if nel_rettangolo(x, y, 6.0, 48.0, 10.0, 55.0, 2.0) {
            c = sopra(c, rgb(0x4A, 0x35, 0x6E));
        }
        // paraurti scuri
        if nel_rettangolo(x, y, 4.0, 62.0, 16.0, 68.0, 3.0) || nel_rettangolo(x, y, 81.0, 62.0, 93.0, 68.0, 3.0) {
            c = sopra(c, rgb(0x3A, 0x3A, 0x3A));
        }
        // ruote: gomma, cerchione, mozzo
        for (cx, cy) in ruote {
            if nel_cerchio(x, y, cx, cy, 12.5) {
                c = sopra(c, rgb(0x1E, 0x1E, 0x1E));
            }
            if nel_cerchio(x, y, cx, cy, 6.5) {
                let t = ((x - cx) + (y - cy)) / 13.0 + 0.5;
                c = sopra(c, mescola(rgb(0xF5, 0xF5, 0xF5), rgb(0x8C, 0x8C, 0x8C), t));
            }
            if nel_cerchio(x, y, cx, cy, 2.0) {
                c = sopra(c, rgb(0x55, 0x55, 0x55));
            }
        }
        c
    })
}

#[cfg(test)]
mod prove {
    #[test]
    fn auto_disegnata() {
        let p = super::auto();
        assert_eq!(p.len(), super::LATO * super::LATO * 4);
        // centro della ruota dietro: scuro e pieno; angolo in alto: trasparente
        let i = (68 * super::LATO + 27) * 4;
        assert!(p[i + 3] == 255 && p[i] < 120);
        assert_eq!(p[3], 0);
    }
}
