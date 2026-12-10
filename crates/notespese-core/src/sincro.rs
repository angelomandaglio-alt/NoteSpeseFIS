//! **Sincronizzazione** dei dati tra i dispositivi di un utente (PC,
//! telefono) attraverso il server.
//!
//! * Ogni record ha un UUID e la data di modifica (UTC): vince la modifica
//!   più recente.
//! * Il dispositivo **invia** i record cambiati (la prima volta tutti), il
//!   server li tiene per utente con un numero di versione crescente.
//! * Il dispositivo **riceve** i record con versione più alta dell'ultima
//!   vista e li applica senza rimetterli in coda (niente rimbalzi).
//! * Le **foto** dei giustificativi viaggiano a parte, per impronta: si
//!   manda solo quella che il server non ha, si scarica solo quella che manca.
//!
//! Un record viaggia come una riga di testo in formato modulo:
//! `t=spese&u=<uuid>&m=<modificato>&c.importo_millesimi=i52000&…`; il valore
//! ha davanti il tipo: `n` nullo, `i` intero, `r` decimale, `t` testo,
//! `b` dati (base64).

use std::io::{Read, Write as _};

use crate::invio::{base64, campi_modulo, chiama, codifica_url, da_base64};
use crate::sqlite::Value;

/// Tabelle sincronizzate, nell'ordine in cui si applicano (prima quelle a
/// cui le altre fanno riferimento).
pub const TABELLE: [&str; 20] = [
    "persone",
    "festivi",
    "categorie",
    "nature_intervento",
    "tipi_assenza",
    "mezzi",
    "clienti",
    "carte",
    "veicoli",
    "tariffe_veicoli",
    "commesse",
    "trasferte",
    "spese",
    "giustificativi",
    "blocchi_orari",
    "lavori_giorno",
    "assenze",
    "percorsi",
    "movimenti_carta",
    "verifiche_rimborso",
];

/// Un record di una tabella, con tutte le sue colonne.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub tabella: String,
    pub uuid: String,
    /// Data di modifica (UTC, `aaaa-mm-ggThh:mm:ssZ`): confrontabile come testo.
    pub modificato: String,
    pub campi: Vec<(String, Value)>,
}

fn codifica_valore(v: &Value) -> String {
    match v {
        Value::Null => "n".into(),
        Value::Int(i) => format!("i{i}"),
        Value::Real(r) => format!("r{r}"),
        Value::Text(t) => format!("t{t}"),
        Value::Blob(b) => format!("b{}", base64(b)),
    }
}

