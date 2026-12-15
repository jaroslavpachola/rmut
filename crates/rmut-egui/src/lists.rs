//! The modern look's lists: the attachment menu, the postponed, query
//! and URL menus, the folder and file browsers and the triage review
//! draw their rows here, as the index draws its own (`rows.rs`): an
//! icon, a title, a detail in the secondary color, something on the
//! right, the cursor in the accent and a tag as a bar. The classic
//! look keeps mutt's text rows (`paint.rs`). What a row says comes
//! from the same data as there.

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Rect, Sense, Stroke, text::LayoutJob,
};

use crate::look::{BOLD, ICONS, Look};

/// One row of a list.
#[derive(Default)]
pub struct Item<'a> {
    /// An icon and its color, drawn where the bundled faces are in.
    pub icon: Option<(&'static str, Color32)>,
    pub title: &'a str,
    /// The title in the bold face.
    pub strong: bool,
    /// After the title, in the secondary color.
    pub detail: &'a str,
    /// On the right, in the secondary color.
    pub trailing: &'a str,
    /// A mark on the right, before `trailing`: an icon, its color and
    /// what it means (said in the row's name).
    pub mark: Option<(&'static str, Color32, &'a str)>,
    pub selected: bool,
    pub tagged: bool,
    /// Marked for deletion: dimmed and struck through, as a deleted
    /// message in the index (R133).
    pub deleted: bool,
    /// Levels in from the left: a part inside an attached message.
    pub indent: usize,
}

/// The color the item's text is drawn in, and whether it is struck
/// through.
fn text_look(look: &Look, item: &Item) -> (Color32, bool) {
    match item.deleted {
        true => (look.weak, true),
        false => (look.text, false),
    }
}

/// A list row's height at text size `size`: the index's.
pub fn row_height(size: f32) -> f32 {
    crate::rows::row_height(size)
}

/// The first row in view for a cursor at `sel` with `rows` showing:
/// the top, until the cursor would fall off the bottom.
pub fn first_shown(sel: usize, rows: usize) -> usize {
    sel.saturating_sub(rows.saturating_sub(1))
}

/// `text` in one line of `width`, an ellipsis where it runs over.
fn one_line(text: &str, font: FontId, color: Color32, width: f32) -> LayoutJob {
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
            ..Default::default()
        },
    );
    job
}

