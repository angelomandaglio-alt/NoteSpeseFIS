//! **Ruoli e permessi** del server (come la pagina Ruoli di PERES): per
//! ogni ruolo si sceglie cosa può fare nelle pagine. Oltre ai quattro di
//! serie se ne possono aggiungere. Le regole stanno nel database del server,
//! uguali per tutti; di partenza valgono quelle storiche ([`Permesso::predefinito`]).
//! L'Amministratore ha sempre Utenti e Ruoli, così nessuno resta chiuso fuori.

use std::collections::HashMap;

use notespese_core::params;

use crate::archivio::ArchivioServer;

/// Una cosa che si può permettere o vietare a un ruolo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permesso {
    NoteVedi,
    NoteApprova,
    NoteRimborsa,
    Commesse,
    Proposte,
    Utenti,
    Ruoli,
    Server,
    /// Collegamento sicuro: per l'IT, che aggiunge i telefoni al WireGuard
    /// senza poter gestire utenti né server.
    Vpn,
    /// Ore e giorni di trasferta dei lavoratori (pagina «Ore di trasferta»).
    Ore,
}

/// I ruoli di serie (i tecnici usano PC e telefono, non le pagine).
pub const DI_SERIE: [&str; 4] = ["Tecnico", "Responsabile", "Amministrazione", "Amministratore"];

impl Permesso {
    pub const TUTTI: [Permesso; 10] = [
        Permesso::NoteVedi,
        Permesso::NoteApprova,
        Permesso::NoteRimborsa,
        Permesso::Commesse,
        Permesso::Proposte,
        Permesso::Utenti,
        Permesso::Ruoli,
        Permesso::Server,
        Permesso::Vpn,
        Permesso::Ore,
    ];

    pub fn codice(self) -> &'static str {
        match self {
            Permesso::NoteVedi => "note_vedi",
            Permesso::NoteApprova => "note_approva",
            Permesso::NoteRimborsa => "note_rimborsa",
            Permesso::Commesse => "commesse",
            Permesso::Proposte => "proposte",
            Permesso::Utenti => "utenti",
            Permesso::Ruoli => "ruoli",
            Permesso::Server => "server",
            Permesso::Vpn => "vpn",
            Permesso::Ore => "ore",
        }
    }

    pub fn da_codice(s: &str) -> Option<Permesso> {
        Self::TUTTI.into_iter().find(|p| p.codice() == s)
    }

    pub fn testo(self) -> &'static str {
        match self {
            Permesso::NoteVedi => "Vedere tutte le note spese (Archivio)",
            Permesso::NoteApprova => "Approvare o respingere le note spese",
            Permesso::NoteRimborsa => "Controllare le note approvate e segnare il rimborso",
            Permesso::Commesse => "Creare, modificare, attivare e disattivare le commesse",
            Permesso::Proposte => "Collegare le commesse proposte dai tecnici",
            Permesso::Utenti => "Utenti e dispositivi",
            Permesso::Ruoli => "Ruoli e permessi",
            Permesso::Server => "Server, backup e app dei telefoni",
            Permesso::Vpn => "Collegamento sicuro (VPN): telefoni da aggiungere al WireGuard e dati del WireGuard",
            Permesso::Ore => "Vedere le ore e i giorni di trasferta dei lavoratori",
        }
    }

    /// Le regole di partenza (quelle di prima della pagina Ruoli).
    pub fn predefinito(self, ruolo: &str) -> bool {
        use Permesso::*;
        match ruolo {
            "Responsabile" => matches!(self, NoteVedi | NoteApprova | Commesse | Proposte),
            "Amministrazione" => matches!(self, NoteVedi | NoteRimborsa | Commesse | Proposte | Ore),
            "Amministratore" => matches!(self, NoteVedi | Utenti | Ruoli | Server | Vpn | Ore),
            // l'IT aggiunge i telefoni al WireGuard, senza altri poteri
            "IT" => matches!(self, Vpn),
            _ => false,
        }
    }

    /// Permessi che non si tolgono: l'Amministratore ha sempre Utenti e Ruoli.
    pub fn fisso(self, ruolo: &str) -> bool {
        ruolo == "Amministratore" && matches!(self, Permesso::Utenti | Permesso::Ruoli)
    }
}

