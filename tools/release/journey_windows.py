"""Windows session-2 adapter. UIA is used only to discover top-level HWNDs.

Actions and fixed 100% coordinates come from the captured template manifest.
The harness never substitutes file copies or registry deletion for UI upgrade/uninstall.
"""
import ctypes as C
from ctypes import wintypes as W
import json
import os
from pathlib import Path
import subprocess
import time
try:
    from .journey import sha256, trace_restart
    from .journey_types import JourneyFailure
    from . import journey_vision as vision
except ImportError:
    from journey import sha256, trace_restart
    from journey_types import JourneyFailure
    import journey_vision as vision

UI_LANGUAGE_ENGLISH_TEMPLATES = 2


def ensure_ui_language_pinned(read, write, expected=UI_LANGUAGE_ENGLISH_TEMPLATES):
    """Pin vUiLanguage to the value the tray templates assume.

    read() returns the current value (or None when unreadable); write(v)
    stores a new one. A mismatch is set and read back; when the value
    still is not the expected one, the pre-state cannot serve the
    English tray templates and fails as RIG_INVALID_TRAY_STATE naming
    vUiLanguage, instead of surfacing later as a false wrong_tray_label.
    Returns the pinned value.
    """
    current = read()
    if current != expected:
        write(expected)
        current = read()
    if current != expected:
        raise JourneyFailure(2, 'RIG_INVALID_TRAY_STATE',
                             details={'vUiLanguage': current, 'expected': expected})
    return current


