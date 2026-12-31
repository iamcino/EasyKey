//! Small registry helpers, always in the 64-bit view.

use super::Wide;
use std::ffi::c_void;
use std::io;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegEnumValueW,
    RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE,
    REG_DWORD, REG_MULTI_SZ, REG_OPTION_NON_VOLATILE, REG_ROUTINE_FLAGS, REG_SZ, RRF_RT_REG_DWORD,
    RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
};

pub enum Value<'a> {
    Text(&'a str),
    Texts(&'a [String]),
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
                Value::Texts(texts) => (
                    REG_MULTI_SZ,
                    texts
                        .iter()
                        .flat_map(|text| Wide::new(text).0)
                        .chain([0])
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
    let units = units(root, key, name, RRF_RT_REG_SZ)?;
    Some(String::from_utf16_lossy(
        &units[..units.len().saturating_sub(1)],
    ))
}

/// The texts of a value that holds a list of them.
pub fn texts(root: HKEY, key: &str, name: &str) -> Option<Vec<String>> {
    let units = units(root, key, name, RRF_RT_REG_MULTI_SZ)?;
    Some(
        units
            .split(|unit| *unit == 0)
            .filter(|text| !text.is_empty())
            .map(String::from_utf16_lossy)
            .collect(),
    )
}

fn units(root: HKEY, key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u16>> {
    let (key, name) = (Wide::new(key), Wide::new(name));
    let read = |buffer: Option<*mut c_void>, size: &mut u32| unsafe {
        RegGetValueW(
            root,
            key.ptr(),
            name.ptr(),
            kind | RRF_SUBKEY_WOW6464KEY,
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
    buffer.truncate(size as usize / 2);
    Some(buffer)
}

pub fn number(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let (key, name) = (Wide::new(key), Wide::new(name));
    let (mut number, mut size) = (0u32, 4u32);
    let flags = RRF_RT_REG_DWORD | RRF_SUBKEY_WOW6464KEY;
    let into = Some((&raw mut number).cast());
    // SAFETY: four bytes for a value of four bytes.
    unsafe {
        RegGetValueW(
            root,
            key.ptr(),
            name.ptr(),
            flags,
            None,
            into,
            Some(&mut size),
        )
    }
    .is_ok()
    .then_some(number)
}

/// The names of the keys in `key`.
pub fn keys(root: HKEY, key: &str) -> Vec<String> {
    names(root, key, |handle, index, buffer, len| unsafe {
        RegEnumKeyExW(handle, index, Some(buffer), len, None, None, None, None)
    })
}

/// The names of the values in `key`.
pub fn values(root: HKEY, key: &str) -> Vec<String> {
    names(root, key, |handle, index, buffer, len| unsafe {
        RegEnumValueW(handle, index, Some(buffer), len, None, None, None, None)
    })
}

fn names(
    root: HKEY,
    key: &str,
    next: impl Fn(HKEY, u32, PWSTR, &mut u32) -> WIN32_ERROR,
) -> Vec<String> {
    let mut handle = HKEY::default();
    let access = KEY_READ | KEY_WOW64_64KEY;
    // SAFETY: the texts outlive the call, and the key is closed below.
    if unsafe { RegOpenKeyExW(root, Wide::new(key).ptr(), None, access, &mut handle) }.is_err() {
        return Vec::new();
    }
    let mut buffer = [0u16; 512];
    let found = (0..)
        .map_while(|index| {
            let mut len = buffer.len() as u32;
            next(handle, index, PWSTR(buffer.as_mut_ptr()), &mut len)
                .is_ok()
                .then(|| String::from_utf16_lossy(&buffer[..len as usize]))
        })
        .collect();
    let _ = unsafe { RegCloseKey(handle) };
    found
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
