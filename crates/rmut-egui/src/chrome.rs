//! The modern look's chrome around the mail: the key hints as chips,
//! the footer, the busy bar, notes as toasts and the prompt as a
//! command bar. The classic look keeps mutt's text lines instead
//! (`paint.rs`). What is shown comes from the same places as there:
//! the help tables, the session's counts, the message line.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, RichText, Sense, Stroke,
};

use crate::app::{Gui, Mode, Prompt};
use crate::look::{Look, icon};

/// How long a note stays before it fades.
const TOAST_FOR: Duration = Duration::from_secs(4);
/// How long the fade takes.
const FADE: Duration = Duration::from_millis(400);

/// One key hint: the key as it reads, what it does, and the key
/// sequence a click sends.
#[derive(Debug, PartialEq, Eq)]
pub struct Hint {
    pub key: String,
    pub label: String,
    pub send: Option<String>,
}

/// mutt's help line ("q:Quit d:Del j/k:Move") as hints. A word with
/// no key belongs to the label before it; a line that is no list of
/// hints at all comes back empty, for the caller to show as text.
pub fn hints(help: &str) -> Vec<Hint> {
    let mut out: Vec<Hint> = Vec::new();
    for word in help.split_whitespace() {
        match word.split_once(':') {
            Some((key, label)) if !key.is_empty() && !label.is_empty() => out.push(Hint {
                key: key.to_string(),
                label: label.to_string(),
                send: send_for(key),
            }),
            _ => match out.last_mut() {
                Some(last) => {
                    last.label.push(' ');
                    last.label.push_str(word);
                }
                None => return Vec::new(),
            },
        }
    }
    out
}

/// The key sequence a hint's key stands for: the first of `a/b`, with
/// the names mutt's help writes turned into `<name>`.
fn send_for(key: &str) -> Option<String> {
    let first = match key.split_once('/') {
        Some((a, _)) if !a.is_empty() => a,
        _ => key,
    };
    let named = |name: &str| Some(format!("<{name}>"));
    match first {
        "Enter" => named("enter"),
        "Esc" => named("esc"),
        "Space" => named("space"),
        "Bksp" => named("backspace"),
        "Tab" => named("tab"),
        _ if first.starts_with('^') && first.chars().count() == 2 => {
            named(&format!("ctrl+{}", first[1..].to_lowercase()))
        }
        _ if first.starts_with("Ctrl+") => named(&first.to_lowercase()),
        _ if first.chars().count() == 1 => Some(first.to_string()),
        _ => None,
    }
}

/// One hint, painted as a single widget: the key on a keycap, what it
/// does beside it. Its accessible name is both ("o: Sort"), so it is
/// not mistaken for the menu of the same word.
fn hint_chip(ui: &mut egui::Ui, look: &Look, hint: &Hint, size: f32) -> egui::Response {
    let key_font = FontId::new(size * 0.85, mono_family(look));
    let label_font = FontId::proportional(size * 0.9);
    let key = ui
        .painter()
        .layout_no_wrap(hint.key.clone(), key_font, look.text);
    let label = ui
        .painter()
        .layout_no_wrap(hint.label.clone(), label_font, look.weak);
    let pad = egui::vec2(5.0, 2.0);
    let cap = key.size() + 2.0 * pad;
    let gap = look.space[0];
    let height = cap.y.max(label.size().y);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(cap.x + gap + label.size().x, height),
        Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let cap_rect =
            egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - cap.y / 2.0), cap);
        let painter = ui.painter();
        let fill = match response.hovered() && hint.send.is_some() {
            true => look.accent.gamma_multiply(0.25),
            false => look.sunken,
        };
        painter.rect(
            cap_rect,
            CornerRadius::same(4),
            fill,
            Stroke::new(1.0, look.border),
            egui::StrokeKind::Inside,
        );
        painter.galley(cap_rect.min + pad, key, look.text);
        painter.galley(
            egui::pos2(
                cap_rect.right() + gap,
                rect.center().y - label.size().y / 2.0,
            ),
            label,
            look.weak,
        );
    }
    let name = format!("{}: {}", hint.key, hint.label);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, hint.send.is_some(), &name)
    });
    response
}

