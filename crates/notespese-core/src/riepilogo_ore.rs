//! Riepilogo delle ore di trasferta per lavoratore, per mese, anno,
//! trasferta o periodo a scelta. Lo stesso calcolo per il server (tutti i
//! lavoratori) e per il PC (solo le proprie ore).
//!
//! Le ore di ogni giornata sono quelle del foglio ore ([`crate::ore`]):
//! qui si raggruppano nelle colonne del riepilogo e si contano i giorni di
//! trasferta (tutti i giorni fuori sede, anche quelli di riposo).

use crate::calendario::{Calendario, TipoGiorno};
use crate::data::{giorni_del_mese, Data};
use crate::modelli::BloccoOrario;
use crate::ore::{calcola_giorno, Ore, Regole};

/// Una trasferta con i suoi blocchi orari, pronta per il riepilogo.
#[derive(Debug, Clone)]
pub struct TrasfertaOre {
    pub uuid: String,
    /// Chi era in trasferta.
    pub persona: String,
    /// Numero della commessa.
    pub commessa: String,
    /// Luogo o paese, per il nome della trasferta.
    pub luogo: String,
    pub partenza: Data,
    /// `None` = ancora in corso.
    pub ritorno: Option<Data>,
    pub blocchi: Vec<BloccoOrario>,
    /// Festività di chi era in trasferta (le nazionali più le sue).
    pub calendario: Calendario,
}

impl TrasfertaOre {
    /// "23018 Chester (GB)".
    pub fn nome(&self) -> String {
        if self.luogo.is_empty() {
            self.commessa.clone()
        } else {
            format!("{} {}", self.commessa, self.luogo)
        }
    }

    /// Ultimo giorno: il ritorno, o oggi (o l'ultima giornata scritta) se è in corso.
    pub fn fine(&self, oggi: Data) -> Data {
        let ultimo = self.blocchi.iter().map(|b| b.giorno).max().unwrap_or(self.partenza);
        self.ritorno.unwrap_or_else(|| oggi.max(self.partenza)).max(ultimo)
    }
}

/// Quale periodo mostrare.
#[derive(Debug, Clone, PartialEq)]
pub enum Periodo {
    Mese(i32, u32),
    Anno(i32),
    /// Una trasferta (uuid): tutte le persone sulla stessa commessa nelle stesse date.
    Trasferta(String),
    Intervallo(Data, Data),
}

/// Le colonne del riepilogo, in minuti.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Voci {
    pub ordinarie: u32,
    pub viaggio_in_orario: u32,
    pub viaggio_fuori_orario: u32,
    /// Viaggio di sabato e nei festivi: colonna a parte (23/12/2026).
    pub viaggio_sabato_festivo: u32,
    pub straordinario_prime: u32,
    pub straordinario_oltre: u32,
    pub notturno: u32,
    pub sabato: u32,
    pub festivo: u32,
}

/// Titoli delle colonne, nell'ordine di [`Voci::valori`].
pub const COLONNE: [&str; 9] = [
    "Lavoro ordinario",
    "Viaggio in orario",
    "Viaggio fuori orario",
    "Viaggio sabato e festivi",
    "Straord. prime 2 ore",
    "Straord. oltre",
    "Notturno",
    "Sabato",
    "Festivo",
];

impl Voci {
    pub fn da_ore(o: &Ore) -> Voci {
        Voci {
            ordinarie: o.ordinarie_lavoro,
            viaggio_in_orario: o.viaggio_entro,
            viaggio_fuori_orario: o.viaggio_oltre,
            viaggio_sabato_festivo: o.viaggio_sabato + o.viaggio_festivo,
            straordinario_prime: o.straordinario_prime,
            straordinario_oltre: o.straordinario_successive,
            notturno: o.straordinario_notturno,
            sabato: o.sabato_prime + o.sabato_successive,
            festivo: o.lavoro_festivo,
        }
    }

    pub fn valori(&self) -> [u32; 9] {
        [
            self.ordinarie,
            self.viaggio_in_orario,
            self.viaggio_fuori_orario,
            self.viaggio_sabato_festivo,
            self.straordinario_prime,
            self.straordinario_oltre,
            self.notturno,
            self.sabato,
            self.festivo,
        ]
    }

