//! **Pagamenti con Google Wallet**: quando si paga col telefono, Wallet
//! manda una notifica (esercente, importo, carta). L'app la legge e mette il
//! pagamento in «Da assegnare»; da lì si sceglie la trasferta.
//!
//! Qui: la lettura del testo della notifica. Le forme viste:
//!  - titolo «Tesco», testo «£23.40 with Visa ••4821»
//!  - titolo «Tesco Deeside», testo «23,40 € con Mastercard •••• 4821»
//!  - titolo «€ 12,50 presso Bar Roma», testo «Visa ···· 4821»

use crate::modelli::Millesimi;

/// Un pagamento letto da una notifica.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PagamentoWallet {
    pub esercente: String,
    pub importo: Millesimi,
    pub valuta: String,
    /// Ultime 4 cifre della carta, se la notifica le dice.
    pub ultime4: Option<String>,
}

/// App da cui si leggono le notifiche (Google Wallet).
pub const APP_WALLET: &[&str] = &["com.google.android.apps.walletnfcrel", "com.google.android.apps.nbu.paisa.user"];

const SIMBOLI: &[(&str, &str)] = &[("€", "EUR"), ("£", "GBP"), ("US$", "USD"), ("$", "USD"), ("zł", "PLN"), ("₽", "RUB"), ("Br", "BYN"), ("Fr.", "CHF")];
const CODICI: &[&str] = &["EUR", "GBP", "USD", "PLN", "CHF", "RUB", "BYN", "CZK", "HUF", "RON", "SEK", "NOK", "DKK", "TRY", "CNY", "JPY"];

/// Legge la notifica; `None` se non c'è un importo (non è un pagamento).
pub fn leggi_notifica(titolo: &str, testo: &str) -> Option<PagamentoWallet> {
    let (importo, valuta, dove_titolo, pezzo) = importo_in(titolo).map(|(i, v, p)| (i, v, true, p)).or_else(|| importo_in(testo).map(|(i, v, p)| (i, v, false, p)))?;
    let esercente = if dove_titolo {
        // «€ 12,50 presso Bar Roma» / «£23.40 at Tesco»
        let resto = titolo.replacen(&pezzo, "", 1);
        dopo_parola(&resto, &[" presso ", " at ", " da ", " a ", " bei ", " chez "]).unwrap_or_else(|| pulisci(&resto))
    } else {
        pulisci(titolo)
    };
    Some(PagamentoWallet { esercente, importo, valuta, ultime4: ultime4(&format!("{titolo}\n{testo}")) })
}

fn pulisci(t: &str) -> String {
    t.trim().trim_matches(|c: char| c == '·' || c == '-' || c == ':' || c.is_whitespace()).to_string()
}

