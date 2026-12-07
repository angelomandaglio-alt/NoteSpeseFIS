//! Incorpora l'icona e i dati di versione nell'eseguibile Windows.
//! L'icona per ora è quella di PERES (`assets/notespese.ico`).

fn main() {
    println!("cargo:rerun-if-changed=../../assets/notespese.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/notespese.ico");
        res.set("ProductName", "Note Spese FIS");
        res.set("FileDescription", "Note Spese FIS – note spese e ore di trasferta");
        res.set("CompanyName", "FIS Impianti");
        res.set("LegalCopyright", "FIS Impianti · progettato da Angelo Mandaglio 2026");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icona non incorporata: {e}");
        }
    }
}
