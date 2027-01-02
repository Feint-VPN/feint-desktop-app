"""Create system packages from the same directory as the portable archive."""
import base64
import os
import shutil
import subprocess
from pathlib import Path


def run(*args):
    subprocess.run(args, check=True)


def linux(app: Path, work: Path, dist: Path, version: str):
    root = work / "package"
    prefix = root / "opt/feint"
    shutil.copytree(app, prefix)
    for exe in ("Feint", "runtime/sing-box", "runtime/xray"):
        (prefix / exe).chmod(0o755)
    icons = root / "usr/share/pixmaps"
    icons.mkdir(parents=True)
    shutil.copyfile(Path(__file__).resolve().parents[1] / "assets/100x100.png", icons / "feint.png")
    desktop = root / "usr/share/applications"
    desktop.mkdir(parents=True)
    (desktop / "cloud.feint.desktop").write_text("""[Desktop Entry]
Type=Application
Name=Feint
Comment=VPN and proxy client
Exec=/opt/feint/Feint
Icon=feint
Terminal=false
Categories=Network;
""")
    # Keep executable paths and their ancestors protected from unprivileged replacement.
    for path in root.rglob("*"):
        if path.is_dir():
            path.chmod(0o755)
    revision = os.getenv("GITHUB_RUN_NUMBER", "1")
    if not revision.isdigit():
        raise ValueError("Invalid build number")
    if shutil.which("rpmbuild"):
        rpms = work / "rpms"
        spec = work / "feint.spec"
        spec.write_text(f"""Name: feint-desktop
Version: {version}
Release: {revision}
Summary: Feint desktop VPN client
License: See bundled license files
Requires: systemd, polkit, nftables, dbus, xdg-utils
%global debug_package %{{nil}}
%global __os_install_post %{{nil}}
%description
Feint VPN and proxy client.
%install
mkdir -p "%{{buildroot}}"
cp -a "{root}/." "%{{buildroot}}/"
%files
%defattr(-,root,root,-)
/opt/feint
/usr/share/applications/cloud.feint.desktop
/usr/share/pixmaps/feint.png
""")
        run("rpmbuild", "-bb", "--define", f"_topdir {rpms}", spec)
        package, = (rpms / "RPMS").glob("*/*.rpm")
        shutil.copyfile(package, dist / "Feint-Linux-x64.rpm")
    if shutil.which("dpkg-deb"):
        control = root / "DEBIAN"
        control.mkdir(mode=0o755)
        (control / "control").write_text(f"""Package: feint-desktop
Version: {version}-{revision}
Architecture: amd64
Maintainer: Feint Desktop
Section: net
Priority: optional
Depends: systemd, polkitd, nftables, libdbus-1-3, libssl3, libxkbcommon0, libwayland-client0, libx11-6, xdg-utils
Recommends: gnome-keyring, xdg-desktop-portal
Description: Feint VPN and proxy client
""")
        run("dpkg-deb", "--root-owner-group", "-Zgzip", "--build", root,
            dist / "Feint-Linux-x64.deb")


