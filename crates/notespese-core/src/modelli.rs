//! I dati dell'app: commesse, trasferte, spese, blocchi orari, assenze e le
//! voci delle tabelle di riferimento.
//!
//! Struttura (vedi le specifiche, "Struttura dei dati"): una **commessa** ha
//! più **trasferte** (una per viaggio e per persona: è la nota spese); ogni
//! trasferta ha le sue **spese** e i suoi **blocchi orari** (foglio ore).
//! Ogni record ha un UUID ([`crate::id`]).

use crate::data::Data;
use crate::ore::TipoBlocco;

/// Stato di una commessa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatoCommessa {
    #[default]
    Aperta,
    Chiusa,
    Inviata,
}

impl StatoCommessa {
    pub const TUTTI: [StatoCommessa; 3] = [
        StatoCommessa::Aperta,
        StatoCommessa::Chiusa,
        StatoCommessa::Inviata,
    ];
    pub fn codice(self) -> &'static str {
        match self {
            StatoCommessa::Aperta => "aperta",
            StatoCommessa::Chiusa => "chiusa",
            StatoCommessa::Inviata => "inviata",
        }
    }
    pub fn da_codice(s: &str) -> Self {
        match s {
            "chiusa" => StatoCommessa::Chiusa,
            "inviata" => StatoCommessa::Inviata,
            _ => StatoCommessa::Aperta,
        }
    }
    pub fn nome(self) -> &'static str {
        match self {
            StatoCommessa::Aperta => "Aperta",
            StatoCommessa::Chiusa => "Chiusa",
            StatoCommessa::Inviata => "Inviata",
        }
    }
}

/// Stato di una trasferta (nota spese): si chiude al rientro e si invia
/// per il rimborso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatoTrasferta {
    #[default]
    Aperta,
    Chiusa,
    Inviata,
}

impl StatoTrasferta {
    pub const TUTTI: [StatoTrasferta; 3] = [
        StatoTrasferta::Aperta,
        StatoTrasferta::Chiusa,
        StatoTrasferta::Inviata,
    ];
    pub fn codice(self) -> &'static str {
        match self {
            StatoTrasferta::Aperta => "aperta",
            StatoTrasferta::Chiusa => "chiusa",
            StatoTrasferta::Inviata => "inviata",
        }
    }
    pub fn da_codice(s: &str) -> Self {
        match s {
            "chiusa" => StatoTrasferta::Chiusa,
            "inviata" => StatoTrasferta::Inviata,
            _ => StatoTrasferta::Aperta,
        }
    }
    pub fn nome(self) -> &'static str {
        match self {
            StatoTrasferta::Aperta => "Aperta",
            StatoTrasferta::Chiusa => "Chiusa (al rientro)",
            StatoTrasferta::Inviata => "Inviata",
        }
    }
}

/// Commessa (es. 20041): raccoglie i viaggi di più persone.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Commessa {
    pub uuid: String,
    pub numero: String,
    pub cliente: String,
    pub luogo: String,
    /// Codice ISO del paese (IT, GB, IN…).
    pub paese: String,
    pub stato: StatoCommessa,
    pub note: String,
    /// Commessa del server (master): uguale per tutti, il nome lo decide
    /// l'ufficio e qui non si cambia. Falso = provvisoria (creata qui).
    pub server: bool,
}

/// Numero «ripulito» di una commessa, per riconoscere le simili e non avere
/// doppioni: «23018 - Shottonmill», «23018_Shottonmill», «23018 Shottonmill»
/// → «23018». Lo stesso per server, PC e telefono.
pub fn chiave_commessa(numero: &str) -> String {
    numero
        .trim()
        .split(|c: char| !c.is_alphanumeric())
        .find(|p| !p.is_empty())
        .unwrap_or("")
        .to_uppercase()
}

/// Trasferta = un viaggio di una persona = una nota spese.
#[derive(Debug, Clone, PartialEq)]
pub struct Trasferta {
    pub uuid: String,
    pub commessa: String,
    pub persona: String,
    pub partenza: Data,
    pub ritorno: Option<Data>,
    pub paese: String,
    pub stato: StatoTrasferta,
    // dati del daily report
    pub richiesta_intervento: String,
    pub your_ref: String,
    pub our_ref: String,
    pub garanzia: bool,
    /// Voce di `nature_intervento` (installazione, collaudo…).
    pub natura: String,
    pub lavori_svolti: String,
}

