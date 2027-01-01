//! Types into real text boxes on a machine where EasyKey 2.0 is installed
//! and compares what the boxes then hold.
//!
//!     cargo test -p easykey-tip --test typing -- --ignored --nocapture --test-threads=1
//!
//! `through_the_text_service` types with the EasyKey keyboard selected: the
//! text service types where the box has a text store, the hook elsewhere.
//! `through_the_hook` with the US keyboard, where the shell's fallback
//! types. Both need a desktop nobody else is typing on.
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use easykey2_tip::{CLSID_TIP, LANGID_EN_US, LANGID_VI_VN, PROFILE_EN, PROFILE_VI};
use windows::core::{w, Interface, BOOL, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows::Win32::Security::SECURITY_CAPABILITIES;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::RichEdit::{EM_SETEDITSTYLE, SES_USECTF};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Keys, the text afterwards, and how many Esc presses the box received.
/// `<` Backspace, `~` Esc, `\n` Enter, `\t` Tab, `{` Left, `^` Home,
/// `@` Ctrl+A, `$` Ctrl+S, `%` Caps Lock. Everything else is a key of the US layout without Shift.
const CASES: &[(&str, &str, usize)] = &[
    ("tieengs vieetj ", "tiếng việt ", 0),
    ("dduwowngf, 1 2", "đường, 1 2", 0),
    ("tieengs\nvieetj\n", "tiếng\nviệt\n", 0),
    ("\n\n", "\n\n", 0),
    ("a\tb", "a\tb", 0),
    ("tieengs\tb", "tiếng\tb", 0),
    ("tieengs <", "tiếng", 0),
    ("tieengs <<<", "tiế", 0),
    ("ab <<<c", "c", 0),
    ("ab <<<<c", "c", 0),
    ("tieengs~ ", "tieengs ", 0),
    ("nam~", "nam", 1),
    ("~", "", 1),
    ("tieng^s", "stieng", 0),
    ("tieengs{x", "tiếnxg", 0),
    ("tieengs @<", "", 0),
    ("tieengs@b", "b", 0),
    ("%tieengs% a", "TIẾNG a", 0),
];

/// The caret blinks by a system timer, for ever. It is no sign that the
/// box is still busy with the keys, so it must not put off the quiet.
fn is_caret_blink(message: u32, w_param: usize) -> bool {
    // WM_SYSTIMER, which Windows has no name for, with the caret's timer.
    message == 0x0118 && w_param == 0xffff
}

/// Handles messages until none came for `quiet`. A box that never stops
/// sending itself messages must not hold the test for ever.
fn pump(quiet: Duration, escapes: &mut usize) {
    pump_within(quiet, Duration::from_secs(5), escapes);
}

fn pump_within(quiet: Duration, limit: Duration, escapes: &mut usize) {
    let limit = Instant::now() + quiet + limit;
    let mut end = Instant::now() + quiet;
    let mut msg = MSG::default();
    let mut seen = std::collections::BTreeMap::<(u32, usize), usize>::new();
    while Instant::now() < end {
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            *seen.entry((msg.message, msg.wParam.0)).or_default() += 1;
            if msg.message == WM_KEYUP && msg.wParam.0 == LAST_KEY.0 as usize {
                LAST_KEY_CAME.store(true, Ordering::Relaxed);
            }
            if msg.message == WM_KEYDOWN && msg.wParam.0 == VK_ESCAPE.0 as usize {
                *escapes += 1;
            }
            // As most programs do; an old multi-line box has no Ctrl+A.
            if msg.message == WM_KEYDOWN
                && msg.wParam.0 == VK_A.0 as usize
                && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0
            {
                unsafe { SendMessageW(msg.hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
                end = Instant::now() + quiet;
                continue;
            }
            // The Alt that `text_box` presses would open the window menu, and
            // its own message loop never ends here.
            if matches!(msg.message, WM_SYSKEYDOWN | WM_SYSKEYUP) {
                continue;
            }
            let start = Instant::now();
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if start.elapsed() > Duration::from_secs(1) {
                println!("message {:#x} took {:?}", msg.message, start.elapsed());
            }
            if is_caret_blink(msg.message, msg.wParam.0) {
                continue;
            }
            end = Instant::now() + quiet;
            assert!(
                end < limit,
                "messages keep coming, last {:#x}; how often (message, wParam): {seen:x?}",
                msg.message
            );
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn only_the_caret_blink_is_no_busy_input() {
    assert!(is_caret_blink(0x0118, 0xffff));
    // Another system timer, and a key: both still put off the quiet.
    assert!(!is_caret_blink(0x0118, 0xfffa));
    assert!(!is_caret_blink(WM_KEYDOWN, 0xffff));
}

/// Handles messages for as long as `time`, however many come: a caret that
/// blinks sends some all the time.
fn wait(time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        pump(Duration::from_millis(5), &mut 0);
    }
}

fn press(vk: VIRTUAL_KEY, up: bool) {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if [VK_LEFT, VK_HOME].contains(&vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) } as u16,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(sent, 1, "SendInput is blocked");
}

/// Another window came to the front while keys were typed.
static DISTURBED: AtomicBool = AtomicBool::new(false);

/// Windows gave our box the keys much later than they were typed.
static LATE: AtomicBool = AtomicBool::new(false);

/// Let go after the keys of a case. Nobody uses this key, and keys come in
/// order: once the box has it, the box has all.
const LAST_KEY: VIRTUAL_KEY = VK_F24;
static LAST_KEY_CAME: AtomicBool = AtomicBool::new(false);

/// Waits until our box has every key, so that none lands in the next box.
fn all_keys_came(escapes: &mut usize) {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut process)) };
    if process != std::process::id() {
        return;
    }
    LAST_KEY_CAME.store(false, Ordering::Relaxed);
    let start = Instant::now();
    press(LAST_KEY, true);
    while !LAST_KEY_CAME.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(10) {
        pump(Duration::from_millis(5), escapes);
    }
    if start.elapsed() > Duration::from_millis(500) {
        let came = LAST_KEY_CAME.load(Ordering::Relaxed);
        println!("keys came late: {:?}, all there: {came}", start.elapsed());
        LATE.store(true, Ordering::Relaxed);
    }
}

/// How a test counts. The machine is shared and slow, so a case that goes
/// wrong is typed four more times. Wrong again: the test fails. Right each
/// time: a warning on the run, and only one of those is let through.
#[derive(Default)]
struct Score {
    wrong: usize,
    once: usize,
}

impl Score {
    /// `attempt` types and says whether the text is right, and the text.
    fn judge(&mut self, what: &str, mut attempt: impl FnMut() -> (bool, String)) {
        let mut attempt = || {
            for _ in 0..5 {
                DISTURBED.store(false, Ordering::Relaxed);
                LATE.store(false, Ordering::Relaxed);
                let (ok, got) = attempt();
                if !DISTURBED.load(Ordering::Relaxed) {
                    println!("{} {what}: {got}", if ok { "ok  " } else { "FAIL" });
                    return ok;
                }
                println!("again {what}: another window took the keyboard");
                pump(Duration::from_secs(1), &mut 0);
            }
            panic!("something keeps taking the keyboard");
        };
        if attempt() {
            // Right in the end, but nobody may wait that long for a word.
            if LATE.load(Ordering::Relaxed) {
                println!("::warning::{what}: right, but the keys came late");
                self.once += 1;
            }
            return;
        }
        let right = (0..4).filter(|_| attempt()).count();
        if right == 4 {
            println!("::warning::{what}: wrong once, then right 4 times");
            self.once += 1;
        } else {
            self.wrong += 1;
        }
    }

    fn finish(self) {
        assert_eq!(self.wrong, 0, "{} cases wrong", self.wrong);
        assert!(self.once <= 1, "{} cases wrong once or late", self.once);
    }
}

fn type_keys(keys: &str) -> usize {
    let front = unsafe { GetForegroundWindow() };
    let mut escapes = 0;
    for key in keys.chars() {
        escapes += type_key(key);
        if unsafe { GetForegroundWindow() } != front {
            DISTURBED.store(true, Ordering::Relaxed);
        }
    }
    pump(Duration::from_millis(80), &mut escapes);
    all_keys_came(&mut escapes);
    escapes
}

fn type_key(c: char) -> usize {
    let mut escapes = 0;
    let (ctrl, vk) = match c {
        '<' => (false, VK_BACK),
        '~' => (false, VK_ESCAPE),
        '\n' => (false, VK_RETURN),
        '\t' => (false, VK_TAB),
        '{' => (false, VK_LEFT),
        '^' => (false, VK_HOME),
        '@' => (true, VK_A),
        '$' => (true, VK_S),
        '%' => (false, VK_CAPITAL),
        ' ' => (false, VK_SPACE),
        ',' => (false, VK_OEM_COMMA),
        c => (false, VIRTUAL_KEY(c.to_ascii_uppercase() as u16)),
    };
    if ctrl {
        press(VK_CONTROL, false);
    }
    press(vk, false);
    press(vk, true);
    if ctrl {
        // Notepad looks a moment later whether Ctrl is held.
        pump(Duration::from_millis(40), &mut escapes);
        press(VK_CONTROL, true);
    }
    pump(Duration::from_millis(30), &mut escapes);
    escapes
}

/// As fast fingers do it: each key goes down before the last one is up, and
/// the text box has no time in between.
fn roll_keys(keys: &str) {
    let mut last: Option<VIRTUAL_KEY> = None;
    for c in keys.chars() {
        let vk = match c {
            '<' => VK_BACK,
            _ => VIRTUAL_KEY(c.to_ascii_uppercase() as u16),
        };
        let again = last == Some(vk);
        if again {
            press(vk, true);
        }
        press(vk, false);
        if let Some(last) = last.filter(|_| !again) {
            press(last, true);
        }
        last = Some(vk);
        std::thread::sleep(Duration::from_millis(5));
    }
    if let Some(last) = last {
        press(last, true);
    }
    pump(Duration::from_millis(300), &mut 0);
    all_keys_came(&mut 0);
}

fn text_of(edit: HWND) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe {
        SendMessageW(
            edit,
            WM_GETTEXT,
            Some(WPARAM(buffer.len())),
            Some(LPARAM(buffer.as_mut_ptr() as isize)),
        )
    };
    String::from_utf16_lossy(&buffer[..len.0 as usize])
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

