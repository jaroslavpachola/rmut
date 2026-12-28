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
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, hint.send.is_some(), &name));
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
                // The connection's own words where it has some (how far
                // a fetch is), else what the job is.
                let doing = session.progress().unwrap_or(what);
                ui.label(RichText::new(doing).color(look.weak).size(size * 0.85));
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

/// What the mouse did on a line being typed (R147): a press puts the
/// cursor at a character, a drag selects from there, a double click
/// selects the word. Indexes are chars into the line's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineMouse {
    Press(usize),
    Drag(usize),
    Word(usize),
}

/// The selection's fill: the accent laid into the field, solid, so
/// it shows on any surface (a translucent wash was too faint to see
/// on the dark look).
pub fn selection_fill(look: &Look) -> Color32 {
    look.sunken.lerp_to_gamma(look.accent, 0.5)
}

/// A line being typed, painted from `at` (its left edge, centred on
/// `mid`): a label before it, the text with the selection filled, and
/// the caret drawn (not typed: the text face has no glyph for one).
/// `response`, sensing drags over the field, says what the mouse did.
#[allow(clippy::too_many_arguments)]
pub fn line_field(
    ui: &egui::Ui,
    response: &egui::Response,
    clip: egui::Rect,
    at: egui::Pos2,
    label: Option<(&str, Color32)>,
    edit: &rmut_front::editor::LineEdit,
    font: FontId,
    look: &Look,
    caret: bool,
) -> Option<LineMouse> {
    let mut job = egui::text::LayoutJob::default();
    let plain = |color: Color32| egui::TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    let skip = match label {
        Some((label, color)) => {
            job.append(label, 0.0, plain(color));
            label.chars().count()
        }
        None => 0,
    };
    let (from, to) = edit.selection().unwrap_or((edit.cursor, edit.cursor));
    let b = |i| rmut_front::editor::byte_at(&edit.buf, i);
    job.append(&edit.buf[..b(from)], 0.0, plain(look.text));
    job.append(
        &edit.buf[b(from)..b(to)],
        0.0,
        egui::TextFormat {
            background: selection_fill(look),
            ..plain(look.text)
        },
    );
    job.append(&edit.buf[b(to)..], 0.0, plain(look.text));
    let galley = ui.painter().layout_job(job);
    // A line longer than the field scrolls left to keep the caret in
    // view.
    let spot = galley.pos_from_cursor(egui::text::CCursor::new(skip + edit.cursor));
    let past = (at.x + spot.left() + 4.0 - clip.right()).max(0.0);
    let origin = egui::pos2(at.x - past, at.y - galley.size().y / 2.0);
    let painter = ui.painter().with_clip_rect(clip);
    if caret {
        let x = origin.x + spot.left() + 0.5;
        let h = galley.size().y.max(font.size);
        painter.line_segment(
            [egui::pos2(x, at.y - h / 2.0), egui::pos2(x, at.y + h / 2.0)],
            Stroke::new(1.5, look.accent),
        );
    }
    let index = |pos: egui::Pos2| {
        let c = galley.cursor_from_pos(pos - origin);
        c.index.0.saturating_sub(skip).min(edit.buf.chars().count())
    };
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let mouse = match pointer {
        Some(pos) if response.double_clicked() => Some(LineMouse::Word(index(pos))),
        Some(pos) if response.drag_started() || response.clicked() => {
            Some(LineMouse::Press(index(pos)))
        }
        Some(pos) if response.dragged() => Some(LineMouse::Drag(index(pos))),
        _ => None,
    };
    painter.galley(origin, galley, look.text);
    mouse
}

/// What a click on the quick filter bar asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickClick {
    /// The text field: the bar takes the keyboard.
    Focus,
    /// The mouse in the text field: the bar takes the keyboard, and
    /// the cursor or the selection goes where the mouse says.
    Mouse(LineMouse),
    Toggle(crate::app::Toggle),
    /// The clear button.
    Clear,
    /// "Save as rule…".
    SaveRule,
}

