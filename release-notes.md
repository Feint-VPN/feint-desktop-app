## Automatic server selection

Open the profile menu above the server list. **Auto · this profile** compares up to eight servers, starting with your selection and favorites. **Auto · all profiles** compares the selected server in each profile. Pick a server manually to leave Auto. VPN Kill Switch keeps one server pinned.

## Connection recovery

- Feint resolves server addresses before the VPN starts. Tunnel DNS now has a fallback resolver.
- **With Kill Switch off**, three consecutive failed connection checks disconnect the tunnel and restore the system proxy settings Feint manages. **Traffic can then go directly over your regular connection.** This can also happen if both check sites are blocked. Apps configured to use a manual SOCKS proxy keep their own settings.

## Desktop improvements

- Server numbers stay visible in long names. You can clear search and favorites filters from an empty list.
- macOS gets larger control icons, new Finder and menu bar artwork, a redesigned DMG and localized installer pages.

## Install or update

Open **Settings → App updates**, or follow the [installation guide](https://github.com/Feint-VPN/feint-desktop-app/blob/v0.1.3-preview.1/README.md#-install). On macOS, use the PKG for VPN mode or the DMG for Proxy. Choose arm64 for Apple silicon or x64 for Intel.

VPN and Kill Switch on Linux and macOS are experimental. On macOS, filtering requires a dedicated PF anchor and may leave existing connections open. Windows and macOS installers are unsigned. The macOS app is ad hoc signed and not notarized. SHA256SUMS covers all 11 packages.
