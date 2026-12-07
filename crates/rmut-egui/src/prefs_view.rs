//! The Preferences window in the modern look: sections down the left
//! (appearance, reading, compose, keys), the settings of the one chosen
//! on the right, and under appearance a preview painted with the look
//! the choices make. Apply and Save do what the classic dialog's do.
//! Keys lists the bindings in force; they are the muttrc's to change.

use eframe::egui::{self, CornerRadius, FontId, RichText, Stroke, Vec2};
use rmut_core::config::{Appearance, GuiLayout, GuiLook};

use crate::app::{EditorMode, Gui, Prefs};
use crate::look::{Look, icon};

/// What the buttons asked for.
#[derive(Default)]
pub struct Asked {
    pub reset: bool,
    pub close: bool,
    /// R138: a setting's name clicked: its entry in the help.
    pub help: Option<&'static str>,
}

/// A row's setting in the help's reference (R138), by the row's name.
pub(crate) fn doc_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "Look" => "ref-window-configuration#look",
        "Colors" => "ref-window-configuration#appearance",
        "" | "Background" | "Foreground" => "ref-window-configuration#background",
        "Layout" => "ref-window-configuration#layout",
        "Text size" => "ref-window-configuration#size",
        "Window" => "ref-window-the-window#window",
        "Font file" => "ref-window-configuration#font",
        "Message text" | "Body" => "ref-window-configuration#proportional",
        "Images" => "ref-window-configuration#inline-images",
        "HTML" => "ref-window-configuration#html",
        "Editor" => "ref-window-configuration#editor",
        "Terminal" => "ref-window-configuration#terminal",
        _ => return None,
    })
}

thread_local! {
    /// The help a row's name asked for this frame.
    static HELP_ASKED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// A setting's name, a link to its entry in the help where it has one.
pub(crate) fn setting_name(ui: &mut egui::Ui, look: &Look, name: &str, width: f32) {
    let text = RichText::new(name).color(look.weak);
    let Some(doc) = doc_of(name).filter(|_| !name.is_empty()) else {
        ui.add_sized([width, 22.0], egui::Label::new(text));
        return;
    };
    let clicked = ui
        .add_sized(
            [width, 22.0],
            egui::Label::new(text).sense(egui::Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::Help)
        .on_hover_text("this setting in the help")
        .clicked();
    if clicked {
        HELP_ASKED.with(|h| h.set(Some(doc)));
    }
}

/// The help a setting's name asked for since the last call.
pub(crate) fn take_help_asked() -> Option<&'static str> {
    HELP_ASKED.with(|h| h.take())
}

/// The look the dialog's choices would give, for the preview.
fn previewed(gui: &Gui, prefs: &Prefs, system_dark: Option<bool>) -> Look {
    let mut config = gui.session.config.clone();
    config.gui.look = Some(
        match prefs.look {
            GuiLook::Modern => "modern",
            GuiLook::Classic => "classic",
        }
        .into(),
    );
    config.gui.appearance = Some(
        match prefs.appearance {
            Appearance::System => "system",
            Appearance::Dark => "dark",
            Appearance::Light => "light",
        }
        .into(),
    );
    let canvas = prefs
        .custom_colors
        .then_some((prefs.background, prefs.foreground));
    let mut look = Look::of(&config, system_dark, canvas);
    look.faces = true;
    look
}

/// A few rows of mail and a quote, painted in `look`.
fn preview(ui: &mut egui::Ui, look: &Look, size: f32) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 150.0),
        egui::Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        CornerRadius::same((look.radius * 1.5) as u8),
        look.canvas,
        Stroke::new(1.0, look.border),
        egui::StrokeKind::Inside,
    );
    let rows: [(&str, &str, &str, bool, bool); 3] = [
        ("Jane Doe", "Lunch on Friday?", "12:40", true, false),
        ("Sam Lee", "Re: Quarterly report", "Tue", false, true),
        ("Photo Club", "Photos from the trip", "3 Mar", false, false),
    ];
    let row_h = size * 2.0;
    for (i, (from, subject, date, unread, selected)) in rows.iter().enumerate() {
        let top = rect.top() + 8.0 + i as f32 * row_h;
        let row = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 6.0, top),
            egui::vec2(rect.width() - 12.0, row_h - 2.0),
        );
        if *selected {
            painter.rect_filled(
                row,
                CornerRadius::same(look.radius as u8),
                look.accent.gamma_multiply(0.22),
            );
        }
        let mid = row.center().y;
        if *unread {
            painter.circle_filled(egui::pos2(row.left() + 10.0, mid), 3.5, look.unread);
        }
        let font = FontId::proportional(size * 0.9);
        painter.text(
            egui::pos2(row.left() + 22.0, mid),
            egui::Align2::LEFT_CENTER,
            *from,
            font.clone(),
            look.text,
        );
        painter.text(
            egui::pos2(row.left() + 130.0, mid),
            egui::Align2::LEFT_CENTER,
            *subject,
            font.clone(),
            look.text,
        );
        painter.text(
            egui::pos2(row.right() - 8.0, mid),
            egui::Align2::RIGHT_CENTER,
            *date,
            FontId::proportional(size * 0.8),
            look.weak,
        );
    }
    let quote_top = rect.top() + 8.0 + 3.0 * row_h + 4.0;
    for (d, line) in ["> can we move it to Friday?", ">> and bring the slides"]
        .iter()
        .enumerate()
    {
        let y = quote_top + d as f32 * size * 1.4;
        for k in 0..=d {
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 18.0 + k as f32 * 6.0, y),
                    egui::vec2(3.0, size * 1.2),
                ),
                CornerRadius::same(2),
                look.quotes[k % 4],
            );
        }
        painter.text(
            egui::pos2(rect.left() + 34.0, y + size * 0.6),
            egui::Align2::LEFT_CENTER,
            *line,
            FontId::monospace(size * 0.85),
            look.quotes[d % 4],
        );
    }
}

