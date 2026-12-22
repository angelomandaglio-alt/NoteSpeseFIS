//! **Invio della nota spese al server** e ritorno del suo stato.
//!
//! Il PC (e più avanti il telefono) manda al server la nota spese di una
//! trasferta: un riepilogo (dipendente, commessa, periodo, totali), le righe
//! delle spese e dei chilometri e il PDF. Il server la fa approvare e
//! rimborsare; il PC chiede ogni tanto a che punto è.
//!
//! Il formato è quello dei moduli web (`chiave=valore&…`, codifica URL): niente
//! librerie in più, uguale sul PC, sul telefono e sul server. Le righe sono
//! campi separati da TAB, una riga per riga di testo.
//!
//! Collegamento: per ora `http://` (prove sul PC, `localhost`). Sul server
//! vero passerà dentro WireGuard e con il certificato.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::db::Archivio;
use crate::modelli::{Elenco, Pagamento};

/// Una spesa come la vede chi approva.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RigaNota {
    pub data: String,
    pub esercente: String,
    pub categoria: String,
    /// «Carta aziendale», «Carta personale / contanti».
    pub pagamento: String,
    /// «52,00 GBP».
    pub importo: String,
    /// Centesimi di euro.
    pub euro: i64,
    /// Ha almeno una foto dello scontrino.
    pub scontrino: bool,
    /// Abbinata a un movimento dell'estratto conto della carta.
    pub banca: bool,
}

/// Un percorso con l'auto propria.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RigaKm {
    pub data: String,
    pub percorso: String,
    pub auto: String,
    pub km: i64,
    /// «0,4129».
    pub tariffa: String,
    pub euro: i64,
}

/// La nota spese inviata al server.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotaInviata {
    /// UUID della trasferta: è anche l'identificativo della nota.
    pub trasferta: String,
    pub utente: String,
    pub dipendente: String,
    /// Dispositivo che la manda.
    pub dispositivo: String,
    pub commessa: String,
    pub luogo: String,
    pub cliente: String,
    pub paese: String,
    pub periodo: String,
    pub stato_commessa: String,
    /// Data della nota spese («07/12/2026»).
    pub data_nota: String,
    /// Centesimi: da rimborsare (spese private + km) e carta aziendale.
    pub rimborso: i64,
    pub carta: i64,
    pub spese: Vec<RigaNota>,
    pub km: Vec<RigaKm>,
    pub pdf: Vec<u8>,
}

/// Stato di una nota sul server.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StatoNota {
    pub trasferta: String,
    /// Inviata, Approvata, Da rimborsare, Rimborsata, Respinta.
    pub stato: String,
    /// Perché è stata respinta.
    pub motivo: String,
    /// Quando è cambiato lo stato (testo del server).
    pub quando: String,
}

// ----------------------------------------------------------------------
// codifica
// ----------------------------------------------------------------------

/// Codifica URL di un testo (tutto tranne lettere, cifre e `-_.~`).
/// Risposta del server a un dispositivo bloccato dall'ufficio (stesso testo
/// sul server e sui dispositivi, così lo si riconosce).
pub const DISPOSITIVO_BLOCCATO: &str = "dispositivo bloccato dall'amministratore";

/// L'errore dice che l'ufficio ha bloccato questo dispositivo.
pub fn dispositivo_bloccato(errore: &str) -> bool {
    errore.contains(DISPOSITIVO_BLOCCATO)
}

pub fn codifica_url(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for b in t.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// Decodifica URL (anche `+` = spazio).
pub fn decodifica_url(t: &str) -> String {
    let b = t.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => o.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        o.push(v);
                        i += 2;
                    }
                    Err(_) => o.push(b'%'),
                }
            }
            c => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).to_string()
}

