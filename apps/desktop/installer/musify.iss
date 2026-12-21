; Musify for Windows installer (Inno Setup 6). Build it with ..\scripts\package.ps1, which
; builds the release exe first. It needs no network and installs per user: no admin rights,
; Start menu shortcut, optional desktop shortcut, an Apps & features entry with uninstall.

#ifndef AppVersion
  #define AppVersion "0.3.1"
#endif
#ifndef ExePath
  #define ExePath "..\target\dist\musify.exe"
#endif
#ifndef PlaybackDir
  #error Run scripts\package.ps1 to verify the playback files before packaging
#endif

#define MyAppName "Musify"
#define MyAppExeName "musify.exe"

[Setup]
; Stable per-app id: the same GUID on every build, so upgrades replace the old install.
AppId={{5475B7A9-7B17-4E96-8DB7-F7EE9E4DF14F}
AppName={#MyAppName}
AppVersion={#AppVersion}
AppPublisher=Musify
AppPublisherURL=https://github.com/huuunleashed/Musify
AppSupportURL=https://github.com/huuunleashed/Musify
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
OutputDir=output
OutputBaseFilename=Musify-Setup-{#AppVersion}
SetupIconFile=..\assets\musify.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
CloseApplications=force
RestartApplications=no
AppMutex=MusifyDesktopInstaller

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Tạo phím tắt trên màn hình nền"; GroupDescription: "Phím tắt:"; Flags: checkedonce

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PlaybackDir}\yt-dlp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#PlaybackDir}\yt-dlp.tar.gz"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#PlaybackDir}\GPL-3.0-or-later.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "yt-dlp-notice.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
; The fonts built into the exe are under the SIL Open Font License, which travels with them.
Source: "..\assets\fonts\OFL-*.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Chạy Musify"; Flags: nowait postinstall skipifsilent
; An ordinary exit stays closed. Only the in-app restart button requests a relaunch.
Filename: "{app}\{#MyAppExeName}"; Flags: nowait skipifnotsilent; Check: RestartRequested

[Code]
function RestartRequested: Boolean;
begin
  Result := ExpandConstant('{param:MUSIFYRESTART|0}') = '1';
end;
