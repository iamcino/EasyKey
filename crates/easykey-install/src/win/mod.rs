//! The Windows side: registry, files, processes.

pub mod admin_start;
pub mod fetch;
mod image;
pub mod instance;
mod link;
pub mod machine;
pub mod signature;
pub mod user;

mod registry;
mod sign_in;

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};

struct Wide(Vec<u16>);

impl Wide {
    fn new(text: impl AsRef<OsStr>) -> Self {
        Self(text.as_ref().encode_wide().chain(Some(0)).collect())
    }

    fn ptr(&self) -> PCWSTR {
        PCWSTR(self.0.as_ptr())
    }
}

struct Handle(HANDLE);

// Kernel handles are valid in every thread of the process.
unsafe impl Send for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None)?;
        let path = PathBuf::from(std::ffi::OsString::from_wide(raw.as_wide()));
        CoTaskMemFree(Some(raw.0 as *const _));
        Ok(path)
    }
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display())
}
