//! **Ore di trasferta** di tutti i lavoratori: le trasferte, le commesse e
//! i blocchi orari sincronizzati da PC e telefoni, passati al calcolo del
//! nucleo ([`notespese_core::riepilogo_ore`]), lo stesso della pagina del PC.

use std::collections::HashMap;

use notespese_core::calendario::{Calendario, FestivoAggiunto};
use notespese_core::data::Data;
use notespese_core::modelli::BloccoOrario;
use notespese_core::ore::TipoBlocco;
use notespese_core::riepilogo_ore::{Periodo, TrasfertaOre};
use notespese_core::sincro::Record;

use crate::archivio::ArchivioServer;

fn intero(r: &Record, c: &str) -> i64 {
    r.testo(c).trim().parse().unwrap_or(0)
}

fn cancellato(r: &Record) -> bool {
    intero(r, "cancellato") != 0
}

impl ArchivioServer {
    /// Le trasferte di tutti gli utenti con i loro blocchi orari. La persona è
    /// il nome dell'utente del server (anche se poi è stato disattivato).
    pub fn trasferte_ore(&self) -> Result<Vec<TrasfertaOre>, String> {
        let nomi: HashMap<String, String> = self.utenti()?.into_iter().map(|u| (u.uuid, u.nome)).collect();
        let mut commesse: HashMap<(String, String), (String, String)> = HashMap::new();
        let mut trasferte: Vec<(String, Record)> = Vec::new();
        let mut blocchi: HashMap<(String, String), Vec<BloccoOrario>> = HashMap::new();
        let mut festivi: HashMap<String, Vec<FestivoAggiunto>> = HashMap::new();
        for riga in self.db.query(
            "SELECT utente, dati FROM record WHERE tabella IN ('commesse','trasferte','blocchi_orari','festivi')",
            &[],
        )? {
            let utente = riga[0].as_string();
            let Some(r) = Record::decodifica(&riga[1].as_string()) else { continue };
            if cancellato(&r) || !nomi.contains_key(&utente) {
                continue;
            }
            match r.tabella.as_str() {
                "commesse" => {
                    commesse.insert((utente, r.uuid.clone()), (r.testo("numero"), r.testo("luogo")));
                }
                "trasferte" => trasferte.push((utente, r)),
                "festivi" => festivi.entry(utente).or_default().push(FestivoAggiunto {
                    mese: intero(&r, "mese") as u32,
                    giorno: intero(&r, "giorno") as u32,
                    anno: r.testo("anno").trim().parse().ok(),
                    descrizione: r.testo("descrizione"),
                }),
                "blocchi_orari" => {
                    let (Some(giorno), Some(di), Some(df)) =
                        (Data::parse(&r.testo("giorno")), Data::parse(&r.testo("data_inizio")), Data::parse(&r.testo("data_fine")))
                    else {
                        continue;
                    };
                    let b = BloccoOrario {
                        uuid: r.uuid.clone(),
                        trasferta: r.testo("trasferta"),
                        giorno,
                        tipo: TipoBlocco::da_codice(&r.testo("tipo")),
                        data_inizio: di,
                        inizio: intero(&r, "inizio").max(0) as u32,
                        scarto_inizio: intero(&r, "scarto_inizio") as i32,
                        data_fine: df,
                        fine: intero(&r, "fine").max(0) as u32,
                        scarto_fine: intero(&r, "scarto_fine") as i32,
                        km: intero(&r, "km").max(0) as u32,
                        mezzo: r.testo("mezzo"),
                        note: r.testo("note"),
                    };
                    blocchi.entry((utente, b.trasferta.clone())).or_default().push(b);
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for (utente, t) in trasferte {
            let Some(partenza) = Data::parse(&t.testo("partenza")) else { continue };
            let (numero, luogo) = commesse.get(&(utente.clone(), t.testo("commessa"))).cloned().unwrap_or_default();
            let paese = t.testo("paese");
            let luogo = match (luogo.is_empty(), paese.is_empty()) {
                (false, false) => format!("{luogo} ({paese})"),
                (false, true) => luogo,
                _ => paese,
            };
            let mut b = blocchi.remove(&(utente.clone(), t.uuid.clone())).unwrap_or_default();
            b.sort_by_key(|x| (x.giorno, x.data_inizio, x.inizio));
            out.push(TrasfertaOre {
                uuid: t.uuid.clone(),
                persona: nomi.get(&utente).cloned().unwrap_or_default(),
                commessa: numero,
                luogo,
                partenza,
                ritorno: Data::parse(&t.testo("ritorno")),
                blocchi: b,
                calendario: Calendario { aggiunti: festivi.get(&utente).cloned().unwrap_or_default() },
            });
        }
        out.sort_by(|x, y| y.partenza.cmp(&x.partenza).then(x.persona.cmp(&y.persona)));
        Ok(out)
    }
}

/// Il periodo scelto nella pagina (parametri `modo`, `mese`, `anno`,
/// `trasferta`, `dal`, `al`); di base il mese di oggi.
pub fn periodo(param: &dyn Fn(&str) -> String, oggi: Data) -> Periodo {
    match param("modo").as_str() {
        "anno" => Periodo::Anno(param("anno").parse().unwrap_or(oggi.anno)),
        "trasferta" if !param("trasferta").is_empty() => Periodo::Trasferta(param("trasferta")),
        "periodo" => {
            let dal = Data::parse(&param("dal")).unwrap_or(Data::new(oggi.anno, oggi.mese, 1).unwrap_or(oggi));
            let al = Data::parse(&param("al")).unwrap_or(oggi);
            Periodo::Intervallo(dal, al)
        }
        _ => {
            let m = param("mese");
            let (a, mm) = m.split_once('-').and_then(|(a, mm)| Some((a.parse().ok()?, mm.parse().ok()?))).unwrap_or((oggi.anno, oggi.mese));
            if (1..=12).contains(&mm) {
                Periodo::Mese(a, mm)
            } else {
                Periodo::Mese(oggi.anno, oggi.mese)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use notespese_core::db::Archivio;
    use notespese_core::modelli::{BloccoOrario, Commessa, Trasferta};
    use notespese_core::params;
    use notespese_core::riepilogo_ore::{calcola, Periodo};

    use super::*;
    use crate::pagine::Ruolo;

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    /// Un PC con una trasferta e due giornate, sincronizzato sul server.
    fn sincronizza(s: &ArchivioServer, nome: &str, giorni: &[(Data, u32, u32)]) {
        let u = s.nuovo_utente(nome, "Tecnico").unwrap();
        let a = Archivio::memoria().unwrap();
        let mut c = Commessa { numero: "23005".into(), luogo: "Lione".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, nome, d(2026, 12, 4), "FR");
        t.ritorno = Some(d(2026, 12, 7));
        a.salva_trasferta(&mut t).unwrap();
        for (g, da, al) in giorni {
            let mut b = BloccoOrario {
                uuid: String::new(),
                trasferta: t.uuid.clone(),
                giorno: *g,
                tipo: TipoBlocco::Lavoro,
                data_inizio: *g,
                inizio: *da,
                scarto_inizio: 60,
                data_fine: *g,
                fine: *al,
                scarto_fine: 60,
                km: 0,
                mezzo: String::new(),
                note: String::new(),
            };
            a.salva_blocco(&mut b).unwrap();
        }
        let (record, _) = a.record_da_inviare().unwrap();
        for (i, r) in record.iter().enumerate() {
            s.db.exec(
                "INSERT OR REPLACE INTO record(utente,tabella,uuid,modificato,dispositivo,dati,versione) VALUES(?1,?2,?3,?4,'pc',?5,?6)",
                params![u.uuid.as_str(), r.tabella.as_str(), r.uuid.as_str(), r.modificato.as_str(), r.codifica().as_str(), i as i64 + 1],
            )
            .unwrap();
        }
    }

    #[test]
    fn ore_di_tutti_dal_server() {
        let s = ArchivioServer::apri(notespese_core::sqlite::Db::memory().unwrap()).unwrap();
        sincronizza(&s, "Paolo Verdi", &[(d(2026, 12, 4), 480, 1080), (d(2026, 12, 5), 480, 720)]);
        sincronizza(&s, "Marco Gialli", &[(d(2026, 12, 7), 480, 1020)]);
        let t = s.trasferte_ore().unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].nome(), "23005 Lione (FR)");
        let righe = calcola(&t, &Periodo::Mese(2026, 12), &|_| notespese_core::ore::Regole::default(), d(2026, 12, 23));
        let p: Vec<_> = righe.iter().map(|r| (r.persona.as_str(), r.giorni, r.lavorati)).collect();
        assert_eq!(p, vec![("Marco Gialli", 4, 1), ("Paolo Verdi", 4, 2)]);
        let paolo = &righe[1];
        assert_eq!((paolo.voci.ordinarie, paolo.voci.straordinario_prime, paolo.voci.sabato), (480, 120, 240));

        // la pagina: Amministrazione la vede, con il dettaglio di Paolo
        let r = Ruolo::da_codice(&s, "Amministrazione").unwrap();
        let q = |k: &str| match k {
            "modo" => "mese".to_string(),
            "mese" => "2026-12".to_string(),
            "aperto" => "Paolo Verdi".to_string(),
            _ => String::new(),
        };
        let html = crate::pagine::ore(&s, r, &q);
        assert!(html.contains("Ore di dicembre 2026") && html.contains("Marco Gialli") && html.contains("Viaggio sabato e festivi"), "{html}");
        assert!(html.contains("riposo") && html.contains("ven 04/12"), "dettaglio giorno per giorno");
        assert!(html.contains("/ore/excel?modo=mese&amp;mese=2026-12"));
        // per trasferta: tutti quelli sulla stessa commessa
        let righe = calcola(&t, &Periodo::Trasferta(t[0].uuid.clone()), &|_| notespese_core::ore::Regole::default(), d(2026, 12, 23));
        assert_eq!(righe.len(), 2);
        // l'IT no
        s.aggiungi_ruolo("IT").unwrap();
        assert!(!Ruolo::da_codice(&s, "IT").unwrap().puo(crate::ruoli::Permesso::Ore));
        assert!(Ruolo::da_codice(&s, "Amministratore").unwrap().puo(crate::ruoli::Permesso::Ore));
        assert!(!Ruolo::da_codice(&s, "Responsabile").unwrap().puo(crate::ruoli::Permesso::Ore));
    }

    #[test]
    fn periodo_dai_parametri() {
        let oggi = d(2026, 12, 23);
        assert_eq!(periodo(&|_| String::new(), oggi), Periodo::Mese(2026, 12));
        assert_eq!(periodo(&|k| if k == "modo" { "anno".into() } else { "2025".into() }, oggi), Periodo::Anno(2025));
        let p = periodo(&|k| match k { "modo" => "periodo".into(), "dal" => "2026-12-10".into(), "al" => "2026-12-01".into(), _ => String::new() }, oggi);
        assert_eq!(p, Periodo::Intervallo(d(2026, 12, 10), d(2026, 12, 1)));
    }
}