/// An icon, from Phosphor by name: egui's own icon font covers the
/// same private code points with other pictures, so the family is
/// named rather than left to the fallback.
fn icon_text(glyph: &str, size: f32, color: Color32) -> RichText {
    RichText::new(glyph)
        .font(FontId::new(
            size,
            FontFamily::Name(crate::look::ICONS.into()),
        ))
        .color(color)
}

fn mono_family(look: &Look) -> FontFamily {
    match look.faces {
        true => FontFamily::Name(crate::look::MONO_BOLD.into()),
        false => FontFamily::Monospace,
    }
}

/// The hint strip: chips while there is room, each a button for its
/// key. The sequence a click asked for comes back.
pub fn hint_strip(ui: &mut egui::Ui, look: &Look, help: &str, size: f32) -> Option<String> {
    let list = hints(help);
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = look.space[0];
        if list.is_empty() {
            ui.label(RichText::new(help).color(look.weak).size(size * 0.9));
            return;
        }
        for hint in &list {
            // Stop before a chip would be cut off.
            let guess =
                (hint.key.chars().count() + hint.label.chars().count() + 4) as f32 * size * 0.55;
            if ui.available_width() < guess {
                break;
            }
            let response = hint_chip(ui, look, hint, size);
            if response.hovered() && hint.send.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                clicked = hint.send.clone();
            }
            ui.add_space(look.space[1]);
        }
    });
    clicked
}

/// A chip of the footer: an icon, then its text.
fn chip(ui: &mut egui::Ui, look: &Look, glyph: &str, text: &str, color: Color32, size: f32) {
    Frame::new()
        .fill(look.sunken)
        .corner_radius(CornerRadius::same(look.radius as u8))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = look.space[0];
            if look.faces {
                ui.label(icon_text(glyph, size * 0.9, color));
            }
            ui.label(RichText::new(text).color(color).size(size * 0.85));
        });
}

/// The footer: where you are and what it holds, as chips; the
/// connection's work, with a way to give up on it, on the right.
/// What it shows comes from the session, as `$status_format` does.
pub fn footer(ui: &mut egui::Ui, gui: &mut Gui, look: &Look, size: f32) {
    let session = &gui.session;
    let mut cancel = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = look.space[1];
        if look.faces {
            ui.label(icon_text(icon::FOLDER_OPEN, size, look.accent));
        }
        ui.label(
            RichText::new(&session.title)
                .font(FontId::new(size * 0.95, bold_family(look)))
                .color(look.text),
        );
        let total = session.msgs.len();
        let shown = session.visible.len();
        let count = match shown == total {
            true => format!("{total} messages"),
            false => format!("{shown} of {total}"),
        };
        chip(ui, look, icon::ENVELOPE, &count, look.weak, size);
        let new = session.new_count();
        if new > 0 {
            chip(
                ui,
                look,
                icon::DOT,
                &format!("{new} new"),
                look.unread,
                size,
            );
        }
        let deleted = session.deleted_count();
        if deleted > 0 {
            chip(
                ui,
                look,
                icon::TRASH,
                &format!("{deleted} to delete"),
                look.error,
                size,
            );
        }
        let tagged = session.msgs.iter().filter(|m| m.env.tagged).count();
        if tagged > 0 {
            chip(
                ui,
                look,
                icon::TAG,
                &format!("{tagged} tagged"),
                look.tagged,
                size,
            );
        }
        if let Some((limit, _)) = &session.limit {
            chip(ui, look, icon::FILTER, limit, look.accent, size);
        }
        let sort = format!(
            "{}{}",
            session.sort.name(),
            if session.sort_rev { ", reversed" } else { "" }
        );
        chip(ui, look, icon::SORT, &sort, look.weak, size);
        if session.read_only {
            chip(ui, look, icon::READ_ONLY, "read-only", look.flagged, size);
        }
        if session.pending_count() > 0 {
            chip(ui, look, icon::PENCIL, "unsynced changes", look.weak, size);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(what) = session.busy() {
                if ui
                    .add(egui::Button::new(
                        RichText::new("Cancel (Ctrl+G)").size(size * 0.85),
                    ))
                    .clicked()
                {
                    cancel = true;
                }
                ui.add(egui::Spinner::new().size(size).color(look.accent));
                ui.label(RichText::new(what).color(look.weak).size(size * 0.85));
            } else if let Mode::Pager(pager) = &gui.mode {
                let at = session.sel + 1;
                ui.label(
                    RichText::new(format!("{at} of {shown}"))
                        .color(look.weak)
                        .size(size * 0.85),
                );
                if pager.full_headers {
                    chip(ui, look, icon::LIST, "all headers", look.weak, size);
                }
            }
        });
    });
    if cancel && gui.session.abortable() {
        gui.session.abort();
    }
}

