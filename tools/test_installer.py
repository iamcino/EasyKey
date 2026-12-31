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
from ctypes import wintypes
from pathlib import Path

CLSID = "{C79104B3-3D92-47D9-B892-B3E538CCF141}"
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
SERVER = rf"Software\Classes\CLSID\{CLSID}\InprocServer32"
SERVER32 = rf"Software\Classes\WOW6432Node\CLSID\{CLSID}\InprocServer32"
PROFILES = {
    "Vietnamese": r"0x0000042a\{C05E734B-711D-4C23-ACD3-EA4A3789F197}",
    "English": r"0x00000409\{77E45599-C4E1-4D16-8B6B-12DD2006551F}",
}
CTF = rf"Software\Microsoft\CTF\TIP\{CLSID}"
HKLM, HKCU = winreg.HKEY_LOCAL_MACHINE, winreg.HKEY_CURRENT_USER

PROGRAMS = Path(os.environ["ProgramFiles"])
ROOT = PROGRAMS / "EasyKey"
ASIDE = PROGRAMS / "EasyKey.old"
DATA = Path(os.environ["LOCALAPPDATA"]) / "EasyKey"
LINK = Path(os.environ["ProgramData"]) / r"Microsoft\Windows\Start Menu\Programs\EasyKey.lnk"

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


LANGUAGES = r"Control Panel\International\User Profile"


def keyboards():
    """What Windows lists for this user under Vietnamese and English."""
    found = []
    with winreg.OpenKey(HKCU, LANGUAGES) as languages:
        for index in range(winreg.QueryInfoKey(languages)[0]):
            with winreg.OpenKey(languages, winreg.EnumKey(languages, index)) as language:
                names = [winreg.EnumValue(language, at)[0].upper() for at in range(winreg.QueryInfoKey(language)[1])]
                found += [name for name in names if name.startswith(("0409:", "042A:"))]
    return found


def install_layout(name, flags=0):
    """In a new process: Windows reads what is registered once in each."""
    code = f"import ctypes, sys; sys.exit(not ctypes.WinDLL('input').InstallLayoutOrTip('{name}', {flags}))"
    return subprocess.run([sys.executable, "-c", code], timeout=60).returncode == 0


def number_row(thread):
    """What 1234 types in an app where no text service runs."""
    user = ctypes.WinDLL("user32")
    user.GetKeyboardLayout.restype = ctypes.c_size_t
    user.ToUnicodeEx.argtypes = [wintypes.UINT, wintypes.UINT, ctypes.c_char_p, ctypes.c_wchar_p, ctypes.c_int, wintypes.UINT, ctypes.c_size_t]
    layout, typed = user.GetKeyboardLayout(thread), ""
    for key in b"1234":
        text = ctypes.create_unicode_buffer(8)
        typed += text[: max(user.ToUnicodeEx(key, 0, bytes(256), text, 8, 4, layout), 0)]
    return typed, layout


# An app that has the keyboard of ENG and comes to the front while EasyKey
# runs. Its first line is its thread.
OPEN_APP = """
import ctypes, time
from ctypes import wintypes
user = ctypes.WinDLL("user32")
user.CreateWindowExW.restype = wintypes.HWND
user.SetForegroundWindow.argtypes = [wintypes.HWND]
user.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
user.ActivateKeyboardLayout(ctypes.c_void_p(0x04090409), 0)
window = user.CreateWindowExW(8, "EDIT", "open app", 0x80000000, 100, 100, 300, 60, None, None, None, None)
print(ctypes.WinDLL("kernel32").GetCurrentThreadId(), flush=True)
message, start, shown = wintypes.MSG(), time.time(), False
while time.time() < start + 40:
    if not shown and time.time() > start + 8:
        shown = True
        user.ShowWindow(window, 5)
        user.keybd_event(0x12, 0, 0, 0)
        user.keybd_event(0x12, 0, 2, 0)
        user.SetForegroundWindow(window)
    while user.PeekMessageW(ctypes.byref(message), None, 0, 0, 1):
        user.DispatchMessageW(ctypes.byref(message))
    time.sleep(0.01)
"""


