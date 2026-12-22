#!/usr/bin/env python3
"""Install, update and remove real packages, and look at what is left.

Changes this PC and must run elevated: for a disposable machine only, such
as a CI runner. It refuses to start where EasyKey 2.0 is installed.

    python tools/test_installer.py <2.0.0 installer> <2.0.1 installer> <broken installer>
"""

import ctypes
import os
import subprocess
import sys
import time
import winreg
from pathlib import Path

CLSID = "{C79104B3-3D92-47D9-B892-B3E538CCF141}"
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
SERVER = rf"Software\Classes\CLSID\{CLSID}\InprocServer32"
CTF = rf"Software\Microsoft\CTF\TIP\{CLSID}"
HKLM, HKCU = winreg.HKEY_LOCAL_MACHINE, winreg.HKEY_CURRENT_USER

PROGRAMS = Path(os.environ["ProgramFiles"])
ROOT = PROGRAMS / "EasyKey2"
ASIDE = PROGRAMS / "EasyKey2.old"
DATA = Path(os.environ["LOCALAPPDATA"]) / "EasyKey2"
LINK = Path(os.environ["ProgramData"]) / r"Microsoft\Windows\Start Menu\Programs\EasyKey 2.0.lnk"

failures = []


def check(what, ok, detail=""):
    print(f"{'ok  ' if ok else 'FAIL'} {what}{f'  [{detail}]' if detail and not ok else ''}", flush=True)
    if not ok:
        failures.append(what)


def value(root, key, name=""):
    try:
        with winreg.OpenKey(root, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as handle:
            return winreg.QueryValueEx(handle, name)[0]
    except FileNotFoundError:
        return None


def key_exists(root, key):
    try:
        winreg.OpenKey(root, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY).Close()
        return True
    except FileNotFoundError:
        return False


def mentions(root, key, needle):
    """Every value name or text under `key` that contains `needle`."""
    found = []
    try:
        handle = winreg.OpenKey(root, key, 0, winreg.KEY_READ | winreg.KEY_WOW64_64KEY)
    except OSError:
        return found
    with handle:
        subkeys, values, _ = winreg.QueryInfoKey(handle)
        for index in range(values):
            name, data, _ = winreg.EnumValue(handle, index)
            if needle in f"{name} {data}".upper():
                found.append(f"{key}: {name}")
        for name in [winreg.EnumKey(handle, index) for index in range(subkeys)]:
            if needle in name.upper():
                found.append(f"{key}\\{name}")
            found += mentions(root, f"{key}\\{name}", needle)
    return found


def run(program, *arguments):
    return subprocess.run([str(program), *arguments], timeout=180).returncode


def shell_running():
    handle = ctypes.windll.kernel32.OpenMutexW(0x00100000, False, r"Local\EasyKey2-Shell")
    if handle:
        ctypes.windll.kernel32.CloseHandle(handle)
    return bool(handle)


def shell_paths():
    env = {name: value for name, value in os.environ.items() if name.upper() != "PSMODULEPATH"}
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command", "(Get-Process easykey2 -ErrorAction SilentlyContinue).Path"],
        env=env, capture_output=True, text=True,
    )
    return out.stdout.split("\n")[:-1]


def wait_for(condition, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.25)
    return False


def expect_installed(version):
    folder = ROOT / version
    check(f"{version}: class points at this version", value(HKLM, SERVER) == str(folder / "easykey2-tip.dll"), value(HKLM, SERVER))
    check(f"{version}: uninstall entry", value(HKLM, UNINSTALL, "DisplayVersion") == version, value(HKLM, UNINSTALL, "DisplayVersion"))
    check(f"{version}: only this version's folder", sorted(p.name for p in ROOT.iterdir()) == [version], os.listdir(ROOT))
    check(f"{version}: three files", len(list(folder.iterdir())) == 3)
    run_value = value(HKCU, RUN, "EasyKey2") or ""
    check(f"{version}: starts with Windows from here", str(folder) in run_value, run_value)


def expect_absent():
    check("no uninstall entry", not key_exists(HKLM, UNINSTALL))
    check("no class", not key_exists(HKLM, rf"Software\Classes\CLSID\{CLSID}"))
    check("no text service", not key_exists(HKLM, CTF))
    check("no install folder", not ROOT.exists(), ROOT.exists() and os.listdir(ROOT))