/// Campi di un modulo (`a=1&b=2`).
pub fn campi_modulo(corpo: &str) -> Vec<(String, String)> {
    corpo
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (decodifica_url(k), decodifica_url(v)),
            None => (decodifica_url(p), String::new()),
        })
        .collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(dati: &[u8]) -> String {
    let mut o = String::with_capacity(dati.len().div_ceil(3) * 4);
    for c in dati.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                o.push(B64[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

pub fn da_base64(t: &str) -> Result<Vec<u8>, String> {
    let mut o = Vec::with_capacity(t.len() / 4 * 3);
    let mut acc = 0u32;
    let mut n = 0;
    for c in t.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return Err("base64 non valido".into()),
        };
        acc = acc << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((acc >> n) as u8);
        }
    }
    Ok(o)
}

/// Un campo di testo senza TAB e a capo (per le righe).
fn pulito(t: &str) -> String {
    t.replace(['\t', '\n', '\r'], " ")
}

impl NotaInviata {
    /// Corpo del modulo da inviare.
    pub fn codifica(&self) -> String {
        let spese: Vec<String> = self
            .spese
            .iter()
            .map(|r| {
                [
                    pulito(&r.data),
                    pulito(&r.esercente),
                    pulito(&r.categoria),
                    pulito(&r.pagamento),
                    pulito(&r.importo),
                    r.euro.to_string(),
                    (r.scontrino as u8).to_string(),
                    (r.banca as u8).to_string(),
                ]
                .join("\t")
            })
            .collect();
        let km: Vec<String> = self
            .km
            .iter()
            .map(|r| [pulito(&r.data), pulito(&r.percorso), pulito(&r.auto), r.km.to_string(), pulito(&r.tariffa), r.euro.to_string()].join("\t"))
            .collect();
        let campi: Vec<(&str, String)> = vec![
            ("trasferta", self.trasferta.clone()),
            ("utente", self.utente.clone()),
            ("dipendente", self.dipendente.clone()),
            ("dispositivo", self.dispositivo.clone()),
            ("commessa", self.commessa.clone()),
            ("luogo", self.luogo.clone()),
            ("cliente", self.cliente.clone()),
            ("paese", self.paese.clone()),
            ("periodo", self.periodo.clone()),
            ("stato_commessa", self.stato_commessa.clone()),
            ("data_nota", self.data_nota.clone()),
            ("rimborso", self.rimborso.to_string()),
            ("carta", self.carta.to_string()),
            ("spese", spese.join("\n")),
            ("km", km.join("\n")),
            ("pdf", base64(&self.pdf)),
        ];
        campi.iter().map(|(k, v)| format!("{k}={}", codifica_url(v))).collect::<Vec<_>>().join("&")
    }

    /// Dal corpo del modulo.
    pub fn decodifica(corpo: &str) -> Result<NotaInviata, String> {
        let campi = campi_modulo(corpo);
        let c = |k: &str| campi.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
        let num = |k: &str| c(k).trim().parse::<i64>().unwrap_or(0);
        let spese = c("spese")
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let g = |i: usize| f.get(i).map(|s| s.to_string()).unwrap_or_default();
                RigaNota {
                    data: g(0),
                    esercente: g(1),
                    categoria: g(2),
                    pagamento: g(3),
                    importo: g(4),
                    euro: g(5).parse().unwrap_or(0),
                    scontrino: g(6) == "1",
                    banca: g(7) == "1",
                }
            })
            .collect();
        let km = c("km")
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                let g = |i: usize| f.get(i).map(|s| s.to_string()).unwrap_or_default();
                RigaKm { data: g(0), percorso: g(1), auto: g(2), km: g(3).parse().unwrap_or(0), tariffa: g(4), euro: g(5).parse().unwrap_or(0) }
            })
            .collect();
        let n = NotaInviata {
            trasferta: c("trasferta"),
            utente: c("utente"),
            dipendente: c("dipendente"),
            dispositivo: c("dispositivo"),
            commessa: c("commessa"),
            luogo: c("luogo"),
            cliente: c("cliente"),
            paese: c("paese"),
            periodo: c("periodo"),
            stato_commessa: c("stato_commessa"),
            data_nota: c("data_nota"),
            rimborso: num("rimborso"),
            carta: num("carta"),
            spese,
            km,
            pdf: da_base64(&c("pdf"))?,
        };
        if n.trasferta.trim().is_empty() || n.utente.trim().is_empty() {
            return Err("nota senza trasferta o senza utente".into());
        }
        Ok(n)
    }
}

