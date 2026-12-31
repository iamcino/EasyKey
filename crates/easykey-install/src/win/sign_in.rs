//! Digits at the sign-in screen, for the PIN.
//!
//! That screen runs as the system account. It takes the language in use over
//! from the person, but looks up its layout in the lists of its own account.
//! With no layout named there it gets the Vietnamese one of Windows, whose
//! number row types ă â ê.
//!
//! Naming the layout in `Substitutes` is not enough: Windows writes that key
//! anew from the languages of the account, and drops what belongs to none of
//! them. So Vietnamese becomes one of its languages, with the US layout.

use super::registry::{self, Value};
use std::io;
use windows::Win32::System::Registry::{HKEY, HKEY_USERS};

const SYSTEM: &str = ".DEFAULT";
const VI: &str = "vi";
/// Vietnamese, and the US layout, as Windows names them.
const LAYOUT_VI: &str = "0000042a";
const LAYOUT_US: &str = "00000409";
/// The US layout under Vietnamese, in the list of languages.
const KEYBOARD: &str = "042A:00000409";

pub fn keep_digits() -> io::Result<()> {
    Account::system().keep_digits()
}

pub fn forget_digits() -> io::Result<()> {
    Account::system().forget_digits()
}

struct Account {
    root: HKEY,
    languages: String,
    preload: String,
    substitutes: String,
}

impl Account {
    fn system() -> Self {
        Self::at(HKEY_USERS, SYSTEM)
    }

    fn at(root: HKEY, base: &str) -> Self {
        Self {
            root,
            languages: format!(r"{base}\Control Panel\International\User Profile"),
            preload: format!(r"{base}\Keyboard Layout\Preload"),
            substitutes: format!(r"{base}\Keyboard Layout\Substitutes"),
        }
    }

    /// The Vietnamese keyboards in the list of languages.
    fn vietnamese(&self) -> Vec<String> {
        registry::keys(self.root, &self.languages)
            .iter()
            .flat_map(|tag| registry::values(self.root, &format!(r"{}\{tag}", self.languages)))
            .filter(|name| name.to_ascii_uppercase().starts_with("042A:"))
            .collect()
    }

    /// The numbers in `Preload`, and the layout of each.
    fn preloaded(&self) -> Vec<(u32, String)> {
        registry::values(self.root, &self.preload)
            .iter()
            .filter_map(|name| {
                let layout = registry::text(self.root, &self.preload, name)?;
                Some((name.parse().ok()?, layout))
            })
            .collect()
    }

    fn keep_digits(&self) -> io::Result<()> {
        // First, as it works alone until Windows writes the key anew.
        if registry::text(self.root, &self.substitutes, LAYOUT_VI).is_none() {
            let layout = [(LAYOUT_VI, Value::Text(LAYOUT_US))];
            registry::set(self.root, &self.substitutes, &layout)?;
        }
        if !self.vietnamese().is_empty() {
            return Ok(());
        }
        // Without a list, Vietnamese would become the only language in it.
        let Some(mut tags) = registry::texts(self.root, &self.languages, "Languages")
            .filter(|tags| !tags.is_empty())
        else {
            return Ok(());
        };
        let key = format!(r"{}\{VI}", self.languages);
        registry::set(self.root, &key, &[(KEYBOARD, Value::Number(1))])?;
        if !tags.iter().any(|tag| tag.eq_ignore_ascii_case(VI)) {
            tags.push(VI.into());
            let list = [("Languages", Value::Texts(&tags))];
            registry::set(self.root, &self.languages, &list)?;
        }
        let preloaded = self.preloaded();
        if preloaded.iter().any(|(_, layout)| is_vietnamese(layout)) {
            return Ok(());
        }
        let next = preloaded.iter().map(|(at, _)| at + 1).max().unwrap_or(1);
        let layout = [(&*next.to_string(), Value::Text(LAYOUT_VI))];
        registry::set(self.root, &self.preload, &layout)
    }

