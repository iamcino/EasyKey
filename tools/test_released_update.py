#!/usr/bin/env python3
"""Test an automatic update from an older installer to a new release folder.

Changes this PC (hosts file, LocalMachine\\Root certificate store, Program
Files, registry, scheduled tasks) and must run elevated on a CI runner only.
Refuses to start unless GITHUB_ACTIONS=true and EasyKey is not installed.

    python tools/test_released_update.py <old installer> <new release folder>
"""

import contextlib
import ctypes
import hashlib
import http.server
import json
import os
import shutil
import socketserver
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import winreg
from pathlib import Path

CLSID = "{C79104B3-3D92-47D9-B892-B3E538CCF141}"
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey"
RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"
SETTINGS_KEY = r"Software\EasyKey2"
SERVER = rf"Software\Classes\CLSID\{CLSID}\InprocServer32"
SERVER32 = rf"Software\Classes\WOW6432Node\CLSID\{CLSID}\InprocServer32"
PROFILES = {
    "Vietnamese": r"0x0000042a\{C05E734B-711D-4C23-ACD3-EA4A3789F197}",
    "English": r"0x00000409\{77E45599-C4E1-4D16-8B6B-12DD2006551F}",
}
CTF = rf"Software\Microsoft\CTF\TIP\{CLSID}"
HKLM, HKCU = winreg.HKEY_LOCAL_MACHINE, winreg.HKEY_CURRENT_USER

PROGRAMS = Path(os.environ.get("ProgramFiles", r"C:\Program Files"))
ROOT = PROGRAMS / "EasyKey"
ASIDE = PROGRAMS / "EasyKey.old"
DATA = Path(os.environ.get("LOCALAPPDATA", "")) / "EasyKey"
LINK = Path(os.environ.get("ProgramData", r"C:\ProgramData")) / r"Microsoft\Windows\Start Menu\Programs\EasyKey.lnk"
HOSTS = Path(os.environ.get("SystemRoot", r"C:\Windows")) / r"System32\drivers\etc\hosts"

MANIFEST_NAME = "easykey-update.json"
UPDATE_HOSTS = ("github.com", "gitlab.com")

SEED_SETTINGS = {
    "onboarding_completed": True,
    "choose_keyboard": False,
    "auto_update": True,
    "install_updates": True,
    "input_method": "vni",
    "shortcuts": [
        {"trigger": "dc", "replacement": "được"},
        {"trigger": "vn", "replacement": "Việt Nam"},
    ],
}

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


def wait_for(condition, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.25)
    return False


def run(program, *arguments, timeout=180):
    return subprocess.run([str(program), *arguments], timeout=timeout).returncode


def shell_running():
    handle = ctypes.windll.kernel32.OpenMutexW(0x00100000, False, r"Local\EasyKey2-Shell")
    if handle:
        ctypes.windll.kernel32.CloseHandle(handle)
    return bool(handle)


def shell_paths():
    env = {name: val for name, val in os.environ.items() if name.upper() != "PSMODULEPATH"}
    out = subprocess.run(
        ["powershell", "-NoProfile", "-Command", "(Get-Process EasyKey -ErrorAction SilentlyContinue).Path"],
        env=env, capture_output=True, text=True, timeout=30,
    )
    return [line.strip() for line in out.stdout.splitlines() if line.strip()]


def user_sid():
    out = subprocess.run(["whoami", "/user", "/fo", "csv", "/nh"], capture_output=True, text=True, check=True, timeout=30)
    return out.stdout.strip().split(",")[-1].strip('"')


def update_task_xml():
    out = subprocess.run(
        ["schtasks", "/query", "/xml", "/tn", f"EasyKey update {user_sid()}"],
        capture_output=True, text=True, timeout=30,
    )
    return out.stdout if out.returncode == 0 else ""


