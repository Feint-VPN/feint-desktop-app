# Feint Desktop 🌌

<p align="center">
  <img src="static/banner.png" alt="Feint Desktop">
</p>

Feint is a VPN and proxy client for Windows, macOS and Linux. You can use a Feint
account or bring your own servers. Pick a server, choose which traffic goes
through it and check the connection from the same window.

[Download](https://github.com/Feint-VPN/feint-desktop-app/releases) · [Linux](#linux-x64) · [First connection](#-first-connection) · [Profiles](#-profiles) · [Routing](#-routing) · [Diagnostics](#-diagnostics)

## 🧭 How it works

Feint starts sing-box when you connect and uses Xray for VLESS Reality servers.
You can switch modes from the home screen.

| Mode | Where traffic goes | When to use it |
| --- | --- | --- |
| **VPN** | A system tunnel sends traffic through the selected server, subject to your routing rules. | You want to cover the whole device or route specific apps. |
| **Proxy** | Feint listens locally for HTTP and SOCKS5 connections. Only apps using the proxy go through the server. | You want to connect a browser or another app individually. |
| **Zapret** · Windows | Web traffic connects directly. Sites see your public IP. | You want a direct connection without a VPN server. |

Windows requires administrator rights for VPN and Zapret. On macOS and Linux,
start with Proxy. VPN support there is experimental and needs permission to
create a tunnel and change routes.

## 📦 Install

Choose a package from [Releases](https://github.com/Feint-VPN/feint-desktop-app/releases).
For portable builds, extract the entire archive before opening Feint.

- **Windows x64** — Run the MSI or open `Feint.exe` from the ZIP. Preview builds are unsigned.
- **macOS** — Choose `arm64` for Apple silicon or `x64` for Intel. Move `Feint.app` to Applications. Previews are not notarized.

### Linux x64

Use an x86-64 desktop with D-Bus and an unlocked Secret Service keyring, such as GNOME Keyring.
Download `Feint-Linux-x64.tar.gz` and `SHA256SUMS` from the same release.
Open a terminal in the download folder and run as your regular user.

```sh
grep '  Feint-Linux-x64\.tar\.gz$' SHA256SUMS | sha256sum -c - &&
  mkdir -p "$HOME/.local/opt" &&
  tar -xzf Feint-Linux-x64.tar.gz -C "$HOME/.local/opt" &&
  "$HOME/.local/opt/Feint/Feint"
```

Launch again with `~/.local/opt/Feint/Feint`. Keep the `runtime` folder next to the executable.
To update, quit Feint and repeat the steps with the new files. Profiles are stored separately.

## 🚀 First connection

1. **Get a profile.** Click the account icon at the bottom left to sign in, or open **Settings → Import** and paste a subscription or server link.
2. **Choose a server.** Click the server name on the home screen to open the list. Use search or the star filter to find a favorite.
3. **Choose a mode** and press **Connect**. In Proxy mode, use `127.0.0.1:32187` in your app unless you changed the proxy address. Windows users can enable **System proxy** under **Settings → Connection**.
4. **Check the connection.** Click **IP** to reveal the public address for the selected route. Press **Disconnect** when finished.

To change the language, open **Settings → Application → Language**, choose
English, Deutsch, Español or Русский and press **Save**.

### Sign in with Feint

Enter the phone number linked to the Feint bot in Telegram, including `+` and
the country code. Press **Continue**, enter the six-digit code from the bot
and press **Continue** again. You can request another code after a minute.
For password login, choose **Use password** and enter your username, email or phone.

Feint loads your subscriptions after sign-in. Click your avatar to check traffic,
balance and access, edit your profile or sync subscriptions. Signing out leaves
downloaded profiles on the device. Remove them separately on a shared computer.

## 👾 Profiles

**Settings → Import** accepts subscription URLs, Base64 feeds, server links
and QR images. Supported protocols include VLESS Reality, Hysteria2, Trojan TLS,
VMess over WebSocket and TLS, and Shadowsocks. Choose **Manual** to add a
Trojan TLS or Hysteria2 server by hand.

- Open the profile menu above the server list to switch profiles, rename one or enable automatic updates.
- Open **⋯** beside a server to rename it, add it to favorites or export a link or QR code. Both exports contain access credentials. Keep them private.

## 🛰 Routing

Open **Settings → Routing**. Choose **Exclude** to send matches directly or
**Only listed** to send just the matches through your server. Add domains or
process names with **Enter**, then press **Save**. Domains include subdomains.
App rules require VPN mode.

For example, to tunnel only your browser, select **VPN**, choose **Only listed** in Routing and
add its executable, such as `firefox.exe` on Windows. To cover a list of sites,
open **Rule sets** and import a GeoSite or GeoIP list, such as `geosite:youtube`
or `geoip:de`. You can also import SRS, JSON or plain text files.

- **Tailscale** — Enable it under **Settings → Connection**, connect via VPN or Proxy and choose **Sign in with browser** to reach your private devices.
- **Kill Switch** · Windows — Enable it under **Settings → Connection → VPN** to block traffic if an active tunnel drops. While active, it overrides routing exclusions, direct LAN access and Tailscale. Disconnecting or quitting Feint ends protection.

## 📡 Diagnostics

- **Servers → Test all** checks the current profile while disconnected. Click the progress counter to cancel.
- **Settings → Speed test** measures latency, download and upload speeds. Each run uses up to 10 MB.
- **Settings → Event log → Cores** shows engine messages. Check here if a server fails to connect.
- If a browser still shows your usual IP in Proxy mode, check its proxy settings. Feint’s own IP check uses the server even when other apps connect directly.
