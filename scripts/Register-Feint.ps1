# Optional user-level URL handler for a portable Feint installation.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'Feint.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Run this script next to Feint.exe.' }
$root = 'HKCU:\Software\Classes\feint'
$open = "$root\shell\open\command"
$command = '"{0}" "%1"' -f $exe
if (Test-Path -LiteralPath $root) {
    if ((Test-Path -LiteralPath $open) -and (Get-Item -LiteralPath $open).GetValue('') -eq $command) { return }
    throw 'The feint protocol already belongs to another installation.'
}
New-Item -Path $open -Force | Out-Null
Set-Item -LiteralPath $root -Value 'URL:Feint'
New-ItemProperty -LiteralPath $root -Name 'URL Protocol' -Value '' -PropertyType String | Out-Null
Set-Item -LiteralPath $open -Value $command
