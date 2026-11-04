#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef AppIdentity
  #define AppIdentity "PhotoViewer.6D9875E3-2FC8-4608-9A30-5E35D4BD09D5"
#endif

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

[Run]
Filename: "{app}\photo-viewer.exe"; Description: "{cm:LaunchProgram,PhotoViewer}"; Flags: nowait postinstall skipifsilent unchecked
