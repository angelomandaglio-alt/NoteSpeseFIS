//! **Km suggeriti** per un percorso in auto: da partenza e arrivo scritti a
//! parole, con OpenStreetMap (Nominatim per trovare i luoghi, OSRM per la
//! strada). È solo un suggerimento: i km si possono sempre correggere.
//!
//! Partenza e arrivo vengono mandati ai server di OpenStreetMap; senza
//! internet non succede niente e i km si scrivono a mano.

use crate::cambi::scarica;

/// Coordinate di un luogo (latitudine, longitudine).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Punto {
    pub lat: f64,
    pub lon: f64,
}

/// Testo pronto per un indirizzo web (lettere e cifre restano, il resto %XX).
pub fn codifica_url(t: &str) -> String {
    let mut o = String::new();
    for b in t.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// Primo numero dopo `"chiave":` (anche tra virgolette) in un testo JSON.
fn numero_dopo(json: &str, chiave: &str) -> Option<f64> {
    let k = format!("\"{chiave}\"");
    let i = json.find(&k)? + k.len();
    let resto = json[i..].trim_start().strip_prefix(':')?.trim_start();
    let resto = resto.strip_prefix('"').unwrap_or(resto);
    let fine = resto
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E' || c == '+'))
        .unwrap_or(resto.len());
    resto[..fine].parse().ok()
}

/// Dove si trova un luogo scritto a parole («Via Roma 1, Brescia»).
pub fn trova_luogo(testo: &str) -> Result<Punto, String> {
    if testo.trim().is_empty() {
        return Err("luogo vuoto".into());
    }
    let url = format!(
        "https://nominatim.openstreetmap.org/search?format=json&limit=1&q={}",
        codifica_url(testo)
    );
    let json = scarica(&url)?;
    leggi_luogo(&json).ok_or_else(|| format!("«{}» non trovato sulla mappa", testo.trim()))
}

fn leggi_luogo(json: &str) -> Option<Punto> {
    Some(Punto { lat: numero_dopo(json, "lat")?, lon: numero_dopo(json, "lon")? })
}

/// Km di strada tra due punti (percorso in auto più veloce).
pub fn km_strada(da: Punto, a: Punto) -> Result<u32, String> {
    let url = format!(
        "https://router.project-osrm.org/route/v1/driving/{:.6},{:.6};{:.6},{:.6}?overview=false",
        da.lon, da.lat, a.lon, a.lat
    );
    let json = scarica(&url)?;
    leggi_km(&json).ok_or_else(|| "strada non trovata".into())
}

fn leggi_km(json: &str) -> Option<u32> {
    // la distanza del primo percorso, in metri
    let i = json.find("\"routes\"")?;
    let metri = numero_dopo(&json[i..], "distance")?;
    Some((metri / 1000.0).round() as u32)
}

/// Km suggeriti tra due luoghi scritti a parole.
pub fn km_suggeriti(partenza: &str, arrivo: &str) -> Result<u32, String> {
    let da = trova_luogo(partenza)?;
    let a = trova_luogo(arrivo)?;
    km_strada(da, a)
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn lettura_risposte() {
        assert_eq!(codifica_url("Via Roma 1, Brescia"), "Via+Roma+1%2C+Brescia");
        let n = r#"[{"place_id":123,"lat":"45.5398","lon":"10.2201","display_name":"Brescia"}]"#;
        assert_eq!(leggi_luogo(n), Some(Punto { lat: 45.5398, lon: 10.2201 }));
        assert_eq!(leggi_luogo("[]"), None);
        let o = r#"{"code":"Ok","routes":[{"legs":[{"distance":95213.4}],"distance":95213.4,"duration":4123.1}],"waypoints":[{"distance":3.1}]}"#;
        assert_eq!(leggi_km(o), Some(95));
        assert_eq!(leggi_km(r#"{"code":"NoRoute","routes":[]}"#), None);
    }
}
