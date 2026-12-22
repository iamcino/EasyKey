//! Legacy guard.
//!
//! R-ARCH-4: 2.0 refuses to compose while a Legacy process runs,
//! detected by observable Run value and image path. Detection is
//! read-only (architecture.md section 5): the guard never starts,
//! stops or writes Legacy state. When the guard fires, both paths go
//! pass-through and the tray shows "EasyKey Legacy is running".
//!
//! The verdict itself is platform-independent and fully tested here.
//! Process enumeration and the registry read are the only Windows
//! calls, isolated in `detect_legacy_running` so tests pin the
//! matching rules without touching the machine.
//!
//! Clean-room: written from `docs/architecture.md` sections 5 and 7,
//! `docs/requirements.md` R-ARCH-4 and the observed Legacy names. 1.x source was not opened.

/// Display name shown by the tray and Settings while the guard holds.
pub const LEGACY_RUNNING_NOTICE: &str = "EasyKey Legacy is running";

pub use easykey_install::legacy::{
    is_legacy_image, normalize_image_path, run_value_points_to_legacy, LEGACY_PROGRAMS_SUFFIX,
};

/// Legacy autostart value name under `HKCU\Software\Microsoft\...`.
pub const LEGACY_RUN_VALUE_NAME: &str = "EasyKey";

/// Result of one Legacy detection sweep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyDetection {
    /// True when a Legacy process runs by either signal.
    pub running: bool,
    /// A process image matched the Legacy install dir.
    pub process_matched: bool,
    /// The Run value points at the Legacy install dir.
    pub run_value_points_to_legacy: bool,
}

impl LegacyDetection {
    pub fn clear() -> Self {
        LegacyDetection {
            running: false,
            process_matched: false,
            run_value_points_to_legacy: false,
        }
    }

    /// Tray/Settings notice while the guard holds, or `None` when
    /// input may compose.
    pub fn notice(&self) -> Option<&'static str> {
        self.running.then_some(LEGACY_RUNNING_NOTICE)
    }
}

/// Pure verdict over observable evidence: running process images plus
/// whether the `HKCU\...\Run\EasyKey` value points at the Legacy
/// install dir. Either signal alone fires the guard (fail safe:
/// composing alongside Legacy double-composes).
pub fn legacy_running(image_paths: &[&str], run_value_points_to_legacy: bool) -> LegacyDetection {
    let process_matched = image_paths.iter().any(|path| is_legacy_image(path));
    LegacyDetection {
        running: process_matched || run_value_points_to_legacy,
        process_matched,
        run_value_points_to_legacy,
    }
}

/// Other Vietnamese keyboards, by the names of their programs. Two of them
/// at once type every mark twice.
const OTHER_KEYBOARDS: [(&str, &str); 10] = [
    ("unikeynt.exe", "UniKey"),
    ("unikey.exe", "UniKey"),
    ("evkey.exe", "EVKey"),
    ("evkey32.exe", "EVKey"),
    ("evkey64.exe", "EVKey"),
    ("openkey.exe", "OpenKey"),
    ("openkey64.exe", "OpenKey"),
    ("gotiengviet.exe", "GoTiengViet"),
    ("vietkey.exe", "Vietkey"),
    ("vknt.exe", "Vietkey"),
];

/// The first other Vietnamese keyboard among the running programs.
pub fn other_keyboard(image_paths: &[&str]) -> Option<&'static str> {
    image_paths.iter().find_map(|path| {
        let name = path.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
        OTHER_KEYBOARDS
            .iter()
            .find(|(program, _)| *program == name)
            .map(|(_, shown)| *shown)
    })
}

/// Image string used for matching one process: the full path when
/// the OS resolved it, else the bare Toolhelp file name (which never
/// matches [`is_legacy_image`] by design: no install dir to check).
pub fn process_image(full_path: Option<String>, exe_file: String) -> String {
    match full_path {
        Some(path) if !path.trim().is_empty() => path,
        _ => exe_file,
    }
}

#[cfg(windows)]
mod platform {
    use super::*;

    /// Read-only sweep of the two architecture.md section 5 signals:
    /// a process whose image is under
    /// `%LOCALAPPDATA%\Programs\EasyKey\`, or an `HKCU\...\Run\EasyKey`
    /// value pointing there. Never writes.
    pub fn detect_legacy_running() -> LegacyDetection {
        detect_keyboards().0
    }

    /// Legacy, and any other Vietnamese keyboard, in one sweep.
    pub fn detect_keyboards() -> (LegacyDetection, Option<&'static str>) {
        let images = running_process_images();
        let images: Vec<&str> = images.iter().map(String::as_str).collect();
        (
            legacy_running(&images, legacy_run_value_points_to_legacy()),
            other_keyboard(&images),
        )
    }