/// `store`: the box brings a text store of its own, as newer programs do.
fn text_box(class: PCWSTR, store: bool) -> (HWND, HWND) {
    let (window, edit) = open_box(w!("EasyKey typing test"), class, store);
    unsafe {
        // Windows lets a process take the foreground after a key press.
        press(VK_MENU, false);
        press(VK_MENU, true);
        let start = Instant::now();
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(edit));
        let focused = start.elapsed();
        // The first box of a process makes Windows load all it needs for
        // text, from a cold disk on a new machine. Typing starts after that.
        static FIRST: AtomicBool = AtomicBool::new(true);
        let first = FIRST.swap(false, Ordering::Relaxed);
        let limit = Duration::from_secs(if first { 60 } else { 5 });
        pump_within(Duration::from_millis(500), limit, &mut 0);
        if first {
            println!("first box: focus {focused:?}, ready {:?}", start.elapsed());
        }
        // A new machine opens windows of its own at any time, and Windows may
        // refuse to put ours back. A click it never refuses.
        let limit = Instant::now() + Duration::from_secs(30);
        while GetForegroundWindow() != window {
            let front = title_of(GetForegroundWindow());
            println!("{front:?} is in front");
            assert!(Instant::now() < limit, "{front:?} stays in front");
            click_into(window);
            pump(Duration::from_millis(500), &mut 0);
            let _ = SetFocus(Some(edit));
            pump(Duration::from_millis(500), &mut 0);
        }
    }
    (window, edit)
}

fn open_box(title: PCWSTR, class: PCWSTR, store: bool) -> (HWND, HWND) {
    unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("STATIC"),
            title,
            WS_POPUP | WS_VISIBLE,
            100,
            100,
            500,
            300,
            None,
            None,
            None,
            None,
        )
        .expect("window");
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_WANTRETURN) as u32);
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR::null(),
            style,
            0,
            0,
            480,
            260,
            Some(window),
            None,
            None,
            None,
        )
        .expect("text box");
        if store {
            let ctf = LPARAM(SES_USECTF as isize);
            SendMessageW(
                edit,
                EM_SETEDITSTYLE,
                Some(WPARAM(ctf.0 as usize)),
                Some(ctf),
            );
        }
        (window, edit)
    }
}

/// Does a text service hold a word in the focused box? Then it types, and
/// not the hook.
fn is_composing() -> bool {
    unsafe {
        CoCreateInstance::<_, ITfThreadMgr>(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)
            .and_then(|manager| manager.GetFocus())
            .and_then(|document| document.GetTop())
            .and_then(|context| context.cast::<ITfContextComposition>())
            .and_then(|context| context.EnumCompositions())
            .is_ok_and(|list| {
                let mut found = [None];
                let mut count = 0;
                let _ = list.Next(&mut found, &mut count);
                count > 0
            })
    }
}

/// Does the focused box bring a text store, or does Windows stand in?
fn has_text_store() -> bool {
    unsafe {
        let manager: ITfThreadMgr =
            CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).expect("TSF");
        manager
            .GetFocus()
            .and_then(|document| document.GetTop())
            .and_then(|context| context.GetStatus())
            .is_ok_and(|status| status.dwStaticFlags & TS_SS_TRANSITORY == 0)
    }
}

fn run_cases(path: &str) {
    unsafe { LoadLibraryW(w!("Msftedit.dll")) }.expect("RichEdit");
    if path == "text service" {
        // Else the hook would pass this test for it.
        let (window, _) = text_box(w!("RICHEDIT50W"), true);
        type_keys("vie");
        assert!(is_composing(), "the text service does not type here");
        close(window);
    }
    let mut score = Score::default();
    for (name, class, store) in [
        ("Edit", w!("EDIT"), false),
        ("RichEdit", w!("RICHEDIT50W"), false),
        ("RichEdit with a text store", w!("RICHEDIT50W"), true),
    ] {
        for &(keys, expected, escapes) in CASES {
            println!("type {path} {name} {keys:?}");
            score.judge(&format!("{path} {name} {keys:?}"), || {
                let (window, edit) = text_box(class, store);
                // With a plain keyboard Windows need not tell.
                if path == "text service" {
                    assert_eq!(has_text_store(), store, "{name} is another kind of box");
                }
                let got_escapes = type_keys(keys);
                let got = text_of(edit);
                close(window);
                (
                    got == expected && got_escapes == escapes,
                    format!("{got:?} esc={got_escapes}, expected {expected:?} esc={escapes}"),
                )
            });
        }
        score.judge(&format!("{path} {name} overlapping keys"), || {
            let (window, edit) = text_box(class, store);
            roll_keys("nguwowif vieetj gox raats nhanh maf vaanx ddungs ");
            // On a loaded computer the box shows the last words later.
            let expected = "người việt gõ rất nhanh mà vẫn đúng ";
            let typed = Instant::now();
            while text_of(edit) != expected && typed.elapsed().as_secs() < 5 {
                pump(Duration::from_millis(50), &mut 0);
            }
            let got = text_of(edit);
            close(window);
            (got == expected, got)
        });
    }
    run_beside_legacy(path, &mut score);
    score.finish();
}

fn close(window: HWND) {
    let _ = unsafe { DestroyWindow(window) };
    pump(Duration::from_millis(50), &mut 0);
}

/// While a program with Legacy's name runs, every key is left alone.
fn run_beside_legacy(path: &str, score: &mut Score) {
    let folder = std::env::temp_dir().join(format!("easykey-legacy-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let program = folder.join("EasyKey.exe");
    std::fs::copy(r"C:\Windows\System32\PING.EXE", &program).unwrap();
    let mut check = |when: &str, expected: &str| {
        for (class, store) in [(w!("EDIT"), false), (w!("RICHEDIT50W"), true)] {
            score.judge(&format!("{path} {when} Legacy, text store {store}"), || {
                // EasyKey looks for Legacy when a window comes to the front.
                let (window, edit) = text_box(class, store);
                pump(Duration::from_millis(1000), &mut 0);
                type_keys("tieengs ");
                let got = text_of(edit);
                close(window);
                (got == expected, got)
            });
        }
    };
    let mut legacy = std::process::Command::new(&program)
        .args(["-t", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    check("beside", "tieengs ");
    legacy.kill().unwrap();
    legacy.wait().unwrap();
    check("after", "tiếng ");
}

fn select_keyboard(kind: u32, langid: u16, class: GUID, profile: GUID, layout: HKL) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
                .expect("input profiles");
        profiles
            .cast::<ITfInputProcessorProfileMgr>()
            .expect("profile manager")
            .ActivateProfile(
                kind,
                langid,
                &class,
                &profile,
                layout,
                TF_IPPMF_FORSESSION
                    | TF_IPPMF_ENABLEPROFILE
                    | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
            .expect("keyboard selected");
    }
    wait(Duration::from_millis(1500));
}

fn select_easykey() {
    // Apart from the rest, to tell our own time from that of Windows.
    let start = Instant::now();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance::<_, ITfTextInputProcessor>(&CLSID_TIP, None, CLSCTX_INPROC_SERVER)
            .expect("the text service");
    }
    println!("the text service loads in {:?}", start.elapsed());
    select_keyboard(
        TF_PROFILETYPE_INPUTPROCESSOR,
        LANGID_VI_VN,
        CLSID_TIP,
        PROFILE_VI,
        HKL::default(),
    );
}

fn select_us() {
    select_keyboard(
        TF_PROFILETYPE_KEYBOARDLAYOUT,
        0x0409,
        GUID::zeroed(),
        GUID::zeroed(),
        HKL(0x0409_0409 as *mut _),
    );
}

fn title_of(window: HWND) -> String {
    let mut title = [0u16; 256];
    let len = unsafe { GetWindowTextW(window, &mut title) };
    String::from_utf16_lossy(&title[..len as usize])
}

fn visible_windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(window) }.as_bool() {
            unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
        }
        true.into()
    }
    let mut list = Vec::new();
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
    list
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

/// A click brings a window forward where Windows refuses a program that asks.
fn click_into(window: HWND) {
    unsafe {
        let _ = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            700,
            500,
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        pump(Duration::from_millis(300), &mut 0);
        // A window of the machine itself may lie above ours all the same, as
        // the console of its agent does, and would take every click.
        let above = GetAncestor(WindowFromPoint(POINT { x: 200, y: 250 }), GA_ROOT);
        if !above.is_invalid() && process_of(above) != process_of(window) {
            println!("{:?} lies above, put away", title_of(above));
            let _ = ShowWindowAsync(above, SW_MINIMIZE);
            pump(Duration::from_millis(500), &mut 0);
        }
        let _ = SetCursorPos(200, 250);
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
    }
}

/// The text box of Notepad, if that is where the keys go.
fn focused_box() -> Option<HWND> {
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        let mut class = [0u16; 128];
        let len = GetClassNameW(info.hwndFocus, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if class != "RichEditD2DPT" {
            println!("{class:?} has the focus");
            return None;
        }
        Some(info.hwndFocus)
    }
}