    pub fn totale(&self) -> u32 {
        self.valori().iter().sum()
    }

    pub fn aggiungi(&mut self, o: &Voci) {
        self.ordinarie += o.ordinarie;
        self.viaggio_in_orario += o.viaggio_in_orario;
        self.viaggio_fuori_orario += o.viaggio_fuori_orario;
        self.viaggio_sabato_festivo += o.viaggio_sabato_festivo;
        self.straordinario_prime += o.straordinario_prime;
        self.straordinario_oltre += o.straordinario_oltre;
        self.notturno += o.notturno;
        self.sabato += o.sabato;
        self.festivo += o.festivo;
    }
}

/// Un giorno di trasferta di una persona.
#[derive(Debug, Clone)]
pub struct Giornata {
    pub data: Data,
    pub trasferta: String,
    pub nome_trasferta: String,
    pub tipo: TipoGiorno,
    pub voci: Voci,
    /// Con ore di lavoro o di viaggio.
    pub lavorata: bool,
    /// Orari da correggere nel foglio ore (le ore di quel giorno non si contano).
    pub errore: Option<String>,
}

/// Una riga del riepilogo: una persona.
#[derive(Debug, Clone)]
pub struct RigaPersona {
    pub persona: String,
    /// Giorni di trasferta (anche quelli di riposo).
    pub giorni: usize,
    /// Di cui con ore.
    pub lavorati: usize,
    pub voci: Voci,
    pub giornate: Vec<Giornata>,
}

impl RigaPersona {
    pub fn errori(&self) -> usize {
        self.giornate.iter().filter(|g| g.errore.is_some()).count()
    }
}

/// Primo e ultimo giorno del periodo.
pub fn intervallo(p: &Periodo, trasferte: &[TrasfertaOre], oggi: Data) -> Option<(Data, Data)> {
    match p {
        Periodo::Mese(a, m) => Some((Data::new(*a, *m, 1)?, Data::new(*a, *m, giorni_del_mese(*a, *m))?)),
        Periodo::Anno(a) => Some((Data::new(*a, 1, 1)?, Data::new(*a, 12, 31)?)),
        Periodo::Trasferta(u) => trasferte.iter().find(|t| &t.uuid == u).map(|t| (t.partenza, t.fine(oggi))),
        Periodo::Intervallo(da, a) => Some((*da.min(a), *da.max(a))),
    }
}

/// Riepilogo per persona (in ordine di nome), con le giornate in ordine di data.
pub fn calcola(
    trasferte: &[TrasfertaOre],
    periodo: &Periodo,
    regole: &dyn Fn(Data) -> Regole,
    oggi: Data,
) -> Vec<RigaPersona> {
    let Some((da, a)) = intervallo(periodo, trasferte, oggi) else { return Vec::new() };
    // per una trasferta: tutti quelli sulla stessa commessa in quelle date
    let commessa = match periodo {
        Periodo::Trasferta(u) => trasferte.iter().find(|t| &t.uuid == u).map(|t| t.commessa.clone()),
        _ => None,
    };
    let mut righe: Vec<RigaPersona> = Vec::new();
    for t in trasferte {
        if commessa.as_ref().is_some_and(|c| c != &t.commessa) {
            continue;
        }
        let inizio = t.partenza.max(da);
        let fine = t.fine(oggi).min(a);
        if inizio > fine {
            continue;
        }
        let nome = t.nome();
        let mut giornate = Vec::new();
        let mut d = inizio;
        while d <= fine {
            let blocchi: Vec<_> = t.blocchi.iter().filter(|b| b.giorno == d).map(|b| b.blocco()).collect();
            let tipo = t.calendario.tipo(d);
            let (voci, errore) = if blocchi.is_empty() {
                (Voci::default(), None)
            } else {
                match calcola_giorno(d, tipo, &blocchi, &regole(d)) {
                    Ok(o) => (Voci::da_ore(&o), None),
                    Err(e) => (Voci::default(), Some(e.to_string())),
                }
            };
            giornate.push(Giornata {
                data: d,
                trasferta: t.uuid.clone(),
                nome_trasferta: nome.clone(),
                tipo,
                lavorata: voci.totale() > 0 || errore.is_some(),
                voci,
                errore,
            });
            d = d.piu_giorni(1);
        }
        let i = match righe.iter().position(|r| r.persona == t.persona) {
            Some(i) => i,
            None => {
                righe.push(RigaPersona { persona: t.persona.clone(), giorni: 0, lavorati: 0, voci: Voci::default(), giornate: Vec::new() });
                righe.len() - 1
            }
        };
        righe[i].giornate.extend(giornate);
    }
    for r in &mut righe {
        r.giornate.sort_by_key(|g| g.data);
        // due trasferte nello stesso giorno (rientro e ripartenza): il giorno conta una volta
        let mut giorni: Vec<Data> = r.giornate.iter().map(|g| g.data).collect();
        giorni.dedup();
        r.giorni = giorni.len();
        let mut lavorati: Vec<Data> = r.giornate.iter().filter(|g| g.lavorata).map(|g| g.data).collect();
        lavorati.dedup();
        r.lavorati = lavorati.len();
        r.voci = Voci::default();
        for g in &r.giornate {
            r.voci.aggiungi(&g.voci);
        }
    }
    righe.sort_by(|x, y| x.persona.to_lowercase().cmp(&y.persona.to_lowercase()));
    righe
}