    /// Full image path of every running process. Toolhelp's
    /// `szExeFile` holds only the bare file name ("EasyKey.exe"),
    /// which can never satisfy the install-dir match in
    /// [`is_legacy_image`], so each pid is
    /// opened with `PROCESS_QUERY_LIMITED_INFORMATION` and resolved via
    /// `QueryFullProcessImageNameW`. A process that refuses the query
    /// keeps its bare name (it cannot match, which is the old behavior).
    fn running_process_images() -> Vec<String> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        let mut images = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return images;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot, &mut entry) != 0 {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_file = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    images.push(process_image(
                        full_image_path(entry.th32ProcessID),
                        exe_file,
                    ));
                    if Process32NextW(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
        }
        images
    }

    fn full_image_path(pid: u32) -> Option<String> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        if pid == 0 {
            return None;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buffer = vec![0u16; 1024];
            let mut size = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                buffer.as_mut_ptr(),
                &mut size,
            ) != 0;
            CloseHandle(handle);
            ok.then(|| String::from_utf16_lossy(&buffer[..size as usize]))
        }
    }

    fn legacy_run_value_points_to_legacy() -> bool {
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
        };
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let name: Vec<u16> = "EasyKey\0".encode_utf16().collect();
        let mut key = std::ptr::null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut key) != 0 {
                return false;
            }
            let mut kind = 0u32;
            let mut bytes = 0u32;
            // Size query first; the value holds a command line.
            if RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut bytes,
            ) != 0
                || kind != REG_SZ
                || bytes == 0
                || bytes > 32 * 1024
            {
                RegCloseKey(key);
                return false;
            }
            let units = (bytes as usize).div_ceil(2);
            let mut buffer = vec![0u16; units];
            let ok = RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                buffer.as_mut_ptr() as *mut u8,
                &mut bytes,
            ) == 0;
            RegCloseKey(key);
            if !ok {
                return false;
            }
            let value = String::from_utf16_lossy(&buffer);
            run_value_points_to_legacy(value.trim_end_matches('\0'))
        }
    }

    #[allow(dead_code)]
    pub fn platform_probe_present() -> bool {
        // Linked to keep the Windows sweep compiled on every build;
        // the live call site wires in with the shell startup work.
        true
    }
}

#[cfg(windows)]
pub use platform::{detect_keyboards, detect_legacy_running};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_image_under_programs_easykey_matches() {
        assert!(is_legacy_image(
            r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe"
        ));
    }

    #[test]
    fn legacy_image_matching_ignores_case_slashes_and_device_prefix() {
        assert!(is_legacy_image(
            "C:/Users/SOMEONE/AppData/Local/Programs/EasyKey/EasyKey.exe"
        ));
        assert!(is_legacy_image(
            r"\\?\C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe"
        ));
    }

    #[test]
    fn easykey2_images_never_match() {
        // The guard must never silence 2.0 itself: the 2.0 image,
        // the versioned install dir and the per-user data dir all
        // fall through.
        for path in [
            r"C:\Program Files\EasyKey2\2.0.0\easykey2.exe",
            r"C:\Program Files\EasyKey2\2.0.0\easykey2-tip.dll",
            r"C:\Users\someone\AppData\Local\Programs\EasyKey2\easykey2.exe",
            r"C:\Users\someone\AppData\Local\EasyKey2\easykey2.exe",
        ] {
            assert!(!is_legacy_image(path), "must not match: {path}");
        }
    }

    #[test]
    fn lookalike_names_do_not_match() {
        for path in [
            r"C:\Tools\MyEasyKey\EasyKey.exe",
            r"C:\Users\someone\AppData\Local\Programs\EasyKeyLegacy\EasyKey.exe",
            r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey2.exe",
            "EasyKey.exe",
        ] {
            assert!(!is_legacy_image(path), "must not match: {path}");
        }
    }

    #[test]
    fn either_signal_fires_the_guard() {
        let by_process = legacy_running(
            &[r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe"],
            false,
        );
        assert!(by_process.running);
        assert!(by_process.process_matched);
        assert_eq!(by_process.notice(), Some(LEGACY_RUNNING_NOTICE));

        let by_run = legacy_running(&[r"C:\Windows\explorer.exe"], true);
        assert!(by_run.running);
        assert!(!by_run.process_matched);
        assert!(by_run.run_value_points_to_legacy);
    }

    #[test]
    fn clear_machine_composes() {
        let detection = legacy_running(&[r"C:\Windows\explorer.exe"], false);
        assert!(!detection.running);
        assert_eq!(detection.notice(), None);
        assert_eq!(detection, LegacyDetection::clear());
    }

    #[test]
    fn process_sweep_matches_on_full_path_not_bare_exe_name() {
        // Toolhelp szExeFile is "EasyKey.exe" only, so
        // the guard never fired while Legacy ran. The sweep must feed
        // the resolved full path into the matcher.
        let legacy = r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe";
        let bare_only = legacy_running(&["EasyKey.exe"], false);
        assert!(!bare_only.running, "bare name alone cannot prove Legacy");
        let image = process_image(Some(legacy.to_string()), "EasyKey.exe".to_string());
        let resolved = legacy_running(&[image.as_str()], false);
        assert!(resolved.running);
        assert!(resolved.process_matched);
        assert_eq!(resolved.notice(), Some(LEGACY_RUNNING_NOTICE));
        assert_eq!(process_image(None, "EasyKey.exe".into()), "EasyKey.exe");
        assert_eq!(process_image(Some(String::new()), "x.exe".into()), "x.exe");
    }

    #[test]
    fn other_keyboards_are_known_by_program_name() {
        let running = [r"C:\Windows\explorer.exe", r"D:\Tools\UniKeyNT.exe"];
        assert_eq!(other_keyboard(&running), Some("UniKey"));
        assert_eq!(other_keyboard(&["EVKey64.exe"]), Some("EVKey"));
        let ours = [
            r"C:\Program Files\EasyKey2\2.0.0\easykey2.exe",
            "keyboard.exe",
        ];
        assert_eq!(other_keyboard(&ours), None);
    }

    #[test]
    fn run_value_fires_only_for_legacy_targets() {
        assert!(run_value_points_to_legacy(
            r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe"
        ));
        assert!(run_value_points_to_legacy(
            r#""C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe" --tray"#
        ));
        assert!(!run_value_points_to_legacy(
            r"C:\Program Files\EasyKey2\2.0.0\easykey2.exe"
        ));
        assert!(!run_value_points_to_legacy(""));
    }
}