impl Trasferta {
    pub fn nuova(commessa: &str, persona: &str, partenza: Data, paese: &str) -> Trasferta {
        Trasferta {
            uuid: String::new(),
            commessa: commessa.to_string(),
            persona: persona.to_string(),
            partenza,
            ritorno: None,
            paese: paese.to_string(),
            stato: StatoTrasferta::Aperta,
            richiesta_intervento: String::new(),
            your_ref: String::new(),
            our_ref: String::new(),
            garanzia: false,
            natura: String::new(),
            lavori_svolti: String::new(),
        }
    }
}

/// Chi ha pagato: decide se la spesa va rimborsata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pagamento {
    /// Carta di credito aziendale: non si rimborsa, va al dipartimento fiscale.
    CartaAziendale,
    /// Finanze private (carta personale o contanti): si rimborsa.
    #[default]
    FinanzePrivate,
}

impl Pagamento {
    pub fn codice(self) -> &'static str {
        match self {
            Pagamento::CartaAziendale => "aziendale",
            Pagamento::FinanzePrivate => "privato",
        }
    }
    pub fn da_codice(s: &str) -> Self {
        if s == "aziendale" {
            Pagamento::CartaAziendale
        } else {
            Pagamento::FinanzePrivate
        }
    }
    pub fn nome(self) -> &'static str {
        match self {
            Pagamento::CartaAziendale => "Carta aziendale",
            Pagamento::FinanzePrivate => "Finanze private",
        }
    }
}

/// Da dove arriva la spesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origine {
    #[default]
    Manuale,
    Foto,
    NotificaWallet,
    /// Creata da un movimento dell'estratto conto della carta (senza scontrino).
    Banca,
}

impl Origine {
    pub fn codice(self) -> &'static str {
        match self {
            Origine::Manuale => "manuale",
            Origine::Foto => "foto",
            Origine::NotificaWallet => "wallet",
            Origine::Banca => "banca",
        }
    }
    pub fn da_codice(s: &str) -> Self {
        match s {
            "foto" => Origine::Foto,
            "wallet" => Origine::NotificaWallet,
            "banca" => Origine::Banca,
            _ => Origine::Manuale,
        }
    }
}

/// Importo in millesimi della valuta (3 decimali bastano per tutte, anche
/// dinaro kuwaitiano): niente errori di arrotondamento dei numeri decimali.
pub type Millesimi = i64;

/// Un movimento dell'estratto conto della carta aziendale.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MovimentoCarta {
    pub uuid: String,
    /// Data valuta: il giorno della spesa.
    pub data: Data,
    /// Data contabile: quando la banca l'ha registrata.
    pub contabile: Data,
    pub descrizione: String,
    /// Importo nella valuta della spesa (negativo per un accredito).
    pub importo: Millesimi,
    pub valuta: String,
    /// Euro addebitati, in centesimi (negativo per un accredito).
    pub euro: i64,
    /// Numero mascherato della carta.
    pub carta: String,
    /// Spesa abbinata ('' = nessuna).
    pub spesa: String,
    /// Da non considerare (non è una spesa di trasferta).
    pub ignorato: bool,
}

impl MovimentoCarta {
    /// Cambio della banca: euro per 1 unità di valuta.
    pub fn cambio(&self) -> f64 {
        if self.valuta == "EUR" || self.importo == 0 {
            1.0
        } else {
            self.euro as f64 / (self.importo as f64 / 10.0)
        }
    }
}

/// Che documento è un giustificativo allegato a una spesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TipoGiustificativo {
    /// Scontrino fiscale o ricevuta dell'esercente.
    #[default]
    ScontrinoFiscale,
    /// Ricevuta del pagamento con la carta (POS).
    RicevutaCarta,
    Fattura,
    Altro,
}

impl TipoGiustificativo {
    pub const TUTTI: [TipoGiustificativo; 4] = [
        TipoGiustificativo::ScontrinoFiscale,
        TipoGiustificativo::RicevutaCarta,
        TipoGiustificativo::Fattura,
        TipoGiustificativo::Altro,
    ];
    pub fn codice(self) -> &'static str {
        match self {
            TipoGiustificativo::ScontrinoFiscale => "scontrino",
            TipoGiustificativo::RicevutaCarta => "carta",
            TipoGiustificativo::Fattura => "fattura",
            TipoGiustificativo::Altro => "altro",
        }
    }
    pub fn da_codice(s: &str) -> Self {
        Self::TUTTI.into_iter().find(|t| t.codice() == s).unwrap_or_default()
    }
    pub fn nome(self) -> &'static str {
        match self {
            TipoGiustificativo::ScontrinoFiscale => "Scontrino fiscale",
            TipoGiustificativo::RicevutaCarta => "Ricevuta carta",
            TipoGiustificativo::Fattura => "Fattura",
            TipoGiustificativo::Altro => "Altro",
        }
    }
}

