//! Movimenti della carta aziendale (estratto conto della banca) e loro
//! abbinamento alle spese pagate con la carta.
//!
//! * l'import non duplica: un movimento già caricato (stesso giorno,
//!   descrizione, importo ed euro) non si aggiunge di nuovo;
//! * abbinata una spesa, il suo cambio diventa **quello della banca**
//!   (gli euro veri addebitati);
//! * un movimento senza spesa si può trasformare in una spesa «senza scontrino»;
//! * si guarda **una trasferta alla volta**: i suoi movimenti sono quelli dei
//!   giorni della trasferta. I movimenti fuori da ogni trasferta (per esempio
//!   prima del programma) restano nel database ma non si mostrano;
//! * trasferta chiusa o inviata: la nota spese non si tocca (l'abbinamento si
//!   fa, ma la spesa tiene il suo cambio e non se ne creano di nuove).

use super::*;

/// Giorni di tolleranza tra la data dello scontrino e la data valuta.
const PRIMA: i64 = 7;
const DOPO: i64 = 3;

impl Archivio {
    fn movimento_da_riga(r: &Row) -> MovimentoCarta {
        MovimentoCarta {
            uuid: s(r, 0),
            data: data(r, 1),
            contabile: data(r, 2),
            descrizione: s(r, 3),
            importo: r[4].as_i64(),
            valuta: s(r, 5),
            euro: r[6].as_i64(),
            carta: s(r, 7),
            spesa: s(r, 8),
            ignorato: r[9].as_i64() != 0,
        }
    }

    /// Tutti i movimenti caricati, dal più recente.
    pub fn movimenti_carta(&self) -> Result<Vec<MovimentoCarta>, String> {
        Ok(self
            .db
            .query(
                "SELECT uuid,data,contabile,descrizione,importo_millesimi,valuta,euro_centesimi,carta,spesa,ignorato
                 FROM movimenti_carta WHERE cancellato=0 ORDER BY data DESC, descrizione",
                &[],
            )?
            .iter()
            .map(Self::movimento_da_riga)
            .collect())
    }

    fn movimento(&self, uuid: &str) -> Result<MovimentoCarta, String> {
        self.movimenti_carta()?.into_iter().find(|m| m.uuid == uuid).ok_or_else(|| "movimento non trovato".to_string())
    }

    fn salva_movimento(&self, m: &mut MovimentoCarta) -> Result<(), String> {
        self.scrivi(
            "movimenti_carta",
            &mut m.uuid,
            &[
                ("data", m.data.to_string().into()),
                ("contabile", m.contabile.to_string().into()),
                ("descrizione", m.descrizione.trim().into()),
                ("importo_millesimi", m.importo.into()),
                ("valuta", m.valuta.trim().to_uppercase().into()),
                ("euro_centesimi", m.euro.into()),
                ("carta", m.carta.as_str().into()),
                ("spesa", m.spesa.as_str().into()),
                ("ignorato", m.ignorato.into()),
            ],
        )
    }

    /// Carica i movimenti di un estratto conto e prova ad abbinarli.
    /// Ritorna (nuovi, già caricati, abbinati ora).
    pub fn importa_movimenti(&self, movimenti: &[MovimentoCarta]) -> Result<(usize, usize, usize), String> {
        self.db.transaction(|_| {
            let esistenti = self.movimenti_carta()?;
            let chiave = |m: &MovimentoCarta| (m.data, m.descrizione.trim().to_lowercase(), m.importo, m.valuta.to_uppercase(), m.euro);
            // due movimenti uguali nello stesso giorno sono due spese: si contano
            let mut gia: std::collections::HashMap<_, usize> = Default::default();
            for m in &esistenti {
                *gia.entry(chiave(m)).or_default() += 1;
            }
            let (mut nuovi, mut doppi) = (0, 0);
            // la carta dell'estratto conto è aziendale: si ricorda (ultime 4 cifre)
            let mut viste = std::collections::HashSet::new();
            for m in movimenti {
                if viste.insert(m.carta.clone()) {
                    self.ricorda_carta(&m.carta, "")?;
                }
            }
            for m in movimenti {
                match gia.get_mut(&chiave(m)) {
                    Some(n) if *n > 0 => {
                        *n -= 1;
                        doppi += 1;
                    }
                    _ => {
                        let mut m = MovimentoCarta { uuid: String::new(), spesa: String::new(), ignorato: false, ..m.clone() };
                        self.salva_movimento(&mut m)?;
                        nuovi += 1;
                    }
                }
            }
            let abbinati = self.abbina_movimenti()?;
            Ok((nuovi, doppi, abbinati))
        })
    }

