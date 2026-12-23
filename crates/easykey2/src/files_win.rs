//! What Windows offers for files and copied text: its own dialogs to choose
//! a file, and the clipboard.

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_OVERWRITEPROMPT, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

const CF_UNICODETEXT: u32 = 13;

/// Ask for a text file to read, or to write when `save_as` has a name. The
/// dialog belongs to the window in use.
pub fn choose_text_file(save_as: Option<&str>) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let filter: Vec<u16> = "Text (*.txt)\0*.txt\0*.*\0*.*\0\0".encode_utf16().collect();
    let extension: Vec<u16> = "txt\0".encode_utf16().collect();
    let mut path = [0u16; 1024];
    for (slot, unit) in path
        .iter_mut()
        .zip(save_as.unwrap_or_default().encode_utf16())
    {
        *slot = unit;
    }
    let chosen = unsafe {
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = GetActiveWindow();
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrDefExt = extension.as_ptr();
        dialog.lpstrFile = path.as_mut_ptr();
        dialog.nMaxFile = path.len() as u32;
        dialog.Flags = OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        if save_as.is_some() {
            dialog.Flags |= OFN_OVERWRITEPROMPT;
            GetSaveFileNameW(&mut dialog)
        } else {
            dialog.Flags |= OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut dialog)
        }
    };
    let len = path.iter().position(|unit| *unit == 0)?;
    (chosen != 0).then(|| std::ffi::OsString::from_wide(&path[..len]).into())
}

/// The clipboard, open until this is dropped.
struct Clipboard;

impl Clipboard {
    /// Another program may have it open for a moment.
    fn open() -> Option<Self> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Some(Clipboard);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        None
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// The copied text, if text was copied.
pub fn copied_text() -> Option<String> {
    let _open = Clipboard::open()?;
    unsafe {
        let data = GetClipboardData(CF_UNICODETEXT);
        if data.is_null() {
            return None;
        }
        let text = GlobalLock(data) as *const u16;
        if text.is_null() {
            return None;
        }
        // SAFETY: the block is locked and has this many bytes.
        let units = std::slice::from_raw_parts(text, GlobalSize(data) / 2);
        let len = units.iter().position(|unit| *unit == 0);
        let text = String::from_utf16_lossy(&units[..len.unwrap_or(units.len())]);
        GlobalUnlock(data);
        Some(text)
    }
}

/// Put plain text in place of what was copied.
pub fn copy_text(text: &str) -> bool {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let Some(_open) = Clipboard::open() else {
        return false;
    };
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
        if block.is_null() {
            return false;
        }
        let target = GlobalLock(block) as *mut u16;
        if target.is_null() {
            GlobalFree(block);
            return false;
        }
        // SAFETY: the block was made for exactly these units.
        std::ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
        GlobalUnlock(block);
        EmptyClipboard();
        // Windows owns the block from here on, unless it refuses it.
        let taken = !SetClipboardData(CF_UNICODETEXT, block as HANDLE).is_null();
        if !taken {
            GlobalFree(block);
        }
        taken
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn copied_text_can_be_changed() {
        assert!(super::copy_text("tiếng Việt 🙂"));
        assert_eq!(super::copied_text().as_deref(), Some("tiếng Việt 🙂"));
    }
}
