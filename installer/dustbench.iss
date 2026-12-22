; Inno Setup script for Dustbench. Built by the release workflow:
;   iscc /DAppVersion=0.1.0 /DSourceDir=..\dist\stage installer\dustbench.iss
; The result, Dustbench-<version>-setup.exe, is the file the in-app update
; check looks for in a GitHub release (name contains "setup", ends in .exe).

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\stage"
#endif

[Setup]
AppId={{7C0E3B6A-52D4-4E0B-9C1F-D5B7A1E4C2F9}
AppName=Dustbench
AppVersion={#AppVersion}
AppPublisher=Dustbench
DefaultDirName={autopf}\Dustbench
DefaultGroupName=Dustbench
DisableProgramGroupPage=yes
; installs for the current user: no administrator rights needed
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\dist
OutputBaseFilename=Dustbench-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; an update replaces the running program: ask to close it first
CloseApplications=yes
SetupIconFile={#SourceDir}\dustbench.ico
UninstallDisplayIcon={app}\dustbench.ico

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "deps"; Description: "Set up WSL and DUST after installing (each step asks before it downloads anything)"; Flags: unchecked
Name: "depscoupled"; Description: "Include preCICE and MBDyn for coupled runs (long build)"; Flags: unchecked

[Files]
Source: "{#SourceDir}\dustbench.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\dustbench.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\USER_GUIDE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\setup\install-deps.ps1"; DestDir: "{app}\setup"; Flags: ignoreversion
Source: "{#SourceDir}\setup\setup-wsl.sh"; DestDir: "{app}\setup"; Flags: ignoreversion

[Icons]
Name: "{group}\Dustbench"; Filename: "{app}\dustbench.exe"; WorkingDir: "{app}"; IconFilename: "{app}\dustbench.ico"
Name: "{group}\Dustbench user guide"; Filename: "{app}\USER_GUIDE.md"; IconFilename: "{app}\dustbench.ico"
Name: "{autodesktop}\Dustbench"; Filename: "{app}\dustbench.exe"; IconFilename: "{app}\dustbench.ico"; Tasks: desktopicon

[Run]
Filename: "powershell.exe"; Parameters: "-NoLogo -NoExit -ExecutionPolicy Bypass -File ""{app}\setup\install-deps.ps1"""; Description: "Set up WSL and DUST"; Flags: postinstall shellexec skipifsilent; Tasks: deps and not depscoupled
Filename: "powershell.exe"; Parameters: "-NoLogo -NoExit -ExecutionPolicy Bypass -File ""{app}\setup\install-deps.ps1"" -Coupled"; Description: "Set up WSL, DUST, preCICE and MBDyn"; Flags: postinstall shellexec skipifsilent; Tasks: depscoupled
Filename: "{app}\dustbench.exe"; Description: "Start Dustbench"; Flags: postinstall nowait skipifsilent
