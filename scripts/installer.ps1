# Per-user x64 MSI. The bundle contains only the portable release manifest.
param([switch]$UseExisting)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    if (!$UseExisting) { & .\scripts\package.ps1 -Name Feint-Next }
    $wix = "$PWD\target\wix314"
    $zip = "$PWD\target\wix314.zip"
    if (!(Test-Path $zip)) {
        curl.exe -fsSL 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -o $zip
        if ($LASTEXITCODE) { throw 'WiX download failed' }
    }
    if ((Get-FileHash $zip).Hash -ne '6AC824E1642D6F7277D0ED7EA09411A508F6116BA6FAE0AA5F2C7DAA2FF43D31') { throw 'WiX checksum mismatch' }
    Expand-Archive -LiteralPath $zip -DestinationPath $wix -Force
    $source = (Resolve-Path .\dist\Feint-Next).Path
    $out = "$PWD\target\msi"
    New-Item -ItemType Directory -Force $out | Out-Null
    $version = (Get-Content Cargo.toml | Select-String '^version = "(\d+\.\d+\.\d+)"$' | Select-Object -First 1).Matches.Groups[1].Value
    if (!$version) { throw 'Expected a numeric Cargo version' }
    $manifest = [ordered]@{
        INSTALLDIR = @('Feint.exe','README.md','Register-Feint.ps1')
        StaticDir = @('banner.png')
        RuntimeDir = @('sing-box.exe','xray.exe','LICENSE.xray','LICENSE.sing-box','LICENSE.hugeicons.md','LICENSE.flag-icons','AllertaStencil-OFL.txt','Bitcount-OFL.txt','Comfortaa-OFL.txt')
        ZapretDir = @('winws.exe','WinDivert64.sys','cygwin1.dll','WinDivert.dll','GPL-3.0-or-later.txt','LICENSE.WinDivert','LICENSE.zapret')
    }
    $folders = @{INSTALLDIR='';StaticDir='static';RuntimeDir='runtime';ZapretDir='runtime\zapret'}
    $files = foreach ($dir in $manifest.Keys) {
        $base = Join-Path $source $folders[$dir]
        foreach ($name in $manifest[$dir]) {
            $id = 'F_' + ($name -replace '[^a-zA-Z0-9]', '_')
            $path = [Security.SecurityElement]::Escape((Join-Path $base $name))
            $shortcut = if ($name -eq 'Feint.exe') {
                '<Shortcut Id="FeintStart" Directory="ProgramMenuFolder" Name="Feint" WorkingDirectory="INSTALLDIR" Advertise="no" />'
            } else { '' }
            $remove = ""
            if ($name -eq 'Feint.exe') {
                $remove = '<RemoveFolder Id="StaticDir" Directory="StaticDir" On="uninstall"/><RemoveFolder Id="ZapretDir" Directory="ZapretDir" On="uninstall"/><RemoveFolder Id="RuntimeDir" Directory="RuntimeDir" On="uninstall"/><RemoveFolder Id="INSTALLDIR" Directory="INSTALLDIR" On="uninstall"/><RemoveFolder Id="ProgramsDir" Directory="ProgramsDir" On="uninstall"/>'
            }
            # Stable component GUID derived from the relative installation path.
            $bytes = [Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes("FeintDesktop/$dir/$name"))
            $guid = [Guid]::new([byte[]]$bytes[0..15]).ToString('B')
            @"
            <Component Id="C_$id" Directory="$dir" Guid="$guid" Win64="yes">
                <RegistryValue Root="HKCU" Key="Software\Feint\Desktop\Installer" Name="$id" Type="integer" Value="1" KeyPath="yes"/>
                <File Id="$id" Name="$name" Source="$path">$shortcut</File>
                $remove
            </Component>
"@
        }
    }
    $ico = Get-ChildItem 'target/release/build/feint-desktop-*/out/Feint.ico' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    $xml = @"
<Wix xmlns="http://schemas.microsoft.com/wix/2006/wi">
  <Product Id="*" Name="Feint" Language="1033" Version="$version" Manufacturer="Feint" UpgradeCode="{550FD55B-4734-4BBA-8CC5-7ED53BA5AF55}">
    <Package InstallerVersion="500" Compressed="yes" InstallScope="perUser" InstallPrivileges="limited" Platform="x64"/>
    <MajorUpgrade AllowSameVersionUpgrades="yes" DowngradeErrorMessage="A newer Feint version is installed."/>
    <MediaTemplate EmbedCab="yes" CompressionLevel="medium"/>
    <Icon Id="FeintIcon.ico" SourceFile="$([Security.SecurityElement]::Escape($ico.FullName))"/>
    <Property Id="ARPPRODUCTICON" Value="FeintIcon.ico"/>

    <Directory Id="TARGETDIR" Name="SourceDir">
      <Directory Id="ProgramMenuFolder"/>
      <Directory Id="LocalAppDataFolder">
        <Directory Id="ProgramsDir" Name="Programs">
          <Directory Id="INSTALLDIR" Name="Feint">
            <Directory Id="StaticDir" Name="static"/>
            <Directory Id="RuntimeDir" Name="runtime">
              <Directory Id="ZapretDir" Name="zapret"/>
            </Directory>
          </Directory>
        </Directory>
      </Directory>
    </Directory>
    <Feature Id="Client" Title="Feint" Level="1">
$($files -join [Environment]::NewLine)
    </Feature>
    <UIRef Id="WixUI_Minimal"/>
    <WixVariable Id="WixUILicenseRtf" Value="$([Security.SecurityElement]::Escape($out))\notice.rtf"/>
  </Product>
</Wix>
"@
    [IO.File]::WriteAllText("$out\client.wxs", $xml)
    [IO.File]::WriteAllText("$out\notice.rtf", '{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs22\b Feint for Windows\b0\par\par Installs Feint for the current Windows user in LocalAppData\textbackslash Programs\textbackslash Feint and adds a Start menu shortcut.\par\par VPN and Zapret need administrator privileges when used. Installation does not start a tunnel, install a driver or change your proxy settings.\par\par Third-party components retain their own licenses. See the runtime directory. Uninstalling leaves your local profiles and settings intact.}')
    & "$wix\candle.exe" -nologo -out "$out\client.wixobj" "$out\client.wxs"
    if ($LASTEXITCODE) { throw 'WiX compile failed' }
    & "$wix\light.exe" -nologo -ext WixUIExtension -spdb -out "$PWD\dist\Feint-Setup-x64.msi" "$out\client.wixobj"
    if ($LASTEXITCODE) { throw 'WiX link failed' }
    Get-Item .\dist\Feint-Setup-x64.msi | Select-Object Name,Length
} finally { Pop-Location }