/// Totale di tutte le righe: (giorni, lavorati, voci).
pub fn totale(righe: &[RigaPersona]) -> (usize, usize, Voci) {
    let mut v = Voci::default();
    for r in righe {
        v.aggiungi(&r.voci);
    }
    (righe.iter().map(|r| r.giorni).sum(), righe.iter().map(|r| r.lavorati).sum(), v)
}

/// Titolo del periodo: "Ore di dicembre 2026", "Ore dal 01/12/2026 al 15/12/2026"…
pub fn titolo(p: &Periodo, trasferte: &[TrasfertaOre], oggi: Data) -> String {
    const MESI: [&str; 12] = [
        "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre",
        "novembre", "dicembre",
    ];
    match p {
        Periodo::Mese(a, m) => format!("Ore di {} {a}", MESI.get(*m as usize - 1).unwrap_or(&"")),
        Periodo::Anno(a) => format!("Ore dell'anno {a}"),
        Periodo::Trasferta(u) => match trasferte.iter().find(|t| &t.uuid == u) {
            Some(t) => format!(
                "Ore della trasferta {}, dal {} al {}",
                t.nome(),
                t.partenza.formato_it(),
                t.fine(oggi).formato_it()
            ),
            None => "Trasferta non trovata".into(),
        },
        Periodo::Intervallo(..) => match intervallo(p, trasferte, oggi) {
            Some((da, a)) => format!("Ore dal {} al {}", da.formato_it(), a.formato_it()),
            None => String::new(),
        },
    }
}

/// Nome breve del tipo di giorno.
pub fn nome_tipo(t: TipoGiorno) -> &'static str {
    match t {
        TipoGiorno::Feriale => "feriale",
        TipoGiorno::Sabato => "sabato",
        TipoGiorno::Festivo => "festivo",
    }
}

/// Minuti come "8:30"; zero come "–".
pub fn hm(minuti: u32) -> String {
    if minuti == 0 {
        "–".into()
    } else {
        format!("{}:{:02}", minuti / 60, minuti % 60)
    }
}

