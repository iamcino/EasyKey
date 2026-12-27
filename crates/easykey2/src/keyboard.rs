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

    /// Is it EasyKey, under the language that goes with the mode?
    fn is_easykey_for(self, english: bool) -> bool {
        self.is_easykey() && self.language.is_english() == english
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
    /// Windows is starting. It puts its own first keyboard in place then, in
    /// one app after the other, and none of that is a choice of the person.
    starting: bool,
    /// An app came to the front, and not only the desktop.
    app_seen: bool,
}

impl Keeper {
    pub fn set_starting(&mut self, starting: bool) {
        self.starting = starting;
    }

    pub fn has_seen_no_app(&self) -> bool {
        !self.app_seen
    }

    /// Another window came to the front, where the mode is English or not.
    /// `now_in` says what a thread uses now, and nothing for one that has
    /// ended. True: choose EasyKey for it.
    pub fn came_to_front(
        &mut self,
        thread: u32,
        english: bool,
        now_in: impl Fn(u32) -> Option<Keyboard>,
    ) -> bool {
        self.app_seen = true;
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
        self.wants_easykey(keyboard, english)
    }

    /// The window in front uses `keyboard` now. True: it went from
    /// Vietnamese to English or back, with EasyKey on one side at least, so
    /// the mode goes there too.
    pub fn uses(&mut self, thread: u32, keyboard: Keyboard) -> bool {
        let is_known = |one: Keyboard| one.is_easykey() || one.language.is_english();
        let other_language = self.last.is_some_and(|(before, last)| {
            before == thread
                && last.language.is_english() != keyboard.language.is_english()
                && (last.is_easykey() || keyboard.is_easykey())
                && is_known(last)
                && is_known(keyboard)
        });
        if keyboard.is_easykey() {
            self.by_hand = false;
        } else if !keyboard.may_be_easykey()
            && self
                .last
                .is_some_and(|(before, last)| before == thread && last.may_be_easykey())
        {
            self.by_hand = !self.starting;
        }
        self.last = Some((thread, keyboard));
        other_language && !self.starting
    }

    /// Windows, and not the person, put another keyboard in place of the one
    /// for the mode.
    pub fn lost_at_start(&self, english: bool) -> bool {
        self.starting
            && self
                .last
                .is_some_and(|(_, now)| self.wants_easykey(now, english))
    }

    /// The person switched the mode with the switch keys. Vietnamese needs
    /// EasyKey, so it comes back even after they left it.
    pub fn switched(&mut self, keyboard: Keyboard, english: bool) -> bool {
        self.by_hand &= english;
        self.wants_easykey(keyboard, english)
    }

    /// Choosing it once more where it is chosen already changes nothing.
    fn wants_easykey(&self, keyboard: Keyboard, english: bool) -> bool {
        !self.by_hand && !keyboard.is_easykey_for(english) && !keyboard.language.has_own_keyboard()
    }
}