/// Stati come righe di testo: `trasferta\tstato\tmotivo\tquando`.
pub fn codifica_stati(stati: &[StatoNota]) -> String {
    stati.iter().map(|s| [pulito(&s.trasferta), pulito(&s.stato), pulito(&s.motivo), pulito(&s.quando)].join("\t")).collect::<Vec<_>>().join("\n")
}

pub fn decodifica_stati(t: &str) -> Vec<StatoNota> {
    t.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let g = |i: usize| f.get(i).map(|s| s.to_string()).unwrap_or_default();
            StatoNota { trasferta: g(0), stato: g(1), motivo: g(2), quando: g(3) }
        })
        .collect()
}

// ----------------------------------------------------------------------
// la nota della trasferta
// ----------------------------------------------------------------------

fn importo_testo(m: i64, valuta: &str) -> String {
    format!("{} {}", crate::modelli::formato_importo(m, 2), valuta)
}

/// Prepara la nota spese della trasferta da inviare (con il PDF).
pub fn nota_della_trasferta(a: &Archivio, trasferta: &str) -> Result<NotaInviata, String> {
    let t = a.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
    let commessa = a.commesse(true)?.into_iter().find(|c| c.uuid == t.commessa).ok_or("commessa non trovata")?;
    let utente = a.utente()?.ok_or("manca l'utente di questo PC (Impostazioni)")?;
    let cliente = a.nome_voce(Elenco::Clienti, &commessa.cliente)?;
    let paese = a.paesi()?.into_iter().find(|p| p.codice == t.paese).map(|p| p.nome).unwrap_or_else(|| t.paese.clone());
    let categorie = a.voci(Elenco::Categorie)?;
    let foto = a.conta_giustificativi(trasferta)?;
    let movimenti = a.movimenti_carta()?;
    let spese: Vec<RigaNota> = a
        .spese(trasferta)?
        .iter()
        .map(|s| RigaNota {
            data: s.data.formato_it(),
            esercente: s.esercente.clone(),
            categoria: categorie.iter().find(|c| c.uuid == s.categoria).map(|c| c.nome.clone()).unwrap_or_default(),
            pagamento: match s.pagamento {
                Pagamento::CartaAziendale => "Carta aziendale".into(),
                Pagamento::FinanzePrivate => "Carta personale / contanti".into(),
            },
            importo: importo_testo(s.importo, &s.valuta),
            euro: s.euro_centesimi(),
            scontrino: foto.get(&s.uuid).copied().unwrap_or(0) > 0,
            banca: movimenti.iter().any(|m| m.spesa == s.uuid),
        })
        .collect();
    let km = crate::documenti::righe_km(a, trasferta)?
        .into_iter()
        .map(|(p, auto, tariffa)| RigaKm {
            data: p.giorno.formato_it(),
            percorso: format!("{} → {}{}", p.partenza, p.arrivo, if p.andata_ritorno { " (A/R)" } else { "" }),
            auto,
            km: p.km_totali() as i64,
            tariffa: tariffa.map(|(_, v, _, _)| format!("{},{:04}", v / 10000, v % 10000)).unwrap_or_default(),
            euro: tariffa.map(|(_, _, _, c)| c).unwrap_or(0),
        })
        .collect();
    let (rimborso, carta) = a.totali_spese(trasferta)?;
    let periodo = match t.ritorno {
        Some(r) => format!("{} – {}", t.partenza.formato_it(), r.formato_it()),
        None => format!("dal {}", t.partenza.formato_it()),
    };
    Ok(NotaInviata {
        trasferta: t.uuid.clone(),
        utente: utente.uuid,
        dipendente: utente.nome,
        dispositivo: a.dispositivo.clone(),
        commessa: commessa.numero.clone(),
        luogo: if commessa.luogo.is_empty() { paese.clone() } else { format!("{} ({})", commessa.luogo, t.paese) },
        cliente,
        paese,
        periodo,
        stato_commessa: commessa.stato.nome().to_string(),
        data_nota: crate::data::oggi().formato_it(),
        rimborso,
        carta,
        spese,
        km,
        pdf: crate::documenti::nota_spese(a, trasferta)?,
    })
}