    /// Spese pagate con la carta aziendale (di tutte le trasferte).
    pub fn spese_carta_aziendale(&self) -> Result<Vec<Spesa>, String> {
        Ok(self
            .db
            .query(
                &format!(
                    "SELECT {} FROM spese WHERE pagamento='aziendale' AND cancellato=0 ORDER BY data",
                    Self::COLONNE_SPESE
                ),
                &[],
            )?
            .iter()
            .map(Self::spesa_da_riga)
            .collect())
    }

    /// Spese della carta aziendale che potrebbero essere quel movimento:
    /// stessa valuta e stesso importo (o stessi euro), data vicina; le più
    /// vicine prima. Esclude quelle già abbinate ad altri movimenti.
    pub fn spese_candidate(&self, m: &MovimentoCarta) -> Result<Vec<Spesa>, String> {
        let occupate: Vec<String> = self.movimenti_carta()?.into_iter().filter(|x| x.uuid != m.uuid && !x.spesa.is_empty()).map(|x| x.spesa).collect();
        let mut c: Vec<Spesa> = self
            .spese_carta_aziendale()?
            .into_iter()
            .filter(|sp| !occupate.contains(&sp.uuid))
            .filter(|sp| {
                let d = sp.data.giorni() - m.data.giorni();
                (-PRIMA..=DOPO).contains(&d)
            })
            .filter(|sp| {
                (sp.valuta.eq_ignore_ascii_case(&m.valuta) && sp.importo == m.importo)
                    || (sp.valuta == "EUR" && sp.importo == m.euro * 10)
            })
            .collect();
        c.sort_by_key(|sp| (sp.data.giorni() - m.data.giorni()).abs());
        Ok(c)
    }

    /// Giorni della trasferta per l'estratto conto: dalla partenza al giorno
    /// dopo il ritorno (a oggi se il ritorno non c'è ancora).
    pub fn periodo_carta(t: &Trasferta) -> (Data, Data) {
        (t.partenza, t.ritorno.unwrap_or_else(crate::data::oggi).piu_giorni(1))
    }

    /// Movimenti della trasferta: quelli dei suoi giorni e quelli abbinati
    /// alle sue spese.
    pub fn movimenti_della_trasferta(&self, trasferta: &str) -> Result<Vec<MovimentoCarta>, String> {
        let t = self.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
        let (da, a) = Self::periodo_carta(&t);
        let sue: Vec<String> = self.spese(trasferta)?.into_iter().map(|s| s.uuid).collect();
        Ok(self.movimenti_carta()?.into_iter().filter(|m| (m.data >= da && m.data <= a) || sue.contains(&m.spesa)).collect())
    }

    /// Spese della carta aziendale della trasferta da collegare a mano al
    /// movimento: non abbinate ad altri movimenti, le più vicine prima.
    pub fn spese_vicine(&self, m: &MovimentoCarta, trasferta: &str) -> Result<Vec<Spesa>, String> {
        let occupate: Vec<String> = self.movimenti_carta()?.into_iter().filter(|x| x.uuid != m.uuid && !x.spesa.is_empty()).map(|x| x.spesa).collect();
        let mut c: Vec<Spesa> = self
            .spese(trasferta)?
            .into_iter()
            .filter(|sp| sp.pagamento == Pagamento::CartaAziendale && !occupate.contains(&sp.uuid))
            .collect();
        c.sort_by_key(|sp| (sp.data.giorni() - m.data.giorni()).abs());
        Ok(c)
    }

