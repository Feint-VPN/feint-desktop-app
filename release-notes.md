## App updates

Open **Settings → App updates** to check for a new build, cancel a download or install a verified package. Feint checks GitHub on launch and every six hours. You can turn automatic downloads off. Installation waits for your confirmation and a disconnected session.

**Coming from an earlier preview?** Download this version manually once to get the updater.

## Desktop changes

- Linux x64 now has DEB and RPM packages. On macOS, choose the PKG for Apple silicon or Intel to use VPN mode. Portable builds support Proxy mode.
- Added login items, tray controls, wake reconnect, app suggestions and desktop proxy settings on GNOME and macOS.
- Zapret on Linux and macOS supports HTTP and HTTPS with an external tpws. Optional SOCKS5 UDP travels directly without DPI processing.

VPN and Kill Switch on Linux and macOS are experimental. macOS filtering needs a dedicated PF anchor and may leave existing connections open. See the [installation guide](https://github.com/Feint-VPN/feint-desktop-app/blob/v0.1.1-preview.1/README.md#-install).

Windows and macOS installers are unsigned. macOS apps are ad hoc signed and not notarized. SHA256SUMS covers all 11 packages.