/// Types into Notepad and reads the box.
fn run_in_notepad(path: &str, langid: u16) {
    let file = std::env::temp_dir().join(format!("easykey-{}.txt", std::process::id()));
    std::fs::write(&file, "").unwrap();
    let open = || {
        std::process::Command::new("notepad.exe")
            .arg(&file)
            .spawn()
            .unwrap()
    };
    let mut notepad = open();
    let name = file.file_stem().unwrap().to_str().unwrap().to_owned();
    let title = || title_of(unsafe { GetForegroundWindow() });
    let to_front = || {
        let limit = Instant::now() + Duration::from_secs(30);
        while !title().contains(&name) {
            let windows = visible_windows();
            assert!(
                Instant::now() < limit,
                "{:?} is in front of {:?}",
                title(),
                windows.iter().map(|w| title_of(*w)).collect::<Vec<_>>()
            );
            if let Some(window) = windows.iter().find(|w| title_of(**w).contains(&name)) {
                click_into(*window);
            }
            pump(Duration::from_millis(500), &mut 0);
        }
    };
    let saved = || {
        std::fs::read_to_string(&file)
            .unwrap()
            .replace("\r\n", "\n")
    };
    to_front();
    pump(Duration::from_secs(3), &mut 0);
    // While the Store updates Notepad, Windows opens the one from before.
    let limit = Instant::now() + Duration::from_secs(240);
    while focused_box().is_none() {
        assert!(Instant::now() < limit, "no Notepad of Windows 11");
        if title().contains(&name) {
            unsafe {
                let _ = PostMessageW(Some(GetForegroundWindow()), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        pump(Duration::from_secs(10), &mut 0);
        notepad = open();
        to_front();
        pump(Duration::from_secs(3), &mut 0);
    }
    // Notepad keeps one process for all files, and with it the keyboard of
    // the test before. Look for its window each time: right after the start
    // another one may stand in front, or Notepad still replaces its own.
    let limit = Instant::now() + Duration::from_secs(60);
    let ui = loop {
        to_front();
        unsafe {
            let window = GetForegroundWindow();
            let thread = GetWindowThreadProcessId(window, None);
            let layout = GetKeyboardLayout(thread).0 as usize;
            if title().contains(&name) && layout as u16 == langid {
                break OpenThread(THREAD_SUSPEND_RESUME, false, thread).unwrap();
            }
            assert!(
                Instant::now() < limit,
                "{:?} keeps the keyboard {layout:#x}",
                title()
            );
            let layout = LPARAM(langid as isize | (langid as isize) << 16);
            // The window may be gone by now; the next round finds the new one.
            let _ = PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), layout);
        }
        pump(Duration::from_millis(500), &mut 0);
    };
    // Alt+Z goes from Vietnamese to mixed to English and back.
    let switch = || {
        press(VK_MENU, false);
        press(VK_Z, false);
        press(VK_Z, true);
        press(VK_MENU, true);
        pump(Duration::from_millis(1000), &mut 0);
    };
    // Notepad starts its spelling check at the first word and then takes a
    // quick Ctrl+S for an "s". Go on when it saves what was typed.
    let limit = Instant::now() + Duration::from_secs(60);
    for (keys, text) in [("1", "1"), ("tieengs vieetj ", "tiếng việt "), ("2", "2")] {
        while saved() != text {
            assert!(Instant::now() < limit, "Notepad saves {:?}", saved());
            to_front();
            // A message to select it all does nothing while a word is
            // being typed.
            type_keys("@<");
            type_keys(keys);
            type_keys("$");
            pump(Duration::from_millis(1000), &mut 0);
            // EasyKey remembers the mode for Notepad, and a window that came
            // to the front in the test before may have taken an Alt+Z.
            if text != keys && saved() == keys {
                switch();
            }
        }
    }
    let mut score = Score::default();
    // The shortcuts are set up before EasyKey starts, see windows.yml.
    for (keys, expected) in [
        ("tieengs vieetj ", "tiếng việt "),
        ("tieengs\nvieetj\n", "tiếng\nviệt\n"),
        ("tieengs <<<", "tiế"),
        ("casch chaof banj nhes ", "cách chào bạn nhé "),
        ("dduwowngf, 1 2", "đường, 1 2"),
        ("sasnh casch nafy casi ", "sánh cách này cái "),
        ("dc vn dc vn ", "được Việt Nam được Việt Nam "),
        ("tieengs\tb{{a", "tiếnga\tb"),
        // In mixed mode a word may change when the next one is known.
        ("as far as vieetj ", "as far as việt "),
    ] {
        let mixed = keys.starts_with("as");
        if mixed {
            to_front();
            switch();
        }
        // Every other time Notepad is too busy to read any key before the
        // last one is typed, as when it checks spelling.
        for round in 0..6 {
            // Known limit: after Enter and Tab a busy Notepad refuses the text
            // service until it has read all keys.
            let limited = langid == LANGID_VI_VN && keys.contains(['\n', '\t']);
            let busy = round % 2 == 1 && !limited;
            let host = if busy { "busy Notepad" } else { "Notepad" };
            score.judge(&format!("{path} {host} {keys:?}"), || {
                // The box must be empty before the first key: a slow Notepad may
                // still be reading the keys of the case before.
                let limit = Instant::now() + Duration::from_secs(30);
                loop {
                    to_front();
                    // A tip or the toolbar of Notepad may hold the keyboard.
                    if focused_box().is_none() {
                        click_into(unsafe { GetForegroundWindow() });
                        pump(Duration::from_millis(300), &mut 0);
                    }
                    type_keys("@<");
                    pump(Duration::from_millis(300), &mut 0);
                    let left = focused_box().map(text_of);
                    if left.as_deref() == Some("") {
                        break;
                    }
                    assert!(Instant::now() < limit, "Notepad keeps {left:?}");
                    pump(Duration::from_millis(700), &mut 0);
                }
                if busy {
                    unsafe { SuspendThread(ui) };
                }
                if limited {
                    // Notepad may be busy by itself: go on when it shows the
                    // line break or the tab.
                    let mut typed = String::new();
                    for part in keys.split_inclusive(['\n', '\t']) {
                        type_keys(part);
                        typed.push_str(part);
                        let breaks = |text: &str| text.matches(['\n', '\t']).count();
                        let limit = Instant::now() + Duration::from_secs(5);
                        while focused_box().map(text_of).map_or(0, |t| breaks(&t)) < breaks(&typed)
                            && Instant::now() < limit
                        {
                            pump(Duration::from_millis(50), &mut 0);
                        }
                    }
                } else {
                    type_keys(keys);
                }
                if busy {
                    unsafe { ResumeThread(ui) };
                    pump(Duration::from_millis(200), &mut 0);
                }
                // Read from the box itself: Notepad does not save every time.
                // On a loaded computer it stands still for seconds.
                let typed = Instant::now();
                let got = loop {
                    pump(Duration::from_millis(200), &mut 0);
                    let text = focused_box().map(text_of);
                    // The keys went to the toolbar or a tip of Notepad.
                    if text.is_none() && typed.elapsed().as_secs() >= 2 {
                        DISTURBED.store(true, Ordering::Relaxed);
                        break text;
                    }
                    if text.as_deref() == Some(expected) || typed.elapsed().as_secs() >= 10 {
                        break text;
                    }
                };
                if typed.elapsed().as_secs() >= 2 {
                    println!("Notepad took {:?}", typed.elapsed());
                }
                if !title().contains(&name) {
                    DISTURBED.store(true, Ordering::Relaxed);
                }
                (got.as_deref() == Some(expected), format!("{got:?}"))
            });
        }
        if mixed {
            switch();
            switch();
        }
    }
    type_keys("$");
    pump(Duration::from_millis(500), &mut 0);
    // The program started here may only have asked the Notepad that runs
    // already. Its window goes too, or the next test gets one that stays with
    // the English keyboard of EasyKey, where the text service types.
    if title().contains(&name) {
        let _ =
            unsafe { PostMessageW(Some(GetForegroundWindow()), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        pump(Duration::from_secs(2), &mut 0);
    }
    let _ = notepad.kill();
    let _ = notepad.wait();
    score.finish();
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and Windows 11"]
fn notepad_through_the_text_service() {
    select_easykey();
    run_in_notepad("text service", LANGID_VI_VN);
}

/// By hand only, not in CI: about one case in a hundred that the hook types
/// into Notepad comes out wrong. The text service types there, unless the user
/// stays with another keyboard.
#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and Windows 11"]
fn notepad_through_the_hook() {
    select_us();
    run_in_notepad("hook", 0x0409);
}

/// A page with a text field, a password field and another text field. Its
/// title tells what they hold; F8 empties them.
const FORM: &str = r#"<!doctype html><meta charset="utf-8"><title>form</title>
<style>input { display: block; width: 90%; height: 15vh } #a { height: 60vh }</style>
<input id="a"><input id="b" type="password"><textarea id="c"></textarea>
<script>
  const fields = [a, b, c];
  let emptied = 0;
  const tell = () => document.title = "form|" + fields.map(f => f.value.replaceAll("\n", "/")).join("|") + "|" + emptied;
  addEventListener("input", tell);
  addEventListener("keydown", e => {
    if (e.key != "F8") return;
    e.preventDefault();
    for (const f of fields) f.value = "";
    a.focus();
    emptied++;
    tell();
  });
  tell();
</script>"#;

/// Types into a page in Edge and goes on with Tab, without a pause.
fn run_in_edge(path: &str) {
    // A busy computer, and Edge just started: then Edge is slow to say which
    // field has the focus.
    let done = Arc::new(AtomicBool::new(false));
    for _ in 0..3 * std::thread::available_parallelism().unwrap().get() {
        let done = done.clone();
        std::thread::spawn(move || while !done.load(Ordering::Relaxed) {});
    }
    let mut score = Score::default();
    let (mut late, mut leaks) = (0, 0);
    for start in 0..2 {
        let counted = type_after_a_start(path, start, &done, &mut score);
        late += counted.0;
        leaks += counted.1;
    }
    done.store(true, Ordering::Relaxed);
    // Not even once: nobody sees them there.
    assert_eq!(leaks, 0, "marks in a password");
    score.finish();
    assert!(late <= 2, "{late} of 10 late");
}

/// How many rounds were late, and how many put marks in a password.
fn type_after_a_start(
    path: &str,
    start: u32,
    done: &AtomicBool,
    score: &mut Score,
) -> (usize, usize) {
    let folder = std::env::temp_dir().join(format!("easykey-edge-{}-{start}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let page = folder.join("form.html");
    std::fs::write(&page, FORM).unwrap();
    let edge = start_edge(&folder, &[format!("--app=file:///{}", page.display())]);
    // What the fields hold, and how often the page was emptied.
    let fields = || {
        let title = title_of(unsafe { GetForegroundWindow() });
        let end = title.rfind('|').map_or(0, |at| at + 1);
        (title[..end].to_owned(), title[end..].to_owned())
    };
    // The page may be slow to show what it got.
    let title_soon = |expected: &str| {
        let limit = Instant::now() + Duration::from_secs(20);
        while fields().0 != expected && Instant::now() < limit {
            pump(Duration::from_millis(100), &mut 0);
        }
        fields().0
    };
    let front = unsafe { GetForegroundWindow() };
    if path == "hook" {
        choose_us_in(front);
    }
    let empty_form = || {
        back_to(front);
        let before = fields().1;
        press(VK_F8, false);
        press(VK_F8, true);
        // The fields may be empty already: only the count tells that Edge
        // will not empty them under the keys that come now.
        let limit = Instant::now() + Duration::from_secs(20);
        while fields().1 == before && Instant::now() < limit {
            pump(Duration::from_millis(100), &mut 0);
        }
        assert_ne!(fields().1, before, "not in front");
        assert_eq!(fields().0, "form||||");
    };
    let (mut late, mut leaks) = (0, 0);
    for round in 0..5 {
        score.judge(&format!("{path} Edge {start}.{round}"), || {
            empty_form();
            type_keys("tieengs\ttieengs\tvieetj ");
            let expected = "form|tiếng|tieengs|việt |";
            let got = title_soon(expected);
            let fields: Vec<&str> = got.split('|').collect();
            if fields.get(2).is_some_and(|password| !password.is_ascii()) {
                println!("::error::marks in a password: {got:?}");
                leaks += 1;
            }
            // While Edge is stuck nobody knows which field has the focus:
            // then a word stays as typed.
            let ok = match fields[..] {
                _ if got == expected => true,
                ["form", "tiếng" | "tieengs", "tieengs", "việt " | "vieetj ", ""] => {
                    late += 1;
                    println!("late");
                    true
                }
                _ => false,
            };
            (ok, got)
        });
    }
    // Enter, Backspace and an arrow in the middle of the text, with nothing
    // else to do for the computer.
    if start == 1 {
        done.store(true, Ordering::Relaxed);
        pump(Duration::from_secs(2), &mut 0);
        for round in 0..3 {
            score.judge(&format!("{path} Edge editing {round}"), || {
                empty_form();
                type_keys("\t\t");
                pump(Duration::from_secs(1), &mut 0);
                type_keys("tieengs\nvieetj <,as{b");
                let expected = "form|||tiếng/việt,bá|";
                let got = title_soon(expected);
                (got == expected, got)
            });
            // A click elsewhere in the middle of a word must not lose it.
            score.judge(&format!("{path} Edge click {round}"), || {
                empty_form();
                type_keys("\t\t");
                pump(Duration::from_secs(1), &mut 0);
                type_keys("vieetj");
                click_into(unsafe { GetForegroundWindow() });
                pump(Duration::from_secs(1), &mut 0);
                type_keys("tieengs");
                let expected = "form|tiếng||việt|";
                let got = title_soon(expected);
                (got == expected, got)
            });
        }
    }
    close_edge(edge);
    (late, leaks)
}

/// A new process starts with the keyboard Windows has as the default, which is
/// EasyKey once it is installed. For the hook, choose the US one in there.
fn choose_us_in(window: HWND) {
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    let us = LPARAM(0x0409_0409);
    let limit = Instant::now() + Duration::from_secs(20);
    while unsafe { GetKeyboardLayout(thread) }.0 as usize != us.0 as usize {
        assert!(
            Instant::now() < limit,
            "{:?} keeps its keyboard",
            title_of(window)
        );
        let _ = unsafe { PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), us) };
        pump(Duration::from_millis(500), &mut 0);
    }
    pump(Duration::from_secs(1), &mut 0);
}

/// Another window may have taken the keyboard.
fn back_to(window: HWND) {
    for _ in 0..5 {
        if unsafe { GetForegroundWindow() } == window {
            return;
        }
        click_into(window);
        pump(Duration::from_millis(500), &mut 0);
    }
}

/// Edge and the processes it started. They go with a test that fails too, or
/// the next test types into their window.
struct Edge(std::process::Child);

impl Drop for Edge {
    fn drop(&mut self) {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &self.0.id().to_string()])
            .output();
        let _ = self.0.wait();
    }
}

/// Starts Edge on a page titled `form|…` and clicks into it.
fn start_edge(folder: &std::path::Path, args: &[String]) -> Edge {
    let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    let open = |profile: &str| {
        let edge = std::process::Command::new(edge)
            .arg(format!(
                "--user-data-dir={}",
                folder.join(profile).display()
            ))
            .args(["--no-first-run", "--no-default-browser-check"])
            .arg("--do-not-de-elevate")
            .args(args)
            .spawn();
        Edge(edge.unwrap())
    };
    shows_the_page(open)
}

/// Starts Firefox, likewise.
fn start_firefox(folder: &std::path::Path, url: &str) -> Edge {
    shows_the_page(|profile| {
        let profile = folder.join(profile);
        std::fs::create_dir_all(&profile).unwrap();
        // Nothing but the page: no welcome, no questions, no suggestions.
        let settings = r#"
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.urlbar.suggest.searches", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("termsofuse.bypassNotification", true);
"#;
        std::fs::write(profile.join("user.js"), settings).unwrap();
        // Without the wait, the process started here ends at once.
        let firefox = std::process::Command::new(r"C:\Program Files\Mozilla Firefox\firefox.exe")
            .args([
                "-no-remote",
                "-no-deelevate",
                "-wait-for-browser",
                "-profile",
            ])
            .arg(&profile)
            .arg(url)
            .spawn();
        Edge(firefox.expect("Firefox"))
    })
}

fn shows_the_page(open: impl Fn(&str) -> Edge) -> Edge {
    let mut edge = open("profile");
    let started = Instant::now();
    let mut again = false;
    let title = || title_of(unsafe { GetForegroundWindow() });
    let limit = started + Duration::from_secs(120);
    loop {
        // A window of the machine may come up over a page that has just
        // opened: the page has to stay in front.
        if title().starts_with("form|") {
            pump(Duration::from_secs(2), &mut 0);
            if title().starts_with("form|") {
                return edge;
            }
        }
        // On a new machine a process of Edge may crash before the page is
        // there, and Edge then never shows it. Nothing is typed yet.
        if !again && started.elapsed() > Duration::from_secs(60) {
            println!("again: Edge does not show the page");
            again = true;
            edge = open("profile again");
        }
        let windows = visible_windows();
        assert!(
            Instant::now() < limit,
            "{:?} is in front of {:?}",
            title(),
            windows.iter().map(|w| title_of(*w)).collect::<Vec<_>>()
        );
        if let Some(window) = windows.iter().find(|w| title_of(**w).starts_with("form|")) {
            click_into(*window);
        }
        pump(Duration::from_millis(500), &mut 0);
    }
}

fn close_edge(edge: Edge) {
    // The window may belong to a process that the one we started handed over to.
    for window in visible_windows() {
        if title_of(window).starts_with("form|") {
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/T", "/PID", &process.to_string()])
                .output();
        }
    }
    drop(edge);
    let limit = Instant::now() + Duration::from_secs(20);
    while visible_windows()
        .iter()
        .any(|window| title_of(*window).starts_with("form|"))
    {
        assert!(Instant::now() < limit, "the browser does not close");
        pump(Duration::from_millis(200), &mut 0);
    }
}

/// Answers every request with a page titled `form|`; returns the port.
fn serve_a_page() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream));
        }
    });
    port
}