// ----------------------------------------------------------------------
// collegamento al server
// ----------------------------------------------------------------------

/// Chiamata HTTP semplice (`http://host:porta/percorso`). Ritorna (codice, corpo).
pub fn chiama(url: &str, metodo: &str, percorso: &str, corpo: &str) -> Result<(u16, String), String> {
    let resto = url.trim().trim_end_matches('/').strip_prefix("http://").ok_or("l'indirizzo del server deve iniziare con http://")?;
    let (host, base) = match resto.split_once('/') {
        Some((h, b)) => (h.to_string(), format!("/{b}")),
        None => (resto.to_string(), String::new()),
    };
    let indirizzo = if host.contains(':') { host.clone() } else { format!("{host}:80") };
    let non_raggiungibile = |e: String| format!("server {host} non raggiungibile ({e}): controlla di essere sulla rete giusta (o in VPN) e che il firewall del server lasci passare la porta");
    let indirizzi: Vec<std::net::SocketAddr> = std::net::ToSocketAddrs::to_socket_addrs(&indirizzo).map_err(|e| non_raggiungibile(e.to_string()))?.collect();
    let mut ultimo = String::from("indirizzo sconosciuto");
    let mut aperto = None;
    for a in &indirizzi {
        // attesa breve: se il server non risponde in 10 secondi non risponderà più
        match TcpStream::connect_timeout(a, Duration::from_secs(10)) {
            Ok(s) => {
                aperto = Some(s);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => ultimo = "nessuna risposta in 10 secondi".into(),
            Err(e) => ultimo = e.to_string(),
        }
    }
    let mut s = aperto.ok_or_else(|| non_raggiungibile(ultimo))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    let richiesta = format!(
        "{metodo} {base}{percorso} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
        corpo.len()
    );
    s.write_all(richiesta.as_bytes()).map_err(|e| e.to_string())?;
    let mut r = Vec::new();
    s.read_to_end(&mut r).map_err(|e| e.to_string())?;
    let testo = String::from_utf8_lossy(&r);
    let (testa, corpo) = testo.split_once("\r\n\r\n").ok_or("risposta del server non valida")?;
    let codice = testa.split_whitespace().nth(1).and_then(|c| c.parse().ok()).ok_or("risposta del server non valida")?;
    Ok((codice, corpo.to_string()))
}

/// Testo del QR per attivare un telefono: tutto quello che serve all'app
/// (indirizzo del server, codice, utente). Si legge con [`leggi_qr_attivazione`].
pub fn qr_attivazione(server: &str, codice: &str, utente: &str) -> String {
    format!("notespese:attiva?v=1&server={}&codice={}&utente={}", codifica_url(server.trim()), codifica_url(codice), codifica_url(utente))
}

/// Dati letti da un QR di attivazione.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QrAttivazione {
    pub server: String,
    pub codice: String,
    pub utente: String,
}

/// Legge il testo di un QR di attivazione (`None` se è un altro QR).
pub fn leggi_qr_attivazione(testo: &str) -> Option<QrAttivazione> {
    let dati = testo.trim().strip_prefix("notespese:attiva?")?;
    let campi = campi_modulo(dati);
    let c = |k: &str| campi.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let q = QrAttivazione { server: c("server"), codice: c("codice"), utente: c("utente") };
    (!q.server.is_empty() && !q.codice.is_empty()).then_some(q)
}

/// Manda la nota spese al server.
pub fn invia_nota(url: &str, nota: &NotaInviata) -> Result<(), String> {
    match chiama(url, "POST", "/api/nota", &nota.codifica())? {
        (200, _) => Ok(()),
        (_, errore) => Err(format!("il server ha rifiutato la nota: {}", errore.trim())),
    }
}

