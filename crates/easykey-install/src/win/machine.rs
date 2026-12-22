//! Per-machine steps, run elevated (R-PKG-6).
//!
//! Every version has its own folder and a loaded DLL is never written
//! over. A file some process still holds is moved out of the way, which
//! Windows allows, and deleted at the next restart. Its old path is then
//! free at once, so installing again before a restart is safe.

use super::{known_folder, quoted, registry, Wide};
use crate::names::*;
use registry::Value;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{Interface, BSTR, GUID, PCWSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_ProgramFiles, FOLDERID_System, IShellLinkW, ShellLink,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfiles, ITfTextInputProcessor, GUID_TFCAT_TIP_KEYBOARD,
};

/// Also the exit code of the elevated process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Failure {
    /// Files could not be written.
    Files = 3,
    /// Windows did not accept the keyboard. Nothing new is left behind.
    Registration = 4,
    /// Everything works but "Installed apps" has no entry.
    UninstallEntry = 5,
    /// The keyboard is still registered.
    Unregistration = 6,
}

impl Failure {
    pub fn from_code(code: u32) -> Option<Self> {
        [
            Self::Files,
            Self::Registration,
            Self::UninstallEntry,
            Self::Unregistration,
        ]
        .into_iter()
        .find(|failure| *failure as u32 == code)
    }
}

#[derive(Clone, Copy)]
pub struct Package<'a> {
    pub version: &'a str,
    pub shell: &'a [u8],
    pub tip: &'a [u8],
}

fn clsid_key() -> String {
    format!(r"Software\Classes\CLSID\{}", guid(CLSID_TIP))
}

fn ctf_key() -> String {
    format!(r"Software\Microsoft\CTF\TIP\{}", guid(CLSID_TIP))
}

pub fn install_root() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_ProgramFiles)?.join(INSTALL_DIR))
}

/// The registered DLL, if any.
pub fn registered_tip() -> Option<PathBuf> {
    let key = format!(r"{}\InprocServer32", clsid_key());
    registry::text(HKEY_LOCAL_MACHINE, &key, "").map(PathBuf::from)
}

/// The installed shell, next to the registered DLL.
pub fn installed_shell() -> Option<PathBuf> {
    let folder = PathBuf::from(registry::text(
        HKEY_LOCAL_MACHINE,
        UNINSTALL_KEY,
        "InstallLocation",
    )?);
    Some(folder.join(SHELL_EXE))
}

pub fn install(package: &Package, setup: &Path) -> Result<(), Failure> {
    let files = |_: io::Error| Failure::Files;
    let root = install_root().map_err(files)?;
    sweep_leftovers();
    let folder = root.join(package.version);
    let previous = registered_tip().filter(|dll| dll.exists());
    let fresh = !folder.exists();

    let setup_bytes = std::fs::read(setup).map_err(files)?;
    let written = std::fs::create_dir_all(&folder)
        .and_then(|()| put(&folder.join(SHELL_EXE), package.shell))
        .and_then(|()| put(&folder.join(TIP_DLL), package.tip))
        .and_then(|()| put(&folder.join(SETUP_EXE), &setup_bytes));
    if written.is_err() {
        if fresh {
            remove_tree(&folder);
        }
        return Err(Failure::Files);
    }

    let tip = folder.join(TIP_DLL);
    if regsvr32(&tip, true).is_err()
        || verify_in_new_process(&folder.join(SETUP_EXE), &tip).is_err()
    {
        match &previous {
            Some(previous) if *previous != tip => {
                let _ = regsvr32(previous, true);
            }
            _ => {
                let _ = regsvr32(&tip, false);
                remove_registration();
            }
        }
        if fresh {
            remove_tree(&folder);
            let _ = std::fs::remove_dir(&root);
        }
        return Err(Failure::Registration);
    }

    let _ = write_start_menu_entry(&folder.join(SHELL_EXE));
    remove_other_versions(&root, &folder);
    let size_kb = (package.shell.len() + package.tip.len() + setup_bytes.len()) / 1024;
    write_uninstall_entry(package.version, &folder, size_kb as u32)
        .map_err(|_| Failure::UninstallEntry)
}

pub fn uninstall() -> Result<(), Failure> {
    registry::delete_key(HKEY_LOCAL_MACHINE, UNINSTALL_KEY).map_err(|_| Failure::Unregistration)?;
    if let Some(tip) = registered_tip().filter(|dll| dll.exists()) {
        let _ = regsvr32(&tip, false);
    }
    remove_registration();
    if let Ok(link) = start_menu_entry() {
        let _ = std::fs::remove_file(link);
    }
    if let Ok(root) = install_root() {
        remove_tree(&root);
    }
    sweep_leftovers();
    if registry::exists(HKEY_LOCAL_MACHINE, &clsid_key())
        || registry::exists(HKEY_LOCAL_MACHINE, &ctf_key())
    {
        return Err(Failure::Unregistration);
    }
    Ok(())
}

/// What `DllUnregisterServer` leaves when the DLL is gone or broken.
fn remove_registration() {
    for key in [clsid_key(), ctf_key()] {
        let _ = registry::delete_key(HKEY_LOCAL_MACHINE, &key);
    }
}