fn answer(mut stream: std::net::TcpStream) {
    use std::io::{Read, Write};
    let mut request = [0; 4096];
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    // Edge tries https first: closing the connection sends it to http.
    if !matches!(stream.read(&mut request), Ok(read) if request[..read].starts_with(b"GET ")) {
        return;
    }
    let page = "<!doctype html><title>form|</title>";
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{page}",
        page.len()
    );
}

fn press_with_ctrl(vk: VIRTUAL_KEY) {
    press(VK_CONTROL, false);
    press(vk, false);
    press(vk, true);
    pump(Duration::from_millis(40), &mut 0);
    press(VK_CONTROL, true);
    pump(Duration::from_millis(300), &mut 0);
}

/// All of the text in the field with the focus.
fn copied_text() -> String {
    // SAFETY: plain calls. What an earlier test copied must not pass for the
    // text of a box that copied nothing.
    unsafe {
        if OpenClipboard(None).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
    press_with_ctrl(VK_A);
    press_with_ctrl(VK_C);
    const CF_UNICODETEXT: u32 = 13;
    for _ in 0..20 {
        // SAFETY: the text is read while the clipboard is open.
        unsafe {
            if OpenClipboard(None).is_ok() {
                let text = GetClipboardData(CF_UNICODETEXT).map(|data| {
                    let data = HGLOBAL(data.0);
                    let text = PCWSTR(GlobalLock(data) as *const u16);
                    let text = text.to_string().unwrap_or_default();
                    let _ = GlobalUnlock(data);
                    text
                });
                let _ = CloseClipboard();
                if let Ok(text) = text {
                    return text;
                }
            }
        }
        pump(Duration::from_millis(100), &mut 0);
    }
    String::new()
}

/// Types into the address bar, which puts the rest of a known address after
/// the caret: the Backspace of a correction must not stop at that.
fn run_in_the_address_bar(path: &str) {
    let folder = std::env::temp_dir().join(format!("easykey-address-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let edge = start_edge(
        &folder,
        &[
            format!("--host-resolver-rules=MAP * 127.0.0.1:{}", serve_a_page()),
            "http://start.test/".into(),
        ],
    );
    if path == "hook" {
        choose_us_in(unsafe { GetForegroundWindow() });
    }
    // An address that was typed before is one Edge completes. It writes its
    // list of them in its own time.
    let mut completed = String::new();
    for visit in 1..=8 {
        press_with_ctrl(VK_L);
        type_keys("vietnam");
        press(VK_OEM_PERIOD, false);
        press(VK_OEM_PERIOD, true);
        type_keys("test\n");
        pump(Duration::from_secs(4), &mut 0);
        println!("{:?}", title_of(unsafe { GetForegroundWindow() }));
        if visit == 1 {
            continue;
        }
        press_with_ctrl(VK_L);
        type_keys("vie");
        pump(Duration::from_millis(500), &mut 0);
        completed = copied_text();
        println!("visit {visit}: {completed:?}");
        if completed.contains("vietnam.test") {
            break;
        }
    }
    let front = unsafe { GetForegroundWindow() };
    let mut score = Score::default();
    let mut cases = vec![
        ("vieetj ", "việt "),
        ("vieetj nam ddepj ", "việt nam đẹp "),
        ("vieets<<<eets ", "vết "),
        ("tieengs vieetj ", "tiếng việt "),
    ];
    if path == "text service" {
        // As without a keyboard of ours: the bar completes the word, and the
        // first Backspace takes only what it added.
        cases.extend([
            ("vie", "vietnam.test"),
            ("vie<", "vie"),
            ("vie<etj ", "việt "),
            ("vieetj <s", "viết"),
        ]);
    }
    for (keys, expected) in cases {
        score.judge(&format!("{path} address bar {keys:?}"), || {
            back_to(front);
            press_with_ctrl(VK_L);
            type_keys(keys);
            if expected.ends_with(".test") {
                pump(Duration::from_millis(500), &mut 0);
            }
            let got = copied_text();
            (got.trim_end_matches('/').ends_with(expected), got)
        });
    }
    close_edge(edge);
    assert!(
        completed.contains("vietnam.test"),
        "Edge completes nothing: {completed:?}"
    );
    score.finish();
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn address_bar_through_the_text_service() {
    select_easykey();
    run_in_the_address_bar("text service");
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn address_bar_through_the_hook() {
    select_us();
    run_in_the_address_bar("hook");
}

/// Firefox keeps the text and the word in progress in a way of its own.
fn run_in_firefox(path: &str) {
    let folder = std::env::temp_dir().join(format!("easykey-firefox-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let page = folder.join("form.html");
    std::fs::write(&page, FORM).unwrap();
    let url = format!("file:///{}", page.display().to_string().replace('\\', "/"));
    let firefox = start_firefox(&folder, &url);
    let front = unsafe { GetForegroundWindow() };
    if path == "hook" {
        choose_us_in(front);
    }
    // The first key wakes the text service of a new process.
    type_keys("a");
    pump(Duration::from_secs(3), &mut 0);
    // A new Firefox still fills its address bar after the page is there.
    let limit = Instant::now() + Duration::from_secs(40);
    let ready = || {
        press_with_ctrl(VK_L);
        press(VK_BACK, false);
        press(VK_BACK, true);
        type_keys("1");
        pump(Duration::from_millis(700), &mut 0);
        copied_text() == "1"
    };
    while !(ready() && ready()) {
        assert!(Instant::now() < limit, "the address bar takes no keys");
        back_to(front);
    }
    let mut score = Score::default();
    for (keys, expected) in [
        ("vieetj ", "việt "),
        ("vieetj <", "việt"),
        ("vieetj <<", "việ"),
        ("vieetj <<<<<", ""),
        ("gox xem <", "gõ xem"),
        ("gox xem <<<", "gõ x"),
        ("gox xem <<<<<a", "gõa"),
        ("gox xem <<<<<<<", ""),
        ("gox xem  <<<<", "gõ x"),
        ("vieets<<<eets ", "vết "),
        ("tieengs vieetj ", "tiếng việt "),
    ] {
        for field in ["address bar", "page"] {
            score.judge(&format!("{path} Firefox {field} {keys:?}"), || {
                back_to(front);
                if field == "page" {
                    click_into(front);
                    pump(Duration::from_millis(300), &mut 0);
                    press(VK_F8, false);
                    press(VK_F8, true);
                    // On a busy machine the hook waits up to a second to hear
                    // what kind of field this is, and until then the keys show
                    // as they are: a Backspace takes away something else.
                    pump(Duration::from_millis(900), &mut 0);
                } else {
                    press_with_ctrl(VK_L);
                    press(VK_BACK, false);
                    press(VK_BACK, true);
                }
                pump(Duration::from_millis(500), &mut 0);
                type_keys(keys);
                pump(Duration::from_millis(500), &mut 0);
                // What was copied before would pass for an empty field.
                type_keys("1");
                let got = copied_text();
                (got == format!("{expected}1"), got)
            });
        }
    }
    close_edge(firefox);
    score.finish();
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and Firefox"]
fn firefox_through_the_text_service() {
    select_easykey();
    run_in_firefox("text service");
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and Firefox"]
fn firefox_through_the_hook() {
    select_us();
    run_in_firefox("hook");
}

/// The kinds of text field that apps made with Electron use: a plain one, the
/// message box of a chat (Enter sends), and the one of VS Code (EditContext,
/// not in old versions). F1 to F3 empty one and put the caret there, F4 a page
/// of notes, F5 a message box that looks for names as Discord does: of that one
/// the title has the text it could look at, which is none of a composition. A click puts the caret after the fourth sign of these two. The title
/// tells which, how often that was done, how many compositions there were
/// since (only a text service has any), and the text. "/" is a new line.
const ELECTRON_PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>form</title>
<style>
  body { margin: 0 }
  textarea, div { display: block; box-sizing: border-box; width: 100%; height: 19vh; border: 1px solid; white-space: pre-wrap }
</style>
<textarea id="plain"></textarea><div id="chat" contenteditable></div><div id="code" tabindex="0"></div><div id="notes" contenteditable></div>
<div id="names" contenteditable></div>
<script>
  let field = 0, emptied = 0, composed = 0, composing = false, ended = 0, keys = "", sent = "", seen = "";
  const context = "EditContext" in window ? new EditContext() : null;
  const written = () => [plain.value, sent + chat.innerText, context?.text ?? "", notes.innerText, seen][field];
  const tell = () => document.title = ["form", field, emptied, composed, keys,
    written().replaceAll("\u00a0", " ").replaceAll("\n", "/"), ""].join("|");
  addEventListener("input", e => { if (!e.isComposing) seen = names.innerText; tell(); });
  // As a list of names opens, the focus may go away from the box and back.
  names.addEventListener("input", () => {
    if (!/(^|\s)@$/.test(names.innerText)) return;
    names.blur();
    names.focus();
    getSelection().selectAllChildren(names);
    getSelection().collapseToEnd();
  });
  addEventListener("compositionend", () => { seen = names.innerText; tell(); });
  addEventListener("compositionstart", () => { composed++; tell(); });
  // As many chats do: Enter that comes with the end of a composition only
  // confirmed the word. The slow ones take a while to see that it is over.
  chat.addEventListener("compositionstart", () => composing = true);
  chat.addEventListener("compositionend", e => { ended = e.timeStamp; keys += "end "; setTimeout(() => { composing = false; keys += "free "; }, 100); });
  chat.addEventListener("keydown", e => {
    if (e.code == "Enter") keys += e.key + (e.isComposing ? " inside " : " ") + Math.round(e.timeStamp - ended) + " ";
    if (e.key != "Enter" || e.isComposing || e.keyCode == 229) return;
    e.preventDefault();
    if (composing) return;
    sent += chat.innerText + "/";
    chat.textContent = "";
    tell();
  });
  if (context) {
    code.editContext = context;
    const draw = () => { code.textContent = context.text; tell(); };
    context.addEventListener("textupdate", draw);
    context.addEventListener("compositionstart", () => { composed++; tell(); });
    code.addEventListener("keydown", e => {
      const at = context.selectionStart;
      const put = (from, text) => {
        e.preventDefault();
        context.updateText(from, at, text);
        context.updateSelection(from + text.length, from + text.length);
        draw();
      };
      if (e.isComposing) return;
      if (e.key == "Backspace" && at > 0) put(at - 1, "");
      if (e.key == "Enter") put(at, "\n");
    });
  }
  addEventListener("keydown", e => {
    const chosen = ["F1", "F2", "F3", "F4", "F5"].indexOf(e.key);
    if (chosen < 0) return;
    e.preventDefault();
    field = chosen;
    plain.value = chat.textContent = code.textContent = notes.textContent = names.textContent = seen = sent = keys = "";
    context?.updateText(0, context.text.length, "");
    context?.updateSelection(0, 0);
    [plain, chat, code, notes, names][field].focus();
    emptied++;
    composed = 0;
    tell();
  });
  addEventListener("mousedown", e => { if (field == 0 || field == 3) e.preventDefault(); });
  addEventListener("click", () => {
    if (field == 0) plain.setSelectionRange(4, 4);
    if (field != 3) return;
    const walk = document.createTreeWalker(notes, NodeFilter.SHOW_TEXT);
    getSelection().collapse(walk.nextNode(), 4);
  });
  plain.focus();
  tell();
</script>"#;

/// Starts an app made with Electron, whose program `ELECTRON` names.
fn start_electron(path: &str) -> Edge {
    start_electron_with(path, ELECTRON_PAGE)
}

fn start_electron_with(path: &str, page: &str) -> Edge {
    let program = std::env::var("ELECTRON").expect("ELECTRON: electron.exe");
    let folder = std::env::temp_dir().join(format!("easykey-electron-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("form.html"), page).unwrap();
    if let Ok(editor) = std::env::var("PROSEMIRROR") {
        std::fs::copy(editor, folder.join("editor.js")).unwrap();
    }
    std::fs::write(folder.join("package.json"), r#"{"main":"main.js"}"#).unwrap();
    let main = r#"
const { app, BrowserWindow } = require("electron");
app.setPath("userData", require("path").join(__dirname, process.argv[2]));
app.whenReady().then(() => new BrowserWindow({ width: 800, height: 600 }).loadFile("form.html"));
"#;
    std::fs::write(folder.join("main.js"), main).unwrap();
    let app = shows_the_page(|profile| {
        let app = std::process::Command::new(&program)
            .arg(&folder)
            .arg(profile)
            .spawn();
        Edge(app.expect("Electron"))
    });
    let front = unsafe { GetForegroundWindow() };
    if path == "hook" {
        choose_us_in(front);
    }
    // The first key wakes the text service of a new process.
    type_keys("a");
    pump(Duration::from_secs(3), &mut 0);
    app
}

/// Part `at` of the title of the page.
fn electron_says(at: usize) -> String {
    let title = title_of(unsafe { GetForegroundWindow() });
    // It ends in a sign, or it would lose a space at the end.
    let title = title.strip_suffix('|').unwrap_or(&title);
    title.splitn(6, '|').nth(at).unwrap_or("").to_owned()
}

fn empty_electron_field(key: VIRTUAL_KEY) {
    let before = electron_says(2);
    press(key, false);
    press(key, true);
    let limit = Instant::now() + Duration::from_secs(20);
    while electron_says(2) == before && Instant::now() < limit {
        pump(Duration::from_millis(100), &mut 0);
    }
    // On a busy machine the hook waits up to a second to hear what kind of
    // field this is.
    pump(Duration::from_millis(900), &mut 0);
}

/// The text of the field, once it is `expected` or no more is to come.
fn electron_text(expected: &str) -> String {
    let limit = Instant::now() + Duration::from_secs(5);
    while electron_says(5) != expected && Instant::now() < limit {
        pump(Duration::from_millis(100), &mut 0);
    }
    electron_says(5)
}

fn run_in_electron(path: &str) {
    let app = start_electron(path);
    let front = unsafe { GetForegroundWindow() };
    let mut score = Score::default();
    for (field, key) in [("plain", VK_F1), ("chat", VK_F2), ("code", VK_F3)] {
        for (keys, expected) in [
            ("vieetj ", "việt "),
            ("vieetj <<", "việ"),
            ("gox xem <<<<<a", "gõa"),
            ("vieets<<<eets ", "vết "),
            ("tieengs vieetj ", "tiếng việt "),
            // The wrong tone first, in the word and after it.
            ("vieejts ", "viết "),
            ("tieengs <f ", "tiềng "),
            // In the middle of a word: the chat must send all of it.
            ("xin chaof\ntooi teen", "xin chào/tôi tên"),
        ] {
            let mut absent = false;
            score.judge(&format!("{path} Electron {field} {keys:?}"), || {
                back_to(front);
                empty_electron_field(key);
                type_keys(keys);
                let got = electron_text(expected);
                let composed = electron_says(3);
                println!("{field} {keys:?}: {}", electron_says(4));
                absent = field == "code" && got.is_empty();
                // Only the text service composes; the hook sends letters.
                let own_path = (composed != "0") == (path == "text service");
                (
                    absent || got == expected && own_path,
                    format!("{got:?}, {composed} compositions {}", electron_says(4)),
                )
            });
            if absent {
                println!("::warning::no EditContext in this Electron");
                break;
            }
        }
    }
    // A pause in the middle of a word: the page gets it as finished text, and
    // the word goes on all the same.
    if path == "text service" {
        for (field, key) in [("plain", VK_F1), ("chat", VK_F2), ("code", VK_F3)] {
            for (keys, rest, expected) in [
                ("chaof tieeng", "s vieetj ", "chào tiếng việt "),
                ("chaof tieeng", "<<nj ", "chào tiện "),
            ] {
                let name = format!("{path} Electron {field} {keys:?}, a pause, {rest:?}");
                score.judge(&name, || {
                    back_to(front);
                    empty_electron_field(key);
                    type_keys(keys);
                    pump(Duration::from_millis(500), &mut 0);
                    type_keys(rest);
                    let got = electron_text(expected);
                    let empty = field == "code" && got.is_empty();
                    (
                        empty || got == expected,
                        format!("{got:?} {}", electron_says(4)),
                    )
                });
            }
        }
    }
    // The caret goes back to the end of a word, whose tone was wrong. Only the
    // text service sees what stands there.
    if path == "text service" {
        for (field, key) in [("plain", VK_F1), ("chat", VK_F2)] {
            // Also with a Backspace first, and with the same tone once more.
            for (keys, expected) in [
                ("f", "một tiềng "),
                ("<gf", "một tiềng "),
                ("<<ngs", "một tiếng "),
            ] {
                let name = format!("{path} Electron {field}, back to a word {keys:?}");
                score.judge(&name, || {
                    back_to(front);
                    empty_electron_field(key);
                    type_keys("mootj tieengs {");
                    // The page tells where the caret is now a moment later,
                    // and nobody goes on typing before that.
                    pump(Duration::from_millis(400), &mut 0);
                    type_keys(keys);
                    // Until something ends the word it is in a composition.
                    let got = electron_text(expected);
                    (got == expected, got)
                });
            }
        }
    }
    // No space at the end: the list must be there while the name is typed.
    for (keys, expected) in [
        ("2", "@"),
        ("2hieeu", "@hiêu"),
        ("2hieeus<<n", "@hin"),
        ("chaof 2nam ddi ", "chào @nam đi "),
        ("chaof 2nam", "chào @nam"),
        ("2nguyeexn vawn an", "@nguyễn văn an"),
    ] {
        score.judge(&format!("{path} Electron names {keys:?}"), || {
            back_to(front);
            empty_electron_field(VK_F5);
            for (at, part) in keys.split('2').enumerate() {
                if at > 0 {
                    press(VK_SHIFT, false);
                    type_key('2');
                    press(VK_SHIFT, true);
                }
                type_keys(part);
            }
            let got = electron_text(expected);
            (got == expected, format!("{got:?}"))
        });
    }
    close_edge(app);
    score.finish();
}

/// A message box made with ProseMirror, as the one of the Codex app is. It
/// keeps its own copy of the text and draws the page from that. F1 to F4 empty
/// it: a quiet page, a busy one as while an answer comes in, one that draws
/// the paragraph anew all the time, one that marks the last word, and one
/// that hardly ever looks at its keys.
/// `PROSEMIRROR` names the editor as one script, the global `pm`.
const PROSEMIRROR_PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>form</title>
<style>
  body { margin: 0 } .ProseMirror { height: 90vh; white-space: pre-wrap; word-wrap: break-word }
  .empty::before { content: "Ask for anything"; color: gray; float: left; height: 0; pointer-events: none }
</style>
<div id="box"></div><script src="editor.js"></script>
<script>
  const { EditorState, Plugin, PluginKey, EditorView, Decoration, DecorationSet, schema, keymap, baseKeymap, history } = pm;
  let kind = 0, emptied = 0, composed = 0, keys = "", ticks = 0;
  const key = new PluginKey("look");
  const look = new Plugin({ key, props: { decorations(state) {
    const found = [], first = state.doc.firstChild;
    if (state.doc.childCount == 1 && !first.content.size) found.push(Decoration.node(0, first.nodeSize, { class: "empty" }));
    else if (kind == 2) found.push(Decoration.node(0, first.nodeSize, { class: "tick" + ticks % 2 }));
    else if (kind == 3) {
      const word = /\S+\s*$/.exec(first.textContent);
      if (word) found.push(Decoration.inline(1 + word.index, 1 + first.content.size, { class: "word" }));
    }
    return DecorationSet.create(state.doc, found);
  } } });
  const fresh = () => EditorState.create({ schema, plugins: [look, history(), keymap(baseKeymap)] });
  const view = new EditorView(box, { state: fresh(), dispatchTransaction(tr) { view.updateState(view.state.apply(tr)); tell(); } });
  const tell = () => document.title = ["form", kind, emptied, composed, keys,
    view.state.doc.textBetween(0, view.state.doc.content.size, "/").replaceAll("\u00a0", " "), ""].join("|");
  view.dom.addEventListener("compositionstart", () => { composed++; tell(); });
  addEventListener("keydown", e => {
    const chosen = ["F1", "F2", "F3", "F4", "F5"].indexOf(e.key);
    if (chosen < 0) return;
    e.preventDefault();
    kind = chosen; composed = 0; emptied++;
    view.updateState(fresh()); view.focus(); tell();
  }, true);
  setInterval(() => {
    ticks++;
    if (kind == 1 || kind == 4) { const end = performance.now() + (kind == 1 ? 70 : 300); while (performance.now() < end); }
    if (kind == 2) view.dispatch(view.state.tr.setMeta(key, ticks));
  }, 100);
  view.focus(); tell();
</script>"#;

fn run_in_prosemirror(path: &str) {
    let app = start_electron_with(path, PROSEMIRROR_PAGE);
    let front = unsafe { GetForegroundWindow() };
    let mut score = Score::default();
    for (field, key) in [
        ("quiet", VK_F1),
        ("busy", VK_F2),
        ("redrawn", VK_F3),
        ("marked", VK_F4),
        ("stuck", VK_F5),
    ] {
        // "_" is a pause, "#" in front: as fast as fingers go.
        for (keys, expected) in [
            ("tieengs vieetj ", "tiếng việt "),
            ("vieets<<<eets ", "vết "),
            ("tieengs <f ", "tiềng "),
            ("vieejts ", "viết "),
            ("chaof tieeng_s vieetj ", "chào tiếng việt "),
            ("chaof_ tooi_ teen_ laf_ ", "chào tôi tên là "),
            ("chaof tieeng_<<nj ", "chào tiện "),
            // Back into the word before, and another mark on it.
            ("mootj hai_<<<<s ", "mốt "),
            ("mootj hai<<<<s ", "mốt "),
            ("#mootj hai<<<<s ", "mốt "),
            ("tieengs vieet<<<<<<f ", "tiền "),
            ("#tieengs vieet<<<<<<f ", "tiền "),
            ("#tieengs vieet<<<<<<f nhes ", "tiền nhé "),
            ("#tieengs <f ", "tiềng "),
            (
                "#nguwowif vieetj gox raats nhanh maf vaanx ddungs ",
                "người việt gõ rất nhanh mà vẫn đúng ",
            ),
        ] {
            score.judge(&format!("{path} ProseMirror {field} {keys:?}"), || {
                back_to(front);
                empty_electron_field(key);
                let (fast, keys) = keys.strip_prefix('#').map_or((false, keys), |k| (true, k));
                for (at, part) in keys.split('_').enumerate() {
                    if at > 0 {
                        pump(Duration::from_millis(500), &mut 0);
                    }
                    if fast {
                        roll_keys(part);
                    } else {
                        type_keys(part);
                    }
                }
                let got = electron_text(expected);
                let composed = electron_says(3);
                (got == expected, format!("{got:?}, {composed} compositions"))
            });
        }
    }
    close_edge(app);
    score.finish();
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed, Electron and ProseMirror"]
fn prosemirror_through_the_text_service() {
    select_easykey();
    run_in_prosemirror("text service");
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed, Electron and ProseMirror"]
fn prosemirror_through_the_hook() {
    select_us();
    run_in_prosemirror("hook");
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and Electron"]
fn electron_through_the_text_service() {
    select_easykey();
    run_in_electron("text service");
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and Electron"]
fn electron_through_the_hook() {
    select_us();
    run_in_electron("hook");
}

/// With capitals at sentence starts: a click after Enter may lead into the
/// middle of a sentence.
#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed, with capitals, and Electron"]
fn electron_after_a_click() {
    select_easykey();
    let app = start_electron("text service");
    let front = unsafe { GetForegroundWindow() };
    let mut score = Score::default();
    for (field, key) in [("plain", VK_F1), ("notes", VK_F4)] {
        for (click, expected) in [(false, "một hai/Ba "), (true, "một ba hai/")] {
            score.judge(&format!("Electron {field}, click: {click}"), || {
                back_to(front);
                empty_electron_field(key);
                type_keys("mootj hai\n");
                if click {
                    click_into(front);
                    pump(Duration::from_millis(500), &mut 0);
                }
                type_keys("ba ");
                let got = electron_text(expected);
                // An editable page may end in one more line.
                (
                    got.trim_end_matches('/') == expected.trim_end_matches('/'),
                    got,
                )
            });
        }
    }
    close_edge(app);
    score.finish();
}

/// Types into a file in VS Code, whose program `VSCODE` names, and reads what
/// it saved.
#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and VS Code"]
fn vs_code_through_the_text_service() {
    select_easykey();
    let program = std::env::var("VSCODE").expect("VSCODE: Code.exe");
    let folder = std::env::temp_dir().join(format!("easykey-code-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("typed.txt");
    std::fs::write(&file, "").unwrap();
    let app = shows_the_page(|profile| {
        let user = folder.join(profile).join("User");
        std::fs::create_dir_all(&user).unwrap();
        // Nothing but the editor: no welcome, no questions, no suggestions.
        let settings = r#"{
  "window.title": "form|${activeEditorShort}",
  "files.autoSave": "afterDelay",
  "files.autoSaveDelay": 200,
  "editor.wordBasedSuggestions": "off",
  "workbench.startupEditor": "none",
  "security.workspace.trust.enabled": false,
  "chat.disableAIFeatures": true,
  "telemetry.telemetryLevel": "off",
  "update.mode": "none"
}"#;
        std::fs::write(user.join("settings.json"), settings).unwrap();
        let app = std::process::Command::new(&program)
            .arg("--user-data-dir")
            .arg(folder.join(profile))
            .arg("--extensions-dir")
            .arg(folder.join("extensions"))
            .args(["--skip-welcome", "--skip-release-notes", "--new-window"])
            .arg(&file)
            .spawn();
        Edge(app.expect("VS Code"))
    });
    let front = unsafe { GetForegroundWindow() };
    // The first key wakes the text service of a new process.
    type_keys("a");
    pump(Duration::from_secs(5), &mut 0);
    let mut score = Score::default();
    for (keys, expected) in [
        ("vieetj ", "việt "),
        ("gox xem <<<<<a", "gõa"),
        ("vieets<<<eets ", "vết "),
        ("tieengs vieetj ", "tiếng việt "),
        ("xin chaof\ntooi teen", "xin chào/tôi tên"),
    ] {
        score.judge(&format!("VS Code {keys:?}"), || {
            back_to(front);
            let saved = || {
                let text = std::fs::read_to_string(&file).unwrap_or_default();
                text.replace("\r\n", "\n").replace('\n', "/")
            };
            let wait_for = |text: &str| {
                let limit = Instant::now() + Duration::from_secs(10);
                while saved() != text && Instant::now() < limit {
                    pump(Duration::from_millis(100), &mut 0);
                }
                saved()
            };
            type_keys("@<");
            wait_for("");
            type_keys(keys);
            let got = wait_for(expected);
            (got == expected, got)
        });
    }
    // Who typed: the text service says so in its log, by process.
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(front, Some(&mut process)) };
    let log = std::env::var("LOCALAPPDATA").unwrap() + r"\EasyKey\tip-ipc.log";
    let log = std::fs::read_to_string(log).unwrap_or_default();
    let ours: Vec<&str> = log
        .lines()
        .filter(|line| line.starts_with(&format!("pid={process} ")))
        .collect();
    println!("{ours:#?}");
    close_edge(app);
    score.finish();
    assert!(
        ours.iter().any(|line| line.contains("focus owns=true")),
        "the hook typed"
    );
}

/// The field to try EasyKey in is one of its own windows, where Windows may
/// keep the keys from its hook.
#[test]
#[ignore = "types on the desktop; needs the welcome window of EasyKey 2.0"]
fn into_the_welcome_window() {
    let limit = Instant::now() + Duration::from_secs(30);
    let window = loop {
        let open = visible_windows()
            .into_iter()
            .find(|window| title_of(*window) == "EasyKey");
        if let Some(window) = open {
            break window;
        }
        assert!(Instant::now() < limit, "no welcome window");
        pump(Duration::from_millis(500), &mut 0);
    };
    pump(Duration::from_secs(2), &mut 0);
    let mut score = Score::default();
    for (keys, expected) in [
        ("tooi teen laf ", "tôi tên là "),
        ("xin chaof tieengs vieetj ", "xin chào tiếng việt "),
        ("vieets<<<eets ", "vết "),
    ] {
        score.judge(&format!("welcome {keys:?}"), || {
            back_to(window);
            press_with_ctrl(VK_A);
            press(VK_BACK, false);
            press(VK_BACK, true);
            pump(Duration::from_millis(500), &mut 0);
            type_keys(keys);
            pump(Duration::from_millis(500), &mut 0);
            let got = copied_text();
            (got == expected, got)
        });
    }
    score.finish();
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn edge_through_the_text_service() {
    select_easykey();
    run_in_edge("text service");
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn edge_through_the_hook() {
    select_us();
    run_in_edge("hook");
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn through_the_text_service() {
    select_easykey();
    run_cases("text service");
    // The caret goes back to the end of a word, whose tone was wrong. Only the
    // text service sees what stands there, and only in a box with a text store.
    let mut score = Score::default();
    score.judge("text service RichEdit, back to a word", || {
        let (window, edit) = text_box(w!("RICHEDIT50W"), true);
        type_keys("mootj tieengs {f ");
        let got = text_of(edit);
        close(window);
        (got.trim_end() == "một tiềng", format!("{got:?}"))
    });
    score.finish();
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn through_the_hook() {
    select_us();
    run_cases("hook");
}

/// The first word after Legacy goes, again and again: [`run_beside_legacy`]
/// gives only one such word in each run, and it is rarely wrong.
#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed and Windows 11"]
fn the_first_word_after_legacy() {
    const ROUNDS: usize = 60;
    unsafe { LoadLibraryW(w!("Msftedit.dll")) }.expect("RichEdit");
    select_easykey();
    let folder = std::env::temp_dir().join(format!("easykey-first-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let program = folder.join("EasyKey.exe");
    std::fs::copy(r"C:\Windows\System32\PING.EXE", &program).unwrap();
    let start_legacy = || {
        std::process::Command::new(&program)
            .args(["-t", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    };
    let word_in = |class, store| {
        let (window, edit) = text_box(class, store);
        pump(Duration::from_millis(1000), &mut 0);
        type_keys("tieengs ");
        let got = text_of(edit);
        close(window);
        got
    };
    let (mut wrong, mut disturbed) = (0, 0);
    for round in 1..=ROUNDS {
        let mut legacy = start_legacy();
        let beside = [word_in(w!("EDIT"), false), word_in(w!("RICHEDIT50W"), true)];
        legacy.kill().unwrap();
        legacy.wait().unwrap();
        DISTURBED.store(false, Ordering::Relaxed);
        let start = Instant::now();
        let after = word_in(w!("EDIT"), false);
        let verdict = if DISTURBED.load(Ordering::Relaxed) {
            disturbed += 1;
            "again"
        } else if after == "tiếng " {
            "ok   "
        } else {
            wrong += 1;
            "WRONG"
        };
        println!(
            "{verdict} {round}: beside {beside:?}, after {after:?} in {:?}",
            start.elapsed()
        );
    }
    println!("{wrong} wrong of {ROUNDS}, {disturbed} disturbed by another window");
    // The person quits Legacy from the tray and stays in the same box.
    let mut stays_wrong = 0;
    for round in 1..=5 {
        let mut legacy = start_legacy();
        let (window, edit) = text_box(w!("EDIT"), false);
        pump(Duration::from_millis(1000), &mut 0);
        type_keys("tieengs ");
        legacy.kill().unwrap();
        legacy.wait().unwrap();
        pump(Duration::from_millis(1000), &mut 0);
        type_keys("tieengs ");
        let got = text_of(edit);
        close(window);
        println!("same box {round}: {got:?}");
        stays_wrong += usize::from(got != "tieengs tiếng ");
    }
    println!("same box: {stays_wrong} wrong of 5");
    assert!(wrong <= 1, "{wrong} first words wrong");
    assert!(stays_wrong <= 1, "{stays_wrong} wrong in the same box");
}

/// The Vietnamese keyboards Windows has besides EasyKey: class, profile, name.
fn windows_vietnamese_keyboards() -> Vec<(GUID, GUID, String)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
                .expect("input profiles");
        let list = profiles
            .cast::<ITfInputProcessorProfileMgr>()
            .and_then(|manager| manager.EnumProfiles(LANGID_VI_VN))
            .expect("keyboards");
        let mut found = Vec::new();
        loop {
            let mut item = [TF_INPUTPROCESSORPROFILE::default()];
            let mut count = 0;
            let _ = list.Next(&mut item, &mut count);
            if count == 0 {
                return found;
            }
            let item = &item[0];
            let is_text_service = item.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR;
            if is_text_service && item.catid == GUID_TFCAT_TIP_KEYBOARD && item.clsid != CLSID_TIP {
                let name = profiles
                    .GetLanguageProfileDescription(&item.clsid, item.langid, &item.guidProfile)
                    .map(|name| name.to_string())
                    .unwrap_or_default();
                found.push((item.clsid, item.guidProfile, name));
            }
        }
    }
}

/// Windows brings Vietnamese keyboards of its own. Beside one of them the
/// hook types, and no mark may come twice.
#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn beside_the_keyboard_of_windows() {
    let others = windows_vietnamese_keyboards();
    println!("keyboards of Windows: {others:?}");
    unsafe { LoadLibraryW(w!("Msftedit.dll")) }.expect("RichEdit");
    let mut score = Score::default();
    let mut check = |keyboard: &str| {
        for (class, store) in [(w!("EDIT"), false), (w!("RICHEDIT50W"), true)] {
            score.judge(&format!("{keyboard}, text store {store}"), || {
                let (window, edit) = text_box(class, store);
                type_keys("tieengs vieetj ");
                let got = text_of(edit);
                close(window);
                (got == "tiếng việt ", got)
            });
        }
    };
    select_us();
    check("US");
    for (class, profile, name) in others {
        println!("select {name}");
        select_keyboard(
            TF_PROFILETYPE_INPUTPROCESSOR,
            LANGID_VI_VN,
            class,
            profile,
            HKL::default(),
        );
        if name.contains("Telex") {
            check(&name);
        }
        select_easykey();
        check("EasyKey again");
    }
    score.finish();
}

/// Does the text service of this thread belong to EasyKey?
fn is_easykey_chosen() -> bool {
    easykey_language().is_some()
}

/// The language that EasyKey is chosen under in this thread, if it is.
fn easykey_language() -> Option<u16> {
    let mut active = TF_INPUTPROCESSORPROFILE::default();
    unsafe {
        CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .and_then(|profiles| profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active))
        .ok()?;
    }
    (active.clsid == CLSID_TIP).then_some(active.langid)
}

/// The layout is Vietnamese with those too, so only the text service can tell
/// the shell that EasyKey is not the one in use.
fn chooses_itself_over_the_keyboards_of_windows() {
    for (class, profile, name) in windows_vietnamese_keyboards() {
        let (window, _) = text_box(w!("RICHEDIT50W"), true);
        wait(Duration::from_millis(1500));
        assert!(is_easykey_chosen(), "before {name}");
        select_keyboard(
            TF_PROFILETYPE_INPUTPROCESSOR,
            LANGID_VI_VN,
            class,
            profile,
            HKL::default(),
        );
        assert!(!is_easykey_chosen(), "{name} chosen by hand");
        close(window);
        let (window, _) = text_box(w!("RICHEDIT50W"), true);
        wait(Duration::from_millis(1500));
        assert!(!is_easykey_chosen(), "{name} stays in the next window");
        press_switch_keys();
        if !is_easykey_chosen() {
            // They led to English, which needs no keyboard.
            press_switch_keys();
        }
        assert!(is_easykey_chosen(), "the switch keys, after {name}");
        println!("ok   {name}");
        close(window);
    }
}

fn press_switch_keys() {
    press(VK_MENU, false);
    press(VK_Z, false);
    press(VK_Z, true);
    press(VK_MENU, true);
    wait(Duration::from_millis(1500));
}

/// ENG in Windows goes with the English mode, VIE with the other two.
fn follows_the_mode() {
    let (window, _) = text_box(w!("RICHEDIT50W"), true);
    wait(Duration::from_millis(1500));
    // V, EV, E and V again.
    for language in [LANGID_VI_VN, LANGID_VI_VN, LANGID_EN_US, LANGID_VI_VN] {
        assert_eq!(easykey_language(), Some(language));
        press_switch_keys();
    }
    // Now EV. The other way round, as Win+Space does.
    let select = |language, profile| {
        select_keyboard(
            TF_PROFILETYPE_INPUTPROCESSOR,
            language,
            CLSID_TIP,
            profile,
            HKL::default(),
        );
        wait(Duration::from_millis(1500));
    };
    select(LANGID_EN_US, PROFILE_EN);
    type_keys("vieetj ");
    let english = text_of(unsafe { GetFocus() });
    select(LANGID_VI_VN, PROFILE_VI);
    type_keys("vieetj ");
    let both = text_of(unsafe { GetFocus() });
    close(window);
    assert_eq!((&*english, &*both), ("vieetj ", "vieetj việt "));
    // Back to V: past E.
    let (window, _) = text_box(w!("RICHEDIT50W"), true);
    press_switch_keys();
    press_switch_keys();
    assert_eq!(easykey_language(), Some(LANGID_VI_VN));
    close(window);
    println!("ok   ENG and VIE follow the mode, and lead it");
    // Not our keys here, but the ones Windows has for it.
    let (window, edit) = text_box(w!("RICHEDIT50W"), true);
    wait(Duration::from_millis(1500));
    press_alt_shift(true);
    type_keys("vieetj ");
    let english = easykey_language();
    press_alt_shift(true);
    type_keys("vieetj ");
    let got = (english, easykey_language(), text_of(edit));
    close(window);
    let wanted = "vieetj việt ".to_string();
    assert_eq!(got, (Some(LANGID_EN_US), Some(LANGID_VI_VN), wanted));
    println!("ok   Alt+Shift of Windows leads the mode");
}

/// Windows goes from VIE to ENG and back with the same keys, by itself.
fn press_alt_shift(shift_first: bool) {
    press(VK_LMENU, false);
    press(VK_LSHIFT, false);
    wait(Duration::from_millis(50));
    press(if shift_first { VK_LSHIFT } else { VK_LMENU }, true);
    press(if shift_first { VK_LMENU } else { VK_LSHIFT }, true);
    wait(Duration::from_millis(1500));
}

/// The person made Alt+Shift the switch keys of EasyKey. One press is one
/// step, and Windows must not take one of its own as well.
#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed with Alt+Shift as switch keys"]
fn alt_shift_as_switch_keys() {
    unsafe { LoadLibraryW(w!("Msftedit.dll")) }.expect("RichEdit");
    let (window, edit) = text_box(w!("RICHEDIT50W"), true);
    wait(Duration::from_millis(1500));
    let mut seen = Vec::new();
    let mut wanted = Vec::new();
    for shift_first in [true, false] {
        for (language, typed) in [
            (LANGID_VI_VN, "banh việt "),
            (LANGID_VI_VN, "banh việt "),
            (LANGID_EN_US, "banh vieetj "),
        ] {
            unsafe { SetWindowTextW(edit, w!("")) }.unwrap();
            type_keys("banh vieetj ");
            seen.push((easykey_language(), text_of(edit)));
            wanted.push((Some(language), typed.to_string()));
            press_alt_shift(shift_first);
        }
    }
    close(window);
    println!("{seen:?}");
    assert_eq!(seen, wanted);
}

/// Nobody has to press Win+Space: EasyKey chooses itself, but not again once
/// the person chose another keyboard.
#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed with choose_keyboard on"]
fn chooses_itself() {
    unsafe { LoadLibraryW(w!("Msftedit.dll")) }.expect("RichEdit");
    let mut score = Score::default();
    let mut check = |when: &str, by_text_service: bool| {
        // The mode goes with the keyboard: under ENG it is English.
        let expected = if by_text_service {
            "việt "
        } else {
            "vieetj "
        };
        score.judge(when, || {
            let (window, edit) = text_box(w!("RICHEDIT50W"), true);
            wait(Duration::from_millis(1500));
            type_keys("vie");
            let composing = is_composing();
            type_keys("etj ");
            let got = text_of(edit);
            close(window);
            (
                got == expected && composing == by_text_service,
                format!("{got:?}, text service: {composing}"),
            )
        });
    };
    check("at first", true);
    check("the next window", true);
    follows_the_mode();
    // As Win+Space does while a window of ours is in front.
    let (window, _) = text_box(w!("RICHEDIT50W"), true);
    wait(Duration::from_millis(2500));
    select_us();
    wait(Duration::from_millis(1000));
    close(window);
    check("after choosing the US keyboard", false);
    check("and in the next window", false);
    let (window, _) = text_box(w!("RICHEDIT50W"), true);
    press_switch_keys();
    close(window);
    check("after the switch keys", true);
    score.finish();
    chooses_itself_over_the_keyboards_of_windows();
}

const STORE_APP: PCWSTR = w!("EasyKey store app");
const STORE_APP_COMPOSING: PCWSTR = w!("EasyKey store app, composing");

/// Not a test by itself: the text box of the next one, inside the sandbox
/// that Windows puts Store apps in.
#[test]
#[ignore = "started by into_a_store_app"]
fn store_app() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        LoadLibraryW(w!("Msftedit.dll")).expect("RichEdit");
        let (window, edit) = open_box(STORE_APP, w!("RICHEDIT50W"), true);
        let limit = Instant::now() + Duration::from_secs(60);
        let mut composed = false;
        while IsWindow(Some(window)).as_bool() && Instant::now() < limit {
            if GetForegroundWindow() == window && GetFocus() != edit {
                let _ = SetFocus(Some(edit));
            }
            pump(Duration::from_millis(5), &mut 0);
            if !composed && is_composing() {
                composed = true;
                let _ = SetWindowTextW(window, STORE_APP_COMPOSING);
            }
        }
    }
}

/// Starts this program again as a Store app.
fn start_store_app() -> HANDLE {
    let name = w!("EasyKey.TypingTest");
    let folder = std::env::temp_dir().join(format!("easykey-store-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let program = folder.join("store-app.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let granted = std::process::Command::new("icacls")
        .arg(&folder)
        .args(["/grant", "*S-1-15-2-1:(OI)(CI)(RX)", "/t", "/q"])
        .status()
        .unwrap();
    assert!(granted.success());
    let mut command: Vec<u16> = format!(
        "\"{}\" --ignored --nocapture --exact store_app",
        program.display()
    )
    .encode_utf16()
    .chain([0])
    .collect();
    unsafe {
        let container = CreateAppContainerProfile(name, name, name, None)
            .or_else(|_| DeriveAppContainerSidFromAppContainerName(name))
            .expect("a sandbox");
        let mut rights = SECURITY_CAPABILITIES {
            AppContainerSid: container,
            ..Default::default()
        };
        let mut size = 0;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
        let mut list = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(list.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut size).unwrap();
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
            Some((&raw mut rights).cast()),
            std::mem::size_of::<SECURITY_CAPABILITIES>(),
            None,
            None,
        )
        .unwrap();
        let startup = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOEXW>() as u32,
                ..Default::default()
            },
            lpAttributeList: list,
        };
        let mut process = PROCESS_INFORMATION::default();
        CreateProcessW(
            None,
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            EXTENDED_STARTUPINFO_PRESENT,
            None,
            None,
            &startup.StartupInfo,
            &mut process,
        )
        .expect("a sandboxed process");
        process.hProcess
    }
}

#[test]
#[ignore = "types on the desktop; needs EasyKey 2.0 installed"]
fn into_a_store_app() {
    select_easykey();
    let process = start_store_app();
    let limit = Instant::now() + Duration::from_secs(30);
    let window = loop {
        if let Ok(window) = unsafe { FindWindowW(PCWSTR::null(), STORE_APP) } {
            break window;
        }
        assert!(Instant::now() < limit, "the store app shows no window");
        pump(Duration::from_millis(200), &mut 0);
    };
    // The window can be found a moment before the box in it is made.
    let edit = loop {
        if let Ok(edit) = unsafe { FindWindowExW(Some(window), None, w!("RICHEDIT50W"), None) } {
            break edit;
        }
        assert!(Instant::now() < limit, "the store app has no text box");
        pump(Duration::from_millis(100), &mut 0);
    };
    while unsafe { GetForegroundWindow() } != window {
        assert!(Instant::now() < limit, "the store app is not in front");
        click_into(window);
        pump(Duration::from_millis(500), &mut 0);
    }
    // The text service connects to the shell first.
    pump(Duration::from_secs(3), &mut 0);
    let mut score = Score::default();
    for (keys, expected) in [
        ("tieengs vieetj ", "tiếng việt "),
        ("dduwowngf, 1 2", "đường, 1 2"),
        ("tieengs <<<", "tiế"),
        ("casch chaof banj nhes ", "cách chào bạn nhé "),
    ] {
        score.judge(&format!("store app {keys:?}"), || {
            // A message to select it all does nothing while a word is
            // being typed.
            type_keys("@<");
            type_keys(keys);
            pump(Duration::from_millis(300), &mut 0);
            let got = text_of(edit);
            (got == expected, got)
        });
    }
    let composed = title_of(window) == unsafe { STORE_APP_COMPOSING.to_string() }.unwrap();
    unsafe {
        let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        let _ = TerminateProcess(process, 0);
        let _ = DeleteAppContainerProfile(w!("EasyKey.TypingTest"));
    }
    score.finish();
    assert!(composed, "the hook typed, not the text service");
}
