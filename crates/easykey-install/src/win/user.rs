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
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayoutList, UnloadKeyboardLayout, HKL,
};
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

/// An administrator must never follow a junction in the user's cache.
pub fn update_cache() -> io::Result<PathBuf> {
    if token_is_elevated(unsafe { GetCurrentProcess() })? {
        Ok(machine::install_root()?.join(UPDATE_DIR).join("shell"))
    } else {
        Ok(user_data_dir()?.join(UPDATE_DIR))
    }
}

/// Adds a line to the log of the updater. `who` is the program that writes.
pub fn log_update(who: &str, line: impl std::fmt::Display) {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {who} {}: {line}",
        now.wYear,
        now.wMonth,
        now.wDay,
        now.wHour,
        now.wMinute,
        now.wSecond,
        env!("CARGO_PKG_VERSION"),
    );
    let folder = match token_is_elevated(unsafe { GetCurrentProcess() }) {
        Ok(true) => machine::install_root(),
        Ok(false) => user_data_dir().and_then(|folder| {
            std::fs::create_dir_all(&folder)?;
            Ok(folder)
        }),
        Err(_) => return,
    };
    if let Ok(folder) = folder {
        let _ = crate::journal::add(&folder.join(UPDATE_LOG), &line);
    }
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
    pub start_with_windows: Option<bool>,
}

pub fn leave_choices(choices: &Choices) -> io::Result<()> {
    let Some(on) = choices.start_with_windows else {
        return Ok(());
    };
    let start = registry::Value::Text(if on { "1" } else { "0" });
    registry::set(HKEY_CURRENT_USER, SETTINGS_KEY, &[(CHOSEN_START, start)])
}

/// The choices, once: they are gone after this.
pub fn take_choices() -> Choices {
    let take = |name| {
        let value = registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, name)?;
        registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, name).ok()?;
        Some(value)
    };
    Choices {
        start_with_windows: take(CHOSEN_START).map(|value| value == "1"),
    }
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

/// The keyboards of this user by language, each as Windows writes it:
/// `0409:00000409`, or `042A:{class}{profile}` for a text service.
const KEYBOARD_LIST: &str = r"Control Panel\International\User Profile";

/// The key and the name of each keyboard under Vietnamese and English (US).
fn listed_keyboards() -> Vec<(String, String)> {
    registry::keys(HKEY_CURRENT_USER, KEYBOARD_LIST)
        .into_iter()
        .map(|tag| format!(r"{KEYBOARD_LIST}\{tag}"))
        .flat_map(|key| {
            let names = registry::values(HKEY_CURRENT_USER, &key);
            names.into_iter().map(move |name| (key.clone(), name))
        })
        .filter(|(_, name)| language_of(name).is_some())
        .collect()
}

/// The language of a keyboard in that list, if EasyKey has one for it.
fn language_of(name: &str) -> Option<u16> {
    let (language, _) = name.split_once(':')?;
    let language = u16::from_str_radix(language, 16).ok()?;
    [LANGID_VI, LANGID_EN]
        .contains(&language)
        .then_some(language)
}

fn keyboard_name(language: u16, profile: u128) -> String {
    format!("{language:04X}:{}{}", guid(CLSID_TIP), guid(profile))
}

fn is_current(name: &str) -> bool {
    [(LANGID_VI, PROFILE_VI), (LANGID_EN, PROFILE_EN)]
        .iter()
        .any(|(language, profile)| keyboard_name(*language, *profile).eq_ignore_ascii_case(name))
}

fn is_easykey(name: &str) -> bool {
    name.to_ascii_uppercase()
        .contains(&guid(CLSID_TIP).to_ascii_uppercase())
}