/// Le regole: (ruolo, permesso) → sì/no.
pub type Permessi = HashMap<(String, Permesso), bool>;

impl ArchivioServer {
    pub(crate) fn crea_tabelle_ruoli(&self) -> Result<(), String> {
        self.db.batch(
            "CREATE TABLE IF NOT EXISTS ruoli_aggiunti (nome TEXT PRIMARY KEY, ordine INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS permessi (ruolo TEXT NOT NULL, permesso TEXT NOT NULL, si INTEGER NOT NULL, PRIMARY KEY(ruolo, permesso));",
        )
    }

    /// Tutti i ruoli: quelli di serie, poi gli aggiunti nell'ordine scelto.
    pub fn ruoli(&self) -> Result<Vec<String>, String> {
        let mut v: Vec<String> = DI_SERIE.iter().map(|s| s.to_string()).collect();
        for r in self.db.query("SELECT nome FROM ruoli_aggiunti ORDER BY ordine, nome", &[])? {
            v.push(r[0].as_string());
        }
        Ok(v)
    }

    /// Le regole salvate, con quelle di partenza dove non c'è niente.
    pub fn permessi(&self) -> Result<Permessi, String> {
        let mut t = Permessi::new();
        for r in self.ruoli()? {
            for p in Permesso::TUTTI {
                t.insert((r.clone(), p), p.predefinito(&r) || p.fisso(&r));
            }
        }
        for r in self.db.query("SELECT ruolo, permesso, si FROM permessi", &[])? {
            if let Some(p) = Permesso::da_codice(&r[1].as_string()) {
                let ruolo = r[0].as_string();
                if t.contains_key(&(ruolo.clone(), p)) && !p.fisso(&ruolo) {
                    t.insert((ruolo, p), r[2].as_i64() != 0);
                }
            }
        }
        Ok(t)
    }

    /// Il ruolo «IT» creato prima del permesso VPN aveva «Utenti e
    /// dispositivi»: ora ha solo il collegamento sicuro (una volta sola).
    pub(crate) fn sistema_ruolo_it(&self) -> Result<(), String> {
        if self.impostazione("ruolo_it_vpn").is_some() {
            return Ok(());
        }
        if let Some(it) = self.ruoli()?.into_iter().find(|r| r.eq_ignore_ascii_case("IT")) {
            self.db.transaction(|d| {
                for p in Permesso::TUTTI {
                    d.exec("INSERT OR REPLACE INTO permessi(ruolo,permesso,si) VALUES(?1,?2,?3)", params![it.as_str(), p.codice(), p == Permesso::Vpn])?;
                }
                Ok(())
            })?;
        }
        self.imposta("ruolo_it_vpn", "1")
    }

    /// Cosa può fare un ruolo (per le pagine).
    pub fn permessi_di(&self, ruolo: &str) -> Vec<Permesso> {
        let t = self.permessi().unwrap_or_default();
        Permesso::TUTTI.into_iter().filter(|p| t.get(&(ruolo.to_string(), *p)).copied().unwrap_or(false)).collect()
    }

    /// Salva tutte le regole (i permessi fissi restano sì).
    pub fn salva_permessi(&self, t: &Permessi) -> Result<(), String> {
        let ruoli = self.ruoli()?;
        self.db.transaction(|d| {
            d.exec("DELETE FROM permessi", &[])?;
            for r in &ruoli {
                for p in Permesso::TUTTI {
                    let si = p.fisso(r) || t.get(&(r.clone(), p)).copied().unwrap_or(false);
                    d.exec("INSERT INTO permessi(ruolo,permesso,si) VALUES(?1,?2,?3)", params![r.as_str(), p.codice(), si])?;
                }
            }
            Ok(())
        })
    }

    /// Torna alle regole di partenza (i ruoli aggiunti restano, senza permessi).
    pub fn permessi_predefiniti(&self) -> Result<(), String> {
        self.db.exec("DELETE FROM permessi", &[]).map(|_| ())
    }

