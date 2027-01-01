; =============================================================================
; DM Studio — Script Installer Windows (Inno Setup 6)
; Developer : PT. Diamond Inti Solusindo, Semarang, Jawa Tengah
; Copyright : (c) 2025 - 2026 PT. Diamond Inti Solusindo
; =============================================================================

#ifndef MyAppVersion
  #define MyAppVersion "5.0.6-rc-1"
#endif

#define MyAppName "DM Studio"
#define MyAppPublisher "PT. Diamond Inti Solusindo"
#define MyAppURL "https://github.com/PiccaArt/DM-Studio"
#define MyAppExeName "DM Studio.exe"
#define MyAppAssocName "DM Studio Project"
#define MyAppAssocExt ".dmps"
#define MyAppAssocKey "DMStudio.Project"

[Setup]
AppId={{8F5E2B41-3C9D-4A72-9B14-6E20DMSTUDIO5}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} v{#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
AppUpdatesURL={#MyAppURL}/releases
AppCopyright=Copyright (C) 2025 - 2026 {#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ChangesAssociations=yes
SetupIconFile=..\assets\dm_studio.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName} v{#MyAppVersion}
OutputDir=..\dist
OutputBaseFilename=DM-Studio-v{#MyAppVersion}-Setup-x64
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "associate"; Description: "Associate .dmps project files with {#MyAppName}"; GroupDescription: "File Associations:"

[Files]
Source: "..\dist\staging\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\lang\*.ini"; DestDir: "{app}\lang"; Flags: ignoreversion
Source: "..\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Asosiasi file proyek .dmps dengan ikon khusus (resource index 1 pada DM Studio.exe)
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocExt}"; ValueType: string; ValueName: ""; ValueData: "{#MyAppAssocKey}"; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}"; ValueType: string; ValueName: ""; ValueData: "{#MyAppAssocName}"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},1"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: associate

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