def start_beside_an_open_app(shell):
    """What the number row types in an app once EasyKey has led it to VIE."""
    subprocess.run(["taskkill", "/f", "/im", "EasyKey.exe"], capture_output=True)
    app = subprocess.Popen([sys.executable, "-c", OPEN_APP], stdout=subprocess.PIPE, text=True)
    thread = int(app.stdout.readline())
    subprocess.Popen([str(shell), "--tray"])
    vietnamese = wait_for(lambda: number_row(thread)[1] & 0xFFFF == 0x042A, 20)
    time.sleep(2)
    typed, layout = number_row(thread)
    app.kill()
    print(f"number row: {ascii(typed)}, layout {layout:#x}, loaded {[hex(one) for one in loaded_layouts()]}")
    return vietnamese, typed


def loaded_layouts():
    user = ctypes.WinDLL("user32")
    layouts = (ctypes.c_size_t * 64)()
    return list(layouts[: user.GetKeyboardLayoutList(64, layouts)])


def number_row_stays(shell):
    """R-ARCH-7: digits stay digits where EasyKey does not type, such as the
    sign-in screen."""
    with winreg.CreateKeyEx(HKCU, r"Software\EasyKey2", 0, winreg.KEY_WRITE) as key:
        winreg.SetValueEx(key, "SettingsJson", 0, winreg.REG_SZ, '{"onboarding_completed":true}')
    windows_own = "0x042A:0x0000042A"
    check("the Vietnamese keyboard of Windows is there", install_layout(windows_own))
    seen = start_beside_an_open_app(shell)
    check("beside it an open app keeps its digits", seen == (True, "1234"), seen)
    check("and it goes", install_layout(windows_own, 1))
    # Another program loads it, and it is in no list.
    subprocess.run([sys.executable, "-c", "import ctypes; ctypes.WinDLL('user32').LoadKeyboardLayoutW('0000042A', 0)"], check=True)
    check("the Vietnamese layout is loaded alone", 0x042A042A in loaded_layouts(), loaded_layouts())
    seen = start_beside_an_open_app(shell)
    check("beside it too", seen == (True, "1234"), seen)
    check("EasyKey unloads it", 0x042A042A not in loaded_layouts(), loaded_layouts())
    # The list lost Vietnamese, while the rest of Windows still knows it.
    with winreg.OpenKey(HKCU, LANGUAGES, 0, winreg.KEY_ALL_ACCESS) as key:
        tags = winreg.QueryValueEx(key, "Languages")[0]
        winreg.SetValueEx(key, "Languages", 0, winreg.REG_MULTI_SZ, [tag for tag in tags if not tag.startswith("vi")])
        for tag in tags:
            if tag.startswith("vi"):
                winreg.DeleteKey(key, tag)
    user = ctypes.WinDLL("user32")
    user.UnloadKeyboardLayout(ctypes.c_void_p(0x0409042A))
    check("Vietnamese is lost", not any("042A:" in name for name in keyboards()), keyboards())
    seen = start_beside_an_open_app(shell)
    check("EasyKey puts it back, with digits", seen == (True, "1234"), seen)
    check("in the list of Windows", any("042A:" in name and CLSID in name for name in keyboards()), keyboards())
    check("with the layout for the lock screen", value(winreg.HKEY_USERS, SYSTEM_LAYOUTS, "0000042a") == "00000409")
    check("with the layout for the next sign-in", value(HKCU, r"Keyboard Layout\Substitutes", "0000042a") == "00000409")


# The sign-in screen runs as the system account and reads its lists.
SYSTEM_LAYOUTS = r".DEFAULT\Keyboard Layout\Substitutes"
SYSTEM_LANGUAGES = rf".DEFAULT\{LANGUAGES}"


