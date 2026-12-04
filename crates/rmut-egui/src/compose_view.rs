//! The compose menu in the modern look: the draft's headers as a form
//! whose rows open the same prompts as their keys, the attachments as
//! cards, and the menu's commands as buttons with Send the primary
//! one. Everything here sends the keys mutt's compose menu takes, so
//! nothing is reachable only by mouse.

use std::fmt::Write as _;

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, RichText, Sense, Stroke,
};
use rmut_front::compose::EntryKind;

use crate::app::{Gui, Mode};
use crate::look::{ICONS, Look, icon};

/// The key a header row's prompt is on.
fn key_for(header: &str) -> Option<&'static str> {
    Some(match header {
        "From" => "F",
        "To" => "t",
        "Cc" => "c",
        "Bcc" => "b",
        "Subject" => "s",
        "Fcc" => "f",
        "Security" => "p",
        "Markdown" => "M",
        _ => return None,
    })
}

fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

/// A card: the raised surface, a hairline, rounded corners.
fn card(look: &Look) -> Frame {
    Frame::new()
        .fill(look.raised)
        .stroke(Stroke::new(1.0, look.border))
        .corner_radius(CornerRadius::same((look.radius * 1.5) as u8))
        .inner_margin(Margin::same(12))
}

/// A button in the look: the accent fill for the primary one.
fn button(
    ui: &mut egui::Ui,
    look: &Look,
    text: &str,
    keys: &str,
    primary: bool,
    size: f32,
) -> bool {
    let label = RichText::new(format!("{text}  {keys}")).size(size * 0.95);
    let button = match primary {
        true => egui::Button::new(label.color(look.on_accent)).fill(look.accent),
        false => egui::Button::new(label.color(look.text)),
    };
    ui.add(button.corner_radius(CornerRadius::same(look.radius as u8)))
        .clicked()
}