/// Attiva questo dispositivo con il codice dato dall'amministratore.
/// Ritorna l'utente del server: (UUID, nome).
pub fn attiva_dispositivo(url: &str, codice: &str, dispositivo: &str, nome: &str) -> Result<(String, String), String> {
    let corpo = format!("codice={}&dispositivo={}&nome={}", codifica_url(codice), codifica_url(dispositivo), codifica_url(nome));
    match chiama(url, "POST", "/api/attiva", &corpo)? {
        (200, t) => {
            let (uuid, nome) = t.trim().split_once('\t').ok_or("risposta del server non valida")?;
            Ok((uuid.to_string(), nome.to_string()))
        }
        (_, errore) => Err(errore.trim().to_string()),
    }
}

/// Stati delle note dell'utente sul server.
pub fn stati_note(url: &str, utente: &str, dispositivo: &str) -> Result<Vec<StatoNota>, String> {
    let corpo = format!("utente={}&dispositivo={}", codifica_url(utente), codifica_url(dispositivo));
    match chiama(url, "POST", "/api/stati", &corpo)? {
        (200, t) => Ok(decodifica_stati(&t)),
        (_, errore) => Err(format!("il server non ha risposto: {}", errore.trim())),
    }
}

/// Versione dell'app dei telefoni pronta sul server: (versionCode, nome,
/// indirizzo da cui scaricarla). versionCode 0 = nessuna app sul server.
pub fn versione_app(url: &str, utente: &str, dispositivo: &str) -> Result<(i64, String, String), String> {
    let corpo = format!("utente={}&dispositivo={}", codifica_url(utente), codifica_url(dispositivo));
    match chiama(url, "POST", "/api/app/versione", &corpo)? {
        (200, t) => {
            let c = campi_modulo(t.trim());
            let v = |k: &str| c.iter().find(|(n, _)| n == k).map(|(_, x)| x.clone()).unwrap_or_default();
            let scarica = format!("{}/api/app/scarica?{corpo}", url.trim().trim_end_matches('/'));
            Ok((v("codice").parse().unwrap_or(0), v("nome"), scarica))
        }
        // server vecchio, senza questa funzione: nessuna app
        (404, _) => Ok((0, String::new(), String::new())),
        (_, errore) => Err(format!("il server non ha risposto: {}", errore.trim())),
    }
}

#[cfg(test)]
mod prove {

    #[test]
    fn qr_di_attivazione() {
        let t = qr_attivazione("http://10.105.197.132:8080", "4K7P-92QM", "Angelo Mandaglio");
        let q = leggi_qr_attivazione(&t).unwrap();
        assert_eq!((q.server.as_str(), q.codice.as_str(), q.utente.as_str()), ("http://10.105.197.132:8080", "4K7P-92QM", "Angelo Mandaglio"));
        assert!(leggi_qr_attivazione("https://www.fis.it").is_none());
        assert!(crate::qr_scrittura::codifica(&t).is_some());
    }

    #[test]
    fn server_spento_risponde_subito() {
        // porta chiusa: errore chiaro, senza aspettare
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = l.local_addr().unwrap().port();
        drop(l);
        let e = chiama(&format!("http://127.0.0.1:{porta}"), "GET", "/", "").unwrap_err();
        assert!(e.contains("non raggiungibile") && e.contains("firewall"), "{e}");
    }

    use super::*;

