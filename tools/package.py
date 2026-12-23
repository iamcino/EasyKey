#!/usr/bin/env python3
"""Build and sign one EasyKey 2.0 package on Windows (architecture.md §11.1).

    python tools/package.py --cert <SHA-1 thumbprint in CurrentUser\\My> [--dev]

Writes to dist/: one installer for x64 and one for ARM64 (with --dev only
the one for this PC), SHA256SUMS.txt and easykey-update.json.
The signer's SHA-256 thumbprint is compiled into the shell, which then
accepts updates from that certificate only. Release notes and bad versions
come from docs/release.json. `--also-trust` adds the next
certificate, for a release made before the current one expires.
"""

import argparse
import base64
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = "easykey-update.json"
RELEASES = "https://github.com/iamcino/EasyKey/releases/download"
FORBIDDEN = {"easykey.exe", "easykey.exe.sha256", "version.json"}


def powershell(script, **values):
    """Values travel in the environment, so none is parsed as code."""
    env = {**os.environ, **{f"EK_{k}": str(v) for k, v in values.items()}}
    # Set by PowerShell 7 for its own modules; Windows PowerShell fails on it.
    # os.environ holds names in upper case on Windows.
    env.pop("PSMODULEPATH", None)
    script = "Import-Module Microsoft.PowerShell.Security;" + script
    done = subprocess.run(
        ["powershell", "-NoProfile", "-NonInteractive", "-Command", script],
        env=env, capture_output=True, text=True,
    )
    if done.returncode:
        raise SystemExit(done.stderr or done.stdout)
    return done.stdout.strip()


def certificate_sha256(cert):
    raw = powershell(
        r"$ErrorActionPreference='Stop';"
        r"[Convert]::ToBase64String((Get-Item Cert:\CurrentUser\My\$env:EK_cert).RawData)",
        cert=cert,
    )
    return hashlib.sha256(base64.b64decode(raw)).hexdigest()


def sign(path, cert, timestamp):
    status = powershell(
        r"$ErrorActionPreference='Stop';"
        r"$a=@{FilePath=$env:EK_path;Certificate=(Get-Item Cert:\CurrentUser\My\$env:EK_cert);HashAlgorithm='SHA256'};"
        r"if($env:EK_timestamp){$a.TimestampServer=$env:EK_timestamp};"
        r"$s=Set-AuthenticodeSignature @a; if(-not $s.SignerCertificate){throw $s.StatusMessage}; $s.Status",
        path=path, cert=cert, timestamp=timestamp,
    )
    print(f"signed {path.name}: {status}")


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def workspace_version():
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "([^"]+)"', text, re.M).group(1)


TRIPLE = {
    "x64": "x86_64-pc-windows-msvc",
    "arm64": "aarch64-pc-windows-msvc",
    "x86": "i686-pc-windows-msvc",
}
# The word before .exe; plain for the one nearly everybody needs.
SUFFIX = {"x64": "", "arm64": "-arm64"}


def cargo(arch, target, dev, env, *packages):
    command = ["cargo", "build", "--locked", "--target", TRIPLE[arch]]
    command += ["--profile", "trial"] if dev else ["--release"]
    for package in packages:
        command += ["-p", package]
    subprocess.run(command, cwd=ROOT, env={**os.environ, **env}, check=True)
    return target / TRIPLE[arch] / ("trial" if dev else "release")


FORWARDED = ["DllCanUnloadNow", "DllGetClassObject", "DllRegisterServer", "DllUnregisterServer"]


def forwarder(folder, out):
    """The DLL that Windows on ARM64 loads for ARM64 and for x64 apps alike.

    It has no code of its own and names the DLL beside it that has, one for
    each kind of app: an "Arm64X pure forwarder".
    """
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "empty.c").write_text("")
    for arch in ("arm64", "x64"):
        lines = [f"    {name} = easykey2-tip-{arch}.{name}" for name in FORWARDED]
        (folder / f"{arch}.def").write_text("EXPORTS\n" + "\n".join(lines) + "\n")
    installer = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
    found = subprocess.run(
        [installer, "-latest", "-products", "*", "-property", "installationPath"],
        capture_output=True, text=True, check=True,
    ).stdout.strip()
    host = "arm64" if platform.machine() == "ARM64" else "x64_arm64"
    script = folder / "build.cmd"
    script.write_text("\n".join([
        "@echo off",
        f'call "{found}\\VC\\Auxiliary\\Build\\vcvarsall.bat" {host} || exit /b 1',
        "cl /nologo /c /Foarm64.obj empty.c || exit /b 1",
        "cl /nologo /c /arm64EC /Fox64.obj empty.c || exit /b 1",
        "link /nologo /lib /machine:arm64 /ignore:4104 /def:arm64.def /out:arm64.lib || exit /b 1",
        "link /nologo /lib /machine:x64 /ignore:4104 /def:x64.def /out:x64.lib || exit /b 1",
        "link /nologo /dll /noentry /ignore:4104 /machine:arm64x /defArm64Native:arm64.def /def:x64.def"
        " arm64.obj x64.obj /out:forwarder.dll arm64.lib x64.lib || exit /b 1",
    ]) + "\n")
    subprocess.run(["cmd", "/c", script.name], cwd=folder, check=True)
    shutil.copy(folder / "forwarder.dll", out)


