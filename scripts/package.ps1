# Assemble a local Windows x64 build with its matching engines.
param([ValidatePattern('^[a-zA-Z0-9-]+$')][string]$Name='Feint')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    if (!(Test-Path .\runtime\sing-box.exe) -or !(Test-Path .\runtime\xray.exe)) {
        & .\scripts\cores.ps1
    }
    $expected = @{
        'sing-box' = '221a7ecb4e3caa723f77976ed4e085d625f54d776d1425492aeef4a90cb814d6'
        'xray' = 'ae822a90c80378365c4656b6606b3f226d36aa7cd4c1255c37fb8f031fcab3eb'
    }
    foreach ($coreName in $expected.Keys) {
        if ((Get-FileHash -LiteralPath ".\runtime\$coreName.exe" -Algorithm SHA256).Hash -ne $expected[$coreName]) {
            throw "$coreName differs from the pinned build. Run scripts/cores.ps1."
        }
    }
    cargo build --locked --release -j 6
    if ($LASTEXITCODE -ne 0) { throw 'Rust release build failed.' }
    $dest = ".\dist\$Name"
    New-Item -ItemType Directory -Force -Path "$dest\runtime" | Out-Null
    & .\scripts\zapret.ps1 -Destination "$dest\runtime\zapret"
    Copy-Item -LiteralPath .\target\release\feint-desktop.exe -Destination "$dest\Feint.exe" -Force
    Copy-Item -LiteralPath .\runtime\sing-box.exe, .\runtime\xray.exe -Destination "$dest\runtime" -Force
    Copy-Item -LiteralPath .\runtime\v1.14.11\sing-box-1.14.11-windows-amd64\LICENSE -Destination "$dest\runtime\LICENSE.sing-box" -Force
    Copy-Item -LiteralPath .\runtime\v26.12.22\LICENSE -Destination "$dest\runtime\LICENSE.xray" -Force
    Copy-Item -LiteralPath .\README.md, .\scripts\Register-Feint.ps1 -Destination $dest -Force
    Copy-Item -LiteralPath .\assets\Comfortaa-OFL.txt, .\assets\Bitcount-OFL.txt, .\assets\AllertaStencil-OFL.txt -Destination "$dest\runtime" -Force
    Copy-Item -LiteralPath .\assets\hugeicons\LICENSE.md -Destination "$dest\runtime\LICENSE.hugeicons.md" -Force
    Copy-Item -LiteralPath .\assets\flags\LICENSE -Destination "$dest\runtime\LICENSE.flag-icons" -Force
    New-Item -ItemType Directory -Force -Path "$dest\static" | Out-Null
    Copy-Item -LiteralPath .\static\banner.png -Destination "$dest\static" -Force
    if (Test-Path .\CHECKLIST.md) { Copy-Item -LiteralPath .\CHECKLIST.md -Destination $dest -Force }
    Write-Output (Resolve-Path "$dest\Feint.exe").Path
} finally {
    Pop-Location
}
