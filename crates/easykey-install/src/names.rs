//! Names other programs or an installed copy depend on. Changing one
//! after the first release strands installed machines.

/// `%ProgramFiles%\EasyKey2\<version>\` (R-PKG-6).
pub const INSTALL_DIR: &str = "EasyKey2";
/// Files a host still holds wait here until the next restart.
pub const LEFTOVERS_DIR: &str = "EasyKey2.old";
pub const SHELL_EXE: &str = "easykey2.exe";
pub const TIP_DLL: &str = "easykey2-tip.dll";
pub const SETUP_EXE: &str = "easykey2-setup.exe";

/// Final. Legacy 1.6.0 looks for it to see that a move
/// finished, so it is written last and removed first.
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey";
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "EasyKey2";
pub const SETTINGS_KEY: &str = r"Software\EasyKey2";
/// The kill switch the TIP reads, and the version it was set for.
pub const PASS_THROUGH: &str = "PassThrough";
pub const PASS_THROUGH_FOR: &str = "PassThroughFor";
/// `%LOCALAPPDATA%\EasyKey2`.
pub const USER_DATA_DIR: &str = "EasyKey2";

/// "EasyKey" is not used before 2.0 is stable (R-NAME-2).
pub const DISPLAY_NAME: &str = "EasyKey 2.0";
pub const PUBLISHER: &str = "Cino";

/// The text service, as `easykey-tip` registers it.
pub const CLSID_TIP: u128 = 0xc79104b3_3d92_47d9_b892_b3e538ccf141;
pub const PROFILE_VI: u128 = 0x957a37a2_9335_4772_9085_22becb33efeb;
pub const PROFILE_EN: u128 = 0xdea7702d_4fba_49c7_91df_ddfda257656b;
pub const LANGID_VI: u16 = 0x042A;
pub const LANGID_EN: u16 = 0x0409;

pub const SHELL_MUTEX: &str = r"Local\EasyKey2-Shell";
pub const SHELL_SHOW_EVENT: &str = r"Local\EasyKey2-Show";
pub const SHELL_QUIT_EVENT: &str = r"Local\EasyKey2-Quit";
/// Start in the tray without opening Settings.
pub const SHELL_TRAY_ARG: &str = "--tray";

/// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub fn guid(value: u128) -> String {
    let h = format!("{value:032X}");
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn guid_is_written_the_registry_way() {
        assert_eq!(
            super::guid(super::CLSID_TIP),
            "{C79104B3-3D92-47D9-B892-B3E538CCF141}"
        );
    }
}
