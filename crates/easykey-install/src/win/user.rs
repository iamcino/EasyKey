//! Per-user steps. They run as the person who started the installer, not
//! as the administrator who approved it: the two can be different accounts.

use super::{known_folder, link, machine, quoted, registry, Handle, Wide};
use crate::legacy::{is_legacy_image, run_value_points_to_legacy, LEGACY_RUN_VALUES};
use crate::names::*;
use std::io;
use std::path::{Path, PathBuf};
use windows::core::{s, w, BOOL, GUID, PCWSTR};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HANDLE, HINSTANCE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenProcessToken, WaitForSingleObject,
    INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayoutList, HKL};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, ShellExecuteExW, SEE_MASK_NOASYNC,
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr, GUID_TFCAT_TIP_KEYBOARD,
    TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION,
    TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// `GUID_TFCAT_TIP_KEYBOARD`.
const TIP_KEYBOARD_CATEGORY: &str = "{34745C63-B2F0-4784-8B67-5E12C8701A31}";

pub fn user_data_dir() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_LocalAppData)?.join(USER_DATA_DIR))
}

/// What EasyKey Legacy wrote for EasyKey to read, if it did.
pub fn legacy_settings() -> Option<String> {
    let folder = known_folder(&FOLDERID_LocalAppData).ok()?;
    let file = folder.join(LEGACY_SETTINGS);
    // 10,000 shortcuts of the longest kind do not fit; no real table is near.
    let small = std::fs::metadata(&file).ok()?.len() <= 16 << 20;
    small.then(|| std::fs::read_to_string(file).ok())?
}

/// Start with Windows, in the tray.
pub fn set_autostart(shell: Option<&Path>) -> io::Result<()> {
    match shell {
        Some(shell) => {
            let command = format!("{} {SHELL_TRAY_ARG}", quoted(shell));
            if registry::text(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE).as_ref() == Some(&command) {
                return Ok(());
            }
            registry::set(
                HKEY_CURRENT_USER,
                RUN_KEY,
                &[(RUN_VALUE, registry::Value::Text(&command))],
            )
        }
        None => registry::delete_value(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE),
    }
}

/// What a person chooses in the installer that belongs to their settings.
/// `None` leaves the setting as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    /// A name from [`MATERIALS`], or from [`SEASONS`].
    pub material: Option<String>,
    pub start_with_windows: Option<bool>,
}

pub fn leave_choices(choices: &Choices) -> io::Result<()> {
    let start = choices
        .start_with_windows
        .map(|on| if on { "1" } else { "0" });
    let values: Vec<_> = [
        (CHOSEN_MATERIAL, choices.material.as_deref()),
        (CHOSEN_START, start),
    ]
    .into_iter()
    .filter_map(|(name, value)| Some((name, registry::Value::Text(value?))))
    .collect();
    if values.is_empty() {
        return Ok(());
    }
    registry::set(HKEY_CURRENT_USER, SETTINGS_KEY, &values)
}

/// The choices, once: they are gone after this.
pub fn take_choices() -> Choices {
    let take = |name| {
        let value = registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, name)?;
        registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, name).ok()?;
        Some(value)
    };
    Choices {
        material: take(CHOSEN_MATERIAL),
        start_with_windows: take(CHOSEN_START).map(|value| value == "1"),
    }
}

/// The material that this user's settings name now, or the season if they
/// chose the one it is.
pub fn material_in_use(season: Option<&str>) -> Option<String> {
    let settings = registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, SETTINGS_VALUE)?;
    let settings: serde_json::Value = serde_json::from_str(&settings).ok()?;
    let text = |key| settings.get(key).and_then(|value| value.as_str());
    // Up to 2.0.4 there was one season.
    let christmas = settings.get("christmas").and_then(|on| on.as_bool()) == Some(true);
    let chosen = text("season").or(christmas.then_some(SEASONS[0]));
    if chosen.is_some() && chosen == season {
        return chosen.map(str::to_owned);
    }
    text("material").map(str::to_owned)
}

