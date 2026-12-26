//! Stage-one window process: the shell owns settings, the window owns pixels.
//! The two anonymous pipes contain bounded JSON lines; no public IPC endpoint.

use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, BufWriter, Write};

const PROTOCOL: u32 = 2;
const MAX_LINE: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct VersionNotice {
    version: String,
    size: String,
    notes: Vec<String>,
    problem: String,
}

// This is the complete state of the first page, not the user's Settings.
// In particular, no shortcut text, private words or per-app paths cross it.
macro_rules! home_state {
    ($($name:ident: $ty:ty),+ $(,)?) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        struct HomeState { $( $name: $ty, )+ }
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        struct HomePatch { $( #[serde(skip_serializing_if = "Option::is_none")] $name: Option<$ty>, )+ }
        impl HomeState {
            fn changes(&self, old: &Self) -> HomePatch {
                HomePatch { $( $name: (self.$name != old.$name).then(|| self.$name.clone()), )+ }
            }
            fn apply_patch(&mut self, patch: HomePatch) {
                $( if let Some(value) = patch.$name { self.$name = value; } )+
            }
        }
        impl HomePatch {
            fn is_empty(&self) -> bool { true $(&& self.$name.is_none())+ }
        }
    };
}
home_state! {
    mode: i32,
    input_method: i32,
    encoding: i32,
    only_two_modes: bool,
    shortcut_count: String,
    paused_note: String,
    switch_keys: Vec<String>,
    english: bool,
    dark: bool,
    material: i32,
    sounds: bool,
    app_version: String,
    new_version: VersionNotice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Which {
    Mode,
    InputMethod,
    Encoding,
}
impl Which {
    fn key(self) -> &'static str {
        match self {
            Self::Mode => "mode",
            Self::InputMethod => "input_method",
            Self::Encoding => "encoding",
        }
    }
    fn from_key(key: &str) -> Option<Self> {
        match key {
            "mode" => Some(Self::Mode),
            "input_method" => Some(Self::InputMethod),
            "encoding" => Some(Self::Encoding),
            _ => None,
        }
    }
    fn accepts(self, value: i32) -> bool {
        (0..=2).contains(&value)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ToWindow {
    Hello { version: u32, parent: u32, serial: u64, state: HomeState, show: bool, at: Option<(i32, i32)> },
    Patch { changed: HomePatch },
    Show { serial: u64, at: Option<(i32, i32)> },
    Quit,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ToShell {
    Shown { serial: u64 },
    Hidden { serial: u64 },
    Choose { which: Which, value: i32 },
}

enum Frame<T> {
    Packet(T),
    Invalid(usize),
    End,
}

/// Drain oversized lines without ever allocating more than MAX_LINE bytes.
/// A partial line at EOF is not a packet. Never log payload or parse messages.
fn receive<T: serde::de::DeserializeOwned>(reader: &mut impl BufRead) -> io::Result<Frame<T>> {
    let mut bytes = Vec::new();
    let mut length = 0usize;
    loop {
        let part = reader.fill_buf()?;
        if part.is_empty() {
            return Ok(if length == 0 { Frame::End } else { Frame::Invalid(length) });
        }
        let end = part.iter().position(|b| *b == b'\n');
        let n = end.map_or(part.len(), |i| i + 1);
        length = length.saturating_add(n);
        if length <= MAX_LINE {
            bytes.extend_from_slice(&part[..n]);
        }
        reader.consume(n);
        if end.is_some() {
            return Ok(if length > MAX_LINE {
                Frame::Invalid(length)
            } else {
                serde_json::from_slice(&bytes).map_or(Frame::Invalid(length), Frame::Packet)
            });
        }
    }
}

fn send<T: Serialize>(writer: &mut impl Write, packet: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(packet).map_err(|_| io::Error::other("window packet encoding"))?;
    if bytes.len() >= MAX_LINE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "window packet too long"));
    }
    writer.write_all(&bytes)?;
    writer.write_all(b"\n")?;
    writer.flush()
}

#[cfg(windows)]
mod win {
    use super::*;
    use easykey2::{Lang, SettingsWindow, Theme};
    use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};
    use std::cell::{Cell, RefCell};
    use std::os::windows::io::AsRawHandle;
    use std::process::{Child, Command, Stdio};
        use std::sync::mpsc::{self, SyncSender};
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_PIPE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject,
        JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW,
        PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    const KEEP: Duration = Duration::from_secs(30);
    const QUEUE: usize = 16;
    thread_local! {
        static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
        static CHILD_STATE: RefCell<Option<HomeState>> = const { RefCell::new(None) };
        static CHILD_SERIAL: Cell<u64> = const { Cell::new(0) };
    }

    impl HomeState {
        fn read(ui: &SettingsWindow) -> Self {
            let news = ui.get_new_version();
            Self {
                mode: ui.get_mode(),
                input_method: ui.get_input_method(),
                encoding: ui.get_encoding(),
                only_two_modes: ui.get_only_two_modes(),
                shortcut_count: ui.get_shortcut_count().to_string(),
                paused_note: ui.get_paused_note().to_string(),
                switch_keys: ui.get_switch_keys().iter().map(|s| s.to_string()).collect(),
                english: ui.global::<Lang>().get_english(),
                dark: ui.global::<Theme>().get_dark(),
                material: ui.get_material(),
                sounds: ui.get_sounds(),
                app_version: ui.get_app_version().to_string(),
                new_version: VersionNotice {
                    version: news.version.to_string(), size: news.size.to_string(),
                    notes: news.notes.iter().map(|s| s.to_string()).collect(),
                    problem: news.problem.to_string(),
                },
            }
        }

        fn show(&self, ui: &SettingsWindow) {
            // Use the same palette and material code; never load a settings store.
            let mut look = easykey2::settings::Settings::default();
            look.ui_language = if self.english { easykey2::settings::UiLanguage::English } else { easykey2::settings::UiLanguage::Vietnamese };
            look.color_mode = if self.dark { easykey2::settings::ColorMode::Dark } else { easykey2::settings::ColorMode::Light };
            look.sounds = self.sounds;
            easykey2::look::choose(&mut look, self.material);
            easykey2::apply_theme_to_component(ui, &look);
            ui.set_mode(self.mode);
            ui.set_input_method(self.input_method);
            ui.set_encoding(self.encoding);
            ui.set_only_two_modes(self.only_two_modes);
            ui.set_shortcut_count(self.shortcut_count.as_str().into());
            ui.set_paused_note(self.paused_note.as_str().into());
            ui.set_switch_keys(slint::ModelRc::new(VecModel::from(self.switch_keys.iter().map(|s| SharedString::from(s.as_str())).collect::<Vec<_>>())));
            ui.set_app_version(self.app_version.as_str().into());
            ui.set_new_version(easykey2::NewVersion {
                version: self.new_version.version.as_str().into(),
                size: self.new_version.size.as_str().into(),
                notes: slint::ModelRc::new(VecModel::from(self.new_version.notes.iter().map(|s| SharedString::from(s.as_str())).collect::<Vec<_>>())),
                problem: self.new_version.problem.as_str().into(),
            });
            ui.set_material(self.material);
            ui.set_sounds(self.sounds);
            easykey2::look::show_desktop(ui, ui.get_frame().smooth);
        }
    }

    struct Job(HANDLE);
    impl Job {
        fn new() -> io::Result<Self> {
            // SAFETY: unnamed, non-inheritable job; zeroed configuration is valid.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() { return Err(io::Error::last_os_error()); }
                let job = Self(handle);
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(handle, JobObjectExtendedLimitInformation,
                    (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of_val(&limits) as u32) == 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(job)
            }
        }
        fn assign(&self, child: &Child) -> io::Result<()> {
            if unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle().cast()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
    impl Drop for Job {
        fn drop(&mut self) { unsafe { CloseHandle(self.0); } }
    }

    struct WindowProcess {
        pid: u32,
        _job: Job,
        sender: SyncSender<ToWindow>,
        last: HomeState,
        cpu: bool,
    }
    struct Host {
        ui: slint::Weak<SettingsWindow>,
        process: Option<WindowProcess>,
        wanted: bool,
        prewarm_only: bool,
        snapshot_pending: bool,
        keep: Timer,
        location: Option<(i32, i32)>,
        serial: u64,
    }

    pub(crate) fn install(ui: &SettingsWindow) {
        HOST.with(|slot| *slot.borrow_mut() = Some(Host {
            ui: ui.as_weak(), process: None, wanted: false, prewarm_only: false,
            snapshot_pending: false, keep: Timer::default(), location: None, serial: 0,
        }));
    }
    pub(crate) fn enabled() -> bool { HOST.with(|slot| slot.borrow().is_some()) }
    pub(crate) fn shutdown() {
        HOST.with(|slot| {
            if let Some(mut host) = slot.borrow_mut().take() { host.release(); }
        });
    }

    fn with_host(f: impl FnOnce(&mut Host)) {
        HOST.with(|slot| {
            if let Some(host) = slot.borrow_mut().as_mut() { f(host); }
        });
    }
    pub(crate) fn open(at: Option<(i32, i32)>) {
        with_host(|host| {
            host.location = at;
            host.serial = host.serial.wrapping_add(1);
            host.wanted = true;
            host.prewarm_only = false;
            host.keep.stop();
            easykey2::system_win::set_remote_window_open(true);
            if host.process.is_none() {
                if host.spawn(false).is_err() && host.spawn(true).is_err() {
                    host.release();
                    tracing::warn!("window process could not start");
                }
            } else {
                host.snapshot();
                if let Some(p) = &host.process {
                    unsafe { AllowSetForegroundWindow(p.pid); }
                    if p.sender.try_send(ToWindow::Show { serial: host.serial, at }).is_err() { host.release(); }
                }
            }
        });
    }
    /// Stage-one experiment only: prepare the renderer while the tray panel
    /// is visible. An unused preparation is killed when the panel closes,
    /// rather than increasing the shell's idle memory or timer lifetime.
    pub(crate) fn prepare_for_panel() {
        if std::env::var_os("EASYKEY_TRIAL_PREWARM").as_deref() != Some(std::ffi::OsStr::new("1")) {
            return;
        }
        with_host(|host| {
            if host.wanted || host.process.is_some() { return; }
            host.prewarm_only = true;
            if host.spawn(false).is_err() {
                host.release();
            }
        });
    }

    pub(crate) fn release_unused_preparation() {
        with_host(|host| {
            if host.prewarm_only && !host.wanted { host.release(); }
        });
    }

    pub(crate) fn changed() {
        with_host(|host| {
            if host.process.is_none() || host.snapshot_pending { return; }
            host.snapshot_pending = true;
            Timer::single_shot(Duration::ZERO, || {
                with_host(|host| { host.snapshot_pending = false; host.snapshot(); });
            });
        });
    }

    impl Host {
        fn release(&mut self) {
            self.keep.stop();
            self.wanted = false;
            self.prewarm_only = false;
            easykey2::system_win::set_remote_window_open(false);
            easykey2::focus_win::set_window_process(0);
            if let Some(p) = self.process.take() {
                let _ = p.sender.try_send(ToWindow::Quit);
                // Closing this unnamed job is the guarantee, even if the UI is hung.
                drop(p);
            }
        }

        fn spawn(&mut self, cpu: bool) -> io::Result<()> {
            let ui = self.ui.upgrade().ok_or_else(|| io::Error::other("shell gone"))?;
            let last = HomeState::read(&ui);
            let job = Job::new()?;
            let mut command = Command::new(std::env::current_exe()?);
            command.arg("--window").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
            if cpu { command.arg("--window-cpu"); }
            let mut child = command.spawn()?;
            if let Err(error) = job.assign(&child) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
            let pid = child.id();
            let input = child.stdin.take().ok_or_else(|| io::Error::other("window input"))?;
            let output = child.stdout.take().ok_or_else(|| io::Error::other("window output"))?;
            let (sender, receiver) = mpsc::sync_channel::<ToWindow>(QUEUE);
            std::thread::spawn(move || {
                let mut writer = BufWriter::new(input);
                for packet in receiver {
                    if send(&mut writer, &packet).is_err() { break; }
                }
            });
            easykey2::focus_win::set_window_process(pid);
            unsafe { AllowSetForegroundWindow(pid); }
            // No packet (and no window) before the child belongs to the job.
            sender.try_send(ToWindow::Hello { version: PROTOCOL,
                parent: std::process::id(), serial: self.serial, state: last.clone(), show: self.wanted, at: self.location })
                .map_err(|_| io::Error::other("window hello"))?;
            self.process = Some(WindowProcess { pid, _job: job, sender, last, cpu });
            std::thread::spawn(move || {
                let mut reader = BufReader::new(output);
                loop {
                    match receive::<ToShell>(&mut reader) {
                        Ok(Frame::Packet(packet)) => {
                            let _ = slint::invoke_from_event_loop(move || from_child(pid, packet));
                        }
                        Ok(Frame::Invalid(length)) => tracing::warn!(length, "invalid window packet"),
                        _ => break,
                    }
                }
            });
            std::thread::spawn(move || {
                let success = child.wait().is_ok_and(|status| status.success());
                let _ = slint::invoke_from_event_loop(move || ended(pid, success));
            });
            Ok(())
        }

        fn snapshot(&mut self) {
            let Some(ui) = self.ui.upgrade() else { return; };
            let Some(p) = &mut self.process else { return; };
            let now = HomeState::read(&ui);
            let changed = now.changes(&p.last);
            if changed.is_empty() { return; }
            if p.sender.try_send(ToWindow::Patch { changed }).is_err() {
                self.release();
            } else {
                p.last = now;
            }
        }
    }

    fn ended(pid: u32, success: bool) {
        with_host(|host| {
            if !host.process.as_ref().is_some_and(|p| p.pid == pid) { return; }
            let cpu = host.process.take().is_some_and(|p| p.cpu);
            easykey2::focus_win::set_window_process(0);
            if host.wanted && !success && !cpu && host.spawn(true).is_ok() { return; }
            host.release();
        });
    }

    fn from_child(pid: u32, packet: ToShell) {
        match packet {
            ToShell::Choose { which, value } if which.accepts(value) => {
                // Don't hold the Host's RefCell during the existing callbacks:
                // settings-applied may ask the Host to send another snapshot.
                let ui = HOST.with(|slot| {
                    let slot = slot.borrow();
                    slot.as_ref().filter(|h| h.wanted && h.process.as_ref().is_some_and(|p| p.pid == pid))
                        .and_then(|h| h.ui.upgrade())
                });
                if let Some(ui) = ui { ui.invoke_int_setting_changed(which.key().into(), value); }
            }
            ToShell::Hidden { serial } => with_host(|host| {
                if serial != host.serial || !host.process.as_ref().is_some_and(|p| p.pid == pid) { return; }
                host.wanted = false;
                easykey2::system_win::set_remote_window_open(false);
                host.keep.start(TimerMode::SingleShot, KEEP, || {
                    with_host(|host| { if !host.wanted { host.release(); } });
                });
            }),
            ToShell::Shown { serial } => with_host(|host| {
                if serial == host.serial && host.process.as_ref().is_some_and(|p| p.pid == pid) && host.wanted {
                    easykey2::system_win::set_remote_window_open(true);
                }
            }),
            _ => {}
        }
    }

    fn tell(sender: &SyncSender<ToShell>, message: ToShell) {
        if sender.try_send(message).is_err() { let _ = slint::quit_event_loop(); }
    }

    /// A handshake is valid only from the actual creating process running this
    /// executable. A manually started copy with console or arbitrary pipes
    /// cannot become a window. The handles stay anonymous, no listener.
    fn correct_parent(parent: u32) -> bool {
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE { return false; }
            let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            let mut actual = 0;
            while more {
                if entry.th32ProcessID == std::process::id() { actual = entry.th32ParentProcessID; break; }
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
            if actual == 0 || actual != parent { return false; }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, parent);
            if process.is_null() { return false; }
            let mut path = vec![0u16; 32768];
            let mut length = path.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) != 0;
            CloseHandle(process);
            // Do not log the executable path.
            ok && std::env::current_exe().is_ok_and(|own|
                own.to_string_lossy().eq_ignore_ascii_case(&String::from_utf16_lossy(&path[..length as usize])))
        }
    }
    pub(crate) fn child_main(cpu: bool) -> Result<(), slint::PlatformError> {
        // A manual invocation has no inherited anonymous pipes. Don't start
        // Slint, a settings store or any shell service.
        if unsafe { GetFileType(std::io::stdin().as_raw_handle().cast()) } != FILE_TYPE_PIPE
            || unsafe { GetFileType(std::io::stdout().as_raw_handle().cast()) } != FILE_TYPE_PIPE {
            return Ok(());
        }
        let mut reader = BufReader::new(std::io::stdin());
        let (handshake, deadline) = mpsc::channel();
        std::thread::spawn(move || {
            if deadline.recv_timeout(Duration::from_secs(5)).is_err() {
                std::process::exit(0);
            }
        });
        let Ok(Frame::Packet(ToWindow::Hello { version: PROTOCOL, parent, serial, state, show, at })) = receive(&mut reader) else { return Ok(()); };
        if !correct_parent(parent) { return Ok(()); }
        let _ = handshake.send(());
        if cpu { easykey2::system_win::select_cpu_backend(false); }
        else { easykey2::system_win::select_backend(false); }
        let ui = easykey2::system_win::by_card(SettingsWindow::new)?;
        state.show(&ui);
        CHILD_STATE.with(|slot| *slot.borrow_mut() = Some(state));
        easykey2::apply_windows_motion_preference(&ui);
        easykey2::wire_window_chrome(&ui);
        let (sender, receiver) = mpsc::sync_channel::<ToShell>(QUEUE);
        std::thread::spawn(move || {
            let mut writer = BufWriter::new(std::io::stdout());
            for packet in receiver {
                if send(&mut writer, &packet).is_err() { break; }
            }
        });
        {
            let sender = sender.clone();
            ui.on_int_setting_changed(move |key, value| {
                if let Some(which) = Which::from_key(key.as_str()).filter(|which| which.accepts(value)) {
                    tell(&sender, ToShell::Choose { which, value });
                }
            });
        }
        CHILD_SERIAL.set(serial);
        {
            let weak = ui.as_weak();
            let sender = sender.clone();
            ui.on_close_window(move || {
                if let Some(ui) = weak.upgrade() { let _ = ui.hide(); }
                tell(&sender, ToShell::Hidden { serial: CHILD_SERIAL.get() });
            });
        }
        let weak = ui.as_weak();
        ui.window().on_close_requested(move || {
            if let Some(ui) = weak.upgrade() { ui.invoke_close_window(); }
            slint::CloseRequestResponse::HideWindow
        });
        let weak = ui.as_weak();
        let closing = sender.clone();
        std::thread::spawn(move || loop {
            match receive::<ToWindow>(&mut reader) {
                Ok(Frame::Packet(packet)) => {
                    let closing = closing.clone();
                    let _ = weak.upgrade_in_event_loop(move |ui| match packet {
                        ToWindow::Patch { changed } => CHILD_STATE.with(|slot| {
                            if let Some(state) = slot.borrow_mut().as_mut() {
                                state.apply_patch(changed);
                                state.show(&ui);
                            }
                        }),
                        ToWindow::Show { serial, at } => {
                            CHILD_SERIAL.set(serial);
                            if !ui.window().is_visible() { ui.invoke_go_home(); }
                            present(&ui, at);
                            tell(&closing, ToShell::Shown { serial });
                        }
                        ToWindow::Quit => { let _ = slint::quit_event_loop(); }
                        _ => {}
                    });
                }
                Ok(Frame::Invalid(length)) => tracing::warn!(length, "invalid shell packet"),
                _ => {
                    // Even without a working event loop, a closed pipe ends the child.
                    std::process::exit(0);
                }
            }
        });
        let motion = easykey2::watch_windows_motion_preference(&ui);
        let _timers = easykey2::WindowTimers::new(&ui, vec![easykey2::bind_native_frame(&ui), motion]);
        // The backend creates hidden windows as the event loop resumes. A
        // prewarm must not show or request focus before a real Open command.
        if show {
            present(&ui, at);
            tell(&sender, ToShell::Shown { serial });
        }
        let result = slint::run_event_loop_until_quit();
        easykey2::system_win::leave(result.is_err());
        result
    }

    fn present(ui: &SettingsWindow, at: Option<(i32, i32)>) {
        if let Some(at) = at { super::super::show_by_point(ui, Some(at), 12., |_| {}); }
        else { cino_ui::window::bring_to_front(ui.window()); }
    }
}