/// Foto (o immagine) allegata a una spesa: scontrino, ricevuta della carta…
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Giustificativo {
    pub uuid: String,
    pub spesa: String,
    pub tipo: TipoGiustificativo,
    /// Percorso del file dentro la cartella dei dati (con `/`).
    pub file: String,
    /// SHA-256 del file originale: riconosce i doppioni e prova che non è cambiato.
    pub impronta: String,
    /// Testo letto dalla foto (OCR, passo 3).
    pub testo: String,
    /// Va nella nota spese e al server.
    pub da_inviare: bool,
    /// Quarti di giro orari per vederla dritta (0–3).
    pub rotazione: u8,
    /// Nome del file scelto dall'utente (solo per mostrarlo).
    pub nome_originale: String,
    /// Testo dei codici QR letti nella foto, uno per riga ("" = non letti
    /// o nessun QR).
    pub qr: String,
}

/// Spesa di una trasferta.
#[derive(Debug, Clone, PartialEq)]
pub struct Spesa {
    pub uuid: String,
    pub trasferta: String,
    pub data: Data,
    /// Minuti dalla mezzanotte (pranzo o cena si capisce anche dall'ora).
    pub ora: Option<u32>,
    pub esercente: String,
    pub paese: String,
    pub importo: Millesimi,
    pub valuta: String,
    /// Euro per 1 unità di valuta (1.0 per l'euro).
    pub cambio: f64,
    /// Voce di `categorie`.
    pub categoria: String,
    pub pagamento: Pagamento,
    /// Persone (pranzi e cene: 1 di base).
    pub persone: u32,
    pub origine: Origine,
    pub note: String,
}

impl Spesa {
    pub fn nuova(trasferta: &str, data: Data) -> Spesa {
        Spesa {
            uuid: String::new(),
            trasferta: trasferta.to_string(),
            data,
            ora: None,
            esercente: String::new(),
            paese: String::new(),
            importo: 0,
            valuta: "EUR".into(),
            cambio: 1.0,
            categoria: String::new(),
            pagamento: Pagamento::FinanzePrivate,
            persone: 1,
            origine: Origine::Manuale,
            note: String::new(),
        }
    }

    /// Importo in centesimi di euro.
    pub fn euro_centesimi(&self) -> i64 {
        ((self.importo as f64 / 10.0) * self.cambio).round() as i64
    }
}

/// Riga del foglio ore salvata.
#[derive(Debug, Clone, PartialEq)]
pub struct BloccoOrario {
    pub uuid: String,
    pub trasferta: String,
    /// Giornata a cui appartiene.
    pub giorno: Data,
    pub tipo: TipoBlocco,
    pub data_inizio: Data,
    pub inizio: u32,
    pub scarto_inizio: i32,
    pub data_fine: Data,
    pub fine: u32,
    pub scarto_fine: i32,
    pub km: u32,
    /// Voce di `mezzi` (auto, aereo…).
    pub mezzo: String,
    pub note: String,
}

impl BloccoOrario {
    pub fn blocco(&self) -> crate::ore::Blocco {
        crate::ore::Blocco {
            tipo: self.tipo,
            data_inizio: self.data_inizio,
            inizio: self.inizio,
            scarto_inizio: self.scarto_inizio,
            data_fine: self.data_fine,
            fine: self.fine,
            scarto_fine: self.scarto_fine,
        }
    }
}

/// Ferie e permessi (i giorni feriali senza trasferta valgono 8 ore d'ufficio).
#[derive(Debug, Clone, PartialEq)]
pub struct Assenza {
    pub uuid: String,
    pub persona: String,
    pub data: Data,
    /// Voce di `tipi_assenza` (ferie, permesso, PAR…).
    pub tipo: String,
    /// Minuti di assenza (480 = giornata intera).
    pub minuti: u32,
    pub note: String,
}

/// Voce di una tabella di riferimento semplice (categorie, nature
/// d'intervento, tipi di assenza, mezzi): nome, ordine, testo in più.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Voce {
    pub uuid: String,
    pub nome: String,
    pub ordine: i64,
    /// Categorie: parole chiave per il riconoscimento automatico.
    pub extra: String,
}

