//! Classe [`PaginaFoglioOre`]: viaggi e blocchi di lavoro della trasferta
//! scelta, e le ore calcolate giorno per giorno.
//!
//! Si compila **un giorno intero** (per esempio due blocchi di lavoro e un
//! viaggio) e poi si salva. Si possono copiare le righe dal giorno prima o
//! da un altro giorno (come in PERES). Si segnano solo inizio e fine in ora
//! locale; il fuso lo ricava l'app dal paese di partenza e di arrivo.

use eframe::egui::{self, RichText};
use notespese_core::data::{formato_ora, formato_ore_minuti, oggi, parse_ora, Data};
use notespese_core::db::Archivio;
use notespese_core::fuso::{formato_scarto, Fuso};
use notespese_core::modelli::*;
use notespese_core::ore::{calcola_giorno, Ore, TipoBlocco};

use super::{finestra_conferma, scegli_trasferta, Conferma};
use crate::ui::tendina::{self, NuovaVoce, NuovoCodice, TipoCodice};
use crate::ui::{
    campo_data, salva_e_apri_pdf, sezione, titolo, titolo_sezione, Divisore, Icona, Icone,
    PulsanteModifica, Stato, Tabella, Tema,
};

/// Altezza della parte «Giorni segnati» (si regola con la barra sotto).
const GIORNI: Divisore = Divisore::new("foglio_ore.giorni", 340.0, 100.0);

/// Una riga del giorno in modifica (orari come testo).
#[derive(Clone)]
struct Riga {
    b: BloccoOrario,
    inizio: String,
    fine: String,
    giorno_dopo: bool,
    paese_inizio: String,
    paese_fine: String,
}

/// Il giorno in modifica, con tutte le sue righe.
struct EditorGiorno {
    giorno: String,
    /// Giorno di partenza se si modifica un giorno già salvato.
    originale: Option<Data>,
    righe: Vec<Riga>,
    /// Lavoro svolto quel giorno (va nel daily report per il cliente).
    lavoro: String,
}

#[derive(Default)]
pub struct PaginaFoglioOre {
    anche_chiuse: bool,
    editor: Option<EditorGiorno>,
    nuova_voce: NuovaVoce,
    nuovo_codice: NuovoCodice,
    /// Riga a cui va il mezzo aggiunto con il +.
    riga_mezzo: usize,
    conferma: Option<Conferma>,
    /// Giorno da cancellare (trasferta, giorno), con la conferma.
    da_cancellare: Option<(String, Data)>,
}

/// Il paese il cui fuso, quel giorno a quell'ora, dà lo scarto salvato
/// (prima quello della trasferta, poi l'Italia).
fn paese_da_scarto(paesi: &[Paese], d: Data, minuti: u32, scarto: i32, trasferta: &str) -> String {
    for c in [trasferta, "IT"] {
        if let Some(p) = paesi.iter().find(|p| p.codice == c) {
            if p.fuso.scarto(d, minuti) == scarto {
                return p.codice.clone();
            }
        }
    }
    paesi
        .iter()
        .find(|p| p.fuso.scarto(d, minuti) == scarto)
        .map(|p| p.codice.clone())
        .unwrap_or_else(|| trasferta.to_string())
}

/// Ore come sul foglio (`11 ore 30'`), vuoto se zero.
fn h(m: u32) -> String {
    if m == 0 {
        String::new()
    } else {
        formato_ore_minuti(m as i64)
    }
}

/// Intestazioni corte delle voci (stesso ordine di [`Ore::voci`]).
const VOCI: [&str; 11] = [
    "Ord. lavoro",
    "Viaggio entro 8 h",
    "Viaggio oltre 8 h",
    "Str. prime 2 h",
    "Str. successive",
    "Str. notturno",
    "Sabato prime 2 h",
    "Sabato successive",
    "Viaggio sabato",
    "Festivo lavoro",
    "Festivo viaggio",
];

