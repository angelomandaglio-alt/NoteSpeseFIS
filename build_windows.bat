@echo off
rem ============================================================
rem  Note Spese FIS - note spese e ore di trasferta
rem  compilazione per Windows 10/11 (64 bit)
rem  1) compila ed esegue i test della libreria notespese-core
rem     (calcolo delle ore, database, calendario, fusi orari)
rem  2) compila target\release\notespese.exe
rem  3) se Inno Setup 6 o 7 e' installato, crea l'installer in installer\Output
rem
rem  Serve Rust (https://rustup.rs) con Visual Studio Build Tools (C++):
rem  SQLite viene compilato dentro notespese.exe, non serve installare altro.
rem  Le librerie (egui 0.29.1, SQLite) sono le stesse di PERES.
rem ============================================================
chcp 65001 >nul
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERRORE] Rust non e' installato. Scaricalo da https://rustup.rs
    pause
    exit /b 1
)

echo.
echo === Test della libreria notespese-core ===
cargo test --release -p notespese-core -p notespese-server
if errorlevel 1 (
    echo [ERRORE] Test non superati.
    pause
    exit /b 1
)

echo.
echo === Compilazione release ===
cargo build --release -p notespese
if errorlevel 1 (
    echo [ERRORE] Compilazione non riuscita.
    pause
    exit /b 1
)
echo.
echo === Server di prova ===
cargo build --release -p notespese-server
if errorlevel 1 (
    echo [ERRORE] Server non compilato.
    pause
    exit /b 1
)
echo.
echo === Apri Note Spese (per responsabili e amministrazione) ===
cargo build --release -p notespese-apri
if errorlevel 1 (
    echo [ERRORE] ApriNoteSpese non compilato.
    pause
    exit /b 1
)
echo.
echo Server:    target\release\notespese-server.exe  (pagine: http://localhost:8080)
echo Pagine:    target\release\ApriNoteSpese.exe  (da copiare sul Desktop dei responsabili)
echo Programma: target\release\notespese.exe
echo Database:  %LOCALAPPDATA%\FIS\NoteSpese\notespese.db

rem --- installer da dare ai colleghi (serve Inno Setup 6 o 7, come per PERES)
set "ISCC="
if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if exist "%ProgramFiles(x86)%\Inno Setup 7\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 7\ISCC.exe"
if exist "%ProgramFiles%\Inno Setup 7\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 7\ISCC.exe"
if exist "%LocalAppData%\Programs\Inno Setup 7\ISCC.exe" set "ISCC=%LocalAppData%\Programs\Inno Setup 7\ISCC.exe"
if exist "%LocalAppData%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LocalAppData%\Programs\Inno Setup 6\ISCC.exe"
if defined ISCC (
    echo.
    echo === Creazione installer ===
    "%ISCC%" installer\notespese.iss
    if errorlevel 1 (
        echo [ERRORE] Installer non creato.
    ) else (
        echo Installer: installer\Output\NoteSpese-Setup-0.1.0.exe
    )
) else (
    echo.
    echo Inno Setup 6 o 7 non trovato: installer non creato.
    echo Per crearlo installa Inno Setup da https://jrsoftware.org/isdl.php e rilancia questo file.
)
echo.
pause
