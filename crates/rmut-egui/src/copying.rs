//! Copying out of the pager: what the mouse selected, kept for the
//! menus, and the wrap taken back out of it (R161).
//!
//! The selection is egui's own, over the labels the pager draws. egui
//! says what was selected only in the commands it sends the desktop
//! (`TextSelectionSettled`, the primary selection; `CopyText`, Ctrl+C),
//! so a plugin reads them there. The pager draws a wrapped line as rows,
//! and egui joins the labels of a row with spaces of its own: the rows
//! carry marks, characters drawn with no width, that say where, and the
//! plugin joins the text back by them before the desktop sees it.

use std::borrow::Cow;

use eframe::egui::text_selection::LabelSelectionState;
use eframe::egui::{self, Event, LayerId, OutputCommand, PointerButton, Pos2, Rect};
use rmut_front::pager::Wrap;

// Unicode's deprecated format characters: drawn as nothing, and taken
// out of a message's own text by `marked`, so a mark is always ours.
/// A row the wrap broke off the one above; its decoration follows.
const JOIN: char = '\u{206A}';
/// The same, where the break swallowed a space.
const JOIN_SPACE: char = '\u{206B}';
/// The end of a continuation row's decoration.
const TEXT: char = '\u{206C}';
/// The end of a label a link follows on the same row.
const BEFORE_LINK: char = '\u{206D}';
/// The start of a label that follows a link on the same row.
const AFTER_LINK: char = '\u{206E}';

fn is_mark(c: char) -> bool {
    matches!(c, JOIN..=AFTER_LINK)
}

/// A row's text with its wrap marked.
pub(crate) fn marked(text: &str, wrap: Option<Wrap>) -> Cow<'_, str> {
    if wrap.is_none() && !text.contains(is_mark) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut len = 0;
    for c in text.chars() {
        push_marked(&mut out, len, c, wrap);
        len += 1;
    }
    // A link right after the decoration, or with none before it: the
    // label is only marks, or marks around the decoration.
    if let Some(wrap) = wrap.filter(|w| len <= w.skip) {
        if len == 0 {
            out.push(join(wrap));
        }
        out.push(TEXT);
    }
    Cow::Owned(out)
}

fn join(wrap: Wrap) -> char {
    match wrap.space {
        true => JOIN_SPACE,
        false => JOIN,
    }
}

/// The `i`th char of a row onto `out`, after the marks that go there.
pub(crate) fn push_marked(out: &mut String, i: usize, c: char, wrap: Option<Wrap>) {
    if let Some(wrap) = wrap {
        if i == 0 {
            out.push(join(wrap));
        }
        if i == wrap.skip {
            out.push(TEXT);
        }
    }
    if !is_mark(c) {
        out.push(c);
    }
}

/// A label of a row with links: `text` between the links beside it.
pub(crate) fn beside_links(text: &str, wrap: Option<Wrap>, after: bool, before: bool) -> String {
    let mut out = String::new();
    if after {
        out.push(AFTER_LINK);
    }
    out.push_str(&marked(text, wrap));
    if before {
        out.push(BEFORE_LINK);
    }
    out
}

/// Text copied off the pager's labels, as the lines of the message:
/// wrapped rows joined, the marks gone.
fn unwrapped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            JOIN | JOIN_SPACE => {
                out.truncate(out.trim_end_matches('\n').len());
                if c == JOIN_SPACE && !out.is_empty() {
                    out.push(' ');
                }
                for c in chars.by_ref() {
                    if c == TEXT {
                        break;
                    }
                }
            }
            // The selection began inside the decoration.
            TEXT => out.clear(),
            // egui put a space between the two labels.
            BEFORE_LINK => {
                chars.next_if_eq(&' ');
            }
            AFTER_LINK => {
                if out.ends_with(' ') {
                    out.pop();
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// What passes between the pager and egui's input and output.
#[derive(Default)]
struct CopyPlugin {
    /// The selection egui reported with the last frame, if it did.
    settled: Option<String>,
    /// The message texts drawn in the last frame, and their layers.
    texts: Vec<(LayerId, Rect)>,
    /// A right-click on one of them in this frame.
    menu: Option<Pos2>,
    /// The right button went down there and is not up yet.
    held: bool,
}

impl egui::Plugin for CopyPlugin {
    fn debug_name(&self) -> &'static str {
        "rmut copying"
    }

    /// A right-click on the message text is the pager's menu and never
    /// reaches egui, which would end the selection it is made on.
    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.menu = None;
        let texts = std::mem::take(&mut self.texts);
        input.events.retain(|event| {
            let Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                ..
            } = event
            else {
                return true;
            };
            if !pressed {
                return !std::mem::take(&mut self.held);
            }
            let layer = ctx.layer_id_at(*pos);
            let on_text = texts
                .iter()
                .any(|(l, area)| Some(*l) == layer && area.contains(*pos));
            if on_text {
                self.menu = Some(*pos);
                self.held = true;
            }
            !on_text
        });
    }

    fn output_hook(&mut self, _ctx: &egui::Context, output: &mut egui::FullOutput) {
        self.settled = None;
        for command in &mut output.platform_output.commands {
            if let OutputCommand::CopyText(text) | OutputCommand::TextSelectionSettled(text) =
                command
                && text.contains(is_mark)
            {
                *text = unwrapped(text);
            }
            if let OutputCommand::TextSelectionSettled(text) = command {
                self.settled = Some(text.clone());
            }
        }
    }
}