/// The window's size: width and height, the first run's size to pick,
/// and Maximize. Hidden under a host, whose window it is not; a
/// maximized window says so instead.
pub(crate) fn window_row(
    ui: &mut egui::Ui,
    prefs: &mut Prefs,
    info: &egui::ViewportInfo,
    zoom: f32,
) {
    if info.maximized.unwrap_or(false) || info.fullscreen.unwrap_or(false) {
        ui.label("maximized: restore the window to size it here");
        return;
    }
    let (Some(size), Some(edit)) = (prefs.window_size, prefs.window_size_edit.as_mut()) else {
        return;
    };
    // No bigger than the room the first frame would fit it to.
    let room = info
        .monitor_size
        .map_or(Vec2::splat(8000.0), |m| (m * zoom * 0.95).floor());
    let mut held = false;
    ui.vertical(|ui| {
        for (value, max, min, what) in [
            (&mut edit.x, room.x, 480.0, "wide"),
            (&mut edit.y, room.y, 320.0, "high"),
        ] {
            *value = value.clamp(min, max.max(min));
            let slider = ui.add(
                egui::Slider::new(value, min..=max.max(min))
                    .step_by(1.0)
                    .text(what),
            );
            held |= slider.dragged() || slider.has_focus();
        }
        ui.horizontal(|ui| {
            if let Some(monitor) = info.monitor_size.map(|m| m * zoom)
                && ui
                    .button("Default")
                    .on_hover_text("most of the screen, as a first run opens")
                    .clicked()
            {
                *edit = crate::geometry::first_size(monitor).round();
            }
            // The whole screen is the desktop's to give: a window
            // asking for nearly all of it is maximized anyway (GNOME's
            // auto-maximize).
            if ui
                .button("Maximize")
                .on_hover_text("the whole screen; remembered as maximized")
                .clicked()
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        });
    });
    // Let go: the window takes the size.
    if !held && *edit != size {
        prefs.window_size = Some(*edit);
    }
}

/// The settings of one row: its name on the left, the control right.
fn setting(ui: &mut egui::Ui, look: &Look, name: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        setting_name(ui, look, name, 130.0);
        control(ui);
    });
}

/// One group of the Keys section: its heading and its rows of keys,
/// name and what it does.
struct KeyGroup {
    heading: &'static str,
    rows: Vec<(String, String, String)>,
}

/// The bindings in force, narrowed by `filter`: the index's, the
/// pager's own, and the window's shortcuts.
fn key_groups(gui: &Gui, filter: &str) -> Vec<KeyGroup> {
    use rmut_front::palette::{Pick, Scope, matches};
    let bound = |e: &rmut_front::palette::Entry| {
        (e.keys.clone(), e.name.to_string(), e.describe.to_string())
    };
    let index = matches(&gui.keymap, filter, Scope::Index, &[])
        .into_iter()
        .filter(|e| !e.keys.is_empty())
        .map(|e| bound(&e))
        .collect();
    let pager = matches(&gui.keymap, filter, Scope::Pager, &[])
        .into_iter()
        .filter(|e| matches!(e.pick, Pick::Pager(_)) && !e.keys.is_empty())
        .map(|e| bound(&e))
        .collect();
    let palette = rmut_front::palette::Extra {
        name: "command-palette",
        describe: "find any command by name and run it",
        keys: "Ctrl+Shift+P",
    };
    let window: Vec<_> = std::iter::once(palette)
        .chain(crate::app::WINDOW_ENTRIES)
        .filter(|e| !e.keys.is_empty())
        .collect();
    let window = matches(&gui.keymap, filter, Scope::Other, &window)
        .into_iter()
        .map(|e| bound(&e))
        .collect();
    vec![
        KeyGroup {
            heading: "Index",
            rows: index,
        },
        KeyGroup {
            heading: "Message",
            rows: pager,
        },
        KeyGroup {
            heading: "Window",
            rows: window,
        },
    ]
}

