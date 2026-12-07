# Note Spese FIS

Note spese e ore di trasferta per i tecnici FIS Impianti.
Le specifiche complete sono nel documento "Specifiche – App Note Spese".

## Stato (passo 1 di 7 – base)

* **notespese-core** (libreria, nessuna interfaccia, andrà anche su Android):
  * database SQLite con UUID, date di modifica, autore, dispositivo,
    cancellazione logica e registro delle modifiche (pronto per il server);
  * tabelle di riferimento con valori iniziali: categorie, natura
    dell'intervento, tipi di assenza, mezzi, persone, clienti, valute, paesi
    (fuso e alfabeto), regole del contratto;
  * commesse, trasferte (= note spese), spese, blocchi orari, assenze;
  * calendario (domeniche, festività italiane, San Francesco dal 2026,
    patrono aggiungibile), fusi orari con ora legale;
  * **calcolo del foglio ore** con le regole decise (prime 8 ore in ordine di
    orario, mai ordinarie prima delle 06:00, straordinario prime 2 ore e
    successive, notturno, sabato, festivo, viaggio entro/oltre le 8 ore).
    Provato sulla settimana 41/2026, commessa 23018 (il rientro di sabato da
    Londra dà 9,5 h, come nel daily report).
* **notespese** (programma per PC, egui 0.29.1 come PERES):
  * pagina Commesse e trasferte;
  * Impostazioni: tabelle di riferimento con frecce su/giù, rinomina e
    cancellazione che aggiornano i riferimenti;
  * icone e logo di PERES, tabelle con colonne regolabili, MAIUSC+F3.

## Compilare

Doppio clic su `build_windows.bat`: esegue i test della libreria e crea
`target\release\notespese.exe`.

Il database sta in `%LOCALAPPDATA%\FIS\NoteSpese\notespese.db`
(altra cartella: `notespese.exe --cartella <percorso>`).

## Prossimi passi

2. Spese inserite a mano (pagamento, categoria, persone, giustificativi).
3. Pagina del foglio ore, ferie e permessi.
4. Prove: testo arabo/hindi/giapponese in egui, motori OCR.
5. Lettura automatica degli scontrini.
6. Estratto della banca e controllo incrociato.
7. Documenti in uscita (nota spese, daily report, report mensile ore) e
   controllo della busta paga.
