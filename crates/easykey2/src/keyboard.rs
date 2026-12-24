//! Which keyboard Windows uses, and when EasyKey asks for its own.
//!
//! The text service only types while EasyKey is the keyboard chosen in
//! Windows (R-ARCH-6). A person should not have to know that, so EasyKey is
//! chosen for them, unless they chose another keyboard themselves.

const VIETNAMESE: u16 = 0x2A;
/// EasyKey is a keyboard for this English too.
const ENGLISH_US: u16 = 0x0409;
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

    pub fn is_english(self) -> bool {
        self.0 == ENGLISH_US
    }

    pub fn has_own_keyboard(self) -> bool {
        WITH_OWN_KEYBOARD.contains(&self.primary())
    }
}

/// The keyboard of a window's thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keyboard {
    pub language: Language,
    /// What the text service said. Windows has Vietnamese keyboards of its
    /// own, and the layout does not tell them from EasyKey. `None` where the
    /// text service never spoke: another keyboard, or an app without text
    /// services.
    pub chosen: Option<bool>,
}

impl Keyboard {
    fn is_easykey(self) -> bool {
        (self.language.is_vietnamese() || self.language.is_english()) && self.chosen == Some(true)
    }

    fn may_be_easykey(self) -> bool {
        self.is_easykey() || self.language.is_vietnamese() && self.chosen.is_none()
    }
}

/// Follows the window in front.
#[derive(Default)]
pub struct Keeper {
    /// The person went from EasyKey to another keyboard.
    by_hand: bool,
    /// The thread of the window in front and what it used last.
    last: Option<(u32, Keyboard)>,
}

impl Keeper {
    /// Another window came to the front. `now_in` says what a thread uses
    /// now, and nothing for one that has ended. True: choose EasyKey for it.
    pub fn came_to_front(&mut self, thread: u32, now_in: impl Fn(u32) -> Option<Keyboard>) -> bool {
        if let Some((before, last)) = self.last {
            if let Some(keyboard) = now_in(before) {
                // An app that is closing gives its text service up. That is
                // no choice of the person.
                let gave_up = keyboard.chosen == Some(false) && keyboard.language == last.language;
                if !gave_up {
                    self.uses(before, keyboard);
                }
            }
        }
        let Some(keyboard) = now_in(thread) else {
            return false;
        };
        if self.last.is_none_or(|(before, _)| before != thread) {
            self.last = Some((thread, keyboard));
        }
        self.wants_easykey(keyboard)
    }

    /// The window in front uses `keyboard` now.
    pub fn uses(&mut self, thread: u32, keyboard: Keyboard) {
        if keyboard.is_easykey() {
            self.by_hand = false;
        } else if !keyboard.may_be_easykey()
            && self
                .last
                .is_some_and(|(before, last)| before == thread && last.may_be_easykey())
        {
            self.by_hand = true;
        }
        self.last = Some((thread, keyboard));
    }

    /// The person switched to Vietnamese with the switch keys.
    pub fn switched_to_vietnamese(&mut self, keyboard: Keyboard) -> bool {
        self.by_hand = false;
        self.wants_easykey(keyboard)
    }

    /// Choosing it once more where it is chosen already changes nothing.
    fn wants_easykey(&self, keyboard: Keyboard) -> bool {
        !self.by_hand && !keyboard.is_easykey() && !keyboard.language.has_own_keyboard()
    }
}

#[cfg(windows)]
pub mod win {
    use super::{Keeper, Keyboard, Language};
    use crate::ipc::ShellIpc;
    use std::cell::RefCell;
    use std::rc::Rc;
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

    fn keyboard_of(thread: u32, ipc: &ShellIpc) -> Option<Keyboard> {
        Some(Keyboard {
            language: language_of(thread)?,
            chosen: ipc.is_chosen(thread),
        })
    }

    pub fn app_came_to_front(ipc: &Rc<ShellIpc>) {
        let choose = KEEPER.with_borrow_mut(|keeper| {
            keeper.came_to_front(thread_in_front(), |thread| keyboard_of(thread, ipc))
        });
        if choose {
            choose_easykey(ipc);
        }
    }

