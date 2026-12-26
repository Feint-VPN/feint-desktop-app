"""Create system packages from the same directory as the portable archive."""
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


def macos(app: Path, work: Path, dist: Path, version: str, cpu: str):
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
        dist / f"Feint-macOS-{cpu}.pkg")
    image = work / "image"
    image.mkdir()
    run("ditto", app, image / "Feint.app")
    (image / "Applications").symlink_to("/Applications")
    run("hdiutil", "create", "-ov", "-volname", "Feint", "-srcfolder", image,
        "-format", "UDZO", dist / f"Feint-macOS-{cpu}.dmg")
