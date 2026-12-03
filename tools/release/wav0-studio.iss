; Inno Setup script for the wav0 Studio Windows installer (wav0 Studio is a modified version
; of Device, github.com/devicedaw/device, AGPL-3.0-or-later).
; Built by tools/release/package-windows.ps1, which passes AppVersion, SourceDir (the staged
; app folder) and OutputDir.

#ifndef AppVersion
  #error AppVersion is not defined
#endif

[Setup]
; A fixed id: later versions upgrade this install instead of adding a second one. wav0 Studio has
; its own id so it never upgrades over an installed copy of upstream Device.
AppId={{310EF746-672E-4041-8206-76D691DEE9E8}
AppName=wav0 Studio
AppVersion={#AppVersion}
AppVerName=wav0 Studio {#AppVersion}
DefaultDirName={autopf}\wav0 Studio
DefaultGroupName=wav0 Studio
UsePreviousGroup=no
UninstallDisplayIcon={app}\wav0-studio.exe
; The installer's own icon; the app's icon is built into wav0-studio.exe (crates/dstudio-app/build.rs).
SetupIconFile=..\..\crates\dstudio-app\icons\wav0.ico
OutputDir={#OutputDir}
OutputBaseFilename=wav0-Studio-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Per-user install by default (no admin prompt); the user can choose all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline dialog
#ifexist SourceDir + "\LICENSE"
LicenseFile={#SourceDir}\LICENSE
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\wav0 Studio"; Filename: "{app}\wav0-studio.exe"
Name: "{group}\Uninstall wav0 Studio"; Filename: "{uninstallexe}"
Name: "{autodesktop}\wav0 Studio"; Filename: "{app}\wav0-studio.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\wav0-studio.exe"; Description: "{cm:LaunchProgram,wav0 Studio}"; Flags: nowait postinstall skipifsilent
