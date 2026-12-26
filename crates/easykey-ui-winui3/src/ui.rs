use crate::canvas::{Canvas, Paint, Renderer};
use cino_ui::draw::material::{Kind, Part};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows_reactor::*;
mod components;

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    #[default]
    Home,
    Tray,
    Settings,
    Appearance,
    Shortcuts,
    Apps,
    System,
    Advanced,
    About,
    Words,
    ShortcutList,
    GameList,
    OffList,
    WordList,
    LearnedList,
    ConfirmReset,
    ConfirmLegacy,
    ConfirmShortcutFile,
    Convert,
    HotkeySwitch,
    HotkeyConvert,
    Welcome,
}
impl Page {
    // Native window slots; settings pages are all one window.
    pub fn slot(self) -> usize {
        match self {
            Self::Tray => 1,
            Self::Convert => 2,
            Self::HotkeySwitch => 3,
            Self::HotkeyConvert => 4,
            Self::Welcome => 5,
            _ => 0,
        }
    }
    fn is_list(self) -> bool {
        matches!(
            self,
            Self::ShortcutList
                | Self::GameList
                | Self::OffList
                | Self::WordList
                | Self::LearnedList
        )
    }
    fn takes_input(self) -> bool {
        self.is_list() || matches!(self, Self::Convert | Self::Welcome)
    }
    fn parent(self) -> Self {
        match self {
            Self::Settings | Self::Shortcuts => Self::Home,
            Self::Apps
            | Self::System
            | Self::Advanced
            | Self::About
            | Self::Words
            | Self::Appearance => Self::Settings,
            Self::ShortcutList | Self::ConfirmShortcutFile => Self::Shortcuts,
            Self::GameList | Self::OffList => Self::Apps,
            Self::WordList | Self::LearnedList => Self::Words,
            Self::ConfirmReset | Self::ConfirmLegacy => Self::System,
            _ => Self::Home,
        }
    }
}
#[derive(Default, Clone, PartialEq, Debug)]
pub struct State {
    pub page: Page,
    pub mode: i32,
    pub input_method: i32,
    pub encoding: i32,
    pub material: i32,
    pub color_mode: i32,
    pub language: i32,
    pub english: bool,
    pub dark: bool,
    pub season: bool,
    pub reduced_motion: bool,
    pub opaque: bool,
    pub text_scale: f32,
    pub contrast: Option<[[u8; 3]; 4]>,
    pub two_modes: bool,
    pub enabled: bool,
    pub switch_keys: String,
    pub convert_keys: String,
    pub note: String,
    pub version: String,
    pub version_size: String,
    pub version_notes: Vec<String>,
    pub shortcut_count: String,
    pub pairs: Vec<(String, String)>,
    pub flags: HashMap<&'static str, bool>,
    pub values: HashMap<&'static str, String>,
    pub lists: HashMap<&'static str, Vec<String>>,
    pub app_use: i32,
    pub season_kind: i32,
}
impl State {
    fn flag(&self, key: &str) -> bool {
        if key == "shortcuts_enabled" {
            return self.enabled;
        }
        if key == "only_two_modes" {
            return self.two_modes;
        }
        self.flags.get(key).copied().unwrap_or(matches!(
            key,
            "correct_previous"
                | "smart_typing"
                | "esc_restore"
                | "per_app_mode"
                | "switch_notice"
                | "start_with_windows"
                | "choose_keyboard"
                | "tray_icon"
                | "warn_other_ime"
                | "auto_update"
        ))
    }
    fn value(&self, key: &str) -> &str {
        self.values.get(key).map(String::as_str).unwrap_or("")
    }
    fn list(&self, key: &str) -> &[String] {
        self.lists.get(key).map(Vec::as_slice).unwrap_or(&[])
    }
}
#[derive(Clone, Debug)]
pub enum Action {
    Int(&'static str, i32),
    Bool(&'static str, bool),
    Add(String, String),
    Edit(String, String, String),
    Remove(String),
    SwitchKeys,
    Convert,
    Open,
    Mode(i32),
    UpdateNow,
    UpdateLater,
    Dismiss,
    Command(&'static str),
    UseHere(i32),
    AppAdd(String, bool),
    AppRemove(String, bool),
    WordAdd(String, i32),
    WordRemove(String),
    LearnedRemove(String),
    ShortcutFileAnswer(bool),
    LegacyImport(bool),
    OpenPage(Page),
    ConvertText {
        source: String,
        from: i32,
        to: i32,
        letter_case: i32,
        strip: bool,
        revision: u64,
    },
    ClipboardPaste,
    ClipboardCopy(String),
    HotkeySave(bool, String),
    OnboardingFinish(bool, bool, i32, i32),
}
#[derive(Clone)]
enum Msg {
    Page(Page),
    Back,
    ConfirmFocus(bool),
    SetWordKind(i32),
    ConvertChoice(u8, i32),
    Conversion(String, i32, u64),
    Paste(String),
    Copied(bool),
    HotkeyResult(Option<String>),
    CaptureKey(KeyEventInfo),
    CaptureRelease(KeyEventInfo),
    SubmitHotkey,
    ConvertSwap,

    Choice(Option<&'static str>),
    Minimize,
    Drag,
    Hide,
    Event(Action),
    Field(usize, String),
    FieldFocus(usize, bool),
    SubmitList,
    SubmitFirst,
    ListInteraction(ListInteraction, String, bool),
    ListFocusOnly,
    Select(String, String),
    Sync(State),
    Cpu(Vec<u8>, bool),
    BaseCpu(Vec<u8>, bool),
    BaseReady,
    ScrollMetrics(ScrollViewMetrics),
    ScrollPress(f64),
    ScrollMove(f64),
    ScrollEnd,
    ScrollHover(bool),
    GpuReady,
    Mounted,
    Window,
    Preferences(bool, bool, Option<[[u8; 3]; 4]>, f32),
    Scale(f32),
    Pulse([i32; 4], Box<Msg>),
    Press([i32; 4], (f32, f32)),
    Release([i32; 4], Option<Box<Msg>>),
    CancelPress,
    Tick,
    Another(State),
    Activate,
    Close,
}
#[derive(Clone)]
pub struct Handle(ComponentCompletion<Msg>);
impl Handle {
    pub fn preferences(
        &self,
        reduced: bool,
        opaque: bool,
        contrast: Option<[[u8; 3]; 4]>,
        text_scale: f32,
    ) {
        let _ = self
            .0
            .clone()
            .complete(Msg::Preferences(reduced, opaque, contrast, text_scale));
    }
    pub fn sync(&self, state: State) -> bool {
        self.0.clone().complete(Msg::Sync(state))
    }
    pub fn another(&self, s: State) -> bool {
        self.0.clone().complete(Msg::Another(s))
    }
    pub fn activate(&self) -> bool {
        self.0.clone().complete(Msg::Activate)
    }
    pub fn conversion(&self, result: String, found: i32, revision: u64) -> bool {
        self.0
            .clone()
            .complete(Msg::Conversion(result, found, revision))
    }
    pub fn copied(&self, ok: bool) -> bool {
        self.0.clone().complete(Msg::Copied(ok))
    }
    pub fn paste(&self, text: String) -> bool {
        self.0.clone().complete(Msg::Paste(text))
    }
    pub fn hotkey_result(&self, error: Option<String>) -> bool {
        self.0.clone().complete(Msg::HotkeyResult(error))
    }
    pub fn navigate(&self, page: Page) -> bool {
        self.0.clone().complete(Msg::Page(page))
    }
    pub fn hide(&self) -> bool {
        self.0.clone().complete(Msg::Hide)
    }
    pub fn close(&self) -> bool {
        self.0.clone().complete(Msg::Close)
    }
}
struct Port {
    state: State,
    emit: Rc<dyn Fn(Action)>,
    ready: Rc<dyn Fn(Handle, Page, *mut std::ffi::c_void)>,
    cpu: bool,
}
#[derive(Clone)]
struct Input(Rc<Port>);
impl PartialEq for Input {
    fn eq(&self, b: &Self) -> bool {
        Rc::ptr_eq(&self.0, &b.0)
    }
}

pub fn run(
    state: State,
    cpu: bool,
    emit: impl Fn(Action) + 'static,
    ready: impl Fn(Handle, Page, *mut std::ffi::c_void) + 'static,
) -> windows_core::Result<()> {
    let (w, h) = size(state.page);
    let port = Port {
        state,
        emit: Rc::new(emit),
        ready: Rc::new(ready),
        cpu,
    };
    App::run_component_with_policy::<Settings>(
        Input(Rc::new(port)),
        WindowPolicy::new()
            .client_size(w as f64, h as f64)
            .title("EasyKey"),
    )
}
fn size(page: Page) -> (u32, u32) {
    match page {
        Page::Tray => (368, 364),
        Page::Convert => (860, 520),
        Page::HotkeySwitch | Page::HotkeyConvert => (420, 274),
        Page::Welcome => (640, 578),
        _ => (440, 528),
    }
}
#[derive(Clone, Copy)]
enum ListInteraction {
    Hover,
    Focus,
    Trash,
}
#[derive(Default)]
struct ListFeedback {
    hover: Option<String>,
    focus: Option<String>,
    trash: Option<String>,
}
impl ListFeedback {
    fn change(&mut self, kind: ListInteraction, id: String, active: bool) {
        let slot = match kind {
            ListInteraction::Hover => &mut self.hover,
            ListInteraction::Focus => &mut self.focus,
            ListInteraction::Trash => &mut self.trash,
        };
        if active {
            *slot = Some(id);
        } else if slot.as_deref() == Some(id.as_str()) {
            *slot = None;
        }
    }
}
#[derive(Default)]
struct ButtonRefs {
    buttons: HashMap<(Page, [i32; 4]), ElementRef<Button>>,
    toggles: HashMap<(Page, [i32; 4]), ElementRef<ToggleButton>>,
    fields: HashMap<(Page, usize), ElementRef<TextBox>>,
    confirm: [ElementRef<Button>; 2],
}
struct Settings {
    state: State,
    confirm_first: bool,
    confirm_focus_generation: u64,
    panel: ElementRef<SwapChainPanel>,
    base_panel: ElementRef<SwapChainPanel>,
    base_renderer: Rc<RefCell<Option<Renderer>>>,
    base_cache: Rc<RefCell<Option<Canvas>>>,
    base_cpu: Option<EncodedImage>,
    base_pending: bool,
    base_failed: bool,
    scroll: ElementRef<ScrollView>,
    scroll_metrics: ScrollViewMetrics,
    scroll_drag: Option<(f64, f64)>,
    scroll_hover: bool,
    mode_slide: Option<(i32, std::time::Instant)>,
    refs: RefCell<ButtonRefs>,
    renderer: Rc<RefCell<Option<Renderer>>>,
    pending_cpu: Rc<RefCell<Option<Canvas>>>,
    fields: [String; 3],
    focused_field: Option<usize>,
    list_feedback: ListFeedback,
    wanted_field: Option<usize>,
    focus_generation: u64,
    editing: Option<String>,
    cpu: Option<EncodedImage>,
    scale: f32,
    revision: u64,
    pulse: Option<([i32; 4], (f32, f32), std::time::Instant)>,
    pressed: Option<[i32; 4]>,
    pending_gpu: bool,
    gpu_failed: bool,
    render_tick: u64,
    choice: Option<&'static str>,
    word_kind: i32,
    convert: components::convert_window::ConvertModel,
    hotkey: components::hotkey_window::HotkeyModel,
}

impl Component for Settings {
    type Input = Input;
    type Message = Msg;
    fn create(input: &Input, cx: &ComponentContext<Self>) -> Self {
        let _ = cx.sender().send(Msg::Mounted);
        Self {
            state: input.0.state.clone(),
            confirm_first: input.0.state.page == Page::ConfirmLegacy,
            confirm_focus_generation: 0,
            panel: ElementRef::new(),
            base_panel: ElementRef::new(),
            base_renderer: Default::default(),
            base_cache: Default::default(),
            base_cpu: None,
            base_pending: false,
            base_failed: false,
            scroll: ElementRef::new(),
            scroll_metrics: Default::default(),
            scroll_drag: None,
            scroll_hover: false,
            mode_slide: None,
            refs: Default::default(),
            renderer: Default::default(),
            pending_cpu: Default::default(),
            fields: Default::default(),
            focused_field: None,
            list_feedback: Default::default(),
            wanted_field: input.0.state.page.takes_input().then_some(0),
            focus_generation: 0,
            editing: None,
            cpu: None,
            scale: 1.,
            revision: 0,
            pulse: None,
            pressed: None,
            pending_gpu: false,
            gpu_failed: false,
            render_tick: 0,
            choice: None,
            word_kind: 0,
            convert: Default::default(),
            hotkey: components::hotkey_window::HotkeyModel::new(
                if input.0.state.page == Page::HotkeyConvert {
                    &input.0.state.convert_keys
                } else {
                    &input.0.state.switch_keys
                },
            ),
        }
    }
    fn update(&mut self, msg: Msg, cx: &ComponentContext<Self>) {
        match msg {
            Msg::Mounted | Msg::Activate => {
                if self.state.page.takes_input() {
                    self.want_focus(0);
                }
                if matches!(self.state.page, Page::HotkeySwitch | Page::HotkeyConvert) {
                    self.hotkey = components::hotkey_window::HotkeyModel::new(
                        if self.state.page == Page::HotkeyConvert {
                            &self.state.convert_keys
                        } else {
                            &self.state.switch_keys
                        },
                    );
                }
                let page = self.state.page;
                let ready = cx.input().0.ready.clone();
                let handle = Handle(cx.completion());
                let _ = cx.run_window(move |hwnd| {
                    components::title_bar::prepare(hwnd.as_raw());
                    ready(handle, page, hwnd.as_raw());
                    Msg::Window
                });
            }
            Msg::Window => {}
            Msg::Preferences(reduced, opaque, contrast, text_scale) => {
                self.state.reduced_motion = reduced;
                self.state.opaque = opaque;
                self.state.contrast = contrast;
                self.state.text_scale = text_scale;
                self.revision += 1;
                if reduced || contrast.is_some() {
                    self.pulse = None;
                }
            }
            Msg::Scale(v) => self.scale = v.clamp(0.5, 4.),
            Msg::Pulse(rect, action) => {
                self.update(*action, cx);
                if !cx.input().0.cpu
                    && !self.gpu_failed
                    && !self.pending_gpu
                    && !self.state.reduced_motion
                    && self.state.contrast.is_none()
                {
                    self.pulse = Some((
                        rect,
                        (rect[2] as f32 / 2., rect[3] as f32 / 2.),
                        std::time::Instant::now(),
                    ));
                    self.update(Msg::Tick, cx);
                }
            }
            Msg::Press(rect, touch) => {
                self.pressed = Some(rect);
                if !cx.input().0.cpu
                    && !self.gpu_failed
                    && !self.pending_gpu
                    && !self.state.reduced_motion
                    && self.state.contrast.is_none()
                {
                    self.pulse = Some((rect, touch, std::time::Instant::now()));
                }
            }
            Msg::Release(rect, action) => {
                if self.pressed.take() == Some(rect) {
                    if let Some(action) = action {
                        self.update(*action, cx);
                    }
                }
            }
            Msg::CancelPress => {
                self.pressed = None;
            }
            Msg::Tick => {
                if self
                    .mode_slide
                    .is_some_and(|(_, start)| start.elapsed().as_millis() >= 260)
                {
                    self.mode_slide = None;
                }
                if self.pending_gpu || self.base_pending {
                    self.render_tick = self.render_tick.wrapping_add(1);
                }
                if let Some((_, _, start)) = self.pulse {
                    let times =
                        crate::theme::theme(Kind::from_index(self.state.material), self.state.dark)
                            .times;
                    if self.state.reduced_motion || start.elapsed().as_millis() >= times[3] as u128
                    {
                        self.pulse = None;
                    }
                }
            }
            Msg::Another(state) => {
                let (w, h) = size(state.page);
                let port = &cx.input().0;
                let input = Input(Rc::new(Port {
                    state,
                    emit: port.emit.clone(),
                    ready: port.ready.clone(),
                    cpu: port.cpu,
                }));
                let _ = cx.open_window_with_policy::<Self>(
                    input,
                    WindowPolicy::new()
                        .client_size(w as f64, h as f64)
                        .title("EasyKey"),
                );
            }
            Msg::Page(p) => {
                self.scroll_metrics = Default::default();
                let _ = self.scroll.request_scroll_to(0., 0., false, |_| {});
                self.state.page = p;
                self.confirm_first = p == Page::ConfirmLegacy;
                self.confirm_focus_generation = self.confirm_focus_generation.wrapping_add(1);
                self.fields[2].clear();
                self.focused_field = None;
                self.list_feedback = Default::default();
                self.wanted_field = None;
                if p.takes_input() {
                    self.want_focus(0);
                }
                self.choice = None;
                self.reset();
                if p == Page::Words || p == Page::WordList || p == Page::LearnedList {
                    (cx.input().0.emit)(Action::Command("reload_words"));
                }
                if p == Page::ConfirmLegacy && !self.state.flag("legacy_imported") {
                    (cx.input().0.emit)(Action::Command("preview_legacy"));
                }
                if p == Page::ShortcutList {
                    (cx.input().0.emit)(Action::Command("open_shortcut_list"));
                }
                if p == Page::GameList {
                    (cx.input().0.emit)(Action::Command("open_game_list"));
                }
            }
            Msg::ConfirmFocus(first) => {
                self.confirm_first = first;
            }
            Msg::Back => {
                if self.state.page == Page::ConfirmShortcutFile {
                    (cx.input().0.emit)(Action::Command("dismiss_shortcut_file"));
                }
                if self.choice.is_some() {
                    self.choice = None;
                } else if self.state.page.slot() != 0 || self.state.page == Page::Home {
                    self.update(Msg::Hide, cx);
                } else {
                    self.update(Msg::Page(self.state.page.parent()), cx);
                }
            }
            Msg::SetWordKind(i) => self.word_kind = i,
            Msg::ConvertChoice(which, i) => {
                match which {
                    0 => self.convert.from = i,
                    1 => self.convert.to = i,
                    2 => self.convert.letter_case = i,
                    _ => self.convert.strip = i != 0,
                };
                self.request_conversion(cx);
            }
            Msg::ConvertSwap => {
                self.convert.swap();
                self.request_conversion(cx);
            }
            Msg::Copied(ok) => self.convert.copied = ok,
            Msg::Conversion(result, found, revision) => {
                if self.convert.revision == revision {
                    if self.convert.result != result {
                        self.convert.copied = false;
                    }
                    self.convert.result = result;
                    self.convert.found = found;
                }
            }
            Msg::Paste(text) => {
                self.convert.source = text;
                self.request_conversion(cx);
            }
            Msg::CaptureKey(e) => self.hotkey.press(e),
            Msg::CaptureRelease(e) => self.hotkey.release(e),
            Msg::SubmitHotkey => {
                (cx.input().0.emit)(Action::HotkeySave(
                    self.state.page == Page::HotkeyConvert,
                    self.hotkey.text.clone(),
                ));
            }
            Msg::HotkeyResult(error) => {
                if let Some(error) = error {
                    self.hotkey.error = error;
                } else {
                    self.update(Msg::Hide, cx);
                }
            }

            Msg::Choice(c) => self.choice = c,
            Msg::Drag => {
                let _ = cx.run_window(move |hwnd| {
                    use windows::Win32::{
                        Foundation::{HWND, LPARAM, WPARAM},
                        UI::{
                            Input::KeyboardAndMouse::ReleaseCapture,
                            WindowsAndMessaging::{SendMessageW, HTCAPTION, WM_NCLBUTTONDOWN},
                        },
                    };
                    unsafe {
                        let _ = ReleaseCapture();
                        let _ = SendMessageW(
                            HWND(hwnd.as_raw()),
                            WM_NCLBUTTONDOWN,
                            Some(WPARAM(HTCAPTION as usize)),
                            Some(LPARAM(0)),
                        );
                    }
                    Msg::Window
                });
            }
            Msg::Minimize | Msg::Hide => {
                if matches!(msg, Msg::Hide) {
                    if self.state.page == Page::Convert {
                        let revision = self.convert.revision.wrapping_add(1);
                        self.convert = Default::default();
                        self.convert.revision = revision;
                    }
                    if matches!(self.state.page, Page::HotkeySwitch | Page::HotkeyConvert) {
                        self.hotkey = components::hotkey_window::HotkeyModel::new(
                            if self.state.page == Page::HotkeyConvert {
                                &self.state.convert_keys
                            } else {
                                &self.state.switch_keys
                            },
                        );
                    }
                }
                let minimize = matches!(msg, Msg::Minimize);
                let _ = cx.run_window(move |hwnd| {
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                            windows::Win32::Foundation::HWND(hwnd.as_raw()),
                            if minimize {
                                windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE
                            } else {
                                windows::Win32::UI::WindowsAndMessaging::SW_HIDE
                            },
                        );
                    }
                    Msg::Window
                });
            }
            Msg::Sync(mut s) => {
                if self.state.page == Page::Welcome {
                    s.language = self.state.language;
                    s.english = self.state.english;
                    s.input_method = self.state.input_method;
                }

                s.page = self.state.page;
                if !s.value("shortcut_file_question").is_empty() && s.page.slot() == 0 {
                    s.page = Page::ConfirmShortcutFile;
                    if self.state.page != s.page {
                        self.confirm_first = false;
                        self.confirm_focus_generation =
                            self.confirm_focus_generation.wrapping_add(1);
                    }
                }

                if s.reduced_motion || s.contrast.is_some() {
                    self.pulse = None;
                }
                if s.mode != self.state.mode
                    && !s.reduced_motion
                    && s.contrast.is_none()
                    && !cx.input().0.cpu
                    && !self.gpu_failed
                    && !self.pending_gpu
                {
                    self.mode_slide = Some((self.state.mode, std::time::Instant::now()));
                }
                if self.state.pairs != s.pairs || self.state.lists != s.lists {
                    self.reset();
                }
                self.state = s;
                self.revision += 1;
            }

            Msg::Close => {
                let _ = cx.close_window();
            }
            Msg::Cpu(data, pending) => {
                self.cpu = Some(EncodedImage::new(data));
                self.pending_gpu = pending;
                self.pulse = None;
                self.mode_slide = None;
                if !pending && !cx.input().0.cpu {
                    self.gpu_failed = true;
                }
            }
            Msg::BaseCpu(data, pending) => {
                self.base_cpu = Some(EncodedImage::new(data));
                self.base_pending = pending;
                if !pending && !cx.input().0.cpu {
                    self.base_failed = true;
                }
            }
            Msg::BaseReady => {
                self.base_pending = false;
                self.base_cpu = None;
            }
            Msg::ScrollMetrics(metrics) => self.scroll_metrics = metrics,
            Msg::ScrollHover(v) => self.scroll_hover = v,
            Msg::ScrollPress(y) => {
                self.scroll_drag = Some((y, self.scroll_metrics.vertical_offset))
            }
            Msg::ScrollMove(y) => {
                if let Some((start, offset)) = self.scroll_drag {
                    let m = self.scroll_metrics;
                    let range = (m.extent_height - m.viewport_height).max(0.);
                    let track = (m.viewport_height - 12.).max(0.);
                    let thumb = (track * m.viewport_height / m.extent_height.max(1.))
                        .max(32.)
                        .min(track);
                    if range > 0. && track > thumb {
                        let dest =
                            (offset + (y - start) * range / (track - thumb)).clamp(0., range);
                        let _ = self.scroll.request_scroll_to(0., dest, false, |_| {});
                    }
                }
            }
            Msg::ScrollEnd => self.scroll_drag = None,
            Msg::GpuReady => {
                self.pending_gpu = false;
                self.cpu = None;
            }
            Msg::Select(t, f) => {
                self.editing = Some(t.clone());
                self.fields[0] = t;
                self.fields[1] = f;
                self.want_focus(1);
            }
            Msg::FieldFocus(i, active) => {
                if active {
                    self.focused_field = Some(i);
                } else if self.focused_field == Some(i) {
                    self.focused_field = None;
                }
            }
            Msg::ListFocusOnly => {}
            Msg::ListInteraction(kind, row, active) => self.list_feedback.change(kind, row, active),
            Msg::SubmitFirst => {
                if self.state.page == Page::ShortcutList && self.fields[1].is_empty() {
                    self.want_focus(1);
                } else {
                    self.update(Msg::SubmitList, cx);
                }
            }
            Msg::SubmitList => {
                let a = self.fields[0].clone();
                let b = self.fields[1].clone();
                let action = match self.state.page {
                    Page::ShortcutList => {
                        if let Some(old) = self.editing.clone() {
                            Action::Edit(old, a, b)
                        } else {
                            Action::Add(a, b)
                        }
                    }
                    Page::GameList | Page::OffList => {
                        Action::AppAdd(a, self.state.page == Page::OffList)
                    }
                    Page::LearnedList => Action::WordAdd(a, 2),
                    Page::WordList => Action::WordAdd(a, self.word_kind),
                    _ => return,
                };
                (cx.input().0.emit)(action);
                self.want_focus(0);
            }
            Msg::Field(i, v) => {
                if self.state.page == Page::Convert && i == 0 {
                    self.convert.source = v;
                    self.request_conversion(cx);
                    return;
                }
                if matches!(self.state.page, Page::HotkeySwitch | Page::HotkeyConvert) {
                    self.hotkey.text = v;
                    self.hotkey.error.clear();
                    return;
                }
                if i == 2 {
                    self.revision += 1;
                    self.scroll_metrics = Default::default();
                    let _ = self.scroll.request_scroll_to(0., 0., false, |_| {});
                }
                self.fields[i] = v;
            }
            Msg::Event(a) => {
                if self.state.page == Page::Welcome {
                    match a {
                        Action::Int("input_method", i) => {
                            self.state.input_method = i;
                            self.choice = None;
                            return;
                        }
                        Action::Int("ui_language", i) => {
                            self.state.language = i;
                            self.state.english = i == 2;
                            self.choice = None;
                            return;
                        }
                        _ => {}
                    }
                }

                if matches!(
                    a,
                    Action::Int(
                        "input_method"
                            | "encoding"
                            | "encoding_here"
                            | "color_mode"
                            | "ui_language",
                        _
                    ) | Action::UseHere(_)
                ) {
                    self.choice = None;
                }
                if matches!(
                    a,
                    Action::Command("reset_settings") | Action::LegacyImport(_)
                ) {
                    self.state.page = Page::System;
                }
                if matches!(a, Action::ShortcutFileAnswer(_)) {
                    self.state.page = Page::Shortcuts;
                }
                if matches!(a, Action::OnboardingFinish(..)) {
                    self.update(Msg::Hide, cx);
                }

                (cx.input().0.emit)(a);
            }
        }
    }
    fn view(&self, input: &Input, cx: &mut ViewContext<Self>) -> View {
        let s = &self.state;
        let (base_width, mut base_height) = size(s.page);
        if s.page == Page::Tray {
            base_height = components::tray_panel::height(s, self.choice);
        }
        let native_height = f64::from(base_height)
            - if s.page == Page::Tray && !s.note.is_empty() {
                0.5
            } else {
                0.
            };
        let text_scale = s.text_scale.max(1.).min(2.25);
        let width = (base_width as f32 * text_scale).round() as u32;
        let content_height = base_height
            + if matches!(s.page, Page::Home | Page::Welcome) && self.choice.is_some() {
                116
            } else {
                0
            };
        let mut height = (content_height as f32 * text_scale).round() as u32;
        let tray = s.page == Page::Tray;
        let split = s.page.slot() == 0;
        // Only the main settings window and welcome can expose the desktop.
        // The tray uses transparent *outside edges*, never a see-through panel.
        let clear = (tray && s.contrast.is_none())
            || (!input.0.cpu && !self.gpu_failed && !self.base_failed && s.wants_glass());
        let pulse = self
            .pulse
            .filter(|_| !input.0.cpu && !self.gpu_failed && !self.pending_gpu)
            .map(|(rect, touch, start)| (rect, touch, start.elapsed().as_secs_f32() * 1000.));
        let mut layout = Layout {
            canvas: Canvas {
                scale: self.scale,
                text_scale,
                clear,
                tray,
                content_only: false,
                contrast: s.contrast,
                width,
                height,
                dark: s.dark,
                kind: Kind::from_index(s.material),
                layers: vec![],
                scene_opacity: 1.,
            },
            controls: vec![],
            fixed_controls: vec![],
            offset: 0,
            split,
            refs: &self.refs,
            focused_field: self.focused_field,
            list_feedback: &self.list_feedback,
            scroll: &self.scroll,
            scroll_metrics: self.scroll_metrics,
            scroll_hover: self.scroll_hover,
            scroll_drag: self.scroll_drag.is_some(),
            page: s.page,
            mode: s.mode,
            two_modes: s.two_modes,
            english: s.english,
            pulse,
            mode_slide: self.mode_slide.map(|(old, start)| {
                (
                    old,
                    1. - (1. - (start.elapsed().as_secs_f32() / 0.26).min(1.)).powi(3),
                )
            }),
            motion: !input.0.cpu
                && !self.gpu_failed
                && !self.pending_gpu
                && !s.reduced_motion
                && s.contrast.is_none(),
            cx,
        };
        self.content(&mut layout);
        // Scroll only when a source-derived card extends beyond the viewport.
        if s.page.slot() == 0 && s.page != Page::Home {
            let bottom = layout
                .canvas
                .layers
                .iter()
                .map(|(at, q)| at[1] + q.height)
                .fold(0f32, f32::max);
            if bottom > height as f32 - 2. && bottom > base_height as f32 * text_scale {
                height = height.max((bottom + 24. * text_scale).ceil() as u32);
                layout.canvas.height = height;
            }
        }
        let header = (layout.offset as f32 * text_scale).round() as u32;
        let mut base_canvas = if split {
            Some(layout.canvas.clone())
        } else {
            None
        };
        if let Some(base) = base_canvas.as_mut() {
            base.height = base_height;
            base.layers.retain(|(_, q)| q.part == Part::Scene);
            for (at, q) in &mut base.layers {
                at[1] = (base.height as f32 - q.height).max(0.);
            }
            layout.canvas.layers.retain(|(_, q)| q.part != Part::Scene);
            layout.canvas.content_only = true;
            // Keep the body at least as tall as the viewport, allowing the scroll controller
            // to clamp naturally when the card content fits.
            height = height.saturating_sub(header).max(1);
            layout.canvas.height = height;
            for (at, _) in &mut layout.canvas.layers {
                at[1] -= header as f32;
            }
        }
        let settled_canvas = layout.canvas.clone();
        if let Some(([x, y, _, _], touch, age)) = pulse {
            let [press, on, off, linger] = crate::theme::theme(layout.canvas.kind, s.dark).times;
            let progress = |ms: u64| {
                if ms == 0 {
                    1.
                } else {
                    (age / ms as f32).min(1.)
                }
            };
            for (at, q) in &mut layout.canvas.layers {
                if q.part == Part::Key
                    && *at
                        == [
                            (x as f32 * text_scale).round(),
                            (y as f32 * text_scale).round() - header as f32,
                        ]
                {
                    q.touch = (touch.0 * text_scale, touch.1 * text_scale);
                    q.press = 1. - progress(press);
                    q.glow = 1. - progress(linger);
                    if q.on == 1. {
                        q.on = progress(on);
                    } else {
                        q.press *= 1. - progress(off);
                    }
                }
            }
        }
        let modal = matches!(
            s.page,
            Page::ConfirmReset | Page::ConfirmLegacy | Page::ConfirmShortcutFile
        );
        if modal {
            let mut underlying = std::mem::take(&mut layout.controls);
            let previous_offset = layout.offset;
            layout.offset = 0;
            components::confirm_sheet::draw(s, &mut layout, self.confirm_first);
            layout.fixed_controls.append(&mut layout.controls);
            layout.controls.append(&mut underlying);
            layout.offset = previous_offset;
        }
        let Layout {
            canvas,
            mut controls,
            mut fixed_controls,
            cx,
            ..
        } = layout;
        let modal_ref = self.refs.borrow().confirm[usize::from(!self.confirm_first)].clone();
        cx.use_effect_guard(
            "confirm-focus",
            (s.page, self.confirm_focus_generation),
            move || {
                if modal {
                    let _ = modal_ref.request_focus();
                }
            },
        );
        let requested_focus = self
            .wanted_field
            .and_then(|i| self.refs.borrow().fields.get(&(s.page, i)).cloned());
        cx.use_effect_guard("field-focus", (s.page, self.focus_generation), move || {
            if let Some(field) = requested_focus {
                let _ = field.request_focus();
            }
        });
        let panel = self.panel.clone();
        let metrics = self.panel.clone();
        let notify = cx.sender();
        let animate = self.pending_gpu
            || self.base_pending
            || self.mode_slide.is_some()
            || (!input.0.cpu && !self.gpu_failed && self.pulse.is_some());
        let surface = self.panel.clone();
        let render_notify = notify.clone();
        cx.use_effect_guard("rendering", animate, move || {
            animate.then(|| {
                surface.observe_surface(move |event| {
                    if event == SwapChainPanelEvent::Rendering {
                        let _ = render_notify.send(Msg::Tick);
                    }
                })
            })
        });
        cx.use_effect_guard("dpi", (), move || {
            metrics.observe_surface_metrics(move |event| {
                if let SwapChainPanelEvent::Metrics { scale_x, .. } = event {
                    if scale_x.is_finite() && scale_x > 0. {
                        let _ = notify.send(Msg::Scale(scale_x));
                    }
                }
            })
        });
        let observation = self.scroll.clone();
        let scroll_sender = cx.sender();
        cx.use_effect_guard("scroll-observer", (split, s.page.is_list()), move || {
            split.then(|| {
                observation.observe_view(move |m| {
                    let _ = scroll_sender.send(Msg::ScrollMetrics(m));
                })
            })
        });
        let base_panel = self.base_panel.clone();
        let base_render = self.base_renderer.clone();
        let content_render = self.renderer.clone();
        let base_cache = self.base_cache.clone();
        let base_sender = cx.sender();
        let base_pending = self.base_pending;
        let base_cpu_only = input.0.cpu || self.base_failed || self.gpu_failed;
        cx.use_effect_guard(
            "fixed-ground",
            (
                base_canvas.clone(),
                if base_pending { self.render_tick } else { 0 },
                base_cpu_only,
            ),
            move || {
                let Some(canvas) = base_canvas else {
                    base_render.borrow_mut().take();
                    base_cache.borrow_mut().take();
                    return;
                };
                if !base_cpu_only {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let mut slot = base_render.borrow_mut();
                        if slot.is_none() {
                            let other = content_render.borrow();
                            *slot = Some(if let Some(renderer) = other.as_ref() {
                                renderer.fork()
                            } else {
                                Renderer::new()?
                            });
                            if other.is_none() {
                                drop(other);
                                *content_render.borrow_mut() = Some(slot.as_ref().unwrap().fork());
                            }
                        }
                        slot.as_mut().unwrap().paint(&canvas)
                    }));
                    match result {
                        Ok(Ok(Paint::Pending)) => {
                            if base_cache.borrow().as_ref() != Some(&canvas) {
                                let _ = base_panel.request_clear_swap_chain(|_| {});
                                *base_cache.borrow_mut() = Some(canvas.clone());
                                send_base_cpu(&base_sender, &canvas, true);
                            }
                            return;
                        }
                        Ok(Ok(Paint::Presented(None))) => {
                            base_cache.borrow_mut().take();
                            if base_pending {
                                let _ = base_sender.send(Msg::BaseReady);
                            }
                            return;
                        }
                        Ok(Ok(Paint::Presented(Some(frame)))) => {
                            base_cache.borrow_mut().take();
                            let send = base_sender.clone();
                            let fallback = canvas.clone();
                            let panel = base_panel.clone();
                            if base_panel.request_set_swap_chain(frame.attach(), move |r| {
                                if r.is_err() {
                                    let _ = panel.request_clear_swap_chain(|_| {});
                                    send_base_cpu(&send, &fallback, false);
                                } else if base_pending {
                                    let _ = send.send(Msg::BaseReady);
                                }
                            }) {
                                return;
                            }
                        }
                        Ok(Err(e)) => eprintln!("fixed ground: {e}"),
                        Err(_) => eprintln!("fixed ground unavailable"),
                    }
                }
                if base_pending || base_cache.borrow().as_ref() != Some(&canvas) {
                    let _ = base_panel.request_clear_swap_chain(|_| {});
                    *base_cache.borrow_mut() = Some(canvas.clone());
                    send_base_cpu(&base_sender, &canvas, false);
                }
            },
        );
        let renderer = self.renderer.clone();
        let pending_cpu = self.pending_cpu.clone();
        let sender = cx.sender();
        let cpu = input.0.cpu || self.gpu_failed;
        let pending = self.pending_gpu;
        cx.use_effect_guard(
            "background",
            (
                if cpu {
                    settled_canvas.clone()
                } else {
                    canvas.clone()
                },
                if cpu { 0 } else { self.render_tick },
                cpu,
            ),
            move || {
                if !cpu {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let mut slot = renderer.borrow_mut();
                        if slot.is_none() {
                            *slot = Some(Renderer::new()?);
                        }
                        slot.as_mut().unwrap().paint(&canvas)
                    }));
                    match result {
                        Ok(Ok(Paint::Pending)) => {
                            // The animation/pipeline observer polls readiness;
                            // only repaint CPU when the content really changes.
                            if pending_cpu.borrow().as_ref() != Some(&settled_canvas) {
                                if !pending {
                                    let _ = panel.request_clear_swap_chain(|_| {});
                                }
                                *pending_cpu.borrow_mut() = Some(settled_canvas.clone());
                                send_cpu(&sender, &settled_canvas, true);
                            }
                            return;
                        }
                        Ok(Ok(Paint::Presented(None))) => {
                            pending_cpu.borrow_mut().take();
                            if pending {
                                let _ = sender.send(Msg::GpuReady);
                            }
                            return;
                        }
                        Ok(Ok(Paint::Presented(Some(frame)))) => {
                            pending_cpu.borrow_mut().take();
                            let fallback = sender.clone();
                            let clear_panel = panel.clone();
                            let copy = settled_canvas.clone();
                            if panel.request_set_swap_chain(frame.attach(), move |r| {
                                if let Err(e) = r {
                                    eprintln!("panel {e:?}");
                                    let _ = clear_panel.request_clear_swap_chain(|_| {});
                                    send_cpu(&fallback, &copy, false);
                                } else if pending {
                                    let _ = fallback.send(Msg::GpuReady);
                                }
                            }) {
                                return;
                            }
                        }
                        Ok(Err(e)) => eprintln!("DX12: {e}"),
                        Err(_) => eprintln!("DX12 unavailable"),
                    }
                }
                let _ = panel.request_clear_swap_chain(|_| {});
                if pending || pending_cpu.borrow().as_ref() != Some(&settled_canvas) {
                    *pending_cpu.borrow_mut() = Some(settled_canvas.clone());
                    send_cpu(&sender, &settled_canvas, false);
                }
            },
        );
        // Keep the panel mounted while the CPU image covers it: its Rendering
        // observation can poll the asynchronous Painter initialization.
        controls.insert(
            0,
            SwapChainPanel::new()
                .element_ref(&self.panel)
                .is_hit_test_visible(false)
                .into(),
        );
        let mut next = 1;
        if let Some(data) = &self.cpu {
            controls.insert(
                next,
                Image::new()
                    .source_data(data.clone())
                    .is_hit_test_visible(false)
                    .into(),
            );
            next += 1;
        }
        if let Some([bg, ..]) = s.contrast {
            controls.insert(
                next,
                Grid::new()
                    .background(rgb(bg))
                    .is_hit_test_visible(false)
                    .into(),
            );
            next += 1;
        }
        let _ = next;
        cx.window_visuals(
            WindowVisuals::new()
                .client_size(width as f64, native_height)
                .backdrop(if clear {
                    if tray {
                        SystemBackdrop::Clear
                    } else {
                        SystemBackdrop::ClearGlass
                    }
                } else {
                    SystemBackdrop::None
                })
                .minimizable(false)
                .maximizable(false)
                .theme(if s.dark {
                    WindowTheme::Dark
                } else {
                    WindowTheme::Light
                }),
        );
        cx.window_title("EasyKey");
        let content = Grid::new()
            .width(width as f64)
            .height(height as f64)
            .children(controls);
        // Keep the title/control geometry and painter coordinates in the same
        // DIP system. TextBlock/TextBox also honour Windows text size natively.
        let send = cx.sender();
        let release = send.clone();
        let hotkey = matches!(s.page, Page::HotkeySwitch | Page::HotkeyConvert);
        let content = Border::new()
            .on_preview_key_down(RoutedCallback::new(move |k: KeyEventInfo| {
                if k.key == VirtualKey::ESCAPE {
                    let _ = send.send(Msg::Back);
                    true
                } else if hotkey && components::hotkey_window::capture(k) {
                    let _ = send.send(Msg::CaptureKey(k));
                    true
                } else {
                    false
                }
            }))
            .on_key_up(RoutedCallback::new(move |k: KeyEventInfo| {
                if hotkey {
                    let _ = release.send(Msg::CaptureRelease(k));
                }
                false
            }))
            .content(content);
        if split {
            let mut layers: Vec<View> = vec![SwapChainPanel::new()
                .element_ref(&self.base_panel)
                .is_hit_test_visible(false)
                .into()];
            if let Some(data) = &self.base_cpu {
                layers.push(
                    Image::new()
                        .source_data(data.clone())
                        .is_hit_test_visible(false)
                        .into(),
                );
            }
            if let Some([bg, ..]) = s.contrast {
                layers.push(
                    Grid::new()
                        .background(rgb(bg))
                        .is_hit_test_visible(false)
                        .into(),
                );
            }
            if s.page.is_list() {
                layers.push(
                    Border::new()
                        .margin(Thickness::new(0., header as f64, 0., 0.))
                        .vertical_alignment(VerticalAlignment::Top)
                        .content(content)
                        .into(),
                );
            } else {
                layers.push(
                    ScrollView::new()
                        .element_ref(&self.scroll)
                        .content_orientation(ScrollingContentOrientation::Vertical)
                        .horizontal_scroll_bar_visibility(ScrollingScrollBarVisibility::Hidden)
                        .vertical_scroll_bar_visibility(ScrollingScrollBarVisibility::Hidden)
                        .margin(Thickness::new(0., header as f64, 0., 0.))
                        .content(content)
                        .into(),
                );
                components::scroll_chrome::draw(
                    s,
                    self.scroll_metrics,
                    self.scroll_hover,
                    self.scroll_drag.is_some(),
                    header as f64,
                    width as f64,
                    base_height as f64,
                    clear,
                    cx,
                    &mut layers,
                );
            }
            layers.append(&mut fixed_controls);
            Grid::new()
                .width(width as f64)
                .height(base_height as f64)
                .children(layers)
                .into()
        } else {
            ScrollViewer::new()
                .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                .vertical_scroll_bar_visibility(if height > base_height {
                    ScrollBarVisibility::Auto
                } else {
                    ScrollBarVisibility::Disabled
                })
                .content(content)
                .into()
        }
    }
}
fn send_base_cpu(sender: &LocalSender<Msg>, canvas: &Canvas, pending: bool) {
    match canvas.cpu() {
        Ok(bytes) => {
            let _ = sender.send(Msg::BaseCpu(bytes, pending));
        }
        Err(e) => eprintln!("CPU fixed ground: {e}"),
    }
}
fn send_cpu(sender: &LocalSender<Msg>, canvas: &Canvas, pending: bool) {
    match canvas.cpu() {
        Ok(bytes) => {
            let _ = sender.send(Msg::Cpu(bytes, pending));
        }
        Err(e) => eprintln!("CPU: {e}"),
    }
}
struct Layout<'a> {
    canvas: Canvas,
    controls: Vec<View>,
    fixed_controls: Vec<View>,
    offset: i32,
    split: bool,
    refs: &'a RefCell<ButtonRefs>,
    focused_field: Option<usize>,
    list_feedback: &'a ListFeedback,
    scroll: &'a ElementRef<ScrollView>,
    scroll_metrics: ScrollViewMetrics,
    scroll_hover: bool,
    scroll_drag: bool,
    page: Page,
    pulse: Option<([i32; 4], (f32, f32), f32)>,
    mode: i32,
    two_modes: bool,
    english: bool,
    mode_slide: Option<(i32, f32)>,
    motion: bool,
    cx: &'a mut ViewContext<Settings>,
}
fn at(x: i32, y: i32) -> Thickness {
    Thickness::new(x as f64, y as f64, 0., 0.)
}
fn ink(canvas: &Canvas, selected: bool) -> Color {
    if let Some([_, text, _, active]) = canvas.contrast {
        return rgb(if selected { active } else { text });
    }
    let t = crate::theme::theme(canvas.kind, canvas.dark);
    let [r, g, b] = if selected { t.on_fill } else { t.ink };
    Color::rgb(r, g, b)
}
fn clear_button_resources(bg: Color) -> ResourceOverrides {
    let mut values = ResourceOverrides::new();
    for prefix in [
        "ButtonBackground",
        "SubtleButtonBackground",
        "ToggleButtonBackground",
        "ToggleButtonBackgroundChecked",
        "ToggleButtonBackgroundIndeterminate",
    ] {
        for suffix in ["", "PointerOver", "Pressed", "Disabled"] {
            values = values.set(format!("{prefix}{suffix}"), bg);
        }
    }
    for prefix in [
        "ButtonBorderBrush",
        "SubtleButtonBorderBrush",
        "ToggleButtonBorderBrush",
        "ToggleButtonBorderBrushChecked",
        "ToggleButtonBorderBrushIndeterminate",
    ] {
        for suffix in ["", "PointerOver", "Pressed", "Disabled"] {
            values = values.set(format!("{prefix}{suffix}"), Color::transparent());
        }
    }
    values
}
fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::rgb(r, g, b)
}
impl State {
    pub(crate) fn wants_glass(&self) -> bool {
        (self.page.slot() == 0 || self.page == Page::Welcome)
            && Kind::from_index(self.material) == Kind::Glass
            && !self.opaque
            && self.contrast.is_none()
    }
}
impl Layout<'_> {
    fn length(&self, v: i32) -> f64 {
        (v as f32 * self.canvas.text_scale).round() as f64
    }
    fn at(&self, x: i32, y: i32) -> Thickness {
        at(self.length(x) as i32, self.length(y - self.offset) as i32)
    }
}
fn int(key: &'static str, value: i32) -> Msg {
    Msg::Event(Action::Int(key, value))
}
impl Settings {
    fn want_focus(&mut self, i: usize) {
        self.wanted_field = Some(i);
        self.focus_generation = self.focus_generation.wrapping_add(1);
    }
    fn reset(&mut self) {
        self.editing = None;
        self.fields[0].clear();
        self.fields[1].clear();
    }
    fn request_conversion(&mut self, cx: &ComponentContext<Self>) {
        self.convert.revision = self.convert.revision.wrapping_add(1);
        (cx.input().0.emit)(Action::ConvertText {
            source: self.convert.source.clone(),
            from: self.convert.from,
            to: self.convert.to,
            letter_case: self.convert.letter_case,
            strip: self.convert.strip,
            revision: self.convert.revision,
        });
    }
    fn content(&self, l: &mut Layout) {
        let s = &self.state;
        match s.page {
            Page::Home => components::home::draw(s, self.choice, l),
            Page::Tray => components::tray_panel::draw(s, self.choice, l),
            Page::Convert => components::convert_window::draw(s, &self.convert, l),
            Page::HotkeySwitch | Page::HotkeyConvert => {
                components::hotkey_window::draw(s, &self.hotkey, l)
            }
            Page::Welcome => components::welcome_window::draw(s, self.choice, &self.fields[0], l),
            Page::ShortcutList
            | Page::GameList
            | Page::OffList
            | Page::WordList
            | Page::LearnedList => components::list_sheet::draw(
                s,
                &self.fields,
                self.editing.as_deref(),
                self.word_kind,
                l,
            ),
            Page::ConfirmReset | Page::ConfirmLegacy | Page::ConfirmShortcutFile => {
                let mut parent = s.clone();
                parent.page = if s.page == Page::ConfirmShortcutFile {
                    Page::Shortcuts
                } else {
                    Page::System
                };
                components::settings_pages::draw(&parent, None, l);
            }
            _ => components::settings_pages::draw(s, self.choice, l),
        }
    }
}
fn method(i: i32) -> &'static str {
    ["Telex", "VNI", "Simple Telex"][i.clamp(0, 2) as usize]
}

#[cfg(test)]
mod review8_geometry {
    use super::*;
    #[test]
    fn aux_window_native_dimensions() {
        assert_eq!(size(Page::Convert), (860, 520));
        assert_eq!(size(Page::HotkeySwitch), (420, 274));
        assert_eq!(size(Page::HotkeyConvert), (420, 274));
        assert_eq!(size(Page::Tray), (368, 364));
    }
}