fn bold_family(look: &Look) -> FontFamily {
    match look.faces {
        true => FontFamily::Name(crate::look::BOLD.into()),
        false => FontFamily::Proportional,
    }
}

/// While the connection owes an answer: a thin bar sweeping along
/// the top edge of `rect`.
pub fn busy_bar(ui: &egui::Ui, look: &Look, rect: egui::Rect) {
    let t = ui.input(|i| i.time) as f32;
    let width = rect.width() * 0.25;
    let x = rect.left() + (t * 0.6).fract() * (rect.width() + width) - width;
    let bar = egui::Rect::from_min_max(
        egui::pos2(x.max(rect.left()), rect.top()),
        egui::pos2((x + width).min(rect.right()), rect.top() + 2.0),
    );
    ui.painter().rect_filled(bar, 1.0, look.accent);
    ui.ctx().request_repaint_after(Duration::from_millis(30));
}

/// The message line's note as a toast in the corner, fading after a
/// while; an error stays (with its mark) until a key clears it. A
/// prompt has the command bar instead.
pub fn toast(ctx: &egui::Context, gui: &mut Gui, look: &Look, size: f32, above: f32) {
    if gui.prompt.is_some() {
        return;
    }
    let (notice, given) = gui.notices.latest_given();
    let Some(notice) = notice.filter(|n| !n.text().trim().is_empty()) else {
        return;
    };
    // When this one was first seen: the fade counts from there.
    let since = match gui.toast_seen {
        Some((seen, at)) if seen == given => at,
        _ => {
            let now = Instant::now();
            gui.toast_seen = Some((given, now));
            now
        }
    };
    let error = notice.is_error();
    let age = since.elapsed();
    let alpha = match error {
        true => 1.0,
        false if age < TOAST_FOR => 1.0,
        false if age < TOAST_FOR + FADE => {
            1.0 - (age - TOAST_FOR).as_secs_f32() / FADE.as_secs_f32()
        }
        false => return,
    };
    // Wake for the fade, and through it; nothing before.
    if !error {
        ctx.request_repaint_after(match age < TOAST_FOR {
            true => TOAST_FOR - age,
            false => Duration::from_millis(30),
        });
    }
    let (mark, tint) = match error {
        true => (icon::WARNING, look.error),
        false => (icon::INFO, look.accent),
    };
    egui::Area::new(egui::Id::new("rmut-toast"))
        .anchor(
            Align2::RIGHT_BOTTOM,
            egui::vec2(-look.space[3], -(above + look.space[2])),
        )
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_opacity(alpha);
            Frame::new()
                .fill(look.raised)
                .stroke(Stroke::new(1.0, tint.gamma_multiply(0.6)))
                .corner_radius(CornerRadius::same((look.radius * 1.5) as u8))
                .inner_margin(Margin::symmetric(12, 8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(if look.dark { 120 } else { 40 }),
                })
                .show(ui, |ui| {
                    ui.set_max_width(480.0);
                    ui.horizontal(|ui| {
                        if look.faces {
                            ui.label(icon_text(mark, size, tint));
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(notice.text())
                                    .color(look.text)
                                    .size(size * 0.95),
                            )
                            .wrap(),
                        );
                    });
                });
        });
}

