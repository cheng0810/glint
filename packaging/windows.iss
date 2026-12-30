#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef AppIdentity
  #define AppIdentity "Glint.2379BAE3-75C9-4077-905C-9BD4F31B8797"
#endif

; Registry names are unique because uninstalling deletes them. Users see only "Glint".
#ifndef RegistryName
  #define RegistryName "Glint.2379BAE3"
#endif
; Uninstalling deletes the saved settings here, so tests use a folder of their own.
#ifndef SettingsFolder
  #define SettingsFolder "{localappdata}\Glint"
#endif
#define ProgId RegistryName + ".Image"
#define Capabilities "Software\" + RegistryName + "\Capabilities"

[Setup]
AppId={#AppIdentity}
AppName=Glint
AppVersion={#AppVersion}
VersionInfoVersion={#NumericVersion}
AppPublisher=Glint contributors
AppPublisherURL=https://github.com/cheng0810/glint
DefaultDirName={localappdata}\Programs\Glint
DefaultGroupName=Glint
DisableProgramGroupPage=yes
AllowNoIcons=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=Glint-{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\icons\app.ico
UninstallDisplayIcon={app}\glint.exe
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

[UninstallDelete]
Type: files; Name: "{#SettingsFolder}\window.txt"
Type: files; Name: "{#SettingsFolder}\sort.txt"
Type: files; Name: "{#SettingsFolder}\settings.txt"
Type: files; Name: "{#SettingsFolder}\colors.txt"
Type: files; Name: "{#SettingsFolder}\folders.txt"
Type: files; Name: "{#SettingsFolder}\folders.*.new"
Type: files; Name: "{#SettingsFolder}\print-*"
Type: files; Name: "{#SettingsFolder}\update.txt"
Type: filesandordirs; Name: "{#SettingsFolder}\update"
Type: filesandordirs; Name: "{#SettingsFolder}\marks"
Type: dirifempty; Name: "{#SettingsFolder}"

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Glint"; Filename: "{app}\glint.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\Glint"; Filename: "{app}\glint.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Registry]
; Offers Glint in Open with and Default apps. Nothing here sets a default handler:
; the extensions' own default values and the user's UserChoice are never written.
Root: HKCU; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueData: "Glint"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\glint.exe,0"
Root: HKCU; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\glint.exe"" ""%1"""
Root: HKCU; Subkey: "Software\{#RegistryName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Glint"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Fast photo viewer"
Root: HKCU; Subkey: "{#Capabilities}"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\glint.exe,0"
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
Filename: "{app}\glint.exe"; Description: "{cm:LaunchProgram,Glint}"; Flags: nowait postinstall skipifsilent unchecked
; Glint passes the photo to open again, or a dash, when it was asked to restart for an update.
Filename: "{app}\glint.exe"; Parameters: "{code:PhotoToReopen}"; Flags: nowait; Check: RestartRequested

[Code]
function RestartRequested: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|}') <> '';
end;

function PhotoToReopen(Param: String): String;
begin
  Result := ExpandConstant('{param:RELAUNCH|}');
  if Result = '-' then
    Result := ''
  else
    Result := AddQuotes(Result);
end;
