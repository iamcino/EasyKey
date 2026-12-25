//! The person's own calendar. Which season a day belongs to is the business
//! of `cino_ui::season`.

/// Year, month and day.
#[cfg(windows)]
pub fn today() -> (i32, u32, u32) {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (now.wYear.into(), now.wMonth.into(), now.wDay.into())
}

/// Pictures and tests are the same all year: Christmas, or the day that
/// `EASYKEY_TODAY` names (`2027-02-06`).
#[cfg(not(windows))]
pub fn today() -> (i32, u32, u32) {
    let named = std::env::var("EASYKEY_TODAY").ok().and_then(|day| {
        let mut parts = day.split('-').map(|part| part.parse::<u32>().ok());
        Some((parts.next()?? as i32, parts.next()??, parts.next()??))
    });
    named.unwrap_or((2026, 12, 25))
}
