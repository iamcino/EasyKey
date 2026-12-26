use super::*;
impl Layout<'_> {
    pub(in crate::ui) fn button(
        &mut self,
        rect: [i32; 4],
        label: &str,
        msg: Msg,
        key: Option<bool>,
    ) {
        self.button_enabled(rect, label, msg, key, true);
    }
    pub(in crate::ui) fn button_enabled(
        &mut self,
        rect: [i32; 4],
        label: &str,
        msg: Msg,
        key: Option<bool>,
        enabled: bool,
    ) {
        let [x, y, w, h] = rect;
        let persistent = matches!(
            &msg,
            Msg::Event(
                Action::Mode(_)
                    | Action::Int("mode" | "material" | "color_mode" | "ui_language", _)
                    | Action::Bool("shortcuts_enabled", _)
            ) | Msg::SetWordKind(_)
                | Msg::ConvertChoice(..)
        );
        if let Some(on) = key {
            let latch = on
                && persistent
                && matches!(
                    self.canvas.kind,
                    Kind::Porcelain | Kind::Paper | Kind::Christmas | Kind::Tet
                );
            self.canvas.layer(Part::Key, rect, on, latch);
            if !persistent {
                if let Some((_, q)) = self.canvas.layers.last_mut() {
                    q.seed = 21;
                    q.radius = crate::theme::theme(self.canvas.kind, self.canvas.dark).small + 2.;
                }
            }
        }
        let bg = self
            .canvas
            .contrast
            .filter(|_| key == Some(true))
            .map_or(Color::transparent(), |p| rgb(p[2]));
        let word_kind = matches!(&msg, Msg::SetWordKind(_));
        let content = || -> View {
            let text = TextBlock::new()
                .text(label)
                .opacity(if enabled { 1. } else { 0.45 })
                .font_family(components::font(500))
                .font_weight(FontWeight::MEDIUM)
                .font_size(if word_kind || h == 47 && w == 48 {
                    17.
                } else if h == 32 && w == 36 {
                    12.5
                } else if h > 56 {
                    22.
                } else {
                    14.
                })
                .text_trimming(TextTrimming::CharacterEllipsis)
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
                ));
            if h == 47 && w == 48 {
                Border::new().translation(0., 1.5).content(text).into()
            } else {
                text.into()
            }
        };
        // Real ToggleButton for persistent choices, ordinary Button for an
        // action (save, navigate, open), even when the painter accents it.
        let toggle = persistent;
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
                .is_enabled(enabled)
                .min_width(0.)
                .min_height(0.)
                .padding(0.)
                .resource_overrides(clear_button_resources(bg))
                .is_checked(key.unwrap_or(false))
                .is_tab_stop(!mode_key || key == Some(true))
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
                .is_enabled(enabled)
                .min_width(0.)
                .min_height(0.)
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
        let native = if key.is_some() && enabled {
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
}
