; Inno Setup: Anonimizza, installazione per utente (nessun diritto di amministratore).
; Compilare con: ISCC.exe installer\anonimizza.iss
; Richiede ..\eseguibile\anonimizza.exe (cargo build --release e copia dell'exe).

#define MyAppName "Anonimizza"
#define MyAppVersion "1.0.0"
#define MyAppExe "anonimizza.exe"

[Setup]
AppId={{A7F3C2D1-5B84-4E6A-9C10-3D2E8F4B6A71}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=Felipe Herrera
DefaultDirName={localappdata}\Programs\Anonimizza
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=anonimizza-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName={#MyAppName}

[Languages]
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[Files]
Source: "..\eseguibile\{#MyAppExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"
; Collegamento in "Invia a" (shell:sendto)
Name: "{usersendto}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"
Name: "{userdesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Crea un collegamento sul desktop"; GroupDescription: "Collegamenti:"; Flags: unchecked

[Registry]
; Voce "Anonimizza con Anonimizza" in Esplora risorse: solo HKCU, rimossa alla disinstallazione.
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\Anonimizza"; ValueType: string; ValueName: ""; ValueData: "Anonimizza con Anonimizza"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.pdf\shell\Anonimizza\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.docx\shell\Anonimizza"; ValueType: string; ValueName: ""; ValueData: "Anonimizza con Anonimizza"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.docx\shell\Anonimizza\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\Anonimizza"; ValueType: string; ValueName: ""; ValueData: "Anonimizza con Anonimizza"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\Anonimizza\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\Anonimizza"; ValueType: string; ValueName: ""; ValueData: "Anonimizza con Anonimizza"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\Anonimizza\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\Anonimizza"; ValueType: string; ValueName: ""; ValueData: "Anonimizza con Anonimizza"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\Anonimizza\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExe}"" ""%1"""

[Run]
Filename: "{app}\{#MyAppExe}"; Description: "Avvia Anonimizza"; Flags: nowait postinstall skipifsilent
