# Feint Desktop 🌌

<p align="center">
  <img src="static/banner.png" alt="Feint Desktop banner">
</p>

> 🌙 One small window for your VPN, local proxy and private network.

`feint-desktop-app` is the Rust client for the Feint network. Sign in with
Feint or import your own servers, choose which traffic goes through the
tunnel and check the connection from the same window. The interface uses
[zgx](https://zgx.zeron.sh/rust) and Hayo Veil. 👾

## 🌌 Contents

- [Architecture](#-architecture)
- [Protocols](#-protocols)
- [Installation](#-installation)
- [First connection](#-first-connection)
- [Feint account](#-feint-account)
- [Profiles](#-profiles)
- [Routing](#-routing)
- [Diagnostics](#-diagnostics)
- [Configuration](#-configuration)
- [Windows integration](#-windows-integration)
- [VPN Kill Switch](#-vpn-kill-switch)
- [Zapret](#-zapret)
- [Storage and privacy](#-storage-and-privacy)
- [Development](#-development)
- [Project structure](#-project-structure)
- [Current boundaries](#-current-boundaries)
- [Quality](#-quality)
- [Upstream](#-upstream)

## ✨ Architecture

Feint starts one session for the selected server. It passes the engine
configuration through standard input. Other profiles stay in the app.

```text
Apps ── TUN or local proxy ── sing-box ──┬── VPN server
                                         ├── Xray ── VLESS server
                                         ├── Tailscale devices
                                         └── Direct connection

Windows web traffic ── WinDivert + winws ── Direct connection (Zapret)
```

sing-box manages routing, HTTPS DNS and the local HTTP/SOCKS5 listener.
Xray receives VLESS traffic over an authenticated loopback SOCKS5 bridge
with UDP support. Feint reads traffic counters from the local control API.
A connected status means the local engine answered. Use the IP check or
speed test to check the remote connection.

## 🪐 Protocols

| Server link | Engine | Manual entry |
| --- | --- | --- |
| VLESS Reality | Xray | Import |
| Hysteria2 | sing-box | Import or form |
| Trojan TLS | sing-box | Import or form |
| VMess over WebSocket and TLS | sing-box | Import |
| Shadowsocks | sing-box | Import |

The importer reads Feint share links and subscriptions. It accepts a limited
set of JSON structures described under [Profiles](#-profiles).

## 🌙 Installation

Open **Releases** in the project repository and choose the package for your OS. Download
`SHA256SUMS` from the same release and compare the checksum before opening it.

| Platform | Release asset | Start |
| --- | --- | --- |
| Windows x64 | `Feint-Setup-x64.msi` | Install for your account and open Feint from Start |
| Windows x64, portable | `Feint-Windows-x64.zip` | Extract the whole folder and open `Feint.exe` |
| macOS, Apple silicon | `Feint-macOS-arm64.zip` | Extract `Feint.app` and move it to Applications |
| macOS, Intel | `Feint-macOS-x64.zip` | Extract `Feint.app` and move it to Applications |
| Linux x64 | `Feint-Linux-x64.tar.gz` | Extract the archive and run `./Feint/Feint` |

Keep the runtime beside the executable. Windows preview builds are unsigned.
The macOS app uses an ad hoc signature and has no Apple notarization.
Gatekeeper may block it. Linux builds target Ubuntu 24.04 with a graphical
session, D-Bus, an unlocked Secret Service keyring and a desktop file portal.

The Windows installer uses `%LOCALAPPDATA%\Programs\Feint`. Exit Feint before
uninstalling from Windows Settings. Uninstalling leaves your profiles and
Tailscale state in the [data directory](#-storage-and-privacy).

## 🚀 First connection

1. Switch to English under **Настройки → Приложение → Язык · English**
   and press **Сохранить**, or keep Russian.
2. Open **Settings → Import** and paste an HTTPS subscription, Base64 feed
   or server link. You can also sign in from the account button at bottom left.
   Enter your Feint username, then your password. An email or phone number
   works if it is your registered username.
3. Pick a server. Select **Proxy** for individual apps or **VPN** for a
   system tunnel. Windows also offers [Zapret](#-zapret).
4. Press **Connect**. In Proxy mode, point your app's HTTP or SOCKS5 proxy
   to `127.0.0.1:32187`. Windows can apply that setting automatically.
   Press the same button again to disconnect.

**VPN** changes system routing and DNS. Windows requires administrator
privileges. macOS and Linux start in **Proxy** mode. Their experimental TUN
mode needs permission to create a network interface and install routes.
Feint ships no privileged helper for these platforms.

## 🧑 Feint account

Click the avatar at the bottom left to see access status, wallet balance,
traffic and subscription count. An initial appears when the avatar is
missing or unavailable. You can sign in even with no subscriptions.

- **Personal details** updates your nickname, phone or email. The API only
  accepts changes to populated contact fields if the new value is nonempty.
- **Avatar** accepts a direct image URL from `i.pinimg.com`. The client fetches
  the image separately, without Feint cookies. To clear it, choose
  **Remove avatar** and save.
- **Change password** requires the current password and signs out other
  devices. **Pause access** and **Resume access** affect the whole account.
- **Sync subscriptions** fetches the latest list from Feint and imports
  the feeds. Signing out leaves downloaded VPN profiles on this device.
  Remove those profiles separately on a shared computer.

## 👾 Profiles

Click the profile name above the server list to switch profiles. The active
profile appears first. **Настроить профиль** shows usage and expiry if provided,
and lets you rename the active profile, manage refresh or remove it.
Account sign-in groups its feeds in one profile. Older encrypted files load
automatically.

During import or sign-in, choose **Отменить** to cancel the request. Dismissing
the sheet lets the request continue in the background. Use the × beside the
loading dots in the header to cancel. A new background import keeps the active
profile and the current page. Starting another import or connecting cancels
a pending request.

Use the three dots on a server to rename it locally, mark it as a favorite
or export its original link. For local profiles, replace a server by pasting
a new link or delete it. Servers from subscriptions stay under the provider's
control. Use the star by the search field to filter the active profile.
A refresh preserves aliases, favorites and selection for matched servers.
The first server is used if the selected endpoint disappears.

- **Вручную** creates a single-server Trojan TLS or Hysteria2 profile.
- **Файл или QR** accepts UTF-8 link lists, Base64, supported JSON and PNG
  or JPEG containing one QR code. Text is limited to 2 MiB. Images are limited
  to 8 MiB and 4096 pixels per side. JSON accepts an array of links, an object
  with a `servers` array of links or URL objects, or VMess WS/TLS share objects.
  Arbitrary engine configurations are unsupported.
- **Экспорт** previews a QR code and lets you copy the original server URI
  or save the PNG. Feint checks that the branded QR decodes to the original
  link and can use a plain QR for dense links.
  Both contain credentials in plain text. Keep them private. A legacy server
  without an original URI needs a subscription refresh or reimport for export.
- **Автообновление** follows `profile-update-interval` (1–720 hours) unless
  overridden. If absent, enable manually for a 24-hour interval. The scheduler
  runs on the disconnected VPN or Proxy home screen with no open sheet. Failed updates keep
  the saved data. Titles use `profile-title` when available.
- Paste `feint://import/` followed by a link, or pass the complete deep link
  as the first argument to Feint. On Windows, for optional browser handling, run
  `Register-Feint.ps1` from the installed folder once for the current Windows
  user. The running copy can accept a link on Windows while disconnected with no other
  action pending. Review it in the import sheet. URLs may appear in browser
  history or process arguments. Only accept links from trusted sources.

## 🛰 Routing

**Exclude** sends matches directly. **Only listed** sends matches through the
selected server and everything else directly. Applications match by executable
name in VPN mode. Select a file or type a process name. Windows also suggests
running programs. Domains match their subdomains. Encrypted DNS and literal IP
addresses can limit domain matching.

- Press Enter or **+** to add a token. Paste a list separated by commas,
  semicolons or newlines. Click **+N** to cycle through earlier entries.
  Click a token to edit it or **×** to remove it. Backspace in an empty
  field removes the last token.
- Tailscale addresses take priority, followed by direct LAN access and
  then custom rules. DNS uses the tunnel after the initial system lookup.
  [VPN Kill Switch](#-vpn-kill-switch) temporarily overrides these choices.

### GeoIP and GeoSite

In **Routing → Rule sets**, use `geoip:ru` or `geosite:youtube` to download
a snapshot from [sing-geoip](https://github.com/SagerNet/sing-geoip) or
[sing-geosite](https://github.com/SagerNet/sing-geosite). You can also import
a sing-box SRS or source JSON rule set, or a UTF-8 TXT file with one domain,
IP or CIDR per line. Only use trusted files. Xray DAT files are unsupported.
Select **Done**, choose **Exclude** or **Only listed** and save routing.
Reimport by name to update. The limit is 12 active sets and 8 MiB per file.
Compiled sets are cached as plain files in `rule-sets/` under the data directory.
Removing a set from the list leaves the cached file on disk.

### Tailscale

Under **Settings → Connection → Tailscale**, enable Tailscale, then connect
to VPN or Proxy. Choose **Sign in with browser** and approve the device.
**Use a device key** is optional. Only tailnet IPs go through the private
network. Feint uses the sing-box endpoint independently of the system
Tailscale client. Disabling it keeps the local device state. Revoke devices
in the Tailscale console when you no longer need them.

## 📡 Diagnostics

Click **IP** between the account and settings buttons to check the public
address via [ipify](https://www.ipify.org/). There is no automatic check.
VPN and Proxy send the request through the selected server, even with split
routing. When disconnected or using Zapret, the check uses the direct route
and the service sees that address. Click again to hide or cancel. The result
clears after 15 seconds, when leaving the page or when the window loses focus.
Feint keeps the result out of profile storage and logs.

- **Live latency** checks the selected server roughly every 15 seconds on the
  home and server screens. Disconnected checks time a TCP connection to the
  advertised host and port. UDP-only servers may show a dash. Connected VPN
  and Proxy checks time an HTTPS request to speed.cloudflare.com through
  the selected server. Enable or disable these checks in **Experimental**.
- **Speed test** sends synthetic traffic to [Cloudflare](https://github.com/cloudflare/speedtest)
  only on request, up to 8 MB down and 2 MB up per run. It measures a single
  transfer in each direction. Cancel or leave the page to stop it.
- Exit flags use the advertised location, including the final part of
  `RU → GE`. Unknown locations keep the generic icon. No GeoIP lookup service
  receives the list of servers. Flags come from [flag-icons](https://github.com/lipis/flag-icons).
- **Проверить все** checks the entire profile, including hidden results.
  Up to four temporary sessions measure HTTPS delay to
  `www.gstatic.com/generate_204`. Click the counter to cancel. Switching
  pages keeps the test running. Connecting stops it.
- Session byte counts come from the loopback control endpoint. Open **Журнал событий**
  in settings for the latest 160 events in this session, 24 per page (UTC).
  **Ядра** filters the terminal to sing-box, Xray and Zapret diagnostics.
  Feint extracts known terms from stdout and stderr. It skips unrecognized
  messages or hides their details to keep addresses and secrets out of the
  log. The trash button clears the entire session log, including hidden rows.

## ⚡ Configuration

- Feint embeds [Russian](locales/ru.json) and [English](locales/en.json) at build time.
- **Experimental** contains the HTTPS base URL for account sign-in. Clear the
  field to restore the default. Only use an endpoint you trust with your credentials.
- **Automatic restart** is opt-in. Feint compares the active server and core
  settings, stops the old session if needed, then attempts to start the new
  configuration. A failed start triggers a rollback attempt. Traffic may go
  direct in the gap. Disconnect manually before changing an active protected VPN.

### Component updates

macOS and Linux receive both engines with the app. On Windows,
**Настройки → Компоненты** identifies bundled binaries by their hashes.
**Обновить** checks the latest official GitHub release of sing-box or Xray.
Feint checks the archive against the published SHA-256 digest and extracts
only the expected Windows x64 executable. Finish any connection or server test
before updating. Cancel a pending download with **Отменить**. No release
scripts run. For Zapret, **Проверить** checks the version and **Релиз** opens
the upstream release page. Updating Zapret is manual. Feint leaves WinDivert
and its driver alone.

## 🪟 Windows integration

Open **Настройки → Приложение** for startup and tray behavior or
**Настройки → Подключение** for network mode, Proxy and Tailscale.
Press **Сохранить** to apply changes for the selected mode.

- Click the tray icon to show Feint. Right-click for connection controls,
  settings and exit. **Сворачивать в трей** keeps Feint running when you close
  the window. Minimize always uses the taskbar. Choose **Выйти** in the tray
  to exit. Opening Feint again brings up the existing
  window for this profile directory.
- **Автозапуск** registers this copy in the current user's Windows Run key.
  Turn it off before moving the folder. **Запускать в трее** starts hidden
  only at sign-in and only if the tray icon was created.
- **Автоподключение** starts the selected VPN or Proxy server on a normal launch
  or at sign-in. VPN still requires administrator privileges. **После сна**
  restarts an active VPN or Proxy session when Windows resumes unless Kill Switch is enabled. Zapret always
  requires manual activation.
- **Системный прокси** directs apps that use the Windows internet proxy
  to the configured endpoint once the Proxy listener is ready. Enter an IPv4
  loopback address and port such as `127.0.0.1:8080`. Existing proxy
  exceptions remain in effect. Feint saves the previous server and flags in
  a DPAPI-protected `proxy.bin` next to your profile. It restores them on
  disconnect, engine failure or exit if you haven't changed them in the meantime.
  After a crash, reopen Feint to recover the previous settings. Until then,
  apps using the Windows proxy may be unable to connect.

## 🛡 VPN Kill Switch

Windows only, off by default. Choose **Настройки → Подключение → VPN**
and enable **Kill Switch**. The client must run as administrator. Wait for
**VPN · Kill Switch** before relying on the session.

- Protection starts **after** server address resolution, tunnel startup and a
  successful Windows Filtering Platform transaction. An installation error
  stops the attempted connection. Before activation the system can use its
  normal network. A failed connection attempt does not leave a block behind.
- The worker owns a dynamic WFP session with machine-wide outbound transport
  filters for IPv4 and IPv6. Exceptions are loopback, the verified Feint
  interface, TCP/UDP to the selected server IP and port, DHCP and IPv6
  router/neighbor discovery. The server exception is address-based and can
  also match other programs contacting that exact endpoint.
- Strict mode temporarily skips split routing, direct LAN, Tailscale and
  automatic reconnect after sleep. Their saved settings stay intact.
- If a core exits or Feint loses its TUN interface, the block stays in the
  running client. Select **Разблокировать** to end that session. A remote
  outage without process or interface loss may still show the session as
  connected. No direct fallback is configured for it.
- Disconnecting, fully exiting or losing the Feint process ends protection.
  Closing to the tray keeps it running. This feature does not cover Proxy,
  Zapret, boot, or a failure of the Windows filtering service.

## 🌑 Zapret

On Windows, select **Zapret** in the mode menu. This is a manual fallback for web traffic
over the current network. It does not need a Feint account or a server.
The app keeps your selected server when you switch modes. Connection failures
in VPN or Proxy never enable direct access automatically.

**Sites see your real IP.** VPN encryption, DNS forwarding, Tailscale
and the VPN routing rules are inactive. Zapret uses the local winws process
with WinDivert for the protocols selected in **Настройки Zapret** or **Подключение → Zapret**.
HTTP (TCP 80), HTTPS (TCP 443) and QUIC (UDP 443) default to on. Select at
least one, then save. Changes apply at the next launch of winws.
Network compatibility varies.
An active status reports process health only.

1. Click **Включить**. If required, use **Сохранить и перезапустить**
   and confirm the Windows prompt. Only restart a trusted installation.
2. Click **Включить** in the elevated app. WinDivert requires administrator
   access and can load a kernel driver. The app creates no startup service.
3. Press the main button again to stop. Feint closes its own Windows process
   job and leaves unrelated instances alone. It never removes a shared driver.
   After stopping, choose **VPN** or **Proxy** to use your saved server.

## 🔐 Storage and privacy

The default API base is `https://vpn.feint.cloud/userapi/v1`. The client
uses cookie authentication through `POST /auth`, retries a request once after
`POST /auth/refresh` on a 401 and requests `POST /auth/revoke` at sign-out.
Cookies live in memory. Restarting Feint requires a new sign-in.
Changing the API address signs out the previous account. Subscription
refresh can use saved URLs independently. Feint requires HTTPS and disables
redirects for these requests. The API returns complete feeds.
Limits are eight URLs per profile, 2 MiB per response, 2,048 records per profile,
24 profiles, 4,096 saved servers across profiles, five visible server rows,
five visible profile rows and one latency result per server in the active profile. A failed refresh keeps the
previous profile.

| Platform | Data directory | Profile protection |
| --- | --- | --- |
| Windows | `%LOCALAPPDATA%\FeintDesktop` | Windows DPAPI |
| macOS | `~/Library/Application Support/FeintDesktop` | ChaCha20-Poly1305 with a key in Keychain |
| Linux | `$XDG_DATA_HOME/FeintDesktop` or `~/.local/share/FeintDesktop` | ChaCha20-Poly1305 with a key in Secret Service |

`profile.bin` contains subscriptions, routing preferences and the optional
device key. Feint never saves the account password. Keep the system keychain
available when you move or restore data. Tailscale stores its own state
in the same directory. Deleting a profile leaves that state and routing
preferences intact.

## 🌙 Development

Use stable Rust. Run commands from the repository root.

### Windows

Use the MSVC toolchain, Windows SDK resource compiler and PowerShell.

```powershell
.\scripts\cores.ps1
.\scripts\zapret.ps1
cargo run --locked
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked -- --include-ignored --skip validate_web_preset --test-threads=1
.\scripts\package.ps1
.\scripts\installer.ps1
```

The optional preset parser test requires an elevated Windows terminal because
winws requests administrator privileges even with `--dry-run`. Use
`cargo test --locked validate_web_preset -- --ignored` on an isolated test
machine. Live WinDivert acceptance and checking exit IP are separate tests.

The portable client is `dist\Feint\Feint.exe`. The installer script stages
`dist\Feint-Next` and builds `dist\Feint-Setup-x64.msi` with WiX.

### macOS and Linux

Use Python 3.11 or later and curl. macOS requires Xcode Command Line Tools.
On Ubuntu, install the native build dependencies first.

```sh
sudo apt install build-essential pkg-config libssl-dev libdbus-1-dev libwayland-dev \
  libxkbcommon-dev libx11-dev libxkbcommon-x11-dev libxcb1-dev
```

```sh
python3 scripts/package.py --cores-only
cargo run --locked
cargo test --locked -- --include-ignored --test-threads=1
python3 scripts/package.py
```

### Releases

Run [Desktop release](.github/workflows/release.yml) manually for build
artifacts only. A `v` tag matching the version in [Cargo.toml](Cargo.toml)
runs the same matrix and publishes a GitHub prerelease after every build
passes. The release includes five packages and `SHA256SUMS`.

## 🔭 Project structure

```text
src/
├── account/       Account, authentication and avatar
├── app/           Window state, workers and session restarts
├── connection/    Engines, VPN protection and connection controls
├── desktop/       OS integration, key storage, tray and system proxy
├── locations/     Server list, search, flags and latency
├── network/       Settings, Tailscale, speed test and logs
├── profiles/      Imports, refresh, editing and QR export
├── routing/       Rules, tokens, applications and rule sets
└── ui/            Veil controls, sheets and motion
assets/            Artwork, fonts and third-party licenses
locales/           Embedded message catalogs
scripts/           Runtime downloads and native packaging
```

The compact window opens at 360 × 560 logical pixels. Drag the header to move
it. Drag a sheet down, press Escape or click above it to dismiss it.
The logo uses a fixed mask. The ring and droplets use `ripple.wgsl`.
The frame clock pauses offscreen. Veil controls use spring motion and
the software renderer shows a static logo.

## 🌒 Current boundaries

- One selected server per session. App routing requires TUN.
- Windows supports the tray, sign-in startup, resume handling, system proxy,
  Kill Switch and Zapret integrations.
- macOS and Linux are previews. Test their tunnel permissions, DNS,
  disconnect cleanup and desktop keychain on the target machine before
  relying on them.

## ✅ Quality

The local suites cover link parsing, bounded lists, profile persistence,
generated configurations and loopback traffic with the pinned engines.
Unix tests use an ephemeral key and leave the user's vault untouched.

Before a stable release, verify live account import, Tailscale enrollment,
exit IP, routing, DNS, engine failure and recovery on isolated machines.
Check installer upgrades, platform signatures and redistribution terms
for the bundled dependencies.

## 🌠 Upstream

- [Hugeicons Stroke Rounded](https://hugeicons.com/free-icons) from
  `@hugeicons/core-free-icons` 4.5.1. The selected SVGs in `assets/hugeicons`
  use Feint stroke weights. The [MIT license](assets/hugeicons/LICENSE.md)
  ships as `runtime/LICENSE.hugeicons.md`.

- [Zapret Windows bundle](https://github.com/bol-van/zapret-win-bundle/tree/12ca9245f2bac518ad412268e1387698f12e89d5/zapret-winws)
  with [winws](https://github.com/bol-van/zapret), [WinDivert](https://reqrypt.org/windivert.html)
  and [Cygwin](https://cygwin.com/). Packaging checks pinned SHA-256 values
  and the driver signature. License texts are under `runtime/zapret`.
- [sing-box 1.14.11](https://github.com/SagerNet/sing-box/releases/tag/v1.14.11)
- [Xray 26.12.22](https://github.com/XTLS/Xray-core/releases/tag/v26.12.22)
- [Comfortaa](https://github.com/google/fonts/tree/main/ofl/comfortaa) and
  Allerta Stencil from the Hayo theme.
- Bitcount Prop Single for the Feint wordmark. The
  bundled typefaces include their licenses in `assets`.
- [flag-icons](https://github.com/lipis/flag-icons) supplies the country flags.
  Its [license](assets/flags/LICENSE) ships with the engines.