/// Draw the compose menu as a form; what was clicked is sent as keys.
pub fn draw(gui: &mut Gui, ui: &mut egui::Ui, look: &Look, size: f32) {
    let Mode::Compose { sel } = gui.mode else {
        return;
    };
    let headers = gui.compose_header_lines();
    let entries = rmut_front::compose::entry_infos(&gui.session);
    let mut keys: Option<String> = None;
    let mut select: Option<usize> = None;
    let width = ui.available_width().min(820.0);
    let margin = ((ui.available_width() - width) / 2.0).max(0.0);
    ui.add_space(look.space[2]);
    ui.horizontal(|ui| {
        ui.add_space(margin);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = look.space[1];
            // The headers: each row opens its prompt.
            card(look).show(ui, |ui| {
                ui.set_width(width - 24.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (name, value) in &headers {
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), (size * 2.0).round()),
                        Sense::click(),
                    );
                    let painter = ui.painter();
                    if response.hovered() {
                        painter.rect_filled(
                            rect,
                            CornerRadius::same(look.radius as u8),
                            look.sunken,
                        );
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let mid = rect.center().y;
                    let label = painter.layout_no_wrap(
                        name.to_string(),
                        FontId::proportional(size * 0.9),
                        look.weak,
                    );
                    painter.galley(
                        egui::pos2(
                            rect.left() + 90.0 - label.size().x,
                            mid - label.size().y / 2.0,
                        ),
                        label,
                        look.weak,
                    );
                    let (text, color) = match value.trim().is_empty() {
                        true => ("add…".to_string(), look.weak.gamma_multiply(0.7)),
                        false => (value.clone(), look.text),
                    };
                    let mut job = egui::text::LayoutJob {
                        wrap: egui::text::TextWrapping {
                            max_width: (rect.width() - 140.0).max(1.0),
                            max_rows: 1,
                            break_anywhere: true,
                            overflow_character: Some('…'),
                        },
                        ..Default::default()
                    };
                    let font = match (*name == "Subject", look.faces) {
                        (true, true) => {
                            FontId::new(size, FontFamily::Name(crate::look::BOLD.into()))
                        }
                        _ => FontId::proportional(size),
                    };
                    job.append(
                        &text,
                        0.0,
                        egui::TextFormat {
                            font_id: font,
                            color,
                            ..Default::default()
                        },
                    );
                    let value_g = painter.layout_job(job);
                    painter.galley(
                        egui::pos2(rect.left() + 104.0, mid - value_g.size().y / 2.0),
                        value_g,
                        color,
                    );
                    if response.hovered() && look.faces {
                        let g = painter.layout_no_wrap(
                            icon::PENCIL.into(),
                            icon_font(size * 0.9),
                            look.accent,
                        );
                        painter.galley(
                            egui::pos2(rect.right() - g.size().x - 8.0, mid - g.size().y / 2.0),
                            g,
                            look.accent,
                        );
                    }
                    let key = key_for(name);
                    let accessible = format!("{name}: {value}");
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, key.is_some(), &accessible)
                    });
                    if response.clicked()
                        && let Some(key) = key
                    {
                        keys = Some(key.to_string());
                    }
                }
            });
            // The attachments, a card each.
            for (i, entry) in entries.iter().enumerate() {
                let selected = i == sel;
                let frame =
                    card(look)
                        .inner_margin(Margin::symmetric(12, 8))
                        .fill(match selected {
                            true => look.accent.gamma_multiply(0.18),
                            false => look.raised,
                        });
                let response = frame
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        ui.horizontal(|ui| {
                            let glyph = match entry.kind {
                                EntryKind::Body => icon::DRAFT,
                                EntryKind::Original => icon::ENVELOPE,
                                EntryKind::File => icon::PAPERCLIP,
                            };
                            if look.faces {
                                ui.label(
                                    RichText::new(glyph)
                                        .font(icon_font(size * 1.2))
                                        .color(look.accent),
                                );
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let title = match entry.kind {
                                    EntryKind::Body => "Message text".to_string(),
                                    EntryKind::Original => format!("{} (forwarded)", entry.name),
                                    EntryKind::File => entry.name.clone(),
                                };
                                ui.label(RichText::new(title).color(look.text).size(size));
                                let mut detail = format!("{} · {}", entry.mime, entry.size);
                                if let Some(name) = &entry.send_as {
                                    let _ = write!(detail, " · sent as {name}");
                                }
                                if let Some(d) = &entry.description {
                                    let _ = write!(detail, " · {d}");
                                }
                                let color = match entry.missing {
                                    true => look.error,
                                    false => look.weak,
                                };
                                ui.label(RichText::new(detail).color(color).size(size * 0.85));
                            });
                            if entry.kind == EntryKind::File {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let mark = |ui: &mut egui::Ui, on: bool, text: &str| {
                                            let fill = match on {
                                                true => look.accent.gamma_multiply(0.25),
                                                false => Color32::TRANSPARENT,
                                            };
                                            ui.add(
                                                egui::Button::new(
                                                    RichText::new(text).size(size * 0.8),
                                                )
                                                .fill(fill)
                                                .corner_radius(CornerRadius::same(4)),
                                            )
                                            .clicked()
                                        };
                                        if mark(ui, entry.unlink, "delete after sending  u") {
                                            select = Some(i);
                                            keys = Some("u".into());
                                        }
                                        if mark(ui, entry.inline, "inline  Ctrl+D") {
                                            select = Some(i);
                                            keys = Some("<ctrl+d>".into());
                                        }
                                    },
                                );
                            }
                        });
                    })
                    .response
                    .interact(Sense::click());
                if response.clicked() && select.is_none() {
                    select = Some(i);
                }
                if response.double_clicked() {
                    select = Some(i);
                    keys = Some("<enter>".into());
                }
            }
            // The menu's commands.
            ui.add_space(look.space[1]);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = look.space[1];
                if button(ui, look, "Send", "y", true, size) {
                    keys = Some("y".into());
                }
                if button(ui, look, "Edit message", "e", false, size) {
                    keys = Some("e".into());
                }
                if button(ui, look, "Attach file", "a", false, size) {
                    keys = Some("a".into());
                }
                if entries.get(sel).is_some_and(|e| e.kind == EntryKind::File)
                    && button(ui, look, "Detach", "D", false, size)
                {
                    keys = Some("D".into());
                }
                if button(ui, look, "Postpone", "P", false, size) {
                    keys = Some("P".into());
                }
                if button(ui, look, "Cancel", "q", false, size) {
                    keys = Some("q".into());
                }
            });
        });
    });
    if let Some(i) = select
        && let Mode::Compose { sel } = &mut gui.mode
    {
        *sel = i;
    }
    if let Some(keys) = keys {
        gui.click(&keys);
    }
}
