//! Salvataggio dei PDF e dei file Excel: finestra "Salva con nome" e apertura del file.

use super::Stato;

/// Chiede dove salvare un PDF (finestra "Salva con nome"), lo scrive e lo
/// apre con il programma predefinito di Windows.
pub fn salva_e_apri_pdf(stato: &mut Stato, nome: &str, crea: impl FnOnce() -> Result<Vec<u8>, String>) {
    salva_e_apri(stato, nome, "PDF", "pdf", crea)
}

/// Come [`salva_e_apri_pdf`], per un file Excel (.xlsx).
pub fn salva_e_apri_excel(stato: &mut Stato, nome: &str, crea: impl FnOnce() -> Result<Vec<u8>, String>) {
    salva_e_apri(stato, nome, "Excel", "xlsx", crea)
}

fn salva_e_apri(
    stato: &mut Stato,
    nome: &str,
    tipo: &str,
    estensione: &str,
    crea: impl FnOnce() -> Result<Vec<u8>, String>,
) {
    let Some(file) = rfd::FileDialog::new()
        .set_file_name(nome)
        .add_filter(tipo, &[estensione])
        .save_file()
    else {
        return;
    };
    match crea().and_then(|b| std::fs::write(&file, b).map_err(|e| e.to_string())) {
        Ok(()) => {
            stato.ok(format!("{tipo} salvato in {}", file.display()));
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("explorer").arg(&file).spawn();
            }
        }
        Err(e) => stato.errore(format!("{tipo} non creato: {e}")),
    }
}