    /// Abbina i movimenti liberi alle spese della carta. Ritorna quanti.
    pub fn abbina_movimenti(&self) -> Result<usize, String> {
        self.db.transaction(|_| {
            let mut n = 0;
            let mut liberi: Vec<MovimentoCarta> =
                self.movimenti_carta()?.into_iter().filter(|m| m.spesa.is_empty() && !m.ignorato && m.euro > 0).collect();
            liberi.sort_by_key(|m| m.data);
            for m in liberi {
                if let Some(sp) = self.spese_candidate(&m)?.into_iter().next() {
                    self.collega_movimento(&m.uuid, &sp.uuid)?;
                    n += 1;
                }
            }
            Ok(n)
        })
    }

    /// Collega un movimento a una spesa: la spesa prende gli euro della banca.
    pub fn collega_movimento(&self, movimento: &str, spesa: &str) -> Result<(), String> {
        self.db.transaction(|_| {
            let mut m = self.movimento(movimento)?;
            let mut sp = self
                .spese_carta_aziendale()?
                .into_iter()
                .find(|x| x.uuid == spesa)
                .ok_or("la spesa non c'è o non è pagata con la carta aziendale")?;
            // una spesa, un movimento
            for mut altro in self.movimenti_carta()?.into_iter().filter(|x| x.spesa == spesa && x.uuid != movimento) {
                altro.spesa.clear();
                self.salva_movimento(&mut altro)?;
            }
            m.spesa = spesa.to_string();
            m.ignorato = false;
            self.salva_movimento(&mut m)?;
            // nota spese chiusa o inviata: la spesa non si cambia
            let aperta = self.trasferta(&sp.trasferta)?.is_some_and(|t| t.stato == StatoTrasferta::Aperta);
            if m.euro > 0 && aperta {
                let cambio = if sp.valuta.eq_ignore_ascii_case(&m.valuta) && sp.importo == m.importo {
                    m.cambio()
                } else {
                    // valute diverse: il cambio che dà gli euro della banca
                    m.euro as f64 / (sp.importo as f64 / 10.0)
                };
                if (sp.cambio - cambio).abs() > 1e-9 && sp.importo > 0 {
                    sp.cambio = cambio;
                    self.salva_spesa(&mut sp)?;
                }
            }
            Ok(())
        })
    }

    /// Movimento abbinato alla spesa, se c'è.
    pub fn movimento_della_spesa(&self, spesa: &str) -> Result<Option<MovimentoCarta>, String> {
        Ok(self.movimenti_carta()?.into_iter().find(|m| m.spesa == spesa))
    }

    /// Toglie l'abbinamento (la spesa resta com'è).
    pub fn scollega_movimento(&self, movimento: &str) -> Result<(), String> {
        let mut m = self.movimento(movimento)?;
        m.spesa.clear();
        self.salva_movimento(&mut m)
    }

    /// Spesa cancellata: i movimenti che la puntavano tornano liberi.
    pub(crate) fn scollega_spesa_dai_movimenti(&self, spesa: &str) -> Result<(), String> {
        for mut m in self.movimenti_carta()?.into_iter().filter(|m| m.spesa == spesa) {
            m.spesa.clear();
            self.salva_movimento(&mut m)?;
        }
        Ok(())
    }

    /// Segna un movimento da non considerare (o lo ripristina).
    pub fn ignora_movimento(&self, movimento: &str, ignora: bool) -> Result<(), String> {
        let mut m = self.movimento(movimento)?;
        m.ignorato = ignora;
        if ignora {
            m.spesa.clear();
        }
        self.salva_movimento(&mut m)
    }

