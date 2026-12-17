; Windows setup program for Floor Plan Builder (Inno Setup 6).
; Build from the repository root, after `cargo build --release`:
;   ISCC /DAppVersion=0.1.2 installer\fplanbuilder.iss
; Installs for the current user only, so it never asks for an administrator.

#ifndef AppVersion
  #error Pass the version: ISCC /DAppVersion=x.y.z installer\fplanbuilder.iss
#endif

[Setup]
AppId={{B7C0E2A4-5D1F-4C8E-9A63-2F4E8D1B7C95}
AppName=Floor Plan Builder
AppVersion={#AppVersion}
AppPublisher=John Zastrow
DefaultDirName={autopf}\Floor Plan Builder
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SourceDir=..
OutputDir=.
OutputBaseFilename=fplanbuilder-windows-x86_64-setup
UninstallDisplayIcon={app}\fplanbuilder.exe
SetupIconFile=assets\icon.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "target\release\fplanbuilder.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Floor Plan Builder"; Filename: "{app}\fplanbuilder.exe"
Name: "{autodesktop}\Floor Plan Builder"; Filename: "{app}\fplanbuilder.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\fplanbuilder.exe"; Description: "Start Floor Plan Builder"; Flags: nowait postinstall skipifsilent
