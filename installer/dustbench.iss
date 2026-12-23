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
AppPublisherURL=https://github.com/BennyGodwinM/dustbench
AppSupportURL=https://github.com/BennyGodwinM/dustbench/issues
AppUpdatesURL=https://github.com/BennyGodwinM/dustbench/releases
AppCopyright=Copyright (c) 2026 BennyGodwinM
VersionInfoVersion={#AppVersion}
VersionInfoCompany=Dustbench
VersionInfoDescription=Dustbench Setup
VersionInfoProductName=Dustbench
UninstallDisplayName=Dustbench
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
; dark like the app (needs Inno Setup 6.6 or newer), on the app's true black
WizardStyle=modern dark includetitlebar
WizardBackColor=#000000
; pictures drawn by tools\make-logo.ps1, one for each display scaling
WizardImageFile=wizard-large-202.png,wizard-large-269.png,wizard-large-336.png,wizard-large-403.png,wizard-large-430.png,wizard-large-498.png,wizard-large-534.png
WizardSmallImageFile=wizard-small-58.png,wizard-small-77.png,wizard-small-97.png,wizard-small-116.png,wizard-small-124.png,wizard-small-143.png,wizard-small-159.png
DisableWelcomePage=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; an update replaces the running program: ask to close it first
CloseApplications=yes
SetupIconFile={#SourceDir}\dustbench.ico
UninstallDisplayIcon={app}\dustbench.ico

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
; the window title names the version too
SetupWindowTitle=Setup - %1 {#AppVersion}
; a heading that fits on one line, and a line saying what the program is
WelcomeLabel1=Welcome to [name]
WelcomeLabel2=This will install [name/ver] on your computer.%n%nDustbench is a workbench for the DUST aerodynamic solver: geometry and meshing, runs, results, sweeps and stability.

[Tasks]
Name: "desktopicon"; Description: "Desktop shortcut"; GroupDescription: "Shortcuts"; Flags: unchecked
Name: "deps"; Description: "Set up WSL and DUST (asks before each download)"; GroupDescription: "DUST solver (optional)"; Flags: unchecked
Name: "depscoupled"; Description: "Add preCICE and MBDyn for coupled runs (long build)"; GroupDescription: "DUST solver (optional)"; Flags: unchecked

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
; the guide as a web page: a .md file has no program to open it on most computers
; (the same guide is inside the program, and USER_GUIDE.md stays in the folder for offline reading)
Name: "{group}\Dustbench user guide"; Filename: "https://bennygodwinm.github.io/dustbench/USER_GUIDE.html"; IconFilename: "{app}\dustbench.ico"
Name: "{autodesktop}\Dustbench"; Filename: "{app}\dustbench.exe"; IconFilename: "{app}\dustbench.ico"; Tasks: desktopicon

[Run]
Filename: "powershell.exe"; Parameters: "-NoLogo -NoExit -ExecutionPolicy Bypass -File ""{app}\setup\install-deps.ps1"""; Description: "Set up WSL and DUST"; Flags: postinstall shellexec skipifsilent; Tasks: deps and not depscoupled
Filename: "powershell.exe"; Parameters: "-NoLogo -NoExit -ExecutionPolicy Bypass -File ""{app}\setup\install-deps.ps1"" -Coupled"; Description: "Set up WSL, DUST, preCICE and MBDyn"; Flags: postinstall shellexec skipifsilent; Tasks: depscoupled
Filename: "{app}\dustbench.exe"; Description: "Start Dustbench"; Flags: postinstall nowait skipifsilent

[Code]
// The "Preparing to Install" page carries a red stop sign beside its text. That suits a real
// problem, but the page also appears only to ask whether to close the running program (the
// usual case during an update). Then the list of programs is showing: the sign is hidden and
// the page's contents are moved left into its place, in line with the other pages.
procedure CurPageChanged(CurPageID: Integer);
var
  Shift: Integer;
begin
  if (CurPageID = wpPreparing) and WizardForm.PreparingMemo.Visible then
  begin
    WizardForm.PreparingErrorBitmapImage.Visible := False;
    Shift := WizardForm.PreparingLabel.Left - WizardForm.PreparingErrorBitmapImage.Left;
    if Shift > 0 then
    begin
      WizardForm.PreparingLabel.Left := WizardForm.PreparingLabel.Left - Shift;
      WizardForm.PreparingLabel.Width := WizardForm.PreparingLabel.Width + Shift;
      WizardForm.PreparingMemo.Left := WizardForm.PreparingMemo.Left - Shift;
      WizardForm.PreparingMemo.Width := WizardForm.PreparingMemo.Width + Shift;
      WizardForm.PreparingYesRadio.Left := WizardForm.PreparingYesRadio.Left - Shift;
      WizardForm.PreparingNoRadio.Left := WizardForm.PreparingNoRadio.Left - Shift;
    end;
  end;
end;
