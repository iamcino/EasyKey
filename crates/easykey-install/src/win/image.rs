//! The file Windows actually started, even if its old name now points
//! somewhere else. This check also works for unsigned development builds.

use super::{signature, Handle};
use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows::core::{s, w, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, PAGE_READONLY,
};

pub fn running_setup(path: &Path) -> io::Result<File> {
    let file = signature::lock(path)?;
    // NtAreMappedFilesTheSame compares an image view with a data view
    // by backing file, independent of names, junctions and signatures.
    type SameFile = unsafe extern "system" fn(*const c_void, *const c_void) -> i32;
    // SAFETY: the process image stays loaded. The read-only view of the
    // locked file lives through the call and is then unmapped.
    unsafe {
        let ntdll = GetModuleHandleW(w!("ntdll.dll"))?;
        let function = GetProcAddress(ntdll, s!("NtAreMappedFilesTheSame"))
            .ok_or_else(io::Error::last_os_error)?;
        let same: SameFile = std::mem::transmute(function);
        let image = GetModuleHandleW(None)?;
        let mapping = Handle(CreateFileMappingW(
            HANDLE(file.as_raw_handle()),
            None,
            PAGE_READONLY,
            0,
            0,
            PCWSTR::null(),
        )?);
        let view = MapViewOfFile(mapping.0, FILE_MAP_READ, 0, 0, 1);
        if view.Value.is_null() {
            return Err(io::Error::last_os_error());
        }
        let status = same(image.0, view.Value);
        UnmapViewOfFile(view)?;
        if status != 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_running_image_is_accepted() {
        let exe = std::env::current_exe().unwrap();
        let _file = super::running_setup(&exe).unwrap();
        let other = std::env::temp_dir().join(format!("ek-image-{}.tmp", std::process::id()));
        std::fs::write(&other, b"another file").unwrap();
        assert!(super::running_setup(&other).is_err());
        std::fs::remove_file(other).unwrap();
    }
}