class WindowsJourney:
    def __init__(self, args):
        self.args = args
        self.old_pid = None
        self.new_pid = None
        self.replay = None
        self.manifest = None
        self.templates = None
        self._settings_compact_height = {}
        self.tray_state = None
        self.trigger_menu_open = False
        self.updater_observed = False
        self.update_ui_observed = False
        self.update_prompt_observed = False
        self.update_prompt_confirmed = False
        self.update_prompt_hwnd = None
        self.update_prompt_class = None
        self.exe = Path(os.environ.get('LOCALAPPDATA', '')) / 'Programs' / 'EasyKey' / 'EasyKey.exe'
        self.from_exe = args.from_exe
        self.to_exe = args.to_exe
        if os.name == 'nt':
            self._ensure_win32()

    def _ensure_win32(self):
        if hasattr(self, 'kernel') and hasattr(self, 'user'):
            return
        self.user = C.WinDLL('user32', use_last_error=True)
        self.kernel = C.WinDLL('kernel32', use_last_error=True)
        self.user.OpenInputDesktop.argtypes = [W.DWORD, W.BOOL, W.DWORD]
        self.user.OpenInputDesktop.restype = W.HANDLE
        self.user.CloseDesktop.argtypes = [W.HANDLE]
        self.user.GetForegroundWindow.restype = W.HWND
        self.user.SetForegroundWindow.argtypes = [W.HWND]
        self.user.IsWindow.argtypes = [W.HWND]
        self.user.IsWindow.restype = W.BOOL
        self.user.IsWindowVisible.argtypes = [W.HWND]
        self.user.IsWindowVisible.restype = W.BOOL
        self.user.GetWindowThreadProcessId.argtypes = [W.HWND, C.POINTER(W.DWORD)]
        self.user.GetClassNameW.argtypes = [W.HWND, W.LPWSTR, C.c_int]
        self.user.GetClassNameW.restype = C.c_int
        self.user.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
        self.user.PostMessageW.restype = C.c_size_t
        self.user.AttachThreadInput.argtypes = [W.DWORD, W.DWORD, W.BOOL]
        self.user.AttachThreadInput.restype = W.BOOL
        self.user.ShowWindow.argtypes = [W.HWND, C.c_int]
        self.user.ShowWindow.restype = W.BOOL
        self.user.SetCursorPos.argtypes = [C.c_int, C.c_int]
        self.user.SetCursorPos.restype = W.BOOL
        self.user.GetSystemMetrics.argtypes = [C.c_int]
        self.user.GetSystemMetrics.restype = C.c_int
        self.user.SetProcessDPIAware.argtypes = []
        self.user.SetProcessDPIAware.restype = W.BOOL
        self.kernel.OpenProcess.argtypes = [W.DWORD, W.BOOL, W.DWORD]
        self.kernel.OpenProcess.restype = W.HANDLE
        self.kernel.CloseHandle.argtypes = [W.HANDLE]
        self.kernel.QueryFullProcessImageNameW.argtypes = [W.HANDLE, W.DWORD, W.LPWSTR, C.POINTER(W.DWORD)]
        self.kernel.CreateToolhelp32Snapshot.argtypes = [W.DWORD, W.DWORD]
        self.kernel.CreateToolhelp32Snapshot.restype = W.HANDLE
        self.kernel.GetCurrentProcessId.restype = W.DWORD
        self.kernel.GetCurrentThreadId.restype = W.DWORD
        self.kernel.WTSGetActiveConsoleSessionId.restype = W.DWORD
        self.kernel.ProcessIdToSessionId.argtypes = [W.DWORD, C.POINTER(W.DWORD)]
        self.kernel.ProcessIdToSessionId.restype = W.BOOL

    @staticmethod
    def _process_vanished(error):
        # ERROR_INVALID_PARAMETER (87): the pid exited between snapshot
        # enumeration and OpenProcess - the old EasyKey dying mid-restart is
        # exactly this. Any other error (access denied on a live elevated
        # process) stays a rig failure.
        return error == 87

    def snapshot(self):
        class Entry(C.Structure):
            _fields_ = [('dwSize', W.DWORD), ('cntUsage', W.DWORD), ('th32ProcessID', W.DWORD),
                        ('th32DefaultHeapID', C.c_size_t), ('th32ModuleID', W.DWORD),
                        ('cntThreads', W.DWORD), ('th32ParentProcessID', W.DWORD),
                        ('pcPriClassBase', W.LONG), ('dwFlags', W.DWORD), ('szExeFile', W.WCHAR * 260)]
        self.kernel.Process32FirstW.argtypes = [W.HANDLE, C.POINTER(Entry)]
        self.kernel.Process32NextW.argtypes = [W.HANDLE, C.POINTER(Entry)]
        snap = self.kernel.CreateToolhelp32Snapshot(2, 0)
        if snap in (None, C.c_void_p(-1).value):
            raise JourneyFailure(2, 'RIG_PROCESS_SNAPSHOT_FAILED')
        result = []
        try:
            entry = Entry()
            entry.dwSize = C.sizeof(entry)
            more = self.kernel.Process32FirstW(snap, C.byref(entry))
            while more:
                if entry.szExeFile.casefold() in ('easykey.exe', 'easykeyupdater.exe'):
                    handle = self.kernel.OpenProcess(0x1000, False, entry.th32ProcessID)
                    if not handle:
                        if self._process_vanished(C.get_last_error()):
                            more = self.kernel.Process32NextW(snap, C.byref(entry))
                            continue
                        raise JourneyFailure(2, 'RIG_PROCESS_QUERY_DENIED')
                    try:
                        length = W.DWORD(32768)
                        path = C.create_unicode_buffer(length.value)
                        if self.kernel.QueryFullProcessImageNameW(handle, 0, path, C.byref(length)):
                            result.append((entry.th32ProcessID, path.value))
                            if entry.szExeFile.casefold() == 'easykeyupdater.exe':
                                self.updater_observed = True
                                self.update_ui_observed = True
                        # else: the process exited between the snapshot and the
                        # query (the old EasyKey dying mid-restart is exactly
                        # this); skip it - the next snapshot re-observes the set.
                    finally:
                        self.kernel.CloseHandle(handle)
                more = self.kernel.Process32NextW(snap, C.byref(entry))
        finally:
            self.kernel.CloseHandle(snap)
        return result

    def shot(self, directory, name):
        path = directory / name
        try:
            frame = vision.capture()
            vision.save_frame(frame, path)
        except Exception as exc:
            raise JourneyFailure(2, 'RIG_CAPTURE_FAILED', details={'error':str(exc)}) from exc
        black, stats = vision.check_black_frame(frame)
        if black:
            raise JourneyFailure(2, 'RIG_NO_INPUT_DESKTOP', details=stats)
        return path, frame

    def preflight(self, directory):
        if os.name != 'nt':
            raise JourneyFailure(2, 'RIG_NO_INPUT_DESKTOP')
        # Save an actual capture even when the desktop/session checks fail.
        path = directory / '01-preflight.png'
        capture_error = None
        try:
            frame = vision.capture()
            vision.save_frame(frame, path)
        except Exception as exc:
            capture_error = str(exc)
            # Diagnostic placeholder, explicitly identified in the event details.
            # A disconnected desktop cannot supply pixels; never call this a capture.
            from PIL import Image
            Image.new('RGB', (1280, 800), 'black').save(path)
        session = W.DWORD()
        self.kernel.ProcessIdToSessionId(self.kernel.GetCurrentProcessId(), C.byref(session))
        console = self.kernel.WTSGetActiveConsoleSessionId()
        desktop = self.user.OpenInputDesktop(0, False, 0x0001 | 0x0100)
        desktop_name = C.create_unicode_buffer(256)
        needed = W.DWORD()
        is_default = False
        if desktop:
            try:
                self.user.GetUserObjectInformationW.argtypes = [W.HANDLE, C.c_int, W.LPVOID, W.DWORD, C.POINTER(W.DWORD)]
                if self.user.GetUserObjectInformationW(desktop, 2, desktop_name, C.sizeof(desktop_name), C.byref(needed)):
                    is_default = desktop_name.value.casefold() == 'default'
            finally:
                self.user.CloseDesktop(desktop)
        if console != session.value or not desktop or not is_default:
            raise JourneyFailure(2, 'RIG_NO_INPUT_DESKTOP', details={
                'process_session':session.value,'console_session':console,'desktop':desktop_name.value,
                'capture_error':capture_error,
                'screenshot_kind':'capture-unavailable-placeholder' if capture_error else 'desktop-capture'})
        if capture_error:
            raise JourneyFailure(2, 'RIG_CAPTURE_FAILED', details={'error':capture_error})
        black, stats = vision.check_black_frame(frame)
        if black:
            raise JourneyFailure(2, 'RIG_NO_INPUT_DESKTOP', details=stats)
        self.user.SetProcessDPIAware()
        self.user.GetDpiForSystem.restype = W.UINT
        geometry = [self.user.GetSystemMetrics(0), self.user.GetSystemMetrics(1), self.user.GetDpiForSystem()]
        if geometry != [1280, 800, 96]:
            raise JourneyFailure(2, 'RIG_GEOMETRY', details={'actual':geometry,'expected':[1280,800,96]})
        return {'screenshot':path, 'assertion':{'kind':'rig','expected':[console,1280,800,96],
                'actual':[session.value,*geometry], 'score':1}}

    def _uia_window_matches(self, pid=None, class_name=None):
        try:
            import comtypes.client
            comtypes.client.GetModule('UIAutomationCore.dll')
            from comtypes.gen.UIAutomationClient import CUIAutomation, IUIAutomation
            automation = comtypes.client.CreateObject(CUIAutomation, interface=IUIAutomation)
            children = automation.GetRootElement().FindAll(2, automation.CreateTrueCondition())
            matches = []
            for i in range(children.Length):
                child = children.GetElement(i)
                try:
                    if (pid is None or child.CurrentProcessId == pid) and (class_name is None or child.CurrentClassName == class_name):
                        matches.append(child.CurrentNativeWindowHandle)
                except Exception:
                    continue
            if len(matches) == 1:
                return matches[0]
            return None
        except Exception:
            return None

    def _win32_window_matches(self, pid=None, class_name=None):
        matches = []
        try:
            EnumWindowsProc = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
            def callback(hwnd, lparam):
                try:
                    buf = C.create_unicode_buffer(256)
                    self.user.GetClassNameW(hwnd, buf, 256)
                    cn = buf.value
                    if class_name is not None and cn != class_name:
                        return True
                    proc_id = W.DWORD()
                    self.user.GetWindowThreadProcessId(hwnd, C.byref(proc_id))
                    if pid is not None and proc_id.value != pid:
                        return True
                    matches.append(hwnd)
                except Exception:
                    pass
                return True
            self.user.EnumWindows(EnumWindowsProc(callback), 0)
        except Exception:
            return None
        if len(matches) == 1:
            return matches[0]
        return None

    # Aliases for resolver methods (tests may use either name).
    _resolve_uia = _uia_window_matches
    _resolve_win32 = _win32_window_matches
    _uia_resolve = _uia_window_matches
    _win32_resolve = _win32_window_matches
    _find_window_uia = _uia_window_matches
    _find_window_win32 = _win32_window_matches
    uia_top_window = _uia_window_matches
    win32_top_window = _win32_window_matches

    def top_window(self, *, pid=None, class_name=None, timeout=10):
        # UIA first, then Win32 fallback. Exactly-one semantics fail closed.
        deadline = time.monotonic() + timeout
        resolver = 'uia'
        while time.monotonic() < deadline:
            hwnd = self._uia_window_matches(pid=pid, class_name=class_name)
            if hwnd is not None:
                return hwnd
            hwnd = self._win32_window_matches(pid=pid, class_name=class_name)
            if hwnd is not None:
                return hwnd
            time.sleep(.25)
        raise JourneyFailure(2, 'RIG_WINDOW_NOT_FOUND', transient=True,
                             details={'pid': pid, 'class_name': class_name,
                                      'resolver': 'uia+win32'})

    def _load_advapi(self):
        if not hasattr(self, 'advapi'):
            self.advapi = C.WinDLL('advapi32', use_last_error=True)
            self.advapi.OpenProcessToken.argtypes = [W.HANDLE, W.DWORD, C.POINTER(W.HANDLE)]
            self.advapi.OpenProcessToken.restype = W.BOOL
            self.advapi.GetTokenInformation.argtypes = [W.HANDLE, W.DWORD, W.LPVOID, W.DWORD, C.POINTER(W.DWORD)]
            self.advapi.GetTokenInformation.restype = W.BOOL
            self.advapi.GetSidSubAuthorityCount.argtypes = [C.c_void_p]
            self.advapi.GetSidSubAuthorityCount.restype = C.POINTER(C.c_ubyte)
            self.advapi.GetSidSubAuthority.argtypes = [C.c_void_p, W.DWORD]
            self.advapi.GetSidSubAuthority.restype = C.POINTER(W.DWORD)
        return self.advapi

    def integrity_level(self, pid=None):
        if os.name != 'nt':
            return 'unknown'
        advapi = self._load_advapi()
        if pid is None:
            pid = self.kernel.GetCurrentProcessId()
        handle = self.kernel.OpenProcess(0x1000, False, pid)
        if not handle:
            return 'unknown'
        try:
            token = W.HANDLE()
            if not advapi.OpenProcessToken(handle, 0x0008, C.byref(token)):
                return 'unknown'
            try:
                size = W.DWORD(0)
                advapi.GetTokenInformation(token, 25, None, 0, C.byref(size))
                if size.value == 0:
                    return 'unknown'
                buf = C.create_string_buffer(size.value)
                if not advapi.GetTokenInformation(token, 25, buf, size.value, C.byref(size)):
                    return 'unknown'
                sid = C.cast(buf, C.POINTER(C.c_void_p))[0]
                count_ptr = advapi.GetSidSubAuthorityCount(sid)
                if not count_ptr:
                    return 'unknown'
                count = count_ptr[0]
                if count == 0:
                    return 'unknown'
                sub_ptr = advapi.GetSidSubAuthority(sid, count - 1)
                if not sub_ptr:
                    return 'unknown'
                rid = sub_ptr[0]
                if rid >= 0x4000:
                    return 'system'
                if rid >= 0x3000:
                    return 'high'
                if rid >= 0x2000:
                    return 'medium'
                return 'low'
            finally:
                self.kernel.CloseHandle(token)
        finally:
            self.kernel.CloseHandle(handle)

    def check_integrity(self, pid=None):
        if pid is None:
            pid = self.old_pid or self.new_pid
        driver_level = self.integrity_level(None)
        process_level = self.integrity_level(pid)
        rank = {'low': 0, 'medium': 1, 'high': 2, 'system': 3, 'unknown': -1}
        details = {'driver': driver_level, 'easykey': process_level,
                   'driver_integrity': driver_level, 'process_integrity': process_level,
                   'driver_level': driver_level, 'process_level': process_level}
        if rank.get(driver_level, -1) < rank.get(process_level, -1):
            raise JourneyFailure(2, 'RIG_INTEGRITY_MISMATCH', details=details)
        return True

    # Aliases
    token_integrity = integrity_level
    process_integrity = integrity_level
    get_integrity_level = integrity_level
    integrity_guard = check_integrity
    verify_integrity = check_integrity

    def foreground(self, hwnd):
        current = self.kernel.GetCurrentThreadId()
        target = self.user.GetWindowThreadProcessId(hwnd, None)
        attached = current != target and self.user.AttachThreadInput(current, target, True)
        try:
            self.user.ShowWindow(hwnd, 9)
            self.user.SetForegroundWindow(hwnd)
        finally:
            if attached:
                self.user.AttachThreadInput(current, target, False)
        time.sleep(.25)
        if self.user.GetForegroundWindow() != hwnd:
            raise JourneyFailure(2, 'RIG_FOCUS_LOST', transient=True)

    def click(self, x, y, button='left'):
        if not (0 <= x < 1280 and 0 <= y < 800):
            raise JourneyFailure(2, 'RIG_INVALID_COORDINATE')
        self.user.SetCursorPos(x, y)
        down, up = (0x0008, 0x0010) if button == 'right' else (0x0002, 0x0004)
        self.user.mouse_event(down, 0, 0, 0, 0)
        self.user.mouse_event(up, 0, 0, 0, 0)
        time.sleep(.4)

    def _const(self, value):
        if isinstance(value, int):
            return value
        mapping = {
            'WM_TRAYMESSAGE': 0x0401,
            'WM_RBUTTONDOWN': 0x0204,
            'WM_RBUTTONUP': 0x0205,
            'WM_LBUTTONDOWN': 0x0201,
            'WM_LBUTTONUP': 0x0202,
            'TRAY_ICON_UID': 100,
        }
        return mapping.get(str(value).upper().strip(), 0)

    def send_key(self, key):
        vk_map = {'down': 0x28, 'up': 0x26, 'left': 0x25, 'right': 0x27,
                  'enter': 0x0D, 'return': 0x0D, 'escape': 0x1B, 'esc': 0x1B,
                  'tab': 0x09, 'space': 0x20}
        keys = key if isinstance(key, (list, tuple)) else [key]
        for item in keys:
            if isinstance(item, str) and ' ' in item:
                parts = item.split()
                if len(parts) == 2 and parts[1].isdigit():
                    for _ in range(int(parts[1])):
                        self.send_key(parts[0])
                    continue
            vk = vk_map.get(str(item).lower().strip())
            if vk is None:
                try:
                    vk = int(item)
                except (TypeError, ValueError):
                    raise JourneyFailure(2, 'RIG_INVALID_KEY', details={'key': item})
            self.user.keybd_event(vk, 0, 0, 0)
            time.sleep(.05)
            self.user.keybd_event(vk, 0, 2, 0)
            time.sleep(.1)

    def tray_menu_open(self, timeout=2):
        deadline = time.monotonic() + timeout
        pid = self.old_pid or self.new_pid
        while time.monotonic() < deadline:
            try:
                import comtypes.client
                comtypes.client.GetModule('UIAutomationCore.dll')
                from comtypes.gen.UIAutomationClient import CUIAutomation, IUIAutomation
                automation = comtypes.client.CreateObject(CUIAutomation, interface=IUIAutomation)
                root = automation.GetRootElement()
                children = root.FindAll(2, automation.CreateTrueCondition())
                for i in range(children.Length):
                    child = children.GetElement(i)
                    try:
                        if pid is not None and child.CurrentProcessId != pid:
                            continue
                        if child.CurrentClassName == '#32768':
                            return True
                    except Exception:
                        continue
            except Exception:
                return False
            time.sleep(.25)
        return False

    def _fluent_handles(self, pid=None, class_name='EasyKeyFluentWindow'):
        # Every top-level window of the given class owned by pid. Unlike
        # top_window this does not require exactly one: a startup notice (for
        # example "What's new") can coexist with the update prompt.
        handles = []
        try:
            EnumProc = C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
            def callback(hwnd, lparam):
                try:
                    buf = C.create_unicode_buffer(256)
                    self.user.GetClassNameW(hwnd, buf, 256)
                    if class_name is not None and buf.value != class_name:
                        return True
                    proc_id = W.DWORD()
                    self.user.GetWindowThreadProcessId(hwnd, C.byref(proc_id))
                    if pid is not None and proc_id.value != pid:
                        return True
                    handles.append(hwnd)
                except Exception:
                    pass
                return True
            self.user.EnumWindows(EnumProc(callback), 0)
        except Exception:
            return []
        return handles

    def dismiss_fluent_notices(self, pid=None):
        # Close startup notices (the "What's new" MessageWindow) so later
        # window_class steps resolve the dialog they mean. WM_CLOSE reaches the
        # dialog's own close path without depending on focus.
        pid = pid if pid is not None else (self.new_pid or self.old_pid)
        if pid is None:
            return
        handles = self._fluent_handles(pid=pid)
        for hwnd in handles:
            if hwnd == self.update_prompt_hwnd:
                continue
            try:
                self.user.PostMessageW(hwnd, 0x0010, 0, 0)
            except Exception:
                pass
        deadline = time.monotonic() + 3
        while self._fluent_handles(pid=pid) and time.monotonic() < deadline:
            time.sleep(.1)

    def update_prompt_open(self):
        # Live probe for the recorded update prompt. The prompt is a custom-drawn
        # EasyKeyFluentWindow owned by the old EasyKey process; it closes as soon
        # as the main (Update) button is accepted, so a live handle means the
        # confirmation never landed and the trigger is incomplete.
        hwnd = self.update_prompt_hwnd
        if not hwnd:
            return False
        try:
            if not self.user.IsWindow(hwnd) or not self.user.IsWindowVisible(hwnd):
                return False
            proc_id = W.DWORD()
            self.user.GetWindowThreadProcessId(hwnd, C.byref(proc_id))
            if self.old_pid is not None and proc_id.value != self.old_pid:
                return False
            buf = C.create_unicode_buffer(256)
            self.user.GetClassNameW(hwnd, buf, 256)
            return self.update_prompt_class is None or buf.value == self.update_prompt_class
        except Exception:
            return False

    def confirm_update(self, directory, existing=()):
        # Wait for the real "EasyKey X is available - Update now?" prompt and
        # accept its main button. The dialog's layout focuses its first (accent)
        # button, Update, and Enter activates the focused control (MessageWindow
        # layout: "Enter answers with the main button"). A window-targeted Enter
        # is chosen over the shot-verified screen coordinate (Update at 673,409)
        # because the dialog is placed with CW_USEDEFAULT, so its absolute origin
        # is not guaranteed across runs even at the asserted 1280x800/96 DPI;
        # Enter follows the dialog's own focused main button instead.
        #
        # existing holds FluentWindow handles seen before the trigger (a startup
        # notice can already be open); the prompt is the new handle, so the
        # confirmation still targets it when a notice coexists.
        spec = (self.manifest or {}).get('upgrade_confirm') or {}
        class_name = spec.get('window_class', 'EasyKeyFluentWindow')
        timeout = float(spec.get('timeout', 25))
        key = spec.get('key', 'enter')
        wait = float(spec.get('wait', 1))
        before = set(existing or ())
        deadline = time.monotonic() + timeout
        hwnd = None
        while time.monotonic() < deadline:
            if self.old_pid is None:
                break
            new = [h for h in self._fluent_handles(pid=self.old_pid, class_name=class_name)
                   if h not in before]
            if new:
                hwnd = new[-1]
                break
            time.sleep(.25)
        if hwnd is None:
            self.shot(directory, 'action-upgrade-confirm.png')
            raise JourneyFailure(2, 'update_prompt_not_found',
                                 details={'window_class': class_name,
                                          'timeout': timeout,
                                          'old_pid': self.old_pid,
                                          'already_open': len(before)})
        self.update_prompt_hwnd = hwnd
        self.update_prompt_class = class_name
        self.update_prompt_observed = True
        self.foreground(hwnd)
        self.send_key(key)
        self.update_prompt_confirmed = True
        time.sleep(min(wait, 10))
        self.shot(directory, 'action-upgrade-confirm.png')

    def _compact_heights(self):
        # Lazily created: several rig test harnesses construct the
        # journey without __init__, so the attribute may not exist.
        heights = getattr(self, '_settings_compact_height', None)
        if heights is None:
            heights = self._settings_compact_height = {}
        return heights

    def _settings_height(self, hwnd):
        rect = W.RECT()
        self.user.GetWindowRect(hwnd, C.byref(rect))
        return rect.bottom - rect.top

    def settings_expander_expanded(self, hwnd):
        # Since the 1.2.7 restore the expander state is session-only:
        # the product writes nothing to the registry, so the rig reads
        # the state from the window itself. Opening the expander adds
        # seven group headers of content, which grows the fitted
        # window well past the compact height the rig recorded for
        # this window before its first expander click.
        baseline = self._compact_heights().get(hwnd)
        if baseline is None:
            return False
        return self._settings_height(hwnd) > baseline + 100

    def pin_ui_language(self):
        import winreg
        def read():
            try:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r'Software\EasyKey') as key:
                    value, _ = winreg.QueryValueEx(key, 'vUiLanguage')
                return int(value)
            except OSError:
                return None
        def write(value):
            with winreg.CreateKey(winreg.HKEY_CURRENT_USER, r'Software\EasyKey') as key:
                winreg.SetValueEx(key, 'vUiLanguage', 0, winreg.REG_DWORD, value)
        return ensure_ui_language_pinned(read, write)

    def open_advanced_expander(self, hwnd, pid):
        # Restored 1.2.7 form: Settings opens compact on every launch
        # and the seven groups are not rendered until the full-width
        # Advanced expander row under the Input method segment is
        # clicked. The row is located by template match inside the
        # Settings window rect (the remove-button pattern), never by
        # fixed coordinates; the English template is guaranteed by the
        # pre-state vUiLanguage pin. Idempotent: a window the rig has
        # already expanded (height past its recorded compact baseline)
        # is left alone - a second click would close the expander.
        if hwnd not in self._compact_heights():
            self._compact_heights()[hwnd] = self._settings_height(hwnd)
        if self.settings_expander_expanded(hwnd):
            return
        template = (self.templates or {}).get('advanced-row.png')
        if template is None:
            raise JourneyFailure(2, 'RIG_ADVANCED_ROW_NOT_FOUND', details={'reason': 'template missing'})
        rect = W.RECT()
        self.user.GetWindowRect(hwnd, C.byref(rect))
        roi = [rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top]
        center, score = vision.find_template_center(vision.capture(), template, roi)
        if score < vision.MATCH_THRESHOLD:
            raise JourneyFailure(2, 'RIG_ADVANCED_ROW_NOT_FOUND', details={'score': score})
        if not self._dismiss_occluder_at(center[0], center[1], pid):
            raise JourneyFailure(2, 'RIG_CLICK_OCCLUDED', details={'point': list(center)})
        self.click(*center)
        time.sleep(.8)
        if not self.settings_expander_expanded(hwnd):
            raise JourneyFailure(2, 'RIG_ADVANCED_NOT_OPENED')


    def _point_root_pid(self, x, y):
        hwnd = self.user.WindowFromPoint(W.POINT(x, y))
        if not hwnd:
            return None, None
        root = self.user.GetAncestor(hwnd, 2) or hwnd
        proc_id = W.DWORD()
        self.user.GetWindowThreadProcessId(root, C.byref(proc_id))
        return root, proc_id.value

    def _dismiss_occluder_at(self, x, y, owner_pid):
        # A foreign topmost window (for example a third-party updater popup)
        # can swallow wheel and click input aimed at Settings. Dismiss the
        # occluder with escalating steps and re-check after each; input goes
        # only to a point whose root window belongs to the app under test.
        # Some dialogs ignore WM_CLOSE (the IDM update prompt does), so Esc
        # and a UIA Cancel/Close button click follow before giving up.
        for step in range(4):
            root, proc_id = self._point_root_pid(x, y)
            if proc_id == owner_pid:
                return True
            if not root:
                return False
            if step == 0:
                self.user.PostMessageW(root, 0x0010, 0, 0)
            elif step == 1:
                try:
                    self.foreground(root)
                except JourneyFailure:
                    pass
                self.send_key('escape')
            elif step == 2:
                center = self._uia_button_center(root, ('Cancel', 'Close', 'No', 'Later'))
                if center is not None:
                    self.click(*center)
                else:
                    self.user.PostMessageW(root, 0x0010, 0, 0)
            else:
                self.user.PostMessageW(root, 0x0010, 0, 0)
            time.sleep(.6)
        _, proc_id = self._point_root_pid(x, y)
        return proc_id == owner_pid

    def _uia_button_center(self, hwnd, names):
        import comtypes.client
        comtypes.client.GetModule('UIAutomationCore.dll')
        from comtypes.gen.UIAutomationClient import CUIAutomation, IUIAutomation
        automation = comtypes.client.CreateObject(CUIAutomation, interface=IUIAutomation)
        element = automation.ElementFromHandle(hwnd)
        condition = automation.CreatePropertyCondition(30003, 50000)
        buttons = element.FindAll(4, condition)
        wanted = {name.strip().lower() for name in names}
        for index in range(buttons.Length):
            button = buttons.GetElement(index)
            try:
                name = (button.CurrentName or '').strip().lower()
                if name not in wanted or not button.CurrentIsEnabled or button.CurrentIsOffscreen:
                    continue
                rect = button.CurrentBoundingRectangle
                return ((rect.left + rect.right) // 2, (rect.top + rect.bottom) // 2)
            except Exception:
                continue
        return None

    def _settings_hwnd(self, pid):
        return self.top_window(pid=pid, class_name='EasyKeySettingsWindow', timeout=10)

    def _scroll_settings(self, hwnd, pid, ticks):
        rect = W.RECT()
        self.user.GetWindowRect(hwnd, C.byref(rect))
        x = (rect.left + rect.right) // 2
        candidates = [((rect.top + rect.bottom) // 2), rect.bottom - 90, rect.top + 140]
        y = None
        for candidate in candidates:
            if self._dismiss_occluder_at(x, candidate, pid):
                y = candidate
                break
        if y is None:
            raise JourneyFailure(2, 'RIG_CLICK_OCCLUDED', details={'point':[x, candidates[0]]})
        self.user.SetCursorPos(x, y)
        for _ in range(ticks):
            self.user.mouse_event(0x0800, 0, 0, -120, 0)
            time.sleep(.03)
        time.sleep(.5)

    def _scroll_settings_bottom(self, hwnd, pid):
        self._scroll_settings(hwnd, pid, 20)

    def find_remove_button(self, hwnd, pid):
        # The Remove button sits deep in the System group; with all
        # seven groups open the list is far taller than the window, and
        # one blind scroll-to-bottom left the button below the fold on
        # the 1.3.3 FULL journey (best score 0.6618, journey checkpoint
        # 20261209T164419-578508). Scroll in steps and re-match after
        # every step; only a full match is returned for clicking - a
        # partial match is never clicked. Budget exhausted: the same
        # named rig-failure, with the best score and scroll count.
        template = (self.templates or {}).get('remove-button.png')
        if template is None:
            raise JourneyFailure(2, 'RIG_REMOVE_BUTTON_NOT_FOUND', details={'reason': 'template missing'})
        best = 0.0
        budget = 8
        for attempt in range(budget + 1):
            rect = W.RECT()
            self.user.GetWindowRect(hwnd, C.byref(rect))
            roi = [rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top]
            center, score = vision.find_template_center(vision.capture(), template, roi)
            best = max(best, score)
            if score >= vision.MATCH_THRESHOLD:
                return center
            if attempt < budget:
                self._scroll_settings(hwnd, pid, 6)
                time.sleep(.4)
        raise JourneyFailure(2, 'RIG_REMOVE_BUTTON_NOT_FOUND', details={'score': best, 'scrolls': budget})

    def _system_header_point(self, hwnd):
        # The System group is the seventh and last group header under
        # the Advanced expander. From the expander row's center, the
        # System header's center sits 266 px lower: the expander row
        # (38) plus the six group headers above System (6 x 38),
        # center to center, at the rig's 100% scale. Scrolling shifts
        # the row and the header by the same amount, so the screen
        # offset is constant; the row is re-matched after the expander
        # opens, so any window move or scroll the open caused is
        # already inside the matched center. (This replaces the fixed
        # (640, 626) click the placement-era rig used; the point is
        # re-measured at the restore CP2 rig proof.)
        rect = W.RECT()
        self.user.GetWindowRect(hwnd, C.byref(rect))
        roi = [rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top]
        template = (self.templates or {}).get('advanced-row.png')
        if template is None:
            raise JourneyFailure(2, 'RIG_ADVANCED_ROW_NOT_FOUND', details={'reason': 'template missing'})
        center, score = vision.find_template_center(vision.capture(), template, roi)
        if score < vision.MATCH_THRESHOLD:
            raise JourneyFailure(2, 'RIG_ADVANCED_ROW_NOT_FOUND', details={'score': score})
        return ((rect.left + rect.right) // 2, center[1] + 266)

    def remove_account(self, directory):
        # 1.3.0 flattened Settings (R6/R7): "Remove EasyKey from Windows" moved
        # into the foldable System group (id 7). Scroll the list to its bottom,
        # open System only when it is folded, then accept the Remove dialog and
        # the post-uninstall notice. Both MessageWindows focus their main button
        # (Remove/OK), so Enter accepts each; the loop stops when the app exits.
        # The Remove button is located by template match, never fixed
        # coordinates: the 1.3.2 expand-all layout moved it, and a fixed
        # click that misses must fail as rig-failure, not as a product
        # uninstall defect.
        pid = self.new_pid or self.old_pid
        hwnd = self._settings_hwnd(pid)
        self.foreground(hwnd)
        self.open_advanced_expander(hwnd, pid)
        # Accordion semantics: the System group starts closed (the
        # expander always reopens with every group closed), so click
        # its header once, at the point derived from the expander
        # row's fresh match. The scroll-search for the Remove button
        # below is the fail-closed verification that it opened.
        point = self._system_header_point(hwnd)
        if not self._dismiss_occluder_at(point[0], point[1], pid):
            raise JourneyFailure(2, 'RIG_CLICK_OCCLUDED', details={'point': list(point)})
        self.click(*point)
        time.sleep(.8)
        self._scroll_settings_bottom(hwnd, pid)
        self.shot(directory, 'action-uninstall-settings.png')
        # The Slint Settings surface exposes no UIA descendants beyond window
        # chrome (probed 2026-12-09), so the Remove button is located by
        # template match inside the Settings window rect - by scroll
        # search, not one blind scroll (see find_remove_button).
        center = self.find_remove_button(hwnd, pid)
        if not self._dismiss_occluder_at(center[0], center[1], pid):
            raise JourneyFailure(2, 'RIG_CLICK_OCCLUDED', details={'point':list(center)})
        self.click(*center)
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            if not any(proc == pid for proc, _ in self.snapshot()):
                break
            handles = self._fluent_handles(pid=pid)
            if handles:
                try:
                    self.foreground(handles[-1])
                    self.send_key('enter')
                except JourneyFailure:
                    pass
                time.sleep(.5)
            else:
                time.sleep(.3)
        self.shot(directory, 'action-uninstall-done.png')

    def actions(self, name, directory):
        actions = self.manifest.get('actions', {}).get(name)
        if not actions:
            raise JourneyFailure(2, 'RIG_MISSING_ACTION', details={'action':name})
        allowed_action_keys = {'window_class', 'post_message', 'wparam', 'lparam',
                               'verify_menu', 'menu', 'tray_menu', 'keys', 'key',
                               'click', 'cursor', 'wheel', 'button', 'wait'}
        for action in actions:
            if not isinstance(action, dict):
                raise JourneyFailure(2, 'RIG_INVALID_ACTION', details={'action': action})
            unknown = set(action) - allowed_action_keys
            if unknown:
                raise JourneyFailure(2, 'RIG_UNKNOWN_ACTION',
                                     details={'keys': sorted(unknown), 'action': action})
            if 'window_class' in action:
                self.foreground(self.top_window(pid=self.new_pid or self.old_pid,
                                                class_name=action['window_class']))
            if 'post_message' in action:
                # Prefer the restarted process once restart-detection has run;
                # only the upgrade-trigger (new_pid still None) targets the old one.
                hwnd = self.top_window(pid=self.new_pid or self.old_pid,
                                      class_name='EasyKeyVietnameseInputMethod')
                self.user.PostMessageW(hwnd, self._const(action['post_message']),
                                       self._const(action.get('wparam', 0)),
                                       self._const(action.get('lparam', 0)))
            if 'verify_menu' in action or 'menu' in action or 'tray_menu' in action:
                if not self.tray_menu_open(timeout=min(float(action.get('wait', 1)), 10)):
                    self.shot(directory, 'action-' + name + '.png')
                    raise JourneyFailure(2, 'RIG_TRAY_MENU_NOT_OPEN',
                                         details={'action': action})
            if 'keys' in action:
                self.send_key(action['keys'])
            if 'key' in action:
                self.send_key(action['key'])
            if 'cursor' in action:
                cursor = action['cursor']
                if (not isinstance(cursor, (list, tuple)) or len(cursor) != 2):
                    raise JourneyFailure(2, 'RIG_INVALID_ACTION', details={'action': action})
                self.user.SetCursorPos(int(cursor[0]), int(cursor[1]))
            if 'click' in action:
                self.click(*action['click'], button=action.get('button','left'))
            if 'wheel' in action:
                try:
                    delta = int(action['wheel'])
                except (TypeError, ValueError):
                    raise JourneyFailure(2, 'RIG_INVALID_ACTION', details={'action': action})
                self.user.mouse_event(0x0800, 0, 0, delta, 0)
            time.sleep(min(float(action.get('wait', .25)), 10))
            self.shot(directory, 'action-' + name + '.png')

    def registry(self):
        import winreg
        result = {}
        for key_name in [r'Software\EasyKey', r'Software\Microsoft\Windows\CurrentVersion\Run']:
            values = {}
            try:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key_name) as key:
                    i = 0
                    while True:
                        try:
                            name, value, kind = winreg.EnumValue(key, i)
                            i += 1
                            if key_name.endswith('EasyKey') or name == 'EasyKey':
                                values[name] = value.hex() if isinstance(value, bytes) else value
                        except OSError:
                            break
                result[key_name] = values
            except FileNotFoundError:
                result[key_name] = None
        return result

    def run_step(self, step, directory):
        try:
            return self._run_step(step, directory)
        except JourneyFailure:
            raise
        except Exception as exc:
            raise JourneyFailure(2, 'RIG_ADAPTER_ERROR', details={'error':str(exc)}) from exc

    def _run_step(self, step, directory):
        if step == 'rig-preflight':
            return self.preflight(directory)
        if step == 'pre-state-capture':
            self.manifest, self.templates = vision.load_templates(self.args.templates)
            if self.snapshot():
                raise JourneyFailure(2, 'RIG_NOT_CLEAN', details={'reason':'EasyKey already running'})
            if not self.exe.is_file():
                raise JourneyFailure(2, 'RIG_FROM_EXE_MISSING', details={'expected_path':str(self.exe)})
            if not self.from_exe or not self.from_exe.is_file() or sha256(self.exe) != sha256(self.from_exe):
                raise JourneyFailure(2, 'RIG_FROM_BUILD_UNVERIFIED')
            self.pin_ui_language()
            registry = self.registry()
            settings = registry.get(r'Software\EasyKey') or {}
            language, mixed, input_type = (settings.get(key) for key in ('vLanguage', 'vMixedEnglish', 'vInputType'))
            if language not in (0, 1) or mixed not in (0, 1) or input_type not in (0, 1, 2):
                raise JourneyFailure(2, 'RIG_INVALID_TRAY_STATE')
            self.tray_state = ('english' if not language else 'mixed' if mixed else 'vietnamese',
                               ('telex', 'vni', 'simple-telex')[input_type])
            (directory / 'pre-state.json').write_bytes(json.dumps(registry, indent=2).encode('utf-8'))
            subprocess.Popen([str(self.exe)])
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                processes = [(pid,path) for pid,path in self.snapshot() if Path(path) == self.exe]
                if len(processes) == 1:
                    self.old_pid = processes[0][0]
                    break
                time.sleep(.25)
            if not self.old_pid:
                raise JourneyFailure(1, 'old_pid_absent')
            shot, _ = self.shot(directory, '02-pre-state.png')
            return {'old_pid':self.old_pid,'pid':self.old_pid,'exe_sha256':sha256(self.exe), 'screenshot':shot,
                    'assertion':{'kind':'from-build','expected':sha256(self.from_exe),'actual':sha256(self.exe),'score':1}}
        if step == 'upgrade-trigger':
            if self.to_exe and sha256(self.to_exe).lower() != self.args.expected_sha256.lower():
                raise JourneyFailure(2, 'RIG_TO_BUILD_MISMATCH')
            if self.old_pid is not None:
                self.check_integrity(self.old_pid)
            # A startup "What's new" notice holds the foreground and would block
            # the tray-window trigger; close it first, then treat any FluentWindow
            # opened afterwards as the update prompt.
            self.dismiss_fluent_notices(pid=self.old_pid)
            before = self._fluent_handles(pid=self.old_pid)
            self.actions('upgrade-trigger', directory)
            self.trigger_menu_open = True
            self.confirm_update(directory, existing=before)
            return {'pid':self.old_pid}
        if step == 'restart-detection':
            data = trace_restart(self.old_pid, self.exe, self.args.expected_sha256, self.snapshot,
                                 trigger_menu_open=self.trigger_menu_open,
                                 updater_observed=self.updater_observed,
                                 update_ui_observed=self.update_ui_observed,
                                 update_prompt_open=self.update_prompt_open,
                                 update_prompt_observed=self.update_prompt_observed,
                                 update_prompt_confirmed=self.update_prompt_confirmed,
                                 update_prompt_class=self.update_prompt_class)
            self.new_pid = data['new_pid']
            data['assertion'] = {'kind':'restart','expected':self.args.expected_sha256,
                                 'actual':data['exe_sha256'],'score':1,'old_pid':self.old_pid,'new_pid':self.new_pid}
            return data
        if step == 'tray-label-checks':
            self.dismiss_fluent_notices()
            time.sleep(1)
            self.actions('open-tray', directory)
            shot, frame = self.shot(directory, '03-tray-menu.png')
            results = {}
            if self.tray_state is None:
                raise JourneyFailure(2, 'RIG_INVALID_TRAY_STATE')
            expected = vision.expected_checkmarks(*self.tray_state)
            for surface, names in [('top-level', ('tray-vietnamese.png', 'tray-mixed.png')),
                                   ('input-method-submenu', ('tray-telex.png',))]:
                if surface == 'input-method-submenu':
                    self.actions('open-input-method', directory)
                    _, frame = self.shot(directory, '03-tray-input-method.png')
                for name in names:
                    entry = self.manifest['templates'][name]
                    rivals = [self.templates[r] for r in entry['rivals']]
                    result = vision.verify_label(frame, self.templates[name], rivals, entry['roi'])
                    result['checkmark'] = vision.verify_checkmark(frame, entry['checkmark_roi'], expected[name], dy=result.get('dy', 0))
                    results[name] = result
                    if not result['passed']:
                        raise JourneyFailure(1, 'wrong_tray_label', details={'label':name, **result})
                    if not result['checkmark']['passed']:
                        raise JourneyFailure(1, 'wrong_tray_checkmark', details={'label':name, **result})
            self.actions('select-vietnamese-telex', directory)
            return {'pid':self.new_pid,'screenshot':shot,
                    'assertion':{'kind':'tray-labels','expected':{'typing_mode':self.tray_state[0],
                                 'input_type':self.tray_state[1], 'checkmarks':expected}, 'actual':results,
                                 'score':min(r['score'] for r in results.values())}}
        if step == 'typing-check':
            self.dismiss_fluent_notices()
            if not self.args.hook_replay.is_file():
                raise JourneyFailure(2, 'RIG_HOOK_REPLAY_MISSING')
            text_path = directory / 'hook-replay-text.txt'
            env = dict(os.environ, EASYKEY_RIG_TEXT_PATH=str(text_path.resolve()))
            self.replay = subprocess.Popen([str(self.args.hook_replay.resolve())], env=env)
            hwnd = self.top_window(pid=self.replay.pid, class_name='EasyKeyT3Rig')
            self.foreground(hwnd)
            deadline = time.monotonic() + 20
            while not text_path.exists() and time.monotonic() < deadline:
                if self.user.GetForegroundWindow() != hwnd:
                    raise JourneyFailure(2, 'RIG_FOCUS_LOST', transient=True)
                time.sleep(.1)
            shot, _ = self.shot(directory, '04-hook-replay.png')
            if not text_path.exists():
                raise JourneyFailure(1, 'composed_text_absent')
            actual = text_path.read_bytes().decode('utf-8')
            expected = 'tiếng việt nam '
            if actual != expected:
                raise JourneyFailure(1, 'composed_text_mismatch', details={'expected':expected,'actual':actual})
            self.user.PostMessageW(hwnd, 0x0010, 0, 0)
            self.replay.wait(timeout=5)
            self.replay = None
            return {'screenshot':shot,'assertion':{'kind':'text','expected':expected,'actual':actual,'score':1}}
        if step == 'uninstall-check':
            self.dismiss_fluent_notices()
            self.actions('uninstall', directory)
            self.remove_account(directory)
            deadline = time.monotonic() + 10
            while self.snapshot() and time.monotonic() < deadline:
                time.sleep(.25)
            registry = self.registry()
            (directory / 'post-uninstall.json').write_bytes(json.dumps(registry, indent=2).encode('utf-8'))
            leftovers = {'processes':self.snapshot(),'settings':registry[r'Software\EasyKey'],
                         'run':(registry[r'Software\Microsoft\Windows\CurrentVersion\Run'] or {}).get('EasyKey')}
            if leftovers['processes'] or leftovers['settings'] is not None or leftovers['run'] is not None:
                raise JourneyFailure(1, 'uninstall_leftovers', details=leftovers)
            shot, _ = self.shot(directory, '05-uninstall.png')
            return {'screenshot':shot,'assertion':{'kind':'uninstall','expected':'absent','actual':leftovers,'score':1}}
        raise ValueError(step)

    def reset(self):
        # Reset only harness-owned state. Never kill an unrelated EasyKey process.
        if self.replay and self.replay.poll() is None:
            self.replay.terminate()
            self.replay.wait(timeout=5)
            self.replay = None
        if self.old_pid or self.new_pid:
            raise JourneyFailure(2, 'RIG_RESET_REQUIRED', details={'old_pid':self.old_pid,'new_pid':self.new_pid})
