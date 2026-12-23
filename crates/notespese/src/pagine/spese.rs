//! Classe [`PaginaSpese`]: le spese della trasferta scelta, inserite a mano.
//!
//! Ogni spesa ha il modo di pagamento (carta aziendale o finanze private:
//! solo le private si rimborsano), la categoria (dalla tabella, con ＋),
//! l'importo nella sua valuta con il cambio, e il numero di persone
//! (pranzi e cene: 1 di base). Le foto degli scontrini e delle ricevute
//! (classe [`Allegati`]) si allegano nel riquadro della spesa.

use eframe::egui::{self, RichText};
use notespese_core::data::{formato_ora, oggi, parse_ora, Data};
use notespese_core::db::{Archivio, OrigineCambio};
use notespese_core::modelli::*;

use super::chilometri::SezioneChilometri;
use super::giustificativi::Allegati;
use super::{finestra_conferma, scegli_trasferta, Conferma};
use crate::ui::tendina::{self, NuovaVoce, NuovoCodice, TipoCodice};
use crate::ui::{campo_data, riquadro, salva_e_apri_excel, salva_e_apri_pdf, titolo, Divisore, PulsanteModifica, Icona, Icone, Stato, Tabella, Tema};

/// Divisore fra le spese e i rimborsi chilometrici (come nel foglio ore).
const SPESE: Divisore = Divisore::new("spese.elenco", 300.0, 100.0);

/// Spesa in modifica, con i campi numerici come testo.
struct Editor {
    s: Spesa,
    data: String,
    ora: String,
    importo: String,
    cambio: String,
    allegati: Allegati,
    /// Campi compilati dalla lettura della foto: restano segnati «da
    /// controllare» finché non si cambiano (o si salva).
    da_controllare: std::collections::HashSet<&'static str>,
    /// La foto è stata letta: i dati che mancano si segnano «da scrivere».
    letta: bool,
    /// La data è quella di oggi messa dal programma (spesa nuova): va confermata.
    data_di_oggi: bool,
    /// Da dove viene il cambio proposto.
    origine_cambio: Option<OrigineCambio>,
    /// Cambio ufficiale del giorno della spesa in arrivo da internet
    /// (rublo bielorusso e russo), e per quale valuta e giorno è stato chiesto.
    cambio_in_arrivo: Option<std::sync::mpsc::Receiver<Option<notespese_core::cambi::Cambio>>>,
    cambio_chiesto: Option<(String, Data)>,
    /// Abbinata a un movimento della carta: il cambio è quello della banca.
    dalla_banca: bool,
}

impl Editor {
    fn da(a: &Archivio, s: Spesa, decimali: u32) -> Editor {
        let s_uuid = s.uuid.clone();
        let mut allegati = Allegati::default();
        allegati.carica(a, &s.uuid);
        Editor {
            allegati,
            data: s.data.formato_it(),
            ora: s.ora.map(formato_ora).unwrap_or_default(),
            importo: if s.importo > 0 { formato_importo(s.importo, decimali) } else { String::new() },
            cambio: format!("{}", s.cambio).replace('.', ","),
            s,
            da_controllare: Default::default(),
            letta: false,
            data_di_oggi: false,
            origine_cambio: None,
            cambio_in_arrivo: None,
            cambio_chiesto: None,
            dalla_banca: !s_uuid.is_empty() && matches!(a.movimento_della_spesa(&s_uuid), Ok(Some(_))),
        }
    }
}

#[derive(Default)]
pub struct PaginaSpese {
    anche_chiuse: bool,
    editor: Option<Editor>,
    nuova_voce: NuovaVoce,
    nuovo_codice: NuovoCodice,
    conferma: Option<Conferma>,
    /// Rimborsi chilometrici con l'auto propria (sotto le spese).
    chilometri: SezioneChilometri,
    /// Invio al server: in attesa della conferma, in corso.
    conferma_invio: bool,
    invio: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
}