/// Riassunto in una riga delle voci non vuote.
fn riassunto(o: &Ore) -> String {
    let mut v: Vec<String> = o
        .voci()
        .iter()
        .zip(VOCI)
        .filter(|((_, m), _)| *m > 0)
        .map(|((_, m), nome)| format!("{nome}: {}", formato_ore_minuti(*m as i64)))
        .collect();
    v.push(format!("Totale: {}", formato_ore_minuti(o.totale() as i64)));
    v.join("  ·  ")
}

fn riga_nuova(tr: &Trasferta, giorno: Data, tipo: TipoBlocco, paese: &str) -> Riga {
    let (pi, pf) = match tipo {
        TipoBlocco::ViaggioAndata => ("IT".to_string(), tr.paese.clone()),
        TipoBlocco::ViaggioRitorno => (tr.paese.clone(), "IT".to_string()),
        _ => (paese.to_string(), paese.to_string()),
    };
    Riga {
        b: BloccoOrario {
            uuid: String::new(),
            trasferta: tr.uuid.clone(),
            giorno,
            tipo,
            data_inizio: giorno,
            inizio: 0,
            scarto_inizio: 60,
            data_fine: giorno,
            fine: 0,
            scarto_fine: 60,
            km: 0,
            mezzo: String::new(),
            note: String::new(),
        },
        inizio: String::new(),
        fine: String::new(),
        giorno_dopo: false,
        paese_inizio: pi,
        paese_fine: pf,
    }
}

fn riga_da(b: &BloccoOrario, paesi: &[Paese], tr: &Trasferta) -> Riga {
    Riga {
        inizio: formato_ora(b.inizio),
        fine: formato_ora(b.fine),
        giorno_dopo: b.data_fine > b.data_inizio,
        paese_inizio: paese_da_scarto(paesi, b.data_inizio, b.inizio, b.scarto_inizio, &tr.paese),
        paese_fine: paese_da_scarto(paesi, b.data_fine, b.fine, b.scarto_fine, &tr.paese),
        b: b.clone(),
    }
}

/// Dalla riga scritta al blocco da salvare (orari letti, fusi calcolati).
fn costruisci(paesi: &[Paese], giorno: Data, r: &Riga, n: usize) -> Result<BloccoOrario, String> {
    let i = parse_ora(&r.inizio).ok_or(format!("riga {n}: ora di inizio non valida (hh:mm)"))?;
    let f = parse_ora(&r.fine).ok_or(format!("riga {n}: ora di fine non valida (hh:mm)"))?;
    let fuso = |c: &str| {
        paesi
            .iter()
            .find(|p| p.codice == c)
            .map(|p| p.fuso)
            .unwrap_or(Fuso::ITALIA)
    };
    let fine_data = if r.giorno_dopo {
        giorno.piu_giorni(1)
    } else {
        giorno
    };
    let mut b = r.b.clone();
    b.giorno = giorno;
    b.data_inizio = giorno;
    b.inizio = i;
    b.scarto_inizio = fuso(&r.paese_inizio).scarto(giorno, i);
    b.data_fine = fine_data;
    b.fine = f;
    b.scarto_fine = fuso(if r.b.tipo.e_viaggio() {
        &r.paese_fine
    } else {
        &r.paese_inizio
    })
    .scarto(fine_data, f);
    Ok(b)
}

impl PaginaFoglioOre {
    fn apri_giorno(
        &mut self,
        a: &Archivio,
        g: Data,
        blocchi: &[BloccoOrario],
        paesi: &[Paese],
        tr: &Trasferta,
    ) {
        self.editor = Some(EditorGiorno {
            lavoro: a.lavoro_giorno(&tr.uuid, g).unwrap_or_default(),
            giorno: g.formato_it(),
            originale: Some(g),
            righe: blocchi
                .iter()
                .filter(|b| b.giorno == g)
                .map(|b| riga_da(b, paesi, tr))
                .collect(),
        });
    }

