//! Stampe in PDF. Per ora il **daily report** della trasferta: come il foglio
//! Excel di oggi (italiano e inglese, firme del tecnico e del cliente) ma più
//! leggibile, una pagina per settimana, con le ore già calcolate.

use crate::calendario::TipoGiorno;
use crate::data::{formato_ora, formato_ore_minuti, oggi, Data, Settimana};
use crate::db::Archivio;
use crate::modelli::{BloccoOrario, Elenco, Paese};
use crate::ore::{calcola_giorno, Ore, TipoBlocco};
use crate::pdf::{Colore, DocumentoPdf};

/// Settimana ISO 8601: (anno, numero). La settimana 1 contiene il primo giovedì.
pub fn settimana_iso(d: Data) -> (i32, u32) {
    let lun = lunedi(d);
    let giovedi = lun.piu_giorni(3);
    let inizio_anno = Data::new(giovedi.anno, 1, 1).unwrap_or(giovedi);
    let n = (giovedi.giorni() - inizio_anno.giorni()) / 7 + 1;
    (giovedi.anno, n as u32)
}

/// Lunedì della settimana del giorno.
pub fn lunedi(d: Data) -> Data {
    let i = match d.settimana() {
        Settimana::Lunedi => 0,
        Settimana::Martedi => 1,
        Settimana::Mercoledi => 2,
        Settimana::Giovedi => 3,
        Settimana::Venerdi => 4,
        Settimana::Sabato => 5,
        Settimana::Domenica => 6,
    };
    d.piu_giorni(-i)
}

fn breve(s: Settimana) -> &'static str {
    match s {
        Settimana::Lunedi => "lun",
        Settimana::Martedi => "mar",
        Settimana::Mercoledi => "mer",
        Settimana::Giovedi => "gio",
        Settimana::Venerdi => "ven",
        Settimana::Sabato => "sab",
        Settimana::Domenica => "dom",
    }
}

/// Giorno in italiano e inglese, senza l'anno (che è in alto nella pagina):
/// `mer/wed 02/12`.
fn data_bilingue(g: Data) -> String {
    let en = match g.settimana() {
        Settimana::Lunedi => "mon",
        Settimana::Martedi => "tue",
        Settimana::Mercoledi => "wed",
        Settimana::Giovedi => "thu",
        Settimana::Venerdi => "fri",
        Settimana::Sabato => "sat",
        Settimana::Domenica => "sun",
    };
    format!("{}/{en} {:02}/{:02}", breve(g.settimana()), g.giorno, g.mese)
}

/// Traduzione inglese delle nature d'intervento conosciute.
fn natura_en(n: &str) -> &'static str {
    match n.to_lowercase().as_str() {
        "installazione" => "Installation",
        "collaudo" => "Run-test",
        "manutenzione" => "Maintenance",
        "riparazione" => "Repair",
        "supervisione" => "Supervision",
        _ => "",
    }
}

/// Paese (codice) che a quell'ora dà quello scarto da UTC.
fn paese_di(paesi: &[Paese], d: Data, minuti: u32, scarto: i32, preferiti: &[&str]) -> String {
    for c in preferiti {
        if let Some(p) = paesi.iter().find(|p| p.codice == *c) {
            if p.fuso.scarto(d, minuti) == scarto {
                return p.codice.clone();
            }
        }
    }
    paesi
        .iter()
        .find(|p| p.fuso.scarto(d, minuti) == scarto)
        .map(|p| p.codice.clone())
        .unwrap_or_default()
}

const BLU: Colore = Colore::BLU_FIS;
const GRIGIO: Colore = Colore(110, 110, 110);
const RIGA_WEEKEND: Colore = Colore(240, 240, 240);
const RIGA_TOTALE: Colore = Colore(214, 228, 245);
const BORDO: Colore = Colore(170, 170, 170);
const ROSSO: Colore = Colore(190, 30, 30);

/// Riquadro con etichetta piccola (italiano / inglese) e valore.
#[allow(clippy::too_many_arguments)]
fn casella(d: &mut DocumentoPdf, x: f32, y: f32, w: f32, h: f32, etichetta: &str, valore: &str) {
    d.rettangolo(x, y, w, h, None, Some((BORDO, 0.2)));
    d.testo(x + 1.5, y + 3.2, 6.5, false, GRIGIO, etichetta);
    let v = d.adatta(valore, w - 3.0, 10.0, true);
    d.testo(x + 1.5, y + h - 2.2, 10.0, true, Colore::NERO, &v);
}

/// Daily report della trasferta in PDF (una pagina per settimana), versione
/// interna: ore calcolate, totali e riepilogo secondo il contratto.
pub fn daily_report(a: &Archivio, trasferta: &str) -> Result<Vec<u8>, String> {
    report_settimane(a, trasferta, false)
}

/// Stato della commessa come si stampa sulla nota spese (italiano / inglese).
fn stato_commessa_stampa(stato: crate::modelli::StatoCommessa) -> &'static str {
    use crate::modelli::StatoCommessa;
    match stato {
        StatoCommessa::Aperta => "Aperta / Open",
        StatoCommessa::Chiusa => "Chiusa / Closed",
        StatoCommessa::Inviata => "Inviata / Sent",
    }
}

/// Daily report da far firmare al cliente: orari di viaggio e lavoro e il
/// lavoro svolto giorno per giorno. Niente ore calcolate, straordinari,
/// totali, km o riepilogo (sono cose interne dell'azienda).
pub fn daily_report_cliente(a: &Archivio, trasferta: &str) -> Result<Vec<u8>, String> {
    report_settimane(a, trasferta, true)
}