/// Takes the keyboards of older versions (up to 2.0.2) out of this user's
/// list, and puts the ones of now in their place. Nothing happens where there
/// are none.
pub fn replace_old_keyboards() -> io::Result<()> {
    let mut found = false;
    for (key, name) in listed_keyboards() {
        if !is_easykey(&name) || is_current(&name) {
            continue;
        }
        let (language, new) = match language_of(&name) {
            Some(LANGID_EN) => (LANGID_EN, PROFILE_EN),
            _ => (LANGID_VI, PROFILE_VI),
        };
        first_keyboard_icons()?;
        install_profile(language, new, true)?;
        // Windows drops only what is still registered on this PC.
        let _ = install_keyboard(&name, false);
        registry::delete_value(HKEY_CURRENT_USER, &key, &name)?;
        found = true;
    }
    for (language, old) in [(LANGID_VI, OLD_PROFILE_VI), (LANGID_EN, OLD_PROFILE_EN)] {
        let key = format!(
            r"Software\Microsoft\CTF\TIP\{}\LanguageProfile\0x{language:08x}\{}",
            guid(CLSID_TIP),
            guid(old)
        );
        registry::delete_key(HKEY_CURRENT_USER, &key)?;
        forget_keyboard_order(language, |clsid, profile| {
            clsid == guid(CLSID_TIP) && profile == guid(old)
        })?;
    }
    if found {
        // SAFETY: a second time in one thread changes nothing.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        select_keyboard(false)?;
    }
    Ok(())
}

/// Does the person want no other keyboard beside EasyKey?
pub fn keeps_only_easykey() -> bool {
    registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, PUT_AWAY).is_some()
}

/// Puts the other keyboards away that Windows has under Vietnamese and
/// English (US), or brings back the ones it put away. A language where
/// EasyKey is not in the list keeps its own. Windows may add one again, so the
/// shell calls this at every start.
pub fn keep_only_easykey(only: bool) -> io::Result<()> {
    let away = registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, PUT_AWAY);
    let mut away: Vec<String> = away
        .iter()
        .flat_map(|names| names.split(';'))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if !only {
        for name in &away {
            install_keyboard(name, true)?;
        }
        return registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, PUT_AWAY);
    }
    let listed = listed_keyboards();
    let has_easykey = |language| {
        listed
            .iter()
            .any(|(_, name)| is_current(name) && language_of(name) == language)
    };
    let others: Vec<&String> = listed
        .iter()
        .map(|(_, name)| name)
        .filter(|name| !is_easykey(name) && has_easykey(language_of(name)))
        .collect();
    for name in &others {
        if !away.contains(name) {
            away.push(name.to_string());
        }
    }
    // Written first: what is put away can always come back.
    registry::set(
        HKEY_CURRENT_USER,
        SETTINGS_KEY,
        &[(PUT_AWAY, registry::Value::Text(&away.join(";")))],
    )?;
    others
        .iter()
        .try_for_each(|name| install_keyboard(name, false))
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
    remove_keyboards().finish()
}

/// Keep both preference values and Windows' sort order until UAC has
/// succeeded. The English marker does not say whether the person has
/// since removed that keyboard, so remember the actual list too.
pub struct RemovedKeyboards {
    profiles: Vec<String>,
    brought_back: Vec<String>,
    selected: Option<bool>,
}

impl RemovedKeyboards {
    pub fn restore(self) -> io::Result<()> {
        for name in self.profiles {
            install_keyboard(&name, true)?;
        }
        for name in self.brought_back {
            install_keyboard(&name, false)?;
        }
        if let Some(english) = self.selected {
            select_keyboard(english)?;
        }
        Ok(())
    }

    pub fn finish(self) -> io::Result<()> {
        registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, PUT_AWAY)?;
        registry::delete_value(HKEY_CURRENT_USER, SETTINGS_KEY, ENGLISH_ADDED)?;
        let ours = |clsid: &str, _: &str| clsid == guid(CLSID_TIP);
        forget_keyboard_order(LANGID_EN, ours)?;
        forget_keyboard_order(LANGID_VI, ours)
    }
}

fn removal(listed: Vec<(String, String)>, away: &str) -> RemovedKeyboards {
    let brought_back = away
        .split(';')
        .filter(|name| {
            !name.is_empty()
                && !listed
                    .iter()
                    .any(|(_, present)| present.eq_ignore_ascii_case(name))
        })
        .map(str::to_owned)
        .collect();
    RemovedKeyboards {
        profiles: listed
            .into_iter()
            .map(|(_, name)| name)
            .filter(|name| is_easykey(name))
            .collect(),
        brought_back,
        selected: None,
    }
}