def system_vietnamese():
    """The languages of the system account, its Vietnamese keyboards and the
    layout behind them."""
    tags = value(winreg.HKEY_USERS, SYSTEM_LANGUAGES, "Languages") or []
    listed = mentions(winreg.HKEY_USERS, SYSTEM_LANGUAGES, "042A:")
    return tags, listed, value(winreg.HKEY_USERS, SYSTEM_LAYOUTS, "0000042a")


def install_layout_as_system(name, flags):
    """Windows then writes the layouts of that account anew."""
    task, script, done = "EasyKeyTestLayout", DATA / "as-system.py", DATA / "as-system.txt"
    done.unlink(missing_ok=True)
    script.write_text(
        "import ctypes, pathlib\n"
        f"ok = ctypes.WinDLL('input').InstallLayoutOrTip({name!r}, {flags})\n"
        f"pathlib.Path({str(done)!r}).write_text(str(int(bool(ok))))\n",
        encoding="utf-8",
    )
    command = f'"{sys.executable}" "{script}"'
    subprocess.run(["schtasks", "/create", "/f", "/tn", task, "/tr", command, "/sc", "once", "/st", "00:00", "/ru", "SYSTEM"], check=True, capture_output=True)
    try:
        subprocess.run(["schtasks", "/run", "/tn", task], check=True, capture_output=True)
        return bool(wait_for(lambda: done.exists() and done.read_text() == "1", 30))
    finally:
        subprocess.run(["schtasks", "/delete", "/f", "/tn", task], capture_output=True)
        script.unlink(missing_ok=True)
        done.unlink(missing_ok=True)


def digits_at_sign_in_stay():
    """The layout for the PIN is still there once Windows wrote the list anew."""
    print(f"the system account: {system_vietnamese()}")
    french = "0x0409:0x0000040c"
    check("the system account gets a keyboard", install_layout_as_system(french, 0))
    check("and loses it", install_layout_as_system(french, 1))
    seen = system_vietnamese()
    check("the layout for the sign-in screen stays", seen[2] == "00000409", seen)


def run(program, *arguments):
    return subprocess.run([str(program), *arguments], timeout=180).returncode


def run_update(program, new_shell):
    """In the season the window stays open for the choice of a theme, while the
    new shell runs already. It is closed here the way a person would."""
    setup = subprocess.Popen([str(program), "--update"])
    wait_for(lambda: setup.poll() is not None or shell_paths() == [new_shell], 120)
    time.sleep(5)
    if setup.poll() is None:
        print("the window waits for a theme")
        subprocess.run(["taskkill", "/PID", str(setup.pid)], check=True)
    return setup.wait(60)


def shell_ids():
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq EasyKey.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True)
    return [int(line.split('","')[1]) for line in out.stdout.splitlines() if line.startswith('"EasyKey.exe"')]


def suspend(process_id):
    """The shell hangs from here on: it hears nobody."""
    kernel32, ntdll = ctypes.WinDLL("kernel32", use_last_error=True), ctypes.WinDLL("ntdll")
    kernel32.OpenProcess.restype = ctypes.c_void_p
    process = ctypes.c_void_p(kernel32.OpenProcess(0x0800, False, process_id))
    status = ntdll.NtSuspendProcess(process)
    kernel32.CloseHandle(process)
    return status == 0


def shell_running():
    handle = ctypes.windll.kernel32.OpenMutexW(0x00100000, False, r"Local\EasyKey2-Shell")
    if handle:
        ctypes.windll.kernel32.CloseHandle(handle)
    return bool(handle)


def shell_paths():
    env = {name: value for name, value in os.environ.items() if name.upper() != "PSMODULEPATH"}
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command", "(Get-Process EasyKey -ErrorAction SilentlyContinue).Path"],
        env=env, capture_output=True, text=True,
    )
    return out.stdout.split("\n")[:-1]


