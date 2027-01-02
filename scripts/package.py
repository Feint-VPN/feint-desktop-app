"""Build the native Linux or macOS package. Run on the target OS and CPU."""
import argparse
import installers
import hashlib
import platform
import plistlib
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
RUNTIME = ROOT / "runtime"
SING = "1.14.11"
XRAY = "26.12.22"
# Archive digests from the corresponding upstream releases.
ARCHIVES = {
    ("linux", "x86_64"): (
        "linux-amd64", "linux-64",
        "4ee312005becc6cdb9315508f42238d2908eac62cde895d2000aa278ec7feeec",
        "70d9c5eaee8950b117c1a00ee118ae1e65d3bfd4217c7447a4b37b0cb9d7d34e",
    ),
    ("darwin", "arm64"): (
        "darwin-arm64", "macos-arm64-v8a",
        "d0a70b99f597a6c8fdda1e74f3d378f534dea04c2ca43517f25717545b33f01a",
        "c3557df4142391c5d10e9f05ef35bd7ed5ea0bb6e6d847eeb03ec350db2f130d",
    ),
    ("darwin", "x86_64"): (
        "darwin-amd64", "macos-64",
        "b279108c39f7ad7c5c949e41abf451277df2ef6b09c5561739d2df63eb53607b",
        "feb840618e02b5df981a920f19b00222c5ff939dfde8e56ac2f7b2cf5a91e6da",
    ),
}


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def download(folder, repo, version, name, sha):
    path = folder / name
    url = f"https://github.com/{repo}/releases/download/v{version}/{name}"
    run("curl", "--proto", "=https", "--proto-redir", "=https", "-fsSL",
        "--retry", "3", url, "-o", path)
    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != sha:
            raise ValueError(f"SHA-256 mismatch for {name}")
    return path


def cores(target, runtime):
    sing, xray, sing_hash, xray_hash = ARCHIVES[target]
    runtime.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=runtime) as temp:
        folder = Path(temp)
        base = f"sing-box-{SING}-{sing}"
        tar = download(folder, "SagerNet/sing-box", SING, base + ".tar.gz", sing_hash)
        archive = download(folder, "XTLS/Xray-core", XRAY, f"Xray-{xray}.zip", xray_hash)
        with tarfile.open(tar, "r:gz") as src:
            for name in ("sing-box", "LICENSE"):
                dest = folder / ("LICENSE.sing-box" if name == "LICENSE" else name)
                with src.extractfile(f"{base}/{name}") as item, dest.open("wb") as out:
                    shutil.copyfileobj(item, out)
        with zipfile.ZipFile(archive) as src:
            for name in ("xray", "LICENSE"):
                dest = folder / ("LICENSE.xray" if name == "LICENSE" else name)
                with src.open(name) as item, dest.open("wb") as out:
                    shutil.copyfileobj(item, out)
        for name in ("sing-box", "xray", "LICENSE.sing-box", "LICENSE.xray"):
            if not name.startswith("LICENSE"):
                (folder / name).chmod(0o755)
            (folder / name).replace(runtime / name)


def package(target, binary, runtime):
    mac = target[0] == "darwin"
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    DIST.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DIST) as temp:
        root = Path(temp)
        app = root / ("Feint.app" if mac else "Feint")
        binaries = app / "Contents/MacOS" if mac else app
        docs = app / "Contents/Resources" if mac else app
        engines = app / "Contents/Helpers" if mac else binaries / "runtime"
        licenses = docs / "Licenses" if mac else engines
        binaries.mkdir(parents=True)
        engines.mkdir(parents=True)
        licenses.mkdir(parents=True, exist_ok=True)
        for name in ("sing-box", "xray"):
            shutil.copy2(runtime / name, engines)
        for name in ("LICENSE.sing-box", "LICENSE.xray"):
            shutil.copy2(runtime / name, licenses)
        for name in ("Comfortaa", "Bitcount", "AllertaStencil"):
            shutil.copy2(ROOT / f"assets/{name}-OFL.txt", licenses)
        shutil.copy2(ROOT / "assets/flags/LICENSE", licenses / "LICENSE.flag-icons")
        shutil.copy2(ROOT / "assets/hugeicons/LICENSE.md", licenses / "LICENSE.hugeicons.md")
        (docs / "static").mkdir(parents=True)
        shutil.copy2(ROOT / "static/banner.png", docs / "static")
        shutil.copy2(ROOT / "README.md", docs)
        shutil.copy2(binary, binaries / "Feint")
        if mac:
            import mac_art

            mac_art.render(root, docs)
            run("iconutil", "-c", "icns", root / "Feint.iconset", "-o", docs / "Feint.icns")
            with (app / "Contents/Info.plist").open("wb") as plist:
                plistlib.dump(dict(
                    CFBundleIdentifier="cloud.feint.desktop", CFBundleName="Feint",
                    CFBundleExecutable="Feint", CFBundlePackageType="APPL",
                    CFBundleShortVersionString=version, CFBundleVersion=version,
                    CFBundleIconFile="Feint.icns", NSHighResolutionCapable=True,
                ), plist)
            for name in ("sing-box", "xray"):
                run("codesign", "--force", "--sign", "-", engines / name)
            run("codesign", "--force", "--sign", "-", app)
            run("codesign", "--verify", "--deep", "--strict", app)
            cpu = "arm64" if target[1] == "arm64" else "x64"
            installers.macos(app, root, DIST, version, cpu)
            result = root / f"Feint-macOS-{cpu}.zip"
            run("ditto", "-c", "-k", "--keepParent", app, result)
        else:
            installers.linux(app, root, DIST, version)
            result = root / "Feint-Linux-x64.tar.gz"
            def unix_mode(info):
                info.uid = info.gid = 0
                info.uname = info.gname = "root"
                executable = info.name in {"Feint/Feint", "Feint/runtime/sing-box", "Feint/runtime/xray"}
                info.mode = 0o755 if executable or info.isdir() else 0o644
                return info

            with tarfile.open(result, "w:gz") as out:
                out.add(app, arcname="Feint", filter=unix_mode)
        result.replace(DIST / result.name)
        print(DIST / result.name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cores-only", action="store_true")
    args = parser.parse_args()
    target = sys.platform, platform.machine()
    if target not in ARCHIVES:
        parser.error(f"Unsupported platform {target}. On Windows run scripts/installer.ps1.")
    cores(target, RUNTIME)
    for exe in ("sing-box", "xray"):
        run(RUNTIME / exe, "version")
    if not args.cores_only:
        run("cargo", "build", "--release", "--locked")
        package(target, ROOT / "target/release/feint-desktop", RUNTIME)