pub fn remove_keyboards() -> RemovedKeyboards {
    let away = registry::text(HKEY_CURRENT_USER, SETTINGS_KEY, PUT_AWAY).unwrap_or_default();
    let mut removed = removal(listed_keyboards(), &away);
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    removed.selected = selected_keyboard();
    // One whose program is gone cannot come back, and must not keep the
    // person from removing EasyKey.
    removed
        .brought_back
        .retain(|name| install_keyboard(name, true).is_ok());
    // They may not be there, and then there is nothing to do.
    let _ = install_profile(LANGID_EN, OLD_PROFILE_EN, false);
    let _ = install_profile(LANGID_VI, OLD_PROFILE_VI, false);
    let _ = install_profile(LANGID_EN, PROFILE_EN, false);
    let _ = install_profile(LANGID_VI, PROFILE_VI, false);
    removed
}

fn install_profile(language: u16, profile: u128, enabled: bool) -> io::Result<()> {
    install_keyboard(&keyboard_name(language, profile), enabled)
}

/// `name` as Windows lists it.
fn install_keyboard(name: &str, enabled: bool) -> io::Result<()> {
    type InstallLayoutOrTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
    const ILOT_UNINSTALL: u32 = 1;
    // `0x042A:{class}{profile}`, or `0x0409:0x00000409`.
    let name = match name.split_once(':') {
        Some((language, layout)) if !layout.starts_with('{') => {
            format!("0x{language}:0x{layout}")
        }
        _ => format!("0x{name}"),
    };
    // SAFETY: input.dll has the function with this signature, and the text
    // ends with a NUL and outlives the call.
    unsafe {
        let library = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let function = GetProcAddress(library, s!("InstallLayoutOrTip"))
            .ok_or_else(io::Error::last_os_error)?;
        let install: InstallLayoutOrTip = std::mem::transmute(function);
        let flags = if enabled { 0 } else { ILOT_UNINSTALL };
        if !install(Wide::new(name).ptr(), flags).as_bool() {
            return Err(io::Error::other("InstallLayoutOrTip"));
        }
    }
    Ok(())
}

/// The keyboard layouts that Windows has loaded for this person.
fn loaded_layouts() -> Vec<usize> {
    let mut layouts = [HKL::default(); 64];
    // SAFETY: Windows writes at most as many as fit.
    let count = unsafe { GetKeyboardLayoutList(Some(&mut layouts)) };
    layouts
        .iter()
        .take(count.max(0) as usize)
        .map(|layout| layout.0 as usize)
        .collect()
}

/// Does this user have a keyboard for `language`?
fn has_language(language: u16) -> bool {
    loaded_layouts()
        .iter()
        .any(|layout| *layout as u16 == language)
}

/// The Vietnamese layout of Windows, with ă â ê in place of digits.
const VIETNAMESE_LAYOUT: usize = (LANGID_VI as usize) << 16 | LANGID_VI as usize;

/// The layout behind EasyKey, under English or Vietnamese. Windows types with
/// it wherever no text service runs, such as the sign-in screen, so it is
/// never the Vietnamese one of Windows.
pub fn layout_behind(english: bool) -> Option<usize> {
    let language = if english { LANGID_EN } else { LANGID_VI };
    loaded_layouts()
        .into_iter()
        .find(|layout| *layout as u16 == language && *layout != VIETNAMESE_LAYOUT)
}

/// Is EasyKey among the keyboards of this user under Vietnamese, with that
/// layout behind it?
fn is_whole() -> bool {
    listed_keyboards()
        .iter()
        .any(|(_, name)| is_current(name) && language_of(name) == Some(LANGID_VI))
        && layout_behind(false).is_some()
}

/// Puts EasyKey back under Vietnamese where the list of Windows lost it, or
/// lost the layout behind it: Windows would then stay on VIE at the sign-in
/// screen, with nothing to change to, and the number row would type ă â ê.
/// Says whether there was something to repair.
pub fn repair_keyboard() -> io::Result<bool> {
    let unloaded = unload_stray_layout()?;
    if is_whole() {
        return Ok(unloaded);
    }
    first_keyboard_icons()?;
    // Windows sets up the layout with it, also where it is listed already.
    install_profile(LANGID_VI, PROFILE_VI, true)?;
    unload_stray_layout()?;
    if !is_whole() {
        return Err(io::Error::other("no plain layout under Vietnamese"));
    }
    Ok(true)
}

