# Builds the import libraries (lib<name>.a) the linker needs for a few
# Windows DLLs. The Rust "gnullvm" toolchain ships import libraries for only
# a handful of core DLLs. This script reads the export names from the
# system's own DLLs and has the toolchain's linker turn them into import
# libraries. Nothing is downloaded. Re-run it only if a lib*.a here is missing:
#     .\make-importlib.ps1            (all of them)
#     .\make-importlib.ps1 gdi32      (just one)
param([string[]]$Names = @('opengl32', 'shell32', 'gdi32', 'advapi32'))
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$lld = Join-Path (& rustc --print sysroot) 'lib\rustlib\x86_64-pc-windows-gnullvm\bin\rust-lld.exe'

function Get-ExportNames([string]$Dll) {
    $b = [IO.File]::ReadAllBytes($Dll)
    $u16 = { param($o) [BitConverter]::ToUInt16($b, $o) }
    $u32 = { param($o) [BitConverter]::ToUInt32($b, $o) }
    $pe = & $u32 0x3C
    if ((& $u32 $pe) -ne 0x4550) { throw "$Dll is not a PE file" }
    $nSections = & $u16 ($pe + 6)
    $optSize = & $u16 ($pe + 20)
    $opt = $pe + 24
    if ((& $u16 $opt) -ne 0x20B) { throw "$Dll is not a 64-bit DLL" }
    $exportRva = & $u32 ($opt + 112)
    $sections = @()
    for ($i = 0; $i -lt $nSections; $i++) {
        $s = $opt + $optSize + 40 * $i
        $sections += , @((& $u32 ($s + 12)), (& $u32 ($s + 8)), (& $u32 ($s + 20)))   # rva, size, file offset
    }
    $off = {
        param($rva)
        foreach ($s in $sections) { if ($rva -ge $s[0] -and $rva -lt $s[0] + $s[1]) { return $rva - $s[0] + $s[2] } }
        throw "address $rva is outside every section"
    }
    $dir = & $off $exportRva
    $count = & $u32 ($dir + 24)
    $names = & $off (& $u32 ($dir + 32))
    $out = New-Object System.Collections.Generic.List[string]
    for ($i = 0; $i -lt $count; $i++) {
        $p = & $off (& $u32 ($names + 4 * $i))
        $e = $p
        while ($b[$e] -ne 0) { $e++ }
        $out.Add([Text.Encoding]::ASCII.GetString($b, $p, $e - $p))
    }
    return $out
}

foreach ($name in $Names) {
    $exports = Get-ExportNames "$env:SystemRoot\System32\$name.dll"
    $def = Join-Path $here "$name.def"
    [IO.File]::WriteAllLines($def, @("LIBRARY $name.dll", 'EXPORTS') + ($exports | ForEach-Object { "    $_" }))
    # the linker insists on a .lib extension; the archive format is what MinGW-style linking expects
    $tmp = Join-Path $here "$name-import.lib"
    & $lld -flavor link "/def:$def" "/out:$tmp" /machine:x64
    if ($LASTEXITCODE -ne 0) { throw "rust-lld failed for $name" }
    Move-Item -Force $tmp (Join-Path $here "lib$name.a")
    "$($exports.Count) exports -> lib$name.a"
}