/// The quick filter bar over the index: a search field, the unread,
/// flagged and to-me toggles, how many messages are left and a clear
/// button. It only draws and reports a click; the keys reach the
/// filter through the window's key handling, as the palette's do.
pub fn quick_bar(ui: &mut egui::Ui, gui: &Gui, look: &Look, size: f32) -> Option<QuickClick> {
    use crate::app::Toggle;
    let bar = &gui.quick;
    let height = (size * 2.1).round();
    let mut clicked = None;
    Frame::new()
        .fill(look.canvas)
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            // Right to left: the clear button, the count and the
            // toggles take what they need, and the field the rest.
            let row = egui::vec2(ui.available_width(), height);
            // A narrow index (beside an open message) keeps the
            // toggles' icons and drops their words.
            let compact = look.faces && row.x < size * 36.0;
            ui.allocate_ui_with_layout(
                row,
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if !bar.filter.is_empty() {
                        let clear = ui.add(
                            egui::Button::new(icon_text(icon::CLOSE, size, look.weak)).frame(false),
                        );
                        clear.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, "Clear filter")
                        });
                        if clear.clicked() {
                            clicked = Some(QuickClick::Clear);
                        }
                        let shown = gui.session.visible.len();
                        let all = gui.session.msgs.len();
                        let said = match (&bar.error, shown) {
                            (Some(_), _) => "cannot filter".to_string(),
                            (None, 0) => "no matches".to_string(),
                            (None, n) => format!("{n} of {all}"),
                        };
                        ui.label(RichText::new(said).size(size * 0.85).color(look.weak));
                        // Its word only where the bar has room to spare.
                        let short = look.faces && row.x < size * 52.0;
                        if save_rule_button(ui, look, size, height, short) {
                            clicked = Some(QuickClick::SaveRule);
                        }
                    }
                    let toggles = [
                        (Toggle::Body, icon::FILE, "In body", bar.filter.body),
                        (
                            Toggle::Attachments,
                            icon::PAPERCLIP,
                            "Attachments",
                            bar.filter.attachments,
                        ),
                        (Toggle::ToMe, icon::AT, "To me", bar.filter.to_me),
                        (Toggle::Flagged, icon::FLAG, "Flagged", bar.filter.flagged),
                        (Toggle::Unread, icon::DOT, "Unread", bar.filter.unread),
                    ];
                    for (which, glyph, label, on) in toggles {
                        if quick_toggle(ui, look, size, height, (glyph, label), on, compact) {
                            clicked = Some(QuickClick::Toggle(which));
                        }
                    }
                    let width = ui.available_width().max(size * 6.0);
                    if let Some(click) = quick_field(ui, bar, look, size, egui::vec2(width, height))
                    {
                        clicked = Some(click);
                    }
                },
            );
        });
    clicked
}

/// The bar's "Save as rule…", its icon alone when `short`. True when
/// clicked.
fn save_rule_button(ui: &mut egui::Ui, look: &Look, size: f32, height: f32, short: bool) -> bool {
    const LABEL: &str = "Save as rule…";
    let text = match short {
        true => icon_text(icon::FILTER, size, look.accent),
        false => RichText::new(LABEL).size(size * 0.9).color(look.accent),
    };
    let response = ui
        .add(
            egui::Button::new(text)
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0, look.border))
                .corner_radius(CornerRadius::same(look.radius as u8))
                .min_size(egui::vec2(0.0, height)),
        )
        .on_hover_text("make a rule that files the mail this filter finds");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, LABEL));
    response.clicked()
}

