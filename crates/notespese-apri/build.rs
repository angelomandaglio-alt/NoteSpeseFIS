//! Icona e dati di versione di ApriNoteSpese.exe (assets/apri.ico).

fn main() {
    println!("cargo:rerun-if-changed=../../assets/apri.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        if std::path::Path::new("../../assets/apri.ico").exists() {
            res.set_icon("../../assets/apri.ico");
        } else {
            println!("cargo:warning=assets/apri.ico non trovata: exe senza icona");
        }
        res.set("ProductName", "Note Spese FIS");
        res.set("FileDescription", "Apri Note Spese – pagine del server");
        res.set("CompanyName", "FIS Impianti");
        res.set("LegalCopyright", "FIS Impianti · progettato da Angelo Mandaglio 2026");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icona non incorporata: {e}");
        }
    }
}
