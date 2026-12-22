//! **Collegamento sicuro fuori sede (WireGuard)**, la parte comune a telefono
//! e server.
//!
//! - Il telefono genera la sua coppia di chiavi: la privata resta sul
//!   telefono, al server Note Spese va solo la pubblica.
//! - Il server Note Spese le assegna un indirizzo del tunnel e risponde con
//!   i dati pubblici del WireGuard dell'azienda (endpoint, chiave pubblica,
//!   reti dell'ufficio). Il `[Peer]` lo aggiunge a mano chi gestisce la VPN,
//!   dopo aver confrontato l'**impronta** della chiave (uguale sul telefono e
//!   nella pagina Utenti).

use crate::impronta::sha256;
use crate::invio::{campi_modulo, chiama, codifica_url, da_base64};

/// Dati del tunnel per un telefono.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConfigWg {
    /// Indirizzo del telefono nel tunnel (es. 10.10.1.24).
    pub ip: String,
    /// Indirizzo pubblico e porta del WireGuard dell'azienda.
    pub endpoint: String,
    /// Chiave pubblica del WireGuard dell'azienda.
    pub chiave_server: String,
    /// Reti dell'ufficio raggiungibili nel tunnel (es. 168.68.88.0/24).
    pub reti: String,
    /// Chi gestisce la VPN ha già aggiunto il peer del telefono.
    pub aggiunto: bool,
}

impl ConfigWg {
    pub fn codifica(&self) -> String {
        format!(
            "ip={}&endpoint={}&chiave={}&reti={}&aggiunto={}",
            codifica_url(&self.ip),
            codifica_url(&self.endpoint),
            codifica_url(&self.chiave_server),
            codifica_url(&self.reti),
            if self.aggiunto { 1 } else { 0 }
        )
    }

    pub fn decodifica(t: &str) -> Option<ConfigWg> {
        let c = campi_modulo(t.trim());
        let v = |k: &str| c.iter().find(|(n, _)| n == k).map(|(_, x)| x.clone()).unwrap_or_default();
        let cfg = ConfigWg { ip: v("ip"), endpoint: v("endpoint"), chiave_server: v("chiave"), reti: v("reti"), aggiunto: v("aggiunto") == "1" };
        (!cfg.ip.is_empty() && !cfg.endpoint.is_empty() && chiave_valida(&cfg.chiave_server)).then_some(cfg)
    }

    /// Configurazione in formato wg-quick per il telefono (la libreria
    /// WireGuard di Android la legge così com'è).
    pub fn wg_quick(&self, privata: &str) -> String {
        format!(
            "[Interface]\nPrivateKey = {privata}\nAddress = {}/32\n\n[Peer]\nPublicKey = {}\nEndpoint = {}\nAllowedIPs = {}\nPersistentKeepalive = 25\n",
            self.ip,
            self.chiave_server,
            self.endpoint,
            self.reti.split(',').map(str::trim).filter(|r| !r.is_empty()).collect::<Vec<_>>().join(", ")
        )
    }

    /// Le righe da incollare nel WireGuard dell'azienda.
    pub fn peer(nome: &str, pubblica: &str, ip: &str) -> String {
        format!("[Peer]\n# {nome} (Note Spese)\nPublicKey = {pubblica}\nAllowedIPs = {ip}/32\n")
    }
}

/// Chiave WireGuard (Curve25519) in base64: 44 caratteri, 32 byte.
pub fn chiave_valida(t: &str) -> bool {
    let t = t.trim();
    t.len() == 44 && t.ends_with('=') && da_base64(t).map(|b| b.len() == 32).unwrap_or(false)
}

/// Impronta corta della chiave pubblica, da confrontare a occhio tra
/// telefono e pagina Utenti prima di aggiungere il peer: es. «K7MP-2QX9».
pub fn impronta_chiave(pubblica: &str) -> String {
    const SEGNI: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let h = sha256(pubblica.trim().as_bytes());
    let c: String = h.iter().take(8).map(|b| SEGNI[*b as usize % SEGNI.len()] as char).collect();
    format!("{}-{}", &c[..4], &c[4..])
}