/// One of the bar's toggles: an icon and its word, filled while on.
/// True when clicked.
fn quick_toggle(
    ui: &mut egui::Ui,
    look: &Look,
    size: f32,
    height: f32,
    (glyph, label): (&str, &str),
    on: bool,
    compact: bool,
) -> bool {
    let (fill, tint) = match on {
        true => (look.accent.gamma_multiply(0.25), look.accent),
        false => (Color32::TRANSPARENT, look.weak),
    };
    let text: egui::WidgetText = match look.faces {
        true if compact => icon_text(glyph, size, tint).into(),
        true => {
            let mut job = egui::text::LayoutJob::default();
            for part in [
                icon_text(glyph, size, tint),
                RichText::new(format!(" {label}"))
                    .size(size * 0.9)
                    .color(tint),
            ] {
                part.append_to(
                    &mut job,
                    ui.style(),
                    egui::FontSelection::Default,
                    egui::Align::Center,
                );
            }
            job.into()
        }
        false => RichText::new(label).size(size * 0.9).color(tint).into(),
    };
    let response = ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(Stroke::new(1.0, look.border))
            .corner_radius(CornerRadius::same(look.radius as u8))
            .min_size(egui::vec2(0.0, height)),
    );
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    response.clicked()
}

/// The bar's text: what is typed, with a caret and the selection
/// while the bar has the keyboard, or a hint. Drawn rather than an
/// egui text field, so the keys reach it the way they reach the
/// palette. What a click or the mouse asked for.
fn quick_field(
    ui: &mut egui::Ui,
    bar: &crate::app::QuickBar,
    look: &Look,
    size: f32,
    want: egui::Vec2,
) -> Option<QuickClick> {
    let (rect, field) = ui.allocate_exact_size(want, Sense::click_and_drag());
    let painter = ui.painter();
    let stroke = match bar.focused {
        true => Stroke::new(1.5, look.accent),
        false => Stroke::new(1.0, look.border),
    };
    painter.rect(
        rect,
        CornerRadius::same(look.radius as u8),
        look.sunken,
        stroke,
        egui::StrokeKind::Inside,
    );
    let mid = rect.center().y;
    let mut x = rect.left() + 8.0;
    if look.faces {
        let glass = painter.layout_no_wrap(
            icon::SEARCH.to_string(),
            FontId::new(size, FontFamily::Name(crate::look::ICONS.into())),
            look.weak,
        );
        let w = glass.size().x;
        painter.galley(egui::pos2(x, mid - glass.size().y / 2.0), glass, look.weak);
        x += w + 6.0;
    }
    let clip = rect.shrink2(egui::vec2(8.0, 0.0));
    let edit = &bar.filter.edit;
    let mouse = match (edit.buf.is_empty(), bar.focused) {
        (true, false) => {
            let hint = painter.layout_no_wrap(
                "Filter messages  Ctrl+Shift+K".to_string(),
                FontId::proportional(size),
                look.weak,
            );
            painter.with_clip_rect(clip).galley(
                egui::pos2(x, mid - hint.size().y / 2.0),
                hint,
                look.weak,
            );
            field.clicked().then_some(LineMouse::Press(0))
        }
        _ => line_field(
            ui,
            &field,
            clip,
            egui::pos2(x, mid),
            None,
            edit,
            FontId::proportional(size),
            look,
            bar.focused,
        ),
    };
    field.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(true, "", &edit.buf, "");
        info.label = Some("Filter messages".into());
        info
    });
    if field.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    match mouse {
        Some(mouse) => Some(QuickClick::Mouse(mouse)),
        None => field.clicked().then_some(QuickClick::Focus),
    }
}