    #[test]
    fn nota_dal_database() {
        use crate::modelli::{Commessa, Spesa, Trasferta};
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let mut c = Commessa { numero: "23018".into(), luogo: "Chester".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", crate::data::Data::new(2026, 11, 28).unwrap(), "GB");
        a.salva_trasferta(&mut t).unwrap();
        let mut sp = Spesa::nuova(&t.uuid, crate::data::Data::new(2026, 11, 30).unwrap());
        sp.esercente = "Made in Italy".into();
        sp.importo = 52000;
        sp.valuta = "GBP".into();
        sp.cambio = 1.2;
        sp.pagamento = Pagamento::CartaAziendale;
        a.salva_spesa(&mut sp).unwrap();
        let n = nota_della_trasferta(&a, &t.uuid).unwrap();
        assert_eq!((n.dipendente.as_str(), n.commessa.as_str(), n.luogo.as_str()), ("Angelo Mandaglio", "23018", "Chester (GB)"));
        assert_eq!((n.carta, n.spese.len(), n.spese[0].euro, n.spese[0].scontrino), (6240, 1, 6240, false));
        assert!(n.pdf.starts_with(b"%PDF"));
        assert_eq!(NotaInviata::decodifica(&n.codifica()).unwrap(), n);
    }

    #[test]
    fn codifiche() {
        assert_eq!(codifica_url("a b&c=è"), "a%20b%26c%3D%C3%A8");
        assert_eq!(decodifica_url("a%20b%26c%3D%C3%A8+x"), "a b&c=è x");
        assert_eq!(decodifica_url("100%"), "100%");
        for d in [&b""[..], b"a", b"ab", b"abc", b"abcd", &[0u8, 255, 128, 7, 9][..]] {
            assert_eq!(da_base64(&base64(d)).unwrap(), d);
        }
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        let n = NotaInviata {
            trasferta: "t1".into(),
            utente: "u1".into(),
            dipendente: "Angelo Mandaglio".into(),
            commessa: "23018".into(),
            rimborso: 11567,
            spese: vec![RigaNota { data: "30/11/2026".into(), esercente: "Made in Italy\tbis".into(), euro: 6240, scontrino: true, banca: true, ..Default::default() }],
            km: vec![RigaKm { percorso: "Lecco → Malpensa".into(), km: 238, euro: 9827, ..Default::default() }],
            pdf: b"%PDF-1.4 prova".to_vec(),
            ..Default::default()
        };
        let d = NotaInviata::decodifica(&n.codifica()).unwrap();
        assert_eq!(d.spese[0].esercente, "Made in Italy bis");
        assert_eq!((d.rimborso, d.km[0].km, d.pdf.as_slice()), (11567, 238, &b"%PDF-1.4 prova"[..]));
        assert!(NotaInviata::decodifica("utente=x").is_err());
        let s = vec![StatoNota { trasferta: "t1".into(), stato: "Respinta".into(), motivo: "manca lo\tscontrino".into(), quando: "07/12/2026 14:00".into() }];
        assert_eq!(decodifica_stati(&codifica_stati(&s))[0].motivo, "manca lo scontrino");
    }
}

// ----------------------------------------------------------------------
// Ricerca del server sulla rete locale (Wi-Fi, hotspot, cavo)
// ----------------------------------------------------------------------

/// Porta UDP su cui il server risponde a «dov'è Note Spese?».
pub const PORTA_RICERCA: u16 = 8079;
const DOMANDA_RICERCA: &str = "notespese-cerca-server";
const RISPOSTA_RICERCA: &str = "notespese-server porta=";

/// Il server: risposta a un pacchetto di ricerca (None se non è una ricerca).
pub fn rispondi_ricerca(pacchetto: &[u8], porta: u16) -> Option<String> {
    (pacchetto == DOMANDA_RICERCA.as_bytes()).then(|| format!("{RISPOSTA_RICERCA}{porta}"))
}

/// Cerca i server Note Spese sulla rete: manda la domanda a tutti
/// (255.255.255.255 e gli indirizzi di broadcast dati, es. quello del Wi-Fi)
/// e raccoglie le risposte per `attesa`. Ritorna gli indirizzi `http://IP:porta`.
pub fn cerca_server(broadcast: &[String], attesa: Duration) -> Vec<String> {
    let mut dest: Vec<std::net::SocketAddr> = vec![(std::net::Ipv4Addr::BROADCAST, PORTA_RICERCA).into()];
    for b in broadcast {
        if let Ok(ip) = b.trim().parse::<std::net::Ipv4Addr>() {
            dest.push((ip, PORTA_RICERCA).into());
        }
    }
    cerca_server_su(&dest, attesa)
}

/// Come [`cerca_server`], verso indirizzi precisi.
pub fn cerca_server_su(destinazioni: &[std::net::SocketAddr], attesa: Duration) -> Vec<String> {
    let mut trovati: Vec<String> = Vec::new();
    let Ok(u) = std::net::UdpSocket::bind("0.0.0.0:0") else { return trovati };
    let _ = u.set_broadcast(true);
    for d in destinazioni {
        let _ = u.send_to(DOMANDA_RICERCA.as_bytes(), d);
    }
    let fine = std::time::Instant::now() + attesa;
    let mut buf = [0u8; 256];
    loop {
        let resto = fine.saturating_duration_since(std::time::Instant::now());
        if resto.is_zero() || u.set_read_timeout(Some(resto)).is_err() {
            break;
        }
        let Ok((n, da)) = u.recv_from(&mut buf) else { break };
        let t = String::from_utf8_lossy(&buf[..n]);
        if let Some(porta) = t.strip_prefix(RISPOSTA_RICERCA).and_then(|p| p.trim().parse::<u16>().ok()) {
            let url = format!("http://{}:{porta}", da.ip());
            if !trovati.contains(&url) {
                trovati.push(url);
            }
        }
    }
    trovati
}

/// Il server a quell'indirizzo (`http://IP:porta`) accetta il collegamento?
/// Serve a provare subito l'ultimo indirizzo noto (anche dentro la VPN, dove
/// la ricerca in broadcast non arriva).
pub fn risponde(url: &str, attesa: Duration) -> bool {
    use std::net::ToSocketAddrs;
    let host = url.trim().trim_start_matches("http://").split('/').next().unwrap_or("");
    let host = if host.contains(':') { host.to_string() } else { format!("{host}:80") };
    host.to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .map(|a| std::net::TcpStream::connect_timeout(&a, attesa).is_ok())
        .unwrap_or(false)
}

/// Broadcast della rete di questo PC (es. 192.168.1.255), presa dalla scheda
/// che porta verso l'esterno: con 255.255.255.255 basta per la ricerca sul PC.
pub fn broadcast_di_questo_pc() -> Vec<String> {
    let ip = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|u| {
        u.connect("10.254.254.254:9")?;
        u.local_addr()
    });
    match ip {
        Ok(std::net::SocketAddr::V4(a)) if !a.ip().is_unspecified() && !a.ip().is_loopback() => {
            let o = a.ip().octets();
            vec![format!("{}.{}.{}.255", o[0], o[1], o[2])]
        }
        _ => Vec::new(),
    }
}

/// L'errore dice che il server non si raggiunge (rete, indirizzo cambiato).
pub fn server_non_raggiungibile(errore: &str) -> bool {
    errore.contains("non raggiungibile")
}

#[cfg(test)]
mod prove_ricerca {
    use super::*;

    #[test]
    fn il_server_risponde_alla_ricerca() {
        let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let indirizzo = s.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut b = [0u8; 64];
            let (n, da) = s.recv_from(&mut b).unwrap();
            let r = rispondi_ricerca(&b[..n], 8080).unwrap();
            s.send_to(r.as_bytes(), da).unwrap();
        });
        assert_eq!(cerca_server_su(&[indirizzo], Duration::from_millis(800)), vec!["http://127.0.0.1:8080".to_string()]);
        // l'ultimo indirizzo noto si prova con un collegamento diretto
        let ascolta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", ascolta.local_addr().unwrap());
        assert!(risponde(&url, Duration::from_millis(500)));
        drop(ascolta);
        assert!(!risponde("http://127.0.0.1:1", Duration::from_millis(300)));
        assert!(rispondi_ricerca(b"altro", 8080).is_none());
        assert!(server_non_raggiungibile(&chiama("http://127.0.0.1:1", "GET", "/", "").unwrap_err()));
    }
}
