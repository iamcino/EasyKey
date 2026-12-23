//! Which keyboard Windows uses, and when EasyKey asks for its own.
//!
//! The text service only types while EasyKey is the keyboard chosen in
//! Windows (R-ARCH-6). A person should not have to know that, so EasyKey is
//! chosen for them, unless they chose another keyboard themselves.

const VIETNAMESE: u16 = 0x2A;
/// Chinese, Japanese and Korean read the letters with keyboards of their own.
const WITH_OWN_KEYBOARD: [u16; 3] = [0x04, 0x11, 0x12];

/// What a window's thread uses: the low half of its keyboard layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language(pub u16);

impl Language {
    fn primary(self) -> u16 {
        self.0 & 0x3FF
    }

    pub fn is_vietnamese(self) -> bool {
        self.primary() == VIETNAMESE
    }

    pub fn has_own_keyboard(self) -> bool {
        WITH_OWN_KEYBOARD.contains(&self.primary())
    }
}

/// Follows the window in front.
#[derive(Default)]
pub struct Keeper {
    /// The person went from EasyKey to another keyboard.
    by_hand: bool,
    /// The thread of the window in front and what it used last.
    last: Option<(u32, Language)>,
}

impl Keeper {
    /// Another window came to the front. `now_in` says what a thread uses
    /// now, and nothing for one that has ended. True: choose EasyKey for it.
    pub fn came_to_front(&mut self, thread: u32, now_in: impl Fn(u32) -> Option<Language>) -> bool {
        if let Some((before, _)) = self.last {
            if let Some(language) = now_in(before) {
                self.uses(before, language);
            }
        }
        let Some(language) = now_in(thread) else {
            return false;
        };
        if self.last.is_none_or(|(before, _)| before != thread) {
            self.last = Some((thread, language));
        }
        self.wants_easykey(language)
    }

    /// The window in front uses `language` now.
    pub fn uses(&mut self, thread: u32, language: Language) {
        if language.is_vietnamese() {
            self.by_hand = false;
        } else if self
            .last
            .is_some_and(|(before, last)| before == thread && last.is_vietnamese())
        {
            self.by_hand = true;
        }
        self.last = Some((thread, language));
    }

    /// The person switched to Vietnamese with the switch keys.
    pub fn switched_to_vietnamese(&mut self, language: Language) -> bool {
        self.by_hand = false;
        self.wants_easykey(language)
    }

    fn wants_easykey(&self, language: Language) -> bool {
        !self.by_hand && !language.is_vietnamese() && !language.has_own_keyboard()
    }
}

#[cfg(windows)]
pub mod win {
    use super::{Keeper, Language};
    use std::cell::RefCell;
    use std::time::Duration;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST,
    };

    thread_local! {
        static KEEPER: RefCell<Keeper> = RefCell::default();
    }

    /// How long Windows may take to pass a choice on to the app.
    const SETTLE: Duration = Duration::from_millis(200);

    fn thread_in_front() -> u32 {
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut()) }
    }

    fn language_of(thread: u32) -> Option<Language> {
        // 0 would ask about this thread.
        let layout = (thread != 0).then(|| unsafe { GetKeyboardLayout(thread) } as usize)?;
        (layout != 0).then_some(Language(layout as u16))
    }

    pub fn app_came_to_front() {
        let choose =
            KEEPER.with_borrow_mut(|keeper| keeper.came_to_front(thread_in_front(), language_of));
        if choose {
            choose_easykey();
        }
    }

    /// The text service began or stopped to type in the app in front. That
    /// may be the person choosing another keyboard, or a click.
    pub fn text_service_moved() {
        slint::Timer::single_shot(SETTLE, || {
            let thread = thread_in_front();
            if let Some(language) = language_of(thread) {
                KEEPER.with_borrow_mut(|keeper| keeper.uses(thread, language));
            }
        });
    }

    pub fn switched_to_vietnamese() {
        let choose = language_of(thread_in_front()).is_some_and(|language| {
            KEEPER.with_borrow_mut(|keeper| keeper.switched_to_vietnamese(language))
        });
        if choose {
            choose_easykey();
        }
    }

    fn choose_easykey() {
        if let Err(error) = easykey_install::win::user::select_keyboard() {
            // Not installed, or taken out of the list in Windows settings.
            tracing::info!(%error, "EasyKey is not among the keyboards of Windows");
            return;
        }
        // An app that was open already may keep the keyboard it had.
        let window = unsafe { GetForegroundWindow() } as usize;
        slint::Timer::single_shot(SETTLE, move || {
            let front = unsafe { GetForegroundWindow() };
            let language = language_of(thread_in_front());
            if front as usize == window && language.is_some_and(|now| !now.is_vietnamese()) {
                let layout = 0x042A_042A;
                unsafe { PostMessageW(front, WM_INPUTLANGCHANGEREQUEST, 0, layout) };
            }
            text_service_moved();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: Language = Language(0x0409);
    const VI: Language = Language(0x042A);
    const JA: Language = Language(0x0411);

    #[test]
    fn easykey_is_chosen_until_the_person_chooses_another_keyboard() {
        let mut keeper = Keeper::default();
        assert!(keeper.came_to_front(1, |_| Some(EN)));
        keeper.uses(1, VI);
        // Another app that was open before still has the old keyboard.
        assert!(keeper.came_to_front(2, |t| Some(if t == 1 { VI } else { EN })));
        keeper.uses(2, VI);
        // Win+Space.
        keeper.uses(2, EN);
        assert!(!keeper.came_to_front(3, |_| Some(EN)));
        assert!(!keeper.came_to_front(1, |_| Some(EN)));
        // Back to EasyKey, by hand...
        keeper.uses(1, VI);
        assert!(keeper.came_to_front(4, |t| Some(if t == 1 { VI } else { EN })));
    }

    #[test]
    fn a_choice_made_outside_a_text_is_seen_when_the_next_app_comes() {
        let mut keeper = Keeper::default();
        keeper.came_to_front(1, |_| Some(VI));
        assert!(!keeper.came_to_front(2, |_| Some(EN)));
        // The switch keys bring EasyKey back.
        assert!(keeper.switched_to_vietnamese(EN));
        assert!(keeper.came_to_front(3, |_| Some(EN)));
    }

    #[test]
    fn languages_with_a_keyboard_of_their_own_keep_it() {
        let mut keeper = Keeper::default();
        assert!(!keeper.came_to_front(1, |_| Some(JA)));
        assert!(!keeper.switched_to_vietnamese(JA));
        assert!(!keeper.came_to_front(2, |t| (t == 1).then_some(EN)));
    }
}