/// The message line's note as a toast in the corner, fading after a
/// while; an error stays (with its mark) until a key clears it. A
/// prompt has the command bar instead, and a progress line the
/// footer's busy corner when `footer_busy` says it is showing.
pub fn toast(
    ctx: &egui::Context,
    gui: &mut Gui,
    look: &Look,
    size: f32,
    above: f32,
    footer_busy: bool,
) {
    if gui.prompt.is_some() {
        return;
    }
    if footer_busy && gui.session.busy().is_some() && gui.session.progress().is_some() {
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
    egui::Area::new(egui::Id::unique("rmut-toast"))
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
pub fn command_bar(
    ctx: &egui::Context,
    gui: &Gui,
    look: &Look,
    size: f32,
    above: f32,
) -> Option<LineMouse> {
    let prompt = gui.prompt.as_ref()?;
    // A one-key question is a dialog of its own (`question_dialog`).
    if matches!(prompt, Prompt::Key { .. }) {
        return None;
    }
    let mut mouse = None;
    let screen = ctx.content_rect();
    let width = (screen.width() - 2.0 * look.space[3]).min(640.0);
    egui::Area::new(egui::Id::unique("rmut-command-bar"))
        .anchor(
            Align2::CENTER_BOTTOM,
            egui::vec2(0.0, -(above + look.space[2])),
        )
        .order(egui::Order::Foreground)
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
                    // Tab's candidates while the line is the one Tab
                    // left; else, at an address prompt, what it
                    // suggests as it is typed (R130), the one Tab
                    // takes first in the accent.
                    let tabbed = match (prompt, &gui.complete) {
                        (Prompt::Line { edit, .. }, Some(complete))
                            if complete.is_for(&edit.buf) =>
                        {
                            let (candidates, at) = complete.candidates();
                            (candidates.len() > 1).then_some((candidates, at))
                        }
                        _ => None,
                    };
                    let suggested = match (prompt, &gui.suggest) {
                        (Prompt::Line { edit, .. }, Some((buf, cursor, list)))
                            if *buf == edit.buf && *cursor == edit.cursor && !list.is_empty() =>
                        {
                            Some((list.as_slice(), 0))
                        }
                        _ => None,
                    };
                    if let Some((candidates, at)) = tabbed.or(suggested) {
                        for (i, c) in candidates.iter().enumerate().take(8) {
                            let color = if i == at { look.accent } else { look.weak };
                            ui.label(RichText::new(c).color(color).size(size * 0.9));
                        }
                        ui.separator();
                    }
                    let mono = FontId::new(size, FontFamily::Monospace);
                    match prompt {
                        Prompt::Line { label, edit, .. } => {
                            let height = (size * 1.4).round();
                            let (rect, field) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), height),
                                Sense::click_and_drag(),
                            );
                            if field.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                            }
                            field.widget_info(|| {
                                let mut info = egui::WidgetInfo::text_edit(true, "", &edit.buf, "");
                                info.label = Some(label.trim().to_string());
                                info
                            });
                            mouse = line_field(
                                ui,
                                &field,
                                rect,
                                egui::pos2(rect.left(), rect.center().y),
                                Some((label, look.weak)),
                                edit,
                                mono.clone(),
                                look,
                                true,
                            );
                        }
                        Prompt::Key { label, .. } => {
                            ui.label(RichText::new(label).font(mono).color(look.text));
                        }
                    }
                });
        });
    mouse
}