/// Excel del riepilogo: un foglio con una riga per persona e uno con le giornate.
/// Le ore sono in ore decimali (8,50 = 8 ore e mezza), così si sommano.
pub fn excel(righe: &[RigaPersona], titolo: &str) -> Vec<u8> {
    use crate::xlsx::{n, scrivi, t, Foglio, Stile};
    let ore = |m: u32| n(m as f64 / 60.0, Stile::Importo);
    let mut r1 = Foglio::new("Riepilogo");
    r1.orizzontale = true;
    r1.riga(vec![t(titolo, Stile::Titolo)]);
    r1.riga(vec![t("Ore in ore decimali (8,50 = 8 ore e 30 minuti)", Stile::Etichetta)]);
    r1.vuota();
    let mut testa = vec![t("Lavoratore", Stile::Testata), t("Giorni di trasferta", Stile::Testata), t("di cui lavorati", Stile::Testata)];
    testa.extend(COLONNE.iter().map(|c| t(*c, Stile::Testata)));
    testa.push(t("Totale ore", Stile::Testata));
    r1.riga(testa.clone());
    for r in righe {
        let mut c = vec![t(&r.persona, Stile::Cella), n(r.giorni as f64, Stile::Intero), n(r.lavorati as f64, Stile::Intero)];
        c.extend(r.voci.valori().iter().map(|m| ore(*m)));
        c.push(n(r.voci.totale() as f64 / 60.0, Stile::Totale));
        r1.riga(c);
    }
    let (g, l, v) = totale(righe);
    let mut c = vec![t("Totale", Stile::Totale), n(g as f64, Stile::Totale), n(l as f64, Stile::Totale)];
    c.extend(v.valori().iter().map(|m| n(*m as f64 / 60.0, Stile::Totale)));
    c.push(n(v.totale() as f64 / 60.0, Stile::Totale));
    r1.riga(c);
    r1.colonne = [vec![26.0, 11.0, 10.0], vec![12.0; 10]].concat();

    let mut r2 = Foglio::new("Giornate");
    r2.orizzontale = true;
    r2.riga(vec![t(titolo, Stile::Titolo)]);
    r2.vuota();
    let mut testa = vec![
        t("Lavoratore", Stile::Testata),
        t("Data", Stile::Testata),
        t("Giorno", Stile::Testata),
        t("Trasferta", Stile::Testata),
    ];
    testa.extend(COLONNE.iter().map(|c| t(*c, Stile::Testata)));
    testa.push(t("Totale ore", Stile::Testata));
    testa.push(t("Note", Stile::Testata));
    r2.riga(testa);
    for r in righe {
        for g in &r.giornate {
            let mut c = vec![
                t(&r.persona, Stile::Cella),
                crate::xlsx::d(g.data, Stile::Data),
                t(nome_tipo(g.tipo), Stile::Cella),
                t(&g.nome_trasferta, Stile::Cella),
            ];
            c.extend(g.voci.valori().iter().map(|m| ore(*m)));
            c.push(ore(g.voci.totale()));
            let nota = match (&g.errore, g.lavorata) {
                (Some(e), _) => format!("orari da correggere: {e}"),
                (None, false) => "riposo".into(),
                _ => String::new(),
            };
            c.push(t(nota, Stile::Cella));
            r2.riga(c);
        }
    }
    r2.colonne = [vec![22.0, 11.0, 9.0, 24.0], vec![11.0; 10], vec![30.0]].concat();
    scrivi(&[r1, r2], titolo, "Note Spese FIS")
}

/// Excel semplice per il cliente: un foglio per lavoratore con nome e
/// qualifica, poi ogni giorno di trasferta con il numero progressivo e le
/// ore di lavoro e viaggio (o «day off»), come il foglio che chiedono i clienti.
pub fn excel_cliente(righe: &[RigaPersona], qualifica: &dyn Fn(&str) -> String) -> Vec<u8> {
    use crate::xlsx::{n, scrivi, t, vuota, Foglio, Stile};
    const MESI: [&str; 12] = ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];
    const SETT: [&str; 7] = ["lun", "mar", "mer", "gio", "ven", "sab", "dom"];
    let mut fogli = Vec::new();
    for r in righe {
        let mut f = Foglio::new(&r.persona);
        f.riga(vec![t(&r.persona, Stile::Grassetto), t(qualifica(&r.persona), Stile::Normale)]);
        f.vuota();
        f.riga(vec![vuota(Stile::Normale), vuota(Stile::Normale), vuota(Stile::Normale), t("Working/Travel", Stile::Grassetto)]);
        f.riga(vec![vuota(Stile::Normale), vuota(Stile::Normale), vuota(Stile::Normale), t("hours per day", Stile::Grassetto)]);
        // un giorno una volta sola, anche se ci sono due trasferte nello stesso giorno
        let mut giorni: Vec<(Data, u32, bool, bool)> = Vec::new();
        for g in &r.giornate {
            match giorni.last_mut() {
                Some(u) if u.0 == g.data => {
                    u.1 += g.voci.totale();
                    u.2 |= g.lavorata;
                    u.3 |= g.errore.is_some();
                }
                _ => giorni.push((g.data, g.voci.totale(), g.lavorata, g.errore.is_some())),
            }
        }
        let mut totale = 0u32;
        for (k, (data, minuti, lavorata, errore)) in giorni.iter().enumerate() {
            totale += minuti;
            let ore = if *errore {
                t("to check", Stile::Normale)
            } else if !lavorata || *minuti == 0 {
                t("day off", Stile::Normale)
            } else {
                // generale: «10» e «10,5» come nel foglio del cliente
                n(*minuti as f64 / 60.0, Stile::Normale)
            };
            f.riga(vec![
                t(format!("{:02}-{}", data.giorno, MESI[data.mese as usize - 1]), Stile::Normale),
                t(SETT[data.settimana() as usize], Stile::Normale),
                n((k + 1) as f64, Stile::Normale),
                ore,
            ]);
        }
        f.vuota();
        f.riga(vec![t("Total hours", Stile::Grassetto), vuota(Stile::Normale), vuota(Stile::Normale), n(totale as f64 / 60.0, Stile::Grassetto)]);
        f.colonne = vec![10.0, 7.0, 6.0, 16.0];
        fogli.push(f);
    }
    if fogli.is_empty() {
        let mut f = Foglio::new("Ore");
        f.riga(vec![t("Nessun giorno di trasferta in questo periodo", Stile::Normale)]);
        fogli.push(f);
    }
    scrivi(&fogli, "Working and travel hours", "FIS Impianti")
}

