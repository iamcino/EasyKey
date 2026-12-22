//! Shortcuts (`.lnk`) to the shell.

use super::Wide;
use std::io;
use std::path::Path;
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

fn new_link() -> windows::core::Result<(IShellLinkW, IPersistFile)> {
    unsafe {
        // Already initialised is fine; a different mode shows up below.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file = link.cast()?;
        Ok((link, file))
    }
}

fn path_text(path: &Path) -> windows::core::Result<BSTR> {
    path.to_str().map(BSTR::from).ok_or_else(|| E_FAIL.into())
}

pub(super) fn write(at: &Path, target: &Path) -> io::Result<()> {
    let (link, file) = new_link()?;
    unsafe {
        link.SetPath(Wide::new(target).ptr())?;
        file.Save(&path_text(at)?, true)?;
    }
    Ok(())
}