fn dopo_parola(t: &str, parole: &[&str]) -> Option<String> {
    let basso = format!(" {} ", t.to_lowercase());
    for p in parole {
        if let Some(i) = basso.find(p) {
            let inizio = i + p.len() - 1; // tolto lo spazio aggiunto davanti
            let s = pulisci(t.get(inizio.min(t.len())..)?);
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

/// Primo importo con valuta (simbolo o codice, prima o dopo il numero):
/// (millesimi, valuta, pezzo di testo trovato).
fn importo_in(t: &str) -> Option<(Millesimi, String, String)> {
    let c: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let inizio = i;
        while i < c.len() && (c[i].is_ascii_digit() || ((c[i] == '.' || c[i] == ',' || c[i] == '\u{a0}' || c[i] == ' ') && c.get(i + 1).is_some_and(|x| x.is_ascii_digit()) && sep_ok(&c, i))) {
            i += 1;
        }
        let numero: String = c[inizio..i].iter().collect();
        let prima: String = c[..inizio].iter().collect::<String>();
        let dopo: String = c[i..].iter().collect::<String>();
        let valuta = valuta_vicina(prima.trim_end(), true).or_else(|| valuta_vicina(dopo.trim_start(), false));
        if let (Some((v, simbolo)), Some(m)) = (valuta, millesimi(&numero)) {
            let pezzo = if prima.trim_end().ends_with(&simbolo) {
                let p = prima.trim_end();
                format!("{}{}", &p[p.len() - simbolo.len()..], &t[t.find(&numero).unwrap_or(0)..][..numero.len()])
            } else {
                numero.clone()
            };
            return Some((m, v.to_string(), pezzo));
        }
    }
    None
}

/// Spazio come separatore delle migliaia solo se seguono esattamente 3 cifre.
fn sep_ok(c: &[char], i: usize) -> bool {
    if c[i] != ' ' && c[i] != '\u{a0}' {
        return true;
    }
    let tre = (1..=3).all(|k| c.get(i + k).is_some_and(|x| x.is_ascii_digit()));
    tre && !c.get(i + 4).is_some_and(|x| x.is_ascii_digit())
}

fn valuta_vicina(t: &str, prima: bool) -> Option<(&'static str, String)> {
    for (s, v) in SIMBOLI {
        if (prima && t.ends_with(s)) || (!prima && t.starts_with(s)) {
            return Some((v, s.to_string()));
        }
    }
    let parola: String = if prima {
        t.chars().rev().take_while(|x| x.is_ascii_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect()
    } else {
        t.chars().take_while(|x| x.is_ascii_alphabetic()).collect()
    };
    CODICI.iter().find(|c| parola.eq_ignore_ascii_case(c)).map(|c| (*c, parola))
}

/// «23,40» «23.40» «1.234,50» «1,234.50» «1 234,50» → millesimi.
fn millesimi(n: &str) -> Option<Millesimi> {
    let n: String = n.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}').collect();
    let ultimo = n.rfind(['.', ',']);
    let (intera, decimali) = match ultimo {
        Some(p) if n.len() - p - 1 == 2 || n.len() - p - 1 == 1 => (&n[..p], &n[p + 1..]),
        _ => (n.as_str(), ""),
    };
    let intera: String = intera.chars().filter(|c| c.is_ascii_digit()).collect();
    let e: i64 = intera.parse().ok()?;
    let d: i64 = format!("{decimali:0<3}").get(..3)?.parse().ok()?;
    Some(e * 1000 + d)
}

/// Ultime 4 cifre: «••4821», «•••• 4821», «*4821», «che termina con 4821», «ending in 4821».
fn ultime4(t: &str) -> Option<String> {
    let c: Vec<char> = t.chars().collect();
    for i in 0..c.len() {
        if i + 4 > c.len() || !c[i..i + 4].iter().all(|x| x.is_ascii_digit()) {
            continue;
        }
        if c.get(i + 4).is_some_and(|x| x.is_ascii_digit()) || (i > 0 && c[i - 1].is_ascii_digit()) {
            continue;
        }
        let prima: String = c[i.saturating_sub(16)..i].iter().collect();
        let basso = prima.to_lowercase();
        let coperto = prima.trim_end().chars().last().is_some_and(|x| matches!(x, '•' | '·' | '*' | '●' | '∙' | '…' | 'x' | 'X' | '⋅'));
        if coperto || basso.contains("termina") || basso.contains("ending") || basso.contains("finale") {
            return Some(c[i..i + 4].iter().collect());
        }
    }
    None
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn notifiche_di_wallet() {
        let p = leggi_notifica("Tesco", "£23.40 with Visa ••4821").unwrap();
        assert_eq!(p, PagamentoWallet { esercente: "Tesco".into(), importo: 23_400, valuta: "GBP".into(), ultime4: Some("4821".into()) });
        let p = leggi_notifica("Tesco Deeside", "23,40 € con Mastercard •••• 4821").unwrap();
        assert_eq!((p.esercente.as_str(), p.importo, p.valuta.as_str(), p.ultime4.as_deref()), ("Tesco Deeside", 23_400, "EUR", Some("4821")));
        let p = leggi_notifica("€ 12,50 presso Bar Roma", "Visa ···· 4821").unwrap();
        assert_eq!((p.esercente.as_str(), p.importo, p.valuta.as_str()), ("Bar Roma", 12_500, "EUR"));
        let p = leggi_notifica("Żabka", "45,99 PLN · karta kończąca się 4821").unwrap();
        assert_eq!((p.importo, p.valuta.as_str(), p.ultime4), (45_990, "PLN", None));
        let p = leggi_notifica("Premier Inn", "£1,234.50 with Visa •4821").unwrap();
        assert_eq!((p.importo, p.ultime4.as_deref()), (1_234_500, Some("4821")));
        let p = leggi_notifica("Hotel", "1.234,50 € con carta che termina con 9001").unwrap();
        assert_eq!((p.importo, p.ultime4.as_deref()), (1_234_500, Some("9001")));
        // non è un pagamento
        assert!(leggi_notifica("Google Wallet", "Aggiungi la tua carta fedeltà").is_none());
        assert!(leggi_notifica("Biglietto", "Volo AZ 1234 alle 10:40").is_none());
    }
}