/// A one-key question as a dialog over the dimmed window: the
/// question, and its answers as buttons, each with its key on a
/// keycap, the one Enter takes in the accent. It blocks as the
/// question does; the keys still answer it. The keys a click asked
/// for come back, to be queued as a menu item's are.
pub fn question_dialog(ctx: &egui::Context, gui: &Gui, look: &Look, size: f32) -> Option<String> {
    let Some(Prompt::Key { question, kind, .. }) = &gui.prompt else {
        return None;
    };
    let choices = kind.choices();
    let mut picked = None;
    let width = (size * 24.0).clamp(320.0, 480.0);
    let frame = Frame::new()
        .fill(look.raised)
        .stroke(Stroke::new(1.0, look.border))
        .corner_radius(CornerRadius::same((look.radius * 2.0) as u8))
        .inner_margin(Margin::same((size * 1.3) as i8))
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: Color32::from_black_alpha(if look.dark { 170 } else { 70 }),
        });
    let response = egui::Modal::new(egui::Id::unique("rmut-question"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = look.space[2];
                if look.faces {
                    ui.label(icon_text(icon::HELP, size * 1.5, look.accent));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(question.as_str())
                            .font(FontId::new(size * 1.2, bold_family(look)))
                            .color(look.text),
                    )
                    .wrap(),
                );
            });
            ui.add_space(size * 1.1);
            let mut answer = |ui: &mut egui::Ui, choice: &rmut_session::Choice| {
                if answer_button(ui, look, choice, size).clicked() {
                    // Shift with the click is Shift with the key: the
                    // sort menu reverses on it, the rest fold case.
                    let shift = ui.input(|i| i.modifiers.shift);
                    picked = Some(match choice.key {
                        rmut_session::Key::Char(c) if shift => c.to_ascii_uppercase().to_string(),
                        rmut_session::Key::Char(c) => c.to_string(),
                        rmut_session::Key::Enter => "<enter>".to_string(),
                        rmut_session::Key::Other => "<esc>".to_string(),
                    });
                }
            };
            ui.spacing_mut().item_spacing = egui::vec2(look.space[1], look.space[1]);
            match choices.len() <= 3 {
                // A yes/no and its like: on the right, as a dialog's
                // buttons are, in their order.
                // A row of its own height: a layout alone would take
                // all the height the dialog could have.
                true => {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), size * 2.6),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            for choice in choices.iter().rev() {
                                answer(ui, choice);
                            }
                        },
                    );
                }
                // A menu: its answers in rows.
                false => {
                    ui.horizontal_wrapped(|ui| {
                        for choice in &choices {
                            answer(ui, choice);
                        }
                    });
                }
            }
            if !choices.iter().any(|c| c.key == rmut_session::Key::Other) {
                ui.add_space(look.space[2]);
                ui.label(
                    RichText::new("Esc calls it off")
                        .size(size * 0.85)
                        .color(look.weak),
                );
            }
        });
    // A click beside the dialog is Esc, as a click beside a menu
    // closes it.
    if picked.is_none() && response.backdrop_response.clicked() {
        picked = Some("<esc>".to_string());
    }
    picked
}

/// One answer: its key on a keycap, then what it does; filled with the
/// accent when Enter takes it. Named "y: Quit" for assistive tech.
fn answer_button(
    ui: &mut egui::Ui,
    look: &Look,
    choice: &rmut_session::Choice,
    size: f32,
) -> egui::Response {
    let key = match choice.key {
        rmut_session::Key::Char(c) => c.to_string(),
        rmut_session::Key::Enter => "Enter".to_string(),
        rmut_session::Key::Other => "Esc".to_string(),
    };
    let (fill, text) = match choice.default {
        true => (look.accent, look.on_accent),
        false => (look.sunken, look.text),
    };
    let cap = ui.painter().layout_no_wrap(
        key.clone(),
        FontId::new(size * 0.85, mono_family(look)),
        text,
    );
    let label = ui
        .painter()
        .layout_no_wrap(choice.label.clone(), FontId::proportional(size), text);
    let pad = egui::vec2(size * 0.9, size * 0.55);
    let cap_size = cap.size() + egui::vec2(10.0, 4.0);
    let inner_w = cap_size.x + look.space[1] + label.size().x;
    let height = cap_size.y.max(label.size().y) + 2.0 * pad.y;
    // Big enough to hit, and a pair of them alike.
    let width = (inner_w + 2.0 * pad.x).max(size * 6.5);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let hovered = response.hovered();
        painter.rect(
            rect,
            CornerRadius::same(look.radius as u8),
            match (hovered, choice.default) {
                (true, true) => fill.gamma_multiply(0.85),
                (true, false) => look.raised,
                _ => fill,
            },
            Stroke::new(1.0, look.border),
            egui::StrokeKind::Inside,
        );
        let left = rect.center().x - inner_w / 2.0;
        let cap_rect = egui::Rect::from_min_size(
            egui::pos2(left, rect.center().y - cap_size.y / 2.0),
            cap_size,
        );
        painter.rect(
            cap_rect,
            CornerRadius::same(4),
            Color32::TRANSPARENT,
            Stroke::new(1.0, text.gamma_multiply(0.5)),
            egui::StrokeKind::Inside,
        );
        painter.galley(cap_rect.min + egui::vec2(5.0, 2.0), cap, text);
        painter.galley(
            egui::pos2(
                cap_rect.right() + look.space[1],
                rect.center().y - label.size().y / 2.0,
            ),
            label,
            text,
        );
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    let name = format!("{key}: {}", choice.label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    response
}

/// What the sidebar was asked for.
pub enum SidebarAction {
    /// A click: open this mailbox.
    Open(usize, String),
    /// Index row `vi` dropped on this mailbox: save it there.
    Drop { spec: String, vi: usize },
}

/// The icon a mailbox gets from its name: the special folders their
/// own, everything else a folder.
pub fn folder_icon(spec: &str) -> &'static str {
    let name = spec
        .trim_end_matches('/')
        .rsplit(['/', '.'])
        .next()
        .unwrap_or(spec)
        .to_lowercase();
    match name.as_str() {
        "inbox" => icon::INBOX,
        n if n.starts_with("sent") => icon::SEND,
        n if n.starts_with("draft") || n == "postponed" => icon::DRAFT,
        "trash" | "deleted" | "deleted items" | "bin" => icon::TRASH,
        n if n.starts_with("archive") => icon::ARCHIVE,
        "spam" | "junk" => icon::WARNING,
        _ => icon::FOLDER,
    }
}