/// The prompt as a command bar floating over the bottom of the
/// window: the question, the line with its cursor, and Tab's
/// candidates in a list above it.
pub fn command_bar(ctx: &egui::Context, gui: &Gui, look: &Look, size: f32, above: f32) {
    let Some(prompt) = &gui.prompt else {
        return;
    };
    let screen = ctx.content_rect();
    let width = (screen.width() - 2.0 * look.space[3]).min(640.0);
    egui::Area::new(egui::Id::new("rmut-command-bar"))
        .anchor(
            Align2::CENTER_BOTTOM,
            egui::vec2(0.0, -(above + look.space[2])),
        )
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_width(width);
            Frame::new()
                .fill(look.raised)
                .stroke(Stroke::new(1.0, look.accent.gamma_multiply(0.7)))
                .corner_radius(CornerRadius::same((look.radius * 1.5) as u8))
                .inner_margin(Margin::symmetric(12, 8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 6],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(if look.dark { 140 } else { 50 }),
                })
                .show(ui, |ui| {
                    ui.set_width(width - 24.0);
                    if let (Prompt::Line { .. }, Some(complete)) = (prompt, &gui.complete) {
                        let (candidates, at) = complete.candidates();
                        if candidates.len() > 1 {
                            for (i, c) in candidates.iter().enumerate().take(8) {
                                let color = if i == at { look.accent } else { look.weak };
                                ui.label(RichText::new(c).color(color).size(size * 0.9));
                            }
                            ui.separator();
                        }
                    }
                    let mono = FontId::new(size, FontFamily::Monospace);
                    match prompt {
                        Prompt::Line { label, edit, .. } => {
                            let i = rmut_front::editor::byte_at(&edit.buf, edit.cursor);
                            let mut job = egui::text::LayoutJob::default();
                            let plain = |color| egui::TextFormat {
                                font_id: mono.clone(),
                                color,
                                ..Default::default()
                            };
                            job.append(label, 0.0, plain(look.weak));
                            job.append(&edit.buf[..i], 0.0, plain(look.text));
                            job.append(
                                "\u{258f}",
                                0.0,
                                egui::TextFormat {
                                    font_id: mono.clone(),
                                    color: look.accent,
                                    ..Default::default()
                                },
                            );
                            job.append(&edit.buf[i..], 0.0, plain(look.text));
                            ui.add(egui::Label::new(job).truncate());
                        }
                        Prompt::Key { label, .. } => {
                            ui.label(RichText::new(label).font(mono).color(look.text));
                        }
                    }
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_lines_read_as_hints() {
        let list = hints("q:Quit Enter/Bksp:Scroll j/k:Next/Prev ^T:Type /:Find");
        let keys: Vec<(&str, Option<&str>)> = list
            .iter()
            .map(|h| (h.key.as_str(), h.send.as_deref()))
            .collect();
        assert_eq!(
            keys,
            [
                ("q", Some("q")),
                ("Enter/Bksp", Some("<enter>")),
                ("j/k", Some("j")),
                ("^T", Some("<ctrl+t>")),
                ("/", Some("/")),
            ]
        );
        let edit = hints("Ctrl+Enter:Done Esc:Abandon (the draft is kept)");
        assert_eq!(edit[0].send.as_deref(), Some("<ctrl+enter>"));
        assert_eq!(edit[1].label, "Abandon (the draft is kept)");
        assert!(hints("nvim owns the keyboard - :wq finishes").is_empty());
        for hint in list.iter().chain(&edit) {
            let seq = hint.send.as_deref().unwrap();
            assert!(rmut_front::parse_sequence(seq).is_some(), "{seq}");
        }
    }
}