/// Writes the logo of the keyboard, V or E, that the taskbar shows. False if
/// it was the same. The file is never missing on the way: Windows would show
/// VIE or ENG in its place, and not look again before the next sign-in.
pub fn write_keyboard_icon(english: bool, icon: &[u8]) -> io::Result<bool> {
    let folder = user_data_dir()?;
    let file = folder.join(KEYBOARD_ICONS[usize::from(english)]);
    if std::fs::read(&file).is_ok_and(|now| now == icon) {
        return Ok(false);
    }
    std::fs::create_dir_all(&folder)?;
    let new = file.with_extension("new");
    std::fs::write(&new, icon)?;
    std::fs::rename(new, file)?;
    Ok(true)
}

/// Before the shell has drawn them once.
fn first_keyboard_icons() -> io::Result<()> {
    const FIRST: [&[u8]; 2] = [
        include_bytes!("../../../../assets/keyboard-v.ico"),
        include_bytes!("../../../../assets/keyboard-e.ico"),
    ];
    for (english, icon) in [false, true].into_iter().zip(FIRST) {
        if !user_data_dir()?
            .join(KEYBOARD_ICONS[usize::from(english)])
            .exists()
        {
            write_keyboard_icon(english, icon)?;
        }
    }
    Ok(())
}

/// Is the keyboard in this user's list?
fn has_keyboard(language: u16, profile: u128) -> bool {
    let name = format!("{language:04X}:{}{}", guid(CLSID_TIP), guid(profile));
    ["vi", "vi-VN", "en-US"].iter().any(|tag| {
        let list = format!(r"Control Panel\International\User Profile\{tag}");
        registry::has_value(HKEY_CURRENT_USER, &list, &name)
    })
}

/// Puts the keyboards of now where the ones up to 2.0.2 were, and selects
/// EasyKey again. Nothing happens where they are not.
pub fn replace_old_keyboards() -> io::Result<()> {
    let mut found = false;
    for (language, old, new) in [
        (LANGID_VI, OLD_PROFILE_VI, PROFILE_VI),
        (LANGID_EN, OLD_PROFILE_EN, PROFILE_EN),
    ] {
        if has_keyboard(language, old) {
            first_keyboard_icons()?;
            install_profile(language, new, true)?;
            install_profile(language, old, false)?;
            found = true;
        }
    }
    if found {
        // SAFETY: a second time in one thread changes nothing.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        select_keyboard(false)?;
    }
    Ok(())
}

/// Adds EasyKey to this user's keyboards, or removes it. It comes under
/// Vietnamese, and under English for who has that in Windows: without it
/// there, only the hook could type while Windows says ENG.
pub fn set_keyboard(enabled: bool) -> io::Result<()> {
    if enabled {
        first_keyboard_icons()?;
        install_profile(LANGID_VI, PROFILE_VI, true)?;
        let added = registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, ENGLISH_ADDED).is_some();
        if !added && has_language(LANGID_EN) {
            install_profile(LANGID_EN, PROFILE_EN, true)?;
            registry::set(
                HKEY_CURRENT_USER,
                SETTINGS_KEY,
                &[(ENGLISH_ADDED, registry::Value::Text("1"))],
            )?;
        }
        return Ok(());
    }
    // They may not be there, and then there is nothing to do.
    let _ = install_profile(LANGID_EN, OLD_PROFILE_EN, false);
    let _ = install_profile(LANGID_VI, OLD_PROFILE_VI, false);
    let _ = install_profile(LANGID_EN, PROFILE_EN, false);
    let _ = registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, ENGLISH_ADDED);
    install_profile(LANGID_VI, PROFILE_VI, false)?;
    forget_keyboard_order(LANGID_EN)?;
    forget_keyboard_order(LANGID_VI)
}

fn install_profile(language: u16, profile: u128, enabled: bool) -> io::Result<()> {
    type InstallLayoutOrTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
    const ILOT_UNINSTALL: u32 = 1;
    let profile = format!("0x{language:04X}:{}{}", guid(CLSID_TIP), guid(profile));
    // SAFETY: input.dll has the function with this signature, and the text
    // ends with a NUL and outlives the call.
    unsafe {
        let library = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let function = GetProcAddress(library, s!("InstallLayoutOrTip"))
            .ok_or_else(io::Error::last_os_error)?;
        let install: InstallLayoutOrTip = std::mem::transmute(function);
        let flags = if enabled { 0 } else { ILOT_UNINSTALL };
        if !install(Wide::new(profile).ptr(), flags).as_bool() {
            return Err(io::Error::other("InstallLayoutOrTip"));
        }
    }
    Ok(())
}