/// PDF del riepilogo (A4 orizzontale): la tabella per lavoratore, poi le
/// giornate di ognuno. Lo stesso dal server e dal PC.
pub fn pdf(righe: &[RigaPersona], titolo: &str) -> Vec<u8> {
    use crate::pdf::{Colore, DocumentoPdf};
    const BLU: Colore = Colore::BLU_FIS;
    const GRIGIO: Colore = Colore(110, 110, 110);
    const CHIARO: Colore = Colore(238, 243, 249);
    const BORDO: Colore = Colore(205, 214, 226);
    let mut d = DocumentoPdf::a4(true);
    d.titolo = titolo.to_string();
    let logo = d.aggiungi_immagine(crate::marchio::LOGO);
    let x0 = 10.0;
    // larghezze: lavoratore, giorni, lavorati, 9 voci, totale
    let mut w: Vec<f32> = vec![46.0, 17.0, 15.0];
    w.extend([19.5; 9]);
    w.push(22.0);
    let larghezza: f32 = w.iter().sum();
    let mut intestazioni: Vec<&str> = vec!["Lavoratore", "Giorni di trasferta", "di cui lavorati"];
    intestazioni.extend(COLONNE);
    intestazioni.push("Totale ore");
    let oggi = crate::data::oggi().formato_it();
    let testa_pagina = |d: &mut DocumentoPdf| -> f32 {
        d.nuova_pagina();
        if let Some(id) = logo {
            let k = d.proporzioni(id);
            d.immagine(id, x0, 8.0, (10.0 * k).min(60.0), 10.0);
        }
        d.testo_destra(x0 + larghezza, 13.0, 16.0, true, BLU, "ORE DI TRASFERTA");
        d.testo_destra(x0 + larghezza, 18.5, 9.0, false, GRIGIO, &format!("{titolo} · stampato il {oggi}"));
        24.0
    };
    let testata = |d: &mut DocumentoPdf, y: f32, prima: &str, seconda: &str, terza: &str| -> f32 {
        let h = 9.0;
        d.rettangolo(x0, y, larghezza, h, Some(BLU), None);
        let mut x = x0;
        for (i, wi) in w.iter().enumerate() {
            let t = match i {
                0 => prima,
                1 => seconda,
                2 => terza,
                _ => intestazioni[i],
            };
            let r = d.a_capo(t, wi - 2.0, 6.8, true);
            let yy = if r.len() > 1 { y + 3.8 } else { y + 5.6 };
            for (k, riga) in r.iter().take(2).enumerate() {
                if i == 0 {
                    d.testo(x + 1.5, yy + k as f32 * 3.0, 6.8, true, Colore::BIANCO, riga);
                } else {
                    d.testo_destra(x + wi - 1.5, yy + k as f32 * 3.0, 6.8, true, Colore::BIANCO, riga);
                }
            }
            x += wi;
        }
        y + h
    };
    let riga = |d: &mut DocumentoPdf, y: f32, celle: &[String], sfondo: Option<Colore>, grassetto: bool, dim: f32| -> f32 {
        let h = 6.0;
        if let Some(c) = sfondo {
            d.rettangolo(x0, y, larghezza, h, Some(c), None);
        }
        d.linea(x0, y + h, x0 + larghezza, y + h, 0.2, BORDO);
        let mut x = x0;
        for (i, wi) in w.iter().enumerate() {
            let t = celle.get(i).map(String::as_str).unwrap_or("");
            if i == 0 {
                let t = d.adatta(t, wi - 2.0, dim, grassetto);
                d.testo(x + 1.5, y + 4.2, dim, grassetto, Colore::NERO, &t);
            } else {
                d.testo_destra(x + wi - 1.5, y + 4.2, dim, grassetto || i == w.len() - 1, Colore::NERO, t);
            }
            x += wi;
        }
        y + h
    };
    let celle = |nome: String, giorni: String, lavorati: String, v: &Voci| -> Vec<String> {
        let mut c = vec![nome, giorni, lavorati];
        c.extend(v.valori().iter().map(|m| hm(*m)));
        c.push(hm(v.totale()));
        c
    };

    // ---- riepilogo ----
    let mut y = testa_pagina(&mut d);
    y = testata(&mut d, y + 2.0, "Lavoratore", "Giorni di trasferta", "di cui lavorati");
    for r in righe {
        if y > 190.0 {
            y = testa_pagina(&mut d);
            y = testata(&mut d, y + 2.0, "Lavoratore", "Giorni di trasferta", "di cui lavorati");
        }
        y = riga(&mut d, y, &celle(r.persona.clone(), r.giorni.to_string(), r.lavorati.to_string(), &r.voci), None, false, 8.0);
    }
    let (g, l, v) = totale(righe);
    y = riga(&mut d, y, &celle("Totale".into(), g.to_string(), l.to_string(), &v), Some(CHIARO), true, 8.0);
    if righe.is_empty() {
        d.testo(x0, y + 6.0, 9.0, false, GRIGIO, "Nessun giorno di trasferta in questo periodo.");
    }
    d.testo(
        x0,
        y + 6.0,
        7.0,
        false,
        GRIGIO,
        "Ore in ore:minuti. Giorni di trasferta: tutti i giorni fuori sede, anche quelli di riposo. Il viaggio di sabato e nei festivi è nella sua colonna.",
    );
    y += 12.0;

    // ---- giornate di ognuno ----
    for r in righe {
        if y > 170.0 {
            y = testa_pagina(&mut d);
        }
        d.testo(x0, y + 4.0, 10.0, true, BLU, &format!("{} · giornate", r.persona));
        y = testata(&mut d, y + 6.0, "Giorno e trasferta", "Giorno", "Lavorato");
        for gi in &r.giornate {
            if y > 194.0 {
                y = testa_pagina(&mut d);
                y = testata(&mut d, y + 2.0, "Giorno e trasferta", "Giorno", "Lavorato");
            }
            let nome = format!("{} {} · {}", gi.data.settimana().nome().get(..3).unwrap_or(""), gi.data.formato_it().get(..5).unwrap_or(""), gi.nome_trasferta);
            let lav = match (&gi.errore, gi.lavorata) {
                (Some(_), _) => "da correggere",
                (None, true) => "sì",
                (None, false) => "riposo",
            };
            let sfondo = (gi.tipo != TipoGiorno::Feriale).then_some(Colore(246, 246, 246));
            y = riga(&mut d, y, &celle(nome, nome_tipo(gi.tipo).into(), lav.into(), &gi.voci), sfondo, false, 7.5);
        }
        y = riga(&mut d, y, &celle("Totale".into(), r.giorni.to_string(), r.lavorati.to_string(), &r.voci), Some(CHIARO), true, 7.5);
        y += 6.0;
    }
    d.to_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ore::TipoBlocco;

    fn d(a: i32, m: u32, g: u32) -> Data {
        Data::new(a, m, g).unwrap()
    }

    fn blocco(giorno: Data, tipo: TipoBlocco, inizio: u32, fine: u32) -> BloccoOrario {
        BloccoOrario {
            uuid: String::new(),
            trasferta: "t1".into(),
            giorno,
            tipo,
            data_inizio: giorno,
            inizio,
            scarto_inizio: 60,
            data_fine: giorno,
            fine,
            scarto_fine: 60,
            km: 0,
            mezzo: String::new(),
            note: String::new(),
        }
    }

    fn trasferta(uuid: &str, persona: &str, commessa: &str, dal: Data, al: Data, blocchi: Vec<BloccoOrario>) -> TrasfertaOre {
        TrasfertaOre {
            uuid: uuid.into(),
            persona: persona.into(),
            commessa: commessa.into(),
            luogo: "Lione (FR)".into(),
            partenza: dal,
            ritorno: Some(al),
            blocchi,
            calendario: Calendario::default(),
        }
    }

    #[test]
    fn giorni_e_ore_per_persona() {
        // da venerdì 4 a lunedì 7 dicembre 2026: 4 giorni, domenica di riposo
        let b = vec![
            blocco(d(2026, 12, 4), TipoBlocco::Lavoro, 8 * 60, 18 * 60),
            blocco(d(2026, 12, 5), TipoBlocco::Lavoro, 8 * 60, 12 * 60),
            blocco(d(2026, 12, 7), TipoBlocco::Lavoro, 8 * 60, 17 * 60),
        ];
        let t = vec![
            trasferta("t1", "Paolo Verdi", "23005", d(2026, 12, 4), d(2026, 12, 7), b),
            trasferta("t2", "Marco Gialli", "23005", d(2026, 12, 6), d(2026, 12, 7), vec![]),
            trasferta("t3", "Marco Gialli", "22950", d(2026, 11, 20), d(2026, 11, 21), vec![]),
        ];
        let r = calcola(&t, &Periodo::Mese(2026, 12), &|_| Regole::default(), d(2026, 12, 23));
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].persona, "Marco Gialli");
        assert_eq!((r[0].giorni, r[0].lavorati), (2, 0));
        let p = &r[1];
        assert_eq!((p.giorni, p.lavorati), (4, 3));
        assert_eq!(p.voci.sabato, 4 * 60);
        assert!(p.voci.ordinarie >= 8 * 60);
        assert_eq!(p.giornate.iter().find(|g| g.data == d(2026, 12, 6)).map(|g| g.tipo), Some(TipoGiorno::Festivo));

        // per trasferta: tutti quelli sulla stessa commessa, nelle date della trasferta
        let r = calcola(&t, &Periodo::Trasferta("t1".into()), &|_| Regole::default(), d(2026, 12, 23));
        assert_eq!(r.iter().map(|x| (x.persona.as_str(), x.giorni)).collect::<Vec<_>>(), vec![("Marco Gialli", 2), ("Paolo Verdi", 4)]);

        // periodo a scelta che taglia la trasferta
        let r = calcola(&t, &Periodo::Intervallo(d(2026, 12, 5), d(2026, 12, 6)), &|_| Regole::default(), d(2026, 12, 23));
        assert_eq!(r.iter().find(|x| x.persona == "Paolo Verdi").map(|x| (x.giorni, x.lavorati)), Some((2, 1)));
        assert_eq!(totale(&r).0, 3);
        assert!(excel(&r, "prova").starts_with(b"PK"));
        assert!(pdf(&r, "prova").starts_with(b"%PDF"));
        assert!(excel_cliente(&r, &|_| "Supervisor".into()).starts_with(b"PK"));
        assert_eq!(hm(510), "8:30");
    }

    #[test]
    fn viaggio_di_sabato_a_parte() {
        let b = vec![blocco(d(2026, 12, 5), TipoBlocco::Viaggio, 9 * 60, 13 * 60)];
        let t = vec![trasferta("t1", "Paolo Verdi", "23005", d(2026, 12, 5), d(2026, 12, 5), b)];
        let r = calcola(&t, &Periodo::Anno(2026), &|_| Regole::default(), d(2026, 12, 23));
        assert_eq!(r[0].voci.viaggio_sabato_festivo, 4 * 60);
        assert_eq!(r[0].voci.viaggio_fuori_orario, 0);
    }
}