fn report_settimane(a: &Archivio, trasferta: &str, per_cliente: bool) -> Result<Vec<u8>, String> {
    let t = a.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
    let commessa = a
        .commesse(true)?
        .into_iter()
        .find(|c| c.uuid == t.commessa)
        .ok_or("commessa non trovata")?;
    let cliente = a.nome_voce(Elenco::Clienti, &commessa.cliente)?;
    let tecnico = a.nome_voce(Elenco::Persone, &t.persona)?;
    let natura = a.nome_voce(Elenco::NatureIntervento, &t.natura)?;
    let nature = a.voci(Elenco::NatureIntervento)?;
    let mezzi = a.voci(Elenco::Mezzi)?;
    let paesi = a.paesi()?;
    let nome_paese = paesi
        .iter()
        .find(|p| p.codice == t.paese)
        .map(|p| p.nome.clone())
        .unwrap_or_else(|| t.paese.clone());
    let cal = a.calendario()?;
    let blocchi = a.blocchi(trasferta)?;
    let lavori = a.lavori_giorni(trasferta)?;

    // giorni da stampare: dalla partenza al ritorno (o fino all'ultimo giorno segnato)
    let primo = blocchi.iter().map(|b| b.giorno).min().unwrap_or(t.partenza).min(t.partenza);
    let ultimo = blocchi
        .iter()
        .map(|b| b.giorno)
        .max()
        .unwrap_or(t.partenza)
        .max(t.ritorno.unwrap_or(t.partenza));

    let mut d = DocumentoPdf::a4(true);
    d.titolo = format!("Daily report {} {}", commessa.numero, tecnico);
    let logo = d.aggiungi_immagine(crate::marchio::LOGO);
    let mut settimana = lunedi(primo);
    let mut pagine = 0;
    while settimana <= ultimo {
        // settimana senza ore segnate: niente pagina (se c'è almeno un giorno altrove)
        let fine_settimana = settimana.piu_giorni(6);
        let vuota = !blocchi.iter().any(|b| b.giorno >= settimana && b.giorno <= fine_settimana);
        if vuota && (!blocchi.is_empty() || pagine > 0) {
            settimana = settimana.piu_giorni(7);
            continue;
        }
        d.nuova_pagina();
        pagine += 1;
        let (anno, n) = settimana_iso(settimana);
        let x0 = 10.0;
        let larghezza = 277.0;

        // ---- intestazione ----
        if let Some(id) = logo {
            let k = d.proporzioni(id);
            let h = 13.0;
            d.immagine(id, x0, 8.0, (h * k).min(80.0), h);
        }
        d.testo_destra(287.0, 14.0, 18.0, true, BLU, "DAILY REPORT");
        d.testo_destra(287.0, 19.5, 9.0, false, GRIGIO, "Rapporto di intervento / Service report");
        let periodo = format!(
            "Settimana / Week {n} · {anno}   ({} – {})",
            settimana.formato_it(),
            settimana.piu_giorni(6).formato_it()
        );
        d.testo_destra(287.0, 25.5, 10.5, true, Colore::NERO, &periodo);

        // ---- dati della commessa e della trasferta ----
        let y = 30.0;
        let h = 12.0;
        let cliente_luogo = if commessa.luogo.is_empty() {
            cliente.clone()
        } else {
            format!("{cliente} – {}", commessa.luogo)
        };
        casella(&mut d, x0, y, 45.0, h, "Commessa N° / Job No.", &commessa.numero);
        casella(&mut d, x0 + 45.0, y, 95.0, h, "Cliente / Customer", &cliente_luogo);
        casella(
            &mut d,
            x0 + 140.0,
            y,
            50.0,
            h,
            "Vs. richiesta N° / Your ref.",
            &t.richiesta_intervento,
        );
        casella(&mut d, x0 + 190.0, y, 45.0, h, "Our ref.", &t.our_ref);
        casella(
            &mut d,
            x0 + 235.0,
            y,
            42.0,
            h,
            "In garanzia / Under warranty",
            if t.garanzia { "SÌ / YES" } else { "NO" },
        );
        let y2 = y + h;
        casella(&mut d, x0, y2, 75.0, h, "Tecnico / Engineer", &tecnico);
        casella(&mut d, x0 + 75.0, y2, 40.0, h, "Paese / Country", &nome_paese);
        // natura dell'intervento: le voci con la casella segnata (italiano sopra, inglese sotto)
        let xn0 = x0 + 115.0;
        d.rettangolo(xn0, y2, 162.0, h, None, Some((BORDO, 0.2)));
        d.testo(xn0 + 1.5, y2 + 3.2, 6.5, false, GRIGIO, "Natura dell'intervento / Type of intervention");
        let mut xn = xn0 + 2.0;
        for v in &nature {
            let segnata = v.nome == natura;
            let en = natura_en(&v.nome);
            let w = d
                .larghezza_testo(&v.nome, 7.5, segnata)
                .max(d.larghezza_testo(en, 6.0, false));
            if xn + w + 5.0 > xn0 + 161.0 {
                break;
            }
            d.rettangolo(xn, y2 + 5.3, 3.2, 3.2, segnata.then_some(BLU), Some((Colore::NERO, 0.25)));
            d.testo(xn + 4.3, y2 + 7.7, 7.5, segnata, Colore::NERO, &v.nome);
            d.testo(xn + 4.3, y2 + 10.6, 6.0, false, GRIGIO, en);
            xn += w + 9.0;
        }

        // ---- tabella dei giorni ----
        let colonne: Vec<(&str, &str, f32)> = if per_cliente {
            vec![
                ("Data", "Date", 36.0),
                ("Viaggio", "Trip", 120.0),
                ("Lavoro", "Work", 121.0),
            ]
        } else {
            vec![
                ("Data", "Date", 36.0),
                ("Viaggio", "Trip", 66.0),
                ("Lavoro", "Work", 74.0),
                ("Ore viaggio", "Trip hours", 24.0),
                ("Ore lavoro", "Work hours", 24.0),
                ("Totale", "Total", 22.0),
                ("Km", "Km", 11.0),
                ("Mezzo", "Means", 20.0),
            ]
        };
        let yt = y2 + h + 5.0;
        let hh = 9.0;
        d.rettangolo(x0, yt, larghezza, hh, Some(BLU), None);
        let mut x = x0;
        for &(it, en, w) in &colonne {
            d.testo(x + 1.5, yt + 4.0, 8.0, true, Colore::BIANCO, it);
            d.testo(x + 1.5, yt + 7.5, 6.5, false, Colore(215, 228, 245), en);
            x += w;
        }
        let mut yr = yt + hh;
        let hr = 9.5;
        let mut totale = Ore::default();
        let mut km_totali = 0;
        for i in 0..7 {
            let g = settimana.piu_giorni(i);
            let tipo = cal.tipo(g);
            let del_giorno: Vec<&BloccoOrario> = blocchi.iter().filter(|b| b.giorno == g).collect();
            let fuori = g < primo || g > ultimo;
            let fondo = if tipo != TipoGiorno::Feriale { Some(RIGA_WEEKEND) } else { None };
            d.rettangolo(x0, yr, larghezza, hr, fondo, Some((BORDO, 0.15)));
            let mut x = x0;
            // data e tipo di giorno
            let colore_data = if fuori { GRIGIO } else { Colore::NERO };
            d.testo(x + 1.5, yr + 4.0, 9.0, true, colore_data, &data_bilingue(g));
            let festa = cal.festivita(g).unwrap_or_else(|| tipo.nome().to_string());
            let festa = d.adatta(&festa, colonne[0].2 - 3.0, 6.5, false);
            d.testo(x + 1.5, yr + 7.8, 6.5, false, GRIGIO, &festa);
            x += colonne[0].2;

            let ore = if del_giorno.is_empty() {
                None
            } else {
                let bl: Vec<_> = del_giorno.iter().map(|b| b.blocco()).collect();
                calcola_giorno(g, tipo, &bl, &a.regole(g)?).ok()
            };
            // viaggi e lavoro
            let mut viaggi = Vec::new();
            let mut lavori_ore = Vec::new();
            let mut km = 0;
            let mut mezzo = String::new();
            for b in &del_giorno {
                let fine = if b.data_fine > b.data_inizio {
                    format!("{} (+1 g)", formato_ora(b.fine))
                } else {
                    formato_ora(b.fine)
                };
                if b.tipo == TipoBlocco::Lavoro {
                    lavori_ore.push(format!("{}–{fine}", formato_ora(b.inizio)));
                } else {
                    let pref = [t.paese.as_str(), "IT"];
                    let testo = if b.scarto_inizio != b.scarto_fine {
                        let pi = paese_di(&paesi, b.data_inizio, b.inizio, b.scarto_inizio, &pref);
                        let pf = paese_di(&paesi, b.data_fine, b.fine, b.scarto_fine, &pref);
                        format!("{} {pi} – {fine} {pf}", formato_ora(b.inizio))
                    } else {
                        format!("{}–{fine}", formato_ora(b.inizio))
                    };
                    let tipo_v = match b.tipo {
                        TipoBlocco::ViaggioAndata => "andata",
                        TipoBlocco::ViaggioRitorno => "ritorno",
                        _ => "",
                    };
                    viaggi.push(if tipo_v.is_empty() { testo } else { format!("{testo} ({tipo_v})") });
                    km += b.km;
                    if mezzo.is_empty() {
                        mezzo = mezzi.iter().find(|v| v.uuid == b.mezzo).map(|v| v.nome.clone()).unwrap_or_default();
                    }
                }
            }
            for (testi, w) in [(&viaggi, colonne[1].2), (&lavori_ore, colonne[2].2)] {
                let righe = d.a_capo(&testi.join("   "), w - 3.0, 8.0, false);
                for (k, r) in righe.iter().take(2).enumerate() {
                    d.testo(x + 1.5, yr + 4.3 + k as f32 * 3.8, 8.0, false, Colore::NERO, r);
                }
                x += w;
            }
            if per_cliente {
                // per il cliente niente ore calcolate, km e mezzo
                yr += hr;
                continue;
            }
            if let Some(o) = ore {
                for (m, w, grassetto) in [
                    (o.viaggio(), colonne[3].2, false),
                    (o.lavoro(), colonne[4].2, false),
                    (o.totale(), colonne[5].2, true),
                ] {
                    if m > 0 {
                        d.testo(x + 1.5, yr + 5.9, 8.5, grassetto, Colore::NERO, &formato_ore_minuti(m as i64));
                    }
                    x += w;
                }
                totale += o;
            } else {
                x += colonne[3].2 + colonne[4].2 + colonne[5].2;
            }
            if km > 0 {
                d.testo(x + 1.5, yr + 6.3, 8.5, false, Colore::NERO, &km.to_string());
                km_totali += km;
            }
            x += colonne[6].2;
            let mezzo = d.adatta(&mezzo, colonne[7].2 - 3.0, 7.5, false);
            d.testo(x + 1.5, yr + 6.3, 7.5, false, Colore::NERO, &mezzo);
            yr += hr;
        }
        let yf = 182.0;
        if !per_cliente {
        // riga dei totali
        d.rettangolo(x0, yr, larghezza, 8.0, Some(RIGA_TOTALE), Some((BORDO, 0.15)));
        d.testo(x0 + 1.5, yr + 5.5, 9.0, true, BLU, "Totale settimana / Week total");
        let mut x = x0 + colonne[0].2 + colonne[1].2 + colonne[2].2;
        for (m, w) in [
            (totale.viaggio(), colonne[3].2),
            (totale.lavoro(), colonne[4].2),
            (totale.totale(), colonne[5].2),
        ] {
            d.testo(x + 1.5, yr + 5.5, 8.5, true, Colore::NERO, &formato_ore_minuti(m as i64));
            x += w;
        }
        if km_totali > 0 {
            d.testo(x + 1.5, yr + 5.5, 8.5, true, Colore::NERO, &km_totali.to_string());
        }
        yr += 8.0;

        // ---- riepilogo ore secondo il contratto ----
        let yb = yr + 5.0;
        d.testo(x0, yb + 3.0, 9.5, true, BLU, "Riepilogo ore / Hours summary");
        let mut yv = yb + 8.0;
        let voci: Vec<(&str, u32)> = totale.voci().into_iter().filter(|(_, m)| *m > 0).collect();
        if voci.is_empty() {
            d.testo(x0, yv, 8.0, false, GRIGIO, "Nessuna ora segnata in questa settimana.");
        }
        for (k, (nome, m)) in voci.iter().enumerate() {
            let col = (k / 4) as f32;
            let riga = (k % 4) as f32;
            let xv = x0 + col * 68.0;
            let yy = yb + 8.0 + riga * 4.4;
            d.testo(xv, yy, 7.8, false, Colore::NERO, nome);
            d.testo_destra(xv + 64.0, yy, 7.8, true, Colore::NERO, &formato_ore_minuti(*m as i64));
            yv = yv.max(yy);
        }
        let _ = yv;

        // ---- lavori svolti ----
        let xl = x0 + 142.0;
        let wl = larghezza - 142.0;
        let hl = (yf - 3.0 - yb).max(12.0);
        d.rettangolo(xl, yb, wl, hl, None, Some((BORDO, 0.2)));
        d.testo(xl + 1.5, yb + 3.5, 6.5, false, GRIGIO, "Lavori svolti / Type of work");
        // le note della trasferta, poi il lavoro svolto dei giorni della settimana
        let mut testo: Vec<String> = t.lavori_svolti.lines().map(str::to_string).collect();
        for (g, l) in lavori.range(settimana..=settimana.piu_giorni(6)) {
            for (k, riga) in l.lines().enumerate() {
                testo.push(if k == 0 { format!("{}: {riga}", data_bilingue(*g)) } else { riga.to_string() });
            }
        }
        let righe: Vec<String> = testo.iter().flat_map(|l| d.a_capo(l, wl - 3.0, 8.0, false)).collect();
        let max_righe = ((hl - 6.0) / 3.6).floor().max(1.0) as usize;
        for (k, r) in righe.iter().take(max_righe).enumerate() {
            d.testo(xl + 1.5, yb + 8.0 + k as f32 * 3.6, 8.0, false, Colore::NERO, r);
        }
        }

        if per_cliente {
            // ---- lavori svolti (a sinistra, fino in fondo) e firme (a destra, una sotto l'altra) ----
            let yb = yr + 5.0;
            let fondo = 198.0;
            let wf = 88.0;
            let xf = x0 + larghezza - wf;
            let wl = larghezza - wf - 6.0;
            d.rettangolo(x0, yb, wl, fondo - yb, None, Some((BORDO, 0.2)));
            d.testo(x0 + 1.5, yb + 3.8, 7.0, false, GRIGIO, "Lavori svolti / Work performed");
            // il giorno in una colonna a sinistra (grassetto blu), il testo a destra
            let mut voci: Vec<(Option<String>, String)> = Vec::new();
            for l in t.lavori_svolti.lines().filter(|l| !l.trim().is_empty()) {
                voci.push((None, l.to_string()));
            }
            for (g, l) in lavori.range(settimana..=settimana.piu_giorni(6)) {
                for (k, riga) in l.lines().enumerate() {
                    voci.push(((k == 0).then(|| data_bilingue(*g)), riga.to_string()));
                }
            }
            let disponibile = fondo - 2.0 - (yb + 9.0);
            let colonna_giorno = 27.0;
            // caratteri grandi; se il testo non ci sta, un po' più piccoli
            let mut corpo = 10.0f32;
            let mut righe: Vec<(Option<String>, String, f32)> = Vec::new(); // (giorno, testo, spazio sopra)
            for c in [10.0f32, 9.5, 9.0, 8.5, 8.0] {
                corpo = c;
                righe.clear();
                let mut h = 0.0;
                for (k, (giorno, testo)) in voci.iter().enumerate() {
                    let sopra = if k > 0 && giorno.is_some() { 1.5 } else { 0.0 };
                    let rientro = if giorno.is_some() || voci.iter().any(|v| v.0.is_some()) { colonna_giorno } else { 0.0 };
                    for (n, r) in d.a_capo(testo, wl - 4.0 - rientro, c, false).into_iter().enumerate() {
                        righe.push((if n == 0 { giorno.clone() } else { None }, r, if n == 0 { sopra } else { 0.0 }));
                        h += c * 0.46 + if n == 0 { sopra } else { 0.0 };
                    }
                }
                if h <= disponibile {
                    break;
                }
            }
            let passo = corpo * 0.46;
            let rientro = if voci.iter().any(|v| v.0.is_some()) { colonna_giorno } else { 0.0 };
            let mut y = yb + 9.0;
            for (giorno, r, sopra) in &righe {
                y += sopra;
                if y > fondo - 2.0 {
                    d.testo_destra(x0 + wl - 2.0, fondo - 1.5, 7.0, false, GRIGIO, "… (testo troppo lungo)");
                    break;
                }
                if let Some(g) = giorno {
                    d.testo(x0 + 2.0, y, corpo, true, BLU, g);
                }
                d.testo(x0 + 2.0 + rientro, y, corpo, false, Colore::NERO, r);
                y += passo;
            }
            let hf = ((fondo - yb - 5.0) / 2.0).min(34.0);
            d.rettangolo(xf, yb, wf, hf, None, Some((BORDO, 0.2)));
            d.testo(xf + 1.5, yb + 3.8, 7.0, false, GRIGIO, "Firma tecnico / Technician's signature");
            let y2f = yb + hf + 5.0;
            d.rettangolo(xf, y2f, wf, hf, None, Some((BORDO, 0.2)));
            d.testo(xf + 1.5, y2f + 3.8, 7.0, false, GRIGIO, "Timbro e firma cliente / Customer's stamp and signature");
        } else {
            // ---- firme ----
            d.rettangolo(x0, yf, 135.0, 17.0, None, Some((BORDO, 0.2)));
            d.testo(x0 + 1.5, yf + 3.5, 6.5, false, GRIGIO, "Firma tecnico / Technician's signature");
            d.rettangolo(x0 + 142.0, yf, 135.0, 17.0, None, Some((BORDO, 0.2)));
            d.testo(x0 + 143.5, yf + 3.5, 6.5, false, GRIGIO, "Timbro e firma cliente / Customer's stamp and signature");
        }

        // ---- piede ----
        d.testo(
            x0,
            204.0,
            6.5,
            false,
            GRIGIO,
            &format!(
                "{} · stampato il {} · orari in ora locale, le durate tengono conto del fuso orario",
                crate::marchio::AZIENDA,
                oggi().formato_it()
            ),
        );
        settimana = settimana.piu_giorni(7);
    }
    // numeri di pagina
    for i in 0..pagine {
        d.vai_a_pagina(i);
        d.testo_destra(287.0, 204.0, 6.5, false, GRIGIO, &format!("pagina {} / {pagine}", i + 1));
    }
    Ok(d.to_bytes())
}