def shell_cost():
    """CPU seconds so far and MB of memory in use."""
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command",
         "$p = Get-Process EasyKey; '{0} {1}' -f $p.TotalProcessorTime.TotalMilliseconds, $p.WorkingSet64"],
        capture_output=True, text=True,
    )
    cpu, memory = out.stdout.split()
    return float(cpu.replace(",", ".")) / 1000, int(memory) / 1e6


def wait_for(condition, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.25)
    return False


WM_CLOSE, WM_LBUTTONUP, WM_LBUTTONDBLCLK = 0x0010, 0x0202, 0x0203


def windows_after_clicks(done, *clicks):
    """Click the tray icon as Windows tells it, and find the windows of
    EasyKey on the screen: each one with its place. A busy machine takes a
    while to draw the first one, so this waits until they are as `done` wants
    them, and looks once more in case that does not last."""
    user32 = ctypes.WinDLL("user32")
    user32.FindWindowW.restype = user32.FindWindowExW.restype = wintypes.HWND
    user32.FindWindowExW.argtypes = [wintypes.HWND, wintypes.HWND, wintypes.LPCWSTR, wintypes.LPCWSTR]
    user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
    WM_OF_THE_TRAY_ICON = 6002
    icon = user32.FindWindowW("tray_icon_app", None)
    for click in clicks:
        user32.PostMessageW(icon, WM_OF_THE_TRAY_ICON, 1, click)

    def on_the_screen():
        window, found = None, []
        while window := user32.FindWindowExW(None, window, None, "EasyKey"):
            place = wintypes.RECT()
            if user32.IsWindowVisible(wintypes.HWND(window)):
                user32.GetWindowRect(wintypes.HWND(window), ctypes.byref(place))
                found.append((window, place.left, place.top, place.right, place.bottom))
        return found

    start = time.monotonic()
    while not done(on_the_screen()) and time.monotonic() - start < 20:
        time.sleep(0.05)
    took = time.monotonic() - start
    time.sleep(1.5)
    found = on_the_screen()
    print(f"windows after {took:.2f} s: {found}")
    return found


def user_sid():
    out = subprocess.run(["whoami", "/user", "/fo", "csv", "/nh"], capture_output=True, text=True)
    return out.stdout.strip().split(",")[-1].strip('"')


def admin_task():
    """The task behind "Run as administrator", as XML; empty when there is none."""
    out = subprocess.run(["schtasks", "/query", "/xml", "/tn", f"EasyKey2-{user_sid()}"], capture_output=True, text=True)
    return out.stdout if out.returncode == 0 else ""


def description(path):
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command", f"(Get-Item '{path}').VersionInfo.FileDescription"],
        capture_output=True, text=True,
    )
    return out.stdout.strip()


def icons(path):
    return ctypes.windll.shell32.ExtractIconExW(str(path), -1, None, None, 0)


def expect_installed(version):
    folder = ROOT / version
    check(f"{version}: class points at this version", value(HKLM, SERVER) == str(folder / "easykey-tip.dll"), value(HKLM, SERVER))
    check(f"{version}: uninstall entry", value(HKLM, UNINSTALL, "DisplayVersion") == version, value(HKLM, UNINSTALL, "DisplayVersion"))
    check(f"{version}: only this version's folder", sorted(p.name for p in ROOT.iterdir()) == [version], os.listdir(ROOT))
    check(f"{version}: 32-bit apps get theirs", value(HKLM, SERVER32) == str(folder / "easykey-tip32.dll"), value(HKLM, SERVER32))
    for language, profile in PROFILES.items():
        name, icon = (value(HKLM, rf"{CTF}\LanguageProfile\{profile}", name) for name in ("Description", "IconFile"))
        check(f"{version}: Windows lists the {language} keyboard by its name", name == "EasyKey", ascii(name))
        # V, then E: under ENG the keyboard types English. Windows remembers
        # the path until the person signs out, so no version may change it.
        letter = "ve"[list(PROFILES).index(language)]
        check(f"{version}: the {language} keyboard has its own letter", icon == rf"%LOCALAPPDATA%\EasyKey\keyboard-{letter}.ico", ascii(icon))
        check(f"{version}: and Windows can read it", icons(os.path.expandvars(icon)) == 1, icon)
    names = sorted(path.name for path in folder.iterdir())
    check(f"{version}: its files", names == ["EasyKey-Setup.exe", "EasyKey.exe", "easykey-tip.dll", "easykey-tip32.dll"], names)
    shell = folder / "EasyKey.exe"
    check(f"{version}: Windows shows the name", description(shell) == "EasyKey", description(shell))
    for file in (shell, folder / "easykey-tip.dll"):
        check(f"{version}: {file.name} has an icon", icons(file) > 0)
    run_value = value(HKCU, RUN, "EasyKey2") or ""
    check(f"{version}: starts with Windows from here", str(folder) in run_value, run_value)


