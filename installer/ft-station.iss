; The Windows installers of FT Station, for Inno Setup 7. CI builds them from the root of the
; repository, after the programs and .github/scripts/bundle.py:
;
;   ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=x64 installer\ft-station.iss
;   ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=arm64 installer\ft-station.iss
;
; and the setup comes out in dist\ as ft-station-windows-<x86_64 or aarch64>-setup.exe.
;
; The operator chooses the folder, the programs (the window, the web page or both), and whether
; to install for all users (Program Files, with administrator rights) or for themselves alone
; (%LOCALAPPDATA%\Programs, without). Beside the programs go cty.dat, the licences and, on
; 64-bit Windows, Hamlib's DLLs: nothing else is needed to run. The settings, the log and the
; recordings are in %APPDATA%\ft-station, which uninstalling leaves.

#ifndef Version
  #error Give the version: ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=<x64 or arm64>
#endif
#ifndef Arch
  #error Give the architecture: ISCC.exe /DVersion=<the version in Cargo.toml> /DArch=<x64 or arm64>
#endif
#if Arch == "x64"
  #define Target "x86_64-pc-windows-msvc"
  #define Allowed "x64compatible"
  #define Machine "x86_64"
#elif Arch == "arm64"
  #define Target "aarch64-pc-windows-msvc"
  #define Allowed "arm64"
  #define Machine "aarch64"
#else
  #error Arch is x64 or arm64
#endif

[Setup]
; how Windows knows the program; a new value would install an update beside the program instead
; of over it
AppId={{C08DEE61-2953-4CE2-ACA5-98C04C4396FE}
AppName=FT Station
AppVersion={#Version}
AppVerName=FT Station {#Version}
AppPublisher=UR3PKI
AppPublisherURL=https://github.com/CyberDev-space/ft-station
AppSupportURL=https://github.com/CyberDev-space/ft-station/issues
AppUpdatesURL=https://github.com/CyberDev-space/ft-station/releases
VersionInfoVersion={#Version}
ArchitecturesAllowed={#Allowed}
ArchitecturesInstallIn64BitMode={#Allowed}
DefaultDirName={autopf}\FT Station
DefaultGroupName=FT Station
; the folder is always asked for, the Start menu folder never
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
MinVersion=10.0
; a running program holds its files: Setup offers to close it, as its own window closes, which
; releases PTT first
CloseApplications=yes
RestartApplications=no
SetupIconFile=..\assets\ft-station.ico
UninstallDisplayIcon={app}\ft-station.ico
UninstallDisplayName=FT Station
WizardStyle=modern
ShowLanguageDialog=auto
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=ft-station-windows-{#Machine}-setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[CustomMessages]
en.TypeFull=The window and the web page
uk.TypeFull=Вікно й веб-сторінка
en.TypeWindow=The window only
uk.TypeWindow=Лише вікно
en.TypeCustom=A choice of my own
uk.TypeCustom=На мій вибір
en.Desktop=FT Station: the station in a window
uk.Desktop=FT Station: станція у вікні
en.Web=FT Station Web: the station in a page of the browser, for other devices of the local network too
uk.Web=FT Station Web: станція на сторінці в браузері, зокрема для інших пристроїв локальної мережі

[Types]
Name: "full"; Description: "{cm:TypeFull}"
Name: "window"; Description: "{cm:TypeWindow}"
Name: "custom"; Description: "{cm:TypeCustom}"; Flags: iscustom

[Components]
Name: "desktop"; Description: "{cm:Desktop}"; Types: full window
Name: "web"; Description: "{cm:Web}"; Types: full

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\target\{#Target}\release\ft-station-desktop.exe"; DestDir: "{app}"; Components: desktop; Flags: ignoreversion
Source: "..\target\{#Target}\release\ft-station-web.exe"; DestDir: "{app}"; Components: web; Flags: ignoreversion
; cty.dat, the licences and, on 64-bit Windows, Hamlib's DLLs
Source: "..\bundle\{#Target}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\assets\ft-station.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\FT Station"; Filename: "{app}\ft-station-desktop.exe"; Components: desktop
Name: "{group}\FT Station Web"; Filename: "{app}\ft-station-web.exe"; Components: web
Name: "{autodesktop}\FT Station"; Filename: "{app}\ft-station-desktop.exe"; Components: desktop; Tasks: desktopicon
Name: "{autodesktop}\FT Station Web"; Filename: "{app}\ft-station-web.exe"; Components: web and not desktop; Tasks: desktopicon

[Run]
Filename: "{app}\ft-station-desktop.exe"; Description: "{cm:LaunchProgram,FT Station}"; Components: desktop; Flags: nowait postinstall skipifsilent
Filename: "{app}\ft-station-web.exe"; Description: "{cm:LaunchProgram,FT Station Web}"; Components: web and not desktop; Flags: nowait postinstall skipifsilent
