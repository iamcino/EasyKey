// Source: crates/easykey2/ui/settings_pages.slint. Shared card and row
// geometry follows controls.slint, not the screenshot bitmap.
use super::*;
enum KindRow<'a> {
    Toggle(&'static str),
    Nav(Page, Option<&'a str>),
    Button(&'static str, &'a str),
    Two(&'static str, &'a str, &'static str, &'a str),
    Choice(&'static str, Vec<&'a str>, i32),
    Plain,
    Problem,
    Update,
}
struct Row<'a> {
    title: &'a str,
    sub: &'a str,
    kind: KindRow<'a>,
}
fn toggle<'a>(title: &'a str, sub: &'a str, key: &'static str) -> Row<'a> {
    Row {
        title,
        sub,
        kind: KindRow::Toggle(key),
    }
}
fn nav<'a>(title: &'a str, sub: &'a str, page: Page, icon: Option<&'a str>) -> Row<'a> {
    Row {
        title,
        sub,
        kind: KindRow::Nav(page, icon),
    }
}
fn action<'a>(title: &'a str, sub: &'a str, key: &'static str, label: &'a str) -> Row<'a> {
    Row {
        title,
        sub,
        kind: KindRow::Button(key, label),
    }
}
fn plain<'a>(title: &'a str, sub: &'a str) -> Row<'a> {
    Row {
        title,
        sub,
        kind: KindRow::Plain,
    }
}
fn choice<'a>(title: &'a str, key: &'static str, options: Vec<&'a str>, i: i32) -> Row<'a> {
    Row {
        title,
        sub: "",
        kind: KindRow::Choice(key, options, i),
    }
}
fn command(key: &'static str) -> Msg {
    Msg::Event(Action::Command(key))
}
pub(super) fn heading(s: &State, p: Page) -> &'static str {
    match p {
        Page::Settings => tr(s, "Cài đặt", "Settings"),
        Page::Shortcuts => tr(s, "Gõ tắt", "Shortcuts"),
        Page::Apps => tr(s, "Ứng dụng", "Apps"),
        Page::Appearance => tr(s, "Giao diện", "Appearance"),
        Page::System => tr(s, "Hệ thống", "System"),
        Page::Advanced => tr(s, "Cách gõ", "Typing"),
        Page::About => tr(s, "Giới thiệu", "About"),
        Page::Words => tr(s, "Từ riêng", "Words"),
        Page::ShortcutList => tr(s, "Bảng gõ tắt", "Shortcut list"),
        Page::GameList => tr(s, "Chế độ game", "Game mode"),
        Page::OffList => tr(s, "Tắt EasyKey", "EasyKey off"),
        Page::WordList => tr(s, "Danh sách từ riêng", "Your own word list"),
        Page::LearnedList => tr(s, "Từ đã nhớ", "Remembered words"),
        _ => "EasyKey",
    }
}
fn card_rows(
    l: &mut Layout,
    s: &State,
    choice: Option<&'static str>,
    y: &mut i32,
    title: &str,
    rows: Vec<Row>,
) {
    if rows.is_empty() {
        return;
    }
    if !title.is_empty() {
        text_color(
            l,
            [40, *y, 360, 19],
            title,
            12.,
            500,
            TextAlignment::Left,
            ground_ink(l),
        );
        *y += 25;
    }
    let news_extra = if choice == Some("news") {
        s.version_notes
            .iter()
            .map(|n| font_metrics::wrap_lines(n, 12., 400, 342.) * 17 + 4)
            .sum::<i32>()
            + 6
    } else {
        0
    };
    let ht = |r: &Row| match &r.kind {
        KindRow::Nav(..) => 44,
        KindRow::Choice(k, opts, _) => {
            44 + if choice == Some(*k) {
                opts.len() as i32 * 36 + 8
            } else {
                0
            }
        }
        KindRow::Toggle("on_desktop") if s.page == Page::System => easykey_row::height(r.title, r.sub, 304) + 12,
        KindRow::Toggle(_) => easykey_row::height(r.title, r.sub, 304) + 1,
        KindRow::Button("convert_keys", _) if !s.convert_keys.is_empty() => {
            easykey_row::height(r.title, r.sub, 156) + 1
        }
        KindRow::Button(..) => easykey_row::height(r.title, r.sub, 220) + 1,
        KindRow::Two(..) => easykey_row::height(r.title, r.sub, 216) + 1,
        KindRow::Problem => font_metrics::wrap_lines(r.title, 12., 400, 360.) * 17 + 6,
        KindRow::Plain => easykey_row::height(r.title, r.sub, 350) + 1,
        KindRow::Update => {
            if s.value("version_problem").is_empty() {
                120 + news_extra
            } else {
                142
            }
        }
    };
    let h = 7 + rows.iter().map(ht).sum::<i32>();
    card::draw(l, [24, *y, 392, h]);
    let mut ry = *y + 3;
    let count = rows.len();
    for (j, r) in rows.iter().enumerate() {
        let h = ht(r);
        let rule =
            j + 1 < count && !matches!(rows.get(j + 1).map(|r| &r.kind), Some(KindRow::Problem));
        let area = [24, ry, 392, h];
        match &r.kind {
            KindRow::Toggle(key) => {
                let mut content_area = area;
                if s.page == Page::System && *key == "warn_other_ime" { content_area[1] += 2; }
                if s.page == Page::System && *key == "on_desktop" { content_area[3] -= 11; }
                easykey_row::toggle(l, content_area, r.title, r.sub, s.flag(key), Msg::Event(Action::Bool(key, !s.flag(key))));
            },
            KindRow::Nav(page, glyph) => material_row::draw(
                l,
                [24, ry, 392, 44],
                r.title,
                r.sub,
                *glyph,
                None,
                false,
                Msg::Page(*page),
                rule,
            ),
            KindRow::Button(key, label) => {
                let event = match *key {
                    "reset" => Msg::Page(Page::ConfirmReset),
                    "legacy" => Msg::Page(Page::ConfirmLegacy),
                    "convert_keys" => Msg::Event(Action::OpenPage(Page::HotkeyConvert)),
                    _ => command(key),
                };
                if *key == "convert_keys" && !s.convert_keys.is_empty() {
                    let bw =
                        (font_metrics::advance(label, 14., 500).ceil() as i32 + 36).clamp(64, 190);
                    let right = 402 - bw - 8;
                    key_caps::draw(l, right, ry + (h - 28) / 2, &s.convert_keys);
                    easykey_row::words(l, area, r.title, r.sub, 220);
                    l.button(
                        [402 - bw, ry + (h - 36) / 2, bw, 36],
                        label,
                        event,
                        Some(false),
                    );
                } else if *key == "check_updates" && s.flag("update_busy") {
                    let bw = (font_metrics::advance(label, 14., 500).ceil() as i32 + 36).min(190);
                    easykey_row::words(l, area, r.title, r.sub, bw + 12);
                    l.button_enabled(
                        [402 - bw, ry + (h - 36) / 2, bw, 36],
                        label,
                        event,
                        Some(false),
                        false,
                    );
                } else {
                    easykey_row::action(l, area, r.title, r.sub, label, event);
                }
            }
            KindRow::Two(k1, b1, k2, b2) => {
                easykey_row::words(l, area, r.title, r.sub, 142);
                l.button(
                    [278, ry + (h - 36) / 2, 60, 36],
                    b1,
                    command(k1),
                    Some(false),
                );
                l.button(
                    [346, ry + (h - 36) / 2, 56, 36],
                    b2,
                    command(k2),
                    Some(false),
                );
            }
            KindRow::Choice(key, options, i) => choice_row::draw(
                l,
                [24, ry, 392, 44],
                r.title,
                "",
                key,
                options,
                *i,
                choice == Some(*key),
                rule,
            ),
            KindRow::Problem => text_color(
                l,
                [40, ry, 360, h],
                r.title,
                12.,
                400,
                TextAlignment::Left,
                danger(l),
            ),
            KindRow::Plain => easykey_row::words(l, area, r.title, r.sub, 0),
            KindRow::Update => {
                let problem = s.value("version_problem");
                let headline = if problem.is_empty() {
                    if s.english {
                        format!("Version {} is here", s.version)
                    } else {
                        format!("Có bản {}", s.version)
                    }
                } else {
                    tr(
                        s,
                        "Không dùng được file cập nhật",
                        "The update file cannot be used",
                    )
                    .to_string()
                };
                text(
                    l,
                    [40, ry + 9, 360, 28],
                    &headline,
                    14.,
                    500,
                    TextAlignment::Left,
                    false,
                );
                text(
                    l,
                    [40, ry + 39, 360, if problem.is_empty() { 24 } else { 56 }],
                    if problem.is_empty() {
                        &s.version_size
                    } else {
                        problem
                    },
                    12.,
                    400,
                    TextAlignment::Left,
                    true,
                );
                if problem.is_empty() {
                    if !s.version_notes.is_empty() {
                        let label = tr(s, "Có gì mới", "What is new");
                        text_color(
                            l,
                            [128, ry + 39, 160, 24],
                            label,
                            12.,
                            400,
                            TextAlignment::Left,
                            words(l),
                        );
                        chevron(l, [252, ry + 46, 10, 10], choice == Some("news"), words(l));
                        hit(
                            l,
                            [122, ry + 39, 164, 24],
                            label,
                            Msg::Choice(if choice == Some("news") {
                                None
                            } else {
                                Some("news")
                            }),
                        );
                    }
                    if news_extra > 0 {
                        let mut ny = ry + 64;
                        for note in &s.version_notes {
                            let h = font_metrics::wrap_lines(note, 12., 400, 342.) * 17 + 4;
                            rect(l, [40, ny + 8, 4, 4], words(l), 0.);
                            text(
                                l,
                                [52, ny, 348, h],
                                note,
                                12.,
                                400,
                                TextAlignment::Left,
                                false,
                            );
                            ny += h;
                        }
                    }
                    l.button(
                        [154, ry + 72 + news_extra, 120, 36],
                        tr(s, "Để sau", "Later"),
                        Msg::Event(Action::UpdateLater),
                        Some(false),
                    );
                    l.button(
                        [284, ry + 72 + news_extra, 116, 36],
                        tr(s, "Cập nhật", "Update"),
                        Msg::Event(Action::UpdateNow),
                        Some(true),
                    );
                } else {
                    l.button(
                        [314, ry + 100, 88, 36],
                        tr(s, "Đóng", "Close"),
                        Msg::Event(Action::UpdateLater),
                        Some(false),
                    );
                }
            }
        }
        if rule
            && !matches!(
                r.kind,
                KindRow::Nav(..) | KindRow::Choice(..) | KindRow::Problem
            )
        {
            row_line::draw(l, [40, ry + h - 2, 360, 4], 4);
        }
        ry += h;
    }
    *y += h + 14;
}
pub(in crate::ui) fn draw(s: &State, selected: Option<&'static str>, l: &mut Layout) {
    let t = |vi, en| tr(s, vi, en);
    let p = s.page;
    if matches!(p, Page::Settings | Page::Appearance | Page::About) {
        layer(
            l,
            Part::Scene,
            [0, 424, 440, 104],
            s.mode == 1,
            s.mode == 2,
            1,
            Some(0.),
        );
    }
    title(l, s, heading(s, p));
    let mut y = 76;
    let version = if s.value("app_version").is_empty() {
        "2.0.0"
    } else {
        s.value("app_version")
    };
    let update_text = if s.version.is_empty() {
        t("Khởi động, cập nhật", "Startup, updates").to_string()
    } else {
        format!("{} {}", t("Có bản", "New version"), s.version)
    };
    match p {
        Page::Settings => card_rows(
            l,
            s,
            selected,
            &mut y,
            "",
            vec![
                nav(
                    t("Cách gõ", "Typing"),
                    t("Dấu, Esc, số chế độ", "Marks, Esc, modes"),
                    Page::Advanced,
                    Some("edit"),
                ),
                nav(
                    t("Từ riêng", "Words"),
                    t("Tên riêng, thuật ngữ", "Names, jargon"),
                    Page::Words,
                    Some("words"),
                ),
                nav(
                    t("Ứng dụng", "Apps"),
                    t("Game, nơi không gõ", "Games, where to stay off"),
                    Page::Apps,
                    Some("apps"),
                ),
                nav(
                    t("Giao diện", "Appearance"),
                    if s.english && s.material == 4 {
                        "Christmas"
                    } else {
                        material_picker::name(s, s.material)
                    },
                    Page::Appearance,
                    Some("appearance"),
                ),
                nav(
                    t("Hệ thống", "System"),
                    &update_text,
                    Page::System,
                    Some("power"),
                ),
                nav(t("Giới thiệu", "About"), version, Page::About, Some("info")),
            ],
        ),
        Page::Shortcuts => {
            let count = if s.shortcut_count.is_empty() {
                format!("{} {}", s.pairs.len(), tr(s, "mục", if s.pairs.len() == 1 { "item" } else { "items" }))
            } else {
                s.shortcut_count.clone()
            };
            let file_status = if s.value("shortcut_file_status").is_empty() {
                t(
                    "Lưu bảng ra file, hoặc nạp từ file",
                    "Save the list to a file, or load one",
                )
            } else {
                s.value("shortcut_file_status")
            };
            card_rows(
                l,
                s,
                selected,
                &mut y,
                "",
                vec![
                    toggle(
                        t("Bật gõ tắt", "Use shortcuts"),
                        t("Ví dụ: ko › không", "For example: ko › không"),
                        "shortcuts_enabled",
                    ),
                    nav(
                        t("Bảng gõ tắt", "Shortcut list"),
                        &count,
                        Page::ShortcutList,
                        None,
                    ),
                    Row {
                        title: t("Dùng ở máy khác", "Use on another computer"),
                        sub: file_status,
                        kind: KindRow::Two(
                            "load_shortcuts",
                            t("Nạp", "Load"),
                            "save_shortcuts",
                            t("Lưu", "Save"),
                        ),
                    },
                    toggle(
                        t(
                            "Tự viết hoa theo từ gõ tắt",
                            "Match the capitalization of shortcuts",
                        ),
                        "",
                        "match_shortcut_case",
                    ),
                    toggle(
                        t(
                            "Gõ tắt cả khi đang gõ tiếng Anh",
                            "Also use shortcuts in English mode",
                        ),
                        "",
                        "shortcuts_in_english",
                    ),
                ],
            );
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Gõ nhanh", "Quick typing"),
                vec![
                    toggle(
                        t(
                            "Phím đôi: cc › ch, gg › gi, nn › ng…",
                            "Double keys: cc › ch, gg › gi, nn › ng…",
                        ),
                        "",
                        "quick_typing",
                    ),
                    toggle(
                        t(
                            "Phụ âm đầu: f › ph, j › gi, w › qu",
                            "First consonants: f › ph, j › gi, w › qu",
                        ),
                        "",
                        "first_consonants",
                    ),
                    toggle(
                        t(
                            "Phụ âm cuối: g › ng, h › nh, k › ch",
                            "Last consonants: g › ng, h › nh, k › ch",
                        ),
                        "",
                        "last_consonants",
                    ),
                    toggle(
                        t(
                            "Viết hoa chữ cái đầu câu",
                            "Capitalize the first letter of sentences",
                        ),
                        t("Kể cả sau dấu ? và !", "Including after ? and !"),
                        "sentence_caps",
                    ),
                ],
            );
        }
        Page::Apps => {
            let mut rows = vec![plain(
                s.value("active_app_name"),
                s.value("input_path_reason"),
            )];
            if s.flag("app_known") {
                rows.push(choice(
                    t("Dùng ở đây", "Use here"),
                    "use_here",
                    vec![t("Gõ", "Type"), "Game", t("Tắt", "Off")],
                    s.app_use,
                ));
                if s.flag("per_app_mode") {
                    rows.push(choice(
                        t("Bảng mã ở đây", "Encoding here"),
                        "encoding_here",
                        vec!["Unicode", "TCVN3", "VNI Windows"],
                        s.encoding,
                    ));
                }
            }
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Đang gõ trong", "Typing in now"),
                rows,
            );
            text_color(
                l,
                [322, 104, 78, 34],
                s.value("input_path"),
                14.,
                500,
                TextAlignment::Right,
                words(l),
            );
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Theo từng ứng dụng", "Per app"),
                vec![
                    toggle(
                        t(
                            "Nhớ lựa chọn theo từng ứng dụng",
                            "Remember the choice per app",
                        ),
                        t(
                            "Tiếng Việt hay Anh, và bảng mã",
                            "Vietnamese or English, and the encoding",
                        ),
                        "per_app_mode",
                    ),
                    nav(
                        t("Chế độ game", "Game mode"),
                        s.value("game_count"),
                        Page::GameList,
                        None,
                    ),
                    nav(
                        t("Tắt EasyKey", "EasyKey off"),
                        s.value("off_count"),
                        Page::OffList,
                        None,
                    ),
                ],
            );
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Thông báo", "Notices"),
                vec![
                    toggle(
                        t(
                            "Hiện thông báo khi chuyển Việt/Anh",
                            "Show a notice when switching",
                        ),
                        "",
                        "switch_notice",
                    ),
                    toggle(
                        t(
                            "Phát âm thanh khi chuyển và báo tin",
                            "Sounds when switching and for notices",
                        ),
                        "",
                        "sounds",
                    ),
                ],
            );
        }
        Page::Appearance => {
            text_color(
                l,
                [40, y, 360, 19],
                t("Chất liệu", "Material"),
                12.,
                500,
                TextAlignment::Left,
                ground_ink(l),
            );
            y += 25;
            card::draw(l, [24, y, 392, 123]);
            material_picker::draw(l, s, y + 17);
            y += 137;
            card_rows(
                l,
                s,
                selected,
                &mut y,
                "",
                vec![
                    choice(
                        t("Sáng hay tối", "Light or dark"),
                        "color_mode",
                        vec![t("Tự động", "Auto"), t("Sáng", "Light"), t("Tối", "Dark")],
                        s.color_mode,
                    ),
                    choice(
                        t("Ngôn ngữ", "Language"),
                        "ui_language",
                        vec![t("Tự động", "Auto"), "Tiếng Việt", "English"],
                        s.language,
                    ),
                ],
            );
        }
        Page::System => {
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Khởi động", "Startup"),
                vec![
                    toggle(
                        t("Chạy cùng Windows", "Start with Windows"),
                        "",
                        "start_with_windows",
                    ),
                    toggle(
                        t("Chạy với quyền Admin", "Run as administrator"),
                        t(
                            "Để gõ được trong ứng dụng chạy quyền Admin",
                            "To type in apps that run as administrator",
                        ),
                        "run_as_admin",
                    ),
                    toggle(
                        t(
                            "Tự chọn EasyKey làm bàn phím",
                            "Choose EasyKey as the keyboard",
                        ),
                        t(
                            "ENG và VIE của Windows đi theo chế độ gõ",
                            "ENG and VIE of Windows follow the mode",
                        ),
                        "choose_keyboard",
                    ),
                    toggle(
                        t(
                            "Hiện icon EasyKey ở khay",
                            "Show the EasyKey icon in the tray",
                        ),
                        t(
                            "Khi tắt, mở EasyKey từ Start menu hoặc desktop",
                            "When off, open EasyKey from the Start menu or the desktop",
                        ),
                        "tray_icon",
                    ),
                    toggle(
                        t("Shortcut trên desktop", "Shortcut on the desktop"),
                        "",
                        "on_desktop",
                    ),
                    toggle(
                        t(
                            "Cảnh báo khi bộ gõ khác đang chạy",
                            "Warn when another Vietnamese keyboard runs",
                        ),
                        "",
                        "warn_other_ime",
                    ),
                ],
            );
            let version_text = format!("{} {}", t("Phiên bản", "Version"), version);
            let mut rows = Vec::new();
            if !s.version.is_empty() {
                rows.push(Row {
                    title: "",
                    sub: "",
                    kind: KindRow::Update,
                });
            }
            rows.push(action(
                &version_text,
                s.value("update_status"),
                "check_updates",
                t("Kiểm tra cập nhật", "Check for updates"),
            ));
            rows.push(toggle(
                t("Tự kiểm tra bản mới", "Check for updates automatically"),
                t("Lúc mở và mỗi 6 giờ", "At startup and every 6 hours"),
                "auto_update",
            ));
            if s.flag("auto_update") {
                rows.push(toggle(
                    t("Tự cài bản mới", "Install updates automatically"),
                    t("Khi bạn không dùng máy", "While you are not using the PC"),
                    "install_updates",
                ));
            }
            card_rows(l, s, selected, &mut y, t("Cập nhật", "Updates"), rows);
            if s.flag("legacy_found") || s.flag("legacy_imported") {
                card_rows(
                    l,
                    s,
                    selected,
                    &mut y,
                    "EasyKey Legacy",
                    vec![action(
                        t("Mang cài đặt cũ sang", "Bring your old settings"),
                        if s.flag("legacy_imported") {
                            t("Đã mang sang", "Done")
                        } else {
                            t(
                                "Kiểu gõ, bảng gõ tắt, lựa chọn theo ứng dụng",
                                "Input method, shortcuts, choices for each app",
                            )
                        },
                        "legacy",
                        if s.flag("legacy_imported") {
                            t("Hoàn tác", "Undo")
                        } else {
                            t("Xem trước", "Preview")
                        },
                    )],
                );
            }
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Đặt lại", "Reset"),
                vec![action(
                    t(
                        "Đưa mọi cài đặt về mặc định",
                        "Reset all settings to defaults",
                    ),
                    t("Bảng gõ tắt vẫn được giữ", "Your shortcut list is kept"),
                    "reset",
                    t("Đặt lại", "Reset"),
                )],
            );
        }
        Page::Advanced => {
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Khi gõ", "While typing"),
                vec![
                    toggle(
                        t("Gõ thông minh", "Smart typing"),
                        t(
                            "Chỉ bỏ dấu khi đúng chính tả",
                            "Adds marks only to valid words",
                        ),
                        "smart_typing",
                    ),
                    toggle(
                        t("Esc trả lại phím vừa gõ", "Esc puts back the keys typed"),
                        t("Ví dụ: việt › vieetj", "For example: việt › vieetj"),
                        "esc_restore",
                    ),
                ],
            );
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Dấu và chế độ", "Marks and modes"),
                vec![
                    toggle(
                        t("Dấu kiểu mới: hoà, thuý", "Modern marks: hoà, thuý"),
                        "",
                        "modern_marks",
                    ),
                    toggle(
                        t("Đặt dấu tự do", "Free mark placement"),
                        t(
                            "Cho phép gõ dấu xa nguyên âm",
                            "Allows mark keys away from the vowel",
                        ),
                        "free_mark",
                    ),
                    toggle(
                        t(
                            "Chỉ dùng 2 chế độ Anh và Việt",
                            "Only 2 modes (English and Vietnamese)",
                        ),
                        t("Bỏ chế độ Anh-Việt", "Leaves out Mixed"),
                        "only_two_modes",
                    ),
                    toggle(
                        t("Unicode tổ hợp", "Unicode combining"),
                        t(
                            "Cho phần mềm cần dấu rời khỏi chữ",
                            "For programs that need separate marks",
                        ),
                        "combining_marks",
                    ),
                ],
            );
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Chuyển mã", "Convert text"),
                vec![action(
                    t("Phím chuyển mã nhanh", "Convert keys"),
                    t(
                        "Đổi chữ vừa sao chép sang Unicode để dán",
                        "Turns the copied text into Unicode, to paste",
                    ),
                    "convert_keys",
                    if s.convert_keys.is_empty() {
                        t("Đặt", "Set")
                    } else {
                        t("Đổi", "Change")
                    },
                )],
            );
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Chính tả", "Spelling"),
                vec![action(
                    t(
                        "Gạch đỏ chính tả của Windows",
                        "Windows spell-check underlines",
                    ),
                    t(
                        "Mở trang chính tả trong cài đặt Windows",
                        "Opens the spelling page in Windows settings",
                    ),
                    "open_spelling",
                    t("Mở", "Open"),
                )],
            );
        }
        Page::Words => {
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Đoán Việt hay Anh", "Vietnamese or English"),
                vec![
                    toggle(
                        t(
                            "Sửa lại từ trước khi đã rõ",
                            "Correct the word before once it is clear",
                        ),
                        t("Ví dụ: its khi › ít khi", "For example: its khi › ít khi"),
                        "correct_previous",
                    ),
                    toggle(
                        t(
                            "Nhớ từ bạn trả lại bằng Esc",
                            "Remember words you take back with Esc",
                        ),
                        t(
                            "Lần sau ưu tiên giữ tiếng Anh",
                            "Keeps them English next time",
                        ),
                        "learn_corrections",
                    ),
                    nav(
                        t("Từ đã nhớ", "Remembered words"),
                        s.value("learned_count"),
                        Page::LearnedList,
                        None,
                    ),
                ],
            );
            let mut rows = vec![
                toggle(
                    t("Dùng danh sách từ riêng", "Use your own word list"),
                    t(
                        "Tên riêng, thuật ngữ, từ mượn",
                        "Names, jargon, borrowed words",
                    ),
                    "private_words",
                ),
                nav(
                    t("Danh sách từ riêng", "Your own word list"),
                    s.value("word_count"),
                    Page::WordList,
                    None,
                ),
            ];
            if !s.value("word_problem").is_empty() {
                rows.push(Row {
                    title: s.value("word_problem"),
                    sub: "",
                    kind: KindRow::Problem,
                });
            }
            rows.push(action(
                t("Tệp trên máy này", "Files on this computer"),
                t("Không gửi đi đâu", "Never leaves this computer"),
                "open_word_folder",
                t("Mở thư mục", "Open folder"),
            ));
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Từ riêng của bạn", "Your own words"),
                rows,
            );
        }
        Page::About => {
            card_rows(
                l,
                s,
                selected,
                &mut y,
                t("Về EasyKey", "About EasyKey"),
                vec![
                    plain(
                        "EasyKey",
                        t(
                            "Bộ gõ tiếng Việt cho Windows",
                            "A Vietnamese keyboard for Windows",
                        ),
                    ),
                    plain("© 2026 Cino", ""),
                ],
            );
            text(
                l,
                [318, 104, 84, 46],
                version,
                14.,
                400,
                TextAlignment::Right,
                true,
            );
            text_color(
                l,
                [40, y, 360, 19],
                t("Liên kết", "Links"),
                12.,
                500,
                TextAlignment::Left,
                ground_ink(l),
            );
            y += 25;
            card::draw(l, [24, y, 392, 139]);
            for (i, (name, value, action)) in [
                ("App portal", "app.cino.work", "open_portal"),
                ("GitHub", "iamcino/EasyKey", "open_github"),
                ("GitLab", "cino-group/easykey", "open_gitlab"),
            ]
            .into_iter()
            .enumerate()
            {
                material_row::draw(
                    l,
                    [24, y + 3 + i as i32 * 44, 392, 44],
                    name,
                    value,
                    Some("link"),
                    None,
                    false,
                    command(action),
                    i < 2,
                );
                let bytes = match i {
                    0 => {
                        if s.dark {
                            include_bytes!("../../../../../assets/links/portal-dark.png").as_slice()
                        } else {
                            include_bytes!("../../../../../assets/links/portal-light.png")
                                .as_slice()
                        }
                    }
                    1 => {
                        if s.dark {
                            include_bytes!("../../../../../assets/links/github-dark.png").as_slice()
                        } else {
                            include_bytes!("../../../../../assets/links/github-light.png")
                                .as_slice()
                        }
                    }
                    _ => include_bytes!("../../../../../assets/links/gitlab.png").as_slice(),
                };
                image(l, [40, y + 16 + i as i32 * 44, 18, 18], bytes);
            }
        }
        _ => {}
    }
}