/// Nome proposto per il file del daily report, come i fogli di oggi:
/// `Sett_41_2026_Daily report_23018.pdf`. Più settimane:
/// `Sett_49-50_2026_…`; a cavallo d'anno `Sett_52_2026-01_2027_…`.
pub fn nome_file_daily_report(a: &Archivio, trasferta: &str) -> String {
    let t = a.trasferta(trasferta).ok().flatten();
    let numero = t
        .as_ref()
        .and_then(|t| a.commesse(true).ok()?.into_iter().find(|c| c.uuid == t.commessa))
        .map(|c| c.numero)
        .unwrap_or_default();
    let giorni: Vec<Data> = a
        .blocchi(trasferta)
        .unwrap_or_default()
        .iter()
        .map(|b| b.giorno)
        .collect();
    let partenza = t.map(|t| t.partenza).unwrap_or_else(oggi);
    let sett = testo_settimane(&giorni, partenza);
    format!("Sett_{sett}_Daily report_{numero}.pdf")
}

/// Nome del daily report per il cliente: `Sett_41_2026_Daily report cliente_23018.pdf`.
pub fn nome_file_daily_report_cliente(a: &Archivio, trasferta: &str) -> String {
    nome_file_daily_report(a, trasferta).replace("_Daily report_", "_Daily report cliente_")
}

