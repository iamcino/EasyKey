//! The Christmas theme is a choice from 1 December to 6 January. Outside
//! those days the material that was there before is back.

/// Whether a day of the year (month 1 to 12) belongs to the season.
pub fn includes(month: u16, day: u16) -> bool {
    month == 12 || (month == 1 && day <= 6)
}

#[cfg(windows)]
pub fn is_now() -> bool {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    includes(now.wMonth, now.wDay)
}

/// Pictures and tests are the same all year.
#[cfg(not(windows))]
pub fn is_now() -> bool {
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_season_ends_after_epiphany() {
        let days = [(11, 30), (12, 1), (12, 31), (1, 6), (1, 7)];
        let inside = days.map(|(month, day)| super::includes(month, day));
        assert_eq!(inside, [false, true, true, true, false]);
    }
}
