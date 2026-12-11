//! Pagamenti con Google Wallet sul telefono: lettura della notifica,
//! «Da assegnare», assegnazione a una trasferta.

use notespese_core::data::{formato_ora, Data};
use notespese_core::db::Archivio;
use notespese_core::wallet::{leggi_notifica, APP_WALLET};

use crate::spese::{cambio, decimali};

fn campo(a: &[(String, String)], k: &str) -> String {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default()
}

fn enc(t: &str) -> String {
    notespese_core::invio::codifica_url(t)
}

fn modulo(campi: &[(&str, String)]) -> String {
    campi.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
}

/// Importo con i decimali della valuta: 23400 millesimi GBP → «23,40».
fn importo(ar: &Archivio, m: i64, valuta: &str) -> String {
    let d = decimali(ar, valuta) as usize;
    let v = m as f64 / 1000.0;
    format!("{v:.d$}").replace('.', ",")
}

pub fn esegui(ar: &Archivio, comando: &str, a: &[(String, String)]) -> Option<Result<String, String>> {
    Some(match comando {
        // una notifica arrivata (titolo, testo, app, data gg/mm/aaaa, ora hh:mm del telefono)
        "wallet_notifica" => (|| {
            if ar.impostazione("wallet_attivo")?.as_deref() != Some("1") || !APP_WALLET.contains(&campo(a, "app").as_str()) {
                return Ok("registrato=0".into());
            }
            let (titolo, testo) = (campo(a, "titolo"), campo(a, "testo"));
            let Some(p) = leggi_notifica(&titolo, &testo) else {
                // non riconosciuta: la si tiene per poterla guardare (Impostazioni)
                ar.imposta("wallet_non_letta", &format!("{titolo} | {testo}"))?;
                return Ok("registrato=0".into());
            };
            let data = Data::parse(&campo(a, "data")).unwrap_or_else(notespese_core::data::oggi);
            let ora = notespese_core::data::parse_ora(&campo(a, "ora")).unwrap_or(0);
            match ar.registra_pagamento_wallet(&p, data, ora, &format!("{titolo} | {testo}"))? {
                Some(uuid) => Ok(modulo(&[
                    ("registrato", "1".into()),
                    ("uuid", uuid),
                    ("esercente", p.esercente.clone()),
                    ("importo", importo(ar, p.importo, &p.valuta)),
                    ("valuta", p.valuta.clone()),
                    ("carta", p.ultime4.clone().unwrap_or_default()),
                ])),
                None => Ok("registrato=0".into()),
            }
        })(),
        // elenco «Da assegnare»: una riga per pagamento
        "da_assegnare" => ar.pagamenti_da_assegnare().map(|v| {
            v.iter()
                .map(|p| {
                    modulo(&[
                        ("uuid", p.uuid.clone()),
                        ("data", p.data.formato_it()),
                        ("ora", formato_ora(p.ora)),
                        ("esercente", p.esercente.clone()),
                        ("importo", importo(ar, p.importo, &p.valuta)),
                        ("valuta", p.valuta.clone()),
                        ("carta", p.ultime4.clone()),
                    ])
                })
                .collect::<Vec<_>>()
                .join("\n")
        }),
        "assegna_pagamento" => (|| {
            let uuid = campo(a, "uuid");
            let p = ar.pagamenti_da_assegnare()?.into_iter().find(|p| p.uuid == uuid).ok_or("pagamento non trovato (già assegnato?)")?;
            let c = cambio(ar, &p.valuta, p.data).0.replace(',', ".").parse::<f64>().unwrap_or(1.0);
            let spesa = ar.assegna_pagamento(&uuid, &campo(a, "trasferta"), c)?;
            Ok(modulo(&[("spesa", spesa)]))
        })(),
        "scarta_pagamento" => ar.scarta_pagamento(&campo(a, "uuid")).map(|_| String::new()),
        "wallet_stato" => (|| {
            Ok(modulo(&[
                ("attivo", ar.impostazione("wallet_attivo")?.unwrap_or_default()),
                ("non_letta", ar.impostazione("wallet_non_letta")?.unwrap_or_default()),
                ("da_assegnare", ar.pagamenti_da_assegnare()?.len().to_string()),
            ]))
        })(),
        "wallet_attiva" => ar.imposta("wallet_attivo", if campo(a, "valore") == "1" { "1" } else { "0" }).map(|_| String::new()),
        _ => return None,
    })
}

#[cfg(test)]
mod prove {
    use super::*;

    fn v(c: &[(&str, &str)]) -> Vec<(String, String)> {
        c.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect()
    }

    #[test]
    fn notifica_poi_trasferta() {
        let ar = Archivio::memoria().unwrap();
        let n = v(&[("app", APP_WALLET[0]), ("titolo", "Tesco"), ("testo", "£23.40 with Visa ••4821"), ("data", "02/12/2026"), ("ora", "13:12")]);
        // spento: niente
        assert_eq!(esegui(&ar, "wallet_notifica", &n).unwrap().unwrap(), "registrato=0");
        esegui(&ar, "wallet_attiva", &v(&[("valore", "1")])).unwrap().unwrap();
        let r = esegui(&ar, "wallet_notifica", &n).unwrap().unwrap();
        assert!(r.starts_with("registrato=1"), "{r}");
        assert!(r.contains("importo=23%2C40"), "{r}");
        // altra app: niente
        assert_eq!(esegui(&ar, "wallet_notifica", &v(&[("app", "com.whatsapp"), ("titolo", "Tesco"), ("testo", "£5.00")])).unwrap().unwrap(), "registrato=0");
        // non riconosciuta: tenuta per guardarla
        esegui(&ar, "wallet_notifica", &v(&[("app", APP_WALLET[0]), ("titolo", "Wallet"), ("testo", "Carta aggiunta")])).unwrap().unwrap();
        assert!(esegui(&ar, "wallet_stato", &[]).unwrap().unwrap().contains("Carta%20aggiunta") || esegui(&ar, "wallet_stato", &[]).unwrap().unwrap().contains("Carta+aggiunta"));
        let elenco = esegui(&ar, "da_assegnare", &[]).unwrap().unwrap();
        assert_eq!(elenco.lines().count(), 1);
        let uuid = elenco.split('&').next().unwrap().trim_start_matches("uuid=").to_string();
        let mut c = notespese_core::modelli::Commessa { numero: "23018".into(), ..Default::default() };
        ar.salva_commessa(&mut c).unwrap();
        let mut t = notespese_core::modelli::Trasferta::nuova(&c.uuid, "", Data::new(2026, 11, 30).unwrap(), "GB");
        ar.salva_trasferta(&mut t).unwrap();
        let r = esegui(&ar, "assegna_pagamento", &v(&[("uuid", &uuid), ("trasferta", &t.uuid)])).unwrap().unwrap();
        assert!(r.starts_with("spesa="));
        assert!(esegui(&ar, "da_assegnare", &[]).unwrap().unwrap().is_empty());
    }
}