/// Tabelle di riferimento semplici, tutte con la stessa forma ([`Voce`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elenco {
    Categorie,
    NatureIntervento,
    TipiAssenza,
    Mezzi,
    Persone,
    Clienti,
}

impl Elenco {
    pub const TUTTI: [Elenco; 6] = [
        Elenco::Categorie,
        Elenco::NatureIntervento,
        Elenco::TipiAssenza,
        Elenco::Mezzi,
        Elenco::Persone,
        Elenco::Clienti,
    ];

    pub fn tabella(self) -> &'static str {
        match self {
            Elenco::Categorie => "categorie",
            Elenco::NatureIntervento => "nature_intervento",
            Elenco::TipiAssenza => "tipi_assenza",
            Elenco::Mezzi => "mezzi",
            Elenco::Persone => "persone",
            Elenco::Clienti => "clienti",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Elenco::Categorie => "Categorie di spesa",
            Elenco::NatureIntervento => "Natura dell'intervento",
            Elenco::TipiAssenza => "Tipi di assenza",
            Elenco::Mezzi => "Mezzi di trasporto",
            Elenco::Persone => "Persone",
            Elenco::Clienti => "Clienti",
        }
    }

    /// Titolo della colonna `extra` (vuoto: la colonna non c'è).
    pub fn titolo_extra(self) -> &'static str {
        match self {
            Elenco::Categorie => "Parole chiave (riconoscimento automatico)",
            Elenco::Persone => "Ruolo",
            Elenco::Clienti => "Paese",
            _ => "",
        }
    }
}

/// Paese: valuta, fuso, alfabeto (regole dello scontrino in futuro).
#[derive(Debug, Clone, PartialEq)]
pub struct Paese {
    pub codice: String,
    pub nome: String,
    pub valuta: String,
    pub fuso: crate::fuso::Fuso,
    pub alfabeto: String,
}

/// Valuta: codice ISO, nome, decimali.
#[derive(Debug, Clone, PartialEq)]
pub struct Valuta {
    pub codice: String,
    pub nome: String,
    pub decimali: u32,
}

/// Importo scritto dall'utente (`12,50`, `1.234,56`, `1234.5`, `3500`) in
/// millesimi. Con virgola e punto insieme, l'ultimo dei due è il decimale.
pub fn parse_importo(s: &str) -> Option<Millesimi> {
    let t: String = s.trim().chars().filter(|c| !c.is_whitespace() && *c != '\'').collect();
    if t.is_empty() {
        return None;
    }
    let (intera, decimali) = match (t.rfind(','), t.rfind('.')) {
        (Some(v), Some(p)) => {
            let d = v.max(p);
            (t[..d].replace([',', '.'], ""), t[d + 1..].to_string())
        }
        (Some(v), None) => (t[..v].to_string(), t[v + 1..].to_string()),
        (None, Some(p)) if t[p + 1..].len() == 3 && t.matches('.').count() >= 1 && t[..p].len() <= 3 && !t[..p].is_empty() && t.matches('.').count() > 1 => {
            (t.replace('.', ""), String::new())
        }
        (None, Some(p)) => (t[..p].to_string(), t[p + 1..].to_string()),
        (None, None) => (t.clone(), String::new()),
    };
    if decimali.len() > 3 || !decimali.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let negativo = intera.starts_with('-');
    let intera = intera.trim_start_matches('-');
    if !intera.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let i: i64 = if intera.is_empty() { 0 } else { intera.parse().ok()? };
    let mut d = decimali.clone();
    while d.len() < 3 {
        d.push('0');
    }
    let v = i * 1000 + d.parse::<i64>().ok()?;
    Some(if negativo { -v } else { v })
}

