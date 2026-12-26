//! Per-machine steps, run elevated (R-PKG-6).
//!
//! Every version has its own folder and a loaded DLL is never written
//! over. A file some process still holds is moved out of the way, which
//! Windows allows, and deleted at the next restart. Its old path is then
//! free at once, so installing again before a restart is safe.

use super::fetch::WinHttp;
use super::packed::Packed;
use super::signature::Authenticode;
use super::{admin_start, known_folder, link, quoted, registry, Wide};
use crate::manifest::{package_file, pinned_thumbprints};
use crate::names::*;
use crate::package;
use registry::Value;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::SystemInformation::{IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64};
use windows::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
use windows::Win32::UI::Shell::{FOLDERID_CommonPrograms, FOLDERID_ProgramFiles, FOLDERID_System};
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
    /// This is the package for x64 and the PC has an ARM64 processor. It
    /// would run, but no app there could load the text service.
    WrongProcessor = 7,
}

impl Failure {
    pub fn from_code(code: u32) -> Option<Self> {
        [
            Self::Files,
            Self::Registration,
            Self::UninstallEntry,
            Self::Unregistration,
            Self::WrongProcessor,
        ]
        .into_iter()
        .find(|failure| *failure as u32 == code)
    }
}

#[derive(Clone, Copy)]
pub struct Package<'a> {
    pub version: &'a str,
    /// Relative name in the install folder (including runtime resources) and content. [`SHELL_EXE`] and
    /// [`TIP_DLL`] are always there.
    pub files: &'a [(&'a str, Packed<'a>)],
}

fn clsid_key() -> String {
    format!(r"Software\Classes\CLSID\{}", guid(CLSID_TIP))
}