/// Settimane coperte da un elenco di giorni: `41_2026`, `49-50_2026`,
/// `52_2026-01_2027`.
fn testo_settimane(giorni: &[Data], ripiego: Data) -> String {
    let (a1, s1) = settimana_iso(giorni.iter().copied().min().unwrap_or(ripiego));
    let (a2, s2) = settimana_iso(giorni.iter().copied().max().unwrap_or(ripiego));
    if (a1, s1) == (a2, s2) {
        format!("{s1:02}_{a1}")
    } else if a1 == a2 {
        format!("{s1:02}-{s2:02}_{a1}")
    } else {
        format!("{s1:02}_{a1}-{s2:02}_{a2}")
    }
}

/// Nome proposto per il file della nota spese: `Sett_49_2026_Nota spese_23018.pdf`.
pub fn nome_file_nota_spese(a: &Archivio, trasferta: &str) -> String {
    let t = a.trasferta(trasferta).ok().flatten();
    let numero = t
        .as_ref()
        .and_then(|t| a.commesse(true).ok()?.into_iter().find(|c| c.uuid == t.commessa))
        .map(|c| c.numero)
        .unwrap_or_default();
    let giorni: Vec<Data> = a.spese(trasferta).unwrap_or_default().iter().map(|s| s.data).collect();
    let partenza = t.map(|t| t.partenza).unwrap_or_else(oggi);
    format!("Sett_{}_Nota spese_{numero}.pdf", testo_settimane(&giorni, partenza))
}

/// Nome del file Excel della nota spese: come il PDF, con `.xlsx`.
pub fn nome_file_nota_spese_excel(a: &Archivio, trasferta: &str) -> String {
    nome_file_nota_spese(a, trasferta).replace(".pdf", ".xlsx")
}

/// Euro (centesimi) come testo: `1.234,56 €`.
/// Righe dei rimborsi chilometrici di una trasferta: percorso, nome
/// dell'auto, tariffa (anno, euro/km decimillesimi, di un altro anno) e
/// importo in centesimi (`None`: l'auto non ha una tariffa).
pub(crate) fn righe_km(a: &Archivio, trasferta: &str) -> Result<Vec<(crate::modelli::Percorso, String, Option<(i32, i64, bool, i64)>)>, String> {
    let veicoli = a.veicoli()?;
    let mut out = Vec::new();
    for p in a.percorsi(trasferta)? {
        let auto = veicoli.iter().find(|v| v.uuid == p.veicolo).map(|v| {
                if v.equivalente() {
                    format!("{} (tariffa ACI di {})", v.descrizione, v.modello_aci)
                } else {
                    v.descrizione.clone()
                }
            })
            .unwrap_or_default();
        let t = a.importo_percorso(&p)?.map(|(cent, t, altro)| (t.anno, t.euro_km_10000, altro, cent));
        out.push((p, auto, t));
    }
    Ok(out)
}

/// Euro al km con 4 decimali («0,4637»).
fn euro_km(v: i64) -> String {
    format!("{},{:04}", v / 10000, v % 10000)
}

fn euro(cent: i64) -> String {
    format!("{} €", crate::modelli::formato_importo(cent * 10, 2))
}