    /// Any other Vietnamese keyboard of the account stays, and the layout
    /// with it.
    fn forget_digits(&self) -> io::Result<()> {
        let keyboards = self.vietnamese();
        if keyboards.iter().any(|name| name != KEYBOARD) {
            return Ok(());
        }
        if !keyboards.is_empty() {
            let tags = registry::texts(self.root, &self.languages, "Languages").unwrap_or_default();
            let left: Vec<_> = tags
                .into_iter()
                .filter(|tag| !tag.eq_ignore_ascii_case(VI))
                .collect();
            if left.is_empty() {
                return Ok(());
            }
            let list = [("Languages", Value::Texts(&left))];
            registry::set(self.root, &self.languages, &list)?;
            registry::delete_key(self.root, &format!(r"{}\{VI}", self.languages))?;
            // Windows reads the numbers up to the first gap.
            let preloaded = self.preloaded();
            if let Some((last, layout)) = preloaded.iter().max_by_key(|(at, _)| *at) {
                if is_vietnamese(layout) && *last > 1 {
                    registry::delete_value(self.root, &self.preload, &last.to_string())?;
                }
            }
        }
        if registry::text(self.root, &self.substitutes, LAYOUT_VI).as_deref() == Some(LAYOUT_US) {
            registry::delete_value(self.root, &self.substitutes, LAYOUT_VI)?;
        }
        Ok(())
    }
}

fn is_vietnamese(layout: &str) -> bool {
    layout.eq_ignore_ascii_case(LAYOUT_VI)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    /// A made-up account in a key of its own, gone when the test ends.
    struct Scratch(String, Account);

    impl Scratch {
        fn new(name: &str) -> Self {
            let base = format!(r"Software\EasyKeyTest-{}-{name}", std::process::id());
            let account = Account::at(HKEY_CURRENT_USER, &base);
            Self(base, account)
        }

        /// As Windows has it on a PC in English.
        fn english(name: &str) -> Self {
            let scratch = Self::new(name);
            let account = &scratch.1;
            let tags = ["en-US".to_string()];
            let set = |key: &str, values: &[(&str, Value)]| {
                registry::set(account.root, key, values).unwrap();
            };
            set(&account.languages, &[("Languages", Value::Texts(&tags))]);
            let english = format!(r"{}\en-US", account.languages);
            set(&english, &[("0409:00000409", Value::Number(1))]);
            set(&account.preload, &[("1", Value::Text(LAYOUT_US))]);
            scratch
        }

        #[allow(clippy::type_complexity)]
        fn state(&self) -> (Vec<String>, Vec<String>, Vec<(u32, String)>, Option<String>) {
            let account = &self.1;
            (
                registry::texts(account.root, &account.languages, "Languages").unwrap_or_default(),
                account.vietnamese(),
                account.preloaded(),
                registry::text(account.root, &account.substitutes, LAYOUT_VI),
            )
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = registry::delete_key(HKEY_CURRENT_USER, &self.0);
        }
    }

    #[test]
    fn vietnamese_joins_the_languages_and_leaves_again() {
        let scratch = Scratch::english("joins");
        let before = scratch.state();
        // Twice, as every update does it again.
        for _ in 0..2 {
            scratch.1.keep_digits().unwrap();
            let (tags, keyboards, preloaded, layout) = scratch.state();
            assert_eq!(tags, ["en-US", "vi"]);
            assert_eq!(keyboards, [KEYBOARD]);
            assert_eq!(
                preloaded,
                [(1, LAYOUT_US.to_string()), (2, LAYOUT_VI.to_string())]
            );
            assert_eq!(layout.as_deref(), Some(LAYOUT_US));
        }
        scratch.1.forget_digits().unwrap();
        assert_eq!(scratch.state(), before);
    }

    #[test]
    fn a_lost_layout_comes_back() {
        let scratch = Scratch::english("lost");
        let account = &scratch.1;
        account.keep_digits().unwrap();
        registry::delete_value(account.root, &account.substitutes, LAYOUT_VI).unwrap();
        account.keep_digits().unwrap();
        assert_eq!(scratch.state().3.as_deref(), Some(LAYOUT_US));
    }

    #[test]
    fn a_vietnamese_keyboard_that_was_there_stays() {
        let scratch = Scratch::english("stays");
        let account = &scratch.1;
        let key = format!(r"{}\vi", account.languages);
        registry::set(account.root, &key, &[("042A:0000042A", Value::Number(1))]).unwrap();
        account.keep_digits().unwrap();
        assert_eq!(scratch.state().1, ["042A:0000042A"]);
        account.forget_digits().unwrap();
        assert_eq!(scratch.state().1, ["042A:0000042A"]);
    }

    #[test]
    fn an_account_without_a_list_gets_the_layout_alone() {
        let scratch = Scratch::new("none");
        scratch.1.keep_digits().unwrap();
        let (tags, keyboards, _, layout) = scratch.state();
        assert!(tags.is_empty() && keyboards.is_empty());
        assert_eq!(layout.as_deref(), Some(LAYOUT_US));
    }
}