#[cfg(windows)]
pub(crate) use win::{child_main, changed, enabled, install, open, prepare_for_panel, release_unused_preparation, shutdown};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn invalid_line_does_not_poison_next_one() {
        let mut data = b"bad\n".to_vec();
        data.extend(std::iter::repeat_n(b'x', MAX_LINE + 1));
        data.extend(b"\n");
        send(&mut data, &ToShell::Choose { which: Which::Mode, value: 2 }).unwrap();
        let mut reader = Cursor::new(data);
        assert!(matches!(receive::<ToShell>(&mut reader).unwrap(), Frame::Invalid(4)));
        assert!(matches!(receive::<ToShell>(&mut reader).unwrap(), Frame::Invalid(n) if n > MAX_LINE));
        assert!(matches!(receive::<ToShell>(&mut reader).unwrap(), Frame::Packet(ToShell::Choose { which: Which::Mode, value: 2 })));
        assert!(matches!(receive::<ToShell>(&mut reader).unwrap(), Frame::End));
    }
    #[test]
    fn preparation_hello_does_not_request_a_window() {
        let state = HomeState {
            mode: 0, input_method: 0, encoding: 0, only_two_modes: false,
            shortcut_count: String::new(), paused_note: String::new(),
            switch_keys: vec![], english: false, dark: false, material: 0,
            sounds: false, app_version: String::new(),
            new_version: VersionNotice {
                version: String::new(), size: String::new(), notes: vec![],
                problem: String::new(),
            },
        };
        let mut wire = Vec::new();
        send(&mut wire, &ToWindow::Hello {
            version: PROTOCOL, parent: 7, serial: 0, state, show: false, at: None,
        }).unwrap();
        assert!(matches!(
            receive::<ToWindow>(&mut Cursor::new(wire)).unwrap(),
            Frame::Packet(ToWindow::Hello { version: PROTOCOL, show: false, .. })
        ));
    }

    #[test]
    fn truncated_packet_and_unknown_commands_are_rejected() {
        for bytes in [b"{\"type\":\"shown\"}".as_slice(), b"{\"type\":\"anything\"}\n".as_slice()] {
            assert!(matches!(receive::<ToShell>(&mut Cursor::new(bytes)).unwrap(), Frame::Invalid(_)));
        }
        assert!(!Which::Mode.accepts(3));
        assert!(Which::from_key("run_as_admin").is_none());
    }
}
