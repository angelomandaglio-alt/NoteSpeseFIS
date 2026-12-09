//! Dati della spesa ricavati dal **testo** di uno scontrino (letto con l'OCR:
//! Tesseract sul PC, il lettore di Android sul telefono).
//!
//! Il testo letto dalle foto ha errori ("Tetal £69 .08", "30 Wav 2028"),
//! quindi ogni dato si cerca in più modi e si sceglie il candidato più
//! credibile:
//!
//! * **totale**: righe con le parole del totale nelle lingue dei paesi dove
//!   si va (TOTALE, TOTAL, ИТОГО, المجموع, कुल, 合計…), tollerando una
//!   lettera sbagliata; escluse le righe di IVA, subtotale, resto. Se manca,
//!   subtotale + servizio (segnato come incerto);
//! * **data**: tutti i formati (30/11/26, 30-11-2026, 30 Nov 2026,
//!   2026年11月30日…), preferendo quelle dentro il periodo della trasferta;
//! * **ora**, **valuta** (simboli e codici, altrimenti quella del paese),
//!   **esercente**, **partita IVA**, **categoria** (parole chiave della
//!   tabella delle categorie, più quelle già note), **ricevuta della carta**.
//!
//! Si possono passare più letture della stessa foto (per esempio in grigio e
//! in bianco e nero): i candidati si raccolgono da tutte.
//!
//! Il risultato è una proposta ([`DatiQr`], la stessa struttura del QR):
//! quello che manca lo scrive chi compila la spesa.

use crate::data::Data;
use crate::modelli::Millesimi;
use crate::qr_fiscale::DatiQr;

/// Cosa si sa già quando si legge lo scontrino.
#[derive(Debug, Clone, Default)]
pub struct Contesto {
    /// Paese della spesa (ISO) e la sua valuta.
    pub paese: String,
    pub valuta: String,
    /// Periodo della trasferta (la data dello scontrino di solito è lì dentro).
    pub dal: Option<Data>,
    pub al: Option<Data>,
    /// Categorie: (nome, parole chiave separate da spazi).
    pub categorie: Vec<(String, String)>,
    /// Oggi: uno scontrino non può essere del futuro (scarta le date lette male).
    pub oggi: Option<Data>,
}

/// Valute con i loro segni sugli scontrini (in maiuscolo).
const SEGNI: &[(&str, &[&str])] = &[
    ("EUR", &["€", "EUR", "EURO"]),
    ("GBP", &["£", "GBP"]),
    ("USD", &["US$", "USD"]),
    ("RUB", &["₽", "RUB", "РУБ", "Р."]),
    ("BYN", &["BYN"]),
    ("INR", &["₹", "INR", "RS.", "RS "]),
    ("JPY", &["¥", "円", "JPY"]),
    ("CNY", &["元", "CNY", "RMB"]),
    ("SAR", &["SAR", "ر.س", "﷼"]),
    ("AED", &["AED", "د.إ"]),
    ("CHF", &["CHF"]),
    ("PLN", &["PLN", "ZŁ"]),
    ("SEK", &["SEK"]),
    ("NOK", &["NOK"]),
    ("DKK", &["DKK"]),
    ("CZK", &["CZK", "KČ"]),
    ("TRY", &["TRY", "₺"]),
    ("BRL", &["R$", "BRL"]),
    ("MXN", &["MXN"]),
    ("CAD", &["CAD", "C$"]),
];

/// Parole del totale, con il loro peso (3 = sicuramente il totale da pagare).
const TOTALE: &[(&str, u8)] = &[
    ("TOTALE COMPLESSIVO", 3),
    ("GRAND TOTAL", 3),
    ("TOTAL DUE", 3),
    ("AMOUNT DUE", 3),
    ("BALANCE DUE", 3),
    ("TOTAL A PAGAR", 3),
    ("TOTAL TTC", 3),
    ("К ОПЛАТЕ", 3),
    ("ИТОГО", 3),
    // cirillico letto come lettere latine (lettore del telefono): «MTOrO K OnNATE»
    ("K ONNATE", 3),
    ("K OHNATE", 3),
    ("MTORO", 2),
    ("NTORO", 2),
    ("المبلغ الإجمالي", 3),
    ("الإجمالي", 3),
    ("الاجمالي", 3),
    ("اجمالي", 3),
    ("المجموع", 3),
    ("कुल राशि", 3),
    ("総合計", 3),
    ("お会計", 3),
    ("合計", 2),
    ("कुल", 2),
    ("ИТОГ", 2),
    ("ВСЕГО", 2),
    ("TOTALE", 2),
    ("TOTAL", 2),
    ("SUMME", 2),
    ("GESAMT", 2),
    ("IMPORTE", 1),
    ("TOTAAL", 2),
    ("IMPORTO PAGATO", 1),
    ("PAGATO", 1),
    ("AMOUNT", 1),
    ("MONTANT", 1),
    ("BETRAG", 1),
    ("СУММА", 1),
];

/// Righe che hanno un importo ma non sono il totale.
const NON_TOTALE: &[&str] = &[
    "SUBTOTAL",
    "SUB TOTAL",
    "SUB-TOTAL",
    "SUBTOTALE",
    "DI CUI",
    "IVA ",
    "VAT",
    "TAX",
    "TVA",
    "MWST",
    "НДС",
    "RESTO",
    "CHANGE",
    "СДАЧА",
    // НДС e СДАЧА letti come lettere latine
    "HAC:",
    "HAC ",
    "CNAYA",
    "CDAYA",
    "SCONTO",
    "DISCOUNT",
    "ضريبة",
    "小計",
    "消費税",
    "内税",
    "SERVICE",
    "SERVIZIO",
    "TIP",
    "MANCIA",
    "IMPONIBILE",
    "NETTO",
    "NET ",
];

/// Parole che dicono "ricevuta della carta" (POS).
const CARTA: &[&str] = &[
    "VISA",
    "MASTERCARD",
    "MAESTRO",
    "AMEX",
    "AMERICAN EXPRESS",
    "PAN",
    "A.ID",
    "AID",
    "TRANSAZIONE AUTORIZZATA",
    "APPROVED",
    "APPROVATA",
    "AUTORIZZATA",
    "CONTACTLESS",
    "STAN",
    "TML",
    "AUT.",
    "AUTH",
    "CARDHOLDER",
    "TERMINAL",
    "ACQUISTO",
    "PURCHASE",
    "CHIP",
    "PIN VERIFIED",
    "ОДОБРЕНО",
    "КАРТА",
];

/// Parole chiave in più per le categorie già note (oltre a quelle della tabella).
const CATEGORIE_NOTE: &[(&str, &str)] = &[
    ("Pranzo", "trattoria pizzeria osteria pub bar cafe caffè coffee table covers bistro grill tavolo coperti ресторан кафе مطعم レストラン"),
    ("Cena", "trattoria pizzeria osteria pub bar cafe caffè table covers bistro grill tavolo coperti ресторан кафе مطعم レストラン"),
    ("Alimentari", "tesco sainsbury asda aldi lidl coop conad esselunga carrefour spar morrisons waitrose пятерочка магнит"),
    ("Carburante", "petrol diesel benzina gasolio litri litres liters pump pompa esso shell agip eni q8 азс бензин"),
    ("Trasporto", "railway rail trainline trenitalia italo metro subway taxi cab bolt uber такси"),
    ("Pedaggi e parcheggi", "parking park parcheggio autostrada telepass toll pedaggio"),
    ("Alloggio", "hotel inn lodge albergo room camera nights notti check-in гостиница отель فندق ホテル"),
    ("Farmacia", "boots pharmacy chemist farmacia apotheke аптека صيدلية 薬局"),
    ("Strumenti e attrezzatura", "screwfix toolstation b&q ferramenta brico leroy wurth würth rs components"),
    ("Lavanderia", "laundry lavanderia wash"),
];

fn maiuscolo(s: &str) -> String {
    s.to_uppercase()
}

/// Distanza di modifica (per tollerare una lettera sbagliata dell'OCR).
fn distanza(a: &[char], b: &[char]) -> usize {
    let mut prec: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prec[j] + (ca != cb) as usize)
                .min(prec[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prec = cur;
    }
    prec[b.len()]
}