/// Millesimi come testo con la virgola e `decimali` cifre: `12,50`, `1.234,56`.
pub fn formato_importo(m: Millesimi, decimali: u32) -> String {
    let segno = if m < 0 { "-" } else { "" };
    let m = m.unsigned_abs();
    let dec = decimali.min(3);
    let scala = 10u64.pow(3 - dec);
    let arrotondato = (m + scala / 2) / scala; // in unità della cifra più piccola
    let unita = 10u64.pow(dec);
    let intera = arrotondato / unita;
    let frazione = arrotondato % unita;
    let cifre = intera.to_string();
    let mut gruppi = String::new();
    for (i, c) in cifre.chars().enumerate() {
        if i > 0 && (cifre.len() - i) % 3 == 0 {
            gruppi.push('.');
        }
        gruppi.push(c);
    }
    if dec == 0 {
        format!("{segno}{gruppi}")
    } else {
        format!("{segno}{gruppi},{:0w$}", frazione, w = dec as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importi() {
        assert_eq!(parse_importo("12,50"), Some(12_500));
        assert_eq!(parse_importo("3.50"), Some(3_500));
        assert_eq!(parse_importo("1.234,56"), Some(1_234_560));
        assert_eq!(parse_importo("1,234.56"), Some(1_234_560));
        assert_eq!(parse_importo("200"), Some(200_000));
        assert_eq!(parse_importo("1091,70"), Some(1_091_700));
        assert_eq!(parse_importo("0,125"), Some(125));
        assert_eq!(parse_importo("abc"), None);
        assert_eq!(parse_importo(""), None);
        assert_eq!(formato_importo(1_234_560, 2), "1.234,56");
        assert_eq!(formato_importo(3_500, 2), "3,50");
        assert_eq!(formato_importo(1_500_000, 0), "1.500");
        assert_eq!(formato_importo(125, 3), "0,125");
    }
}

/// Auto propria dell'utente, per i rimborsi chilometrici.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Veicolo {
    pub uuid: String,
    pub persona: String,
    /// Marca e modello come nella tabella ACI (es. «SKODA KAMIQ 1.0 TSI 95CV»).
    pub descrizione: String,
    pub targa: String,
    /// Codice del modello nella tabella ACI (vuoto: scritto a mano).
    pub id_aci: String,
    /// Benzina, gasolio, ibrido… (come la tabella ACI).
    pub alimentazione: String,
    /// Modello della tabella ACI da cui viene la tariffa. Diverso da
    /// `descrizione` quando l'auto non è più in tabella e si usa un
    /// modello equivalente (si stampa nella nota spese).
    pub modello_aci: String,
    /// Etichetta libera per riconoscerla: «Mia», «Moglie», «Muletto»…
    pub tag: String,
}

impl Veicolo {
    /// Nome da mostrare nelle scelte: «Mia · MAZDA CX-3 …» (senza tag, solo l'auto).
    pub fn nome(&self) -> String {
        if self.tag.trim().is_empty() {
            self.descrizione.clone()
        } else {
            format!("{} · {}", self.tag.trim(), self.descrizione)
        }
    }

    /// La tariffa viene da un modello ACI diverso dall'auto.
    pub fn equivalente(&self) -> bool {
        !self.modello_aci.is_empty() && !self.modello_aci.eq_ignore_ascii_case(self.descrizione.trim())
    }
}

/// Tariffa di un'auto per un anno: euro al km in decimillesimi
/// (0,4637 €/km = 4637), come la colonna «costo km 15.000 km» dell'ACI.
#[derive(Debug, Clone, PartialEq)]
pub struct TariffaKm {
    pub veicolo: String,
    pub anno: i32,
    pub euro_km_10000: i64,
    /// «aci» (dalla tabella) o «manuale».
    pub fonte: String,
}

/// Carta aziendale dell'utente: basta conoscere le ultime 4 cifre per
/// riconoscere le spese pagate con lei (ricevute del POS, pagamenti contactless).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CartaAziendale {
    pub uuid: String,
    pub persona: String,
    pub intestatario: String,
    pub ultime4: String,
}

/// Percorso con l'auto propria (una riga della nota spese).
#[derive(Debug, Clone, PartialEq)]
pub struct Percorso {
    pub uuid: String,
    pub trasferta: String,
    pub giorno: Data,
    pub partenza: String,
    pub arrivo: String,
    /// Km di una andata (quelli scritti o confermati).
    pub km: u32,
    pub andata_ritorno: bool,
    pub veicolo: String,
    pub motivo: String,
    /// Km proposti dal calcolo della strada (0: non calcolati).
    pub km_suggeriti: u32,
}

impl Percorso {
    pub fn nuovo(trasferta: &str, giorno: Data) -> Percorso {
        Percorso {
            uuid: String::new(),
            trasferta: trasferta.to_string(),
            giorno,
            partenza: String::new(),
            arrivo: String::new(),
            km: 0,
            andata_ritorno: false,
            veicolo: String::new(),
            motivo: String::new(),
            km_suggeriti: 0,
        }
    }

    /// Km da rimborsare (andata e ritorno contano doppio).
    pub fn km_totali(&self) -> u32 {
        if self.andata_ritorno { self.km * 2 } else { self.km }
    }

    /// Importo in centesimi di euro con la tariffa data.
    pub fn centesimi(&self, euro_km_10000: i64) -> i64 {
        (self.km_totali() as i64 * euro_km_10000 + 50) / 100
    }
}