def expect_absent():
    check("no uninstall entry", not key_exists(HKLM, UNINSTALL))
    check("no class", not key_exists(HKLM, rf"Software\Classes\CLSID\{CLSID}"))
    check("no class for 32-bit apps", not key_exists(HKLM, rf"Software\Classes\WOW6432Node\CLSID\{CLSID}"))
    check("no text service", not key_exists(HKLM, CTF))
    check("no install folder", not ROOT.exists(), [str(p.relative_to(ROOT)) for p in ROOT.rglob("*")])


def main():
    first, second, broken = map(Path, sys.argv[1:4])
    if not ctypes.windll.shell32.IsUserAnAdmin():
        sys.exit("run elevated")
    if ROOT.exists() or key_exists(HKLM, UNINSTALL):
        sys.exit("EasyKey 2.0 is installed here; use a disposable machine")

    system_before = system_vietnamese()
    print(f"the system account: {system_before}")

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
    # The machine has English (United States), so it is there too.
    check("and under English", any("77E45599" in entry.upper() for entry in listed), listed)
    old_shell = shell_paths()
    check("the installed shell runs", old_shell == [str(ROOT / "2.0.0" / "EasyKey.exe")], old_shell)
    time.sleep(10)
    before, _ = shell_cost()
    time.sleep(20)
    after, memory = shell_cost()
    print(f"at rest: {after - before:.2f} s of CPU in 20 s, {memory:.0f} MB")
    check("takes no CPU at rest", after - before < 0.2, after - before)
    # Windows keeps what a window needs in memory, even hidden: there is none.
    hidden = ctypes.windll.user32.FindWindowW(None, "EasyKey")
    check("no window waits in the tray, not even a hidden one", not hidden, hidden)
    # Its clear edge, 24 points, may lie over the taskbar. The rest may not.
    work = wintypes.RECT()
    ctypes.windll.user32.SystemParametersInfoW(0x30, 0, ctypes.byref(work), 0)
    ctypes.windll.user32.SetCursorPos(work.right - 200, work.bottom + 10)

    def is_panel(found):
        # By the tray, not where Windows puts a new window.
        return len(found) == 1 and found[0][4] - found[0][2] > 200 and work.bottom - 100 < found[0][4] <= work.bottom + 24

    def is_main(found):
        return len(found) == 1 and found[0][4] - found[0][2] > 450 and found[0][4] <= work.bottom

    panel = windows_after_clicks(is_panel, WM_LBUTTONUP)
    check("the panel opens by the tray", is_panel(panel), (panel, work.bottom))
    # It draws its own shadow. With the one Windows adds to round corners, its
    # clear edge shows as a pale frame.
    corners = wintypes.DWORD()
    asked = ctypes.windll.dwmapi.DwmGetWindowAttribute(wintypes.HWND(panel[0][0]), 33, ctypes.byref(corners), 4)
    print(f"corners of the panel: {corners.value} (answer {asked & 0xFFFFFFFF:#x})")
    check("the panel has no shadow of Windows", asked != 0 or corners.value == 1, corners.value)
    left = windows_after_clicks(lambda found: not found, WM_LBUTTONUP)
    check("a second click closes it", not left, left)
    # The panel of the first click must not stay, or cover the window.
    main = windows_after_clicks(is_main, WM_LBUTTONUP, WM_LBUTTONDBLCLK, WM_LBUTTONUP)
    check("a double click opens the main window alone", is_main(main), (main, work.bottom))
    for window, *_ in main:
        ctypes.windll.user32.PostMessageW(wintypes.HWND(window), WM_CLOSE, 0, 0)
    # A second start hands over to the first one and ends.
    check("second start ends by itself", run(ROOT / "2.0.0" / "EasyKey.exe", "--tray") == 0)

    print("\n== run as administrator")
    setup = ROOT / "2.0.0" / "EasyKey-Setup.exe"
    check("no task before it is asked for", not admin_task())
    check("refused for another account", run(setup, "--machine-admin-start", "S-1-5-21-1-1-1-1001") != 0)
    check("switched on", run(setup, "--machine-admin-start", user_sid()) == 0)
    check("the task starts this version", str(ROOT / "2.0.0" / "EasyKey.exe") in admin_task(), admin_task())
    check("switched off", run(setup, "--machine-normal-start", user_sid()) == 0 and not admin_task())
    check("switched on again", run(setup, "--machine-admin-start", user_sid()) == 0)

    # 2.0.2 and before had another keyboard, and an update could leave it.
    old = "{957A37A2-9335-4772-9085-22BECB33EFEB}"
    with winreg.CreateKeyEx(HKLM, rf"{CTF}\LanguageProfile\0x0000042a\{old}", 0, winreg.KEY_WRITE | winreg.KEY_WOW64_64KEY) as key:
        winreg.SetValueEx(key, "Description", 0, winreg.REG_SZ, "EasyKey")
        winreg.SetValueEx(key, "Enable", 0, winreg.REG_DWORD, 1)
    tag = next(entry.split("\\")[3].split(":")[0] for entry in listed if entry.startswith(LANGUAGES) and "042A:" in entry.upper())
    with winreg.OpenKey(HKCU, rf"{LANGUAGES}\{tag}", 0, winreg.KEY_WRITE) as key:
        winreg.SetValueEx(key, f"042A:{CLSID}{old}", 0, winreg.REG_DWORD, 2)
    # The person wants no keyboard of Windows beside EasyKey.
    windows_own = [name for name in keyboards() if CLSID not in name]
    check("Windows has a keyboard of its own", bool(windows_own), keyboards())
    with winreg.OpenKey(HKCU, r"Software\EasyKey2", 0, winreg.KEY_WRITE) as key:
        winreg.SetValueEx(key, "KeyboardsPutAway", 0, winreg.REG_SZ, "")

    print("\n== update while an app holds the old text service")
    held = ctypes.WinDLL(str(ROOT / "2.0.0" / "easykey-tip.dll"))
    new_shell = str(ROOT / "2.0.1" / "EasyKey.exe")
    code = run_update(second, new_shell)
    check("exit code 0", code == 0, code)
    check("the new shell replaced the old one", wait_for(lambda: shell_paths() == [new_shell]), shell_paths())
    wait_for(lambda: "2.0.1" in (value(HKCU, RUN, "EasyKey2") or ""))
    expect_installed("2.0.1")
    check("the administrator task starts the new version", new_shell in admin_task(), admin_task())
    left = [m for root in (HKLM, HKCU) for m in mentions(root, r"Software\Microsoft\CTF", old[1:-1])] + [name for name in keyboards() if old in name]
    check("the keyboard of 2.0.2 is gone", not left, left)
    ours_alone = lambda: len(keyboards()) == 2 and all(CLSID in name for name in keyboards())
    check("only EasyKey is left in the list", wait_for(ours_alone), keyboards())
    pending = value(HKLM, r"SYSTEM\CurrentControlSet\Control\Session Manager", "PendingFileRenameOperations") or []
    parked = [str(path) for path in ASIDE.iterdir()] if ASIDE.exists() else []
    check("the held file is parked", bool(parked))
    check("parked files go at restart", all(any(path in entry for entry in pending) for path in parked), pending)

    print("\n== the number row where EasyKey does not type")
    number_row_stays(ROOT / "2.0.1" / "EasyKey.exe")
    digits_at_sign_in_stay()

    print("\n== an update while EasyKey hangs")
    before = shell_ids()
    check("one shell runs and is made to hang", len(before) == 1 and suspend(before[0]), before)
    check("exit code 0", run(second, "--silent") == 0)
    after = shell_ids()
    check("another shell runs in its place", len(after) == 1 and after != before, (before, after))
    log = (DATA / "update.log").read_text(encoding="utf-8")
    check("the log tells it", "hangs was ended" in log and "installation finished" in log, log)

    print("\n== an update that fails keeps the version in use")
    check("exit code says registration", run(broken, "--silent", "--no-start") == 4)
    expect_installed("2.0.1")
    check("the shell still runs", shell_running())
    check("the log has the reason", "Registration" in (DATA / "update.log").read_text(encoding="utf-8"))

    print("\n== uninstall")
    DATA.mkdir(exist_ok=True)
    (DATA / "private-dictionary.tsv").write_text("x", encoding="utf-8")
    code = run(ROOT / "2.0.1" / "EasyKey-Setup.exe", "--uninstall", "--silent")
    check("exit code 0", code == 0, code)
    expect_absent()
    check("the system account is as before", system_vietnamese() == system_before, (system_before, system_vietnamese()))
    check("shell ended", wait_for(lambda: not shell_running()))
    check("start menu entry gone", not LINK.exists())
    check("administrator task gone", not admin_task())
    check("does not start with Windows", value(HKCU, RUN, "EasyKey2") is None)
    check("the person's data stays", (DATA / "private-dictionary.tsv").exists())
    check("the logos of the keyboard do not", not list(DATA.glob("keyboard-*")), os.listdir(DATA))
    left = [m for key in (r"Control Panel\International", r"Software\Microsoft\CTF", r"Keyboard Layout") for m in mentions(HKCU, key, CLSID)]
    left += mentions(HKLM, r"Software\Microsoft\CTF", CLSID)
    check("nothing names the keyboard any more", not left, left)
    check("the keyboards of Windows are back", set(windows_own) <= set(keyboards()), (windows_own, keyboards()))
    check("no loose files besides parked ones", all(path.suffix == ".tmp" for path in ASIDE.iterdir()) if ASIDE.exists() else True)

    print("\n== install again before a restart, then remove everything")
    check("installs", run(first, "--silent", "--no-start") == 0)
    expect_installed("2.0.0")
    pending = value(HKLM, r"SYSTEM\CurrentControlSet\Control\Session Manager", "PendingFileRenameOperations") or []
    check("nothing pending touches the new files", not any(f"{ROOT}\\" in entry for entry in pending), pending)
    # Legacy is one file, and someone may keep it in a folder of this name.
    kept = [ROOT / "EasyKey.exe", DATA / "EasyKey.exe"]
    for file in kept:
        file.write_bytes(b"x")
    code = run(ROOT / "2.0.0" / "EasyKey-Setup.exe", "--uninstall", "--silent", "--delete-user-data")
    for file in kept:
        check(f"{file} stays, alone", list(file.parent.iterdir()) == [file], list(file.parent.iterdir()))
        file.unlink()
        file.parent.rmdir()
    check("removes", code == 0, code)
    expect_absent()
    check("the person's data is gone", not DATA.exists() and not key_exists(HKCU, r"Software\EasyKey2"))
    del held

    print(f"\n{len(failures)} failed" if failures else "\nall passed")
    sys.exit(bool(failures))


if __name__ == "__main__":
    main()