    pub fn mostra(
        &mut self,
        ui: &mut egui::Ui,
        a: &Archivio,
        icone: &Icone,
        stato: &mut Stato,
        trasferta: &mut String,
    ) {
        titolo(ui, icone, Icona::Orologio, "Foglio ore");
        let Some(tr) = scegli_trasferta(ui, a, trasferta, &mut self.anche_chiuse) else {
            self.editor = None;
            return;
        };
        if self
            .editor
            .as_ref()
            .and_then(|e| e.righe.first())
            .is_some_and(|r| r.b.trasferta != tr.uuid)
        {
            self.editor = None;
        }
        let blocchi = a.blocchi(&tr.uuid).unwrap_or_default();
        let ore = a.ore_trasferta(&tr.uuid).unwrap_or_default();
        let cal = a.calendario().unwrap_or_default();
        let mezzi = a.voci(Elenco::Mezzi).unwrap_or_default();
        let paesi = a.paesi().unwrap_or_default();
        let elenco_paesi: Vec<(String, String)> = paesi
            .iter()
            .map(|p| (p.codice.clone(), p.nome.clone()))
            .collect();
        let mut giorni: Vec<Data> = blocchi.iter().map(|b| b.giorno).collect();
        giorni.dedup();
        let lavori = a.lavori_giorni(&tr.uuid).unwrap_or_default();

        if self.editor.is_none() {
            ui.horizontal(|ui| {
                if icone
                    .pulsante(ui, Icona::Stampante, "Stampa daily report (PDF)", !blocchi.is_empty())
                    .clicked()
                {
                    let nome = notespese_core::documenti::nome_file_daily_report(a, &tr.uuid);
                    salva_e_apri_pdf(stato, &nome, || notespese_core::documenti::daily_report(a, &tr.uuid));
                }
                if icone
                    .pulsante(ui, Icona::Stampante, "Stampa per il cliente (PDF)", !blocchi.is_empty())
                    .on_hover_text("Orari e lavoro svolto giorno per giorno, da far firmare al cliente:\nsenza ore calcolate, straordinari, totali e km")
                    .clicked()
                {
                    let nome = notespese_core::documenti::nome_file_daily_report_cliente(a, &tr.uuid);
                    salva_e_apri_pdf(stato, &nome, || notespese_core::documenti::daily_report_cliente(a, &tr.uuid));
                }
                if icone.pulsante(ui, Icona::Aggiungi, "Nuovo giorno", true).clicked() {
                    let g = oggi();
                    let tipo = if blocchi.is_empty() { TipoBlocco::ViaggioAndata } else { TipoBlocco::Lavoro };
                    self.editor = Some(EditorGiorno {
                        giorno: g.formato_it(),
                        originale: None,
                        righe: vec![riga_nuova(&tr, g, tipo, &tr.paese)],
                        lavoro: String::new(),
                    });
                }
                ui.label(
                    RichText::new("La penna accanto a un giorno lo apre per modificarlo. Orari in ora locale: il fuso lo calcola l'app.")
                        .small()
                        .weak(),
                );
            });
        } else {
            self.editor_giorno(
                ui,
                a,
                icone,
                stato,
                &tr,
                &giorni,
                &blocchi,
                &paesi,
                &elenco_paesi,
                &mezzi,
            );
        }
        ui.add_space(10.0);
        let altezza_giorni = GIORNI.altezza(ui, a);
        let apri = sezione(
            ui,
            |ui| titolo_sezione(ui, "Giorni segnati"),
            |ui| {
                // ---- giorni salvati ----
                let t = Tabella::new(&[
                    ("Tipo", 130.0),
                    ("Inizio", 120.0),
                    ("Fine", 140.0),
                    ("Durata", 90.0),
                    ("Km", 50.0),
                    ("Mezzo", 130.0),
                    ("Note", 200.0),
                ]);
                let aperto = self.editor.as_ref().and_then(|e| e.originale);
                let mut apri: Option<Data> = None;
                egui::ScrollArea::vertical()
            .id_salt("righe_foglio_ore")
            .max_height(altezza_giorni)
            .min_scrolled_height(altezza_giorni)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // dal giorno più recente in alto
                for g in giorni.iter().rev() {
                    ui.add_space(10.0);
                    let tipo = cal.tipo(*g);
                    let festa = cal.festivita(*g).map(|f| format!(" – {f}")).unwrap_or_default();
                    let totale = ore
                        .iter()
                        .find(|(d, _)| d == g)
                        .and_then(|(_, r)| r.as_ref().ok())
                        .map(|o| formato_ore_minuti(o.totale() as i64))
                        .unwrap_or_default();
                    ui.horizontal(|ui| {
                        if PulsanteModifica::mostra(ui, icone, "il giorno") {
                            apri = Some(*g);
                        }
                        // il giorno in grassetto e più grande: si distingue dagli altri
                        ui.label(
                            RichText::new(format!("{} {}", g.settimana().nome(), g.formato_it()))
                                .font(crate::ui::grassetto(17.0))
                                .color(Tema::BLU),
                        );
                        ui.label(
                            RichText::new(format!("· {}{festa} · {totale}", tipo.nome()))
                                .size(15.0)
                                .color(Tema::BLU),
                        );
                    });
                    if let Some(l) = lavori.get(g) {
                        ui.label(RichText::new(format!("Lavoro svolto: {}", l.replace('\n', " · "))).italics());
                    }
                    t.intestazione(ui);
                    for (k, b) in blocchi.iter().filter(|b| b.giorno == *g).enumerate() {
                        let sfondo = (aperto == Some(*g)).then_some(Tema::RIGA_SCELTA);
                        t.riga(ui, k, sfondo, |ui| {
                            Tabella::testo(ui, t.w(0), b.tipo.nome());
                            Tabella::testo(
                                ui,
                                t.w(1),
                                &format!("{} ({})", formato_ora(b.inizio), formato_scarto(b.scarto_inizio)),
                            );
                            let dopo = if b.data_fine > b.data_inizio { " +1 g" } else { "" };
                            Tabella::testo(
                                ui,
                                t.w(2),
                                &format!("{}{dopo} ({})", formato_ora(b.fine), formato_scarto(b.scarto_fine)),
                            );
                            Tabella::testo(ui, t.w(3), &formato_ore_minuti(b.blocco().durata()));
                            Tabella::testo(ui, t.w(4), &if b.km > 0 { b.km.to_string() } else { String::new() });
                            let mezzo = mezzi
                                .iter()
                                .find(|v| v.uuid == b.mezzo)
                                .map(|v| v.nome.clone())
                                .unwrap_or_default();
                            Tabella::testo(ui, t.w(5), &mezzo);
                            Tabella::testo(ui, t.w(6), &b.note);
                        });
                    }
                }
                if blocchi.is_empty() {
                    ui.label(RichText::new("Nessun giorno: premi «Nuovo giorno» (la prima riga è il viaggio di andata).").weak());
                }
            });
                apri
            },
        );
        // la barra fra le due parti: trascinando si dà più spazio ai giorni
        GIORNI.maniglia(ui, a);
        if let Some(g) = apri {
            self.apri_giorno(a, g, &blocchi, &paesi, &tr);
        }

        // ---- ore calcolate ----
        sezione(
            ui,
            |ui| titolo_sezione(ui, "Ore calcolate"),
            |ui| {
                let mut colonne: Vec<(&str, f32)> = vec![("Giorno", 150.0), ("Tipo", 70.0)];
                colonne.extend(VOCI.iter().map(|v| (*v, 105.0)));
                colonne.push(("Totale", 95.0));
                let t = Tabella::new(&colonne);
                let mut totale = Ore::default();
                egui::ScrollArea::horizontal()
                    .id_salt("ore_calcolate")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        t.intestazione(ui);
                        for (k, (g, r)) in ore.iter().enumerate() {
                            t.riga(ui, k, None, |ui| {
                                Tabella::testo(
                                    ui,
                                    t.w(0),
                                    &format!("{} {}", g.settimana().nome(), g.formato_it()),
                                );
                                Tabella::testo(ui, t.w(1), cal.tipo(*g).nome());
                                match r {
                                    Ok(o) => {
                                        for (i, (_, m)) in o.voci().iter().enumerate() {
                                            Tabella::testo(ui, t.w(2 + i), &h(*m));
                                        }
                                        Tabella::cella(ui, t.w(13), |ui| {
                                            ui.label(
                                                RichText::new(
                                                    formato_ore_minuti(o.totale() as i64),
                                                )
                                                .strong(),
                                            );
                                        });
                                        totale += *o;
                                    }
                                    Err(err) => {
                                        Tabella::cella(ui, t.w(2) * 6.0, |ui| {
                                            ui.label(
                                                RichText::new(err.to_string()).color(Tema::ERRORE),
                                            );
                                        });
                                    }
                                }
                            });
                        }
                        if !ore.is_empty() {
                            t.riga(ui, 0, Some(Tema::RIGA_ALTERNA), |ui| {
                                Tabella::cella(ui, t.w(0), |ui| {
                                    ui.label(RichText::new("Totale trasferta").strong());
                                });
                                Tabella::testo(ui, t.w(1), "");
                                for (i, (_, m)) in totale.voci().iter().enumerate() {
                                    Tabella::cella(ui, t.w(2 + i), |ui| {
                                        ui.label(RichText::new(h(*m)).strong());
                                    });
                                }
                                Tabella::cella(ui, t.w(13), |ui| {
                                    ui.label(
                                        RichText::new(formato_ore_minuti(totale.totale() as i64))
                                            .strong(),
                                    );
                                });
                            });
                        }
                    });
                if totale.di_cui_notturno > 0 {
                    ui.label(
                        RichText::new(format!(
                            "Di cui lavoro nella fascia notturna (22:00–06:00): {}",
                            formato_ore_minuti(totale.di_cui_notturno as i64)
                        ))
                        .small()
                        .weak(),
                    );
                }
            },
        );
    }

    /// Il riquadro del giorno in modifica: tutte le righe, copia da un altro
    /// giorno, anteprima delle ore, Salva / Annulla / Cancella.
    #[allow(clippy::too_many_arguments)]
    fn editor_giorno(
        &mut self,
        ui: &mut egui::Ui,
        a: &Archivio,
        icone: &Icone,
        stato: &mut Stato,
        tr: &Trasferta,
        giorni: &[Data],
        blocchi: &[BloccoOrario],
        paesi: &[Paese],
        elenco_paesi: &[(String, String)],
        mezzi: &[Voce],
    ) {
        let Some(e) = self.editor.as_mut() else {
            return;
        };
        let mut salva = false;
        let mut annulla = false;
        let mut copia_da: Option<Data> = None;
        let mut togli: Option<usize> = None;
        let mut piu_mezzo: Option<usize> = None;
        // + accanto ai paesi delle righe: campo = 2·riga (partenza) o 2·riga+1 (arrivo)
        let mut piu_paese: Option<usize> = None;
        ui.add_space(6.0);
        egui::Frame::none()
            .fill(Tema::COMPILAZIONE)
            .stroke(egui::Stroke::new(2.0_f32, Tema::BORDO_COMPILAZIONE))
            .rounding(8.0)
            .inner_margin(egui::Margin::same(16.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // più grande del resto della pagina
                {
                    let st = ui.style_mut();
                    st.text_styles
                        .insert(egui::TextStyle::Body, egui::FontId::proportional(17.0));
                    st.text_styles
                        .insert(egui::TextStyle::Button, egui::FontId::proportional(17.0));
                    st.spacing.interact_size.y = 30.0;
                    st.spacing.item_spacing = egui::vec2(10.0, 8.0);
                    st.visuals.extreme_bg_color = egui::Color32::WHITE;
                }
                ui.label(
                    RichText::new(if e.originale.is_some() {
                        "Modifica giorno"
                    } else {
                        "Nuovo giorno"
                    })
                    .size(22.0)
                    .strong()
                    .color(Tema::BLU),
                );
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Giorno").strong());
                    campo_data(ui, "giorno_foglio_ore", &mut e.giorno);
                    ui.add_space(14.0);
                    let g = Data::parse(&e.giorno);
                    let prima = g.and_then(|g| giorni.iter().rev().find(|d| **d < g).copied());
                    if ui
                        .add_enabled(prima.is_some(), egui::Button::new("Copia dal giorno prima"))
                        .on_hover_text("Prende le righe dell'ultimo giorno segnato prima di questo")
                        .clicked()
                    {
                        copia_da = prima;
                    }
                    egui::ComboBox::from_id_salt("copia_da_giorno")
                        .selected_text("Copia da un altro giorno…")
                        .width(200.0)
                        .show_ui(ui, |ui| {
                            for d in giorni {
                                if Some(*d) != g
                                    && ui
                                        .selectable_label(
                                            false,
                                            format!("{} {}", d.settimana().nome(), d.formato_it()),
                                        )
                                        .clicked()
                                {
                                    copia_da = Some(*d);
                                }
                            }
                        });
                });
                ui.add_space(4.0);

                let t = Tabella::new(&[
                    ("", 30.0),
                    ("Tipo", 140.0),
                    ("Inizio", 70.0),
                    ("Paese (partenza)", 200.0),
                    ("Fine", 70.0),
                    ("+1 g", 40.0),
                    ("Paese di arrivo", 200.0),
                    ("Km", 60.0),
                    ("Mezzo", 190.0),
                    ("Note", 160.0),
                ]);
                t.intestazione(ui);
                let n = e.righe.len();
                for (i, r) in e.righe.iter_mut().enumerate() {
                    t.riga(ui, i, None, |ui| {
                        Tabella::cella(ui, t.w(0), |ui| {
                            if Tabella::comandi_togli(ui, ("togli_riga", i), "Togli la riga") {
                                togli = Some(i);
                            }
                        });
                        Tabella::cella(ui, t.w(1), |ui| {
                            let prima = r.b.tipo;
                            egui::ComboBox::from_id_salt(("tipo_riga", i))
                                .width(t.w(1) - 10.0)
                                .selected_text(r.b.tipo.nome())
                                .show_ui(ui, |ui| {
                                    for tp in TipoBlocco::TUTTI {
                                        ui.selectable_value(&mut r.b.tipo, tp, tp.nome());
                                    }
                                });
                            if r.b.tipo != prima {
                                match r.b.tipo {
                                    TipoBlocco::ViaggioAndata => {
                                        r.paese_inizio = "IT".into();
                                        r.paese_fine = tr.paese.clone();
                                    }
                                    TipoBlocco::ViaggioRitorno => {
                                        r.paese_inizio = tr.paese.clone();
                                        r.paese_fine = "IT".into();
                                    }
                                    _ => r.paese_fine = r.paese_inizio.clone(),
                                }
                            }
                        });
                        Tabella::campo(ui, t.w(2), &mut r.inizio);
                        Tabella::cella(ui, t.w(3), |ui| {
                            ui.horizontal(|ui| {
                                tendina::codici(
                                    ui,
                                    ("paese_inizio", i),
                                    elenco_paesi,
                                    &mut r.paese_inizio,
                                    t.w(3) - 40.0,
                                );
                                if icone
                                    .pulsante_icona(ui, Icona::Aggiungi, true)
                                    .on_hover_text("Aggiungi un paese")
                                    .clicked()
                                {
                                    piu_paese = Some(2 * i);
                                }
                            });
                        });
                        Tabella::campo(ui, t.w(4), &mut r.fine);
                        Tabella::cella(ui, t.w(5), |ui| {
                            ui.checkbox(&mut r.giorno_dopo, "");
                        });
                        Tabella::cella(ui, t.w(6), |ui| {
                            if r.b.tipo.e_viaggio() {
                                ui.horizontal(|ui| {
                                    tendina::codici(
                                        ui,
                                        ("paese_fine", i),
                                        elenco_paesi,
                                        &mut r.paese_fine,
                                        t.w(6) - 40.0,
                                    );
                                    if icone
                                        .pulsante_icona(ui, Icona::Aggiungi, true)
                                        .on_hover_text("Aggiungi un paese")
                                        .clicked()
                                    {
                                        piu_paese = Some(2 * i + 1);
                                    }
                                });
                            }
                        });
                        Tabella::cella(ui, t.w(7), |ui| {
                            if r.b.tipo.e_viaggio() {
                                ui.add(egui::DragValue::new(&mut r.b.km).range(0..=5000));
                            }
                        });
                        Tabella::cella(ui, t.w(8), |ui| {
                            if r.b.tipo.e_viaggio() {
                                ui.horizontal(|ui| {
                                    tendina::voci(
                                        ui,
                                        ("mezzo", i),
                                        mezzi,
                                        &mut r.b.mezzo,
                                        t.w(8) - 45.0,
                                    );
                                    if icone.pulsante_icona(ui, Icona::Aggiungi, true).clicked() {
                                        piu_mezzo = Some(i);
                                    }
                                });
                            }
                        });
                        Tabella::campo(ui, t.w(9), &mut r.b.note);
                    });
                }
                let _ = n;
                ui.horizontal(|ui| {
                    if icone
                        .pulsante(ui, Icona::Aggiungi, "Aggiungi riga", true)
                        .clicked()
                    {
                        let g = Data::parse(&e.giorno).unwrap_or_else(oggi);
                        let paese = e
                            .righe
                            .last()
                            .map(|r| {
                                if r.b.tipo.e_viaggio() {
                                    r.paese_fine.clone()
                                } else {
                                    r.paese_inizio.clone()
                                }
                            })
                            .unwrap_or_else(|| tr.paese.clone());
                        e.righe.push(riga_nuova(tr, g, TipoBlocco::Lavoro, &paese));
                    }
                });

                // anteprima delle ore del giorno, prima di salvare
                if let Some(g) = Data::parse(&e.giorno) {
                    let costruiti: Result<Vec<_>, String> = e
                        .righe
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| !(r.inizio.trim().is_empty() && r.fine.trim().is_empty()))
                        .map(|(i, r)| costruisci(paesi, g, r, i + 1).map(|b| b.blocco()))
                        .collect();
                    let cal = a.calendario().unwrap_or_default();
                    let tipo = cal.tipo(g);
                    let testo = match costruiti {
                        Ok(v) if v.is_empty() => {
                            RichText::new("Scrivi gli orari delle righe.").weak()
                        }
                        Ok(v) => {
                            match calcola_giorno(g, tipo, &v, &a.regole(g).unwrap_or_default()) {
                                Ok(o) => {
                                    RichText::new(format!("{} · {}", tipo.nome(), riassunto(&o)))
                                        .color(Tema::OK)
                                }
                                Err(err) => RichText::new(err.to_string()).color(Tema::ERRORE),
                            }
                        }
                        Err(err) => RichText::new(err).color(Tema::AVVISO),
                    };
                    ui.label(testo);
                } else {
                    ui.label(RichText::new("Giorno non valido (gg/mm/aaaa)").color(Tema::ERRORE));
                }

                ui.add_space(4.0);
                ui.label(RichText::new("Lavoro svolto").strong())
                    .on_hover_text(
                        "Va nel daily report per il cliente, sulla riga di questo giorno",
                    );
                ui.add(
                    egui::TextEdit::multiline(&mut e.lavoro)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Cosa è stato fatto oggi (lo legge e lo firma il cliente)"),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if icone
                        .pulsante(ui, Icona::Matita, "Salva giorno", true)
                        .clicked()
                    {
                        salva = true;
                    }
                    if ui
                        .add_sized([90.0, 32.0], egui::Button::new("Annulla"))
                        .clicked()
                    {
                        annulla = true;
                    }
                    if let Some(g) = e.originale {
                        if icone
                            .pulsante(ui, Icona::Chiudi, "Cancella giorno", true)
                            .clicked()
                        {
                            self.da_cancellare = Some((tr.uuid.clone(), g));
                            self.conferma = Some(Conferma {
                                testo: format!("Cancellare tutte le righe del {}?", g.formato_it()),
                                uuid: String::new(),
                            });
                        }
                    }
                });
            });

        if let Some(i) = togli {
            e.righe.remove(i);
        }
        if let Some(campo) = piu_paese {
            self.nuovo_codice.apri(TipoCodice::Paese, campo);
        }
        if let Some(i) = piu_mezzo {
            self.riga_mezzo = i;
            self.nuova_voce.apri(Elenco::Mezzi);
        }
        if let Some(d) = copia_da {
            let g = Data::parse(&e.giorno).unwrap_or(d);
            e.righe = blocchi
                .iter()
                .filter(|b| b.giorno == d)
                .map(|b| {
                    let mut r = riga_da(b, paesi, tr);
                    r.b.uuid.clear();
                    r.b.giorno = g;
                    r
                })
                .collect();
            stato.ok(format!(
                "Copiate le righe del {}: controlla e salva",
                d.formato_it()
            ));
        }
        if annulla {
            self.editor = None;
            return;
        }
        if salva {
            let Some(g) = Data::parse(&e.giorno) else {
                stato.errore("Giorno non valido (gg/mm/aaaa)");
                return;
            };
            let mut righe = Vec::new();
            for (i, r) in e.righe.iter().enumerate() {
                if r.inizio.trim().is_empty() && r.fine.trim().is_empty() {
                    continue; // riga lasciata vuota
                }
                match costruisci(paesi, g, r, i + 1) {
                    Ok(b) => righe.push(b),
                    Err(err) => {
                        stato.errore(err);
                        return;
                    }
                }
            }
            // giorno cambiato: le righe tolte dal giorno di partenza si cancellano
            let originale = e.originale;
            let lavoro = e.lavoro.clone();
            let r = a.db.transaction(|_| {
                if let Some(o) = originale {
                    if o != g {
                        let tenute: Vec<&str> = righe.iter().map(|b| b.uuid.as_str()).collect();
                        for b in blocchi
                            .iter()
                            .filter(|b| b.giorno == o && !tenute.contains(&b.uuid.as_str()))
                        {
                            a.elimina_blocco(&b.uuid)?;
                        }
                    }
                }
                a.salva_giornata(&tr.uuid, g, &mut righe)?;
                // il lavoro svolto segue il giorno
                if let Some(o) = originale {
                    if o != g {
                        a.salva_lavoro_giorno(&tr.uuid, o, "")?;
                    }
                }
                a.salva_lavoro_giorno(&tr.uuid, g, &lavoro)
            });
            if stato.esito(r, "Giorno salvato").is_some() {
                self.editor = None;
            }
        }
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        if let Some((_, campo, codice)) = self.nuovo_codice.finestra(ctx, a, stato) {
            if let Some(r) = self
                .editor
                .as_mut()
                .and_then(|e| e.righe.get_mut(campo / 2))
            {
                if campo % 2 == 0 {
                    r.paese_inizio = codice;
                } else {
                    r.paese_fine = codice;
                }
            }
        }
        if let Some((Elenco::Mezzi, uuid)) = self.nuova_voce.finestra(ctx, a, stato) {
            if let Some(r) = self
                .editor
                .as_mut()
                .and_then(|e| e.righe.get_mut(self.riga_mezzo))
            {
                r.b.mezzo = uuid;
            }
        }
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    if let Some((tr, g)) = self.da_cancellare.take() {
                        let r = a.elimina_giornata(&tr, g);
                        if stato.esito(r, "Giorno cancellato").is_some() {
                            self.editor = None;
                        }
                    }
                    self.conferma = None;
                    self.da_cancellare = None;
                }
                Some(false) => {
                    self.conferma = None;
                    self.da_cancellare = None;
                }
                None => {}
            }
        }
    }
}
