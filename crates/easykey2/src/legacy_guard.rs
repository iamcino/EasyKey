//! Legacy guard.
//!
//! R-ARCH-4: 2.0 refuses to compose while a Legacy process runs, known by
//! the name of its program. Detection is read-only (architecture.md section
//! 5): the guard never starts, stops or writes Legacy state. When it fires,
//! both paths go pass-through, and the tray, Settings and a notice say so.
//!
//! The verdict itself is platform-independent and fully tested here; only
//! the list of running programs comes from Windows.
//!
//! Clean-room: written from `docs/architecture.md` sections 5 and 7,
//! `docs/requirements.md` R-ARCH-4 and the observed Legacy names. 1.x source was not opened.

/// Display name shown by the tray and Settings while the guard holds.
pub const LEGACY_RUNNING_NOTICE: &str = "EasyKey Legacy is running";

pub use easykey_install::legacy::is_legacy_image;

/// Result of one Legacy detection sweep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LegacyDetection {
    pub running: bool,
}

impl LegacyDetection {
    /// Tray/Settings notice while the guard holds, or `None` when
    /// input may compose.
    pub fn notice(&self) -> Option<&'static str> {
        self.running.then_some(LEGACY_RUNNING_NOTICE)
    }
}

/// Pure verdict over the running process images. That Legacy starts with
/// Windows does not count: the person may have quit it.
pub fn legacy_running(image_paths: &[&str]) -> LegacyDetection {
    LegacyDetection {
        running: image_paths.iter().any(|path| is_legacy_image(path)),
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
/// the OS resolved it, else the bare Toolhelp file name.
pub fn process_image(full_path: Option<String>, exe_file: String) -> String {
    match full_path {
        Some(path) if !path.trim().is_empty() => path,
        _ => exe_file,
    }
}

#[cfg(windows)]
mod platform {
    use super::*;

    pub fn detect_legacy_running() -> LegacyDetection {
        detect_keyboards().0
    }

    /// Legacy, and any other Vietnamese keyboard, in one sweep.
    pub fn detect_keyboards() -> (LegacyDetection, Option<&'static str>) {
        let processes = running_processes();
        let images: Vec<&str> = processes.iter().map(|(_, image)| image.as_str()).collect();
        (legacy_running(&images), other_keyboard(&images))
    }

    /// Call `then` once, on a thread of its own, when every Legacy that runs
    /// now has ended, or at once if none does. False where Windows lets none
    /// be waited for, as with one that runs as administrator: then it is never
    /// called.
    pub fn when_legacy_ends(then: impl FnOnce() + Send + 'static) -> bool {
        let legacy = running_processes()
            .into_iter()
            .filter(|(_, image)| is_legacy_image(image));
        when_ended(legacy.map(|(pid, _)| pid), then)
    }

    pub(super) fn when_ended(
        pids: impl Iterator<Item = u32>,
        then: impl FnOnce() + Send + 'static,
    ) -> bool {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
        };
        let mut refused = false;
        let open = |pid| {
            let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            // With any other error it has ended already.
            refused |= handle.is_null() && unsafe { GetLastError() } == ERROR_ACCESS_DENIED;
            // SAFETY: a handle that was just opened and that nobody else has.
            (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
        };
        let running: Vec<OwnedHandle> = pids.filter_map(open).collect();
        if running.is_empty() && refused {
            return false;
        }
        let wait = move || {
            for process in &running {
                unsafe { WaitForSingleObject(process.as_raw_handle(), INFINITE) };
            }
            then();
        };
        std::thread::Builder::new().spawn(wait).is_ok()
    }

    /// Every process of this sign-in with its image path, or its bare file
    /// name when it keeps its path to itself.
    fn running_processes() -> Vec<(u32, String)> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
        let session_of = |pid: u32| {
            let mut session = 0;
            (unsafe { ProcessIdToSessionId(pid, &mut session) } != 0).then_some(session)
        };
        let ours = session_of(std::process::id());
        let mut processes = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return processes;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot, &mut entry) != 0 {
                loop {
                    // Someone else signed in to this computer types for
                    // themselves, and hides where their programs are.
                    if session_of(entry.th32ProcessID) != ours {
                        if Process32NextW(snapshot, &mut entry) == 0 {
                            break;
                        }
                        continue;
                    }
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_file = String::from_utf16_lossy(&entry.szExeFile[..len]);
                    let image = process_image(full_image_path(entry.th32ProcessID), exe_file);
                    processes.push((entry.th32ProcessID, image));
                    if Process32NextW(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
        }
        processes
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
}

#[cfg(windows)]
pub use platform::{detect_keyboards, detect_legacy_running, when_legacy_ends};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_is_known_in_any_folder() {
        for path in [
            r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe",
            "C:/Users/SOMEONE/AppData/Local/Programs/EasyKey/EASYKEY.EXE",
            r"\\?\D:\Tools\EasyKey.exe",
            r"C:\Users\someone\Downloads\EasyKey (1).exe",
            r"C:\Users\someone\Downloads\EasyKey-1.6.4.exe",
            r"D:\Tools\EasyKey Legacy.exe",
            r"C:\Users\someone\Downloads\EasyKey-Legacy.exe",
            r"C:\Users\someone\Downloads\EasyKey-Legacy (1).exe",
            "EasyKey-Legacy.exe",
            // Not the folders that our installer makes.
            r"C:\Program Files\EasyKey\EasyKey.exe",
            r"D:\EasyKey\1.6.4\EasyKey.exe",
            r"D:\Backup\2.0\EasyKey.exe",
            // A process that keeps its path to itself.
            "EasyKey.exe",
        ] {
            assert!(is_legacy_image(path), "must match: {path}");
            let detection = legacy_running(&[r"C:\Windows\explorer.exe", path]);
            assert_eq!(detection.notice(), Some(LEGACY_RUNNING_NOTICE));
        }
    }

    #[test]
    fn our_own_and_other_programs_are_not_legacy() {
        for path in [
            r"C:\Program Files\EasyKey\2.0.0\EasyKey.exe",
            r"C:\Program Files\EasyKey\2.0.0\easykey-tip.dll",
            r"C:\Program Files\EasyKey\2.0.0\EasyKey-Setup.exe",
            r"C:\Users\someone\Downloads\EasyKey-Setup-2.0.0.exe",
            r"\\?\D:\Programs\EasyKey\2.10.0-beta.1\EasyKey.exe",
            r"C:\Tools\MyEasyKey.exe",
            r"C:\Tools\EasyKeyboard.exe",
            r"C:\Tools\EasyKey\notes.exe",
            "",
        ] {
            assert!(!is_legacy_image(path), "must not match: {path}");
        }
        assert_eq!(legacy_running(&[r"C:\Windows\explorer.exe"]).notice(), None);
    }

    #[test]
    fn a_process_without_a_path_goes_by_its_name() {
        assert_eq!(process_image(None, "EasyKey.exe".into()), "EasyKey.exe");
        assert_eq!(process_image(Some(String::new()), "x.exe".into()), "x.exe");
        let path = r"D:\Tools\EasyKey.exe";
        assert_eq!(process_image(Some(path.into()), "x.exe".into()), path);
    }

    #[test]
    fn other_keyboards_are_known_by_program_name() {
        let running = [r"C:\Windows\explorer.exe", r"D:\Tools\UniKeyNT.exe"];
        assert_eq!(other_keyboard(&running), Some("UniKey"));
        assert_eq!(other_keyboard(&["EVKey64.exe"]), Some("EVKey"));
        let ours = [
            r"C:\Program Files\EasyKey\2.0.0\EasyKey.exe",
            "keyboard.exe",
        ];
        assert_eq!(other_keyboard(&ours), None);
    }

    #[test]
    fn run_value_is_read_as_a_command_line() {
        use easykey_install::legacy::run_value_points_to_legacy;
        assert!(run_value_points_to_legacy(
            r"C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe"
        ));
        assert!(run_value_points_to_legacy(
            r"D:\My Tools\EasyKey.exe --tray"
        ));
        assert!(run_value_points_to_legacy(
            r#""C:\Users\someone\AppData\Local\Programs\EasyKey\EasyKey.exe" --tray"#
        ));
        assert!(run_value_points_to_legacy(
            r#""D:\My Tools\EasyKey-Legacy.exe" --tray"#
        ));
        assert!(!run_value_points_to_legacy(
            r"C:\Program Files\EasyKey\2.0.0\EasyKey.exe"
        ));
        assert!(!run_value_points_to_legacy(""));
    }

    /// With a program that is no keyboard: EasyKey may run on this PC.
    #[cfg(windows)]
    #[test]
    fn the_end_of_a_program_is_told_at_once() {
        use super::platform::when_ended;
        use std::time::Duration;
        let mut program = std::process::Command::new("ping")
            .args(["-t", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let (sender, ended) = std::sync::mpsc::channel();
        let tell = move || sender.send(()).unwrap();
        assert!(when_ended([program.id()].into_iter(), tell));
        assert!(ended.recv_timeout(Duration::from_millis(200)).is_err());
        program.kill().unwrap();
        ended.recv_timeout(Duration::from_secs(5)).unwrap();
        program.wait().unwrap();
        // It ended between the look for it and the wait.
        let (sender, ended) = std::sync::mpsc::channel();
        assert!(when_ended(std::iter::empty(), move || {
            sender.send(()).unwrap()
        }));
        ended.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}