/// Keys on keycaps, in a column `width` wide.
fn keycaps(ui: &mut egui::Ui, look: &Look, keys: &str, width: f32) {
    let size = 12.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, size * 1.7), egui::Sense::hover());
    let mut x = rect.left();
    for key in keys.split_whitespace() {
        let g = ui
            .painter()
            .layout_no_wrap(key.to_string(), FontId::monospace(size), look.text);
        let cap = egui::Rect::from_min_size(
            egui::pos2(x, rect.center().y - g.size().y / 2.0 - 2.0),
            g.size() + egui::vec2(10.0, 4.0),
        );
        if cap.right() > rect.right() {
            break;
        }
        ui.painter().rect(
            cap,
            CornerRadius::same(4),
            look.sunken,
            Stroke::new(1.0, look.border),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .galley(cap.min + egui::vec2(5.0, 2.0), g, look.text);
        x = cap.right() + 4.0;
    }
}

/// The Keys section: a filter, then the groups.
fn keys_section(ui: &mut egui::Ui, look: &Look, filter: &mut String, groups: &[KeyGroup]) {
    ui.horizontal(|ui| {
        if look.faces {
            ui.label(
                RichText::new(icon::SEARCH)
                    .font(FontId::new(
                        14.0,
                        egui::FontFamily::Name(crate::look::ICONS.into()),
                    ))
                    .color(look.weak),
            );
        }
        ui.add(
            egui::TextEdit::singleline(filter)
                .hint_text("find a key or a command")
                .desired_width(320.0),
        );
    });
    ui.label(
        RichText::new(
            "Keys are bound in [keys.index] and [keys.pager] of the configuration, \
             or with bind and macro at the : prompt; what is shown here is what \
             they come to.",
        )
        .color(look.weak)
        .size(12.0),
    );
    // A height of its own: inside the dialog's row it would otherwise
    // take the row's, a line or two.
    egui::ScrollArea::vertical()
        .min_scrolled_height(340.0)
        .max_height(340.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for group in groups {
                if group.rows.is_empty() {
                    continue;
                }
                ui.add_space(look.space[1]);
                ui.label(RichText::new(group.heading).color(look.accent).size(14.0));
                for (keys, name, describe) in &group.rows {
                    ui.horizontal(|ui| {
                        keycaps(ui, look, keys, 120.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(140.0, 18.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(140.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(name.as_str()).color(look.text).size(12.5),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(describe.as_str()).color(look.weak).size(12.5),
                            )
                            .truncate(),
                        );
                    });
                }
            }
            if groups.iter().all(|g| g.rows.is_empty()) {
                ui.label(RichText::new("No key matches.").color(look.weak));
            }
        });
}