/// Paint `item` across the width available; its response says what
/// the pointer did. Its accessible name is its title, detail, mark
/// and trailing text.
pub fn item(ui: &mut egui::Ui, look: &Look, size: f32, item: &Item) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_height(size)),
        Sense::click(),
    );
    let mut name = item.title.to_string();
    for part in [item.detail, item.mark.map_or("", |m| m.2), item.trailing] {
        if !part.is_empty() {
            name.push_str(", ");
            name.push_str(part);
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, true, &name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter_at(rect);
    let inner = rect.shrink2(egui::vec2(4.0, 1.0));
    let radius = CornerRadius::same(look.radius as u8);
    if item.selected {
        painter.rect_filled(inner, radius, look.accent.gamma_multiply(0.22));
    } else if response.hovered() {
        painter.rect_filled(inner, radius, look.raised);
    }
    if item.tagged {
        let bar = Rect::from_min_size(inner.min, egui::vec2(3.0, inner.height()));
        painter.rect_filled(bar, CornerRadius::same(2), look.tagged);
    }
    let mid = inner.center().y;
    let mut x = inner.left() + 12.0 + item.indent as f32 * size * 1.5;
    if let Some((glyph, color)) = item.icon
        && look.faces
    {
        let g = painter.layout_no_wrap(
            glyph.to_string(),
            FontId::new(size * 1.05, FontFamily::Name(ICONS.into())),
            color,
        );
        painter.galley(egui::pos2(x, mid - g.size().y / 2.0), g, color);
        x += size * 1.9;
    }
    // From the right: the trailing text, then the mark.
    let mut right = inner.right() - 12.0;
    if !item.trailing.is_empty() {
        let g = painter.layout_no_wrap(
            item.trailing.to_string(),
            FontId::proportional(size * 0.85),
            look.weak,
        );
        right -= g.size().x;
        painter.galley(egui::pos2(right, mid - g.size().y / 2.0), g, look.weak);
        right -= 12.0;
    }
    if let Some((glyph, color, _)) = item.mark
        && look.faces
    {
        let g = painter.layout_no_wrap(
            glyph.to_string(),
            FontId::new(size * 0.95, FontFamily::Name(ICONS.into())),
            color,
        );
        right -= g.size().x;
        painter.galley(egui::pos2(right, mid - g.size().y / 2.0), g, color);
        right -= 10.0;
    }
    let title_font = match (item.strong, look.faces) {
        (true, true) => FontId::new(size, FontFamily::Name(BOLD.into())),
        _ => FontId::proportional(size),
    };
    // The title takes what it needs, up to most of the row; the detail
    // what is left.
    let room = (right - x).max(1.0);
    let (text_color, strike) = text_look(look, item);
    // A deleted item's text is struck through, as the index's.
    let struck = |mut job: LayoutJob, color: Color32| {
        if strike {
            for section in &mut job.sections {
                section.format.strikethrough = egui::Stroke::new(1.0, color);
            }
        }
        job
    };
    let title = painter.layout_job(struck(
        one_line(
            item.title,
            title_font,
            text_color,
            match item.detail.is_empty() {
                true => room,
                false => room * 0.65,
            },
        ),
        text_color,
    ));
    let title_w = title.size().x;
    painter.galley(egui::pos2(x, mid - title.size().y / 2.0), title, text_color);
    if !item.detail.is_empty() {
        let at = x + title_w + 12.0;
        let detail = painter.layout_job(struck(
            one_line(
                item.detail,
                FontId::proportional(size * 0.9),
                look.weak,
                right - at,
            ),
            look.weak,
        ));
        painter.galley(
            egui::pos2(at, mid - detail.size().y / 2.0),
            detail,
            look.weak,
        );
    }
    response
}

/// A screen's heading, one row tall: an icon, its title, and a note
/// in the secondary color (a count, a directory).
pub fn heading(ui: &mut egui::Ui, look: &Look, size: f32, glyph: &str, title: &str, note: &str) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_height(size)),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    let mid = rect.center().y;
    let mut x = rect.left() + 16.0;
    if look.faces {
        let g = painter.layout_no_wrap(
            glyph.to_string(),
            FontId::new(size * 1.15, FontFamily::Name(ICONS.into())),
            look.accent,
        );
        painter.galley(egui::pos2(x, mid - g.size().y / 2.0), g, look.accent);
        x += size * 2.0;
    }
    let font = match look.faces {
        true => FontId::new(size * 1.1, FontFamily::Name(BOLD.into())),
        false => FontId::proportional(size * 1.1),
    };
    let t = painter.layout_no_wrap(title.to_string(), font, look.text);
    let tw = t.size().x;
    painter.galley(egui::pos2(x, mid - t.size().y / 2.0), t, look.text);
    if !note.is_empty() {
        let at = x + tw + 12.0;
        let n = painter.layout_job(one_line(
            note,
            FontId::proportional(size * 0.9),
            look.weak,
            rect.right() - at - 16.0,
        ));
        painter.galley(egui::pos2(at, mid - n.size().y / 2.0), n, look.weak);
    }
    painter.line_segment(
        [
            egui::pos2(rect.left() + 8.0, rect.bottom() - 0.5),
            egui::pos2(rect.right() - 8.0, rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, look.border),
    );
}

/// The icon for a part of type `mimetype`.
pub fn mime_icon(mimetype: &str) -> &'static str {
    use crate::look::icon;
    let mimetype = mimetype.to_ascii_lowercase();
    match mimetype
        .split_once('/')
        .map_or(mimetype.as_str(), |(t, _)| t)
    {
        "image" => icon::IMAGE,
        "text" => icon::DRAFT,
        "message" => icon::ENVELOPE,
        "multipart" => icon::FOLDER,
        _ => icon::FILE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R133: a deleted item's text is dimmed and struck through, as a
    /// deleted message's row in the index.
    #[test]
    fn a_deleted_item_is_dimmed_and_struck() {
        let look = crate::look::Look::of(&rmut_core::config::Config::default(), Some(false), None);
        let plain = Item {
            title: "draft",
            ..Default::default()
        };
        assert_eq!(text_look(&look, &plain), (look.text, false));
        let deleted = Item {
            deleted: true,
            ..plain
        };
        assert_eq!(text_look(&look, &deleted), (look.weak, true));
    }

    #[test]
    fn the_cursor_stays_in_view() {
        assert_eq!(first_shown(0, 10), 0);
        assert_eq!(first_shown(9, 10), 0);
        assert_eq!(first_shown(10, 10), 1);
        assert_eq!(first_shown(5, 0), 5);
    }

    #[test]
    fn parts_get_icons_by_their_type() {
        use crate::look::icon;
        assert_eq!(mime_icon("image/png"), icon::IMAGE);
        assert_eq!(mime_icon("Text/Plain"), icon::DRAFT);
        assert_eq!(mime_icon("application/pdf"), icon::FILE);
        assert_eq!(mime_icon("message/rfc822"), icon::ENVELOPE);
    }
}