/// Asks Windows, in this process, whether the keyboard at `tip` is usable.
/// Call it from a process that did not do the registration.
pub fn verify_registration(tip: &Path) -> io::Result<()> {
    let wrong = |what: &str| io::Error::other(what.to_string());
    if registered_tip().as_deref() != Some(tip) {
        return Err(wrong("class path"));
    }
    let clsid = GUID::from_u128(CLSID_TIP);
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _: ITfTextInputProcessor = CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER)?;
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        for (language, profile) in [(LANGID_VI, PROFILE_VI), (LANGID_EN, PROFILE_EN)] {
            profiles.GetLanguageProfileDescription(&clsid, language, &GUID::from_u128(profile))?;
        }
        let categories: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        let items = categories.EnumItemsInCategory(&GUID_TFCAT_TIP_KEYBOARD)?;
        loop {
            let mut item = [GUID::zeroed()];
            let mut count = 0;
            // S_FALSE at the end of the list, with nothing fetched.
            let _ = items.Next(&mut item, Some(&mut count));
            if count == 0 {
                return Err(wrong("keyboard category"));
            }
            if item[0] == clsid {
                return Ok(());
            }
        }
    }
}

fn verify_in_new_process(setup: &Path, tip: &Path) -> io::Result<()> {
    succeeded(Command::new(setup).arg("--verify-registration").arg(tip))
}

/// `regsvr32` is itself a fresh process that loads the DLL the way COM does.
fn regsvr32(dll: &Path, register: bool) -> io::Result<()> {
    let program = known_folder(&FOLDERID_System)?.join("regsvr32.exe");
    let mut command = Command::new(program);
    command.arg("/s");
    if !register {
        command.arg("/u");
    }
    succeeded(command.arg(dll))
}

fn succeeded(command: &mut Command) -> io::Result<()> {
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(status.to_string()))
    }
}

// ------------------------------------------------------------------ files

fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.exists() {
        if std::fs::read(path).is_ok_and(|current| current == bytes) {
            return Ok(());
        }
        discard(path)?;
    }
    std::fs::write(path, bytes)
}

fn leftovers_dir() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_ProgramFiles)?.join(LEFTOVERS_DIR))
}

/// Deletes a file, or moves it aside when a process still has it loaded.
fn discard(path: &Path) -> io::Result<()> {
    if std::fs::remove_file(path).is_ok() {
        return Ok(());
    }
    let aside = leftovers_dir()?;
    std::fs::create_dir_all(&aside)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let parked = aside.join(format!("{stamp:x}.tmp"));
    std::fs::rename(path, &parked)?;
    delete_at_restart(&parked)
}

fn delete_at_restart(path: &Path) -> io::Result<()> {
    let path = Wide::new(path);
    unsafe { MoveFileExW(path.ptr(), PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT) }?;
    Ok(())
}

/// Best effort: what stays behind is listed for deletion at restart.
fn remove_tree(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // A link is removed, never followed out of the install folder.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_tree(&path);
        } else {
            let _ = discard(&path);
        }
    }
    let _ = std::fs::remove_dir(folder);
}

fn remove_other_versions(root: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path != keep && path.is_dir() {
            remove_tree(&path);
        }
    }
    sweep_leftovers();
}

/// Drops parked files nobody holds any more, and has the folder itself go
/// at restart when some remain.
fn sweep_leftovers() {
    let Ok(aside) = leftovers_dir() else { return };
    let Ok(entries) = std::fs::read_dir(&aside) else {
        return;
    };
    for entry in entries.flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
    if std::fs::remove_dir(&aside).is_err() {
        let _ = delete_at_restart(&aside);
    }
}

// ------------------------------------------------------- what the user sees

fn write_uninstall_entry(version: &str, folder: &Path, size_kb: u32) -> io::Result<()> {
    let setup = quoted(&folder.join(SETUP_EXE));
    let text = |path: &Path| path.display().to_string();
    registry::set(
        HKEY_LOCAL_MACHINE,
        UNINSTALL_KEY,
        &[
            ("DisplayName", Value::Text(DISPLAY_NAME)),
            ("DisplayVersion", Value::Text(version)),
            ("Publisher", Value::Text(PUBLISHER)),
            ("DisplayIcon", Value::Text(&text(&folder.join(SHELL_EXE)))),
            ("InstallLocation", Value::Text(&text(folder))),
            (
                "UninstallString",
                Value::Text(&format!("{setup} --uninstall")),
            ),
            (
                "QuietUninstallString",
                Value::Text(&format!("{setup} --uninstall --silent")),
            ),
            ("EstimatedSize", Value::Number(size_kb)),
            ("NoModify", Value::Number(1)),
            ("NoRepair", Value::Number(1)),
        ],
    )
}

fn start_menu_entry() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_CommonPrograms)?.join(format!("{DISPLAY_NAME}.lnk")))
}

fn write_start_menu_entry(shell: &Path) -> io::Result<()> {
    unsafe {
        // Already initialised is fine; a different mode shows up below.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(Wide::new(shell).ptr())?;
        let file: IPersistFile = link.cast()?;
        let path = BSTR::from(
            start_menu_entry()?
                .to_str()
                .ok_or_else(|| windows::core::Error::from(E_FAIL))?,
        );
        file.Save(&path, true)?;
    }
    Ok(())
}
