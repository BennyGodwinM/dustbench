<#
Dustbench installer (no administrator rights needed).

Copies the program to your user profile, adds a Start-menu entry and an entry
under "Installed apps" for removing it, then offers to set up DUST's
dependencies. Run it from the unpacked release folder:

    Install.cmd            (double-click)
    install.ps1 -Dependencies     also start the dependency set-up without asking
    install.ps1 -Uninstall        remove Dustbench again

Projects are never touched: they live in the folders you chose for them.
#>
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\Dustbench"),
    [switch]$Dependencies,
    [switch]$Uninstall,
    [switch]$NoShortcut,   # for testing: leave Start menu and "Installed apps" alone
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'
$name = "Dustbench"
$startMenu = Join-Path ([Environment]::GetFolderPath('Programs')) "$name.lnk"
$regKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$name"

function Stop-Running {
    $running = Get-Process -Name dustbench -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -like "$InstallDir*") }
    if ($running) {
        Write-Host "Dustbench is running from $InstallDir. Close it, then press Enter."
        if (-not $Quiet) { [void](Read-Host) }
    }
}

if ($Uninstall) {
    Stop-Running
    if (-not $NoShortcut) {
        if (Test-Path $startMenu) { Remove-Item $startMenu -Force }
        if (Test-Path $regKey) { Remove-Item $regKey -Recurse -Force }
    }
    if (Test-Path $InstallDir) { Remove-Item $InstallDir -Recurse -Force }
    Write-Host "Dustbench was removed. Your projects and the settings in %APPDATA%\Dustbench were left alone."
    return
}

$source = $PSScriptRoot
$exe = Join-Path $source "dustbench.exe"
if (-not (Test-Path $exe)) { throw "dustbench.exe was not found next to this script ($source)." }
$version = (& $exe --version 2>$null | Select-Object -First 1) -replace '^\D*', ''
if (-not $version) { $version = "0.0.0" }

Write-Host "Installing Dustbench $version to $InstallDir"
Stop-Running
New-Item -ItemType Directory -Force $InstallDir | Out-Null
New-Item -ItemType Directory -Force (Join-Path $InstallDir "setup") | Out-Null
Copy-Item $exe $InstallDir -Force
$icon = Join-Path $InstallDir "dustbench.ico"
if (Test-Path (Join-Path $source "dustbench.ico")) { Copy-Item (Join-Path $source "dustbench.ico") $InstallDir -Force }
if (-not (Test-Path $icon)) { $icon = Join-Path $InstallDir "dustbench.exe" }
foreach ($doc in "USER_GUIDE.md", "README.md", "LICENSE") {
    if (Test-Path (Join-Path $source $doc)) { Copy-Item (Join-Path $source $doc) $InstallDir -Force }
}
foreach ($file in "install-deps.ps1", "setup-wsl.sh") {
    $from = @((Join-Path $source "setup\$file"), (Join-Path $source $file)) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($from) { Copy-Item $from (Join-Path $InstallDir "setup") -Force }
}
Copy-Item (Join-Path $source "install.ps1") (Join-Path $InstallDir "setup\install.ps1") -Force

if (-not $NoShortcut) {
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($startMenu)
    $link.TargetPath = Join-Path $InstallDir "dustbench.exe"
    $link.WorkingDirectory = $InstallDir
    $link.Description = "Workbench for the DUST aerodynamic solver"
    $link.IconLocation = "$icon,0"
    $link.Save()

    New-Item -Path $regKey -Force | Out-Null
    $uninstall = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\setup\install.ps1`" -Uninstall -InstallDir `"$InstallDir`""
    Set-ItemProperty $regKey -Name DisplayName -Value $name
    Set-ItemProperty $regKey -Name DisplayVersion -Value $version
    Set-ItemProperty $regKey -Name Publisher -Value "Dustbench"
    Set-ItemProperty $regKey -Name InstallLocation -Value $InstallDir
    Set-ItemProperty $regKey -Name DisplayIcon -Value $icon
    Set-ItemProperty $regKey -Name UninstallString -Value $uninstall
    Set-ItemProperty $regKey -Name NoModify -Value 1 -Type DWord
    Set-ItemProperty $regKey -Name NoRepair -Value 1 -Type DWord
}
Write-Host "Installed. Start it from the Start menu: $name"

if ($Quiet) { return }
Write-Host ""
Write-Host "DUST itself is a Linux program and runs inside WSL. Dustbench can also be tried without it (demo mode)."
if ($Dependencies -or ((Read-Host "Set up WSL and DUST now? Each step asks before it downloads anything [y/N]") -match '^(y|yes)$')) {
    & (Join-Path $InstallDir "setup\install-deps.ps1")
} else {
    Write-Host "You can do this later from Dustbench: Project page, 'Set up DUST, MBDyn and preCICE in WSL...'."
}
