//! The modern look's index rows, where `$index_format` is the default:
//! real columns from the same data the format string would show (the
//! envelope, its flags, the thread), drawn as a window draws a mail
//! list. A format the user set keeps its text rows (`paint.rs`).

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Rect, Sense, Stroke, text::LayoutJob,
};

use crate::app::Gui;
use crate::look::{BOLD, ICONS, Look, icon};

/// Whether the index draws structured rows: the modern look, with
/// the default `$index_format`.
pub fn structured(gui: &Gui, look: &Look) -> bool {
    look.modern && gui.session.config.index.format.is_none()
}

/// A structured row's height at text size `size`.
pub fn row_height(size: f32) -> f32 {
    (size * 2.15).round()
}

/// What the row says about its message, gathered once.
struct RowData {
    unread: bool,
    deleted: bool,
    flagged: bool,
    answered: bool,
    tagged: bool,
    sender: String,
    subject: String,
    depth: usize,
    /// Placed by the subject rather than a reference (mutt's `└*`).
    by_subject: bool,
    hidden: Option<usize>,
    label: Option<String>,
    date: String,
    /// mutt's recipient mark (+ T C F L), ' ' for none.
    recipient: char,
    attachments: bool,
    /// The default format's column: the body's lines when known,
    /// else the size.
    extent: String,
}

fn data(gui: &Gui, mi: usize, now: i64) -> RowData {
    let session = &gui.session;
    let env = &session.msgs[mi].env;
    let flags = env.file.flags;
    let (depth, hidden) = session.thread_info(mi);
    RowData {
        unread: matches!(flags.status_char(env.file.is_new), 'N' | 'O'),
        deleted: flags.deleted,
        flagged: flags.flagged,
        answered: flags.answered,
        tagged: env.tagged,
        // Mail I wrote names who it went to, as the index does.
        sender: rmut_front::index::sent_to(session, env)
            .unwrap_or(&env.from)
            .to_string(),
        subject: match session.subject_hidden(mi) {
            true => String::new(),
            false => env.subject.clone(),
        },
        depth,
        by_subject: depth > 0 && session.subject_threaded(mi),
        hidden,
        label: env.label.clone(),
        date: rmut_core::message::relative_date(env.date, now),
        recipient: rmut_front::index::recipient_mark(session, env),
        attachments: env.attachments,
        extent: match env.lines {
            Some(1) => "1 line".to_string(),
            Some(n) => format!("{n} lines"),
            None => rmut_front::pager::humanize_size(env.file.size),
        },
    }
}

/// One line of text in `width`, cut with an ellipsis where it would
/// run over.
fn one_line(text: &str, font: FontId, color: Color32, width: f32, strike: bool) -> LayoutJob {
    let mut job = LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: width.max(1.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        },
        ..Default::default()
    };
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            strikethrough: if strike {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        },
    );
    job
}

