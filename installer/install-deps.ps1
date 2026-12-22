<#
Dustbench: set up what DUST needs on this PC.

  1. WSL with Ubuntu (Windows' built-in Linux layer). Needs administrator
     rights and one restart of Windows.
  2. Inside Ubuntu: compilers and libraries, then DUST built from source.
  3. Optional, for runs coupled to MBDyn: preCICE, pyprecice, MBDyn, and DUST
     built with the coupling switched on.

Every step says what it will download or install and asks first. Nothing is
changed without a "y". Run it again at any time: finished steps are skipped.

Usage:  install-deps.ps1 [-Coupled] [-Distro Ubuntu-22.04]
#>
param(
    [switch]$Coupled,
    [string]$Distro = "Ubuntu-22.04"
)

$ErrorActionPreference = 'Stop'
$env:WSL_UTF8 = '1'   # wsl.exe prints UTF-16 otherwise
# read that UTF-8 as UTF-8, so a folder name with accents survives
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

function Ask([string]$question) {
    $answer = Read-Host "$question [y/N]"
    return $answer -match '^(y|yes)$'
}
function Say([string]$text) { Write-Host ""; Write-Host "== $text" -ForegroundColor Cyan }

Write-Host "Dustbench dependency set-up" -ForegroundColor White
Write-Host "This sets up WSL, Ubuntu and DUST. It asks before each download or installation."

# --------------------------------------------------------------------------
Say "Step 1: WSL with $Distro"
$wsl = Get-Command wsl.exe -ErrorAction SilentlyContinue
$distros = @()
if ($wsl) {
    try { $distros = @(& wsl.exe -l -q 2>$null | ForEach-Object { ($_ -replace "`0", '').Trim() } | Where-Object { $_ }) } catch { $distros = @() }
}
if ($distros -notcontains $Distro) {
    Write-Host "$Distro is not installed in WSL."
    Write-Host "Installing it runs:  wsl --install -d $Distro"
    Write-Host "Windows downloads Ubuntu from Microsoft (about 0.5 GB), asks for administrator rights,"
    Write-Host "and may need a restart. Afterwards Ubuntu opens once and asks you to choose a user name and password."
    if (-not (Ask "Install WSL with $Distro now?")) {
        Write-Host "Nothing was changed. Run this script again when you are ready."
        return
    }
    $install = Start-Process -FilePath "wsl.exe" -ArgumentList "--install -d $Distro" -Verb RunAs -Wait -PassThru
    if ($install.ExitCode -ne 0) {
        Write-Host "wsl --install stopped with exit code $($install.ExitCode). Nothing else was done." -ForegroundColor Yellow
        return
    }
    Write-Host ""
    Write-Host "If Windows asked for a restart, restart now. Then start '$Distro' once from the Start menu,"
    Write-Host "choose a user name and password, and run this script again to continue with step 2."
    return
}
Write-Host "$Distro is installed."

# --------------------------------------------------------------------------
Say "Step 2: DUST inside $Distro"
if (-not $Coupled) {
    Write-Host "Runs coupled to MBDyn (dynamics and dynamic stability) need preCICE and MBDyn as well."
    Write-Host "That adds a long build (often 30 minutes or more)."
    $Coupled = Ask "Also set up preCICE and MBDyn for coupled runs?"
}

$script = Join-Path $PSScriptRoot "setup-wsl.sh"
if (-not (Test-Path $script)) { throw "setup-wsl.sh was not found next to this script ($PSScriptRoot)." }
# --exec hands the arguments over as they are, with no Linux shell reading them first
$linuxPath = (& wsl.exe -d $Distro --exec wslpath -a -u ($script -replace '\\', '/')).Trim()
$quotedPath = $linuxPath.Replace("'", "'\''")
$flag = if ($Coupled) { "--coupled" } else { "" }

Write-Host "The rest happens inside Ubuntu. It will ask for your Ubuntu password (sudo) to install packages."
# a copy with Linux line endings, so the script runs whatever Windows did to it
& wsl.exe -d $Distro --exec bash -c "tr -d '\r' < '$quotedPath' > /tmp/dustbench-setup.sh && bash /tmp/dustbench-setup.sh $flag"
if ($LASTEXITCODE -ne 0) {
    Write-Host ""
    Write-Host "The set-up inside Ubuntu stopped with an error (exit code $LASTEXITCODE)." -ForegroundColor Yellow
    Write-Host "Read the last lines above; fix what they name and run this script again."
    return
}

Say "Finished"
Write-Host "In Dustbench: Project page, choose 'DUST inside WSL', set the WSL distribution to '$Distro'"
Write-Host "if it is not your default, and click Test connection."
if ($Coupled) {
    Write-Host "For coupled runs, enter the two folders printed above on the Structure & coupling page."
}