    /// Crea la spesa (carta aziendale, senza scontrino) da un movimento libero.
    pub fn crea_spesa_da_movimento(&self, movimento: &str, trasferta: &str) -> Result<Spesa, String> {
        self.db.transaction(|_| {
            let m = self.movimento(movimento)?;
            if m.euro <= 0 {
                return Err("è un accredito: non è una spesa".into());
            }
            if !m.spesa.is_empty() {
                return Err("il movimento ha già la sua spesa".into());
            }
            let t = self.trasferta(trasferta)?.ok_or("trasferta non trovata")?;
            if t.stato != StatoTrasferta::Aperta {
                return Err("la trasferta è chiusa: la nota spese non si cambia".into());
            }
            let mut sp = Spesa::nuova(trasferta, m.data);
            sp.esercente = m.descrizione.clone();
            sp.paese = t.paese.clone();
            sp.importo = m.importo;
            sp.valuta = m.valuta.clone();
            sp.cambio = m.cambio();
            sp.pagamento = Pagamento::CartaAziendale;
            sp.origine = Origine::Banca;
            sp.note = "Dall'estratto conto della carta: senza scontrino".into();
            self.salva_spesa(&mut sp)?;
            self.collega_movimento(&m.uuid, &sp.uuid)?;
            Ok(sp)
        })
    }

