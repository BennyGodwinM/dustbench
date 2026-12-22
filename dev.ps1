# Build helper. Usage:  .\dev.ps1 build | test | run | release | package
#
#   release   builds dist\dustbench.exe
#   package   builds dist\Dustbench-<version>-windows.zip: the program, the guide,
#             and the script installer (Install.cmd). The setup .exe is built by
#             the GitHub release workflow, which has Inno Setup.
#
# Why it exists: Windows limits paths to 260 characters and Cargo's build
# folders are deeply nested, so when this project sits in a long path the
# build cache is redirected to a short one under %LOCALAPPDATA%.
param([string]$cmd = "run", [Parameter(ValueFromRemainingArguments = $true)]$rest)

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
if (-not $env:CARGO_TARGET_DIR -and $PSScriptRoot.Length -gt 60) {
    $env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\dustbench-build"
}
Push-Location $PSScriptRoot
try {
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
    switch ($cmd) {
        "build"   { cargo build @rest }
        "test"    { cargo test @rest }
        "run"     { cargo run --release @rest }
        "release" {
            cargo build --release @rest
            if ($LASTEXITCODE -eq 0) {
                New-Item -ItemType Directory -Force "dist" | Out-Null
                Copy-Item "$target\release\dustbench.exe" "dist\dustbench.exe" -Force
                Write-Host "Built dist\dustbench.exe"
            }
        }
        "package" {
            cargo build --release @rest
            if ($LASTEXITCODE -eq 0) {
                $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
                $stage = "dist\stage"
                if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
                New-Item -ItemType Directory -Force "$stage\setup" | Out-Null
                Copy-Item "$target\release\dustbench.exe" $stage
                Copy-Item "$target\release\dustbench.exe" "dist\dustbench.exe" -Force
                Copy-Item docs\USER_GUIDE.md, README.md, LICENSE $stage
                Copy-Item assets\dustbench.ico $stage
                Copy-Item installer\install-deps.ps1, installer\setup-wsl.sh "$stage\setup"
                Copy-Item installer\install.ps1, installer\Install.cmd $stage
                $zip = "dist\Dustbench-$version-windows.zip"
                if (Test-Path $zip) { Remove-Item $zip -Force }
                Compress-Archive -Path "$stage\*" -DestinationPath $zip
                Write-Host "Built $zip"
            }
        }
        default   { Write-Host "Usage: .\dev.ps1 build | test | run | release | package" }
    }
} finally { Pop-Location }
exit $LASTEXITCODE