/// Another program, or a remote session, can load the Vietnamese layout of
/// Windows without a place in the person's list. Then it stands beside EasyKey
/// under Win+Space, and nobody can take it away in Windows settings. It stays
/// where the person has it in the list. Says whether it was there and went.
pub fn unload_stray_layout() -> io::Result<bool> {
    let is_loaded = || loaded_layouts().contains(&VIETNAMESE_LAYOUT);
    let own = format!("{LANGID_VI:04X}:{:08X}", LANGID_VI);
    if !is_loaded() || listed_keyboards().iter().any(|(_, name)| *name == own) {
        return Ok(false);
    }
    // SAFETY: a layout from the list of Windows.
    let _ = unsafe { UnloadKeyboardLayout(HKL(VIETNAMESE_LAYOUT as *mut _)) };
    if is_loaded() {
        // Windows keeps one that is in use, but not one that leaves the list.
        install_keyboard(&own, true)?;
        install_keyboard(&own, false)?;
    }
    if is_loaded() {
        return Err(io::Error::other("the Vietnamese layout of Windows stays"));
    }
    Ok(true)
}

/// Makes EasyKey the keyboard in use, for the apps to come and most open
/// ones: the one under English where `english` is wanted, else the one under
/// Vietnamese. Fails if it is not in this user's list, or has no layout behind
/// it: Windows would take one by itself. The calling thread needs COM.
pub fn select_keyboard(english: bool) -> io::Result<()> {
    let (language, profile) = if english {
        (LANGID_EN, PROFILE_EN)
    } else {
        (LANGID_VI, PROFILE_VI)
    };
    if !english && !is_whole() {
        return Err(io::Error::other("not in the list of Windows"));
    }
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
/// the keyboard changes: so from the EasyKey in use, under `english` or not,
/// to that of the other language, if the user has it. Then call
/// `select_keyboard` for the first one in a moment.
pub fn leave_keyboard_for_a_moment(english: bool) -> bool {
    select_keyboard(!english).is_ok()
}

/// Windows keeps the removed keyboard in its list order. The entries are
/// numbered from 0 and read until the first gap, so the others move up.
/// `is_removed` gets the class and the profile of an entry.
fn forget_keyboard_order(language: u16, is_removed: impl Fn(&str, &str) -> bool) -> io::Result<()> {
    let list = format!(
        r"Software\Microsoft\CTF\SortOrder\AssemblyItem\0x{language:08x}\{TIP_KEYBOARD_CATEGORY}"
    );
    let item = |index: usize| format!(r"{list}\{index:08x}");
    let text = |key: &str, name| {
        registry::text(HKEY_CURRENT_USER, key, name)
            .unwrap_or_default()
            .to_ascii_uppercase()
    };
    let items: Vec<(String, u32, String)> = (0..)
        .map(item)
        .take_while(|key| registry::exists(HKEY_CURRENT_USER, key))
        .map(|key| {
            let layout = registry::number(HKEY_CURRENT_USER, &key, "KeyboardLayout");
            (
                text(&key, "CLSID"),
                layout.unwrap_or(0),
                text(&key, "Profile"),
            )
        })
        .collect();
    let left: Vec<_> = items
        .iter()
        .filter(|(clsid, _, profile)| !is_removed(clsid, profile))
        .collect();
    if left.len() == items.len() {
        return Ok(());
    }
    for (index, (clsid, layout, profile)) in left.iter().enumerate() {
        registry::set(
            HKEY_CURRENT_USER,
            &item(index),
            &[
                ("CLSID", registry::Value::Text(clsid)),
                ("KeyboardLayout", registry::Value::Number(*layout)),
                ("Profile", registry::Value::Text(profile)),
            ],
        )?;
    }
    (left.len()..items.len())
        .try_for_each(|index| registry::delete_key(HKEY_CURRENT_USER, &item(index)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_restores_only_the_keyboards_the_person_had() {
        let vi = keyboard_name(LANGID_VI, PROFILE_VI);
        let listed = vec![
            (String::new(), vi.clone()),
            (String::new(), "0409:00000409".into()),
        ];
        let removed = removal(listed, "0409:00000409;042A:0000042A");
        assert_eq!(removed.profiles, [vi]);
        assert_eq!(removed.brought_back, ["042A:0000042A"]);
    }
}