def build(arch, version, target, args, env):
    """Builds and signs the installer for one kind of PC."""
    payload = target / "payload" / f"{version}{SUFFIX[arch]}"
    shutil.rmtree(payload, ignore_errors=True)
    payload.mkdir(parents=True)
    built = cargo(arch, target, args.dev, env, "easykey2", "easykey-tip")
    shutil.copy(built / "easykey2.exe", payload / "easykey2.exe")
    tip = payload / "easykey2-tip.dll"
    if arch == "arm64":
        shutil.copy(built / "easykey2_tip.dll", payload / "easykey2-tip-arm64.dll")
        x64 = cargo("x64", target, args.dev, env, "easykey-tip")
        shutil.copy(x64 / "easykey2_tip.dll", payload / "easykey2-tip-x64.dll")
        forwarder(target / "forwarder", tip)
    else:
        shutil.copy(built / "easykey2_tip.dll", tip)
    x86 = cargo("x86", target, args.dev, env, "easykey-tip")
    shutil.copy(x86 / "easykey2_tip.dll", payload / "easykey2-tip32.dll")
    if args.tip:
        shutil.copy(args.tip, tip)
    for file in sorted(payload.iterdir()):
        if not (args.tip and file == tip):
            sign(file, args.cert, args.timestamp)

    env = env | {"EASYKEY_PAYLOAD_DIR": str(payload.resolve()), "EASYKEY_PACKAGE_VERSION": version}
    built = cargo(arch, target, args.dev, env, "easykey-setup")
    args.out.mkdir(parents=True, exist_ok=True)
    installer = args.out / f"EasyKey-Setup-{version}{SUFFIX[arch]}.exe"
    shutil.copy(built / "easykey2-setup.exe", installer)
    sign(installer, args.cert, args.timestamp)
    print(f"{installer} ({installer.stat().st_size / 1e6:.1f} MB)")
    return installer, sorted(payload.iterdir())


def check_names(version, names):
    """What an old 1.x updater would pick up must not exist (R-NAME-4)."""
    assert version.startswith("2."), f"not a 2.x version: {version}"
    clash = FORBIDDEN & {name.lower() for name in names}
    assert not clash, f"names 1.x looks for: {clash}"
    assert not (ROOT / "version.json").exists(), "version.json at the repository root"


def package(version, installer):
    return {
        "url": f"{RELEASES}/v{version}/{installer.name}",
        "sha256": sha256(installer),
        "size": installer.stat().st_size,
    }


def manifest(version, installers, signer, info):
    """The fields at the top are the package for x64."""
    value = {
        "version": version,
        "signer_thumbprint": signer,
        "bad_versions": info["bad_versions"],
        "notes": info["notes"],
    }
    if "x64" in installers:
        value |= package(version, installers["x64"])
    if "arm64" in installers:
        value["arm64"] = package(version, installers["arm64"])
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--cert", required=True)
    parser.add_argument("--also-trust", action="append", default=[], metavar="SHA256")
    parser.add_argument("--timestamp", default="", help="RFC 3161 server; needed for a release")
    parser.add_argument("--tag", help="the release tag; must match the workspace version")
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--dev", action="store_true", help="quicker to build, for tests")
    parser.add_argument("--arch", action="append", choices=["x64", "arm64"], help="with --dev: another kind of PC")
    parser.add_argument("--package-version", help="tests only: relabel the same binaries")
    parser.add_argument("--tip", type=Path, help="tests only: replace the text service")
    args = parser.parse_args()

    version = args.package_version or workspace_version()
    if not args.dev:
        assert args.timestamp, "a release needs --timestamp, or it stops verifying when the certificate expires"
        assert not (args.package_version or args.tip or args.arch), "test options"
    assert args.tag in (None, f"v{version}"), f"tag {args.tag} is not version {version}"
    signer = certificate_sha256(args.cert)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    env = {"EASYKEY_SIGNER_SHA256": ",".join([signer, *args.also_trust])}

    here = "arm64" if platform.machine() == "ARM64" else "x64"
    installers, files = {}, []
    for arch in (args.arch or [here]) if args.dev else ["x64", "arm64"]:
        installers[arch], inside = build(arch, version, target, args, env)
        files += [(installers[arch], installers[arch].name)]
        files += [(file, f"{arch}/{file.name}") for file in inside]

    info = json.loads((ROOT / "docs" / "release.json").read_text(encoding="utf-8"))
    update = args.out / MANIFEST
    update.write_text(
        json.dumps(manifest(version, installers, signer, info), indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    files.append((update, update.name))
    check_names(version, [file.name for file, _ in files])
    (args.out / "SHA256SUMS.txt").write_text(
        "".join(f"{sha256(file)}  {name}\n" for file, name in files), encoding="utf-8"
    )


if __name__ == "__main__":
    main()
