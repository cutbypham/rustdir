#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

[Setup]
AppId={{8D6B4F7A-9C2D-4C1E-9B7A-3E1A5F9C2D10}
AppName=RustDir
AppVersion={#AppVersion}
AppPublisher=cutbypham
AppPublisherURL=https://github.com/cutbypham/rustdir
DefaultDirName={localappdata}\Programs\RustDir
DefaultGroupName=RustDir
PrivilegesRequired=lowest
OutputDir=dist
OutputBaseFilename=rustdir-{#AppVersion}-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\rustdir.exe
UsePreviousAppDir=yes
UsePreviousTasks=yes
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "target\release\rustdir.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\RustDir"; Filename: "{app}\rustdir.exe"; IconFilename: "{app}\rustdir.exe"
Name: "{autodesktop}\RustDir"; Filename: "{app}\rustdir.exe"; IconFilename: "{app}\rustdir.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\rustdir.exe"; Description: "{cm:LaunchProgram,RustDir}"; Flags: nowait postinstall