/// The account a sidebar entry belongs to, for its heading: an
/// `imap:` spec's account, "Local" for the rest.
fn group_of(spec: &str) -> String {
    match rmut_core::remote::parse_spec(spec) {
        Some((account, _)) => account.to_string(),
        None => "Local".into(),
    }
}

/// The modern look's sidebar: mailboxes with an icon and an unread
/// badge, grouped under their account when there is more than one,
/// the open one marked, the cursor in the accent. A message dragged
/// from the index can be dropped on one.
pub fn sidebar(
    ui: &mut egui::Ui,
    entries: &[(String, usize)],
    selected: usize,
    open: Option<usize>,
    look: &Look,
    size: f32,
) -> Option<SidebarAction> {
    let mut action = None;
    let groups: Vec<String> = entries.iter().map(|(s, _)| group_of(s)).collect();
    let headed = groups.iter().any(|g| *g != groups[0]);
    let row_h = (size * 1.9).round();
    ui.add_space(look.space[1]);
    for (i, (spec, count)) in entries.iter().enumerate() {
        if headed && (i == 0 || groups[i] != groups[i - 1]) {
            if i > 0 {
                ui.add_space(look.space[1]);
            }
            ui.label(
                RichText::new(groups[i].to_uppercase())
                    .size(size * 0.75)
                    .color(look.weak),
            );
        }
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), Sense::click());
        let dropping = response.dnd_hover_payload::<usize>().is_some();
        if let Some(vi) = response.dnd_release_payload::<usize>() {
            action = Some(SidebarAction::Drop {
                spec: spec.clone(),
                vi: *vi,
            });
        }
        if response.clicked() {
            action = Some(SidebarAction::Open(i, spec.clone()));
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let inner = rect.shrink2(egui::vec2(4.0, 1.0));
            let radius = CornerRadius::same(look.radius as u8);
            if dropping {
                painter.rect(
                    inner,
                    radius,
                    look.accent.gamma_multiply(0.25),
                    Stroke::new(1.0, look.accent),
                    egui::StrokeKind::Inside,
                );
            } else if i == selected {
                painter.rect_filled(inner, radius, look.accent.gamma_multiply(0.22));
            } else if response.hovered() {
                painter.rect_filled(inner, radius, look.raised);
            }
            let is_open = Some(i) == open;
            let mid = inner.center().y;
            let mut x = inner.left() + 8.0;
            if look.faces {
                let g = painter.layout_no_wrap(
                    folder_icon(spec).to_string(),
                    FontId::new(size, FontFamily::Name(crate::look::ICONS.into())),
                    if is_open { look.accent } else { look.weak },
                );
                painter.galley(
                    egui::pos2(x, mid - g.size().y / 2.0),
                    g,
                    if is_open { look.accent } else { look.weak },
                );
                x += size * 1.5;
            }
            // The badge first, from the right, so the name knows its room.
            let mut right = inner.right() - 8.0;
            if *count > 0 {
                let g = painter.layout_no_wrap(
                    count.to_string(),
                    FontId::proportional(size * 0.78),
                    look.on_accent,
                );
                let pill = egui::Rect::from_min_size(
                    egui::pos2(right - g.size().x - 12.0, mid - g.size().y / 2.0 - 2.0),
                    g.size() + egui::vec2(12.0, 4.0),
                );
                painter.rect_filled(pill, CornerRadius::same(255), look.accent);
                painter.galley(pill.min + egui::vec2(6.0, 2.0), g, look.on_accent);
                right = pill.left() - 6.0;
            }
            let font = match (is_open || *count > 0, look.faces) {
                (true, true) => FontId::new(size * 0.95, bold_family(look)),
                _ => FontId::proportional(size * 0.95),
            };
            let mut job = egui::text::LayoutJob {
                wrap: egui::text::TextWrapping {
                    max_width: (right - x).max(1.0),
                    max_rows: 1,
                    break_anywhere: true,
                    overflow_character: Some('…'),
                },
                ..Default::default()
            };
            job.append(
                sidebar_name(spec),
                0.0,
                egui::TextFormat {
                    font_id: font,
                    color: look.text,
                    ..Default::default()
                },
            );
            let g = painter.layout_job(job);
            painter.galley(egui::pos2(x, mid - g.size().y / 2.0), g, look.text);
        }
        let name = match count {
            0 => sidebar_name(spec).to_string(),
            n => format!("{}, {n} new", sidebar_name(spec)),
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, true, &name));
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    action
}