/// Cambio da proporre per una valuta: 1 per l'euro, altrimenti l'ultimo
/// scritto per quella valuta (vuoto se non c'è ancora).
impl Editor {
    /// Propone il cambio della valuta: l'ultimo usato, altrimenti quello
    /// ufficiale del giorno della spesa (BCE, banche centrali), altrimenti
    /// quello indicativo (segnato «da controllare»).
    fn proponi_cambio(&mut self, a: &Archivio) {
        self.da_controllare.remove("cambio");
        if self.s.valuta.eq_ignore_ascii_case("EUR") {
            self.cambio = "1".into();
            self.origine_cambio = None;
            return;
        }
        let giorno = Data::parse(&self.data).unwrap_or_else(oggi);
        match a.cambio_proposto(&self.s.valuta, giorno).ok().flatten() {
            Some((c, o)) => {
                self.cambio = format!("{c:.6}").trim_end_matches('0').trim_end_matches('.').replace('.', ",");
                if o == OrigineCambio::Indicativo {
                    self.da_controllare.insert("cambio");
                }
                // non è del giorno della spesa: si chiede quello giusto (una volta);
                // la regola è nella parte comune (uguale sul telefono)
                let altro_giorno = notespese_core::cambi::da_chiedere(&self.s.valuta, giorno, Some(&o)).is_some();
                let chiesta = (self.s.valuta.to_uppercase(), giorno);
                if altro_giorno && self.cambio_chiesto.as_ref() != Some(&chiesta) {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (v, g) = chiesta.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(notespese_core::cambi::scarica_giorno(&v, g));
                    });
                    self.cambio_in_arrivo = Some(rx);
                    self.cambio_chiesto = Some(chiesta);
                }
                self.origine_cambio = Some(o);
            }
            None => {
                self.cambio.clear();
                self.origine_cambio = None;
            }
        }
    }
}

/// Compila la spesa con i dati del QR fiscale. Con `sovrascrivi` falso
/// (lettura automatica di una foto appena allegata) riempie solo i campi
/// ancora vuoti. Restituisce quanti campi ha cambiato.
fn usa_dati_qr(
    a: &Archivio,
    e: &mut Editor,
    d: &notespese_core::qr_fiscale::DatiQr,
    sovrascrivi: bool,
    decimali: &dyn Fn(&str) -> u32,
    paesi: &[Paese],
    categorie: &[Voce],
) -> usize {
    let mut n = 0;
    let prima = (e.data.clone(), e.ora.clone(), e.s.valuta.clone(), e.importo.clone(), e.s.paese.clone(), e.s.esercente.clone(), e.s.categoria.clone());
    let nuova = e.s.uuid.is_empty();
    if let Some(g) = d.data {
        // la data di una spesa nuova è quella di oggi: si cambia comunque
        if (sovrascrivi || nuova || e.data.trim().is_empty()) && e.data != g.formato_it() {
            e.data = g.formato_it();
            e.data_di_oggi = false;
            n += 1;
            // il cambio del nuovo giorno (se non l'ha scritto l'utente)
            if matches!(e.origine_cambio, Some(OrigineCambio::Riferimento { .. }) | Some(OrigineCambio::Indicativo)) {
                e.proponi_cambio(a);
            }
        }
    }
    if let Some(o) = d.ora {
        if sovrascrivi || e.ora.trim().is_empty() {
            e.ora = formato_ora(o);
            n += 1;
        }
    }
    if let Some(v) = &d.valuta {
        if (sovrascrivi || e.importo.trim().is_empty()) && e.s.valuta != *v {
            e.s.valuta = v.clone();
            e.proponi_cambio(a);
            n += 1;
        }
    }
    if let Some(i) = d.importo {
        if sovrascrivi || e.importo.trim().is_empty() {
            e.importo = formato_importo(i, decimali(&e.s.valuta));
            n += 1;
        }
    }
    if let Some(p) = &d.paese {
        if (sovrascrivi || nuova) && paesi.iter().any(|x| x.codice == *p) && e.s.paese != *p {
            e.s.paese = p.clone();
            n += 1;
        }
    }
    if let Some(x) = &d.esercente {
        if e.s.esercente.trim().is_empty() {
            e.s.esercente = x.clone();
            n += 1;
        }
    }
    if let Some(c) = &d.categoria {
        if let Some(v) = categorie.iter().find(|v| v.nome.eq_ignore_ascii_case(c)) {
            if (sovrascrivi || e.s.categoria.is_empty()) && e.s.categoria != v.uuid {
                e.s.categoria = v.uuid.clone();
                n += 1;
            }
        }
    }
    // pagamento dalle ultime 4 cifre della carta (ricevuta del POS)
    if let Some(cifre) = &d.carta {
        if let Ok(Some(p)) = a.pagamento_dalla_carta(cifre) {
            if e.s.pagamento != p {
                e.s.pagamento = p;
                e.da_controllare.insert("pagamento");
                n += 1;
            }
        }
    }
    // i campi cambiati restano «da controllare»
    for (campo, prima, ora) in [
        ("data", &prima.0, &e.data),
        ("ora", &prima.1, &e.ora),
        ("valuta", &prima.2, &e.s.valuta),
        ("importo", &prima.3, &e.importo),
        ("paese", &prima.4, &e.s.paese),
        ("esercente", &prima.5, &e.s.esercente),
        ("categoria", &prima.6, &e.s.categoria),
    ] {
        if prima != ora {
            e.da_controllare.insert(campo);
        }
    }
    if d.importo_incerto {
        e.da_controllare.insert("importo");
    }
    e.letta = true;
    if n > 0 {
        e.s.origine = Origine::Foto;
    }
    n
}