def main():
    first, second, broken = map(Path, sys.argv[1:4])
    if not ctypes.windll.shell32.IsUserAnAdmin():
        sys.exit("run elevated")
    if ROOT.exists() or key_exists(HKLM, UNINSTALL):
        sys.exit("EasyKey 2.0 is installed here; use a disposable machine")

    print("\n== a text service Windows cannot load")
    check("exit code says registration", run(broken, "--silent", "--no-start") == 4)
    expect_absent()

    print("\n== first install")
    code = run(first, "--silent")
    check("exit code 0", code == 0, code)
    expect_installed("2.0.0")
    check("start menu entry", LINK.exists())
    check("shell started", wait_for(shell_running))
    listed = mentions(HKCU, r"Control Panel\International\User Profile", CLSID) + mentions(HKCU, r"Software\Microsoft\CTF", CLSID)
    check("keyboard is in this user's list", bool(listed))
    old_shell = shell_paths()
    check("the installed shell runs", old_shell == [str(ROOT / "2.0.0" / "easykey2.exe")], old_shell)
    # A second start hands over to the first one and ends.
    check("second start ends by itself", run(ROOT / "2.0.0" / "easykey2.exe", "--tray") == 0)

    print("\n== update while an app holds the old text service")
    held = ctypes.WinDLL(str(ROOT / "2.0.0" / "easykey2-tip.dll"))
    code = run(second, "--update")
    check("exit code 0", code == 0, code)
    new_shell = str(ROOT / "2.0.1" / "easykey2.exe")
    check("the new shell replaced the old one", wait_for(lambda: shell_paths() == [new_shell]), shell_paths())
    wait_for(lambda: "2.0.1" in (value(HKCU, RUN, "EasyKey2") or ""))
    expect_installed("2.0.1")
    pending = value(HKLM, r"SYSTEM\CurrentControlSet\Control\Session Manager", "PendingFileRenameOperations") or []
    parked = [str(path) for path in ASIDE.iterdir()] if ASIDE.exists() else []
    check("the held file is parked", bool(parked))
    check("parked files go at restart", all(any(path in entry for entry in pending) for path in parked), pending)

    print("\n== an update that fails keeps the version in use")
    check("exit code says registration", run(broken, "--silent", "--no-start") == 4)
    expect_installed("2.0.1")
    check("the shell still runs", shell_running())

    print("\n== uninstall")
    DATA.mkdir(exist_ok=True)
    (DATA / "private-dictionary.tsv").write_text("x", encoding="utf-8")
    code = run(ROOT / "2.0.1" / "easykey2-setup.exe", "--uninstall", "--silent")
    check("exit code 0", code == 0, code)
    expect_absent()
    check("shell ended", wait_for(lambda: not shell_running()))
    check("start menu entry gone", not LINK.exists())
    check("does not start with Windows", value(HKCU, RUN, "EasyKey2") is None)
    check("the person's data stays", (DATA / "private-dictionary.tsv").exists())
    left = [m for key in (r"Control Panel\International", r"Software\Microsoft\CTF", r"Keyboard Layout") for m in mentions(HKCU, key, CLSID)]
    left += mentions(HKLM, r"Software\Microsoft\CTF", CLSID)
    check("nothing names the keyboard any more", not left, left)
    check("no loose files besides parked ones", all(path.suffix == ".tmp" for path in ASIDE.iterdir()) if ASIDE.exists() else True)

    print("\n== install again before a restart, then remove everything")
    check("installs", run(first, "--silent", "--no-start") == 0)
    expect_installed("2.0.0")
    pending = value(HKLM, r"SYSTEM\CurrentControlSet\Control\Session Manager", "PendingFileRenameOperations") or []
    check("nothing pending touches the new files", not any(f"{ROOT}\\" in entry for entry in pending), pending)
    code = run(ROOT / "2.0.0" / "easykey2-setup.exe", "--uninstall", "--silent", "--delete-user-data")
    check("removes", code == 0, code)
    expect_absent()
    check("the person's data is gone", not DATA.exists() and not key_exists(HKCU, r"Software\EasyKey2"))
    del held

    print(f"\n{len(failures)} failed" if failures else "\nall passed")
    sys.exit(bool(failures))


if __name__ == "__main__":
    main()
