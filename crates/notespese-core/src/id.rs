//! Identificativi univoci universali (**UUID** versione 4), senza librerie
//! esterne.
//!
//! Ogni record ha un UUID invece di un numero progressivo: due dispositivi
//! (PC e telefono, o due colleghi) non creano mai lo stesso identificativo,
//! così la sincronizzazione con il server non ha conflitti di numeri.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

/// 16 byte casuali. `RandomState` prende i semi dal sistema operativo; si
/// mescolano con l'ora, il processo e un contatore.
fn casuali() -> [u8; 16] {
    static CONTATORE: AtomicU64 = AtomicU64::new(0);
    let n = CONTATORE.fetch_add(1, Ordering::Relaxed);
    let ora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut out = [0u8; 16];
    for (i, parte) in out.chunks_mut(8).enumerate() {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(n);
        h.write_u128(ora);
        h.write_u32(std::process::id());
        h.write_usize(i);
        parte.copy_from_slice(&h.finish().to_le_bytes());
    }
    out
}

/// UUID fisso di un apparecchio, ricavato dal suo identificativo di sistema
/// (Android: ANDROID_ID; resta uguale anche se si cancellano i dati o si
/// reinstalla l'app). Così lo stesso telefono riattivato resta un dispositivo
/// solo sul server, invece di comparire due volte.
pub fn da_apparecchio(identificativo: &str) -> String {
    let mut b = [0u8; 16];
    b.copy_from_slice(&crate::impronta::sha256(format!("notespese:{}", identificativo.trim()).as_bytes())[..16]);
    b[6] = (b[6] & 0x0f) | 0x50; // versione 5 (da nome)
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

#[test]
fn stesso_apparecchio_stesso_id() {
    assert_eq!(da_apparecchio("a1b2c3"), da_apparecchio(" a1b2c3 "));
    assert_ne!(da_apparecchio("a1b2c3"), da_apparecchio("a1b2c4"));
    assert!(valido(&da_apparecchio("a1b2c3")));
}

/// Nuovo UUID v4 come testo: `xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`.
pub fn nuovo() -> String {
    let mut b = casuali();
    b[6] = (b[6] & 0x0f) | 0x40; // versione 4
    b[8] = (b[8] & 0x3f) | 0x80; // variante RFC 4122
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// Lettere e cifre dei codici di attivazione: niente 0/O, 1/I/L, che si
/// confondono quando si ricopiano a mano.
const ALFABETO_CODICI: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// Codice di attivazione da ricopiare a mano: `4K7P-92QM`.
pub fn codice_breve() -> String {
    let b = casuali();
    let c: String = b.iter().take(8).map(|x| ALFABETO_CODICI[*x as usize % ALFABETO_CODICI.len()] as char).collect();
    format!("{}-{}", &c[..4], &c[4..])
}

/// Codice scritto dall'utente nella forma giusta (maiuscole, trattino al
/// centro, spazi tolti): `4k7p 92qm` → `4K7P-92QM`.
pub fn normalizza_codice(s: &str) -> String {
    let c: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    if c.len() == 8 {
        format!("{}-{}", &c[..4], &c[4..])
    } else {
        c
    }
}

/// `true` se il testo ha la forma di un UUID.
pub fn valido(s: &str) -> bool {
    let p: Vec<&str> = s.split('-').collect();
    p.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&p)
            .all(|(n, x)| x.len() == *n && x.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
mod prova_codici {
    #[test]
    fn codici() {
        let c = super::codice_breve();
        assert_eq!(c.len(), 9);
        assert!(!c.contains(['0', 'O', '1', 'I', 'L']));
        assert_ne!(c, super::codice_breve());
        assert_eq!(super::normalizza_codice(" 4k7p 92qm "), "4K7P-92QM");
        assert_eq!(super::normalizza_codice(&c.to_lowercase()), c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forma_e_unicita() {
        let mut visti = std::collections::HashSet::new();
        for _ in 0..10_000 {
            let u = nuovo();
            assert!(valido(&u), "{u}");
            assert_eq!(&u[14..15], "4");
            assert!(visti.insert(u));
        }
    }
}
