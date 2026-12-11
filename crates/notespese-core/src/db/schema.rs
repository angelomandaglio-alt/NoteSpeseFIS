//! Tabelle del database e versione dello schema.

use super::*;

impl Archivio {
    // ------------------------------------------------------------------
    // schema
    // ------------------------------------------------------------------

    pub(crate) fn crea_schema(&self) -> Result<(), String> {
        let v = self.db.value("PRAGMA user_version", &[])?.as_i64();
        if v >= VERSIONE_SCHEMA {
            return Ok(());
        }
        let voce = |t: &str| {
            format!(
                "CREATE TABLE IF NOT EXISTS {t} (
                    uuid TEXT PRIMARY KEY,
                    nome TEXT NOT NULL DEFAULT '',
                    ordine INTEGER NOT NULL DEFAULT 0,
                    extra TEXT NOT NULL DEFAULT '',
                    {META});"
            )
        };
        let mut sql = String::new();
        for e in Elenco::TUTTI {
            sql.push_str(&voce(e.tabella()));
        }
        sql.push_str(&format!(
            "
            CREATE TABLE IF NOT EXISTS impostazioni (chiave TEXT PRIMARY KEY, valore TEXT NOT NULL DEFAULT '');

            CREATE TABLE IF NOT EXISTS cambi_riferimento (
                valuta TEXT NOT NULL,
                giorno TEXT NOT NULL,
                euro REAL NOT NULL,
                fonte TEXT NOT NULL DEFAULT '',
                PRIMARY KEY (valuta, giorno));

            CREATE TABLE IF NOT EXISTS registro_modifiche (
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                tabella TEXT NOT NULL,
                chiave TEXT NOT NULL,
                operazione TEXT NOT NULL,
                quando TEXT NOT NULL,
                inviato INTEGER NOT NULL DEFAULT 0);

            CREATE TABLE IF NOT EXISTS valute (
                codice TEXT PRIMARY KEY,
                nome TEXT NOT NULL DEFAULT '',
                decimali INTEGER NOT NULL DEFAULT 2,
                {META});

            CREATE TABLE IF NOT EXISTS paesi (
                codice TEXT PRIMARY KEY,
                nome TEXT NOT NULL DEFAULT '',
                valuta TEXT NOT NULL DEFAULT '',
                fuso_standard INTEGER NOT NULL DEFAULT 0,
                ora_legale TEXT NOT NULL DEFAULT '',
                alfabeto TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS festivi (
                uuid TEXT PRIMARY KEY,
                mese INTEGER NOT NULL,
                giorno INTEGER NOT NULL,
                anno INTEGER,
                descrizione TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS regole_contratto (
                uuid TEXT PRIMARY KEY,
                nome TEXT NOT NULL DEFAULT '',
                valida_dal TEXT NOT NULL DEFAULT '',
                ordinarie INTEGER NOT NULL DEFAULT 480,
                prime_straordinario INTEGER NOT NULL DEFAULT 120,
                notte_da INTEGER NOT NULL DEFAULT 1320,
                notte_a INTEGER NOT NULL DEFAULT 360,
                {META});

            CREATE TABLE IF NOT EXISTS pagamenti_wallet (
                uuid TEXT PRIMARY KEY,
                quando TEXT NOT NULL DEFAULT '',
                data TEXT NOT NULL DEFAULT '',
                ora INTEGER NOT NULL DEFAULT 0,
                esercente TEXT NOT NULL DEFAULT '',
                importo INTEGER NOT NULL DEFAULT 0,
                valuta TEXT NOT NULL DEFAULT 'EUR',
                ultime4 TEXT NOT NULL DEFAULT '',
                testo TEXT NOT NULL DEFAULT '',
                stato TEXT NOT NULL DEFAULT 'attesa',
                spesa TEXT NOT NULL DEFAULT '');

            CREATE TABLE IF NOT EXISTS carte (
                uuid TEXT PRIMARY KEY,
                persona TEXT NOT NULL DEFAULT '',
                intestatario TEXT NOT NULL DEFAULT '',
                ultime4 TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS veicoli (
                uuid TEXT PRIMARY KEY,
                persona TEXT NOT NULL DEFAULT '',
                descrizione TEXT NOT NULL DEFAULT '',
                targa TEXT NOT NULL DEFAULT '',
                tariffa_aci_millesimi INTEGER NOT NULL DEFAULT 0,
                anno_tariffa INTEGER NOT NULL DEFAULT 0,
                {META});

            CREATE TABLE IF NOT EXISTS commesse (
                uuid TEXT PRIMARY KEY,
                numero TEXT NOT NULL DEFAULT '',
                cliente TEXT NOT NULL DEFAULT '',
                luogo TEXT NOT NULL DEFAULT '',
                paese TEXT NOT NULL DEFAULT '',
                stato TEXT NOT NULL DEFAULT 'aperta',
                note TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS trasferte (
                uuid TEXT PRIMARY KEY,
                commessa TEXT NOT NULL REFERENCES commesse(uuid),
                persona TEXT NOT NULL DEFAULT '',
                partenza TEXT NOT NULL DEFAULT '',
                ritorno TEXT NOT NULL DEFAULT '',
                paese TEXT NOT NULL DEFAULT '',
                stato TEXT NOT NULL DEFAULT 'aperta',
                richiesta_intervento TEXT NOT NULL DEFAULT '',
                your_ref TEXT NOT NULL DEFAULT '',
                our_ref TEXT NOT NULL DEFAULT '',
                garanzia INTEGER NOT NULL DEFAULT 0,
                natura TEXT NOT NULL DEFAULT '',
                lavori_svolti TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS spese (
                uuid TEXT PRIMARY KEY,
                trasferta TEXT NOT NULL REFERENCES trasferte(uuid),
                data TEXT NOT NULL DEFAULT '',
                ora INTEGER,
                esercente TEXT NOT NULL DEFAULT '',
                paese TEXT NOT NULL DEFAULT '',
                importo_millesimi INTEGER NOT NULL DEFAULT 0,
                valuta TEXT NOT NULL DEFAULT 'EUR',
                cambio REAL NOT NULL DEFAULT 1.0,
                categoria TEXT NOT NULL DEFAULT '',
                pagamento TEXT NOT NULL DEFAULT 'privato',
                persone INTEGER NOT NULL DEFAULT 1,
                origine TEXT NOT NULL DEFAULT 'manuale',
                note TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS giustificativi (
                uuid TEXT PRIMARY KEY,
                spesa TEXT NOT NULL REFERENCES spese(uuid),
                tipo TEXT NOT NULL DEFAULT 'scontrino',
                file TEXT NOT NULL DEFAULT '',
                impronta TEXT NOT NULL DEFAULT '',
                testo TEXT NOT NULL DEFAULT '',
                da_inviare INTEGER NOT NULL DEFAULT 1,
                rotazione INTEGER NOT NULL DEFAULT 0,
                nome_originale TEXT NOT NULL DEFAULT '',
                qr TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS blocchi_orari (
                uuid TEXT PRIMARY KEY,
                trasferta TEXT NOT NULL REFERENCES trasferte(uuid),
                giorno TEXT NOT NULL,
                tipo TEXT NOT NULL DEFAULT 'lavoro',
                data_inizio TEXT NOT NULL,
                inizio INTEGER NOT NULL,
                scarto_inizio INTEGER NOT NULL DEFAULT 60,
                data_fine TEXT NOT NULL,
                fine INTEGER NOT NULL,
                scarto_fine INTEGER NOT NULL DEFAULT 60,
                km INTEGER NOT NULL DEFAULT 0,
                mezzo TEXT NOT NULL DEFAULT '',
                note TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS lavori_giorno (
                uuid TEXT PRIMARY KEY,
                trasferta TEXT NOT NULL REFERENCES trasferte(uuid),
                giorno TEXT NOT NULL,
                testo TEXT NOT NULL DEFAULT '',
                {META});
            CREATE INDEX IF NOT EXISTS i_lavori_giorno ON lavori_giorno(trasferta, giorno);

            CREATE TABLE IF NOT EXISTS assenze (
                uuid TEXT PRIMARY KEY,
                persona TEXT NOT NULL DEFAULT '',
                data TEXT NOT NULL,
                tipo TEXT NOT NULL DEFAULT '',
                minuti INTEGER NOT NULL DEFAULT 480,
                note TEXT NOT NULL DEFAULT '',
                {META});

            CREATE TABLE IF NOT EXISTS modelli_aci (
                anno INTEGER NOT NULL,
                id TEXT NOT NULL,
                alimentazione TEXT NOT NULL DEFAULT '',
                marca TEXT NOT NULL DEFAULT '',
                modello TEXT NOT NULL DEFAULT '',
                euro_km_10000 INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (anno, id, alimentazione));

            CREATE TABLE IF NOT EXISTS tariffe_veicoli (
                uuid TEXT PRIMARY KEY,
                veicolo TEXT NOT NULL,
                anno INTEGER NOT NULL,
                euro_km_10000 INTEGER NOT NULL DEFAULT 0,
                fonte TEXT NOT NULL DEFAULT 'manuale',
                {META});
            CREATE INDEX IF NOT EXISTS i_tariffe_veicolo ON tariffe_veicoli(veicolo, anno);

            CREATE TABLE IF NOT EXISTS percorsi (
                uuid TEXT PRIMARY KEY,
                trasferta TEXT NOT NULL REFERENCES trasferte(uuid),
                giorno TEXT NOT NULL,
                partenza TEXT NOT NULL DEFAULT '',
                arrivo TEXT NOT NULL DEFAULT '',
                km INTEGER NOT NULL DEFAULT 0,
                andata_ritorno INTEGER NOT NULL DEFAULT 0,
                veicolo TEXT NOT NULL DEFAULT '',
                motivo TEXT NOT NULL DEFAULT '',
                km_suggeriti INTEGER NOT NULL DEFAULT 0,
                {META});
            CREATE INDEX IF NOT EXISTS i_percorsi_trasferta ON percorsi(trasferta, giorno);

            -- versione 9: estratto conto della carta aziendale
            CREATE TABLE IF NOT EXISTS movimenti_carta (
                uuid TEXT PRIMARY KEY,
                data TEXT NOT NULL,
                contabile TEXT NOT NULL DEFAULT '',
                descrizione TEXT NOT NULL DEFAULT '',
                importo_millesimi INTEGER NOT NULL DEFAULT 0,
                valuta TEXT NOT NULL DEFAULT 'EUR',
                euro_centesimi INTEGER NOT NULL DEFAULT 0,
                carta TEXT NOT NULL DEFAULT '',
                spesa TEXT NOT NULL DEFAULT '',
                ignorato INTEGER NOT NULL DEFAULT 0,
                {META});
            CREATE INDEX IF NOT EXISTS i_movimenti_carta_data ON movimenti_carta(data);

            -- versione 10: registro delle note inviate al server (solo su questo PC)
            CREATE TABLE IF NOT EXISTS note_server (
                trasferta TEXT PRIMARY KEY,
                inviata TEXT NOT NULL DEFAULT '',
                rimborso INTEGER NOT NULL DEFAULT 0,
                carta INTEGER NOT NULL DEFAULT 0,
                stato TEXT NOT NULL DEFAULT '',
                motivo TEXT NOT NULL DEFAULT '',
                aggiornata TEXT NOT NULL DEFAULT '',
                storia TEXT NOT NULL DEFAULT '',
                verificata TEXT NOT NULL DEFAULT '');

            -- versione 11: rimborso ricevuto (sincronizzato tra PC e telefono)
            CREATE TABLE IF NOT EXISTS verifiche_rimborso (
                uuid TEXT PRIMARY KEY,
                trasferta TEXT NOT NULL DEFAULT '',
                giorno TEXT NOT NULL DEFAULT '',
                {META});

            CREATE INDEX IF NOT EXISTS i_trasferte_commessa ON trasferte(commessa);
            CREATE INDEX IF NOT EXISTS i_spese_trasferta ON spese(trasferta);
            CREATE INDEX IF NOT EXISTS i_blocchi_trasferta ON blocchi_orari(trasferta, giorno);
            CREATE INDEX IF NOT EXISTS i_assenze_persona ON assenze(persona, data);
            "
        ));
        self.db.transaction(|d| {
            let prima = d.value("PRAGMA user_version", &[])?.as_i64();
            d.batch(&sql)?;
            // versione 13: i festivi aziendali si sincronizzano: quelli già
            // scritti vanno inviati al server
            if (1..13).contains(&prima) {
                d.exec(
                    "INSERT INTO registro_modifiche(tabella,chiave,operazione,quando) SELECT 'festivi',uuid,'modificato',modificato FROM festivi",
                    &[],
                )?;
            }
            // versione 2: rotazione e nome dei giustificativi
            aggiungi_colonna(d, "giustificativi", "rotazione", "INTEGER NOT NULL DEFAULT 0")?;
            aggiungi_colonna(d, "giustificativi", "nome_originale", "TEXT NOT NULL DEFAULT ''")?;
            // versione 4: testo dei codici QR
            aggiungi_colonna(d, "giustificativi", "qr", "TEXT NOT NULL DEFAULT ''")?;
            // versione 6: auto propria (codice e alimentazione della tabella ACI)
            aggiungi_colonna(d, "veicoli", "id_aci", "TEXT NOT NULL DEFAULT ''")?;
            aggiungi_colonna(d, "veicoli", "alimentazione", "TEXT NOT NULL DEFAULT ''")?;
            // versione 7: modello ACI equivalente (auto che non è più in tabella)
            aggiungi_colonna(d, "veicoli", "modello_aci", "TEXT NOT NULL DEFAULT ''")?;
            // versione 8: etichetta dell'auto (Mia, Moglie, Muletto…)
            aggiungi_colonna(d, "veicoli", "tag", "TEXT NOT NULL DEFAULT ''")?;
            // versione 12: commesse del server (master)
            aggiungi_colonna(d, "commesse", "server", "INTEGER NOT NULL DEFAULT 0")?;
            d.batch(&format!("CREATE INDEX IF NOT EXISTS i_giustificativi_spesa ON giustificativi(spesa);
                CREATE INDEX IF NOT EXISTS i_giustificativi_impronta ON giustificativi(impronta);
                PRAGMA user_version = {VERSIONE_SCHEMA};"))
        })
    }

}

/// Aggiunge una colonna a una tabella che c'è già (database delle versioni
/// precedenti), se manca.
fn aggiungi_colonna(d: &Db, tabella: &str, colonna: &str, definizione: &str) -> Result<(), String> {
    let c = d.query(&format!("PRAGMA table_info({tabella})"), &[])?;
    if c.iter().any(|r| r[1].as_string() == colonna) {
        return Ok(());
    }
    d.batch(&format!("ALTER TABLE {tabella} ADD COLUMN {colonna} {definizione};"))
}
