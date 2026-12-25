# Official Windows x64 release assets. Check each GitHub release digest before extraction.
$ErrorActionPreference = 'Stop'
$root = Join-Path (Split-Path $PSScriptRoot) 'runtime'
New-Item -ItemType Directory -Force -Path $root | Out-Null
function Install-FeintCore($repo, $version, $archive, $digest, $name) {
    $out = Join-Path $root $archive
    $dir = Join-Path $root $version
    curl.exe --proto '=https' --proto-redir '=https' --retry 2 -fsSL "https://github.com/$repo/releases/download/$version/$archive" -o $out
    if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $out -Algorithm SHA256).Hash -ne $digest) {
        throw "$archive download or SHA256 check failed."
    }
    Expand-Archive -LiteralPath $out -DestinationPath $dir -Force
    $exe = Get-ChildItem -LiteralPath $dir -Recurse -Filter "$name.exe" | Select-Object -First 1
    Copy-Item -LiteralPath $exe.FullName -Destination (Join-Path $root "$name.exe") -Force
    & (Join-Path $root "$name.exe") version
}
Install-FeintCore 'SagerNet/sing-box' 'v1.14.11' 'sing-box-1.14.11-windows-amd64.zip' '8cccfc8e6c8f1fe5c52095f62140b86c0b507a94b94010db4281b7dec7c27405' 'sing-box'
Install-FeintCore 'XTLS/Xray-core' 'v26.12.22' 'Xray-windows-64.zip' '911102b2e68f91e38c44a54081657c25c586a1f4119a809b68e24c2e382a369d' 'xray'