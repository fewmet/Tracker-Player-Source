#define Exe ".build\target\release\native.exe"
#define Version GetVersionNumbersString(Exe)

[Setup]
AppId={{6C0B5C0E-6B0B-4B0E-9A53-7F6D2C1E54A1}
AppName=Tracker Player
AppVersion={#Version}
AppPublisher=fewmet
AppPublisherURL=https://trackerplayer.duckdns.org
VersionInfoVersion={#Version}
; for the current user only, so Windows never asks for an administrator
PrivilegesRequired=lowest
DefaultDirName={autopf}\Tracker Player
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\tracker-player.exe
UninstallDisplayName=Tracker Player
OutputDir=dist
OutputBaseFilename=Tracker Player Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=force

[Tasks]
Name: desktop; Description: "Put a shortcut on the desktop"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "tracker-player.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Tracker Player"; Filename: "{app}\tracker-player.exe"; AppUserModelID: "Fewmet.TrackerPlayer"
Name: "{autodesktop}\Tracker Player"; Filename: "{app}\tracker-player.exe"; AppUserModelID: "Fewmet.TrackerPlayer"; Tasks: desktop

[Run]
Filename: "{app}\tracker-player.exe"; Description: "Open Tracker Player"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; saved songs go, playlists and settings stay in case the app comes back
Type: filesandordirs; Name: "{localappdata}\TrackerPlayer\cache"
Type: filesandordirs; Name: "{localappdata}\TrackerPlayer\audio"
Type: filesandordirs; Name: "{localappdata}\TrackerPlayer\covers"
Type: filesandordirs; Name: "{localappdata}\TrackerPlayer\moving"
Type: filesandordirs; Name: "{localappdata}\TrackerPlayer\lists"
Type: filesandordirs; Name: "{localappdata}\TrackerPlayer\update"
