# Feint Desktop 🌌

<p align="center">
  <img src="static/banner.png" alt="Feint Desktop">
</p>

Feint is a VPN and proxy client for Windows, macOS and Linux.
Import a subscription, choose a server and decide which apps and sites use the VPN.

## 📦 Install

Choose a package from [Releases](https://github.com/Feint-VPN/feint-desktop-app/releases).
For portable builds, extract the entire archive before opening Feint.

- **Windows x64** — Run the MSI or open `Feint.exe` from the ZIP. Preview builds are unsigned.
- **macOS** — Choose `arm64` for Apple silicon or `x64` for Intel. Move `Feint.app` to Applications. Previews are not notarized.
- **Linux x64** — Extract the archive and run `./Feint/Feint`. Unlock your desktop keyring first.

## 🚀 Connect

1. Sign in with Feint or open **Settings → Import** and paste a subscription or server link.
2. Select a server and choose **VPN** or **Proxy**.
3. Press **Connect**. For Proxy, the default HTTP and SOCKS5 address is `127.0.0.1:32187`.

VPN requires administrator rights on Windows. On macOS and Linux, start with Proxy.
VPN support on those platforms is experimental and requires permission to create a tunnel and change routes.

Windows also offers **Zapret**. It connects directly, so websites see your public IP.

## ⚙️ Settings

- **Application → Language** — Choose English, Deutsch, Español or Русский, then press **Save**.
- **Routing** — Include or exclude domains, apps and imported rule sets. App rules require VPN mode.
- **Speed test** — Measure latency, download speed and upload speed.
- **Event log** — Review connection errors and engine output.
