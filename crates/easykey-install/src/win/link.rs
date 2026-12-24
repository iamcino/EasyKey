//! Shortcuts (`.lnk`) to the shell.

use super::Wide;
use std::io;
use std::path::Path;
use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    STGM_READ,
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

/// The number of the icon that the link shows, 0 for the first.
pub(super) fn icon(at: &Path) -> io::Result<u32> {
    let (link, file) = new_link()?;
    let mut index = 0;
    unsafe {
        file.Load(Wide::new(at).ptr(), STGM_READ)?;
        link.GetIconLocation(&mut [0; 1024], &mut index)?;
    }
    Ok(index.try_into().unwrap_or(0))
}

/// `icon` counts the icons in the target from 0.
pub(super) fn write(at: &Path, target: &Path, icon: u32) -> io::Result<()> {
    let (link, file) = new_link()?;
    let target = Wide::new(target);
    unsafe {
        link.SetPath(target.ptr())?;
        link.SetIconLocation(target.ptr(), icon as i32)?;
        file.Save(&path_text(at)?, true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_keeps_its_icon() {
        let folder = std::env::temp_dir().join(format!("easykey-link-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let at = folder.join("EasyKey.lnk");
        assert!(icon(&at).is_err());
        write(&at, &std::env::current_exe().unwrap(), 3).unwrap();
        assert_eq!(icon(&at).unwrap(), 3);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