/// The plugin in place; a no-op after the first frame.
pub(crate) fn install(ctx: &egui::Context) {
    if ctx.plugin_opt::<CopyPlugin>().is_none() {
        ctx.add_plugin(CopyPlugin::default());
    }
}

/// The mouse selection in the pager's text, as the menus copy it.
#[derive(Default)]
pub struct Picked {
    /// What is selected.
    pub text: Option<String>,
    /// The last press was on the message text, so a selection egui
    /// reports is of it (and not of a host's label, say).
    ours: bool,
    /// The rows last drawn: scroll, wrap and how many there are.
    drawn: Option<(usize, usize, usize)>,
    /// egui's selection before a press elsewhere ended it.
    kept: Option<LabelSelectionState>,
}

impl Picked {
    /// Before the text is drawn: the selection carried over from the
    /// last frame. A press outside the text (a menu) leaves it be, and
    /// other rows on screen end it, since egui would go on selecting
    /// whatever now stands in its place.
    pub(crate) fn begin(&mut self, ui: &egui::Ui, area: Rect, rows: (usize, usize, usize)) {
        let ctx = ui.ctx();
        let settled = {
            let plugin = ctx.plugin::<CopyPlugin>();
            let mut plugin = plugin.lock();
            plugin.texts.push((ui.layer_id(), area));
            plugin.settled.clone()
        };
        {
            let labels = ctx.plugin::<LabelSelectionState>();
            let mut labels = labels.lock();
            if let Some(kept) = self.kept.take()
                && !labels.has_selection()
            {
                *labels = kept;
            }
        }
        if self.drawn.replace(rows) != Some(rows) {
            self.clear(ctx);
        } else if self.ours && settled.is_some() {
            self.text = settled;
        }
        let labels = ctx.plugin::<LabelSelectionState>();
        if !labels.lock().has_selection() {
            self.text = None;
        }
        if ui.input(|i| i.pointer.primary_pressed()) {
            if pressed_on(ui, area) {
                self.ours = true;
                self.text = None;
            } else if self.text.is_some() {
                self.kept = Some(labels.lock().clone());
            }
        }
    }

    /// Nothing is selected any more, on the screen either.
    pub(crate) fn clear(&mut self, ctx: &egui::Context) {
        ctx.plugin::<LabelSelectionState>().lock().clear_selection();
        self.text = None;
        self.kept = None;
    }
}

/// Whether the pointer is on `area` itself, with no menu or window
/// over it.
pub(crate) fn pressed_on(ui: &egui::Ui, area: Rect) -> bool {
    ui.input(|i| i.pointer.interact_pos())
        .is_some_and(|p| area.contains(p) && ui.ctx().layer_id_at(p) == Some(ui.layer_id()))
}

/// Where the message text in `area` was right-clicked in this frame.
pub(crate) fn menu_asked(ctx: &egui::Context, area: Rect) -> Option<Pos2> {
    let plugin = ctx.plugin::<CopyPlugin>();
    let menu = plugin.lock().menu;
    menu.filter(|at| area.contains(*at))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLUS: Option<Wrap> = Some(Wrap {
        skip: 1,
        space: true,
    });

    #[test]
    fn wrapped_rows_join_back() {
        let rows = format!("one two\n{}\nnext", marked("+three", PLUS));
        assert_eq!(unwrapped(&rows), "one two three\nnext");
        let broken = Some(Wrap {
            skip: 0,
            space: false,
        });
        let rows = format!("https://exam\n\n{}", marked("ple.com", broken));
        assert_eq!(unwrapped(&rows), "https://example.com");
    }

    #[test]
    fn a_selection_may_start_or_end_inside_the_decoration() {
        let row = marked("+three", PLUS).to_string();
        assert_eq!(unwrapped(&row), "three");
        assert_eq!(unwrapped(&row[JOIN_SPACE.len_utf8()..]), "three");
        let cut = format!("two\n{}", &row[..JOIN_SPACE.len_utf8() + 1]);
        assert_eq!(unwrapped(&cut), "two ");
    }

    #[test]
    fn a_link_keeps_the_text_beside_it() {
        let (before, after) = (
            beside_links("see <", None, false, true),
            beside_links("> now", None, true, false),
        );
        let said = format!("{before} https://example.com {after}");
        assert_eq!(unwrapped(&said), "see <https://example.com> now");
        let (before, after) = (
            beside_links("see ", None, false, true),
            beside_links(" now", None, true, false),
        );
        let said = format!("{before} https://example.com {after}");
        assert_eq!(unwrapped(&said), "see https://example.com now");
    }

    #[test]
    fn a_wrapped_link_is_whole() {
        for (decoration, skip) in [("+", 1), ("", 0)] {
            let wrap = Some(Wrap { skip, space: false });
            let label = beside_links(decoration, wrap, false, true);
            let said = format!("https://exam\n{label} ple.com");
            assert_eq!(unwrapped(&said), "https://example.com");
        }
    }

    #[test]
    fn a_message_cannot_bring_marks_of_its_own() {
        let hostile = format!("pay {JOIN}not{TEXT} me{AFTER_LINK}");
        assert_eq!(marked(&hostile, None), "pay not me");
    }
}
