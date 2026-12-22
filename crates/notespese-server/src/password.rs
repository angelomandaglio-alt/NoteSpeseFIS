//! Password delle pagine del server: PBKDF2-HMAC-SHA256 con sale casuale
//! (nel database solo l'impronta, mai la password), password provvisorie e
//! gettoni di sessione. Senza librerie esterne: SHA-256 è quello del core.

use notespese_core::impronta::sha256;

/// Giri di PBKDF2: lento abbastanza da frenare chi prova password a caso,
/// veloce per chi entra (circa un decimo di secondo).
const GIRI: u32 = 120_000;
const PREFISSO: &str = "pbkdf2-sha256";

/// Byte casuali del sistema operativo (per sali, gettoni e provvisorie).
pub fn casuali(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    if !dal_sistema(&mut v) {
        // riserva: semi casuali del processo (RandomState) mescolati con SHA-256
        let mut i = 0;
        while i < n {
            let semi = notespese_core::id::nuovo();
            let blocco = sha256(format!("{semi}{i}{:?}", std::time::SystemTime::now()).as_bytes());
            for b in blocco.iter().take(n - i) {
                v[i] = *b;
                i += 1;
            }
        }
    }
    v
}

#[cfg(unix)]
fn dal_sistema(v: &mut [u8]) -> bool {
    use std::io::Read;
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(v)).is_ok()
}

#[cfg(windows)]
fn dal_sistema(v: &mut [u8]) -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        // RtlGenRandom
        #[link_name = "SystemFunction036"]
        fn rtl_gen_random(buf: *mut u8, len: u32) -> u8;
    }
    unsafe { rtl_gen_random(v.as_mut_ptr(), v.len() as u32) != 0 }
}

#[cfg(not(any(unix, windows)))]
fn dal_sistema(_: &mut [u8]) -> bool {
    false
}

fn esadecimale(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn da_esadecimale(t: &str) -> Option<Vec<u8>> {
    if t.len() % 2 != 0 {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(t.get(i..i + 2)?, 16).ok()).collect()
}

fn hmac(chiave: &[u8], messaggio: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if chiave.len() > 64 {
        k[..32].copy_from_slice(&sha256(chiave));
    } else {
        k[..chiave.len()].copy_from_slice(chiave);
    }
    let mut dentro = Vec::with_capacity(64 + messaggio.len());
    dentro.extend(k.iter().map(|b| b ^ 0x36));
    dentro.extend_from_slice(messaggio);
    let h = sha256(&dentro);
    let mut fuori = Vec::with_capacity(96);
    fuori.extend(k.iter().map(|b| b ^ 0x5c));
    fuori.extend_from_slice(&h);
    sha256(&fuori)
}

fn pbkdf2(password: &[u8], sale: &[u8], giri: u32) -> [u8; 32] {
    let mut primo = sale.to_vec();
    primo.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac(password, &primo);
    let mut t = u;
    for _ in 1..giri {
        u = hmac(password, &u);
        for (a, b) in t.iter_mut().zip(u.iter()) {
            *a ^= b;
        }
    }
    t
}

/// Impronta da salvare: `pbkdf2-sha256$giri$sale$impronta` (esadecimale).
pub fn impronta(password: &str) -> String {
    impronta_con(password, GIRI)
}

fn impronta_con(password: &str, giri: u32) -> String {
    let sale = casuali(16);
    let h = pbkdf2(password.as_bytes(), &sale, giri);
    format!("{PREFISSO}${giri}${}${}", esadecimale(&sale), esadecimale(&h))
}

/// La password corrisponde all'impronta salvata? (confronto a tempo costante)
pub fn verifica(password: &str, salvata: &str) -> bool {
    let p: Vec<&str> = salvata.split('$').collect();
    let (Some(giri), Some(sale), Some(atteso)) = (
        p.get(1).and_then(|g| g.parse::<u32>().ok()),
        p.get(2).and_then(|s| da_esadecimale(s)),
        p.get(3).and_then(|h| da_esadecimale(h)),
    ) else {
        return false;
    };
    if p.len() != 4 || p[0] != PREFISSO || giri == 0 || atteso.len() != 32 {
        return false;
    }
    let h = pbkdf2(password.as_bytes(), &sale, giri);
    h.iter().zip(atteso.iter()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

/// Password provvisoria facile da dettare: 4 + 4 caratteri senza quelli che
/// si confondono (0/O, 1/l/I), es. «K7mP-2Qx9».
pub fn provvisoria() -> String {
    const LETTERE: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789";
    let b = casuali(8);
    let c: String = b.iter().map(|x| LETTERE[*x as usize % LETTERE.len()] as char).collect();
    format!("{}-{}", &c[..4], &c[4..])
}

/// Gettone di sessione (cookie): 32 byte casuali.
pub fn gettone() -> String {
    esadecimale(&casuali(32))
}

/// Regole per una password scelta da chi entra.
pub fn controlla_nuova(nuova: &str) -> Result<(), String> {
    if nuova.chars().count() < 8 {
        return Err("la password deve avere almeno 8 caratteri".into());
    }
    if nuova.trim() != nuova {
        return Err("la password non può iniziare o finire con uno spazio".into());
    }
    Ok(())
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn hmac_e_pbkdf2_come_lo_standard() {
        // RFC 4231, caso 2
        assert_eq!(esadecimale(&hmac(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        // RFC 7914 (PBKDF2-HMAC-SHA256, P="passwd", S="salt", c=1): primi 32 byte
        assert_eq!(esadecimale(&pbkdf2(b"passwd", b"salt", 1)), "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc");
    }

    #[test]
    fn impronta_e_verifica() {
        let h = impronta_con("Cantiere-2026", 1000);
        assert!(h.starts_with("pbkdf2-sha256$1000$"));
        assert!(verifica("Cantiere-2026", &h));
        assert!(!verifica("cantiere-2026", &h));
        assert!(!verifica("Cantiere-2026", ""));
        assert!(!verifica("x", "pbkdf2-sha256$1000$zz$zz"));
        // stesso testo, sale diverso
        assert_ne!(impronta_con("a", 10), impronta_con("a", 10));
    }

    #[test]
    fn provvisorie_e_gettoni() {
        let p = provvisoria();
        assert_eq!(p.len(), 9);
        assert_eq!(&p[4..5], "-");
        assert!(!p.contains(['0', 'O', '1', 'l', 'I']));
        assert_eq!(gettone().len(), 64);
        assert_ne!(gettone(), gettone());
        assert!(controlla_nuova("corta").is_err());
        assert!(controlla_nuova("abbastanza lunga").is_ok());
    }
}