/// Does this user have a keyboard for `language`?
fn has_language(language: u16) -> bool {
    let mut layouts = [HKL::default(); 64];
    // SAFETY: Windows writes at most as many as fit.
    let count = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) };
    layouts
        .iter()
        .take(count.max(0) as usize)
        .any(|layout| layout.0 as usize as u16 == language)
}

/// Makes EasyKey the keyboard in use, for the apps to come and most open
/// ones: the one under English where `english` is wanted, else the one under
/// Vietnamese. Fails if it is not in this user's list. The calling thread
/// needs COM.
pub fn select_keyboard(english: bool) -> io::Result<()> {
    let (language, profile) = if english {
        (LANGID_EN, PROFILE_EN)
    } else {
        (LANGID_VI, PROFILE_VI)
    };
    // SAFETY: plain COM calls, with pointers to values that outlive them.
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        profiles.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            language,
            &GUID::from_u128(CLSID_TIP),
            &GUID::from_u128(profile),
            HKL::default(),
            TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        )?;
    }
    Ok(())
}

/// Which EasyKey this user types with now: under English, under Vietnamese,
/// or none. The calling thread needs COM.
pub fn selected_keyboard() -> Option<bool> {
    let mut active = TF_INPUTPROCESSORPROFILE::default();
    // SAFETY: plain COM calls, with a pointer to a value that outlives them.
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER).ok()?;
        profiles
            .GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)
            .ok()?;
    }
    (active.clsid == GUID::from_u128(CLSID_TIP)).then_some(active.langid == LANGID_EN)
}

/// Lets the taskbar read the logo of the keyboard again. It only does when
/// the keyboard changes: so to the EasyKey of the other language, if the
/// user has it. Then call `select_keyboard` with the answer in a moment.
/// Where EasyKey is not in use, or not the one under VIE or ENG whose logo
/// `changed`, the next change shows the new logo.
pub fn leave_keyboard_for_a_moment(changed: [bool; 2]) -> Option<bool> {
    if changed == [false; 2] {
        return None;
    }
    let english = selected_keyboard().filter(|english| changed[usize::from(*english)])?;
    select_keyboard(!english).ok()?;
    Some(english)
}

/// Windows keeps the removed keyboard in its list order. The entries are
/// numbered from 0 and read until the first gap, so only the last one can
/// go without hiding others. One in the middle is left.
fn forget_keyboard_order(language: u16) -> io::Result<()> {
    let list = format!(
        r"Software\Microsoft\CTF\SortOrder\AssemblyItem\0x{language:08x}\{TIP_KEYBOARD_CATEGORY}"
    );
    let item = |index: u32| format!(r"{list}\{index:08x}");
    let count = (0..)
        .take_while(|&index| registry::exists(HKEY_CURRENT_USER, &item(index)))
        .count() as u32;
    let Some(last) = count.checked_sub(1).map(item) else {
        return Ok(());
    };
    match registry::text(HKEY_CURRENT_USER, &last, "CLSID") {
        Some(clsid) if clsid.eq_ignore_ascii_case(&guid(CLSID_TIP)) => {
            registry::delete_key(HKEY_CURRENT_USER, &last)
        }
        _ => Ok(()),
    }
}

/// After the keyboard is removed. The folder stays where it holds more.
pub fn delete_keyboard_icons() {
    if let Ok(folder) = user_data_dir() {
        for icon in KEYBOARD_ICONS {
            let _ = std::fs::remove_file(folder.join(icon));
        }
        let _ = std::fs::remove_dir(folder);
    }
}

fn desktop_link() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_Desktop)?.join(format!("{DISPLAY_NAME}.lnk")))
}

/// Is EasyKey on this user's desktop? The file is the setting: who deletes it
/// has switched it off.
pub fn is_on_desktop() -> bool {
    desktop_link().is_ok_and(|at| at.exists())
}

