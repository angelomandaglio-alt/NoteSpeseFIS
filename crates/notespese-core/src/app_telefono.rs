//! **App del telefono distribuita dal server**: il server tiene l'ultimo
//! APK (scaricato da GitHub o copiato a mano) e i telefoni, quando
//! sincronizzano, vedono se c'è una versione più nuova e la scaricano dal
//! server sulla rete locale.
//!
//! Qui: la versione scritta dentro l'APK (`versionCode`, `versionName` del
//! manifest, che nell'APK è in XML binario).

/// Versione di un APK: (versionCode, versionName).
pub fn versione_apk(apk: &[u8]) -> Result<(i64, String), String> {
    let manifest = crate::xlsx_lettura::apri_zip_solo(apk, |n| n == "AndroidManifest.xml")
        .map_err(|_| "non è un'app Android (.apk)".to_string())?
        .into_iter()
        .next()
        .ok_or("non è un'app Android (.apk): manca il manifest")?
        .1;
    versione_manifest(&manifest)
}

// risorse Android degli attributi (se il nome non c'è)
const ID_VERSION_CODE: u32 = 0x0101_021b;
const ID_VERSION_NAME: u32 = 0x0101_021c;

/// Versione dal manifest in XML binario di Android.
pub fn versione_manifest(x: &[u8]) -> Result<(i64, String), String> {
    let u16le = |i: usize| -> Option<usize> { Some(u16::from_le_bytes(x.get(i..i + 2)?.try_into().ok()?) as usize) };
    let u32le = |i: usize| -> Option<u32> { Some(u32::from_le_bytes(x.get(i..i + 4)?.try_into().ok()?)) };
    let rotto = || "manifest dell'app non leggibile".to_string();
    if u16le(0) != Some(0x0003) {
        return Err(rotto());
    }
    let mut stringhe: Vec<String> = Vec::new();
    let mut risorse: Vec<u32> = Vec::new();
    let mut p = u16le(2).ok_or_else(rotto)?;
    while p + 8 <= x.len() {
        let tipo = u16le(p).ok_or_else(rotto)?;
        let testa = u16le(p + 2).ok_or_else(rotto)?;
        let lung = u32le(p + 4).ok_or_else(rotto)? as usize;
        if lung < 8 {
            return Err(rotto());
        }
        match tipo {
            // stringhe
            0x0001 => {
                let n = u32le(p + 8).ok_or_else(rotto)? as usize;
                let utf8 = u32le(p + 16).ok_or_else(rotto)? & (1 << 8) != 0;
                let inizio = p + u32le(p + 20).ok_or_else(rotto)? as usize;
                for i in 0..n {
                    let mut q = inizio + u32le(p + testa + 4 * i).ok_or_else(rotto)? as usize;
                    let s = if utf8 {
                        // lunghezza in caratteri, poi in byte (1 o 2 byte ciascuna)
                        q += if x.get(q).ok_or_else(rotto)? & 0x80 != 0 { 2 } else { 1 };
                        let mut nb = *x.get(q).ok_or_else(rotto)? as usize;
                        if nb & 0x80 != 0 {
                            nb = ((nb & 0x7f) << 8) | *x.get(q + 1).ok_or_else(rotto)? as usize;
                            q += 1;
                        }
                        q += 1;
                        String::from_utf8_lossy(x.get(q..q + nb).ok_or_else(rotto)?).to_string()
                    } else {
                        let mut nc = u16le(q).ok_or_else(rotto)?;
                        if nc & 0x8000 != 0 {
                            nc = ((nc & 0x7fff) << 16) | u16le(q + 2).ok_or_else(rotto)?;
                            q += 2;
                        }
                        q += 2;
                        let u: Vec<u16> = (0..nc).filter_map(|k| u16le(q + 2 * k).map(|v| v as u16)).collect();
                        String::from_utf16_lossy(&u)
                    };
                    stringhe.push(s);
                }
            }
            // mappa delle risorse: per ogni stringa (nome di attributo) il suo id
            0x0180 => {
                risorse = (0..(lung - testa) / 4).filter_map(|i| u32le(p + testa + 4 * i)).collect();
            }
            // inizio di un elemento: <manifest …>
            0x0102 => {
                let e = p + testa;
                let nome = u32le(e + 4).ok_or_else(rotto)? as usize;
                if stringhe.get(nome).map(String::as_str) == Some("manifest") {
                    let primo = u16le(e + 8).ok_or_else(rotto)?;
                    let dim = u16le(e + 10).ok_or_else(rotto)?;
                    let quanti = u16le(e + 12).ok_or_else(rotto)?;
                    let (mut codice, mut nome_v) = (None, None);
                    for k in 0..quanti {
                        let a = e + primo + k * dim;
                        let n = u32le(a + 4).ok_or_else(rotto)? as usize;
                        let grezzo = u32le(a + 8).ok_or_else(rotto)?;
                        let tipo_dato = *x.get(a + 15).ok_or_else(rotto)?;
                        let dato = u32le(a + 16).ok_or_else(rotto)?;
                        let id = risorse.get(n).copied();
                        let chi = stringhe.get(n).map(String::as_str).unwrap_or("");
                        if chi == "versionCode" || id == Some(ID_VERSION_CODE) {
                            codice = Some(dato as i32 as i64);
                        } else if chi == "versionName" || id == Some(ID_VERSION_NAME) {
                            let i = if tipo_dato == 0x03 { dato } else { grezzo };
                            nome_v = stringhe.get(i as usize).cloned();
                        }
                    }
                    return Ok((codice.ok_or("nel manifest manca il numero di versione")?, nome_v.unwrap_or_default()));
                }
            }
            _ => {}
        }
        p += lung;
    }
    Err(rotto())
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn non_e_un_apk() {
        assert!(versione_apk(b"ciao").is_err());
        assert!(versione_manifest(&[3, 0, 8, 0, 8, 0, 0, 0]).is_err());
    }

    /// Con un APK vero (se c'è): NS_APK=percorso cargo test
    #[test]
    fn apk_vero() {
        let Ok(p) = std::env::var("NS_APK") else { return };
        let v = versione_apk(&std::fs::read(p).unwrap()).unwrap();
        eprintln!("versione {v:?}");
        assert!(v.0 > 0 && !v.1.is_empty());
    }
}