/// Accanto a un campo: «da controllare» (compilato dalla lettura della foto)
/// o «da scrivere» (la lettura non l'ha trovato).
/// Campi che vanno confermati prima di salvare quando sono segnati
/// («da controllare»): un errore qui non si vede più dopo.
const DA_CONFERMARE: &[(&str, &str)] = &[("data", "data"), ("importo", "importo"), ("cambio", "cambio")];

fn segno(ui: &mut egui::Ui, e: &Editor, campo: &str, vuoto: bool) -> bool {
    if e.da_controllare.contains(campo) {
        let aiuto = match campo {
            "cambio" => "Cambio indicativo del programma (manca quello ufficiale del giorno): controllalo",
            "data" if e.data_di_oggi => "Data proposta: oggi. Controlla che sia quella dello scontrino",
            _ => "Letto dalla foto: controlla che sia giusto",
        };
        let testo = if campo == "data" && e.data_di_oggi { "oggi? controlla" } else { "da controllare" };
        ui.label(RichText::new(testo).small().strong().color(Tema::AVVISO)).on_hover_text(aiuto);
        // conferma: il valore è giusto così (anche senza cambiarlo)
        return ui.small_button("ok").on_hover_text("È giusto: confermo").clicked();
    } else if e.letta && vuoto {
        ui.label(RichText::new("da scrivere").small().strong().color(Tema::ERRORE))
            .on_hover_text("La lettura della foto non l'ha trovato: scrivilo a mano");
    }
    false
}

/// Euro in centesimi come testo: `1.234,56 €`.
fn euro(cent: i64) -> String {
    format!("{} €", formato_importo(cent * 10, 2))
}

impl PaginaSpese {
    /// Nella tendina anche le trasferte chiuse e inviate (aperte dai Rimborsi).
    pub fn mostra_anche_chiuse(&mut self) {
        self.anche_chiuse = true;
    }