    /// Spese della carta aziendale della trasferta, nel periodo dei movimenti
    /// caricati, che non hanno un movimento: forse pagate in altro modo, o non
    /// ancora addebitate.
    pub fn spese_carta_senza_movimento(&self, trasferta: &str) -> Result<Vec<Spesa>, String> {
        let movimenti = self.movimenti_carta()?;
        let (Some(primo), Some(ultimo)) = (movimenti.iter().map(|m| m.data).min(), movimenti.iter().map(|m| m.data).max()) else {
            return Ok(Vec::new());
        };
        let abbinate: Vec<&str> = movimenti.iter().map(|m| m.spesa.as_str()).filter(|s| !s.is_empty()).collect();
        Ok(self
            .spese(trasferta)?
            .into_iter()
            .filter(|sp| sp.pagamento == Pagamento::CartaAziendale)
            .filter(|sp| !abbinate.contains(&sp.uuid.as_str()) && sp.data >= primo && sp.data <= ultimo)
            .collect())
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn d(g: u32, m: u32) -> Data {
        Data::new(2026, m, g).unwrap()
    }

    fn mov(giorno: Data, desc: &str, importo: i64, valuta: &str, euro: i64) -> MovimentoCarta {
        MovimentoCarta { data: giorno, contabile: giorno.piu_giorni(1), descrizione: desc.into(), importo, valuta: valuta.into(), euro, ..Default::default() }
    }

    #[test]
    fn import_abbinamento_e_spese_nuove() {
        let a = Archivio::memoria().unwrap();
        a.imposta_utente("Angelo Mandaglio").unwrap();
        let mut c = Commessa { numero: "23018".into(), ..Default::default() };
        a.salva_commessa(&mut c).unwrap();
        let mut t = Trasferta::nuova(&c.uuid, "", d(28, 11), "GB");
        t.ritorno = Some(d(4, 12));
        a.salva_trasferta(&mut t).unwrap();
        // scontrino della cena letto con un cambio stimato
        let mut cena = Spesa::nuova(&t.uuid, d(30, 11));
        cena.esercente = "Made in Italy".into();
        cena.importo = 52000;
        cena.valuta = "GBP".into();
        cena.cambio = 1.15;
        cena.pagamento = Pagamento::CartaAziendale;
        a.salva_spesa(&mut cena).unwrap();
        // spesa della carta che la banca non ha ancora addebitato
        let mut taxi = Spesa::nuova(&t.uuid, d(1, 12));
        taxi.importo = 15000;
        taxi.valuta = "GBP".into();
        taxi.cambio = 1.2;
        taxi.pagamento = Pagamento::CartaAziendale;
        a.salva_spesa(&mut taxi).unwrap();

        let movimenti = vec![
            mov(d(20, 10), "HILTON HOTELS", 200000, "GBP", 23666), // prima: non è di questa trasferta
            mov(d(30, 11), "MADE IN ITALY", 52000, "GBP", 6240),
            mov(d(30, 11), "DRIVE 4 YOU", 100000, "EUR", 10000),
            mov(d(2, 12), "MOXY CHESTER FOH", 26000, "GBP", 3120),
        ];
        assert_eq!(a.importa_movimenti(&movimenti).unwrap(), (4, 0, 1));
        // di nuovo lo stesso file: niente doppioni
        assert_eq!(a.importa_movimenti(&movimenti).unwrap(), (0, 4, 0));
        // nella trasferta solo i movimenti dei suoi giorni
        assert_eq!(a.movimenti_della_trasferta(&t.uuid).unwrap().len(), 3);
        // la cena prende gli euro della banca
        let letta = a.spese(&t.uuid).unwrap().into_iter().find(|s| s.uuid == cena.uuid).unwrap();
        assert_eq!(letta.euro_centesimi(), 6240);
        assert!((letta.cambio - 1.2).abs() < 1e-9);
        // il taxi è nel periodo ma la banca non lo ha
        assert_eq!(a.spese_carta_senza_movimento(&t.uuid).unwrap().iter().map(|s| s.uuid.clone()).collect::<Vec<_>>(), vec![taxi.uuid.clone()]);

        // movimento senza scontrino → spesa nuova nella trasferta del suo giorno
        let tutti = a.movimenti_carta().unwrap();
        let moxy = tutti.iter().find(|m| m.descrizione == "MOXY CHESTER FOH").unwrap();
        assert_eq!(a.spese_vicine(moxy, &t.uuid).unwrap().len(), 1); // il taxi
        let nuova = a.crea_spesa_da_movimento(&moxy.uuid, &t.uuid).unwrap();
        assert_eq!((nuova.euro_centesimi(), nuova.origine, nuova.pagamento), (3120, Origine::Banca, Pagamento::CartaAziendale));
        assert!(a.crea_spesa_da_movimento(&moxy.uuid, &t.uuid).is_err());

        // cancellata la spesa, il movimento torna libero
        a.elimina_spesa(&nuova.uuid).unwrap();
        assert!(a.movimenti_carta().unwrap().iter().find(|m| m.uuid == moxy.uuid).unwrap().spesa.is_empty());
        // ignorato: non si abbina più
        let drive = tutti.iter().find(|m| m.descrizione == "DRIVE 4 YOU").unwrap();
        a.ignora_movimento(&drive.uuid, true).unwrap();
        assert!(a.movimenti_carta().unwrap().iter().find(|m| m.uuid == drive.uuid).unwrap().ignorato);
        // collegato a mano al taxi: scollegato, il taxi torna «senza movimento»
        a.collega_movimento(&drive.uuid, &taxi.uuid).unwrap();
        assert_eq!(a.movimento_della_spesa(&taxi.uuid).unwrap().unwrap().uuid, drive.uuid);
        assert!(a.spese_carta_senza_movimento(&t.uuid).unwrap().is_empty());
        a.scollega_movimento(&drive.uuid).unwrap();
        assert_eq!(a.spese_carta_senza_movimento(&t.uuid).unwrap().len(), 1);

        // trasferta inviata: l'abbinamento non cambia la spesa, niente spese nuove
        let mut inviata = a.trasferta(&t.uuid).unwrap().unwrap();
        inviata.stato = StatoTrasferta::Inviata;
        a.salva_trasferta(&mut inviata).unwrap();
        let prima = a.spese(&t.uuid).unwrap().into_iter().find(|s| s.uuid == taxi.uuid).unwrap().cambio;
        a.collega_movimento(&drive.uuid, &taxi.uuid).unwrap();
        assert_eq!(a.spese(&t.uuid).unwrap().into_iter().find(|s| s.uuid == taxi.uuid).unwrap().cambio, prima);
        a.scollega_movimento(&drive.uuid).unwrap();
        assert!(a.crea_spesa_da_movimento(&drive.uuid, &t.uuid).is_err());
    }
}
