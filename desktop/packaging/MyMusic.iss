#ifndef AppVersion
  #error AppVersion required
#endif
[Setup]
AppId={{BA9492CD-052B-44E6-A587-4B419EFF8B43}
AppName=Моя музыка
AppVersion={#AppVersion}
AppPublisher=Holorigg
AppPublisherURL=https://github.com/Holorigg/ya-music-downloader
AppUpdatesURL=https://github.com/Holorigg/ya-music-downloader/releases
DefaultDirName={localappdata}\Programs\MyMusic
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
MinVersion=10.0.19045
DisableProgramGroupPage=yes
DisableWelcomePage=no
WizardStyle=modern
SetupIconFile=..\music.ico
UninstallDisplayIcon={app}\MyMusic.exe
OutputDir=..\dist\rust
OutputBaseFilename=MyMusic-Setup
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
[Tasks]
Name: "desktopicon"; Description: "Создать ярлык на рабочем столе"
[Files]
Source: "..\dist\rust\MyMusic.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\dist\rust\THIRD-PARTY.txt"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{userprograms}\Моя музыка"; Filename: "{app}\MyMusic.exe"; Check: not WizardNoIcons
Name: "{userdesktop}\Моя музыка"; Filename: "{app}\MyMusic.exe"; Tasks: desktopicon
[Run]
Filename: "{app}\MyMusic.exe"; Description: "Запустить приложение «Моя музыка»"; Flags: nowait postinstall skipifsilent
[UninstallDelete]
Type: files; Name: "{app}\last-check"
