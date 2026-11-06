#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef AppIdentity
  #define AppIdentity "PhotoViewer.6D9875E3-2FC8-4608-9A30-5E35D4BD09D5"
#endif

#ifndef RegistryName
  #define RegistryName "PhotoViewer"
#endif
#define ProgId RegistryName + ".Image"
#define Capabilities "Software\" + RegistryName + "\Capabilities"

[Setup]
AppId={#AppIdentity}
AppName=PhotoViewer
AppVersion={#AppVersion}
VersionInfoVersion={#NumericVersion}
AppPublisher=PhotoViewer contributors
AppPublisherURL=https://github.com/cheng0810/photo-viewer
DefaultDirName={localappdata}\Programs\PhotoViewer
DefaultGroupName=PhotoViewer
DisableProgramGroupPage=yes
AllowNoIcons=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=PhotoViewer-{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\icons\app.ico
UninstallDisplayIcon={app}\photo-viewer.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
ChangesAssociations=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesetraditional"; MessagesFile: "compiler:Languages\ChineseTraditional.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\PhotoViewer"; Filename: "{app}\photo-viewer.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\PhotoViewer"; Filename: "{app}\photo-viewer.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
; Offers PhotoViewer in Open with and Default apps. Nothing here sets a default handler:
; the extensions' own default values and the user's UserChoice are never written.
Root: HKCU; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "PhotoViewer"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\photo-viewer.exe,0"
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\photo-viewer.exe"" ""%1"""
; Another program may share this generic name, so only this installer's subkey is removed.
Root: HKCU; Subkey: "Software\{#RegistryName}"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "{#Capabilities}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "PhotoViewer"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast photo viewer"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\photo-viewer.exe,0"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".jpg"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".jpeg"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".png"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".webp"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".bmp"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".gif"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".tif"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".tiff"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".heic"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "{#Capabilities}\FileAssociations"; ValueType: string; ValueName: ".heif"; ValueData: "{#ProgId}"
Root: HKCU; Subkey: "Software\Classes\.jpg"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.jpeg"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.png"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.webp"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.bmp"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.gif"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.tif"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.tiff"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.heic"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.heif"; Flags: uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.jpg\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.jpeg\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.png\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.webp\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.bmp\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.gif\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.tif\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.tiff\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.heic\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\.heif\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#RegistryName}"; ValueData: "{#Capabilities}"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\photo-viewer.exe"; Description: "{cm:LaunchProgram,PhotoViewer}"; Flags: nowait postinstall skipifsilent unchecked