    /// Riga del server: stato della nota e «Invia al server».
    fn riga_server(&mut self, ui: &mut egui::Ui, a: &Archivio, stato: &mut Stato, tr: &Trasferta, stampabile: bool) {
        // risposte in arrivo
        if let Some(rx) = &self.invio {
            match rx.try_recv() {
                Ok(Ok(uuid)) => {
                    self.invio = None;
                    stato.esito(a.segna_inviata(&uuid), "Nota spese inviata al server: la trasferta è «inviata»");
                }
                Ok(Err(e)) => {
                    self.invio = None;
                    stato.errore(e);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)),
                Err(_) => self.invio = None,
            }
        }
        let url = a.server_url().unwrap_or_default();
        let sul_server = a.stato_server(&tr.uuid).ok().flatten();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Server").strong().color(Tema::BLU));
            match &sul_server {
                None => {
                    ui.label(RichText::new("nota non ancora inviata").weak());
                }
                Some(s) => {
                    let colore = match s.stato.as_str() {
                        "Respinta" => Tema::ERRORE,
                        "Approvata" | "Da rimborsare" | "Rimborsata" => Tema::OK,
                        _ => Tema::AVVISO,
                    };
                    ui.label(RichText::new(s.stato.as_str()).strong().color(colore));
                    if !s.motivo.is_empty() {
                        ui.label(RichText::new(format!("«{}»", s.motivo)).color(Tema::ERRORE));
                    }
                }
            }
            let occupato = self.invio.is_some();
            // si invia di nuovo solo se non c'è ancora o se è stata respinta
            let inviabile = stampabile
                && !occupato
                && sul_server.as_ref().map(|s| s.stato == "Respinta" || s.stato.is_empty()).unwrap_or(true);
            if self.conferma_invio {
                ui.label(RichText::new("Inviare la nota spese? La trasferta diventa «inviata» e non si cambia più, salvo se viene respinta.").strong());
                if ui.button(RichText::new("Sì, invia").strong()).clicked() {
                    self.conferma_invio = false;
                    match notespese_core::invio::nota_della_trasferta(a, &tr.uuid) {
                        Ok(nota) => {
                            let (tx, rx) = std::sync::mpsc::channel();
                            let url = url.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(notespese_core::invio::invia_nota(&url, &nota).map(|_| nota.trasferta));
                            });
                            self.invio = Some(rx);
                            stato.ok("Invio al server…");
                        }
                        Err(e) => stato.errore(format!("Nota spese non preparata: {e}")),
                    }
                }
                if ui.button("No").clicked() {
                    self.conferma_invio = false;
                }
            } else if ui
                .add_enabled(inviabile, egui::Button::new(RichText::new("Invia al server").strong()))
                .on_hover_text(format!("Manda la nota spese (con il PDF) al server {url}"))
                .on_disabled_hover_text("Già inviata: si può inviare di nuovo solo se viene respinta")
                .clicked()
            {
                self.conferma_invio = true;
            }
            ui.label(RichText::new("lo stato arriva con «Sincronizza», nella barra a sinistra").small().weak());
            if occupato {
                ui.spinner();
            }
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
        titolo(ui, icone, Icona::Documento, "Spese");
        let Some(tr) = scegli_trasferta(ui, a, trasferta, &mut self.anche_chiuse) else {
            self.editor = None;
            return;
        };
        if self.editor.as_ref().is_some_and(|e| e.s.trasferta != tr.uuid) {
            self.editor = None;
        }
        let categorie = a.voci(Elenco::Categorie).unwrap_or_default();
        let valute = a.valute().unwrap_or_default();
        let paesi = a.paesi().unwrap_or_default();
        let decimali = |v: &str| {
            valute
                .iter()
                .find(|x| x.codice == v)
                .map(|x| x.decimali)
                .unwrap_or(2)
        };
        let spese = a.spese(&tr.uuid).unwrap_or_default();
        // si stampa anche con soli rimborsi chilometrici
        let stampabile = !spese.is_empty() || !a.percorsi(&tr.uuid).unwrap_or_default().is_empty();
        let foto = a.conta_giustificativi(&tr.uuid).unwrap_or_default();

        self.riga_server(ui, a, stato, &tr, stampabile);

        // ---- totali ----
        let (privato, aziendale) = a.totali_spese(&tr.uuid).unwrap_or((0, 0));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Da rimborsare: {}", euro(privato))).strong().color(Tema::OK));
            ui.separator();
            ui.label(RichText::new(format!("Carta aziendale: {}", euro(aziendale))).strong());
            ui.separator();
            ui.label(format!("{} spese", spese.len()));
            ui.add_space(20.0);
            if icone
                .pulsante(ui, Icona::Stampante, "Stampa nota spese (PDF)", stampabile)
                .clicked()
            {
                let nome = notespese_core::documenti::nome_file_nota_spese(a, &tr.uuid);
                salva_e_apri_pdf(stato, &nome, || notespese_core::documenti::nota_spese(a, &tr.uuid));
            }
            if icone
                .pulsante(ui, Icona::Foglio, "Nota spese in Excel", stampabile)
                .on_hover_text("Le stesse tabelle del PDF, senza le foto (le foto restano solo nel PDF)")
                .clicked()
            {
                let nome = notespese_core::documenti::nome_file_nota_spese_excel(a, &tr.uuid);
                salva_e_apri_excel(stato, &nome, || notespese_core::documenti::nota_spese_excel(a, &tr.uuid));
            }
            if icone.pulsante(ui, Icona::Aggiungi, "Nuova spesa", true).clicked() {
                let mut s = Spesa::nuova(&tr.uuid, oggi());
                // di base pagata con la carta aziendale (si cambia se serve)
                s.pagamento = Pagamento::CartaAziendale;
                s.paese = tr.paese.clone();
                if let Some(p) = paesi.iter().find(|p| p.codice == tr.paese) {
                    s.valuta = p.valuta.clone();
                }
                let mut e = Editor::da(a, s, 2);
                // la data di oggi è solo una proposta: va confermata prima di salvare
                e.da_controllare.insert("data");
                e.data_di_oggi = true;
                // il cambio di base è l'ultimo scritto per quella valuta (o quello del giorno)
                e.proponi_cambio(a);
                self.editor = Some(e);
            }
            if icone
                .pulsante(ui, Icona::Auto, "Nuovo percorso", true)
                .on_hover_text("Rimborso chilometrico con l'auto propria")
                .clicked()
            {
                self.chilometri.nuovo(a, stato, &tr);
            }
        });
        ui.add_space(4.0);

        // ---- elenco ----
        let t = Tabella::new(&[
            ("", PulsanteModifica::LARGHEZZA),
            ("Data", 90.0),
            ("Ora", 55.0),
            ("Esercente", 200.0),
            ("Categoria", 150.0),
            ("Importo", 100.0),
            ("Valuta", 55.0),
            ("Euro", 95.0),
            ("Pagamento", 130.0),
            ("Pers.", 45.0),
            ("Foto", 45.0),
        ]);
        let scelta = self.editor.as_ref().map(|e| e.s.uuid.clone()).unwrap_or_default();
        let altezza = SPESE.altezza(ui, a);
        egui::ScrollArea::vertical()
            .id_salt("elenco_spese")
            .max_height(altezza)
            .min_scrolled_height(altezza)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                t.intestazione(ui);
                for (k, s) in spese.iter().enumerate() {
                    let sfondo = (s.uuid == scelta).then_some(Tema::RIGA_SCELTA);
                    t.riga(ui, k, sfondo, |ui| {
                        Tabella::cella(ui, t.w(0), |ui| {
                            if PulsanteModifica::mostra(ui, icone, "la spesa") {
                                self.editor = Some(Editor::da(a, s.clone(), decimali(&s.valuta)));
                            }
                        });
                        Tabella::testo(ui, t.w(1), &s.data.formato_it());
                        Tabella::testo(ui, t.w(2), &s.ora.map(formato_ora).unwrap_or_default());
                        Tabella::testo(ui, t.w(3), &s.esercente);
                        let cat = categorie
                            .iter()
                            .find(|v| v.uuid == s.categoria)
                            .map(|v| v.nome.clone())
                            .unwrap_or_default();
                        Tabella::testo(ui, t.w(4), &cat);
                        Tabella::testo(ui, t.w(5), &formato_importo(s.importo, decimali(&s.valuta)));
                        Tabella::testo(ui, t.w(6), &s.valuta);
                        Tabella::testo(ui, t.w(7), &euro(s.euro_centesimi()));
                        Tabella::cella(ui, t.w(8), |ui| {
                            let colore = match s.pagamento {
                                Pagamento::FinanzePrivate => Tema::OK,
                                Pagamento::CartaAziendale => Tema::BLU,
                            };
                            ui.label(RichText::new(s.pagamento.nome()).color(colore));
                        });
                        Tabella::testo(ui, t.w(9), &s.persone.to_string());
                        let n = foto.get(&s.uuid).copied().unwrap_or(0);
                        Tabella::testo(ui, t.w(10), &if n > 0 { n.to_string() } else { String::new() });
                    });
                }
                if spese.is_empty() {
                    ui.label(RichText::new("Nessuna spesa: premi «Nuova spesa».").weak());
                    // senza spese né percorsi (es. solo foglio ore): si chiude senza nota spese
                    if !stampabile && tr.stato == StatoTrasferta::Aperta {
                        ui.horizontal(|ui| {
                            if ui
                                .button("Chiudi senza spese")
                                .on_hover_text("La trasferta non ha spese né percorsi: si chiude senza mandare la nota spese (si può riaprire)")
                                .clicked()
                            {
                                match a.chiudi_senza_spese(&tr.uuid) {
                                    Ok(()) => stato.ok("Trasferta chiusa senza spese"),
                                    Err(e) => stato.errore(e),
                                }
                            }
                        });
                    } else if tr.stato == StatoTrasferta::Chiusa && !stampabile {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Trasferta chiusa senza spese.").weak());
                            if ui.button("Riapri").clicked() {
                                match a.riapri_trasferta(&tr.uuid) {
                                    Ok(()) => stato.ok("Trasferta riaperta"),
                                    Err(e) => stato.errore(e),
                                }
                            }
                        });
                    }
                }
            });

        // la barra fra spese e chilometri: trascinando si dà più spazio alle spese
        SPESE.maniglia(ui, a);

        // ---- rimborsi chilometrici ----
        self.chilometri.mostra(ui, a, icone, stato, &tr);

        // ---- spesa in modifica ----
        let Some(e) = self.editor.as_mut() else {
            return;
        };
        ui.add_space(8.0);
        // cambio del giorno arrivato da internet
        if let Some(rx) = &e.cambio_in_arrivo {
            match rx.try_recv() {
                Ok(c) => {
                    e.cambio_in_arrivo = None;
                    if let Some(c) = c {
                        let _ = a.salva_cambi(&[c]);
                        if matches!(e.origine_cambio, Some(OrigineCambio::Riferimento { .. }) | Some(OrigineCambio::Indicativo)) {
                            e.proponi_cambio(a);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(300)),
                Err(_) => e.cambio_in_arrivo = None,
            }
        }
        // foto trascinate sulla finestra: vanno nella spesa aperta
        let cadute: Vec<std::path::PathBuf> =
            ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !cadute.is_empty() {
            let errori = e.allegati.aggiungi(ui.ctx(), cadute, e.s.pagamento, &e.s.paese);
            if !errori.is_empty() {
                stato.errore(errori.join(" · "));
            }
        }
        let mut salva = false;
        let mut annulla = false;
        let titolo_riquadro = if e.s.uuid.is_empty() { "Nuova spesa" } else { "Modifica spesa" };
        // quello che serve per leggere le foto di questa spesa
        let contesto = notespese_core::lettura::Contesto {
            paese: e.s.paese.clone(),
            valuta: e.s.valuta.clone(),
            dal: Some(tr.partenza),
            al: Some(tr.ritorno.unwrap_or_else(oggi)),
            categorie: categorie.iter().map(|v| (v.nome.clone(), v.extra.clone())).collect(),
            oggi: Some(oggi()),
        };
        riquadro(ui, titolo_riquadro, |ui| {
            egui::Grid::new("dati_spesa")
                .num_columns(4)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Data");
                    ui.horizontal(|ui| {
                        if campo_data(ui, "data_spesa", &mut e.data) {
                            e.da_controllare.remove("data");
                            e.data_di_oggi = false;
                            // cambio del giorno: si ripropone se non l'ha scritto l'utente
                            if matches!(e.origine_cambio, Some(OrigineCambio::Riferimento { .. }) | Some(OrigineCambio::Indicativo)) {
                                e.proponi_cambio(a);
                            }
                        }
                        if segno(ui, e, "data", e.data.trim().is_empty()) {
                            e.da_controllare.remove("data");
                            e.data_di_oggi = false;
                        }
                    });
                    ui.label("Ora (hh:mm)");
                    ui.horizontal(|ui| {
                        if ui.add(egui::TextEdit::singleline(&mut e.ora).desired_width(70.0)).changed() {
                            e.da_controllare.remove("ora");
                        }
                        if segno(ui, e, "ora", false) {
                            e.da_controllare.remove("ora");
                        }
                    });
                    ui.end_row();

                    ui.label("Esercente");
                    ui.horizontal(|ui| {
                        if ui.add(egui::TextEdit::singleline(&mut e.s.esercente).desired_width(240.0)).changed() {
                            e.da_controllare.remove("esercente");
                        }
                        if segno(ui, e, "esercente", false) {
                            e.da_controllare.remove("esercente");
                        }
                    });
                    ui.label("Categoria");
                    ui.horizontal(|ui| {
                        if tendina::voci(ui, "categoria_spesa", &categorie, &mut e.s.categoria, 200.0) {
                            e.da_controllare.remove("categoria");
                        }
                        self.nuova_voce.pulsante(ui, icone, Elenco::Categorie);
                        if segno(ui, e, "categoria", false) {
                            e.da_controllare.remove("categoria");
                        }
                    });
                    ui.end_row();

                    ui.label("Importo");
                    ui.horizontal(|ui| {
                        if ui.add(egui::TextEdit::singleline(&mut e.importo).desired_width(110.0)).changed() {
                            e.da_controllare.remove("importo");
                        }
                        if segno(ui, e, "importo", e.importo.trim().is_empty()) {
                            e.da_controllare.remove("importo");
                        }
                    });
                    ui.label("Valuta");
                    let elenco_valute: Vec<(String, String)> =
                        valute.iter().map(|v| (v.codice.clone(), v.nome.clone())).collect();
                    ui.horizontal(|ui| {
                        if tendina::codici(ui, "valuta_spesa", &elenco_valute, &mut e.s.valuta, 220.0) {
                            e.proponi_cambio(a);
                            e.da_controllare.remove("valuta");
                        }
                        self.nuovo_codice.pulsante(ui, icone, TipoCodice::Valuta, 1);
                        if segno(ui, e, "valuta", false) {
                            e.da_controllare.remove("valuta");
                        }
                    });
                    ui.end_row();

                    ui.label("Cambio (€ per 1 unità)");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(e.s.valuta != "EUR", egui::TextEdit::singleline(&mut e.cambio).desired_width(110.0))
                            .changed()
                        {
                            e.da_controllare.remove("cambio");
                            e.origine_cambio = None;
                            e.dalla_banca = false;
                        }
                        if e.dalla_banca && e.origine_cambio.is_none() {
                            ui.label(RichText::new("della banca (estratto conto)").small().color(Tema::OK))
                                .on_hover_text("Abbinata al movimento della carta aziendale: gli euro sono quelli addebitati");
                        }
                        let nota = match &e.origine_cambio {
                            Some(OrigineCambio::UltimoUsato) => Some("ultimo usato".to_string()),
                            Some(OrigineCambio::Riferimento { giorno, fonte }) => Some(format!("{fonte} del {}", giorno.formato_it())),
                            Some(OrigineCambio::Indicativo) => Some("indicativo".to_string()),
                            None => None,
                        };
                        if let Some(n) = nota {
                            ui.label(RichText::new(n).small().weak());
                        }
                        if segno(ui, e, "cambio", e.s.valuta != "EUR" && e.cambio.trim().is_empty()) {
                            e.da_controllare.remove("cambio");
                        }
                    });
                    ui.label("Paese");
                    let elenco_paesi: Vec<(String, String)> =
                        paesi.iter().map(|p| (p.codice.clone(), p.nome.clone())).collect();
                    ui.horizontal(|ui| {
                        if tendina::codici(ui, "paese_spesa", &elenco_paesi, &mut e.s.paese, 220.0) {
                            e.da_controllare.remove("paese");
                            if let Some(p) = paesi.iter().find(|p| p.codice == e.s.paese) {
                                if e.s.valuta != p.valuta {
                                    e.s.valuta = p.valuta.clone();
                                    e.proponi_cambio(a);
                                }
                            }
                        }
                        self.nuovo_codice.pulsante(ui, icone, TipoCodice::Paese, 0);
                        if segno(ui, e, "paese", false) {
                            e.da_controllare.remove("paese");
                        }
                    });
                    ui.end_row();

                    ui.label("Pagata con");
                    ui.horizontal(|ui| {
                        let prima = e.s.pagamento;
                        ui.radio_value(&mut e.s.pagamento, Pagamento::CartaAziendale, "Carta aziendale");
                        ui.radio_value(&mut e.s.pagamento, Pagamento::FinanzePrivate, "Finanze private (da rimborsare)");
                        if e.s.pagamento != prima || segno(ui, e, "pagamento", false) {
                            e.da_controllare.remove("pagamento");
                        }
                    });
                    ui.label("Persone");
                    ui.add(egui::DragValue::new(&mut e.s.persone).range(1..=99));
                    ui.end_row();

                    ui.label("Note");
                    ui.add(egui::TextEdit::singleline(&mut e.s.note).desired_width(240.0));
                    ui.end_row();
                });
            let (errori, dati_qr) = e.allegati.mostra(ui, a, icone, e.s.pagamento, &contesto);
            if !errori.is_empty() {
                stato.errore(errori.join(" · "));
            }
            if let Some((d, sovrascrivi)) = dati_qr {
                let n = usa_dati_qr(a, e, &d, sovrascrivi, &decimali, &paesi, &categorie);
                if n > 0 {
                    let da = if d.formato == "testo dello scontrino" { "Dalla foto".to_string() } else { format!("Dal QR ({})", d.formato) };
                    stato.ok(format!("{da}: {n} campi compilati – controlla i campi segnati e salva"));
                } else if e.letta && e.importo.trim().is_empty() {
                    stato.errore("Dalla foto non ho letto il totale: scrivilo a mano");
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                // conferma in un colpo tutti i campi segnati «da controllare»
                if !e.da_controllare.is_empty()
                    && ui
                        .add_sized(
                            [130.0, 32.0],
                            egui::Button::new(RichText::new("Controllati tutti").strong().color(Tema::AVVISO)),
                        )
                        .on_hover_text("Ho controllato tutti i campi segnati in arancione: sono giusti")
                        .clicked()
                {
                    e.da_controllare.clear();
                    e.data_di_oggi = false;
                }
                if icone.pulsante(ui, Icona::Matita, "Salva spesa", true).clicked() {
                    salva = true;
                }
                if ui.add_sized([90.0, 32.0], egui::Button::new("Annulla")).clicked() {
                    annulla = true;
                }
                if !e.s.uuid.is_empty()
                    && icone.pulsante(ui, Icona::Chiudi, "Cancella spesa", true).clicked()
                {
                    self.conferma = Some(Conferma {
                        testo: format!("Cancellare la spesa «{}» del {}?", e.s.esercente, e.data),
                        uuid: e.s.uuid.clone(),
                    });
                }
                if e.allegati.cambiate() {
                    ui.label(RichText::new("Foto da salvare").small().color(Tema::BLU));
                }
            });
        });
        if annulla {
            self.editor = None;
            return;
        }
        // prima di salvare: data, importo e cambio segnati vanno confermati
        let da_confermare: Vec<&str> = DA_CONFERMARE
            .iter()
            .filter(|(c, _)| e.da_controllare.contains(c))
            .map(|(_, n)| *n)
            .collect();
        if salva && !da_confermare.is_empty() {
            stato.errore(format!(
                "Prima di salvare controlla {} (in arancione): «ok» accanto a ognuno, o «Controllati tutti»",
                da_confermare.join(", ")
            ));
            salva = false;
        }
        if salva {
            let data = Data::parse(&e.data);
            let ora = if e.ora.trim().is_empty() { Some(None) } else { parse_ora(&e.ora).map(Some) };
            let importo = parse_importo(&e.importo);
            let cambio = if e.s.valuta == "EUR" {
                Some(1.0)
            } else {
                e.cambio.trim().replace(',', ".").parse::<f64>().ok().filter(|c| *c > 0.0)
            };
            match (data, ora, importo, cambio) {
                (None, ..) => stato.errore("Data non valida (gg/mm/aaaa)"),
                (_, None, ..) => stato.errore("Ora non valida (hh:mm)"),
                (_, _, None, _) => stato.errore("Importo non valido (es. 12,50)"),
                (_, _, _, None) => stato.errore(format!("Scrivi il cambio: quanti euro vale 1 {} (es. 1,1833)", e.s.valuta)),
                (Some(d), Some(o), Some(i), Some(c)) => {
                    e.s.data = d;
                    e.s.ora = o;
                    e.s.importo = i;
                    e.s.cambio = c;
                    let r = a.salva_spesa(&mut e.s);
                    if stato.esito(r, "Spesa salvata").is_some() {
                        let errori = e.allegati.salva(a, &e.s.uuid);
                        if errori.is_empty() {
                            // salvata: il riquadro si chiude (si riapre con la matita)
                            self.editor = None;
                        } else {
                            // la spesa è salvata, ma qualche foto no: il riquadro resta aperto
                            stato.errore(format!("Spesa salvata, ma: {}", errori.join(" · ")));
                            e.allegati.carica(a, &e.s.uuid);
                        }
                    }
                }
            }
        }
    }

    pub fn finestre(&mut self, ctx: &egui::Context, a: &Archivio, stato: &mut Stato) {
        self.chilometri.finestre(ctx, a, stato);
        if let Some((tipo, _, codice)) = self.nuovo_codice.finestra(ctx, a, stato) {
            if let Some(e) = self.editor.as_mut() {
                match tipo {
                    TipoCodice::Paese => e.s.paese = codice,
                    TipoCodice::Valuta => {
                        e.s.valuta = codice;
                        e.proponi_cambio(a);
                    }
                }
            }
        }
        if let Some((Elenco::Categorie, uuid)) = self.nuova_voce.finestra(ctx, a, stato) {
            if let Some(e) = self.editor.as_mut() {
                e.s.categoria = uuid;
            }
        }
        if let Some(c) = &self.conferma {
            match finestra_conferma(ctx, c) {
                Some(true) => {
                    let r = a.elimina_spesa(&c.uuid);
                    if stato.esito(r, "Spesa cancellata").is_some() {
                        self.editor = None;
                    }
                    self.conferma = None;
                }
                Some(false) => self.conferma = None,
                None => {}
            }
        }
    }
}