/// Puts EasyKey on the desktop with the icon it has in the Start menu, or
/// takes it away.
pub fn set_on_desktop(shell: Option<&Path>) -> io::Result<()> {
    let at = desktop_link()?;
    let Some(shell) = shell else {
        return match std::fs::remove_file(at) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    let icon = machine::start_menu_entry().and_then(|entry| link::icon(&entry));
    link::write(&at, shell, icon.unwrap_or(0))
}

/// Every version has its own folder, so the link moves after an update.
pub fn renew_desktop_link(shell: &Path) -> io::Result<()> {
    let at = desktop_link()?;
    let is_right = |target: PathBuf| target.as_os_str().eq_ignore_ascii_case(shell.as_os_str());
    if !at.exists() || link::target(&at).is_ok_and(is_right) {
        return Ok(());
    }
    set_on_desktop(Some(shell))
}

/// Settings, shortcuts, the private dictionary and backups. Only when the
/// person asked for it.
pub fn delete_user_data() -> io::Result<()> {
    registry::delete_key(HKEY_CURRENT_USER, SETTINGS_KEY)?;
    let folder = user_data_dir()?;
    let entries = match std::fs::read_dir(&folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let mut keeps_legacy = false;
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else if is_legacy_image(&entry.path().to_string_lossy()) {
            // One file that runs from any folder, also from here.
            keeps_legacy = true;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    if keeps_legacy {
        return Ok(());
    }
    std::fs::remove_dir(folder)
}

/// Turns typing off while `bad` is the version in use (R-UPD-4).
pub fn stop_typing(bad: &str) -> io::Result<()> {
    registry::set(
        HKEY_CURRENT_USER,
        SETTINGS_KEY,
        &[
            (PASS_THROUGH, registry::Value::Number(1)),
            (PASS_THROUGH_FOR, registry::Value::Text(bad)),
        ],
    )
}

/// The version typing was stopped for. A switch someone set by hand has no
/// version and is left alone.
pub fn typing_stopped_for() -> Option<String> {
    registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, PASS_THROUGH_FOR)
}

pub fn resume_typing() -> io::Result<()> {
    registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, PASS_THROUGH)?;
    registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, PASS_THROUGH_FOR)
}

fn legacy_autostart_names() -> impl Iterator<Item = &'static str> {
    LEGACY_RUN_VALUES.into_iter().filter(|name| {
        registry::text(HKEY_CURRENT_USER, RUN_KEY, name)
            .is_some_and(|value| run_value_points_to_legacy(&value))
    })
}

pub fn legacy_starts_with_windows() -> bool {
    legacy_autostart_names().next().is_some()
}

/// The one Legacy value the installer may remove, and only on request
/// (R-PKG-7).
pub fn stop_legacy_autostart() -> io::Result<()> {
    legacy_autostart_names()
        .try_for_each(|name| registry::delete_value(HKEY_CURRENT_USER, RUN_KEY, name))
}

pub fn is_elevated() -> bool {
    token_is_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false)
}

/// Does another process run as administrator? Windows shows the token of
/// one that does only to its equals.
pub fn process_is_elevated(pid: u32) -> bool {
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return false;
    };
    let process = Handle(process);
    match token_is_elevated(process.0) {
        Ok(elevated) => elevated,
        Err(error) => error.code() == ERROR_ACCESS_DENIED.to_hresult(),
    }
}

fn token_is_elevated(process: HANDLE) -> windows::core::Result<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
        let token = Handle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )?;
        Ok(elevation.TokenIsElevated != 0)
    }
}

/// Runs `program` behind the UAC prompt and returns its exit code. The
/// error is `ERROR_CANCELLED` when the person says no.
pub fn run_elevated(program: &Path, arguments: &str) -> io::Result<u32> {
    let (program, arguments) = (Wide::new(program), Wide::new(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: program.ptr(),
        lpParameters: arguments.ptr(),
        nShow: SW_SHOWNORMAL.0,
        hInstApp: HINSTANCE::default(),
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(from_win32)?;
        let process = Handle(info.hProcess);
        WaitForSingleObject(process.0, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(process.0, &mut code)?;
        Ok(code)
    }
}

/// `io::Error` with the plain Win32 code, so callers can compare it.
fn from_win32(error: windows::core::Error) -> io::Error {
    let code = error.code().0;
    if code as u32 & 0xFFFF_0000 == 0x8007_0000 {
        io::Error::from_raw_os_error(code & 0xFFFF)
    } else {
        error.into()
    }
}