def find_openssl():
    found = shutil.which("openssl")
    if found:
        return found
    for candidate in (
        Path(r"C:\Program Files\Git\usr\bin\openssl.exe"),
        Path(r"C:\Program Files\OpenSSL-Win64\bin\openssl.exe"),
    ):
        if candidate.is_file():
            return str(candidate)
    raise RuntimeError("openssl executable not found")


def make_tls_files(work_dir: Path, hosts=UPDATE_HOSTS):
    """Create a throwaway root CA and a server cert valid for `hosts` + localhost."""
    openssl = find_openssl()
    ca_key = work_dir / "ca.key"
    ca_crt = work_dir / "ca.crt"
    ca_cfg = work_dir / "ca.cnf"
    srv_key = work_dir / "server.key"
    srv_csr = work_dir / "server.csr"
    srv_crt = work_dir / "server.crt"
    srv_ext = work_dir / "server.ext"

    ca_cfg.write_text(
        "[req]\n"
        "distinguished_name = dn\n"
        "x509_extensions = v3_ca\n"
        "prompt = no\n"
        "[dn]\n"
        "CN = EasyKey CI Update Test Root\n"
        "[v3_ca]\n"
        "basicConstraints = critical, CA:TRUE, pathlen:0\n"
        "keyUsage = critical, keyCertSign, cRLSign\n"
        "subjectKeyIdentifier = hash\n",
        encoding="ascii",
    )
    san = ",".join([*(f"DNS:{h}" for h in hosts), "DNS:localhost", "IP:127.0.0.1"])
    srv_ext.write_text(
        "basicConstraints = CA:FALSE\n"
        "keyUsage = critical, digitalSignature, keyEncipherment\n"
        "extendedKeyUsage = serverAuth\n"
        f"subjectAltName = {san}\n",
        encoding="ascii",
    )

    subprocess.run(
        [openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-sha256", "-days", "2",
         "-config", str(ca_cfg), "-keyout", str(ca_key), "-out", str(ca_crt)],
        check=True, capture_output=True, text=True, timeout=60,
    )
    subprocess.run(
        [openssl, "req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=github.com",
         "-keyout", str(srv_key), "-out", str(srv_csr)],
        check=True, capture_output=True, text=True, timeout=60,
    )
    subprocess.run(
        [openssl, "x509", "-req", "-in", str(srv_csr), "-CA", str(ca_crt), "-CAkey", str(ca_key),
         "-CAcreateserial", "-out", str(srv_crt), "-days", "2", "-sha256", "-extfile", str(srv_ext)],
        check=True, capture_output=True, text=True, timeout=60,
    )
    der = ssl.PEM_cert_to_DER_cert(ca_crt.read_text(encoding="ascii"))
    thumbprint = hashlib.sha1(der).hexdigest()
    return ca_crt, srv_crt, srv_key, thumbprint


def expected_prefixes(version: str):
    return {
        "github.com": (
            "/iamcino/EasyKey/releases/latest/download/",
            f"/iamcino/EasyKey/releases/download/v{version}/",
        ),
        "gitlab.com": (
            "/cino-group/easykey/-/releases/permalink/latest/downloads/",
            f"/cino-group/easykey/-/releases/v{version}/downloads/",
        ),
    }


class _ThreadingHTTPSServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


