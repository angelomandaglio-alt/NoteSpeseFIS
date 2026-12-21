//! PDF allegati come giustificativi: ogni pagina diventa una foto JPEG,
//! così va nella nota spese, al server e al telefono come le altre foto.
//!
//! Si usa il lettore PDF di Windows (Windows.Data.Pdf, presente da
//! Windows 10) tramite PowerShell: niente componenti da aggiungere.

use std::path::{Path, PathBuf};

/// Larghezza delle pagine in pixel (A4 ≈ 190 dpi: si legge bene anche il QR).
const LARGHEZZA: u32 = 1600;

/// È un PDF? (guarda i primi byte, non l'estensione)
pub fn e_pdf(dati: &[u8]) -> bool {
    dati.starts_with(b"%PDF")
}

/// Converte il PDF in una foto per pagina; restituisce i file JPEG creati
/// (in una cartella temporanea), nell'ordine delle pagine.
pub fn pagine_in_foto(pdf: &Path) -> Result<Vec<PathBuf>, String> {
    let nome = pdf
        .file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "documento".into());
    let ora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let cartella = std::env::temp_dir().join("NoteSpeseFIS").join(format!("pdf-{ora}"));
    std::fs::create_dir_all(&cartella).map_err(|e| format!("cartella temporanea: {e}"))?;
    let script = cartella.join("converti.ps1");
    std::fs::write(&script, SCRIPT).map_err(|e| format!("cartella temporanea: {e}"))?;
    let pdf_assoluto = std::fs::canonicalize(pdf).unwrap_or_else(|_| pdf.to_path_buf());

    let mut comando = std::process::Command::new("powershell");
    comando
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        // i percorsi passano per variabili d'ambiente: niente problemi di virgolette
        .env("NS_PDF", senza_prefisso(&pdf_assoluto))
        .env("NS_CARTELLA", senza_prefisso(&cartella))
        .env("NS_NOME", &nome)
        .env("NS_LARGHEZZA", LARGHEZZA.to_string());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        comando.creation_flags(CREATE_NO_WINDOW);
    }
    let uscita = comando
        .output()
        .map_err(|e| format!("non riesco ad aprire il lettore PDF di Windows: {e}"))?;
    let _ = std::fs::remove_file(&script);
    if !uscita.status.success() {
        let errore = String::from_utf8_lossy(&uscita.stderr);
        let riga = errore.lines().find(|r| !r.trim().is_empty()).unwrap_or("").trim().to_string();
        return Err(if riga.is_empty() {
            "il PDF non si legge (protetto da password o rovinato?)".into()
        } else {
            format!("il PDF non si legge: {riga}")
        });
    }
    let mut pagine: Vec<PathBuf> = std::fs::read_dir(&cartella)
        .map_err(|e| e.to_string())?
        .filter_map(|v| v.ok().map(|v| v.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg")))
        .collect();
    // i nomi hanno il numero di pagina a 3 cifre: l'ordine alfabetico è quello giusto
    pagine.sort();
    if pagine.is_empty() {
        return Err("il PDF non ha pagine".into());
    }
    Ok(pagine)
}

/// `canonicalize` su Windows aggiunge `\\?\`: le API di Windows.Storage non lo vogliono.
fn senza_prefisso(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$metodi = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 }
$conRisultato = $metodi | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
$senzaRisultato = $metodi | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' } | Select-Object -First 1
function Aspetta($op, [Type]$tipo) {
    $t = $conRisultato.MakeGenericMethod($tipo).Invoke($null, @($op))
    $t.Wait(-1) | Out-Null
    $t.Result
}
function AspettaAzione($op) {
    $t = $senzaRisultato.Invoke($null, @($op))
    $t.Wait(-1) | Out-Null
}
[Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime] | Out-Null
[Windows.Storage.StorageFolder, Windows.Storage, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Pdf.PdfDocument, Windows.Data.Pdf, ContentType = WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapEncoder, Windows.Graphics.Imaging, ContentType = WindowsRuntime] | Out-Null

$file = Aspetta ([Windows.Storage.StorageFile]::GetFileFromPathAsync($env:NS_PDF)) ([Windows.Storage.StorageFile])
$doc = Aspetta ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
$cartella = Aspetta ([Windows.Storage.StorageFolder]::GetFolderFromPathAsync($env:NS_CARTELLA)) ([Windows.Storage.StorageFolder])
for ($i = 0; $i -lt $doc.PageCount; $i++) {
    $pagina = $doc.GetPage([uint32]$i)
    $opzioni = New-Object Windows.Data.Pdf.PdfPageRenderOptions
    $opzioni.DestinationWidth = [uint32]$env:NS_LARGHEZZA
    $opzioni.BitmapEncoderId = [Windows.Graphics.Imaging.BitmapEncoder]::JpegEncoderId
    $nome = '{0} - pag. {1:D3}.jpg' -f $env:NS_NOME, ($i + 1)
    $uscita = Aspetta ($cartella.CreateFileAsync($nome, [Windows.Storage.CreationCollisionOption]::ReplaceExisting)) ([Windows.Storage.StorageFile])
    $flusso = Aspetta ($uscita.OpenAsync([Windows.Storage.FileAccessMode]::ReadWrite)) ([Windows.Storage.Streams.IRandomAccessStream])
    AspettaAzione ($pagina.RenderToStreamAsync($flusso, $opzioni))
    $flusso.Dispose()
    $pagina.Dispose()
}
"#;
