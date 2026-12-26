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
}
#[derive(Clone)]
enum Msg {
    Page(Page),
    Choice(Option<&'static str>),
    Minimize,
    Drag,
    Hide,
    Event(Action),
    Field(usize, String),
    Select(String, String),
    Reset,
    Sync(State),
    Cpu(Vec<u8>, bool),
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
    if page == Page::Tray {
        (368, 380)
    } else {
        (440, 528)
    }
}
#[derive(Default)]
struct ButtonRefs {
    buttons: HashMap<(Page, [i32; 4]), ElementRef<Button>>,
    toggles: HashMap<(Page, [i32; 4]), ElementRef<ToggleButton>>,
}
struct Settings {
    state: State,
    panel: ElementRef<SwapChainPanel>,
    refs: RefCell<ButtonRefs>,
    renderer: Rc<RefCell<Option<Renderer>>>,
    pending_cpu: Rc<RefCell<Option<Canvas>>>,
    fields: [String; 3],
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
}
impl Component for Settings {
    type Input = Input;
    type Message = Msg;
    fn create(input: &Input, cx: &ComponentContext<Self>) -> Self {
        let _ = cx.sender().send(Msg::Mounted);
        Self {
            state: input.0.state.clone(),
            panel: ElementRef::new(),
            refs: Default::default(),
            renderer: Default::default(),
            pending_cpu: Default::default(),
            fields: Default::default(),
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
        }
    }
    fn update(&mut self, msg: Msg, cx: &ComponentContext<Self>) {
        match msg {
            Msg::Mounted | Msg::Activate => {
                let page = self.state.page;
                let ready = cx.input().0.ready.clone();
                let handle = Handle(cx.completion());
                let _ = cx.run_window(move |hwnd| {
                    if page != Page::Tray {
                        components::title_bar::prepare(hwnd.as_raw());
                    }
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
                if self.pending_gpu {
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
                self.state.page = p;
                self.choice = None;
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
                s.page = self.state.page;
                if s.reduced_motion || s.contrast.is_some() {
                    self.pulse = None;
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
                if !pending && !cx.input().0.cpu {
                    self.gpu_failed = true;
                }
            }
            Msg::GpuReady => {
                self.pending_gpu = false;
                self.cpu = None;
            }
            Msg::Select(t, f) => {
                self.editing = Some(t.clone());
                self.fields[0] = t;
                self.fields[1] = f;
            }
            Msg::Reset => self.reset(),
            Msg::Field(i, v) => {
                if i == 2 {
                    self.revision += 1;
                }
                self.fields[i] = v;
            }
            Msg::Event(a) => {
                if matches!(a, Action::Int("input_method" | "encoding", _)) {
                    self.choice = None;
                }
                if matches!(a, Action::Add(..) | Action::Edit(..) | Action::Remove(..)) {
                    self.reset();
                }
                (cx.input().0.emit)(a);
            }
        }
    }
    fn view(&self, input: &Input, cx: &mut ViewContext<Self>) -> View {
        let s = &self.state;
        let (base_width, mut base_height) = size(s.page);
        if s.page == Page::Tray {
            base_height = components::tray_panel::height(s);
        }
        let text_scale = s.text_scale.max(1.).min(2.25);
        let width = (base_width as f32 * text_scale).round() as u32;
        let content_height = base_height
            + if s.page == Page::Home && self.choice.is_some() {
                102
            } else {
                0
            };
        let height = (content_height as f32 * text_scale).round() as u32;
        let tray = s.page == Page::Tray;
        let clear = s.contrast.is_none()
            && !s.opaque
            && (tray || (!input.0.cpu && !self.gpu_failed && s.wants_glass()));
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
                contrast: s.contrast,
                width,
                height,
                dark: s.dark,
                kind: Kind::from_index(s.material),
                layers: vec![],
            },
            controls: vec![],
            refs: &self.refs,
            page: s.page,
            mode: s.mode,
            two_modes: s.two_modes,
            english: s.english,
            pulse,
            cx,
        };
        self.content(&mut layout);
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
                            (y as f32 * text_scale).round(),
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
        let Layout {
            canvas,
            mut controls,
            cx,
            ..
        } = layout;
        let panel = self.panel.clone();
        let metrics = self.panel.clone();
        let notify = cx.sender();
        let animate =
            self.pending_gpu || (!input.0.cpu && !self.gpu_failed && self.pulse.is_some());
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
                .client_size(width as f64, base_height as f64)
                .backdrop(if clear {
                    SystemBackdrop::Clear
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
        let escape = if tray {
            Msg::Hide
        } else if self.choice.is_some() {
            Msg::Choice(None)
        } else if s.page != Page::Home {
            Msg::Page(Page::Home)
        } else {
            Msg::Hide
        };
        let content = Border::new()
            .on_preview_key_down(RoutedCallback::new(move |k: KeyEventInfo| {
                if k.key == VirtualKey::ESCAPE {
                    let _ = send.send(escape.clone());
                    true
                } else {
                    false
                }
            }))
            .content(content);
        ScrollViewer::new()
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .vertical_scroll_bar_visibility(if text_scale > 1. || content_height > base_height {
                ScrollBarVisibility::Auto
            } else {
                ScrollBarVisibility::Disabled
            })
            .content(content)
            .into()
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
    refs: &'a RefCell<ButtonRefs>,
    page: Page,
    pulse: Option<([i32; 4], (f32, f32), f32)>,
    mode: i32,
    two_modes: bool,
    english: bool,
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
        Kind::from_index(self.material) == Kind::Glass && !self.opaque && self.contrast.is_none()
    }
}
impl Layout<'_> {
    fn length(&self, v: i32) -> f64 {
        (v as f32 * self.canvas.text_scale).round() as f64
    }
    fn at(&self, x: i32, y: i32) -> Thickness {
        at(self.length(x) as i32, self.length(y) as i32)
    }
    fn label(&mut self, x: i32, y: i32, size: f64, text: &str) {
        self.controls.push(
            TextBlock::new()
                .text(text)
                .foreground(ink(&self.canvas, false))
                .font_family(components::font(400))
                .font_size(size)
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .margin(self.at(x, y))
                .into(),
        );
    }
    fn button(&mut self, rect: [i32; 4], label: &str, msg: Msg, key: Option<bool>) {
        let [x, y, w, h] = rect;
        if let Some(on) = key {
            let latch = on
                && matches!(
                    self.canvas.kind,
                    Kind::Porcelain | Kind::Paper | Kind::Christmas | Kind::Tet
                );
            self.canvas.layer(Part::Key, rect, on, latch);
        }
        let bg = self
            .canvas
            .contrast
            .filter(|_| key == Some(true))
            .map_or(Color::transparent(), |p| rgb(p[2]));
        let content = || {
            TextBlock::new()
                .text(label)
                .font_family(components::font(500))
                .font_weight(FontWeight::MEDIUM)
                .font_size(if h == 47 && w == 48 {
                    17.
                } else if h == 32 && w == 36 {
                    12.5
                } else if h > 56 {
                    22.
                } else {
                    14.
                })
                .foreground(ink(
                    &self.canvas,
                    key == Some(true)
                        && self
                            .pulse
                            .filter(|(r, _, _)| *r == rect)
                            .is_none_or(|(_, _, age)| {
                                let ms = crate::theme::theme(self.canvas.kind, self.canvas.dark)
                                    .times[1];
                                ms == 0
                                    || age / ms as f32
                                        >= if self.canvas.kind == Kind::Ink {
                                            0.53
                                        } else {
                                            0.45
                                        }
                            }),
                ))
        };
        // Real ToggleButton for persistent choices, ordinary Button for an
        // action (save, navigate, open), even when the painter accents it.
        let toggle = matches!(
            &msg,
            Msg::Event(
                Action::Mode(_)
                    | Action::Bool("shortcuts_enabled", _)
                    | Action::Int("mode" | "material" | "color_mode" | "ui_language", _)
            )
        );
        let keyboard = if key.is_some() {
            Msg::Pulse(rect, Box::new(msg.clone()))
        } else {
            msg.clone()
        };
        let mode_key = matches!(&msg, Msg::Event(Action::Mode(_) | Action::Int("mode", _)));
        let automation_name = if mode_key {
            match (label, self.english) {
                ("V", false) => "Tiếng Việt",
                ("EV", false) => "Anh-Việt",
                ("E", false) => "Tiếng Anh",
                ("V", true) => "Vietnamese",
                ("EV", true) => "Mixed",
                ("E", true) => "English",
                _ => label,
            }
        } else {
            label
        };
        let focus: Rc<dyn Fn()>;
        let native: View = if toggle {
            let reference = self
                .refs
                .borrow_mut()
                .toggles
                .entry((self.page, rect))
                .or_insert_with(ElementRef::new)
                .clone();
            let handle = reference.clone();
            focus = Rc::new(move || {
                let _ = handle.request_focus();
            });
            ToggleButton::new()
                .resource_overrides(clear_button_resources(bg))
                .is_checked(key.unwrap_or(false))
                .width(self.length(w))
                .height(self.length(h))
                .element_ref(&reference)
                .automation_name(automation_name)
                .content(content())
                .on_is_checked_changed(self.cx.callback(move |_: Option<bool>| keyboard.clone()))
                .into()
        } else {
            let reference = self
                .refs
                .borrow_mut()
                .buttons
                .entry((self.page, rect))
                .or_insert_with(ElementRef::new)
                .clone();
            let handle = reference.clone();
            focus = Rc::new(move || {
                let _ = handle.request_focus();
            });
            Button::new()
                .style(ButtonStyle::Subtle)
                .resource_overrides(clear_button_resources(bg))
                .background(bg)
                .padding(0.)
                .width(self.length(w))
                .height(self.length(h))
                .element_ref(&reference)
                .automation_name(automation_name)
                .content(content())
                .on_click(self.cx.message(keyboard))
                .into()
        };
        let native = if key.is_some() {
            // A hit-testable clear Border takes mouse/touch above the native
            // control (which remains focusable for keyboard/UI Automation).
            let width = self.length(w);
            let height = self.length(h);
            let scale = self.canvas.text_scale;
            let press_focus = focus.clone();
            let sender = self.cx.sender();
            let press_sender = sender.clone();
            let overlay = Border::new()
                .background(Color::transparent())
                .width(width)
                .height(height)
                .capture_pointer_on_press(true)
                .on_pointer_pressed(RoutedCallback::new(move |p: PointerEventInfo| {
                    if p.is_left_button_pressed {
                        press_focus();
                        let _ = press_sender.send(Msg::Press(
                            rect,
                            (
                                (p.x / f64::from(scale)) as f32,
                                (p.y / f64::from(scale)) as f32,
                            ),
                        ));
                        true
                    } else {
                        false
                    }
                }))
                .on_pointer_released(self.cx.callback(move |p: PointerEventInfo| {
                    let inside = p.x >= 0. && p.x < width && p.y >= 0. && p.y < height;
                    Msg::Release(rect, inside.then(|| Box::new(msg.clone())))
                }))
                .on_pointer_canceled(self.cx.message(Msg::CancelPress));
            Grid::new().children((native, overlay)).into()
        } else {
            native
        };
        let native = if mode_key {
            let sender = self.cx.sender();
            let mode = self.mode;
            let two = self.two_modes;
            let tray = self.page == Page::Tray;
            Border::new()
                .on_preview_key_down(RoutedCallback::new(move |e: KeyEventInfo| {
                    let index = match e.key {
                        VirtualKey::LEFT | VirtualKey::UP => mode - if two { 2 } else { 1 },
                        VirtualKey::RIGHT | VirtualKey::DOWN => mode + if two { 2 } else { 1 },
                        VirtualKey::HOME => 0,
                        VirtualKey::END => 2,
                        _ => return false,
                    };
                    if (0..=2).contains(&index) && (!two || index != 1) && index != mode {
                        let _ = sender.send(if tray {
                            Msg::Event(Action::Mode(index))
                        } else {
                            int("mode", index)
                        });
                    }
                    true
                }))
                .content(native)
                .into()
        } else {
            native
        };
        self.controls.push(
            Grid::new()
                .width(self.length(w))
                .height(self.length(h))
                .margin(self.at(x, y))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .children(vec![native])
                .into(),
        );
    }
    fn field(&mut self, i: usize, x: i32, y: i32, w: i32, label: &str, value: &str) {
        self.canvas.layer(Part::Well, [x, y, w, 36], false, false);
        self.controls.push(
            TextBox::new()
                .width(self.length(w))
                .height(self.length(36))
                .margin(self.at(x, y))
                .horizontal_alignment(HorizontalAlignment::Left)
                .vertical_alignment(VerticalAlignment::Top)
                .automation_name(label)
                .placeholder_text(label)
                .background(Color::transparent())
                .border_thickness(if self.canvas.contrast.is_some() {
                    1.
                } else {
                    0.
                })
                .text(value)
                .on_text_changed(
                    self.cx
                        .callback(move |v: Rc<str>| Msg::Field(i, v.to_string())),
                )
                .into(),
        );
    }
}
fn int(key: &'static str, value: i32) -> Msg {
    Msg::Event(Action::Int(key, value))
}
impl Settings {
    fn reset(&mut self) {
        self.editing = None;
        self.fields[0].clear();
        self.fields[1].clear();
    }
    fn content(&self, l: &mut Layout) {
        let s = &self.state;
        let t = |vi: &'static str, en: &'static str| if s.english { en } else { vi };
        let tray = s.page == Page::Tray;
        let appearance = t("Giao diện", "Appearance");
        let shortcuts = t("Gõ tắt", "Shortcuts");
        let _convert = t("Chuyển mã", "Convert text");
        if s.page == Page::Home {
            components::home::draw(s, self.choice, l);
            return;
        }
        if tray {
            components::tray_panel::draw(s, l);
            return;
        }
        components::title_bar::draw(s, l);
        if s.page == Page::Settings {
            // Stage 3 intentionally deferred pending review of home/tray.
            l.button(
                [16, 36, 100, 30],
                "EasyKey",
                Msg::Page(Page::Home),
                Some(false),
            );
            l.label(140, 38, 14., t("Cài đặt", "Settings"));
            l.button(
                [24, 90, 392, 44],
                appearance,
                Msg::Page(Page::Appearance),
                None,
            );
            l.button(
                [24, 134, 392, 44],
                shortcuts,
                Msg::Page(Page::Shortcuts),
                None,
            );
            return;
        }
        l.button(
            [16, 36, 100, 30],
            "EasyKey",
            Msg::Page(Page::Home),
            Some(false),
        );
        l.label(
            140,
            38,
            20.,
            if s.page == Page::Appearance {
                appearance
            } else {
                shortcuts
            },
        );
        if s.page == Page::Appearance {
            l.canvas
                .layer(Part::Scene, [0, 350, 440, 178], s.mode == 1, s.mode == 2);
            l.canvas.layer(Part::Card, [16, 66, 408, 308], false, false);
            let materials = if s.english {
                ["Porcelain", "Glass", "Paper", "Ink"]
            } else {
                ["Sứ", "Kính", "Giấy", "Mực"]
            };
            for (y, title, key, current, values, first) in [
                (
                    78,
                    t("Chất liệu", "Material"),
                    "material",
                    s.material,
                    &materials[..],
                    0,
                ),
                (
                    176,
                    t("Màu sắc", "Color"),
                    "color_mode",
                    s.color_mode,
                    &[t("Tự động", "Auto"), t("Sáng", "Light"), t("Tối", "Dark")][..],
                    0,
                ),
                (
                    274,
                    t("Ngôn ngữ", "Language"),
                    "ui_language",
                    s.language,
                    &["Tiếng Việt", "English"][..],
                    1,
                ),
            ] {
                l.label(32, y - 4, 15., title);
                let w = 384 / values.len() as i32;
                let mut x = 32;
                for (i, name) in values.iter().enumerate() {
                    let index = i as i32 + first;
                    // Keep the full English material name at 150% text size.
                    let slot = if key == "material" && s.english {
                        [120, 96, 92, 76][i]
                    } else {
                        w
                    };
                    l.button(
                        [x, y + 32, slot - 8, 44],
                        name,
                        int(key, index),
                        Some(index == current),
                    );
                    x += slot;
                }
            }
        } else {
            l.canvas.layer(Part::Card, [16, 66, 408, 446], false, false);
            l.button(
                [30, 78, 170, 36],
                if s.enabled {
                    t("Đang bật", "Enabled")
                } else {
                    t("Đang tắt", "Disabled")
                },
                Msg::Event(Action::Bool("shortcuts_enabled", !s.enabled)),
                Some(s.enabled),
            );
            l.field(2, 208, 78, 194, t("Tìm", "Search"), &self.fields[2]);
            let short = t("Viết tắt", "Trigger");
            let full = t("Nội dung", "Expansion");
            l.label(32, 126, 13., short);
            l.label(170, 126, 13., full);
            l.field(0, 30, 150, 128, short, &self.fields[0]);
            l.field(1, 166, 150, 236, full, &self.fields[1]);
            let (a, b) = (self.fields[0].trim().to_owned(), self.fields[1].clone());
            if !a.is_empty() && !b.is_empty() {
                let save = if let Some(old) = &self.editing {
                    Action::Edit(old.clone(), a, b)
                } else {
                    Action::Add(a, b)
                };
                l.button(
                    [30, 198, 112, 36],
                    if self.editing.is_some() {
                        t("Lưu", "Save")
                    } else {
                        t("Thêm", "Add")
                    },
                    Msg::Event(save),
                    Some(true),
                );
            }
            if let Some(old) = &self.editing {
                l.button([150, 198, 112, 36], t("Hủy", "Cancel"), Msg::Reset, None);
                l.button(
                    [270, 198, 132, 36],
                    t("Xóa", "Remove"),
                    Msg::Event(Action::Remove(old.clone())),
                    None,
                );
            }
            let query = self.fields[2].to_lowercase();
            let rows: Vec<_> = s
                .pairs
                .iter()
                .filter(|(a, b)| {
                    a.to_lowercase().contains(&query) || b.to_lowercase().contains(&query)
                })
                .cloned()
                .collect();
            if rows.is_empty() {
                l.label(34, 264, 14., t("Không có mục nào.", "No entries."));
                return;
            }
            let sender = l.cx.sender();
            let text_color = ink(&l.canvas, false);
            let row_height = l.length(40);
            let row_width = l.length(364);
            let source = VirtualSource::new(
                self.revision,
                rows.len(),
                |i| i.to_string(),
                move |i| {
                    let (a, b) = rows[i].clone();
                    let label = format!("{a}    {b}");
                    Button::new()
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(clear_button_resources(Color::transparent()))
                        .background(Color::transparent())
                        .width(row_width)
                        .height(row_height)
                        .horizontal_content_alignment(HorizontalAlignment::Left)
                        .automation_name(&label)
                        .content(TextBlock::new().text(label).foreground(text_color))
                        .on_click(sender.callback(move |()| Msg::Select(a.clone(), b.clone())))
                },
            );
            l.controls.push(
                ScrollViewer::new()
                    .automation_name(t("Danh sách gõ tắt", "Shortcut list"))
                    .height(l.length(250))
                    .width(l.length(376))
                    .margin(l.at(32, 246))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .vertical_alignment(VerticalAlignment::Top)
                    .content(ItemsRepeater::new().virtual_source(source))
                    .into(),
            );
        }
    }
}
fn method(i: i32) -> &'static str {
    ["Telex", "VNI", "Simple Telex"][i.clamp(0, 2) as usize]
}