    /// The text service began or stopped to type in the app in front. That
    /// may be the person choosing another keyboard, or a click.
    pub fn text_service_moved(ipc: &Rc<ShellIpc>) {
        let ipc = ipc.clone();
        slint::Timer::single_shot(SETTLE, move || {
            let thread = thread_in_front();
            if let Some(keyboard) = keyboard_of(thread, &ipc) {
                KEEPER.with_borrow_mut(|keeper| keeper.uses(thread, keyboard));
            }
        });
    }

    pub fn switched_to_vietnamese(ipc: &Rc<ShellIpc>) {
        let choose = keyboard_of(thread_in_front(), ipc).is_some_and(|keyboard| {
            KEEPER.with_borrow_mut(|keeper| keeper.switched_to_vietnamese(keyboard))
        });
        if choose {
            choose_easykey(ipc);
        }
    }

    fn choose_easykey(ipc: &Rc<ShellIpc>) {
        // Who has English in front keeps it, with EasyKey for English.
        let english = language_of(thread_in_front()).is_some_and(Language::is_english);
        if english && easykey_install::win::user::select_keyboard(true).is_ok() {
            text_service_moved(ipc);
            return;
        }
        if let Err(error) = easykey_install::win::user::select_keyboard(false) {
            // Not installed, or taken out of the list in Windows settings.
            tracing::info!(%error, "EasyKey is not among the keyboards of Windows");
            return;
        }
        // An app that was open already may keep the keyboard it had.
        let window = unsafe { GetForegroundWindow() } as usize;
        let ipc = ipc.clone();
        slint::Timer::single_shot(SETTLE, move || {
            let front = unsafe { GetForegroundWindow() };
            let language = language_of(thread_in_front());
            if front as usize == window && language.is_some_and(|now| !now.is_vietnamese()) {
                let layout = 0x042A_042A;
                unsafe { PostMessageW(front, WM_INPUTLANGCHANGEREQUEST, 0, layout) };
            }
            text_service_moved(&ipc);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: Keyboard = keyboard(0x0409, None);
    const VI: Keyboard = keyboard(0x042A, Some(true));
    /// A Vietnamese keyboard of Windows, before and after EasyKey was in use
    /// in the app.
    const TELEX: Keyboard = keyboard(0x042A, None);
    const TELEX_NOW: Keyboard = keyboard(0x042A, Some(false));
    const JA: Keyboard = keyboard(0x0411, None);

    const fn keyboard(language: u16, chosen: Option<bool>) -> Keyboard {
        Keyboard {
            language: Language(language),
            chosen,
        }
    }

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

    #[test]
    fn a_vietnamese_keyboard_of_windows_gives_way_unless_chosen_by_hand() {
        let mut keeper = Keeper::default();
        assert!(keeper.came_to_front(1, |_| Some(TELEX)));
        keeper.uses(1, VI);
        assert!(!keeper.came_to_front(1, |_| Some(VI)));
        keeper.uses(1, TELEX_NOW);
        assert!(!keeper.came_to_front(2, |t| Some(if t == 1 { TELEX_NOW } else { TELEX })));
        keeper.uses(2, TELEX);
        assert!(!keeper.came_to_front(3, |_| Some(TELEX)));
        assert!(keeper.switched_to_vietnamese(TELEX));
    }

    #[test]
    fn easykey_for_english_is_easykey_too() {
        const EASYKEY: Keyboard = keyboard(0x0409, Some(true));
        const US: Keyboard = keyboard(0x0409, Some(false));
        let mut keeper = Keeper::default();
        assert!(keeper.came_to_front(1, |_| Some(EN)));
        keeper.uses(1, EASYKEY);
        assert!(!keeper.came_to_front(1, |_| Some(EASYKEY)));
        // From one of the two to the other.
        keeper.uses(1, VI);
        keeper.uses(1, EASYKEY);
        // The app closes.
        assert!(keeper.came_to_front(2, |t| Some(if t == 1 { US } else { EN })));
        // The US keyboard, by hand.
        keeper.uses(2, EASYKEY);
        keeper.uses(2, US);
        assert!(!keeper.came_to_front(3, |t| Some(if t == 2 { US } else { EN })));
    }

    #[test]
    fn closing_an_app_is_not_a_choice() {
        let mut keeper = Keeper::default();
        keeper.came_to_front(1, |_| Some(VI));
        assert!(keeper.came_to_front(2, |t| Some(if t == 1 { TELEX_NOW } else { EN })));
    }
}
