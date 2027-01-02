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
| **Zapret** | Web traffic connects directly. Sites see your public IP. | You want a direct connection without a VPN server. |

On Windows, VPN and Zapret require administrator rights. On Linux and macOS,
VPN is experimental. Install the system package, launch Feint as a regular
user and approve the network permission prompt when connecting.

Zapret uses WinDivert on Windows. On Linux and macOS, set your app's SOCKS5
proxy to `127.0.0.1:32188` and choose protocols in **Zapret settings**.

- **HTTP and HTTPS** use [tpws](https://github.com/bol-van/zapret/blob/master/docs/readme.en.md). Install it in `/usr/bin`, `/usr/local/bin`, `/opt/homebrew/bin` or `/opt/zapret/binaries/my`.
- **UDP** is optional. Apps must support SOCKS5 UDP ASSOCIATE. The bundled sing-box sends datagrams, including QUIC, directly with your public IP and no DPI processing. You can use UDP alone without tpws.

## 📦 Install

Choose a package from [Releases](https://github.com/Feint-VPN/feint-desktop-app/releases).
For portable builds, extract the entire archive before opening Feint.

- **Windows x64** — Run the MSI or open `Feint.exe` from the ZIP. Preview builds are unsigned.
- **macOS** — Choose `arm64` for Apple silicon or `x64` for Intel. For VPN, run the PKG and keep `Feint.app` in `/Applications`. It installs the network helpers under `/Library/PrivilegedHelperTools`. For Proxy, drag the app from the DMG to Applications. Previews are not notarized.

### Linux x64

Use an x86-64 desktop with D-Bus and an unlocked Secret Service keyring, such as GNOME Keyring.
For VPN you also need systemd, polkit with a desktop authentication agent and
access to TUN. Install the package for your distribution from the download folder.

```sh
# Ubuntu
sudo apt install ./Feint-Linux-x64.deb

# Fedora
sudo dnf install ./Feint-Linux-x64.rpm
```

Open Feint from the application menu. The VPN worker runs in a temporary
systemd unit with network administration privileges. Kill Switch uses nftables.

For portable Proxy mode, download `Feint-Linux-x64.tar.gz` and `SHA256SUMS` from the same release.
Open a terminal in the download folder and run as your regular user.

```sh
grep '  Feint-Linux-x64\.tar\.gz$' SHA256SUMS | sha256sum -c - &&
  mkdir -p "$HOME/.local/opt" &&
  tar -xzf Feint-Linux-x64.tar.gz -C "$HOME/.local/opt" &&
  "$HOME/.local/opt/Feint/Feint"
```

Launch again with `~/.local/opt/Feint/Feint`. Keep the `runtime` folder next to the executable.
On Linux and macOS, update both engines by installing the new Feint package
after quitting the app. Profiles are stored separately. On Linux, closing to
the tray requires a desktop with a StatusNotifier host.

### App updates

Starting with v0.1.1-preview.1, **Settings → App updates** checks GitHub on launch and
every six hours. Preview builds follow both preview and stable releases. Turn off
**Auto-download** to check manually. Feint verifies the package size and SHA-256
before offering installation. Disconnect, then choose **Quit and install**.

Windows opens the MSI and macOS opens the PKG, even from a portable copy.
Installed Linux builds open the DEB or RPM with your desktop's package manager.
For portable Linux, open the downloaded archive, quit Feint and extract it over
your previous copy. Older previews need one manual upgrade to get the updater.

## 🚀 First connection

1. **Get a profile.** Click the account icon at the bottom left to sign in, or open **Settings → Import** and paste a subscription or server link.
2. **Choose a server.** Click the server name on the home screen to open the list. Use search or the star filter to find a favorite.
3. **Choose a mode** and press **Connect**. In Proxy mode, use `127.0.0.1:32187` in your app unless you changed the proxy address. **Settings → Connection → System proxy** works with Windows, GNOME and the active macOS network service. For authenticated proxies or unsupported desktops, set the address in your app.
4. **Check the connection.** Click **IP** to reveal the public address for the selected route. Press **Disconnect** when finished.

To change the language, open **Settings → Application → Language**, choose
English, Deutsch, Español or Русский and press **Save**.

### Sign in with Feint

Enter the phone number linked to the Feint bot in Telegram, including `+` and
the country code. Press **Continue**, enter the six-digit code from the bot
and press **Continue** again. You can request another code after a minute.
For password login, choose **Use password** and enter your username, email or phone.

If you forget your password, choose **Forgot password?** on the password screen
and use a Telegram code to set a new one. This signs out your other sessions.

Feint loads your subscriptions after sign-in. Click your avatar to open your
account. Use the sync icon next to your name to refresh all subscriptions.

- **Top up balance** lets you create an invoice for a bank card or YooMoney wallet. Review the amount, open YooMoney in your browser and return to **Check payment**.
- **Sessions** lets you end one session or all other sessions. Switch to **Devices** to sign out a device.
- **Traffic** shows today’s usage by server or daily totals for the past week or month in UTC. Select a day to see the breakdown. An asterisk marks incomplete measurements.
- Click **Subscriptions** in the summary to see current charges. If Feint offers other plans, you can review a change before confirming it.
- **Invitations** shows your code and how many people joined. You can accept one invitation from a friend. This does not change your balance.

Signing out leaves downloaded profiles on the device. Remove them separately
on a shared computer.

## 👾 Profiles

**Settings → Import** accepts subscription URLs, Base64 feeds, server links
and QR images. Supported protocols include VLESS Reality, Hysteria2, Trojan TLS,
VMess over WebSocket and TLS, and Shadowsocks. Choose **Manual** to add a
Trojan TLS or Hysteria2 server by hand.

- Open the profile menu above the server list to switch profiles, rename one or enable automatic updates.
- **Auto · this profile** compares up to eight servers, starting with your selection and favorites. **Auto · all profiles** tests the selected server in each saved profile, including different providers. Feint uses sing-box URLTest every minute, with a 60 ms tolerance. Pick a server or profile manually to leave Auto. VPN Kill Switch pins one server and suspends Auto.
- Tunnel DNS uses Cloudflare over HTTPS, with Quad9 over the tunnel as a backup. Feint resolves server addresses before the VPN starts.
- With Kill Switch off, Feint checks the tunnel through gstatic and, on failure, Cloudflare. Three consecutive failed rounds disconnect the tunnel and restore any system proxy managed by Feint. **Subsequent traffic can go directly over your regular connection.** If both test sites are blocked, this can happen even when some sites still work. Apps pointed at a manual SOCKS proxy keep their own settings.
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

### Kill Switch

Enable it under **Settings → Connection → VPN**. While active, Feint disables
routing exclusions, direct LAN access, Tailscale and wake reconnect. Disconnecting
or quitting ends protection.

- **Windows** uses Windows Filtering Platform.
- **Linux** uses a temporary nftables table. If the supervisor dies, its block expires within 60 seconds.
- **macOS** requires PF already enabled with `anchor "feint/*"` as the first filter rule. Feint manages only its own child anchor. Existing connections may stay open.

Linux and macOS filtering is experimental. Verify it in an isolated environment before relying on it.

## 📡 Diagnostics

- **Servers → Test all** checks the current profile while disconnected. Click the progress counter to cancel.
- **Settings → Speed test** measures latency, download and upload speeds. Each run uses up to 10 MB.
- **Settings → Event log → Cores** shows engine messages. Check here if a server fails to connect.
- If a browser still shows your usual IP in Proxy mode, check its proxy settings. Feint’s own IP check uses the server even when other apps connect directly.