/// Where 32-bit apps look.
fn clsid32_key() -> String {
    format!(r"Software\Classes\WOW6432Node\CLSID\{}", guid(CLSID_TIP))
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

/// `icon` is the one of the shell's icons that the Start menu shows; none
/// keeps the one it shows now.
pub fn install(package: &Package, setup: &Path, icon: Option<u32>) -> Result<(), Failure> {
    let files = |_: io::Error| Failure::Files;
    if is_wrong_processor() {
        return Err(Failure::WrongProcessor);
    }
    let unpacked = package
        .files
        .iter()
        .map(|(name, file)| Ok((*name, file.unpack()?)))
        .collect::<io::Result<Vec<_>>>()
        .map_err(files)?;
    // Validate all embedded names before any machine write.
    for (name, _) in &unpacked {
        package_name(name).map_err(files)?;
    }
    let setup_bytes = std::fs::read(setup).map_err(files)?;
    let root = install_root().map_err(files)?;
    checked_package_directory(&root).map_err(files)?;
    sweep_leftovers();
    let folder = root.join(package.version);
    let previous = registered_tip().filter(|dll| dll.exists());
    let fresh = !folder.exists();

    let written = checked_package_directory(&folder)
        .and_then(|()| {
            let mut files = unpacked.iter();
            files.try_for_each(|(name, bytes)| put_package_file(&folder, name, bytes))
        })
        .and_then(|()| put_package_file(&folder, SETUP_EXE, &setup_bytes));
    if written.is_err() {
        if fresh {
            remove_tree(&folder);
        }
        return Err(Failure::Files);
    }

    let tip = folder.join(TIP_DLL);
    if regsvr32(&tip, true).is_err()
        || register_32(&folder).is_err()
        || verify_in_new_process(&folder.join(SETUP_EXE), &tip).is_err()
    {
        match &previous {
            Some(previous) if *previous != tip => {
                let _ = regsvr32(previous, true);
                if let Some(folder) = previous.parent() {
                    let _ = register_32(folder);
                }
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

    let shell = folder.join(SHELL_EXE);
    let _ = start_menu_entry().and_then(|entry| {
        let icon = icon.or_else(|| link::icon(&entry).ok()).unwrap_or(0);
        link::write(&entry, &shell, icon)
    });
    admin_start::point_to(&shell);
    remove_versions(&root, Some(&folder));
    let size_kb = (unpacked.iter().map(|(_, b)| b.len()).sum::<usize>() + setup_bytes.len()) / 1024;
    write_uninstall_entry(package.version, &folder, size_kb as u32)
        .map_err(|_| Failure::UninstallEntry)
}

/// Elevated, started by the update task. Gets the newest version and runs its
/// setup program for the per-machine steps. Whoever can start the task can
/// only bring this about: the manifest comes from the release address, and
/// the package is verified in a folder that only administrators can change.
pub fn update(running: &str) -> io::Result<()> {
    let running = running.parse().map_err(io::Error::other)?;
    let refused = |error: String| io::Error::other(error);
    let manifest = package::latest(&WinHttp, &pinned_thumbprints())
        .map_err(|error| refused(format!("{error:?}")))?;
    if !manifest.is_newer_than(&running) {
        return Err(refused("already the newest".into()));
    }
    let folder = install_root()?.join(UPDATE_DIR);
    remove_tree(&folder);
    std::fs::create_dir_all(&folder)?;
    // The shell has it already. If that copy is not genuine it is fetched.
    let name = package_file(&manifest.version);
    if let Ok(data) = super::user::user_data_dir() {
        let _ = std::fs::copy(data.join(UPDATE_DIR).join(&name), folder.join(&name));
    }
    let done = package::download(&WinHttp, &Authenticode, &manifest, &folder)
        .map_err(|error| refused(format!("{error:?}")))
        .and_then(|setup| succeeded(Command::new(setup).arg(MACHINE_INSTALL_ARG)));
    remove_tree(&folder);
    done
}

pub fn uninstall() -> Result<(), Failure> {
    registry::delete_key(HKEY_LOCAL_MACHINE, UNINSTALL_KEY).map_err(|_| Failure::Unregistration)?;
    if let Some(tip) = registered_tip().filter(|dll| dll.exists()) {
        let _ = regsvr32(&tip, false);
    }
    remove_registration();
    admin_start::remove_all();
    if let Ok(link) = start_menu_entry() {
        let _ = std::fs::remove_file(link);
    }
    if let Ok(root) = install_root() {
        remove_versions(&root, None);
        remove_tree(&root.join(UPDATE_DIR));
        let _ = std::fs::remove_dir(&root);
    }
    sweep_leftovers();
    if registry::exists(HKEY_LOCAL_MACHINE, &clsid_key())
        || registry::exists(HKEY_LOCAL_MACHINE, &clsid32_key())
        || registry::exists(HKEY_LOCAL_MACHINE, &ctf_key())
    {
        return Err(Failure::Unregistration);
    }
    Ok(())
}

/// Points 32-bit apps to their text service. Everything else that
/// `regsvr32` writes for the 64-bit one counts for both.
fn register_32(folder: &Path) -> io::Result<()> {
    let tip = folder.join(TIP32_DLL);
    if !tip.exists() {
        return registry::delete_key(HKEY_LOCAL_MACHINE, &clsid32_key());
    }
    registry::set(
        HKEY_LOCAL_MACHINE,
        &clsid32_key(),
        &[("", Value::Text(DISPLAY_NAME))],
    )?;
    registry::set(
        HKEY_LOCAL_MACHINE,
        &format!(r"{}\InprocServer32", clsid32_key()),
        &[
            ("", Value::Text(&tip.display().to_string())),
            ("ThreadingModel", Value::Text("Apartment")),
        ],
    )
}

/// Is this the x64 package on an ARM64 PC?
pub fn is_wrong_processor() -> bool {
    let mut process = IMAGE_FILE_MACHINE::default();
    let mut native = IMAGE_FILE_MACHINE::default();
    let asked =
        unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, Some(&mut native)) }.is_ok();
    asked && cfg!(target_arch = "x86_64") && native == IMAGE_FILE_MACHINE_ARM64
}

/// What `DllUnregisterServer` leaves when the DLL is gone or broken.
fn remove_registration() {
    for key in [clsid_key(), clsid32_key(), ctf_key()] {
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

/// Build-time resource paths are slash-separated. Do not follow junctions
/// or allow a package name to escape the protected version directory.
fn package_name(name: &str) -> io::Result<Vec<&str>> {
    let parts: Vec<_> = name.split('/').collect();
    if parts.iter().any(|part| {
        let base = part.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
        let device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| {
                base.strip_prefix(*prefix)
                    .is_some_and(|digit| matches!(digit, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
            });
        device || part.is_empty()
            || part.ends_with(['.', ' '])
            || part.chars().any(|c| c.is_control() || matches!(c, ':' | '\\' | '<' | '>' | '"' | '|' | '?' | '*'))
    }) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid package path"));
    }
    Ok(parts)
}

fn checked_package_directory(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => std::fs::create_dir(path)?,
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let metadata = std::fs::symlink_metadata(path)?;
    // FILE_ATTRIBUTE_REPARSE_POINT includes directory junctions.
    if !metadata.is_dir() || metadata.file_attributes() & 0x400 != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "unsafe package directory"));
    }
    Ok(())
}

fn put_package_file(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let parts = package_name(name)?;
    let (file, directories) = parts.split_last().ok_or_else(|| io::Error::other("empty package name"))?;
    let mut target = folder.to_path_buf();
    for part in directories {
        target.push(*part);
        checked_package_directory(&target)?;
    }
    target.push(*file);
    match std::fs::symlink_metadata(&target) {
        Ok(metadata) if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 => {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsafe package file"));
        }
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    put(&target, bytes)
}

#[cfg(test)]
mod package_path_tests {
    use super::{checked_package_directory, package_name, put_package_file};

    #[test]
    fn nested_resource_is_written_inside_package() {
        let temp = std::env::temp_dir().join(format!(
            "easykey-package-path-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        ));
        checked_package_directory(&temp).unwrap();
        let result = (|| {
            put_package_file(&temp, "Microsoft.UI.Xaml/en-US/resources.pri", b"runtime")?;
            assert_eq!(std::fs::read(temp.join("Microsoft.UI.Xaml/en-US/resources.pri"))?.as_slice(), b"runtime");
            assert!(put_package_file(&temp, "../outside", b"refuse").is_err());
            assert!(put_package_file(&temp, "Microsoft.UI.Xaml", b"refuse").is_err());
            Ok::<(), std::io::Error>(())
        })();
        std::fs::remove_dir_all(&temp).unwrap();
        result.unwrap();
    }

    #[test]
    fn runtime_resource_names_are_relative() {
        assert_eq!(package_name("EasyKey.exe").unwrap(), ["EasyKey.exe"]);
        assert_eq!(package_name("Microsoft.UI.Xaml/en-US/resources.pri").unwrap(), ["Microsoft.UI.Xaml", "en-US", "resources.pri"]);
        for bad in ["", "/abc", "../outside", "a/../outside", "a//b", "a/./b", "a/", "C:/root", "a:stream", "a\\b", "a. ", "a?b", "NUL.txt", "a/COM1", "LPT²"] {
            assert!(package_name(bad).is_err(), "{bad}");
        }
    }
}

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

/// Best effort. A virus scanner can hold a file or the folder for a moment,
/// so it tries for two seconds.
fn remove_tree(folder: &Path) {
    for _ in 0..20 {
        empty(folder);
        match std::fs::remove_dir(folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                std::thread::sleep(Duration::from_millis(100));
            }
            _ => return,
        }
    }
}

fn empty(folder: &Path) {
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
}

/// Leaves anything else that a person put there.
fn remove_versions(root: &Path, keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry.file_name().to_str().is_some_and(is_version_folder);
        let path = entry.path();
        if ours && Some(path.as_path()) != keep && path.is_dir() {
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

pub(super) fn start_menu_entry() -> io::Result<PathBuf> {
    Ok(known_folder(&FOLDERID_CommonPrograms)?.join(format!("{DISPLAY_NAME}.lnk")))
}