#[cfg(windows)]
pub mod win {
    use super::{Keeper, Keyboard, Language};
    use crate::ipc::ShellIpc;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetShellWindow, GetSystemMetrics, GetWindowThreadProcessId,
        PostMessageW, SM_SHUTTINGDOWN, WM_INPUTLANGCHANGEREQUEST,
    };

    thread_local! {
        static KEEPER: RefCell<Keeper> = RefCell::default();
        /// A change before this is ours, seen late, and not one of the person.
        static OURS_UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
        /// Windows did not let the stray layout go, so it is not asked again.
        static STRAY_STAYS: Cell<bool> = const { Cell::new(false) };
        /// The logos under VIE and ENG that the taskbar has not read yet.
        static OLD_LOGO: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
    }

    /// An app that was open already may take this long to follow our choice.
    const CHOICE: Duration = Duration::from_secs(2);
    /// Showing a logo ends where it began. Short, as it comes with every step
    /// from V to EV, and the person may choose ENG right after.
    const LOGO: Duration = Duration::from_millis(800);
    /// How long Windows may take to pass a choice on to the app.
    const SETTLE: Duration = Duration::from_millis(200);

    /// Seconds. By then Windows has its keyboards in place.
    const START: u64 = 30;

    fn ours_for(time: Duration) {
        OURS_UNTIL.set(OURS_UNTIL.get().max(Some(Instant::now() + time)));
    }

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

    /// How long ago the desktop of this person started. None: not yet.
    fn desktop_age() -> Option<Duration> {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(GetShellWindow(), &mut process) };
        if process == 0 {
            return None;
        }
        let mut times = [FILETIME::default(); 4];
        let mut now = FILETIME::default();
        let [started, ended, kernel, user] = &mut times;
        let known = unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            let known =
                !handle.is_null() && GetProcessTimes(handle, started, ended, kernel, user) != 0;
            if !handle.is_null() {
                CloseHandle(handle);
            }
            GetSystemTimeAsFileTime(&mut now);
            known
        };
        // Not to be told: as if it had been there for long.
        let age = if known {
            ticks(now).saturating_sub(ticks(*started))
        } else {
            u64::MAX
        };
        Some(Duration::from_micros(age / 10))
    }

    fn ticks(time: FILETIME) -> u64 {
        u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
    }

    /// Windows may take a few minutes before it starts the apps of its list.
    fn is_new(desktop: Duration) -> bool {
        desktop < Duration::from_secs(300)
    }

    /// EasyKey started with Windows, which begins with the first keyboard of
    /// its list. The desktop is no app, so nothing else would choose EasyKey
    /// before the person opens one, and the taskbar would say ENG until then.
    /// `mode` says if the mode is English, and nothing where EasyKey does not
    /// choose itself. Does nothing where the desktop has been there for long.
    pub fn started_with_windows(ipc: &Rc<ShellIpc>, mode: impl Fn() -> Option<bool> + 'static) {
        use easykey_install::win::user::selected_keyboard;
        // After an update or a rest EasyKey starts in the tray too, and what
        // changes then is the choice of the person.
        if !desktop_age().is_none_or(is_new) {
            return;
        }
        KEEPER.with_borrow_mut(|keeper| keeper.set_starting(true));
        let mode = Rc::new(mode);
        // The text services of Windows may start after EasyKey.
        for seconds in [0, 2, 5, 10, 20, START] {
            let (ipc, mode) = (ipc.clone(), mode.clone());
            slint::Timer::single_shot(Duration::from_secs(seconds), move || {
                let no_app = KEEPER.with_borrow(Keeper::has_seen_no_app);
                if let (true, Some(english)) = (no_app, mode()) {
                    if selected_keyboard() != Some(english) {
                        choose_easykey(&ipc, english);
                    }
                }
                if seconds == START {
                    KEEPER.with_borrow_mut(|keeper| keeper.set_starting(false));
                }
            });
        }
    }

    pub fn app_came_to_front(ipc: &Rc<ShellIpc>, english: bool) {
        if !STRAY_STAYS.get() {
            if let Err(error) = easykey_install::win::user::unload_stray_layout() {
                STRAY_STAYS.set(true);
                tracing::warn!(%error, "a layout that is not in the list of Windows");
            }
        }
        let choose = KEEPER.with_borrow_mut(|keeper| {
            keeper.came_to_front(thread_in_front(), english, |thread| {
                keyboard_of(thread, ipc)
            })
        });
        if choose {
            choose_easykey(ipc, english);
        }
        if OLD_LOGO.get() != [false; 2] {
            // By then the text service has said if it types here.
            let ipc = ipc.clone();
            slint::Timer::single_shot(CHOICE, move || show_logo_again(&ipc, [false; 2]));
        }
    }

    /// The text service began or stopped to type in the app in front. That
    /// may be the person choosing another keyboard, or a click. `went_to` is
    /// told when they went from VIE to ENG in Windows, or back.
    /// `mode` is that of [`started_with_windows`].
    pub fn text_service_moved(
        ipc: &Rc<ShellIpc>,
        mode: impl Fn() -> Option<bool> + 'static,
        went_to: impl Fn(/* english */ bool) + 'static,
    ) {
        let ipc = ipc.clone();
        slint::Timer::single_shot(SETTLE, move || {
            // Windows takes the keyboards down when it ends. The mode is kept
            // for the next start.
            if unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0 {
                return;
            }
            let ours = OURS_UNTIL.get().is_some_and(|until| Instant::now() < until);
            match look(&ipc) {
                Some(english) if !ours => went_to(english),
                _ => {}
            }
            if let Some(english) = mode() {
                if !ours && KEEPER.with_borrow(|keeper| keeper.lost_at_start(english)) {
                    choose_easykey(&ipc, english);
                }
            }
        });
    }

    /// See which keyboard is in use. The language, if it became another one
    /// while EasyKey stayed.
    fn look(ipc: &ShellIpc) -> Option<bool> {
        let thread = thread_in_front();
        let keyboard = keyboard_of(thread, ipc)?;
        KEEPER
            .with_borrow_mut(|keeper| keeper.uses(thread, keyboard))
            .then(|| keyboard.language.is_english())
    }

    /// The logo of the keyboard under VIE, under ENG or both is another one.
    /// The taskbar reads it again when the keyboard changes, so the one in use
    /// goes to the other language and back. The other one needs nothing.
    /// Where it cannot be told which one is in use, as while Windows starts,
    /// this waits for the next app.
    pub fn show_logo_again(ipc: &ShellIpc, changed: [bool; 2]) {
        use easykey_install::win::user::{leave_keyboard_for_a_moment, select_keyboard};
        let mut old = OLD_LOGO.get();
        old[0] |= changed[0];
        old[1] |= changed[1];
        OLD_LOGO.set(old);
        if old == [false; 2] {
            return;
        }
        let Some(english) = easykey_in_use(ipc) else {
            return;
        };
        if !old[usize::from(english)] || !leave_keyboard_for_a_moment(english) {
            return;
        }
        // Both change now, so both are read.
        OLD_LOGO.set([false; 2]);
        ours_for(LOGO);
        slint::Timer::single_shot(Duration::from_millis(50), move || {
            if let Err(error) = select_keyboard(english) {
                tracing::warn!(%error, "the keyboard did not come back");
            }
        });
    }

    /// The EasyKey in use: under English, under Vietnamese, or none. The app
    /// in front knows best. What Windows says holds for the thread that asks,
    /// and after a start this one may still have the first keyboard.
    fn easykey_in_use(ipc: &ShellIpc) -> Option<bool> {
        match keyboard_of(thread_in_front(), ipc) {
            Some(keyboard) if keyboard.is_easykey() => Some(keyboard.language.is_english()),
            Some(keyboard) if keyboard.chosen == Some(false) => None,
            _ => easykey_install::win::user::selected_keyboard(),
        }
    }

    pub fn switched(ipc: &Rc<ShellIpc>, english: bool) {
        let choose = keyboard_of(thread_in_front(), ipc).is_some_and(|keyboard| {
            KEEPER.with_borrow_mut(|keeper| keeper.switched(keyboard, english))
        });
        if choose {
            choose_easykey(ipc, english);
        }
    }

    /// ENG for the English mode, where Windows has it, else VIE.
    fn choose_easykey(ipc: &Rc<ShellIpc>, english: bool) {
        use easykey_install::win::user::{layout_behind, select_keyboard};
        ours_for(CHOICE);
        let wanted = english;
        let english = wanted && select_keyboard(true).is_ok();
        if !english {
            // Without EasyKey under ENG it stays under VIE.
            let stays =
                wanted && keyboard_of(thread_in_front(), ipc).is_some_and(Keyboard::is_easykey);
            let chosen = if stays {
                Ok(())
            } else {
                select_keyboard(false)
            };
            if let Err(error) = chosen {
                // Not installed, or taken out of the list in Windows settings.
                tracing::info!(%error, "EasyKey is not among the keyboards of Windows");
                return;
            }
        }
        // An app that was open already may keep the keyboard it had.
        let window = unsafe { GetForegroundWindow() } as usize;
        let ipc = ipc.clone();
        slint::Timer::single_shot(SETTLE, move || {
            let front = unsafe { GetForegroundWindow() };
            let there = |now: Language| {
                if english {
                    now.is_english()
                } else {
                    now.is_vietnamese()
                }
            };
            if front as usize == window
                && language_of(thread_in_front()).is_some_and(|now| !there(now))
            {
                // Not the Vietnamese layout of Windows, whose number row types
                // ă â ê.
                if let Some(layout) = layout_behind(english) {
                    unsafe { PostMessageW(front, WM_INPUTLANGCHANGEREQUEST, 0, layout as isize) };
                }
            }
            slint::Timer::single_shot(SETTLE, move || {
                look(&ipc);
            });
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
        assert!(keeper.came_to_front(1, false, |_| Some(EN)));
        keeper.uses(1, VI);
        // Another app that was open before still has the old keyboard.
        assert!(keeper.came_to_front(2, false, |t| Some(if t == 1 { VI } else { EN })));
        keeper.uses(2, VI);
        // Win+Space.
        keeper.uses(2, EN);
        assert!(!keeper.came_to_front(3, false, |_| Some(EN)));
        assert!(!keeper.came_to_front(1, false, |_| Some(EN)));
        // Back to EasyKey, by hand...
        keeper.uses(1, VI);
        assert!(keeper.came_to_front(4, false, |t| Some(if t == 1 { VI } else { EN })));
    }

    #[test]
    fn what_windows_does_while_it_starts_is_no_choice() {
        let mut keeper = Keeper::default();
        keeper.set_starting(true);
        assert!(keeper.has_seen_no_app());
        // The desktop.
        keeper.uses(9, VI);
        assert!(keeper.has_seen_no_app());
        assert!(!keeper.came_to_front(1, false, |_| Some(VI)));
        assert!(!keeper.has_seen_no_app());
        keeper.uses(1, EN);
        assert!(keeper.came_to_front(2, false, |_| Some(EN)));
        // EasyKey under ENG, where the mode is Vietnamese: the mode stays, and
        // the keyboard follows it.
        const ENG: Keyboard = keyboard(0x0409, Some(true));
        keeper.uses(2, VI);
        assert!(!keeper.lost_at_start(false));
        assert!(!keeper.uses(2, ENG));
        assert!(keeper.lost_at_start(false));
        assert!(!keeper.lost_at_start(true));
        keeper.set_starting(false);
        assert!(!keeper.lost_at_start(false));
        keeper.uses(2, VI);
        keeper.uses(2, EN);
        assert!(!keeper.came_to_front(3, false, |_| Some(EN)));
    }

    #[test]
    fn a_choice_made_outside_a_text_is_seen_when_the_next_app_comes() {
        let mut keeper = Keeper::default();
        keeper.came_to_front(1, false, |_| Some(VI));
        assert!(!keeper.came_to_front(2, false, |_| Some(EN)));
        // The switch keys bring EasyKey back.
        assert!(keeper.switched(EN, false));
        assert!(keeper.came_to_front(3, false, |_| Some(EN)));
    }

    #[test]
    fn languages_with_a_keyboard_of_their_own_keep_it() {
        let mut keeper = Keeper::default();
        assert!(!keeper.came_to_front(1, false, |_| Some(JA)));
        assert!(!keeper.switched(JA, false));
        assert!(!keeper.came_to_front(2, false, |t| (t == 1).then_some(EN)));
    }

    #[test]
    fn a_vietnamese_keyboard_of_windows_gives_way_unless_chosen_by_hand() {
        let mut keeper = Keeper::default();
        assert!(keeper.came_to_front(1, false, |_| Some(TELEX)));
        keeper.uses(1, VI);
        assert!(!keeper.came_to_front(1, false, |_| Some(VI)));
        keeper.uses(1, TELEX_NOW);
        assert!(!keeper.came_to_front(2, false, |t| Some(if t == 1 { TELEX_NOW } else { TELEX })));
        keeper.uses(2, TELEX);
        assert!(!keeper.came_to_front(3, false, |_| Some(TELEX)));
        assert!(keeper.switched(TELEX, false));
    }

    #[test]
    fn easykey_for_english_is_easykey_too() {
        const EASYKEY: Keyboard = keyboard(0x0409, Some(true));
        const US: Keyboard = keyboard(0x0409, Some(false));
        let mut keeper = Keeper::default();
        assert!(keeper.came_to_front(1, false, |_| Some(EN)));
        assert!(!keeper.uses(1, EASYKEY));
        // Which of the two goes with the mode.
        assert!(keeper.came_to_front(1, false, |_| Some(EASYKEY)));
        assert!(!keeper.came_to_front(1, true, |_| Some(EASYKEY)));
        assert!(keeper.switched(VI, true));
        assert!(!keeper.switched(VI, false));
        // From one to the other in Windows.
        assert!(keeper.uses(1, VI));
        assert!(!keeper.uses(1, VI));
        assert!(keeper.uses(1, EASYKEY));
        // The app closes.
        assert!(keeper.came_to_front(2, false, |t| Some(if t == 1 { US } else { EN })));
        // The US keyboard, by hand.
        keeper.uses(2, EASYKEY);
        assert!(!keeper.uses(2, US));
        assert!(!keeper.came_to_front(3, false, |t| Some(if t == 2 { US } else { EN })));
        // English needs no EasyKey, Vietnamese does.
        assert!(!keeper.switched(EN, true));
        assert!(keeper.switched(EN, false));
    }

    #[test]
    fn the_mode_goes_with_the_us_keyboard_too() {
        const US: Keyboard = keyboard(0x0409, Some(false));
        let mut keeper = Keeper::default();
        keeper.came_to_front(1, false, |_| Some(VI));
        assert!(keeper.uses(1, US));
        assert!(!keeper.uses(1, US));
        assert!(keeper.uses(1, VI));
        // Not with another Vietnamese keyboard, nor in another app.
        assert!(!keeper.uses(1, TELEX_NOW));
        assert!(!keeper.uses(1, US));
        assert!(!keeper.uses(2, VI));
    }

    #[test]
    fn closing_an_app_is_not_a_choice() {
        let mut keeper = Keeper::default();
        keeper.came_to_front(1, false, |_| Some(VI));
        assert!(keeper.came_to_front(2, false, |t| Some(if t == 1 { TELEX_NOW } else { EN })));
    }
}