/// La riga contiene la parola (o la frase), anche con una lettera sbagliata
/// se la parola è lunga almeno 5 lettere.
fn contiene_parola(riga: &str, parola: &str) -> bool {
    if riga.contains(parola) {
        return true;
    }
    let p: Vec<char> = parola.chars().collect();
    if p.len() < 5 || parola.contains(' ') {
        return false;
    }
    riga.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .any(|w| {
            let w: Vec<char> = w.chars().collect();
            w.len().abs_diff(p.len()) <= 1 && distanza(&w, &p) <= 1
        })
}

/// Toglie gli spazi messi dall'OCR intorno ai separatori dei numeri:
/// «69 .08» → «69.08», «11 , 40» → «11,40».
fn compatta_numeri(riga: &str) -> String {
    let c: Vec<char> = riga.chars().collect();
    let mut o = String::with_capacity(riga.len());
    for i in 0..c.len() {
        if c[i] == ' ' {
            let prima = o.trim_end().chars().last();
            let dopo = c[i + 1..].iter().find(|x| **x != ' ').copied();
            let sep = |x: Option<char>| matches!(x, Some('.') | Some(','));
            let cifra = |x: Option<char>| x.is_some_and(|x| x.is_ascii_digit());
            if (cifra(prima) && sep(dopo)) || (sep(prima) && cifra(dopo) && o.trim_end().len() >= 2)
            {
                continue;
            }
        }
        o.push(c[i]);
    }
    o
}

/// Importi in una riga (in millesimi), nell'ordine. Con `interi` anche i
/// numeri senza decimali (valute come lo yen).
fn importi(riga: &str, interi: bool) -> Vec<Millesimi> {
    let riga = compatta_numeri(riga);
    let mut out = Vec::new();
    let c: Vec<char> = riga.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let inizio = i;
        while i < c.len()
            && (c[i].is_ascii_digit()
                || ((c[i] == '.' || c[i] == ',') && i + 1 < c.len() && c[i + 1].is_ascii_digit()))
        {
            i += 1;
        }
        let t: String = c[inizio..i].iter().collect();
        // date e ore non sono importi
        let dopo = c.get(i).copied();
        let prima = if inizio > 0 {
            c.get(inizio - 1).copied()
        } else {
            None
        };
        if matches!(dopo, Some(':') | Some('/'))
            || matches!(prima, Some(':') | Some('/') | Some('-')) && t.len() <= 2
        {
            continue;
        }
        let sep = t.rfind(['.', ',']);
        let v = match sep {
            Some(k) if t.len() - k - 1 == 2 => {
                let intera: String = t[..k].chars().filter(|x| x.is_ascii_digit()).collect();
                let separatori = t[..k].chars().filter(|x| !x.is_ascii_digit()).count();
                // migliaia con un solo tipo di separatore, a gruppi di 3
                if separatori > 0 && !t[..k].split(['.', ',']).skip(1).all(|g| g.len() == 3) {
                    continue;
                }
                intera
                    .parse::<i64>()
                    .ok()
                    .zip(t[k + 1..].parse::<i64>().ok())
                    .map(|(a, b)| a * 1000 + b * 10)
            }
            Some(k) if interi && t.len() - k - 1 == 3 => t
                .chars()
                .filter(|x| x.is_ascii_digit())
                .collect::<String>()
                .parse::<i64>()
                .ok()
                .map(|v| v * 1000),
            None if interi && !t.is_empty() && t.len() <= 7 => {
                t.parse::<i64>().ok().map(|v| v * 1000)
            }
            _ => None,
        };
        if let Some(v) = v.filter(|v| *v > 0 && *v < 100_000_000_000) {
            out.push(v);
        }
    }
    out
}

const MESI: &[(&[&str], u32)] = &[
    (&["GEN", "JAN", "ENE", "JANV", "ЯНВ"], 1),
    (&["FEB", "FEV", "FÉV", "ФЕВ"], 2),
    (&["MAR", "MRZ", "MÄR", "МАР"], 3),
    (&["APR", "ABR", "AVR", "АПР"], 4),
    (&["MAG", "MAY", "MAI", "MAYO", "МАЯ", "МАЙ"], 5),
    (&["GIU", "JUN", "JUIN", "ИЮН"], 6),
    (&["LUG", "JUL", "JUIL", "ИЮЛ"], 7),
    (&["AGO", "AUG", "AOÛ", "AOU", "АВГ"], 8),
    (&["SET", "SEP", "СЕН"], 9),
    (&["OTT", "OCT", "OKT", "ОКТ"], 10),
    (&["NOV", "НОЯ"], 11),
    (&["DIC", "DEC", "DEZ", "DIC", "ДЕК"], 12),
];

fn mese_da_nome(p: &str) -> Option<u32> {
    let p = p.trim_end_matches('.');
    if p.chars().count() < 3 {
        return None;
    }
    let tre: String = p.chars().take(3).collect();
    MESI.iter()
        .find(|(nomi, _)| {
            nomi.iter()
                .any(|n| n.chars().take(3).collect::<String>() == tre)
        })
        .map(|(_, m)| *m)
}

fn anno(a: u32) -> Option<i32> {
    match a {
        0..=99 => Some(2000 + a as i32),
        1990..=2100 => Some(a as i32),
        _ => None,
    }
}

/// Anni possibili per un anno letto: quello letto se va bene, altrimenti
/// quelli con una cifra cambiata («2826» → 2026).
fn anni(t: &str) -> Vec<i32> {
    let n: u32 = t.parse().unwrap_or(0);
    if t.len() == 4 {
        if let Some(a) = anno(n).filter(|a| *a >= 2000) {
            return vec![a];
        }
        return varianti(t).iter().filter_map(|v| v.parse::<u32>().ok()).filter_map(anno).filter(|a| *a >= 2000).collect();
    }
    anno(n).into_iter().collect()
}

/// Cifre che l'OCR confonde spesso (per correggere date impossibili).
const SIMILI: &[(char, &[char])] = &[
    ('0', &['8', '6', '9']),
    ('1', &['7', '4']),
    ('3', &['8', '9', '5']),
    ('4', &['1']),
    ('5', &['6', '3', '8']),
    ('6', &['5', '8', '0']),
    ('7', &['1']),
    ('8', &['3', '0', '6', '9']),
    ('9', &['3', '8', '0']),
];

/// Varianti di un numero con una cifra cambiata (quelle che l'OCR confonde).
fn varianti(n: &str) -> Vec<String> {
    let mut v = Vec::new();
    for (i, c) in n.char_indices() {
        if let Some((_, alt)) = SIMILI.iter().find(|(x, _)| *x == c) {
            for a in alt.iter() {
                let mut s = n.to_string();
                s.replace_range(i..i + 1, &a.to_string());
                v.push(s);
            }
        }
    }
    v
}

