//! Names other programs or an installed copy depend on. Changing one
//! after the first release strands installed machines.

/// `%ProgramFiles%\EasyKey\<version>\` (R-PKG-6). Someone may keep Legacy in
/// that folder, so only folders named like a version are ours.
pub const INSTALL_DIR: &str = "EasyKey";
/// Files a host still holds wait here until the next restart.
pub const LEFTOVERS_DIR: &str = "EasyKey.old";
pub const SHELL_EXE: &str = "EasyKey.exe";
pub const TIP_DLL: &str = "easykey-tip.dll";
/// The same text service for 32-bit apps.
pub const TIP32_DLL: &str = "easykey-tip32.dll";
pub const SETUP_EXE: &str = "EasyKey-Setup.exe";

/// Final. Legacy 1.6.0 looks for it to see that a move
/// finished, so it is written last and removed first.
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\EasyKey";
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "EasyKey2";
pub const SETTINGS_KEY: &str = r"Software\EasyKey2";
pub const SETTINGS_VALUE: &str = "SettingsJson";
/// What the person chose in the installer. The shell takes it over at its
/// next start.
pub const CHOSEN_MATERIAL: &str = "SetupMaterial";
pub const CHOSEN_START: &str = "SetupStartWithWindows";
/// The materials as the settings name them. The icons of the shell have the
/// same order.
pub const MATERIALS: [&str; 5] = ["porcelain", "glass", "paper", "ink", "cinder"];
/// The seasonal themes, each a choice beside the materials in its days. They
/// have no icon.
pub const SEASONS: [&str; 2] = ["christmas", "tet"];
/// All of them, each where the windows count it.
pub const THEMES: [&str; 7] = [
    MATERIALS[0],
    MATERIALS[1],
    MATERIALS[2],
    MATERIALS[3],
    SEASONS[0],
    SEASONS[1],
    MATERIALS[4],
];
/// The kill switch the TIP reads, and the version it was set for.
pub const PASS_THROUGH: &str = "PassThrough";
pub const PASS_THROUGH_FOR: &str = "PassThroughFor";
/// The keyboard for English was added once. Later the list is the person's.
pub const ENGLISH_ADDED: &str = "EnglishKeyboardAdded";
/// The keyboards of Windows that the person had EasyKey put away, as Windows
/// lists them. Without this value they are left alone.
pub const PUT_AWAY: &str = "KeyboardsPutAway";
/// `%LOCALAPPDATA%\EasyKey`.
pub const USER_DATA_DIR: &str = "EasyKey";
/// What the updater did, in that folder.
pub const UPDATE_LOG: &str = "update.log";
/// The V and the E that the taskbar shows for the keyboard, in that folder.
/// `easykey-tip` registers these paths. The shell draws them in the theme.
pub const KEYBOARD_ICONS: [&str; 2] = ["keyboard-v.ico", "keyboard-e.ico"];

/// EasyKey Legacy keeps its settings there for us, in `%LOCALAPPDATA%`.
pub const LEGACY_SETTINGS: &str = r"EasyKey Legacy\settings-export.json";

/// Without a version (R-NAME-2); 1.x is EasyKey Legacy.
pub const DISPLAY_NAME: &str = "EasyKey";
pub const PUBLISHER: &str = "Cino";

/// The text service, as `easykey-tip` registers it.
pub const CLSID_TIP: u128 = 0xc79104b3_3d92_47d9_b892_b3e538ccf141;
pub const PROFILE_VI: u128 = 0xc05e734b_711d_4c23_acd3_ea4a3789f197;
pub const PROFILE_EN: u128 = 0x77e45599_c4e1_4d16_8b6b_12dd2006551f;
/// Up to 2.0.2. Windows remembers the icon of a profile until the person
/// signs out, and theirs was in the folder of the version, gone with it.
pub const OLD_PROFILE_VI: u128 = 0x957a37a2_9335_4772_9085_22becb33efeb;
pub const OLD_PROFILE_EN: u128 = 0xdea7702d_4fba_49c7_91df_ddfda257656b;
pub const LANGID_VI: u16 = 0x042A;
pub const LANGID_EN: u16 = 0x0409;

pub const SHELL_MUTEX: &str = r"Local\EasyKey2-Shell";
pub const SHELL_SHOW_EVENT: &str = r"Local\EasyKey2-Show";
pub const SHELL_QUIT_EVENT: &str = r"Local\EasyKey2-Quit";
/// Followed by the user's SID, as each user decides for themselves.
pub const ADMIN_TASK_PREFIX: &str = "EasyKey2-";
/// For the elevated setup program: the per-machine steps. An older version
/// starts a newer one with it, so it stays.
pub const MACHINE_INSTALL_ARG: &str = "--machine-install";
/// For the elevated setup program, followed by the SID of who asked.
pub const ADMIN_START_ARG: &str = "--machine-admin-start";
pub const NORMAL_START_ARG: &str = "--machine-normal-start";
/// Followed by the user's SID. Not the prefix above with more behind it, as
/// that one is read back as a SID.
pub const UPDATE_TASK_PREFIX: &str = "EasyKey update ";
/// For the elevated setup program, followed by the SID of who asked.
pub const UPDATES_ON_ARG: &str = "--machine-updates-on";
/// What the update task tells the installed setup program.
pub const UPDATE_BY_TASK_ARG: &str = "--machine-update";
/// Update without a window and without asking, through that task.
pub const QUIET_UPDATE_ARG: &str = "--quiet-update";
/// The update task keeps its package here, beside the versions. Only
/// administrators can write to it.
pub const UPDATE_DIR: &str = "update";
/// The shell was started by that task.
pub const SHELL_BY_TASK_ARG: &str = "--by-task";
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

/// Does an entry of the install folder belong to a version of ours?
pub fn is_version_folder(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_digit())
        && name.contains('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
}

#[cfg(test)]
mod tests {
    use super::is_version_folder;

    #[test]
    fn guid_is_written_the_registry_way() {
        assert_eq!(
            super::guid(super::CLSID_TIP),
            "{C79104B3-3D92-47D9-B892-B3E538CCF141}"
        );
    }

    #[test]
    fn only_folders_named_like_a_version_are_ours() {
        for name in ["2.0.0", "2.10.3", "2.1.0-beta.1"] {
            assert!(is_version_folder(name), "{name}");
        }
        for name in ["EasyKey.exe", "backup", "2024", "1.6.4 old", ""] {
            assert!(!is_version_folder(name), "{name}");
        }
    }
}
