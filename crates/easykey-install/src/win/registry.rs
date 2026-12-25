//! Small registry helpers, always in the 64-bit view.

use super::Wide;
use std::ffi::c_void;
use std::io;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegOpenKeyExW,
    RegSetValueExW, HKEY, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_ANY, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
};

pub enum Value<'a> {
    Text(&'a str),
    Number(u32),
}

fn done(status: WIN32_ERROR) -> io::Result<()> {
    status.ok().map_err(io::Error::from)
}

fn done_or_absent(status: WIN32_ERROR) -> io::Result<()> {
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND {
        return Ok(());
    }
    done(status)
}

pub fn set(root: HKEY, key: &str, values: &[(&str, Value)]) -> io::Result<()> {
    let mut handle = HKEY::default();
    unsafe {
        done(RegCreateKeyExW(
            root,
            Wide::new(key).ptr(),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE | KEY_WOW64_64KEY,
            None,
            &mut handle,
            None,
        ))?;
        let result = values.iter().try_for_each(|(name, value)| {
            let (kind, bytes) = match value {
                Value::Text(text) => (
                    REG_SZ,
                    Wide::new(text)
                        .0
                        .iter()
                        .flat_map(|u| u.to_le_bytes())
                        .collect(),
                ),
                Value::Number(number) => (REG_DWORD, number.to_le_bytes().to_vec()),
            };
            let bytes: Vec<u8> = bytes;
            done(RegSetValueExW(
                handle,
                Wide::new(name).ptr(),
                None,
                kind,
                Some(&bytes),
            ))
        });
        let _ = RegCloseKey(handle);
        result
    }
}

/// An empty `name` reads the key's default value.
pub fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let (key, name) = (Wide::new(key), Wide::new(name));
    let read = |buffer: Option<*mut c_void>, size: &mut u32| unsafe {
        RegGetValueW(
            root,
            key.ptr(),
            name.ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            buffer,
            Some(size),
        )
        .ok()
    };
    let mut size = 0;
    read(None, &mut size).ok()?;
    let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
    read(Some(buffer.as_mut_ptr().cast()), &mut size).ok()?;
    let units = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buffer[..units]))
}

/// Is there a value of this name, of any kind?
pub fn has_value(root: HKEY, key: &str, name: &str) -> bool {
    let (key, name) = (Wide::new(key), Wide::new(name));
    let flags = RRF_RT_ANY | RRF_SUBKEY_WOW6464KEY;
    unsafe { RegGetValueW(root, key.ptr(), name.ptr(), flags, None, None, None) }.is_ok()
}

pub fn exists(root: HKEY, key: &str) -> bool {
    let mut handle = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            root,
            Wide::new(key).ptr(),
            None,
            KEY_READ | KEY_WOW64_64KEY,
            &mut handle,
        )
    };
    if status.is_ok() {
        let _ = unsafe { RegCloseKey(handle) };
    }
    status.is_ok()
}

pub fn delete_key(root: HKEY, key: &str) -> io::Result<()> {
    done_or_absent(unsafe { RegDeleteTreeW(root, Wide::new(key).ptr()) })
}

pub fn delete_value(root: HKEY, key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (Wide::new(key), Wide::new(name));
    done_or_absent(unsafe { RegDeleteKeyValueW(root, key.ptr(), PCWSTR(name.0.as_ptr())) })
}