def installer_pages(work: Path, version: str) -> Path:
    resources = work / "Resources"
    # productbuild drops sibling PNG files referenced only by localized HTML.
    mark = work / "Feint.iconset/icon_128x128@2x.png"
    icon = base64.b64encode(mark.read_bytes()).decode("ascii")
    for language, welcome, finish, detail, start in [
        ("es", "Instalar Feint", "Feint está listo", "Se instalarán Feint en Aplicaciones y dos componentes de red para la VPN. macOS solicitará permisos de administrador.", "Abre Feint en Aplicaciones. Inicia sesión o importa una suscripción, elige un servidor y conéctate."),
        ("de", "Feint installieren", "Feint ist bereit", "Feint wird im Ordner Programme installiert. Für die zwei VPN-Hilfsprogramme benötigt macOS Administratorrechte.", "Öffne Feint im Ordner Programme. Melde dich an oder importiere ein Abo und wähle einen Server aus."),
        ("en", "Install Feint", "Feint is ready", "Installs Feint in Applications and two network helpers for VPN mode. macOS will ask for administrator permission.", "Open Feint from Applications. Sign in or import a subscription, then choose a server and connect."),
        ("ru", "Установка Feint", "Feint установлен", "Установщик добавит Feint в «Программы» и установит два компонента для VPN. macOS запросит права администратора.", "Откройте Feint из папки «Программы». Войдите в аккаунт или импортируйте подписку, выберите сервер и подключитесь."),
    ]:
        folder = resources / (language + ".lproj")
        folder.mkdir(parents=True)
        for file, heading, body in [("welcome", welcome, detail), ("conclusion", finish, start)]:
            (folder / (file + ".html")).write_text(f"""<!doctype html>
<html lang="{language}"><meta charset="UTF-8">
<meta name="color-scheme" content="light dark">
<style>
body {{font: 14px/1.45 -apple-system, Helvetica, sans-serif; margin: 14px 18px; color: #181818}}
img {{display: block; margin-left: -5px}}
h1 {{font-size: 23px; letter-spacing: -0.5px; margin: 12px 0 4px}}
p {{margin: 0 0 14px}}
small {{color: #616161; font-size: 12px}}
@media (prefers-color-scheme: dark) {{body {{color: #f5f5f5}} small {{color: #c4c4c4}}}}
</style><body><img alt="" src="data:image/png;base64,{icon}" width="80" height="80">
<h1>{heading}</h1><p>{body}</p><small>Feint {version}</small></body></html>
""", encoding="utf-8")
    distribution = work / "Distribution.xml"
    distribution.write_text(f"""<installer-gui-script minSpecVersion="2">
<title>Feint {version}</title>
<options customize="never" require-scripts="false"/>
<domains enable_localSystem="true" enable_anywhere="false" enable_currentUserHome="false"/>
<background file="RippleLight.png" mime-type="image/png" scaling="none" alignment="bottomleft"/>
<background-darkAqua file="RippleDark.png" mime-type="image/png" scaling="none" alignment="bottomleft"/>
<welcome file="welcome.html"/>
<conclusion file="conclusion.html"/>
<choices-outline><line choice="feint"/></choices-outline>
<choice id="feint" visible="false"><pkg-ref id="cloud.feint.desktop"/></choice>
<pkg-ref id="cloud.feint.desktop" version="{version}">FeintCore.pkg</pkg-ref>
</installer-gui-script>""", encoding="utf-8")
    return distribution


def macos(app: Path, work: Path, dist: Path, version: str, cpu: str):
    from dmgbuild import build_dmg

    root = work / "mac-root"
    helpers = root / "Library/PrivilegedHelperTools"
    helpers.mkdir(parents=True)
    run("ditto", app, root / "Applications" / app.name)
    for source, name in [(app / "Contents/MacOS/Feint", "tunnel"),
                         (app / "Contents/Helpers/sing-box", "sing-box")]:
        binary = helpers / f"cloud.feint.{name}"
        shutil.copyfile(source, binary)
        binary.chmod(0o755)
        run("codesign", "--force", "--sign", "-", binary)
        run("codesign", "--verify", "--strict", binary)
    run("pkgbuild", "--root", root, "--ownership", "recommended", "--install-location", "/",
        "--identifier", "cloud.feint.desktop", "--version", version,
        work / "FeintCore.pkg")
    run("productbuild", "--distribution", installer_pages(work, version),
        "--resources", work / "Resources", "--package-path", work,
        dist / f"Feint-macOS-{cpu}.pkg")
    build_dmg(str(dist / f"Feint-macOS-{cpu}.dmg"), "Feint", settings={
        "format": "UDZO",
        "files": [str(app)],
        "symlinks": {"Applications": "/Applications"},
        "icon": str(app / "Contents/Resources/Feint.icns"),
        "background": str(work / "Finder.png"),
        "window_rect": ((120, 120), (560, 320)),
        "icon_locations": {"Feint.app": (145, 155), "Applications": (415, 155)},
        "icon_size": 112,
        "text_size": 14,
    })