class ReleaseServer:
    """Local HTTPS server answering github.com and gitlab.com updater paths."""

    def __init__(self, release_dir: Path, version: str, certfile: Path, keyfile: Path,
                 bind_host="127.0.0.1", port=443):
        self.release_dir = Path(release_dir)
        self.prefixes = expected_prefixes(version)
        self.corrupt: set[str] = set()
        self.requests: list[tuple[str, str, int]] = []
        self._lock = threading.Lock()

        owner = self

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def setup(self):
                self.request.settimeout(30)
                super().setup()

            def log_message(self, format, *args):
                pass

            def do_GET(self):
                host = self.headers.get("Host", "").split(":", 1)[0].lower()
                path = self.path.split("?", 1)[0]
                file_path = owner._resolve(host, path)
                if file_path is None:
                    owner._record(host, path, 404)
                    print(f"[https] 404 {host}{path}", flush=True)
                    body = b"not found\n"
                    self.send_response(404)
                    self.send_header("Content-Type", "text/plain")
                    self.send_header("Content-Length", str(len(body)))
                    self.send_header("Connection", "close")
                    self.end_headers()
                    self.wfile.write(body)
                    return

                data = bytearray(file_path.read_bytes())
                with owner._lock:
                    tamper = file_path.name in owner.corrupt
                if tamper and data:
                    data[len(data) // 2] ^= 1
                owner._record(host, path, 200)
                print(f"[https] 200 {host}{path}{' (corrupted 1 byte)' if tamper else ''}", flush=True)
                self.send_response(200)
                self.send_header("Content-Type", "application/json" if file_path.suffix == ".json" else "application/octet-stream")
                self.send_header("Content-Length", str(len(data)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(data)

        self._httpd = _ThreadingHTTPSServer((bind_host, port), Handler)
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(certfile=str(certfile), keyfile=str(keyfile))
        self._httpd.socket = ctx.wrap_socket(self._httpd.socket, server_side=True)
        self.port = self._httpd.server_address[1]
        self._thread = threading.Thread(target=self._httpd.serve_forever, daemon=True)

    def _resolve(self, host: str, path: str):
        for prefix in self.prefixes.get(host, ()):
            if path.startswith(prefix):
                name = path[len(prefix):]
                if not name or "/" in name or "\\" in name or name in (".", ".."):
                    return None
                candidate = self.release_dir / name
                if candidate.is_file() and candidate.resolve().parent == self.release_dir.resolve():
                    return candidate
        return None

    def _record(self, host: str, path: str, status: int):
        with self._lock:
            self.requests.append((host, path, status))

    def snapshot_requests(self):
        with self._lock:
            return list(self.requests)

    def clear_requests(self):
        with self._lock:
            self.requests.clear()

    def set_corrupt(self, names):
        with self._lock:
            self.corrupt = set(names)

    def start(self):
        self._thread.start()

    def stop(self):
        self._httpd.shutdown()
        self._httpd.server_close()
        self._thread.join(timeout=10)


@contextlib.contextmanager
def intercept_hosts_and_root(ca_crt: Path, ca_thumbprint: str):
    """Map github.com/gitlab.com to 127.0.0.1 and trust `ca_crt`; undo in finally."""
    original_hosts = HOSTS.read_bytes()
    cert_added = False
    try:
        addition = b"\r\n127.0.0.1 github.com # EasyKey CI test\r\n127.0.0.1 gitlab.com # EasyKey CI test\r\n"
        HOSTS.write_bytes(original_hosts + addition)
        subprocess.run(["certutil", "-addstore", "-f", "Root", str(ca_crt)], check=True, capture_output=True, text=True, timeout=60)
        cert_added = True
        subprocess.run(["ipconfig", "/flushdns"], capture_output=True, timeout=30)
        yield
    finally:
        try:
            HOSTS.write_bytes(original_hosts)
        except OSError as error:
            print(f"warning: failed to restore hosts file: {error}", flush=True)
        if cert_added:
            done = subprocess.run(["certutil", "-delstore", "Root", ca_thumbprint], capture_output=True, text=True, timeout=60)
            if done.returncode != 0:
                print(f"warning: failed to remove throwaway root {ca_thumbprint}: {done.stderr or done.stdout}", flush=True)
        subprocess.run(["ipconfig", "/flushdns"], capture_output=True, timeout=30)


def dump_update_logs(server=None):
    print("\n== update logs", flush=True)
    for label, path in (("user", DATA / "update.log"), ("machine", ROOT / "update.log")):
        if path.is_file():
            print(f"--- {label}: {path} ---", flush=True)
            print(path.read_text(encoding="utf-8", errors="replace"), flush=True)
        else:
            print(f"--- {label}: {path} (absent) ---", flush=True)
    if server is not None:
        print("--- https requests ---", flush=True)
        for host, path, status in server.snapshot_requests():
            print(f"  {status} {host}{path}", flush=True)


def expect_installed(version: str):
    folder = ROOT / version
    check(f"{version}: class points at this version", value(HKLM, SERVER) == str(folder / "easykey-tip.dll"), value(HKLM, SERVER))
    check(f"{version}: 32-bit apps get theirs", value(HKLM, SERVER32) == str(folder / "easykey-tip32.dll"), value(HKLM, SERVER32))
    check(f"{version}: uninstall entry", value(HKLM, UNINSTALL, "DisplayVersion") == version, value(HKLM, UNINSTALL, "DisplayVersion"))
    for language, profile in PROFILES.items():
        name = value(HKLM, rf"{CTF}\LanguageProfile\{profile}", "Description")
        check(f"{version}: Windows lists the {language} keyboard", name == "EasyKey", ascii(name))
    names = sorted(p.name for p in folder.iterdir()) if folder.is_dir() else []
    check(f"{version}: its files", names == ["EasyKey-Setup.exe", "EasyKey.exe", "easykey-tip.dll", "easykey-tip32.dll"], names)
    check(f"{version}: start menu entry", LINK.exists())


def main():
    if os.environ.get("GITHUB_ACTIONS", "").lower() != "true":
        sys.exit("refused: runs only on a CI runner (GITHUB_ACTIONS=true)")
    if sys.platform != "win32" or not ctypes.windll.shell32.IsUserAnAdmin():
        sys.exit("run elevated on Windows")
    if ROOT.exists() or key_exists(HKLM, UNINSTALL):
        sys.exit("EasyKey 2.0 is installed here; use a disposable machine")
    if len(sys.argv) != 3:
        sys.exit(f"usage: {sys.argv[0]} <old installer> <new release folder>")

    old_installer = Path(sys.argv[1]).resolve()
    release_dir = Path(sys.argv[2]).resolve()
    if not old_installer.is_file():
        sys.exit(f"old installer not found: {old_installer}")
    manifest_file = release_dir / MANIFEST_NAME
    if not manifest_file.is_file():
        sys.exit(f"{MANIFEST_NAME} not found in {release_dir}")

    manifest = json.loads(manifest_file.read_text(encoding="utf-8"))
    new_version = manifest["version"]
    new_installer_name = manifest["url"].rsplit("/", 1)[-1]
    if not (release_dir / new_installer_name).is_file():
        sys.exit(f"installer {new_installer_name} from manifest not found in {release_dir}")

    server = None
    try:
        print("== seed settings, shortcuts and dictionary", flush=True)
        with winreg.CreateKeyEx(HKCU, SETTINGS_KEY, 0, winreg.KEY_WRITE) as key:
            winreg.SetValueEx(key, "SettingsJson", 0, winreg.REG_SZ, json.dumps(SEED_SETTINGS, ensure_ascii=False))
        DATA.mkdir(parents=True, exist_ok=True)
        (DATA / "private-dictionary.tsv").write_text("easykeytest\n", encoding="utf-8")

        print(f"\n== install old version ({old_installer.name})", flush=True)
        code = run(old_installer, "--silent", timeout=180)
        check("old installer exit code 0", code == 0, code)
        old_version = value(HKLM, UNINSTALL, "DisplayVersion")
        check("old version recorded", bool(old_version) and old_version != new_version, (old_version, new_version))
        if not old_version:
            raise RuntimeError("old version did not register Uninstall entry")
        check("old shell started", wait_for(shell_running, 30))
        old_shell = str(ROOT / old_version / "EasyKey.exe")
        check("old shell path", wait_for(lambda: shell_paths() == [old_shell], 30), shell_paths())

        print("\n== enable automatic updates as the app does", flush=True)
        old_setup = ROOT / old_version / "EasyKey-Setup.exe"
        code = run(old_setup, "--machine-updates-on", user_sid(), timeout=60)
        check("update task registered", code == 0, code)
        task_xml = update_task_xml()
        check("update task points at old setup", str(old_setup) in task_xml, task_xml)

        with tempfile.TemporaryDirectory(prefix="ek-upd-tls-") as tmp:
            ca_crt, srv_crt, srv_key, ca_thumbprint = make_tls_files(Path(tmp))
            server = ReleaseServer(release_dir, new_version, srv_crt, srv_key, bind_host="127.0.0.1", port=443)
            server.start()
            try:
                with intercept_hosts_and_root(ca_crt, ca_thumbprint):
                    print(f"\n== wrong package is refused ({old_version} -> {new_version} with 1 byte changed)", flush=True)
                    server.set_corrupt({new_installer_name})
                    bad_code = run(old_setup, "--quiet-update", timeout=300)
                    check("corrupt package refused (exit 10)", bad_code == 10, bad_code)
                    check("old version still registered", value(HKLM, UNINSTALL, "DisplayVersion") == old_version, value(HKLM, UNINSTALL, "DisplayVersion"))
                    check("old shell still running", wait_for(lambda: shell_paths() == [old_shell], 15), shell_paths())
                    check("new version folder not created", not (ROOT / new_version).exists())
                    seen_hosts = {host for host, _, status in server.snapshot_requests() if status == 200}
                    check("both hosts were queried", seen_hosts >= set(UPDATE_HOSTS), seen_hosts)

                    print(f"\n== genuine update via old updater ({old_version} -> {new_version})", flush=True)
                    server.set_corrupt(set())
                    server.clear_requests()
                    ok_code = run(old_setup, "--quiet-update", timeout=300)
                    check("quiet update exit code 0", ok_code == 0, ok_code)
            finally:
                server.stop()

        new_shell = str(ROOT / new_version / "EasyKey.exe")
        check("new shell running", wait_for(lambda: shell_paths() == [new_shell], 30), shell_paths())
        check("run entry points at new version", wait_for(lambda: new_version in (value(HKCU, RUN, "EasyKey2") or ""), 30), value(HKCU, RUN, "EasyKey2"))
        expect_installed(new_version)

        check("old version folder gone", not (ROOT / old_version).exists())
        version_dirs = sorted(p.name for p in ROOT.iterdir() if p.is_dir() and p.name != "update")
        check("only new version folder remains", version_dirs == [new_version], version_dirs)
        if ASIDE.exists():
            pending = value(HKLM, r"SYSTEM\CurrentControlSet\Control\Session Manager", "PendingFileRenameOperations") or []
            parked = [str(p) for p in ASIDE.iterdir()]
            check("parked old files queued for delete at restart", all(any(p in entry for entry in pending) for p in parked), (parked, pending))

        new_setup = ROOT / new_version / "EasyKey-Setup.exe"
        new_task_xml = update_task_xml()
        check("update task still exists and points at new setup", str(new_setup) in new_task_xml, new_task_xml)

        # Let the new shell settle and verify seeded settings/shortcuts survived.
        time.sleep(2)
        raw_settings = value(HKCU, SETTINGS_KEY, "SettingsJson")
        parsed = json.loads(raw_settings) if raw_settings else {}
        check("settings survived (input_method)", parsed.get("input_method") == "vni", parsed.get("input_method"))
        check("settings survived (install_updates)", parsed.get("install_updates") is True, parsed.get("install_updates"))
        check("shortcuts survived", parsed.get("shortcuts") == SEED_SETTINGS["shortcuts"], parsed.get("shortcuts"))
        dict_path = DATA / "private-dictionary.tsv"
        check("private dictionary survived", dict_path.is_file() and dict_path.read_text(encoding="utf-8") == "easykeytest\n")

        if failures:
            dump_update_logs(server)
    except Exception:
        dump_update_logs(server)
        raise

    print(f"\n{len(failures)} failed" if failures else "\nall passed", flush=True)
    sys.exit(bool(failures))


if __name__ == "__main__":
    main()