/// Giustificativi da inviare, numerati nell'ordine delle tabelle della nota
/// spese (prima le spese da rimborsare, poi la carta aziendale), e per ogni
/// spesa i suoi numeri (`"3,4"`).
#[allow(clippy::type_complexity)]
fn numera_allegati<'s>(
    a: &Archivio,
    spese: &'s [crate::modelli::Spesa],
) -> Result<(Vec<(usize, &'s crate::modelli::Spesa, crate::modelli::Giustificativo)>, std::collections::HashMap<String, String>), String> {
    use crate::modelli::Pagamento;
    let mut allegati = Vec::new();
    let mut numeri: std::collections::HashMap<String, String> = Default::default();
    for pagamento in [Pagamento::FinanzePrivate, Pagamento::CartaAziendale] {
        for sp in spese.iter().filter(|s| s.pagamento == pagamento) {
            let mut n = Vec::new();
            for g in a.giustificativi(&sp.uuid)?.into_iter().filter(|g| g.da_inviare) {
                let k = allegati.len() + 1;
                n.push(k.to_string());
                allegati.push((k, sp, g));
            }
            if !n.is_empty() {
                numeri.insert(sp.uuid.clone(), n.join(","));
            }
        }
    }
    Ok((allegati, numeri))
}

/// Nota spese in Excel: gli stessi dati del PDF (le due tabelle, i totali e
/// il riepilogo per categoria), senza le foto dei giustificativi, che restano
/// solo nel PDF (la colonna «All.» ne riporta i numeri).
pub fn nota_spese_excel(a: &Archivio, trasferta: &str) -> Result<Vec<u8>, String> {
    use crate::modelli::Pagamento;
    use crate::xlsx::{self, f, n, t as tx, vuota, Foglio, Stile};
    let t = a.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
    let commessa = a
        .commesse(true)?
        .into_iter()
        .find(|c| c.uuid == t.commessa)
        .ok_or("commessa non trovata")?;
    let cliente = a.nome_voce(Elenco::Clienti, &commessa.cliente)?;
    let tecnico = a.nome_voce(Elenco::Persone, &t.persona)?;
    let categorie = a.voci(Elenco::Categorie)?;
    let paesi = a.paesi()?;
    let nome_paese = paesi
        .iter()
        .find(|p| p.codice == t.paese)
        .map(|p| p.nome.clone())
        .unwrap_or_else(|| t.paese.clone());
    let spese = a.spese(trasferta)?;
    let (_, numeri) = numera_allegati(a, &spese)?;
    let nome_cat = |u: &str| categorie.iter().find(|c| c.uuid == u).map(|c| c.nome.clone()).unwrap_or_default();

    let mut fg = Foglio::new("Nota spese");
    fg.colonne = vec![12.0, 30.0, 18.0, 7.0, 12.0, 8.0, 10.0, 14.0, 7.0, 34.0];
    let ultima = fg.colonne.len() - 1;
    let r = fg.riga(vec![tx("NOTA SPESE / Expense report", Stile::Titolo)]);
    fg.unite.push(((r, 0), (r, 5)));
    fg.vuota();
    let cliente_luogo = if commessa.luogo.is_empty() { cliente.clone() } else { format!("{cliente} – {}", commessa.luogo) };
    let periodo = match t.ritorno {
        Some(r) => format!("{} – {}", t.partenza.formato_it(), r.formato_it()),
        None => format!("dal {}", t.partenza.formato_it()),
    };
    for (etichetta, valore) in [
        ("Commessa N° / Job No.", commessa.numero.clone()),
        ("Cliente / Customer", cliente_luogo),
        ("Paese / Country", nome_paese),
        ("Dipendente / Employee", tecnico.clone()),
        ("Periodo / Period", periodo),
        ("Stato commessa / Job status", stato_commessa_stampa(commessa.stato).to_string()),
        ("Data nota spese / Report date", oggi().formato_it()),
    ] {
        let r = fg.riga(vec![tx(etichetta, Stile::Etichetta), vuota(Stile::Normale), tx(valore, Stile::Grassetto)]);
        fg.unite.push(((r, 2), (r, ultima)));
    }
    fg.vuota();

    let testata = ["Data", "Esercente", "Categoria", "Pers.", "Importo", "Valuta", "Cambio", "Euro", "All.", "Note"];
    let mut celle_totali = Vec::new();
    let mut totali = [0i64; 2];
    let mut per_categoria: Vec<(String, i64)> = Vec::new();
    for (k, (pagamento, titolo, nota, nome_totale)) in [
        (
            Pagamento::FinanzePrivate,
            "Spese da rimborsare (finanze private: carta personale o contanti)",
            "Da rimborsare al dipendente",
            "Totale da rimborsare",
        ),
        (
            Pagamento::CartaAziendale,
            "Spese pagate con la carta aziendale",
            "Non si rimborsano: vanno al dipartimento fiscale",
            "Totale carta aziendale",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut riga = vec![tx(titolo, Stile::Sezione)];
        riga.resize(ultima, vuota(Stile::Normale));
        riga.push(tx(nota, Stile::Etichetta));
        fg.riga(riga);
        fg.riga(testata.iter().map(|h| tx(*h, Stile::Testata)).collect());
        let prima = fg.righe.len();
        for s in spese.iter().filter(|s| s.pagamento == pagamento) {
            let cent = s.euro_centesimi();
            totali[k] += cent;
            let cat = nome_cat(&s.categoria);
            match per_categoria.iter_mut().find(|(c, _)| *c == cat) {
                Some(v) => v.1 += cent,
                None => per_categoria.push((cat.clone(), cent)),
            }
            fg.riga(vec![
                xlsx::d(s.data, Stile::Data),
                tx(s.esercente.clone(), Stile::Cella),
                tx(cat, Stile::Cella),
                n(s.persone as f64, Stile::Intero),
                n(s.importo as f64 / 1000.0, Stile::Importo),
                tx(s.valuta.clone(), Stile::Cella),
                if s.valuta == "EUR" { vuota(Stile::Cella) } else { n(s.cambio, Stile::Cambio) },
                n(cent as f64 / 100.0, Stile::Euro),
                tx(numeri.get(&s.uuid).cloned().unwrap_or_default(), Stile::Cella),
                tx(s.note.clone(), Stile::Cella),
            ]);
        }
        let ultima_spesa = fg.righe.len();
        if ultima_spesa == prima {
            fg.riga(vec![tx("Nessuna spesa.", Stile::Etichetta)]);
        }
        let mut riga = vec![tx(nome_totale, Stile::Totale)];
        riga.resize(7, vuota(Stile::Totale));
        riga.push(if ultima_spesa > prima {
            f(format!("SUM(H{}:H{})", prima + 1, ultima_spesa), totali[k] as f64 / 100.0, Stile::TotaleEuro)
        } else {
            n(0.0, Stile::TotaleEuro)
        });
        riga.push(vuota(Stile::Totale));
        riga.push(vuota(Stile::Totale));
        let rt = fg.riga(riga);
        fg.unite.push(((rt, 0), (rt, 6)));
        celle_totali.push(xlsx::rif(rt, 7));
        fg.vuota();
    }

    // rimborsi chilometrici: si aggiungono al da rimborsare
    let km = righe_km(a, trasferta)?;
    let mut cella_km: Option<String> = None;
    if !km.is_empty() {
        let mut riga = vec![tx("Rimborsi chilometrici (auto propria, tariffe ACI)", Stile::Sezione)];
        riga.resize(ultima, vuota(Stile::Normale));
        riga.push(tx("Da rimborsare al dipendente", Stile::Etichetta));
        fg.riga(riga);
        fg.riga(
            ["Data", "Partenza", "Arrivo", "A/R", "Km", "Auto", "€/km", "Euro", "", "Motivo"]
                .iter()
                .map(|h| tx(*h, Stile::Testata))
                .collect(),
        );
        let prima = fg.righe.len();
        let mut subtotale = 0;
        for (p, auto, t) in &km {
            let cent = t.map(|x| x.3).unwrap_or(0);
            subtotale += cent;
            fg.riga(vec![
                xlsx::d(p.giorno, Stile::Data),
                tx(p.partenza.clone(), Stile::Cella),
                tx(p.arrivo.clone(), Stile::Cella),
                tx(if p.andata_ritorno { "sì" } else { "" }, Stile::Cella),
                n(p.km_totali() as f64, Stile::Intero),
                tx(auto.clone(), Stile::Cella),
                match t {
                    Some((_, v, _, _)) => n(*v as f64 / 10000.0, Stile::Cambio),
                    None => tx("manca tariffa", Stile::Cella),
                },
                n(cent as f64 / 100.0, Stile::Euro),
                vuota(Stile::Cella),
                tx(p.motivo.clone(), Stile::Cella),
            ]);
        }
        let ultima_riga = fg.righe.len();
        let mut riga = vec![tx("Totale rimborsi chilometrici", Stile::Totale)];
        riga.resize(7, vuota(Stile::Totale));
        riga.push(f(format!("SUM(H{}:H{})", prima + 1, ultima_riga), subtotale as f64 / 100.0, Stile::TotaleEuro));
        riga.push(vuota(Stile::Totale));
        riga.push(vuota(Stile::Totale));
        let rt = fg.riga(riga);
        fg.unite.push(((rt, 0), (rt, 6)));
        cella_km = Some(xlsx::rif(rt, 7));
        totali[0] += subtotale;
        per_categoria.push(("Rimborso chilometrico".to_string(), subtotale));
        fg.vuota();
    }
    // «da rimborsare» = spese private + chilometri
    let da_rimborsare = match &cella_km {
        Some(c) => format!("{}+{}", celle_totali[0], c),
        None => celle_totali[0].clone(),
    };

    fg.riga(vec![tx("Riepilogo / Summary", Stile::Sezione)]);
    let mut righe_cat: Vec<Vec<xlsx::Cella>> = per_categoria
        .iter()
        .map(|(c, cent)| {
            vec![
                tx(if c.is_empty() { "(senza categoria)".to_string() } else { c.clone() }, Stile::Normale),
                vuota(Stile::Normale),
                n(*cent as f64 / 100.0, Stile::EuroNormale),
            ]
        })
        .collect();
    let riepilogo = [
        ("Da rimborsare", f(da_rimborsare.clone(), totali[0] as f64 / 100.0, Stile::Euro), Stile::Sezione),
        ("Carta aziendale", f(celle_totali[1].clone(), totali[1] as f64 / 100.0, Stile::Euro), Stile::Grassetto),
        (
            "Totale spese",
            f(format!("{}+{}", da_rimborsare, celle_totali[1]), (totali[0] + totali[1]) as f64 / 100.0, Stile::Euro),
            Stile::Grassetto,
        ),
    ];
    let righe = righe_cat.len().max(riepilogo.len());
    righe_cat.resize(righe, vec![vuota(Stile::Normale); 3]);
    for (i, mut riga) in righe_cat.into_iter().enumerate() {
        riga.resize(4, vuota(Stile::Normale));
        if let Some((nome, valore, stile)) = riepilogo.get(i).cloned() {
            riga.push(tx(nome, stile));
            riga.resize(7, vuota(Stile::Normale));
            riga.push(valore);
        }
        let r = fg.riga(riga);
        fg.unite.push(((r, 0), (r, 1)));
    }
    fg.vuota();
    fg.riga(vec![tx(
        "Le foto dei giustificativi sono nel PDF della nota spese: la colonna «All.» ne riporta i numeri.",
        Stile::Etichetta,
    )]);
    fg.riga(vec![tx(
        format!("{} · creato il {}", crate::marchio::AZIENDA, oggi().formato_it()),
        Stile::Etichetta,
    )]);
    Ok(xlsx::scrivi(&[fg], &format!("Nota spese {} {}", commessa.numero, tecnico), &tecnico))
}

/// Nota spese della trasferta in PDF: le spese da rimborsare (finanze
/// private) e quelle con carta aziendale in due tabelle separate, con i
/// totali, il riepilogo per categoria e le firme.
pub fn nota_spese(a: &Archivio, trasferta: &str) -> Result<Vec<u8>, String> {
    use crate::db::StatoFile;
    use crate::immagine::Immagine;
    use crate::modelli::{formato_importo, Pagamento};
    let t = a.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
    let commessa = a
        .commesse(true)?
        .into_iter()
        .find(|c| c.uuid == t.commessa)
        .ok_or("commessa non trovata")?;
    let cliente = a.nome_voce(Elenco::Clienti, &commessa.cliente)?;
    let tecnico = a.nome_voce(Elenco::Persone, &t.persona)?;
    let categorie = a.voci(Elenco::Categorie)?;
    let valute = a.valute()?;
    let paesi = a.paesi()?;
    let nome_paese = paesi
        .iter()
        .find(|p| p.codice == t.paese)
        .map(|p| p.nome.clone())
        .unwrap_or_else(|| t.paese.clone());
    let spese = a.spese(trasferta)?;
    let decimali = |v: &str| valute.iter().find(|x| x.codice == v).map(|x| x.decimali).unwrap_or(2);
    let nome_cat = |u: &str| categorie.iter().find(|c| c.uuid == u).map(|c| c.nome.clone()).unwrap_or_default();

    let mut d = DocumentoPdf::a4(false);
    d.titolo = format!("Nota spese {} {}", commessa.numero, tecnico);
    let logo = d.aggiungi_immagine(crate::marchio::LOGO);
    let x0 = 12.0;
    let larghezza = 186.0;
    let colonne: [(&str, f32); 9] = [
        ("Data", 20.0),
        ("Esercente", 36.0),
        ("Categoria", 30.0),
        ("Pers.", 10.0),
        ("Importo", 24.0),
        ("Valuta", 13.0),
        ("Cambio", 17.0),
        ("Euro", 26.0),
        ("All.", 10.0),
    ];
    let (allegati, numeri) = numera_allegati(a, &spese)?;
    let mut y;

    // intestazione di ogni pagina
    let intestazione = |d: &mut DocumentoPdf, prima: bool| -> f32 {
        if let Some(id) = logo {
            let k = d.proporzioni(id);
            d.immagine(id, x0, 9.0, (11.0 * k).min(70.0), 11.0);
        }
        d.testo_destra(x0 + larghezza, 14.0, 18.0, true, BLU, "NOTA SPESE");
        d.testo_destra(x0 + larghezza, 19.5, 8.5, false, GRIGIO, "Expense report");
        if !prima {
            d.testo_destra(x0 + larghezza, 25.0, 9.0, true, Colore::NERO, &format!("Commessa {} ({}) · {} · nota spese del {}", commessa.numero, commessa.stato.nome().to_lowercase(), tecnico, oggi().formato_it()));
            return 32.0;
        }
        let yy = 26.0;
        let h = 12.0;
        let cliente_luogo = if commessa.luogo.is_empty() { cliente.clone() } else { format!("{cliente} – {}", commessa.luogo) };
        casella(d, x0, yy, 34.0, h, "Commessa N° / Job No.", &commessa.numero);
        casella(d, x0 + 34.0, yy, 76.0, h, "Cliente / Customer", &cliente_luogo);
        casella(d, x0 + 110.0, yy, 46.0, h, "Paese / Country", &nome_paese);
        casella(d, x0 + 156.0, yy, 30.0, h, "Data / Date", &oggi().formato_it());
        let periodo = match t.ritorno {
            Some(r) => format!("{} – {}", t.partenza.formato_it(), r.formato_it()),
            None => format!("dal {}", t.partenza.formato_it()),
        };
        casella(d, x0, yy + h, 70.0, h, "Dipendente / Employee", &tecnico);
        casella(d, x0 + 70.0, yy + h, 70.0, h, "Periodo / Period", &periodo);
        casella(d, x0 + 140.0, yy + h, 46.0, h, "Stato commessa / Job status", stato_commessa_stampa(commessa.stato));
        yy + 2.0 * h + 6.0
    };

    let mut totali_cat: Vec<(String, i64)> = Vec::new();
    let mut totale = [0i64; 2]; // [privato, aziendale]
    d.nuova_pagina();
    y = intestazione(&mut d, true);
    for (k, (pagamento, titolo, nota)) in [
        (Pagamento::FinanzePrivate, "Spese da rimborsare (finanze private: carta personale o contanti)", "Da rimborsare al dipendente"),
        (Pagamento::CartaAziendale, "Spese pagate con la carta aziendale", "Non si rimborsano: vanno al dipartimento fiscale"),
    ]
    .into_iter()
    .enumerate()
    {
        let righe: Vec<_> = spese.iter().filter(|s| s.pagamento == pagamento).collect();
        if y > 250.0 {
            d.nuova_pagina();
                y = intestazione(&mut d, false);
        }
        d.testo(x0, y + 4.0, 10.5, true, BLU, titolo);
        d.testo_destra(x0 + larghezza, y + 4.0, 7.5, false, GRIGIO, nota);
        y += 7.0;
        let testata = |d: &mut DocumentoPdf, y: f32| {
            d.rettangolo(x0, y, larghezza, 6.5, Some(BLU), None);
            let mut x = x0;
            for (i, (nome, w)) in colonne.iter().enumerate() {
                if i >= 3 {
                    d.testo_destra(x + w - 1.5, y + 4.6, 7.5, true, Colore::BIANCO, nome);
                } else {
                    d.testo(x + 1.5, y + 4.6, 7.5, true, Colore::BIANCO, nome);
                }
                x += w;
            }
        };
        testata(&mut d, y);
        y += 6.5;
        let mut subtotale = 0;
        if righe.is_empty() {
            d.testo(x0 + 1.5, y + 4.5, 8.0, false, GRIGIO, "Nessuna spesa.");
            y += 7.0;
        }
        for (n, s) in righe.iter().enumerate() {
            if y > 268.0 {
                d.nuova_pagina();
                        y = intestazione(&mut d, false);
                testata(&mut d, y);
                y += 6.5;
            }
            let h = 6.0;
            let fondo = (n % 2 == 1).then_some(RIGA_WEEKEND);
            d.rettangolo(x0, y, larghezza, h, fondo, Some((BORDO, 0.1)));
            let cent = s.euro_centesimi();
            subtotale += cent;
            let cat = nome_cat(&s.categoria);
            match totali_cat.iter_mut().find(|(c, _)| *c == cat) {
                Some(v) => v.1 += cent,
                None => totali_cat.push((cat.clone(), cent)),
            }
            let celle = [
                s.data.formato_it(),
                d.adatta(&s.esercente, colonne[1].1 - 3.0, 8.0, false),
                d.adatta(&cat, colonne[2].1 - 3.0, 8.0, false),
                s.persone.to_string(),
                formato_importo(s.importo, decimali(&s.valuta)),
                s.valuta.clone(),
                if s.valuta == "EUR" { String::new() } else { format!("{:.4}", s.cambio).replace('.', ",") },
                euro(cent),
                d.adatta(numeri.get(&s.uuid).map(String::as_str).unwrap_or(""), colonne[8].1 - 2.0, 7.0, false),
            ];
            let mut x = x0;
            for (i, (testo, (_, w))) in celle.iter().zip(colonne.iter()).enumerate() {
                if i >= 3 {
                    d.testo_destra(x + w - 1.5, y + 4.2, 8.0, i == 7, Colore::NERO, testo);
                } else {
                    d.testo(x + 1.5, y + 4.2, 8.0, false, Colore::NERO, testo);
                }
                x += w;
            }
            y += h;
        }
        d.rettangolo(x0, y, larghezza, 7.0, Some(RIGA_TOTALE), Some((BORDO, 0.1)));
        d.testo(x0 + 1.5, y + 4.8, 8.5, true, BLU, if k == 0 { "Totale da rimborsare" } else { "Totale carta aziendale" });
        d.testo_destra(x0 + larghezza - 1.5, y + 4.8, 9.0, true, Colore::NERO, &euro(subtotale));
        totale[k] = subtotale;
        y += 13.0;
    }

    // rimborsi chilometrici (auto propria): si aggiungono al da rimborsare
    let km = righe_km(a, trasferta)?;
    if !km.is_empty() {
        if y > 240.0 {
            d.nuova_pagina();
            y = intestazione(&mut d, false);
        }
        d.testo(x0, y + 4.0, 10.5, true, BLU, "Rimborsi chilometrici (auto propria, tariffe ACI)");
        d.testo_destra(x0 + larghezza, y + 4.0, 7.5, false, GRIGIO, "Da rimborsare al dipendente");
        y += 7.0;
        let col: [(&str, f32); 7] =
            [("Data", 20.0), ("Percorso / motivo", 72.0), ("A/R", 10.0), ("Km", 14.0), ("Auto", 40.0), ("€/km", 14.0), ("Euro", 16.0)];
        let testata_km = |d: &mut DocumentoPdf, y: f32| {
            d.rettangolo(x0, y, larghezza, 6.5, Some(BLU), None);
            let mut x = x0;
            for (i, (nome, w)) in col.iter().enumerate() {
                if i == 3 || i >= 5 {
                    d.testo_destra(x + w - 1.5, y + 4.6, 7.5, true, Colore::BIANCO, nome);
                } else {
                    d.testo(x + 1.5, y + 4.6, 7.5, true, Colore::BIANCO, nome);
                }
                x += w;
            }
        };
        testata_km(&mut d, y);
        y += 6.5;
        let mut subtotale = 0;
        let mut note_anno: Vec<i32> = Vec::new();
        for (n, (p, auto, t)) in km.iter().enumerate() {
            if y > 268.0 {
                d.nuova_pagina();
                y = intestazione(&mut d, false);
                testata_km(&mut d, y);
                y += 6.5;
            }
            let h = 6.0;
            let fondo = (n % 2 == 1).then_some(RIGA_WEEKEND);
            d.rettangolo(x0, y, larghezza, h, fondo, Some((BORDO, 0.1)));
            let mut percorso = format!("{} - {}", p.partenza, p.arrivo);
            if !p.motivo.is_empty() {
                percorso.push_str(&format!(" · {}", p.motivo));
            }
            let (tariffa, importo) = match t {
                Some((anno, v, altro, cent)) => {
                    subtotale += cent;
                    if *altro && !note_anno.contains(anno) {
                        note_anno.push(*anno);
                    }
                    (format!("{}{}", euro_km(*v), if *altro { "*" } else { "" }), euro(*cent))
                }
                None => ("—".to_string(), "manca tariffa".to_string()),
            };
            let celle = [
                p.giorno.formato_it(),
                d.adatta(&percorso, col[1].1 - 3.0, 8.0, false),
                if p.andata_ritorno { "sì".to_string() } else { String::new() },
                p.km_totali().to_string(),
                d.adatta(auto, col[4].1 - 3.0, 7.5, false),
                tariffa,
                importo,
            ];
            let mut x = x0;
            for (i, (testo, (_, w))) in celle.iter().zip(col.iter()).enumerate() {
                let colore = if t.is_none() && i == 6 { ROSSO } else { Colore::NERO };
                if i == 3 || i >= 5 {
                    d.testo_destra(x + w - 1.5, y + 4.2, 8.0, i == 6, colore, testo);
                } else {
                    d.testo(x + 1.5, y + 4.2, 8.0, false, colore, testo);
                }
                x += w;
            }
            y += h;
        }
        d.rettangolo(x0, y, larghezza, 7.0, Some(RIGA_TOTALE), Some((BORDO, 0.1)));
        let km_tot: u32 = km.iter().map(|(p, _, _)| p.km_totali()).sum();
        d.testo(x0 + 1.5, y + 4.8, 8.5, true, BLU, &format!("Totale rimborsi chilometrici ({km_tot} km)"));
        d.testo_destra(x0 + larghezza - 1.5, y + 4.8, 9.0, true, Colore::NERO, &euro(subtotale));
        y += 7.0;
        for anno in &note_anno {
            d.testo(x0, y + 4.0, 7.0, false, GRIGIO, &format!("* manca la tabella ACI dell'anno del viaggio: usata la tariffa {anno}"));
            y += 4.0;
        }
        totale[0] += subtotale;
        totali_cat.push(("Rimborso chilometrico".to_string(), subtotale));
        y += 6.0;
    }

    // riepilogo
    if y > 230.0 {
        d.nuova_pagina();
        y = intestazione(&mut d, false);
    }
    d.testo(x0, y + 4.0, 10.5, true, BLU, "Riepilogo / Summary");
    y += 8.0;
    let mut yc = y;
    for (cat, cent) in &totali_cat {
        let nome = if cat.is_empty() { "(senza categoria)" } else { cat.as_str() };
        d.testo(x0, yc, 8.5, false, Colore::NERO, nome);
        d.testo_destra(x0 + 80.0, yc, 8.5, false, Colore::NERO, &euro(*cent));
        yc += 4.6;
    }
    let xr = x0 + 100.0;
    for (i, (nome, v, grassetto)) in [
        ("Da rimborsare", totale[0], true),
        ("Carta aziendale", totale[1], false),
        ("Totale spese", totale[0] + totale[1], false),
    ]
    .iter()
    .enumerate()
    {
        let yy = y + i as f32 * 6.0;
        d.testo(xr, yy, 10.0, *grassetto, if *grassetto { BLU } else { Colore::NERO }, nome);
        d.testo_destra(x0 + larghezza, yy, 10.0, true, Colore::NERO, &euro(*v));
    }
    let _ = yc; // niente firme: la nota spese non le richiede

    // pagine dei giustificativi: due per pagina, affiancati
    if !allegati.is_empty() {
        let w = (larghezza - 6.0) / 2.0;
        for coppia in allegati.chunks(2) {
            d.nuova_pagina();
            let y0 = intestazione(&mut d, false);
            d.testo(x0, y0 + 2.0, 10.5, true, BLU, "Giustificativi / Receipts");
            for (j, (k, sp, g)) in coppia.iter().enumerate() {
                let x = x0 + j as f32 * (w + 6.0);
                let y = y0 + 6.0;
                let didascalia = format!(
                    "{k}. {} · {} {}",
                    sp.data.formato_it(),
                    formato_importo(sp.importo, decimali(&sp.valuta)),
                    sp.valuta
                );
                d.testo(x, y + 4.0, 8.5, true, Colore::NERO, &didascalia);
                let sotto = format!("{} · {}", g.tipo.nome(), sp.esercente);
                let sotto = d.adatta(&sotto, w, 7.5, false);
                d.testo(x, y + 8.0, 7.5, false, GRIGIO, &sotto);
                let (yi, hi) = (y + 11.0, 272.0 - (y + 11.0));
                d.rettangolo(x, yi, w, hi, None, Some((BORDO, 0.2)));
                let (stato, dati) = a.leggi_giustificativo(g);
                let disegnata = dati.and_then(|dati| {
                    // copia leggera girata; se la foto non si decodifica si mette l'originale
                    match Immagine::copia_leggera(&dati, g.rotazione, 1600, 80) {
                        Some(j) => d.aggiungi_immagine(&j).map(|id| d.immagine(id, x + 1.0, yi + 1.0, w - 2.0, hi - 2.0)),
                        None => d
                            .aggiungi_immagine(&dati)
                            .map(|id| d.immagine_ruotata(id, x + 1.0, yi + 1.0, w - 2.0, hi - 2.0, g.rotazione)),
                    }
                });
                if disegnata.is_none() {
                    d.testo(x + 3.0, yi + 8.0, 8.5, false, ROSSO, "Foto non disponibile");
                }
                match stato {
                    StatoFile::Modificato => {
                        d.testo(x, yi + hi + 4.0, 7.0, true, ROSSO, "ATTENZIONE: il file è cambiato dopo l'allegato")
                    }
                    StatoFile::Mancante => d.testo(x, yi + hi + 4.0, 7.0, true, ROSSO, "ATTENZIONE: file mancante"),
                    StatoFile::Integro => d.testo(
                        x,
                        yi + hi + 4.0,
                        6.0,
                        false,
                        GRIGIO,
                        &format!("SHA-256 {}", g.impronta.get(..16).unwrap_or(&g.impronta)),
                    ),
                }
            }
        }
    }

    let pagine = d.numero_pagine();
    for i in 0..pagine {
        d.vai_a_pagina(i);
        d.testo(
            x0,
            290.0,
            6.5,
            false,
            GRIGIO,
            &format!("{} · stampato il {} · importi in euro al cambio indicato", crate::marchio::AZIENDA, oggi().formato_it()),
        );
        d.testo_destra(x0 + larghezza, 290.0, 6.5, false, GRIGIO, &format!("pagina {} / {pagine}", i + 1));
    }
    Ok(d.to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelli::*;

    #[test]
    fn settimane() {
        assert_eq!(settimana_iso(Data::new(2026, 10, 5).unwrap()), (2026, 41));
        assert_eq!(settimana_iso(Data::new(2026, 1, 1).unwrap()), (2026, 1));
        assert_eq!(settimana_iso(Data::new(2027, 1, 1).unwrap()), (2026, 53));
        assert_eq!(lunedi(Data::new(2026, 10, 11).unwrap()), Data::new(2026, 10, 5).unwrap());
    }

    /// La settimana 41 della commessa 23018 in PDF (con NOTESPESE_PDF=1 si
    /// scrive in /tmp/daily_report.pdf per guardarla).
    #[test]
    fn daily_report_settimana_41() {
        let a = Archivio::memoria().unwrap();
        let mut cliente = Voce { nome: "Shottonmill".into(), ..Default::default() };
        a.salva_voce(Elenco::Clienti, &mut cliente).unwrap();
        let mut tecnico = Voce { nome: "Angelo Mandaglio".into(), ..Default::default() };
        a.salva_voce(Elenco::Persone, &mut tecnico).unwrap();
        let natura = a.voci(Elenco::NatureIntervento).unwrap()[4].uuid.clone();
        let mut c = Commessa {
            numero: "23018".into(),
            cliente: cliente.uuid.clone(),
            luogo: "Haslemere".into(),
            paese: "GB".into(),
            ..Default::default()
        };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, &tecnico.uuid, Data::new(2026, 10, 5).unwrap(), "GB");
        // ritorno segnato lunedì 12: la settimana dopo è vuota e non va stampata
        t.ritorno = Data::new(2026, 10, 12);
        t.natura = natura;
        t.lavori_svolti = "Supervision of mechanical and electrical installation, start-up & commissioning".into();
        a.salva_trasferta(&mut t).unwrap();
        let blocco = |g: Data, tipo, i: u32, si: i32, f: u32, sf: i32| BloccoOrario {
            uuid: String::new(),
            trasferta: t.uuid.clone(),
            giorno: g,
            tipo,
            data_inizio: g,
            inizio: i,
            scarto_inizio: si,
            data_fine: g,
            fine: f,
            scarto_fine: sf,
            km: 0,
            mezzo: String::new(),
            note: String::new(),
        };
        for k in 0..5 {
            let g = Data::new(2026, 10, 5 + k).unwrap();
            let fine = if k == 0 { 19 * 60 } else { 18 * 60 };
            let mut righe = vec![
                blocco(g, TipoBlocco::Lavoro, 7 * 60, 60, 12 * 60 + 30, 60),
                blocco(g, TipoBlocco::Lavoro, 13 * 60, 60, fine, 60),
            ];
            a.salva_giornata(&t.uuid, g, &mut righe).unwrap();
        }
        let sab = Data::new(2026, 10, 10).unwrap();
        let mut rientro = vec![blocco(sab, TipoBlocco::ViaggioRitorno, 7 * 60, 60, 17 * 60 + 30, 120)];
        a.salva_giornata(&t.uuid, sab, &mut rientro).unwrap();

        for (k, l) in [
            "Arrivo in stabilimento, riunione di sicurezza. Verifica dei quadri elettrici della linea 2.",
            "Messa in servizio inverter nastri 1-6.\nProve a vuoto e taratura dei finecorsa.",
            "Prove PLC con il personale del cliente: sequenza di avvio, arresti di emergenza, ripristini. Modifica del programma per la gestione dei pallet incompleti richiesta dal responsabile di produzione.",
            "",
            "Collaudo della linea con prodotto. Formazione degli operatori.",
        ]
        .iter()
        .enumerate()
        {
            a.salva_lavoro_giorno(&t.uuid, Data::new(2026, 10, 5 + k as u32).unwrap(), l).unwrap();
        }
        let pdf = daily_report(&a, &t.uuid).unwrap();
        let cliente_pdf = daily_report_cliente(&a, &t.uuid).unwrap();
        assert!(cliente_pdf.starts_with(b"%PDF"));
        assert_eq!(nome_file_daily_report_cliente(&a, &t.uuid), "Sett_41_2026_Daily report cliente_23018.pdf");
        if std::env::var("NOTESPESE_PDF").is_ok() {
            std::fs::write("/tmp/daily_report_cliente.pdf", &cliente_pdf).unwrap();
        }
        assert!(pdf.starts_with(b"%PDF"));
        assert!(pdf.len() > 5000);
        let pagine = String::from_utf8_lossy(&pdf).matches("/Type /Page ").count()
            + String::from_utf8_lossy(&pdf).matches("/Type /Page>").count();
        assert_eq!(pagine, 1, "una sola pagina: la settimana del 12/10 è vuota");
        assert_eq!(nome_file_daily_report(&a, &t.uuid), "Sett_41_2026_Daily report_23018.pdf");
        if std::env::var("NOTESPESE_PDF").is_ok() {
            std::fs::write("/tmp/daily_report.pdf", &pdf).unwrap();
        }

        // nota spese della stessa trasferta
        let cat = a.voci(Elenco::Categorie).unwrap();
        let cat = |n: &str| cat.iter().find(|c| c.nome == n).unwrap().uuid.clone();
        let mut spese_salvate = Vec::new();
        for (g, esercente, c, imp, val, cambio, pag, pers) in [
            (5, "CSG Foods Ltd", "Pranzo", 3_500, "GBP", 1.1829, Pagamento::CartaAziendale, 1),
            (6, "The Swan Inn", "Cena", 86_400, "GBP", 1.1833, Pagamento::FinanzePrivate, 3),
            (7, "Boots", "Farmacia", 12_990, "GBP", 1.1833, Pagamento::FinanzePrivate, 1),
            (9, "Hilton Hotels", "Alloggio", 200_000, "GBP", 1.1833, Pagamento::CartaAziendale, 1),
            (10, "easyJet", "Volo", 4_500, "EUR", 1.0, Pagamento::CartaAziendale, 1),
        ] {
            let mut sp = Spesa::nuova(&t.uuid, Data::new(2026, 10, g).unwrap());
            sp.esercente = esercente.into();
            sp.categoria = cat(c);
            sp.importo = imp;
            sp.valuta = val.into();
            sp.cambio = cambio;
            sp.pagamento = pag;
            sp.persone = pers;
            a.salva_spesa(&mut sp).unwrap();
            spese_salvate.push(sp);
        }
        // scontrini finti: bianchi con righe nere e un angolo rosso in alto a sinistra
        let scontrino = |w: u32, h: u32, seme: u32| {
            let mut rgba = Vec::new();
            for y in 0..h {
                for x in 0..w {
                    let rosso = x < w / 5 && y < h / 10;
                    let riga = (y / 12) % 3 == 0 && x > 20 && x < w - 20 - (y * seme) % 60;
                    rgba.extend_from_slice(&match (rosso, riga) {
                        (true, _) => [220, 30, 30, 255],
                        (_, true) => [20, 20, 20, 255],
                        _ => [250, 250, 245, 255],
                    });
                }
            }
            crate::immagine::Immagine { larghezza: w, altezza: h, rgba }.png()
        };
        let cena = &spese_salvate[1];
        a.allega(&cena.uuid, &scontrino(300, 800, 3), "cena.png", TipoGiustificativo::ScontrinoFiscale).unwrap();
        let mut pos = a.allega(&cena.uuid, &scontrino(300, 420, 7), "pos.png", TipoGiustificativo::RicevutaCarta).unwrap();
        // foto scattata di traverso: si gira di un quarto
        let mut storta = a.allega(&spese_salvate[2].uuid, &scontrino(800, 300, 5), "boots.png", TipoGiustificativo::ScontrinoFiscale).unwrap();
        storta.rotazione = 1;
        a.salva_giustificativo(&mut storta).unwrap();
        let mut no = a.allega(&spese_salvate[3].uuid, &scontrino(200, 200, 2), "hotel.png", TipoGiustificativo::Fattura).unwrap();
        no.da_inviare = false;
        a.salva_giustificativo(&mut no).unwrap();
        pos.tipo = TipoGiustificativo::RicevutaCarta;
        a.salva_giustificativo(&mut pos).unwrap();
        // auto propria: un percorso con la tariffa ACI e uno con quella dell'anno prima
        let mut auto = crate::modelli::Veicolo { descrizione: "SKODA KAMIQ 1.0 TSI 95CV".into(), ..Default::default() };
        a.salva_veicolo(&mut auto).unwrap();
        a.salva_tariffa(&crate::modelli::TariffaKm { veicolo: auto.uuid.clone(), anno: 2025, euro_km_10000: 4637, fonte: "aci".into() }).unwrap();
        let mut p = crate::modelli::Percorso::nuovo(&t.uuid, Data::new(2026, 10, 5).unwrap());
        p.partenza = "Brescia, sede".into();
        p.arrivo = "Aeroporto di Bergamo".into();
        p.km = 54;
        p.andata_ritorno = true;
        p.veicolo = auto.uuid.clone();
        p.motivo = "parcheggio auto per il volo".into();
        a.salva_percorso(&mut p).unwrap();
        let ns = nota_spese(&a, &t.uuid).unwrap();
        let xl = nota_spese_excel(&a, &t.uuid).unwrap();
        assert!(xl.starts_with(b"PK"));
        if std::env::var("NOTESPESE_PDF").is_ok() {
            std::fs::write("/tmp/nota_spese.xlsx", &xl).unwrap();
        }
        let _ = std::fs::remove_dir_all(&a.cartella);
        assert!(ns.starts_with(b"%PDF"));
        assert_eq!(nome_file_nota_spese(&a, &t.uuid), "Sett_41_2026_Nota spese_23018.pdf");
        if std::env::var("NOTESPESE_PDF").is_ok() {
            std::fs::write("/tmp/nota_spese.pdf", &ns).unwrap();
        }
    }
}