/// The name a sidebar entry shows: its last path component.
fn sidebar_name(spec: &str) -> &str {
    spec.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(spec)
}

/// The command palette over the window: what is typed, and the
/// functions it finds with their keys. The function a click picked
/// comes back to be run.
pub fn palette(
    ctx: &egui::Context,
    gui: &Gui,
    look: &Look,
    size: f32,
) -> (Option<rmut_front::palette::Pick>, Option<LineMouse>) {
    let Some(state) = gui.palette.as_ref() else {
        return (None, None);
    };
    let found = gui.palette_entries(&state.query.buf);
    let mut mouse = None;
    let screen = ctx.content_rect();
    let width = (screen.width() - 2.0 * look.space[3]).min(620.0);
    let mut picked = None;
    egui::Area::new(egui::Id::unique("rmut-palette"))
        .anchor(Align2::CENTER_TOP, egui::vec2(0.0, screen.height() * 0.12))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(width);
            Frame::new()
                .fill(look.raised)
                .stroke(Stroke::new(1.0, look.border))
                .corner_radius(CornerRadius::same((look.radius * 1.5) as u8))
                .inner_margin(Margin::same(10))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 28,
                    spread: 0,
                    color: Color32::from_black_alpha(if look.dark { 150 } else { 60 }),
                })
                .show(ui, |ui| {
                    ui.set_width(width - 20.0);
                    ui.horizontal(|ui| {
                        if look.faces {
                            ui.label(icon_text(icon::COMMAND, size, look.accent));
                        }
                        match state.query.buf.is_empty() {
                            true => {
                                ui.label(
                                    RichText::new("Type to find a command…")
                                        .color(look.weak)
                                        .size(size * 1.05),
                                );
                            }
                            false => {
                                let font = FontId::monospace(size * 1.05);
                                let (rect, field) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), (size * 1.5).round()),
                                    Sense::click_and_drag(),
                                );
                                if field.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                                }
                                mouse = line_field(
                                    ui,
                                    &field,
                                    rect,
                                    egui::pos2(rect.left(), rect.center().y),
                                    None,
                                    &state.query,
                                    font,
                                    look,
                                    true,
                                );
                            }
                        }
                    });
                    ui.separator();
                    // The entries around the cursor, ten at a time.
                    let first = state.sel.saturating_sub(9);
                    for (i, entry) in found.iter().enumerate().skip(first).take(10) {
                        let (rect, response) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), (size * 2.0).round()),
                            Sense::click(),
                        );
                        if response.clicked() {
                            picked = Some(entry.pick.clone());
                        }
                        let painter = ui.painter();
                        if i == state.sel {
                            painter.rect_filled(
                                rect,
                                CornerRadius::same(look.radius as u8),
                                look.accent.gamma_multiply(0.22),
                            );
                        } else if response.hovered() {
                            painter.rect_filled(
                                rect,
                                CornerRadius::same(look.radius as u8),
                                look.sunken,
                            );
                        }
                        let mid = rect.center().y;
                        let name = painter.layout_no_wrap(
                            entry.name.to_string(),
                            FontId::new(size, bold_family(look)),
                            look.text,
                        );
                        let x = rect.left() + 10.0;
                        let name_w = name.size().x;
                        painter.galley(egui::pos2(x, mid - name.size().y / 2.0), name, look.text);
                        let mut right = rect.right() - 10.0;
                        if !entry.keys.is_empty() {
                            let keys = painter.layout_no_wrap(
                                entry.keys.clone(),
                                FontId::new(size * 0.85, mono_family(look)),
                                look.text,
                            );
                            let cap = egui::Rect::from_min_size(
                                egui::pos2(
                                    right - keys.size().x - 10.0,
                                    mid - keys.size().y / 2.0 - 2.0,
                                ),
                                keys.size() + egui::vec2(10.0, 4.0),
                            );
                            painter.rect(
                                cap,
                                CornerRadius::same(4),
                                look.sunken,
                                Stroke::new(1.0, look.border),
                                egui::StrokeKind::Inside,
                            );
                            painter.galley(cap.min + egui::vec2(5.0, 2.0), keys, look.text);
                            right = cap.left() - 10.0;
                        }
                        let mut job = egui::text::LayoutJob {
                            wrap: egui::text::TextWrapping {
                                max_width: (right - x - name_w - 12.0).max(1.0),
                                max_rows: 1,
                                break_anywhere: true,
                                overflow_character: Some('…'),
                            },
                            ..Default::default()
                        };
                        job.append(
                            &entry.describe,
                            0.0,
                            egui::TextFormat {
                                font_id: FontId::proportional(size * 0.9),
                                color: look.weak,
                                ..Default::default()
                            },
                        );
                        let describe = painter.layout_job(job);
                        painter.galley(
                            egui::pos2(x + name_w + 12.0, mid - describe.size().y / 2.0),
                            describe,
                            look.weak,
                        );
                        let label = format!("{}: {}", entry.name, entry.describe);
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::ListItem, true, &label)
                        });
                    }
                    if found.is_empty() {
                        ui.label(RichText::new("No command matches.").color(look.weak));
                    }
                });
        });
    (picked, mouse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_folders_get_their_icons() {
        assert_eq!(folder_icon("imap:work/INBOX"), icon::INBOX);
        assert_eq!(folder_icon("~/Mail/Sent Items"), icon::SEND);
        assert_eq!(folder_icon("imap:work/[Gmail]/Drafts"), icon::DRAFT);
        assert_eq!(folder_icon("~/Mail/.Trash"), icon::TRASH);
        assert_eq!(folder_icon("~/Mail/archive-2025"), icon::ARCHIVE);
        assert_eq!(folder_icon("~/Mail/lists/rust"), icon::FOLDER);
    }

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
