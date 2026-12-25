# Download the pinned Windows x64 runtime. No services are started here.
param([string]$Destination)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
$runtime=Join-Path $root 'runtime\zapret'
$source='https://raw.githubusercontent.com/bol-van/zapret-win-bundle/12ca9245f2bac518ad412268e1387698f12e89d5/zapret-winws'
$files=@{
    'winws.exe'=@("$source/winws.exe",'2DA71E80878DC270AC83F5893ECBB841F9752A57F1DA8FF9325636B4346BC632')
    'WinDivert.dll'=@("$source/WinDivert.dll",'16ABD6A029E65557C6A309BEA7B13BF81FFF4E193567582E1CDDBF6719F323E0')
    'WinDivert64.sys'=@("$source/WinDivert64.sys",'8DA085332782708D8767BCACE5327A6EC7283C17CFB85E40B03CD2323A90DDC2')
    'cygwin1.dll'=@("$source/cygwin1.dll",'103104A52E5293CE418944725DF19E2BF81AD9269B9A120D71D39028E821499B')
    'LICENSE.zapret'=@('https://raw.githubusercontent.com/bol-van/zapret/master/docs/LICENSE.txt','DCF5ABD3E5D876C1065982871C0CEC7368C0E61FC795C541798729516BB6B54F')
    'LICENSE.WinDivert'=@('https://raw.githubusercontent.com/basil00/WinDivert/master/LICENSE','14A0CB5214D536E4FDAE6AA3F5696F981EEDA106CD026E9794BBA489EE79D628')
    'GPL-3.0-or-later.txt'=@('https://raw.githubusercontent.com/spdx/license-list-data/main/text/GPL-3.0-or-later.txt','FB981668C18A279E285FC4D83FBA1E836CC84DD4DAA73C9697D3CFD2D8ACA6E0')
}
New-Item -ItemType Directory -Force -Path $runtime | Out-Null
if($Destination){New-Item -ItemType Directory -Force -Path $Destination | Out-Null}
foreach ($name in $files.Keys) {
    $file=Join-Path $runtime $name
    $url,$sha=$files[$name]
    if(!(Test-Path -LiteralPath $file)){
        $temp="$file.download"
        curl.exe --proto '=https' --proto-redir '=https' --retry 2 -fsSL $url -o $temp
        if($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $temp).Hash -ne $sha){throw "Invalid download for $name"}
        Move-Item -LiteralPath $temp -Destination $file
    }
    if ((Get-FileHash -LiteralPath $file).Hash -ne $sha){throw "$name differs from pinned Zapret bundle."}
    if ($name -eq 'WinDivert64.sys' -and (Get-AuthenticodeSignature -LiteralPath $file).Status -ne 'Valid'){throw 'Invalid WinDivert driver signature.'}
    if ($Destination){Copy-Item -LiteralPath $file -Destination $Destination -Force}
}