/// Draw the window; the caller does what the buttons asked.
pub fn draw(gui: &mut Gui, root: &mut egui::Ui, look: &Look) -> (Asked, bool) {
    let mut asked = Asked::default();
    let system_dark = root.ctx().system_theme().map(|t| t == egui::Theme::Dark);
    let preview_look = gui.prefs.as_ref().map(|p| previewed(gui, p, system_dark));
    let hosted = gui.hosted;
    let info = root.ctx().input(|i| i.viewport().clone());
    let zoom = root.ctx().zoom_factor();
    let groups = match gui.prefs.as_ref() {
        Some(p) if p.section == 3 => key_groups(gui, &p.keys_filter),
        _ => Vec::new(),
    };
    let response = egui::Modal::new(egui::Id::unique("prefs")).show(root.ctx(), |ui| {
        ui.set_width(720.0);
        let Some(prefs) = gui.prefs.as_mut() else {
            return;
        };
        ui.horizontal(|ui| {
            // The sections.
            ui.vertical(|ui| {
                ui.set_width(150.0);
                ui.label(RichText::new("Preferences").size(17.0).color(look.text));
                ui.add_space(look.space[2]);
                for (i, (glyph, name)) in [
                    (icon::GEAR, "Appearance"),
                    (icon::ENVELOPE_OPEN, "Reading"),
                    (icon::PENCIL, "Compose"),
                    (icon::KEYBOARD, "Keys"),
                ]
                .iter()
                .enumerate()
                {
                    let mut job = egui::text::LayoutJob::default();
                    if look.faces {
                        job.append(
                            glyph,
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::new(
                                    14.0,
                                    egui::FontFamily::Name(crate::look::ICONS.into()),
                                ),
                                color: look.accent,
                                ..Default::default()
                            },
                        );
                        job.append("  ", 0.0, egui::TextFormat::default());
                    }
                    job.append(
                        name,
                        0.0,
                        egui::TextFormat {
                            color: look.text,
                            ..Default::default()
                        },
                    );
                    if ui.selectable_label(prefs.section == i, job).clicked() {
                        prefs.section = i;
                    }
                }
            });
            ui.separator();
            // The section's settings.
            ui.vertical(|ui| {
                ui.set_width(540.0);
                ui.spacing_mut().item_spacing.y = look.space[1];
                match prefs.section {
                    0 => {
                        setting(ui, look, "Look", |ui| {
                            ui.radio_value(&mut prefs.look, GuiLook::Modern, "Modern");
                            ui.radio_value(&mut prefs.look, GuiLook::Classic, "Classic (terminal)");
                        });
                        setting(ui, look, "Colors", |ui| {
                            ui.add_enabled_ui(!prefs.custom_colors, |ui| {
                                ui.radio_value(&mut prefs.appearance, Appearance::System, "System");
                                ui.radio_value(&mut prefs.appearance, Appearance::Dark, "Dark");
                                ui.radio_value(&mut prefs.appearance, Appearance::Light, "Light");
                            });
                        });
                        setting(ui, look, "", |ui| {
                            ui.checkbox(&mut prefs.custom_colors, "My own background and text");
                            if prefs.custom_colors {
                                ui.color_edit_button_srgba(&mut prefs.background);
                                ui.color_edit_button_srgba(&mut prefs.foreground);
                            }
                        });
                        setting(ui, look, "Layout", |ui| {
                            ui.radio_value(
                                &mut prefs.layout,
                                GuiLayout::Split,
                                "Message beside the list",
                            );
                            ui.radio_value(&mut prefs.layout, GuiLayout::Classic, "In its place");
                        });
                        setting(ui, look, "Text size", |ui| {
                            ui.add(
                                egui::Slider::new(&mut prefs.size, 8.0..=32.0)
                                    .suffix(" pt")
                                    .text("points"),
                            );
                        });
                        if !hosted {
                            setting(ui, look, "Window", |ui| {
                                window_row(ui, prefs, &info, zoom);
                            });
                        }
                        setting(ui, look, "Font file", |ui| {
                            let typed = ui.add(
                                egui::TextEdit::singleline(&mut prefs.font_edit)
                                    .hint_text("empty: the bundled faces"),
                            );
                            // Taken on Enter or on leaving the box.
                            if typed.lost_focus() {
                                prefs.font.clone_from(&prefs.font_edit);
                            }
                        });
                        ui.add_space(look.space[1]);
                        if let Some(preview_look) = &preview_look {
                            preview(ui, preview_look, 13.0);
                        }
                    }
                    1 => {
                        setting(ui, look, "Message text", |ui| {
                            ui.checkbox(&mut prefs.proportional, "proportional face for prose");
                        });
                        setting(ui, look, "Images", |ui| {
                            ui.checkbox(&mut prefs.inline_images, "pictures inline in the message");
                        });
                        setting(ui, look, "HTML", |ui| {
                            ui.checkbox(&mut prefs.html_text, "render text/html as text");
                        });
                    }
                    3 => keys_section(ui, look, &mut prefs.keys_filter, &groups),
                    _ => {
                        setting(ui, look, "Editor", |ui| {
                            for (mode, label) in [
                                (EditorMode::External, "$EDITOR in a terminal"),
                                (EditorMode::Builtin, "built-in text box"),
                                (EditorMode::Nvim, "embedded Neovim"),
                            ] {
                                ui.radio_value(&mut prefs.editor, mode, label);
                            }
                        });
                        setting(ui, look, "Terminal", |ui| {
                            let typed = ui.add(
                                egui::TextEdit::singleline(&mut prefs.terminal_edit)
                                    .hint_text("$TERMINAL, else foot/alacritty/kitty/xterm"),
                            );
                            if typed.lost_focus() {
                                prefs.terminal.clone_from(&prefs.terminal_edit);
                            }
                        });
                    }
                }
            });
        });
        ui.add_space(look.space[2]);
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .button("Reset to defaults")
                .on_hover_text("the built-in settings, at once")
                .clicked()
            {
                asked.reset = true;
            }
            ui.label(
                RichText::new("Changes take effect at once and are kept when this closes.")
                    .color(look.weak)
                    .size(12.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Close").color(look.on_accent))
                            .fill(look.accent)
                            .min_size(egui::vec2(80.0, 0.0)),
                    )
                    .clicked()
                {
                    asked.close = true;
                }
            });
        });
    });
    let should_close = response.should_close();
    asked.help = take_help_asked();
    (asked, should_close)
}
