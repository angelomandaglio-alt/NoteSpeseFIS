; Note Spese FIS – note spese e ore di trasferta – script Inno Setup 6/7
; Compilare con: ISCC.exe installer\notespese.iss  (oppure con build_windows.bat)
;
; I dati NON stanno nella cartella del programma: ogni utente ha il suo
; database in %LOCALAPPDATA%\FIS\NoteSpese\notespese.db. Disinstallare o
; aggiornare il programma non tocca i dati.

#define AppName "Note Spese FIS"
#define AppExe "notespese.exe"
#define AppVersion "0.1.0"
#define AppPublisher "FIS Impianti"

[Setup]
AppId={{DAE0B8C4-11B2-4600-8ADA-8444980EC72E}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL=http://www.fisimpianti.it
DefaultDirName={autopf}\FIS\NoteSpese
DefaultGroupName=FIS\Note Spese
DisableDirPage=auto
DisableProgramGroupPage=auto
UninstallDisplayIcon={app}\{#AppExe}
SetupIconFile=..\assets\notespese.ico
OutputDir=Output
OutputBaseFilename=NoteSpese-Setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Windows 10 e 11, 64 bit
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
ShowLanguageDialog=auto

[Languages]
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; Comment: "Note spese e ore di trasferta"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{sys}\ie4uinit.exe"; Parameters: "-show"; Flags: runhidden skipifdoesntexist
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