    /// Nuovo ruolo: niente doppioni (anche con maiuscole diverse).
    pub fn aggiungi_ruolo(&self, nome: &str) -> Result<String, String> {
        let nome = nome.split_whitespace().collect::<Vec<_>>().join(" ");
        if nome.is_empty() {
            return Err("scrivi il nome del ruolo".into());
        }
        if self.ruoli()?.iter().any(|r| r.eq_ignore_ascii_case(&nome)) {
            return Err(format!("il ruolo «{nome}» c'è già"));
        }
        let ordine = self.db.value("SELECT COALESCE(MAX(ordine),0)+1 FROM ruoli_aggiunti", &[])?.as_i64();
        self.db.exec("INSERT INTO ruoli_aggiunti(nome,ordine) VALUES(?1,?2)", params![nome.as_str(), ordine])?;
        Ok(nome)
    }

    /// Toglie un ruolo aggiunto, se nessun utente lo usa.
    pub fn togli_ruolo(&self, nome: &str) -> Result<(), String> {
        if DI_SERIE.contains(&nome) {
            return Err("i ruoli di serie non si tolgono".into());
        }
        if let Some(u) = self.utenti()?.into_iter().find(|u| u.ruolo == nome) {
            return Err(format!("il ruolo «{nome}» è usato da {}: prima cambia il suo ruolo", u.nome));
        }
        self.db.transaction(|d| {
            d.exec("DELETE FROM ruoli_aggiunti WHERE nome=?1", params![nome])?;
            d.exec("DELETE FROM permessi WHERE ruolo=?1", params![nome])?;
            Ok(())
        })
    }

    /// Sposta un ruolo aggiunto su (o giù) di un posto.
    pub fn sposta_ruolo(&self, nome: &str, su: bool) -> Result<(), String> {
        let aggiunti: Vec<String> = self.ruoli()?.into_iter().filter(|r| !DI_SERIE.contains(&r.as_str())).collect();
        let Some(i) = aggiunti.iter().position(|r| r == nome) else { return Ok(()) };
        let j = if su { i.checked_sub(1) } else { (i + 1 < aggiunti.len()).then_some(i + 1) };
        let Some(j) = j else { return Ok(()) };
        let mut v = aggiunti;
        v.swap(i, j);
        self.db.transaction(|d| {
            for (k, r) in v.iter().enumerate() {
                d.exec("UPDATE ruoli_aggiunti SET ordine=?2 WHERE nome=?1", params![r.as_str(), k as i64])?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn ruoli_e_permessi() {
        let a = ArchivioServer::apri(notespese_core::sqlite::Db::memory().unwrap()).unwrap();
        assert!(a.permessi_di("Responsabile").contains(&Permesso::NoteApprova));
        assert!(!a.permessi_di("Tecnico").contains(&Permesso::NoteVedi));
        // ruolo aggiunto: niente permessi finché non li si dà
        a.aggiungi_ruolo("  Capo   cantiere ").unwrap();
        assert!(a.aggiungi_ruolo("capo cantiere").is_err());
        assert!(a.permessi_di("Capo cantiere").is_empty());
        let mut t = a.permessi().unwrap();
        t.insert(("Capo cantiere".into(), Permesso::NoteVedi), true);
        // l'Amministratore non perde Utenti e Ruoli
        t.insert(("Amministratore".into(), Permesso::Ruoli), false);
        t.insert(("Responsabile".into(), Permesso::Commesse), false);
        a.salva_permessi(&t).unwrap();
        assert_eq!(a.permessi_di("Capo cantiere"), vec![Permesso::NoteVedi]);
        assert!(a.permessi_di("Amministratore").contains(&Permesso::Ruoli));
        assert!(!a.permessi_di("Responsabile").contains(&Permesso::Commesse));
        a.aggiungi_ruolo("Magazzino").unwrap();
        a.sposta_ruolo("Magazzino", true).unwrap();
        assert_eq!(&a.ruoli().unwrap()[4..], ["Magazzino", "Capo cantiere"]);
        // usato da un utente: non si toglie
        let u = a.nuovo_utente("Mario Rossi", "Magazzino").unwrap();
        assert!(a.togli_ruolo("Magazzino").is_err());
        a.modifica_utente(&u.uuid, "Mario Rossi", "", "Tecnico", true).unwrap();
        a.togli_ruolo("Magazzino").unwrap();
        a.permessi_predefiniti().unwrap();
        assert!(a.permessi_di("Responsabile").contains(&Permesso::Commesse));
    }
}