/// Date trovate in una riga; con `correggi` anche quelle impossibili rese
/// possibili cambiando una cifra del giorno («90 Nov» → «30 Nov»).
fn date_riga_corrette(riga: &str) -> Vec<Data> {
    let r = maiuscolo(riga);
    let parti: Vec<&str> = r
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .collect();
    let mut out = Vec::new();
    for (k, p) in parti.iter().enumerate() {
        let Some(m) = mese_da_nome(p) else { continue };
        let (Some(g), Some(a)) = (
            k.checked_sub(1).map(|i| parti[i].trim_end_matches('.')),
            parti
                .get(k + 1)
                .and_then(|x| x.parse::<u32>().ok())
                .and_then(anno),
        ) else {
            continue;
        };
        if g.parse::<u32>()
            .ok()
            .and_then(|g| Data::new(a, m, g))
            .is_some()
        {
            continue;
        }
        for v in varianti(g) {
            if let Some(d) = v.parse::<u32>().ok().and_then(|g| Data::new(a, m, g)) {
                out.push(d);
            }
        }
    }
    // «9112-2026» (giorno e mese attaccati) o «OI 12-2026» (giorno staccato):
    // l'OCR ha perso un separatore; il giorno si ricava dalle cifre prima
    for (k, p) in parti.iter().enumerate() {
        let campi: Vec<&str> = p.split(['/', '-', '.']).collect();
        if campi.len() != 2
            || campi[1].len() != 4
            || campi[0].is_empty()
            || !campi.iter().all(|c| c.chars().all(|x| x.is_ascii_digit()))
        {
            continue;
        }
        let anni_letti = anni(campi[1]);
        if anni_letti.is_empty() {
            continue;
        }
        let (g, m) = match campi[0].len() {
            2 => {
                // giorno nella parola prima (lettere simili a cifre comprese)
                let Some(prima) = k.checked_sub(1).map(|i| cifre_simili(parti[i])) else {
                    continue;
                };
                // due cifre: un «|» da solo è il bordo dello scontrino, non un giorno
                if prima.len() < 2 {
                    continue;
                }
                (prima[prima.len() - 2..].to_string(), campi[0])
            }
            3 | 4 => (
                campi[0][..campi[0].len() - 2].to_string(),
                &campi[0][campi[0].len() - 2..],
            ),
            _ => continue,
        };
        let Ok(m) = m.parse::<u32>() else { continue };
        if g.is_empty() || !g.chars().all(|c| c.is_ascii_digit()) || !(1..=12).contains(&m) {
            continue;
        }
        for &a in &anni_letti {
            match g.parse::<u32>().ok().and_then(|g| Data::new(a, m, g)) {
                Some(d) => out.push(d),
                None => {
                    for v in varianti(&g) {
                        if let Some(d) = v.parse::<u32>().ok().and_then(|g| Data::new(a, m, g)) {
                            out.push(d);
                        }
                    }
                }
            }
        }
    }
    for p in &parti {
        let campi: Vec<&str> = p.split(['/', '-', '.']).collect();
        if campi.len() == 3
            && campi[2].len() >= 2
            && campi
                .iter()
                .all(|c| !c.is_empty() && c.len() <= 4 && c.chars().all(|x| x.is_ascii_digit()))
            && campi[0].len() <= 2
        {
            let m = campi[1].parse::<u32>().unwrap_or(0);
            // anno letto male («2826»): si provano gli anni con una cifra cambiata
            let corretto = anno(campi[2].parse().unwrap_or(0)).filter(|a| campi[2].len() < 4 || *a >= 2000).is_none();
            for a in anni(campi[2]) {
                match campi[0].parse::<u32>().ok().and_then(|g| Data::new(a, m, g)) {
                    Some(d) if corretto => out.push(d),
                    Some(_) => {}
                    None => {
                        for v in varianti(campi[0]) {
                            if let Some(d) = v.parse::<u32>().ok().and_then(|g| Data::new(a, m, g)) {
                                out.push(d);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// Nelle «parole» che sembrano date o ore (cifre con - . / :) le lettere che
/// l'OCR scambia per cifre tornano cifre: «О1-12-2О26» (O cirillica) → «01-12-2026».
fn numeri_simili(riga: &str) -> String {
    riga.split(' ')
        .map(|t| {
            let cifre = t.chars().filter(|c| c.is_ascii_digit()).count();
            let sep = t.chars().any(|c| matches!(c, '-' | '.' | '/' | ':'));
            if cifre < 3 || !sep {
                return t.to_string();
            }
            t.chars()
                // solo le lettere che somigliano davvero a cifre (non «DATA:30/11»)
                .map(|c| match c {
                    'O' | 'o' | 'О' | 'о' => '0',
                    'l' | 'I' | '|' | 'і' | 'І' => '1',
                    'З' | 'з' => '3',
                    'Ч' | 'ч' => '4',
                    'б' => '6',
                    c => c,
                })
                .collect()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Una parola corta letta al posto di cifre («OI» → «01»): lettere simili
/// a cifre convertite, il resto tolto.
fn cifre_simili(t: &str) -> String {
    t.chars()
        .filter_map(|c| match c {
            'O' | 'o' | 'О' | 'о' | 'D' => Some('0'),
            'l' | 'I' | '|' | 'і' | 'І' | 'i' | '!' => Some('1'),
            'З' | 'з' => Some('3'),
            'Ч' | 'ч' => Some('4'),
            'б' => Some('6'),
            c if c.is_ascii_digit() => Some(c),
            _ => None,
        })
        .collect()
}

/// Date trovate in una riga.
fn date_riga(riga: &str) -> Vec<Data> {
    let r = maiuscolo(riga);
    let mut out = Vec::new();
    // giapponese/cinese: 2026年11月30日
    if let Some(i) = r.find('年') {
        let a: String = r[..i]
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let resto = &r[i + '年'.len_utf8()..];
        if let Some(j) = resto.find('月') {
            let m: String = resto[..j].chars().filter(|c| c.is_ascii_digit()).collect();
            let g: String = resto[j + '月'.len_utf8()..]
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == ' ')
                .filter(|c| c.is_ascii_digit())
                .collect();
            if let (Ok(a), Ok(m), Ok(g)) = (a.parse::<u32>(), m.parse::<u32>(), g.parse::<u32>()) {
                if let Some(d) = anno(a).and_then(|a| Data::new(a, m, g)) {
                    out.push(d);
                }
            }
        }
    }
    // a parole e numeri
    let parti: Vec<&str> = r
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|p| !p.is_empty())
        .collect();
    for (k, p) in parti.iter().enumerate() {
        // 30/11/2026, 30-11-26, 30.11.2026, 2026-11-30
        let campi: Vec<&str> = p.split(['/', '-', '.']).collect();
        if campi.len() == 3
            && campi
                .iter()
                .all(|c| !c.is_empty() && c.len() <= 4 && c.chars().all(|x| x.is_ascii_digit()))
        {
            let n: Vec<u32> = campi.iter().map(|c| c.parse().unwrap_or(0)).collect();
            let d = if campi[0].len() == 4 {
                Data::new(n[0] as i32, n[1], n[2])
            } else {
                anno(n[2])
                    .and_then(|a| Data::new(a, n[1], n[0]).or_else(|| Data::new(a, n[0], n[1])))
            };
            if let Some(d) = d {
                out.push(d);
            }
        }
        // 30 NOV 2026, 30 NOVEMBRE 2026
        if let Some(m) = mese_da_nome(p) {
            let g = k
                .checked_sub(1)
                .and_then(|i| parti[i].trim_end_matches('.').parse::<u32>().ok());
            let a = parti
                .get(k + 1)
                .and_then(|x| x.trim_end_matches('.').parse::<u32>().ok());
            // NOV 30 2026 (inglese americano)
            let g2 = parti.get(k + 1).and_then(|x| x.parse::<u32>().ok());
            let a2 = parti.get(k + 2).and_then(|x| x.parse::<u32>().ok());
            if let (Some(g), Some(a)) = (g, a.and_then(anno)) {
                if let Some(d) = Data::new(a, m, g) {
                    out.push(d);
                }
            } else if let (Some(g), Some(a)) = (g2, a2.and_then(anno)) {
                if let Some(d) = Data::new(a, m, g) {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// Ore (hh:mm) trovate in una riga, in minuti.
fn ore_riga(riga: &str) -> Vec<u32> {
    let c: Vec<char> = riga.chars().collect();
    let mut out = Vec::new();
    for i in 1..c.len().saturating_sub(2) {
        if (c[i] == ':' || c[i] == ';')
            && c[i - 1].is_ascii_digit()
            && c[i + 1].is_ascii_digit()
            && c[i + 2].is_ascii_digit()
        {
            let h1 = if i >= 2 && c[i - 2].is_ascii_digit() {
                c[i - 2].to_digit(10).unwrap()
            } else {
                0
            };
            let h = h1 * 10 + c[i - 1].to_digit(10).unwrap();
            let m = c[i + 1].to_digit(10).unwrap() * 10 + c[i + 2].to_digit(10).unwrap();
            // non dopo una cifra in più (non è un orario)
            if i >= 3 && c[i - 3].is_ascii_digit() {
                continue;
            }
            if h < 24 && m < 60 {
                out.push(h * 60 + m);
            }
        }
    }
    out
}

fn decimali_zero(valuta: &str) -> bool {
    matches!(valuta, "JPY" | "KRW" | "VND" | "CLP" | "ISK")
}

/// Quante volte c'è il segno di una valuta. Un simbolo (€, £, ₽…) conta solo
/// accanto a un importo con i decimali («£52.00», «12,50 €»): nei codici
/// stampati in fondo («УИ €70B746…», «£760») l'OCR scambia lettere per simboli.
fn conta_segno(tutto: &str, segno: &str) -> usize {
    if segno.chars().any(|c| c.is_alphabetic()) && segno.chars().count() > 1 {
        return tutto.matches(segno).count();
    }
    // yen e simili: importi senza decimali
    let interi = matches!(segno, "¥" | "円" | "₩");
    let importo = |t: &str| {
        let t = t.trim_matches(|c: char| matches!(c, '|' | '.' | ',' | ':' | ';' | '(' | ')' | '*' | '=' | '-'));
        let c: Vec<char> = t.chars().collect();
        if interi {
            return c.iter().filter(|x| x.is_ascii_digit()).count() >= 2 && c.iter().all(|x| x.is_ascii_digit() || *x == ',');
        }
        c.len() >= 4
            && c.iter().all(|x| x.is_ascii_digit() || matches!(x, '.' | ',' | ' ' | '\''))
            && matches!(c[c.len() - 3], '.' | ',')
            && c[c.len() - 2..].iter().all(|x| x.is_ascii_digit())
    };
    tutto
        .lines()
        .map(|riga| {
            let mut n = 0;
            for (i, _) in riga.match_indices(segno) {
                let dopo = &riga[i + segno.len()..];
                let prima = &riga[..i];
                let dopo_t = dopo.trim_start().split_whitespace().next().unwrap_or("");
                let prima_t = prima.trim_end().split_whitespace().last().unwrap_or("");
                // attaccato a lettere e cifre: un codice, non un importo
                let attaccato = |t: &str| t.chars().any(|c| c.is_alphabetic());
                if (importo(dopo_t) && !attaccato(dopo_t)) || (importo(prima_t) && !attaccato(prima_t)) {
                    n += 1;
                }
            }
            n
        })
        .sum()
}

/// Estrae i dati da uno o più testi letti dalla stessa foto.
pub fn estrai(testi: &[&str], ctx: &Contesto) -> DatiQr {
    let righe: Vec<String> = testi
        .iter()
        .flat_map(|t| t.lines())
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let maiusc: Vec<String> = righe.iter().map(|r| maiuscolo(r)).collect();
    let tutto = maiusc.join("\n");

    // ---- valuta ----
    let mut conta: Vec<(&str, usize)> = SEGNI
        .iter()
        .map(|(v, segni)| {
            (
                *v,
                segni
                    .iter()
                    .map(|s| conta_segno(&tutto, s))
                    .sum::<usize>(),
            )
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    // segno da solo nella riga del totale, con l'importo a capo («IMPORTO €»,
    // anche letto «INPORTO»): conta come il segno accanto all'importo
    const RIGA_TOTALE: &[&str] = &["IMPORTO", "INPORTO", "IMP0RTO", "TOTALE", "TOTAL", "AMOUNT", "BETRAG", "MONTANT", "ИТОГО"];
    for riga in &maiusc {
        if riga.chars().any(|c| c.is_ascii_digit()) || !RIGA_TOTALE.iter().any(|k| riga.contains(k)) {
            continue;
        }
        let parole: Vec<&str> = riga.split_whitespace().collect();
        for (v, segni) in SEGNI.iter() {
            if parole.iter().any(|w| segni.iter().any(|s| w.trim_matches(|c: char| c == ':' || c == '.') == *s || (s.chars().count() == 1 && w.ends_with(s)))) {
                match conta.iter_mut().find(|(x, _)| x == v) {
                    Some(c) => c.1 += 1,
                    None => conta.push((*v, 1)),
                }
            }
        }
    }
    // il dollaro da solo: quello del paese se ha un dollaro, altrimenti USD
    let dollari = tutto.matches('$').count().saturating_sub(
        tutto.matches("US$").count() + tutto.matches("R$").count() + tutto.matches("C$").count(),
    );
    if dollari > 0 {
        let v = if matches!(
            ctx.valuta.as_str(),
            "USD" | "CAD" | "AUD" | "MXN" | "SGD" | "HKD" | "NZD"
        ) {
            ctx.valuta.as_str()
        } else {
            "USD"
        };
        conta.push((v, dollari));
    }
    // il rublo bielorusso si scrive come quello russo
    if ctx.valuta == "BYN" {
        for c in conta.iter_mut() {
            if c.0 == "RUB" {
                c.0 = "BYN";
            }
        }
    }
    conta.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then((b.0 == ctx.valuta).cmp(&(a.0 == ctx.valuta)))
    });
    // il paese dallo scontrino (codici fiscali e città): decide anche la
    // valuta, se non è scritta (o se è il rublo, che è anche bielorusso)
    let paese_letto = paese_dal_testo(&tutto);
    let valuta = match (conta.first(), paese_letto) {
        (Some(c), Some((_, v))) if c.0 == "RUB" && v == "BYN" => v.to_string(),
        (Some(c), _) => c.0.to_string(),
        (None, Some((_, v))) => v.to_string(),
        (None, None) => ctx.valuta.clone(),
    };
    let interi = decimali_zero(&valuta);

    // ---- totale ----
    let mut candidati: Vec<(u8, Millesimi)> = Vec::new();
    for (i, r) in maiusc.iter().enumerate() {
        if NON_TOTALE.iter().any(|n| r.contains(n))
            && !r.contains("COMPLESSIVO")
            && !r.contains("INCL")
        {
            continue;
        }
        let Some(peso) = TOTALE
            .iter()
            .filter(|(p, _)| contiene_parola(r, p))
            .map(|(_, w)| *w)
            .max()
        else {
            continue;
        };
        let mut v = importi(r, interi);
        if v.is_empty() {
            // l'importo sulla riga dopo, se non è la riga di un'altra cosa (IVA, resto…)
            if let Some(n) = maiusc.get(i + 1) {
                let altra = NON_TOTALE.iter().any(|x| n.contains(x))
                    || TOTALE.iter().any(|(p, _)| contiene_parola(n, p));
                if !altra {
                    v = importi(n, interi);
                }
            }
        }
        if let Some(x) = v.last() {
            candidati.push((peso, *x));
        }
    }
    let mut incerto = false;
    let mut totale = candidati
        .iter()
        .max_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|c| c.1);
    if totale.is_none() {
        // subtotale + servizio
        let trova = |parole: &[&str]| -> Option<Millesimi> {
            maiusc
                .iter()
                .find(|r| parole.iter().any(|p| contiene_parola(r, p)))
                .and_then(|r| importi(r, interi).last().copied())
        };
        if let Some(sub) = trova(&["SUBTOTAL", "SUBTOTALE", "SUB TOTAL"]) {
            totale = Some(sub + trova(&["SERVICE", "SERVIZIO"]).unwrap_or(0));
            incerto = true;
        }
    }
    if totale.is_none() {
        // l'importo più alto scritto con la valuta (ricevute della carta: «11,40 EUR»)
        let segni: Vec<&str> = SEGNI
            .iter()
            .filter(|(v, _)| *v == valuta)
            .flat_map(|(_, s)| s.iter().copied())
            .collect();
        totale = maiusc
            .iter()
            .filter(|r| {
                segni.iter().any(|s| r.contains(s)) && !NON_TOTALE.iter().any(|n| r.contains(n))
            })
            .flat_map(|r| importi(r, interi))
            .max();
        incerto = totale.is_some();
    }
    if totale.is_none() {
        // l'importo più alto dello scontrino, tolti IVA, resto e contanti dati
        const PAGAMENTO: &[&str] = &[
            "НАЛИЧН",
            "HANUYH",
            "HAЛИЧH",
            "CASH",
            "CONTANT",
            "TENDERED",
            "ESPÈCES",
            "EFECTIVO",
            "BARGELD",
            "SUMME BAR",
        ];
        let tutti: Vec<Millesimi> = maiusc
            .iter()
            // niente righe con percentuali (aliquote IVA) né l'IVA letta male («НАС», «HAC»)
            .filter(|r| {
                !NON_TOTALE.iter().any(|n| r.contains(n))
                    && !PAGAMENTO.iter().any(|n| r.contains(n))
                    && !r.contains('%')
                    && !["НАС", "HAC", "НДО"].iter().any(|n| r.contains(n))
            })
            .flat_map(|r| importi(r, interi))
            .collect();
        totale = tutti.iter().copied().max();
        // contanti dati e resto in colonna («74.00 … 75.00 1.00»): il più alto
        // è quello che hai dato, il totale è quello meno il resto
        if let Some(m) = totale {
            let resto = tutti.iter().copied().filter(|&r| r > 0 && r * 2 < m).find(|&r| tutti.contains(&(m - r)));
            if let Some(r) = resto {
                totale = Some(m - r);
            }
        }
        incerto = totale.is_some();
    }

    // ---- data e ora ----
    let righe_num: Vec<String> = righe.iter().map(|r| numeri_simili(r)).collect();
    let mut date: Vec<(Data, usize)> = Vec::new();
    for (i, r) in righe_num.iter().enumerate() {
        for d in date_riga(r) {
            date.push((d, i));
        }
    }
    let dentro = |d: &Data| match (ctx.dal, ctx.al) {
        (Some(a), Some(b)) => *d >= a.piu_giorni(-3) && *d <= b.piu_giorni(3),
        (Some(a), None) => *d >= a.piu_giorni(-3),
        _ => true,
    };
    let lontananza = |d: &Data| -> i64 {
        match ctx.dal {
            Some(a) if *d < a => a.giorni() - d.giorni(),
            _ => match ctx.al {
                Some(b) if *d > b => d.giorni() - b.giorni(),
                _ => 0,
            },
        }
    };
    // date corrette (una cifra cambiata): solo se nessuna data giusta è nel periodo
    let mut corrette: Vec<(Data, usize)> = Vec::new();
    for (i, r) in righe_num.iter().enumerate() {
        for d in date_riga_corrette(r) {
            corrette.push((d, i));
        }
    }
    // niente date del futuro (cifre lette male: «31-12» invece di «01-12»)
    let passata = |d: &Data| ctx.oggi.map_or(true, |o| *d <= o);
    date.retain(|(d, _)| passata(d));
    corrette.retain(|(d, _)| passata(d));
    let vicina = |v: &[(Data, usize)]| {
        v.iter()
            .filter(|(d, _)| lontananza(d) < 400)
            .min_by_key(|(d, _)| lontananza(d))
            .copied()
    };
    // la data letta più volte (le riletture della riga sbagliano cifre
    // diverse), a parità la prima
    let volte = |d: &Data| date.iter().filter(|(x, _)| x == d).count();
    let scelta = date
        .iter()
        .filter(|(d, _)| dentro(d))
        .min_by_key(|(d, i)| (std::cmp::Reverse(volte(d)), *i))
        .copied()
        .or_else(|| {
            corrette
                .iter()
                .filter(|(d, _)| dentro(d) && ctx.dal.is_some())
                .min_by_key(|(_, i)| *i)
                .copied()
        })
        .or_else(|| vicina(&date))
        .or_else(|| vicina(&corrette));
    let data = scelta.map(|(d, _)| d);
    // l'ora sulla riga della data, altrimenti la prima trovata
    let ora = scelta
        .and_then(|(_, i)| ore_riga(&righe_num[i]).first().copied())
        .or_else(|| righe_num.iter().flat_map(|r| ore_riga(r)).next());

    // ---- partita IVA ----
    let partita_iva = maiusc.iter().find_map(|r| {
        for chiave in [
            "P.IVA",
            "P. IVA",
            "PARTITA IVA",
            "P.I.",
            "VAT NO",
            "VAT REG",
            "VAT NUMBER",
            "ИНН",
            "УНП",
            "GSTIN",
            "TRN",
            "NIF",
            "CIF",
            "UST-ID",
            "الرقم الضريبي",
        ] {
            if let Some(k) = r.find(chiave) {
                let dopo = &r[k + chiave.len()..];
                let v: String = dopo
                    .trim_start_matches(|c: char| {
                        c == ':' || c == ';' || c == '.' || c == ' ' || c == '#'
                    })
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == ' ')
                    .filter(|c| !c.is_whitespace())
                    .collect();
                if v.chars().filter(|c| c.is_ascii_digit()).count() >= 6 {
                    return Some(v);
                }
            }
        }
        None
    });

    // ---- esercente ----
    // ricevute del POS: in cima c'è la banca, l'esercente è dopo «Eser.»
    let dopo_eser = maiusc.iter().position(|m| {
        let m = m.trim();
        m.starts_with("ESER") || m.starts_with("MERCHANT") || m.starts_with("COMMERCANT")
    }).and_then(|i| {
        let r = righe[i].trim();
        // «Esercente: FARMACIA …» sulla stessa riga, altrimenti la riga dopo
        let stessa = r.split_once(':').map(|(_, d)| d.trim()).filter(|d| d.chars().filter(|c| c.is_alphabetic()).count() >= 4);
        stessa.map(String::from).or_else(|| righe.get(i + 1).map(|x| x.trim().to_string()))
    }).filter(|r| r.chars().filter(|c| c.is_alphabetic()).count() >= 4);
    let esercente = dopo_eser.or_else(|| esercente(testi));

    // ---- ricevuta della carta ----
    // solo se non è anche il documento fiscale (in Italia spesso sono insieme)
    const FISCALE: &[&str] = &[
        "DOCUMENTO",
        "SCONTRINO",
        "FISCALE",
        "IVA",
        "VAT",
        "TVA",
        "НДС",
        "GST",
        "INVOICE",
        "FATTURA",
        "КАССОВЫЙ",
    ];
    let segni_carta = CARTA.iter().filter(|p| tutto.contains(*p)).count();
    let ricevuta_carta = segni_carta >= 3
        && !FISCALE
            .iter()
            .any(|p| maiusc.iter().any(|r| contiene_parola(r, p)));

    // ---- categoria ----
    let categoria = categoria(&tutto, ctx, ora);

    DatiQr {
        carta: ultime_cifre_carta(&tutto),
        formato: "testo dello scontrino".into(),
        paese: paese_letto.map(|(p, _)| p.to_string()),
        data,
        ora,
        importo: totale,
        valuta: Some(valuta),
        esercente,
        partita_iva,
        iva: None,
        categoria,
        ricevuta_carta,
        importo_incerto: incerto,
    }
}

/// Ultime 4 cifre della carta stampate sulla ricevuta del POS, dopo le
/// cifre nascoste: «PAN ************6529», «****t**6828», «XXXX XXXX 1234».
pub fn ultime_cifre_carta(testo: &str) -> Option<String> {
    for riga in testo.lines() {
        let c: Vec<char> = riga.chars().collect();
        for i in 0..c.len() {
            // almeno 4 caratteri di copertura (* X x • ★), poi 4 cifre e basta
            if i + 4 > c.len() || !c[i..i + 4].iter().all(|x| x.is_ascii_digit()) {
                continue;
            }
            if c.get(i + 4).is_some_and(|x| x.is_ascii_digit()) || (i > 0 && c[i - 1].is_ascii_digit()) {
                continue;
            }
            let prima: String = c[..i].iter().collect();
            let coperti = prima.chars().rev().take(20).filter(|x| matches!(x, '*' | 'X' | 'x' | '•' | '★' | '#' | '∗')).count();
            if coperti >= 4 {
                return Some(c[i..i + 4].iter().collect());
            }
        }
    }
    None
}

/// Paese (e valuta) riconosciuti dal testo: codici fiscali, città, nomi.
fn paese_dal_testo(tutto: &str) -> Option<(&'static str, &'static str)> {
    const SEGNI: &[(&str, &str, &[&str])] = &[
        (
            "BY",
            "BYN",
            &[
                "УНП",
                "МИНСК",
                "БЕЛАРУС",
                "BYN",
                "БРЕСТ",
                "ГОМЕЛ",
                "ГРОДН",
                "ВИТЕБСК",
                "МОГИЛ",
                // letti come lettere latine: УНП, МИНСК
                "VHN",
                "YHN",
                "MUHCK",
                "MNHCK",
            ],
        ),
        (
            "RU",
            "RUB",
            &[
                "ИНН",
                "РОССИ",
                "МОСКВА",
                "САНКТ-ПЕТЕРБУРГ",
                "ФНС",
                "ККТ",
                "ОФД",
            ],
        ),
        (
            "KZ",
            "KZT",
            &["БИН", "ҚАЗАҚ", "KZT", "ТЕНГЕ", "АЛМАТЫ", "АСТАНА"],
        ),
        (
            "SA",
            "SAR",
            &["المملكة العربية السعودية", "الرياض", "جدة", "الدمام"],
        ),
        ("AE", "AED", &["الإمارات", "DUBAI", "ABU DHABI", "دبي"]),
        (
            "IT",
            "EUR",
            &[
                "P.IVA",
                "PARTITA IVA",
                "DOCUMENTO COMMERCIALE",
                "TRANSAZIONE ESEGUIT",
                "TRANSAZIONE AUTORIZZAT",
                "OPERAZIONE ESEGUIT",
                "ESERCENTE",
                "ESER.",
            ],
        ),
        (
            "IN",
            "INR",
            &["GSTIN", "भारत", "MUMBAI", "DELHI", "BENGALURU", "CHENNAI"],
        ),
    ];
    let parole: Vec<&str> = tutto
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|w| !w.is_empty())
        .collect();
    SEGNI
        .iter()
        .map(|(p, v, segni)| {
            let n = segni
                .iter()
                .filter(|s| {
                    if s.chars().count() <= 4 {
                        parole.iter().any(|w| w == *s)
                    } else {
                        tutto.contains(*s)
                    }
                })
                .count();
            (*p, *v, n)
        })
        .filter(|x| x.2 > 0)
        .max_by_key(|x| x.2)
        .map(|(p, v, _)| (p, v))
}

/// Nome dell'esercente: tra le prime righe, quella più "da insegna". Con più
/// letture della stessa foto, la riga deve esserci (quasi uguale) in almeno
/// due: le scritte inventate dall'OCR su loghi e macchie cambiano ogni volta.
fn esercente(testi: &[&str]) -> Option<String> {
    let prime = |t: &str| -> Vec<String> {
        t.lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .take(12)
            .collect()
    };
    let letture: Vec<Vec<String>> = testi.iter().map(|t| prime(t)).collect();
    let simile = |a: &str, b: &str| {
        let (a, b): (Vec<char>, Vec<char>) = (
            a.to_uppercase().chars().collect(),
            b.to_uppercase().chars().collect(),
        );
        let n = a.len().max(b.len()).max(1);
        distanza(&a, &b) * 10 <= n * 3
    };
    let confermata = |r: &str, k: usize| {
        letture.len() < 2
            || letture
                .iter()
                .enumerate()
                .any(|(j, l)| j != k && l.iter().any(|x| simile(x, r)))
    };
    // nome tra virgolette (ООО "Ромашка", фирма "Ясса"): è il nome vero
    let tra_virgolette = |r: &str| -> Option<String> {
        let a = r.find(['"', '«', '“'])?;
        let resto = &r[a + r[a..].chars().next()?.len_utf8()..];
        let b = resto.find(['"', '»', '”'])?;
        let nome = resto[..b].trim();
        (nome.chars().filter(|c| c.is_alphabetic()).count() >= 3).then(|| nome.to_string())
    };
    let virgolette: Vec<String> = letture
        .iter()
        .flat_map(|l| l.iter().filter_map(|r| tra_virgolette(r)))
        .collect();
    if let Some(n) = virgolette
        .iter()
        .find(|n| letture.len() < 2 || virgolette.iter().filter(|m| simile(m, n)).count() >= 2)
    {
        return Some(n.clone());
    }
    letture.iter().enumerate().find_map(|(k, righe)| {
        let maiusc: Vec<String> = righe.iter().map(|r| maiuscolo(r)).collect();
        let righe: Vec<String> = righe
            .iter()
            .map(|r| {
                if confermata(r, k) {
                    r.clone()
                } else {
                    String::new()
                }
            })
            .collect();
        esercente_righe(&righe, &maiusc)
    })
}

fn esercente_righe(righe: &[String], maiusc: &[String]) -> Option<String> {
    const NO: &[&str] = &[
        "DOCUMENTO",
        "RICEVUTA",
        "SCONTRINO",
        "RECEIPT",
        "INVOICE",
        "FATTURA",
        "WELCOME",
        "BENVENUT",
        "TEL",
        "VIA ",
        "STREET",
        "DATE",
        "DATA",
        "TABLE",
        "TILL",
        "CASSA",
        "ORDER",
        "КАССОВЫЙ",
        "ЧЕК",
    ];
    let mut migliore: Option<(i32, String)> = None;
    for (i, (r, m)) in righe.iter().zip(maiusc).enumerate().take(8) {
        let lettere = r.chars().filter(|c| c.is_alphabetic()).count();
        let lung = r.chars().count();
        if lettere < 4 || (lettere as f32) < 0.6 * lung as f32 || NO.iter().any(|n| m.contains(n)) {
            continue;
        }
        // parole "vere": solo lettere (e apostrofo, &, punto), almeno 3, senza
        // maiuscole in mezzo alle minuscole (l'OCR sul logo dà «OCtubAvetta»)
        let buona = |w: &str| {
            let w = w.trim_matches(|c: char| c == ',' || c == '.' || c == ':');
            let lettere: Vec<char> = w.chars().filter(|c| c.is_alphabetic()).collect();
            lettere.len() >= 3
                && w.chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '\'' | '&' | '.' | '-'))
                && !lettere
                    .windows(2)
                    .any(|p| p[0].is_lowercase() && p[1].is_uppercase())
        };
        let parole: Vec<&str> = r.split_whitespace().collect();
        let buone = parole.iter().filter(|w| buona(w)).count();
        let cattive = parole
            .iter()
            .filter(|w| {
                !buona(w) && w.chars().count() > 1 && !w.chars().all(|c| c.is_ascii_digit())
            })
            .count();
        let societa = [
            "S.P.A", "SPA", "S.R.L", "SRL", "LTD", "LIMITED", "GMBH", "S.A.", "LLC", "PLC", "ООО",
            "АО ", "INC",
        ]
        .iter()
        .any(|s| m.contains(s));
        if buone == 0 || (cattive * 2 > buone && !societa) {
            continue;
        }
        let mut punti = 10 - i as i32 + buone as i32 - 2 * cattive as i32;
        if societa {
            punti += 6;
        }
        if migliore.as_ref().map_or(true, |(p, _)| punti > *p) {
            let pulito: String = r.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
            migliore = Some((punti, pulito));
        }
    }
    migliore.map(|(_, s)| s)
}

/// Categoria dalle parole chiave (della tabella e già note). Pranzo o cena
/// secondo l'ora (prima delle 16 pranzo).
fn categoria(tutto: &str, ctx: &Contesto, ora: Option<u32>) -> Option<String> {
    // parole che da sole dicono «pasto al tavolo» o «notte in albergo»
    const PASTO: &[&str] = &[
        "TABLE", "TAVOLO", "COVERS", "COPERTI", "COPERTO", "MANCIA", "GRATUITY",
    ];
    const NOTTE: &[&str] = &[
        "NIGHTS",
        "NOTTI",
        "PERNOTTAMENTO",
        "ROOM CHARGE",
        "CHECK-IN",
        "CHECK IN",
        "ARRIVAL",
        "DEPARTURE",
    ];
    let parole: Vec<&str> = tutto
        .split(|c: char| !c.is_alphanumeric() && c != '&' && c != '-')
        .filter(|w| !w.is_empty())
        .collect();
    let forti = |lista: &[&str]| lista.iter().filter(|p| tutto.contains(*p)).count() * 3;
    let mut punti: Vec<(String, usize)> = Vec::new();
    for (nome, chiavi) in &ctx.categorie {
        let note = CATEGORIE_NOTE
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(nome))
            .map(|(_, k)| *k)
            .unwrap_or("");
        let mut n = chiavi
            .split_whitespace()
            .chain(note.split_whitespace())
            .map(|k| k.to_uppercase())
            .filter(|k| parole.iter().any(|w| w == k))
            .count();
        let nome_m = nome.to_uppercase();
        if nome_m == "PRANZO" || nome_m == "CENA" {
            n += forti(PASTO);
        }
        if nome_m == "ALLOGGIO" {
            n += forti(NOTTE);
        }
        if n > 0 {
            punti.push((nome.clone(), n));
        }
    }
    punti.sort_by(|a, b| b.1.cmp(&a.1));
    let primo = punti.first()?.0.clone();
    let pasto = |n: &str| n.eq_ignore_ascii_case("pranzo") || n.eq_ignore_ascii_case("cena");
    if pasto(&primo) {
        let sera = ora.is_some_and(|o| o >= 16 * 60);
        let voluto = if sera { "cena" } else { "pranzo" };
        if let Some((n, _)) = punti.iter().find(|(n, _)| n.eq_ignore_ascii_case(voluto)) {
            return Some(n.clone());
        }
    }
    Some(primo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(paese: &str, valuta: &str) -> Contesto {
        Contesto {
            paese: paese.into(),
            valuta: valuta.into(),
            dal: Data::new(2026, 11, 30),
            al: Data::new(2026, 12, 11),
            categorie: vec![
                ("Pranzo".into(), "ristorante restaurant pranzo lunch".into()),
                ("Cena".into(), "ristorante restaurant cena dinner".into()),
                (
                    "Alimentari".into(),
                    "supermercato supermarket market".into(),
                ),
                (
                    "Carburante".into(),
                    "fuel benzina diesel shell esso bp".into(),
                ),
                ("Alloggio".into(), "hotel hilton marriott b&b".into()),
                ("Farmacia".into(), "pharmacy farmacia chemist".into()),
                ("Altro".into(), "".into()),
            ],
            oggi: None,
        }
    }

    #[test]
    fn pezzi() {
        assert_eq!(importi("Total £69 .08", false), vec![69_080]);
        assert_eq!(
            importi("TOTALE COMPLESSIVO 1.234,50", false),
            vec![1_234_500]
        );
        assert_eq!(importi("30-11-2026 07:51", false), Vec::<i64>::new());
        assert_eq!(importi("合計 ¥1,280", true), vec![1_280_000]);
        assert_eq!(
            date_riga("Rossell 30 Nov 2026 14:42"),
            vec![Data::new(2026, 11, 30).unwrap()]
        );
        assert_eq!(
            date_riga("DATA 30/11/26 ORA 07:52"),
            vec![Data::new(2026, 11, 30).unwrap()]
        );
        assert_eq!(
            date_riga("2026年11月30日 12:05"),
            vec![Data::new(2026, 11, 30).unwrap()]
        );
        assert_eq!(
            date_riga("Дата 30.11.2026"),
            vec![Data::new(2026, 11, 30).unwrap()]
        );
        assert_eq!(ore_riga("30-11-2026 07:51"), vec![7 * 60 + 51]);
        assert!(contiene_parola("TETAL £69.08", "TOTAL"));
        assert_eq!(
            date_riga_corrette("Rosae)| 90 Nov 2026 14:42"),
            vec![Data::new(2026, 11, 30).unwrap()]
        );
        assert_eq!(ore_riga("30-11-2026 07;51"), vec![7 * 60 + 51]);
        assert_eq!(
            numeri_simili("Кассир О1-12-2О26 19:5О:29"),
            "Кассир 01-12-2026 19:50:29"
        );
        assert_eq!(
            date_riga(&numeri_simili("_ О1-l2-2026 19:50")),
            vec![Data::new(2026, 12, 1).unwrap()]
        );
        assert_eq!(
            date_riga(&numeri_simili("DATA 30/11/26")),
            vec![Data::new(2026, 11, 30).unwrap()]
        );
        // separatore perso: giorno attaccato al mese o staccato
        assert!(date_riga_corrette("9112-2026 19:50:29").contains(&Data::new(2026, 12, 1).unwrap()));
        assert_eq!(
            date_riga_corrette("| OI 12-2026 19:50:29"),
            vec![Data::new(2026, 12, 1).unwrap()]
        );
        assert!(date_riga_corrette("| 12-2026 19:50:29").is_empty());
        assert_eq!(date_riga_corrette("OI 12-2826 19:50:29"), vec![Data::new(2026, 12, 1).unwrap()]);
        // simboli di valuta: solo accanto a un importo
        assert_eq!(conta_segno("TOTALE £52.00", "£"), 1);
        assert_eq!(conta_segno("TOTALE 12,50 €", "€"), 1);
        assert_eq!(conta_segno("A YW £760 76936075 €70B74693607F", "£") + conta_segno("УИ €70B74693607F", "€"), 0);
        assert_eq!(date_riga_corrette("01-12-2826 19:50:29"), vec![Data::new(2026, 12, 1).unwrap()]);
        assert!(!contiene_parola("TOTO 1", "TOTAL"));
    }

    /// Testo letto davvero da Tesseract sulla foto dello scontrino del San Carlo
    /// (due letture: in grigio e in bianco e nero).
    #[test]
    fn san_carlo() {
        let grigio = "A AN GAN Al\ndan Carlo Fiorentina Hale\nMarriott Hotel\nCheshire, WAIS 480\nTit] §\nRagae |] 30 Nov 2026 14:42\nTable: 17 ©: 2 Ace No: 6591\nNEW GUEST\nAllergen: NO\n| Still Water » DIS\né £22.95 2 Cra Lun = 45,90\n1 Lm Bruschetta Ro » 0,0\nSubtotal 61.40\nService 7.68\nFrom our family to yours it's great to\nwelcome you.\nWww .sancarlo.co.uk\nVAT No: 670 3115 65";
        let bianco_nero = "MANGANO |\nBan Carlo fforent fina Hole\nMarriott Hate]\nRene | 30 Wav 2028 14:42 ST,\n1 Still Water = 5.70\nSubtotal 61.40\nService 7.68\nTotal £69.08\nVAT No: 670 93115 65";
        let d = estrai(&[grigio, bianco_nero], &ctx("GB", "GBP"));
        assert_eq!(d.data, Data::new(2026, 11, 30));
        assert_eq!(d.ora, Some(14 * 60 + 42));
        assert_eq!(d.importo, Some(69_080));
        assert!(!d.importo_incerto);
        assert_eq!(d.valuta.as_deref(), Some("GBP"));
        assert_eq!(d.partita_iva.as_deref(), Some("670311565"));
        assert_eq!(
            d.categoria.as_deref(),
            Some("Pranzo"),
            "Marriott/table → pasto alle 14:42"
        );
        // solo la lettura in grigio: niente riga del totale → subtotale + servizio, incerto
        let d = estrai(&[grigio], &ctx("GB", "GBP"));
        assert_eq!(d.importo, Some(69_080));
        assert!(d.importo_incerto);
    }

    /// Testo letto da Tesseract sulla foto dello scontrino Autogrill (Linate).
    #[test]
    fn autogrill() {
        let t = "UD OlubAvelta\nUCUMENTO (pee Ry JALE\nSPREMUTA D'ARANCIA 10 00%\nPagament iv È lettronico\nImporto pagato\n30-11-2026 07:51\nDOCIMENTO N, 1448-0100\nRT 991EC015835\nVISA DETTAGLIO FORME di PAGAMENTO nes\ntel:+39 800 919038\nAUTOGRILL Uf\nAEROPORTO LINATE\n20054 SEGRATE\nDATA 30/11/26 ORA 07:52\n11,40 EUR\nTransazione Autorizzata\ntser,  300764000403039\nVisa Credi\nARRIVEDERCI E GRAZIE";
        let d = estrai(&[t], &ctx("IT", "EUR"));
        assert_eq!(d.data, Data::new(2026, 11, 30));
        assert_eq!(d.ora, Some(7 * 60 + 51));
        assert_eq!(d.importo, Some(11_400), "«11,40 EUR»");
        assert_eq!(d.valuta.as_deref(), Some("EUR"));
        assert!(
            !d.ricevuta_carta,
            "c'è anche il documento commerciale con l'IVA"
        );
        let pos = "NEXI\nACQUISTO\nVISA CONTACTLESS\nPAN ************6529\nSTAN 009130\nTRANSAZIONE AUTORIZZATA\nIMPORTO EUR 11,40";
        let d = estrai(&[pos], &ctx("IT", "EUR"));
        assert!(d.ricevuta_carta);
        assert_eq!(d.importo, Some(11_400));
    }

    /// Testo letto davvero da Tesseract (rus+eng) sullo scontrino di una
    /// farmacia di Minsk: il totale «74.00» è letto male nelle righe
    /// ИТОГО, quindi si prende l'importo più alto (incerto).
    #[test]
    fn minsk() {
        let t = "Общество с ограниченной\nответственностью\nПроизводственно коммерческая\naah \\\\ фирма \"Ясса\"\n3 Anteka №8 ПЯТОЙ. И\nг. Минск УЛ. Bae Tt by И.П. ,\nУНП 300240207 \"eH CKKO 319612747\nПлатежный документ\nЦена Кол-во Итого\nСекция 1. р\nМенсе капс. 580 мг №40 [упак.. |\n37.08 *2.006 74.00\nВ том числе НДС за.1 единицу:\n6.17, HAC 20%\nИТОГО . oe. A400\nИтого НДС: 12.33\nНАС 204, 12. ne\nИТОГО. К ОПЛАТЕ _ :\nНаличными:\na Кассир: Repnoei Е\n_ 91-12-2026 19:50:29";
        // nella spesa il paese è ancora «Russia»: lo scontrino dice Bielorussia (УНП, Минск)
        let mut c = ctx("RU", "RUB");
        c.categorie.push(("Farmacia".into(), "аптека".into()));
        let d = estrai(&[t], &c);
        assert_eq!(d.paese.as_deref(), Some("BY"));
        assert_eq!(d.importo, Some(74_000));
        assert!(d.importo_incerto);
        assert_eq!(d.valuta.as_deref(), Some("BYN"));
        assert_eq!(d.partita_iva.as_deref(), Some("300240207"));
        // «91-12-2026» è letto male: corretto in 01-12-2026
        assert_eq!(d.data, Data::new(2026, 12, 1));
        assert_eq!(d.ora, Some(19 * 60 + 50));
        assert_eq!(d.esercente.as_deref(), Some("Ясса"));
        // trasferta (di prova) che comincia dopo lo scontrino: la data si trova
        // lo stesso, e «31-12» (nel futuro) è scartata
        let mut c2 = c.clone();
        c2.dal = Data::new(2026, 12, 5);
        c2.al = None;
        c2.oggi = Data::new(2026, 12, 5);
        assert_eq!(estrai(&[t], &c2).data, Data::new(2026, 12, 1));
    }

    #[test]
    fn altre_lingue() {
        let ru = "ООО \"РОМАШКА\"\nКАССОВЫЙ ЧЕК\nПРИХОД\nКофе 250.00\nИТОГО =450.00\nНДС 20% =75.00\n01.12.2026 13:05\nИНН 7701234567";
        let d = estrai(&[ru], &ctx("RU", "RUB"));
        assert_eq!(
            (d.data, d.ora, d.importo, d.valuta.as_deref()),
            (
                Data::new(2026, 12, 1),
                Some(785),
                Some(450_000),
                Some("RUB")
            )
        );
        assert_eq!(d.partita_iva.as_deref(), Some("7701234567"));
        assert_eq!(d.esercente.as_deref(), Some("РОМАШКА"));

        let ja = "ホテル 東京\n2026年12月02日 08:15\n小計 ¥9,000\n消費税 ¥900\n合計 ¥9,900";
        let d = estrai(&[ja], &ctx("JP", "JPY"));
        assert_eq!(
            (d.data, d.importo, d.valuta.as_deref()),
            (Data::new(2026, 12, 2), Some(9_900_000), Some("JPY"))
        );

        let ar = "مطعم الريف\nالرقم الضريبي 300075588700003\n2026-12-03 20:10\nالمجموع 115.00 SAR\nضريبة 15.00";
        let d = estrai(&[ar], &ctx("SA", "SAR"));
        assert_eq!(
            (d.data, d.ora, d.importo, d.valuta.as_deref()),
            (
                Data::new(2026, 12, 3),
                Some(1210),
                Some(115_000),
                Some("SAR")
            )
        );

        let es = "GASOLINERA REPSOL\nCIF B12345678\nFECHA 04/12/2026 HORA 09:30\nDIESEL 40,00 L\nTOTAL A PAGAR 65,20 €";
        let d = estrai(&[es], &ctx("ES", "EUR"));
        assert_eq!((d.data, d.importo), (Data::new(2026, 12, 4), Some(65_200)));
        assert_eq!(d.categoria.as_deref(), Some("Carburante"));
    }

    #[test]
    fn ricevuta_pos_italiana_in_trasferta_inglese() {
        // testo letto dal telefono: «€» da solo sulla riga «INPORTO», importo a capo
        let t = "Sella\nNVERDE 800295571\nEser.\nFARMACIA DI SEREGNO SAN\nSEREGNO VIA MONTELLO 159\nACQUISTO\nBS VISA\nVISA\nDATA 28/11/26\nTML 02320102\nPAN:\nAUT.681751 OPER. 033374\nVisa contactless\nORA 18:58\nSTAN 932944\nINPORTO €\nCTLS ICC\nVisa Credit\nVerified by device\n13, 40\nTransazione eseguit";
        let d = estrai(&[t], &ctx("GB", "GBP"));
        assert_eq!(d.valuta.as_deref(), Some("EUR"));
        assert_eq!(d.paese.as_deref(), Some("IT"));
        assert_eq!(d.esercente.as_deref(), Some("FARMACIA DI SEREGNO SAN"));
        assert_eq!(d.importo, Some(13_400));
        assert!(d.ricevuta_carta);
        assert_eq!(ultime_cifre_carta("&***★ ****t**6828"), Some("6828".into()));
        assert_eq!(ultime_cifre_carta("PAN ************6529"), Some("6529".into()));
        assert_eq!(ultime_cifre_carta("4830 **** **** 8782"), Some("8782".into()));
        assert_eq!(ultime_cifre_carta("TOTALE 12,50\nSTAN 932944"), None);
    }


    #[test]
    fn cirillico_letto_come_latino() {
        // lettore di Google sul telefono: «МИНСК» → «MuHCK», «ИТОГО К ОПЛАТЕ» → «MTOrO K OnNATE»
        let t = "06uec TBO C orpann4eHHOM\nQupMa \"Acca\"\nAnteka k8 nATOM KATETOPMM\nr. MuHCK Yn. YEOPEBW4A M.n. 42\nVHn 300248207 PH CKKO 319012747\nNnatexHI AOKyMeT\nleHa Kon-B0 MToro\nMence kanc. 589 Mr k40 ynak.]\n37.002.000 74.00\nBTOM YMCHe HAC 3a 1 egvHILIY:\nnTOro\nMroro HAC:\nHAC 207,\nMTOrO K OnNATE\nHanuyHbiMM:\nCnaya:\n6.17, HAC 20%.\nKaccup: Kapnoswy LA.\n01-12-2026 19:50:29\n74.00\n12.33\n12.33\n74.00\n75.00\n1.00";
        let d = estrai(&[t], &ctx("GB", "GBP"));
        assert_eq!(d.paese.as_deref(), Some("BY"), "{d:?}");
        assert_eq!(d.valuta.as_deref(), Some("BYN"), "{d:?}");
        assert_eq!(d.importo, Some(74_000), "{d:?}");
    }

}