fn decodifica_valore(t: &str) -> Value {
    let (tipo, resto) = t.split_at(t.len().min(1));
    match tipo {
        "i" => resto.parse().map(Value::Int).unwrap_or(Value::Null),
        "r" => resto.parse().map(Value::Real).unwrap_or(Value::Null),
        "t" => Value::Text(resto.to_string()),
        "b" => da_base64(resto).map(Value::Blob).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

impl Record {
    pub fn codifica(&self) -> String {
        let mut p = vec![
            format!("t={}", codifica_url(&self.tabella)),
            format!("u={}", codifica_url(&self.uuid)),
            format!("m={}", codifica_url(&self.modificato)),
        ];
        for (k, v) in &self.campi {
            p.push(format!("c.{}={}", codifica_url(k), codifica_url(&codifica_valore(v))));
        }
        p.join("&")
    }

    pub fn decodifica(riga: &str) -> Option<Record> {
        let campi = campi_modulo(riga);
        let g = |k: &str| campi.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let r = Record {
            tabella: g("t")?,
            uuid: g("u")?,
            modificato: g("m").unwrap_or_default(),
            campi: campi.iter().filter_map(|(k, v)| Some((k.strip_prefix("c.")?.to_string(), decodifica_valore(v)))).collect(),
        };
        (TABELLE.contains(&r.tabella.as_str()) && crate::id::valido(&r.uuid)).then_some(r)
    }

    /// Valore di una colonna come testo.
    pub fn testo(&self, colonna: &str) -> String {
        self.campi.iter().find(|(k, _)| k == colonna).map(|(_, v)| v.as_string()).unwrap_or_default()
    }
}

// ----------------------------------------------------------------------
// collegamento al server
// ----------------------------------------------------------------------

fn chi(utente: &str, dispositivo: &str) -> String {
    format!("utente={}&dispositivo={}", codifica_url(utente), codifica_url(dispositivo))
}

fn risposta(r: (u16, String)) -> Result<String, String> {
    match r {
        (200, t) => Ok(t),
        (_, e) => Err(e.trim().to_string()),
    }
}

/// Manda i record al server. Ritorna quanti ne ha tenuti (più recenti dei suoi).
pub fn invia_record(url: &str, utente: &str, dispositivo: &str, record: &[Record]) -> Result<usize, String> {
    let righe: Vec<String> = record.iter().map(Record::codifica).collect();
    let corpo = format!("{}&record={}", chi(utente, dispositivo), codifica_url(&righe.join("\n")));
    Ok(risposta(chiama(url, "POST", "/api/sincro/invia", &corpo)?)?.trim().parse().unwrap_or(0))
}

/// Record con versione più alta di `dopo`. Ritorna i record e la versione più alta.
pub fn ricevi_record(url: &str, utente: &str, dispositivo: &str, dopo: i64) -> Result<(Vec<Record>, i64), String> {
    let corpo = format!("{}&dopo={dopo}", chi(utente, dispositivo));
    let t = risposta(chiama(url, "POST", "/api/sincro/ricevi", &corpo)?)?;
    let mut righe = t.lines();
    let versione = righe.next().and_then(|l| l.strip_prefix("versione\t")).and_then(|v| v.trim().parse().ok()).ok_or("risposta del server non valida")?;
    Ok((righe.filter_map(Record::decodifica).collect(), versione))
}

/// Delle impronte date, quelle che il server non ha.
pub fn file_mancanti(url: &str, utente: &str, dispositivo: &str, impronte: &[String]) -> Result<Vec<String>, String> {
    let corpo = format!("{}&impronte={}", chi(utente, dispositivo), codifica_url(&impronte.join("\n")));
    Ok(risposta(chiama(url, "POST", "/api/file/mancanti", &corpo)?)?.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect())
}

pub fn invia_file(url: &str, utente: &str, dispositivo: &str, impronta: &str, dati: &[u8]) -> Result<(), String> {
    let corpo = format!("{}&impronta={}&dati={}", chi(utente, dispositivo), codifica_url(impronta), codifica_url(&base64(dati)));
    risposta(chiama(url, "POST", "/api/file/invia", &corpo)?).map(|_| ())
}

pub fn scarica_file(url: &str, utente: &str, dispositivo: &str, impronta: &str) -> Result<Vec<u8>, String> {
    let corpo = format!("{}&impronta={}", chi(utente, dispositivo), codifica_url(impronta));
    da_base64(&risposta(chiama(url, "POST", "/api/file/scarica", &corpo)?)?)
}

/// Esito di una sincronizzazione.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Esito {
    pub inviati: usize,
    pub ricevuti: usize,
    pub file_inviati: usize,
    pub file_ricevuti: usize,
    /// Note spese che hanno cambiato stato sul server.
    pub note_cambiate: usize,
}

impl Esito {
    pub fn testo(&self) -> String {
        if *self == Esito::default() {
            return "tutto aggiornato".into();
        }
        let mut p = Vec::new();
        if self.inviati > 0 {
            p.push(format!("{} dati inviati", self.inviati));
        }
        if self.ricevuti > 0 {
            p.push(format!("{} dati ricevuti", self.ricevuti));
        }
        if self.file_inviati + self.file_ricevuti > 0 {
            p.push(format!("{} foto", self.file_inviati + self.file_ricevuti));
        }
        if self.note_cambiate > 0 {
            p.push(format!("{} note cambiate", self.note_cambiate));
        }
        p.join(", ")
    }
}

/// Sincronizzazione completa con il server, con una connessione sua al
/// database (si può fare in un thread mentre il programma lavora):
/// invia, riceve, foto, stato delle note.
pub fn sincronizza(database: &std::path::Path, url: &str) -> Result<Esito, String> {
    let a = crate::db::Archivio::apri(database)?;
    let utente = a.utente()?.ok_or("manca l'utente: attiva prima il PC")?;
    if !a.utente_dal_server()? {
        return Err("questo PC non è attivato: Impostazioni › Attiva questo PC".into());
    }
    let disp = a.dispositivo.clone();
    let mut e = Esito::default();
    // 1. invia
    let (da_inviare, fino_a) = a.record_da_inviare()?;
    for pezzo in da_inviare.chunks(500) {
        invia_record(url, &utente.uuid, &disp, pezzo)?;
    }
    e.inviati = da_inviare.len();
    a.segna_record_inviati(fino_a)?;
    // 2. foto che il server non ha
    let mie = a.impronte_giustificativi()?;
    let impronte: Vec<String> = mie.iter().map(|(i, _)| i.clone()).collect();
    for imp in file_mancanti(url, &utente.uuid, &disp, &impronte)? {
        if let Some((_, percorso)) = mie.iter().find(|(i, _)| *i == imp) {
            let mut dati = Vec::new();
            if std::fs::File::open(percorso).and_then(|mut f| f.read_to_end(&mut dati)).is_ok() {
                invia_file(url, &utente.uuid, &disp, &imp, &dati)?;
                e.file_inviati += 1;
            }
        }
    }
    // 3. ricevi
    let dopo = a.impostazione("sincro.versione")?.and_then(|v| v.parse().ok()).unwrap_or(0);
    let (record, versione) = ricevi_record(url, &utente.uuid, &disp, dopo)?;
    e.ricevuti = a.applica_record(&record)?;
    a.imposta("sincro.versione", &versione.to_string())?;
    // 4. foto che mancano qui
    for (imp, percorso) in a.giustificativi_senza_file()? {
        if let Ok(dati) = scarica_file(url, &utente.uuid, &disp, &imp) {
            if let Some(c) = percorso.parent() {
                let _ = std::fs::create_dir_all(c);
            }
            if std::fs::File::create(&percorso).and_then(|mut f| f.write_all(&dati)).is_ok() {
                e.file_ricevuti += 1;
            }
        }
    }
    // 5. stato delle note spese
    let stati = crate::invio::stati_note(url, &utente.uuid, &disp)?;
    e.note_cambiate = a.applica_stati_server(&stati)?;
    Ok(e)
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn codifica_record() {
        let r = Record {
            tabella: "spese".into(),
            uuid: crate::id::nuovo(),
            modificato: "2026-12-07T13:05:00Z".into(),
            campi: vec![
                ("esercente".into(), Value::Text("Ясса & co = 100%".into())),
                ("importo_millesimi".into(), Value::Int(74000)),
                ("cambio".into(), Value::Real(0.3043)),
                ("ora".into(), Value::Null),
                ("vuoto".into(), Value::Text(String::new())),
            ],
        };
        assert_eq!(Record::decodifica(&r.codifica()).unwrap(), r);
        assert_eq!(r.testo("esercente"), "Ясса & co = 100%");
        // tabelle non sincronizzate o UUID non validi: scartati
        assert!(Record::decodifica("t=impostazioni&u=x&m=").is_none());
    }
}