/// Il telefono manda la sua chiave pubblica al server Note Spese e riceve i
/// dati del tunnel. `None`: il server non ha (ancora) un WireGuard
/// configurato, o è una versione senza collegamento sicuro.
pub fn registra(url: &str, utente: &str, dispositivo: &str, pubblica: &str) -> Result<Option<ConfigWg>, String> {
    let corpo = format!("utente={}&dispositivo={}&pubblica={}", codifica_url(utente), codifica_url(dispositivo), codifica_url(pubblica));
    match chiama(url, "POST", "/api/wireguard", &corpo)? {
        (200, t) if t.trim() == "nessuno" => Ok(None),
        (200, t) => ConfigWg::decodifica(&t).map(Some).ok_or_else(|| "risposta del server non valida".to_string()),
        (404, _) => Ok(None),
        (_, e) => Err(e.trim().to_string()),
    }
}

/// Indirizzi del pool «10.10.1.20-10.10.1.99» (o «10.10.1.20 – 10.10.1.99»),
/// nell'ordine. Vuoto se il testo non è un intervallo valido (massimo 4096).
pub fn indirizzi_pool(pool: &str) -> Vec<String> {
    let t = pool.replace('–', "-");
    let Some((a, b)) = t.split_once('-') else { return Vec::new() };
    let (Ok(a), Ok(b)) = (a.trim().parse::<std::net::Ipv4Addr>(), b.trim().parse::<std::net::Ipv4Addr>()) else { return Vec::new() };
    let (a, b) = (u32::from(a), u32::from(b));
    if b < a || b - a > 4096 {
        return Vec::new();
    }
    (a..=b).map(|n| std::net::Ipv4Addr::from(n).to_string()).collect()
}

/// Reti nel formato di AllowedIPs: «168.68.88.0/24, 10.10.1.0/24».
pub fn reti_valide(t: &str) -> bool {
    let v: Vec<&str> = t.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
    !v.is_empty()
        && v.iter().all(|r| {
            let (ip, bit) = r.split_once('/').unwrap_or((r, "32"));
            ip.parse::<std::net::Ipv4Addr>().is_ok() && bit.parse::<u8>().is_ok_and(|b| b <= 32)
        })
}

#[cfg(test)]
mod prove {
    use super::*;

    const CHIAVE: &str = "Vb8nX0pQ2rT6yHc1LmZ4sKe9WfA7uJd3gN5oR2iE0Bw=";

    #[test]
    fn chiavi_e_impronte() {
        assert!(chiave_valida(CHIAVE));
        assert!(!chiave_valida("corta="));
        let i = impronta_chiave(CHIAVE);
        assert_eq!(i.len(), 9);
        assert_eq!(i, impronta_chiave(&format!(" {CHIAVE}\n")), "spazi non contano");
        assert_ne!(i, impronta_chiave("YhcMTe93x1gGRoieHCiKkzC0t9O46Tj8bKjFi7HoViM="));
    }

    #[test]
    fn configurazione_del_telefono() {
        let c = ConfigWg { ip: "10.10.1.24".into(), endpoint: "vpn.fis.it:51820".into(), chiave_server: CHIAVE.into(), reti: "168.68.88.0/24,10.10.1.0/24".into(), aggiunto: true };
        assert_eq!(ConfigWg::decodifica(&c.codifica()), Some(c.clone()));
        let q = c.wg_quick("PRIVATA");
        assert!(q.contains("Address = 10.10.1.24/32") && q.contains("AllowedIPs = 168.68.88.0/24, 10.10.1.0/24") && q.contains("Endpoint = vpn.fis.it:51820"));
        assert!(ConfigWg::peer("Angelo", CHIAVE, "10.10.1.24").contains("AllowedIPs = 10.10.1.24/32"));
    }

    #[test]
    fn pool_e_reti() {
        assert_eq!(indirizzi_pool("10.10.1.20 – 10.10.1.22"), vec!["10.10.1.20", "10.10.1.21", "10.10.1.22"]);
        assert!(indirizzi_pool("10.10.1.30-10.10.1.20").is_empty());
        assert!(indirizzi_pool("x").is_empty());
        assert!(reti_valide("168.68.88.0/24") && reti_valide("168.68.88.227/32, 10.10.1.0/24"));
        assert!(!reti_valide("") && !reti_valide("168.68.88.0/40"));
    }
}