/// Paint the row for message `mi` across the width available, and
/// hand back its response (clicks, the context menu). `tint` is the
/// color a `[[color_index]]` rule gave it, if one did.
#[allow(clippy::too_many_arguments)]
pub fn draw_row(
    ui: &mut egui::Ui,
    gui: &Gui,
    look: &Look,
    vi: usize,
    mi: usize,
    selected: bool,
    tint: Option<Color32>,
    size: f32,
) -> egui::Response {
    let now = chrono_now();
    let row = data(gui, mi, now);
    let height = row_height(size);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        Sense::click_and_drag(),
    );
    // A row can be dragged onto a mailbox in the sidebar.
    response.dnd_set_drag_payload(vi);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect);
    let inner = rect.shrink2(egui::vec2(4.0, 1.0));
    let radius = CornerRadius::same(look.radius as u8);
    // The ground: the cursor in the accent, a hover in the raised
    // surface, a tag as a bar down the left edge.
    if selected {
        painter.rect_filled(inner, radius, look.accent.gamma_multiply(0.22));
    } else if response.hovered() {
        painter.rect_filled(inner, radius, look.raised);
    }
    if row.tagged {
        let bar = Rect::from_min_size(inner.min, egui::vec2(3.0, inner.height()));
        painter.rect_filled(bar, CornerRadius::same(2), look.tagged);
    }
    let text_color = match (row.deleted, tint) {
        (true, _) => look.weak,
        (false, Some(c)) => c,
        (false, None) => look.text,
    };
    let regular = FontId::proportional(size);
    let strong = match (row.unread, look.faces) {
        (true, true) => FontId::new(size, FontFamily::Name(BOLD.into())),
        _ => regular.clone(),
    };
    let icon_font = FontId::new(size * 0.95, FontFamily::Name(ICONS.into()));
    let mid = inner.center().y;
    let mut x = inner.left() + 10.0;
    // Unread: a dot.
    if row.unread {
        painter.circle_filled(egui::pos2(x + 3.0, mid), 3.5, look.unread);
    }
    x += 16.0;
    // The sender, a column of its own.
    let sender_w = (inner.width() * 0.24).clamp(110.0, 240.0);
    let sender = painter.layout_job(one_line(
        &row.sender,
        strong.clone(),
        text_color,
        sender_w - 12.0,
        row.deleted,
    ));
    painter.galley(
        egui::pos2(x, mid - sender.size().y / 2.0),
        sender,
        text_color,
    );
    x += sender_w;
    // From the right: the date, then the marks.
    let mut right = inner.right() - 10.0;
    let date = painter.layout_no_wrap(
        row.date.clone(),
        FontId::proportional(size * 0.88),
        look.weak,
    );
    right -= date.size().x;
    painter.galley(
        egui::pos2(right, mid - date.size().y / 2.0),
        date,
        look.weak,
    );
    right -= 12.0;
    // The lines (or the size), a narrow column of their own where the
    // row is wide enough to spare it.
    if inner.width() > 560.0 {
        let extent = painter.layout_no_wrap(
            row.extent.clone(),
            FontId::proportional(size * 0.8),
            look.weak,
        );
        let column = size * 4.6;
        painter.galley(
            egui::pos2(right - extent.size().x, mid - extent.size().y / 2.0),
            extent,
            look.weak,
        );
        right -= column + 8.0;
    }
    let mut mark = |glyph: &str, color: Color32| {
        if !look.faces {
            return;
        }
        let g = painter.layout_no_wrap(glyph.to_string(), icon_font.clone(), color);
        right -= g.size().x;
        painter.galley(egui::pos2(right, mid - g.size().y / 2.0), g, color);
        right -= 6.0;
    };
    if row.attachments {
        mark(icon::PAPERCLIP, look.weak);
    }
    if row.flagged {
        mark(icon::FLAG, look.flagged);
    }
    if row.answered {
        mark(icon::REPLY, look.weak);
    }
    if let Some(glyph) = recipient_icon(row.recipient) {
        mark(glyph, look.weak);
    }
    if let Some(label) = &row.label {
        let g =
            painter.layout_no_wrap(label.clone(), FontId::proportional(size * 0.8), look.accent);
        let chip = Rect::from_min_size(
            egui::pos2(right - g.size().x - 12.0, mid - g.size().y / 2.0 - 2.0),
            g.size() + egui::vec2(12.0, 4.0),
        );
        painter.rect_filled(
            chip,
            CornerRadius::same(4),
            look.accent.gamma_multiply(0.15),
        );
        painter.galley(chip.min + egui::vec2(6.0, 2.0), g, look.accent);
        right = chip.left() - 8.0;
    }
    // The thread: lines that join a reply to its parent's column,
    // dashed where the subject and not a reference placed it.
    if row.depth > 0 {
        let step = 14.0;
        let indent = (row.depth.min(8) as f32) * step;
        let corner_x = x + indent - step / 2.0;
        let stroke = Stroke::new(1.2, look.weak.gamma_multiply(0.8));
        let top = rect.top();
        if row.by_subject {
            let mut y = top;
            while y < mid {
                painter.line_segment(
                    [
                        egui::pos2(corner_x, y),
                        egui::pos2(corner_x, (y + 3.0).min(mid)),
                    ],
                    stroke,
                );
                y += 6.0;
            }
        } else {
            painter.line_segment(
                [egui::pos2(corner_x, top), egui::pos2(corner_x, mid)],
                stroke,
            );
        }
        painter.line_segment(
            [
                egui::pos2(corner_x, mid),
                egui::pos2(corner_x + step / 2.0 - 2.0, mid),
            ],
            stroke,
        );
        x += indent;
    }
    // A folded thread says how much it holds.
    if let Some(n) = row.hidden {
        let g =
            painter.layout_no_wrap(format!("+{n}"), FontId::proportional(size * 0.8), look.weak);
        let chip = Rect::from_min_size(
            egui::pos2(x, mid - g.size().y / 2.0 - 2.0),
            g.size() + egui::vec2(10.0, 4.0),
        );
        painter.rect_filled(chip, CornerRadius::same(4), look.sunken);
        painter.galley(chip.min + egui::vec2(5.0, 2.0), g, look.weak);
        x = chip.right() + 6.0;
    }
    let subject = painter.layout_job(one_line(
        &row.subject,
        strong,
        text_color,
        right - x - 8.0,
        row.deleted,
    ));
    painter.galley(
        egui::pos2(x, mid - subject.size().y / 2.0),
        subject,
        text_color,
    );
    let mut name = format!("{}: {}, {}", row.sender, row.subject, row.date);
    if let Some(meaning) = rmut_front::index::recipient_meaning(row.recipient) {
        name.push_str(", ");
        name.push_str(meaning);
    }
    if row.attachments {
        name.push_str(", with attachments");
    }
    let response = match rmut_front::index::recipient_meaning(row.recipient) {
        Some(meaning) => response.on_hover_text(meaning),
        None => response,
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, true, &name));
    response
}

/// The picture for a recipient mark: an at sign for mail to me (a
/// filled one when I am its only recipient), a sent arrow for mine, a
/// group for a list.
fn recipient_icon(mark: char) -> Option<&'static str> {
    match mark {
        '+' | 'T' | 'C' => Some(icon::AT),
        'F' => Some(icon::SEND),
        'L' => Some(icon::USERS),
        _ => None,
    }
}

/// Now, in epoch seconds, for the relative dates.
fn chrono_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
