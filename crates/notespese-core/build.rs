//! Fuori da Windows e Android (prove su Linux) SQLite è quello del sistema.

fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "windows" && os != "android" {
        println!("cargo:rustc-link-lib=sqlite3");
    }
}
