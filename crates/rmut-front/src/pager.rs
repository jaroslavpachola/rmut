//! The pager's rows and the index's scroll math: what a message looks
//! like as lines of text at a width, and where the cursor lands. No
//! toolkit; both front ends draw from this.

use rmut_core::message::MessageView;
use rmut_session::{Direction, Landing};

use crate::keymap::PagerAction;

pub fn humanize_size(bytes: u64) -> String {
    match bytes {
        0..=999 => format!("{bytes}"),
        1000..=10_239 => format!("{:.1}K", bytes as f64 / 1024.0),
        10_240..=1_048_575 => format!("{}K", bytes / 1024),
        1_048_576..=10_485_759 => format!("{:.1}M", bytes as f64 / 1_048_576.0),
        _ => format!("{}M", bytes / 1_048_576),
    }
}

// ---- pager ----

/// How one pager display row gets colored.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RowKind {
    Header,
    /// `[-- ... --]` notices (PGP verdicts, missing parts).
    Marker,
    /// Quoted body text, 1-based nesting depth.
    Quoted(usize),
    Text,
}

pub struct Row {
    pub text: String,
    pub kind: RowKind,
    /// The URLs on this row, in chars of `text`. A URL the wrap broke
    /// across rows is a link on each of them, all to the whole URL.
    pub links: Vec<RowLink>,
    /// Set on a row the wrap broke off the line above: how to join it
    /// back, so a copy of the rows gives the lines, not the screen.
    pub wrap: Option<Wrap>,
}

/// What a wrap did to a continuation row: the decoration it put in
/// front (`+`, mutt's $markers, or a header's indent), and whether it
/// swallowed a space at the break.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wrap {
    /// Chars of `text` the wrap added at the start.
    pub skip: usize,
    /// A space went at the break; the join puts it back.
    pub space: bool,
}

/// Where a URL sits on a pager row: chars `start..end` of its text,
/// and the whole URL they belong to.
#[derive(Clone, Debug, PartialEq)]
pub struct RowLink {
    pub start: usize,
    pub end: usize,
    pub url: String,
}

/// The URLs of a line as char ranges of it.
fn url_ranges(line: &str) -> Vec<(usize, usize, String)> {
    let mut at = 0;
    let mut out = Vec::new();
    for (text, url) in link_spans(line) {
        let n = text.chars().count();
        if let Some(url) = url {
            out.push((at, at + n, url));
        }
        at += n;
    }
    out
}

/// The links of the row holding chars `from..to` of a line whose URLs
/// are `urls`, shifted right by `offset` (a wrap marker).
fn row_links(
    urls: &[(usize, usize, String)],
    from: usize,
    to: usize,
    offset: usize,
) -> Vec<RowLink> {
    urls.iter()
        .filter(|(start, end, _)| *start < to && *end > from)
        .map(|(start, end, url)| RowLink {
            start: (*start).max(from) - from + offset,
            end: (*end).min(to) - from + offset,
            url: url.clone(),
        })
        .collect()
}

/// Every URL of a message, headers first, each once, in the order
/// they appear: what the URL list offers.
pub fn view_urls(view: &MessageView) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let headers = view
        .brief
        .iter()
        .map(|(name, value)| format!("{name}: {value}"));
    for line in headers.chain(view.body.lines().map(String::from)) {
        for (_, _, url) in url_ranges(&line) {
            if !out.contains(&url) {
                out.push(url);
            }
        }
    }
    out
}

/// What a front end does after [`apply`]: the session has changed
/// already, and only the screen is left to follow.
#[derive(Debug, PartialEq, Eq)]
pub enum PagerEffect {
    /// Show the message now selected.
    Open,
    /// Back to the index: the last message was deleted.
    Index,
    /// Say this on the message line, and stay.
    Error(&'static str),
    /// Stay: the change is made, or was refused and said.
    Stay,
}

/// The pager's actions on the message it shows: stepping to the next
/// or previous one, delete (and on to the next undeleted, mutt's
/// $resolve), undelete, flag, toggle-new and tag. A pager over one
/// attachment part refuses them all, as mutt's does. None for any
/// other action, which the front end handles itself.
pub fn apply(
    session: &mut rmut_session::Session,
    action: PagerAction,
    in_part_view: bool,
) -> Option<PagerEffect> {
    use crate::keymap::MessageAction::*;
    let action = action.message_action()?;
    if in_part_view {
        return Some(PagerEffect::Error("Not available in this menu."));
    }
    Some(match action {
        NextMsg => step(session, Direction::Next, Landing::Any),
        NextUndeleted => step(session, Direction::Next, Landing::Undeleted),
        PrevMsg => step(session, Direction::Prev, Landing::Any),
        PrevUndeleted => step(session, Direction::Prev, Landing::Undeleted),
        Delete => {
            if session.deny_readonly() {
                return Some(PagerEffect::Stay);
            }
            if let Some(&i) = session.visible.get(session.sel) {
                session.push_undo("delete", &[i]);
                // The index's rules: $flag_safe keeps a flagged
                // message, $delete_untag takes the tag off.
                if session.delete_rules().mark(&mut session.msgs[i]) {
                    session.msgs[i].dirty = true;
                }
            }
            // mutt's $resolve: on to the next undeleted, or out to the
            // index from the last message.
            match session.step_message(Direction::Next, Landing::Undeleted) {
                Some(pos) => {
                    session.select(pos);
                    PagerEffect::Open
                }
                None => PagerEffect::Index,
            }
        }
        Undelete => {
            if !session.deny_readonly()
                && let Some(&i) = session.visible.get(session.sel)
            {
                session.push_undo("undelete", &[i]);
                session.msgs[i].undelete();
            }
            PagerEffect::Stay
        }
        Flag => change_selected(session, "flag", |file| {
            file.flags.flagged = !file.flags.flagged;
        }),
        ToggleNew => change_selected(session, "toggle read", |file| {
            file.flags.seen = !file.flags.seen;
            file.is_new = false;
        }),
        Tag => {
            if let Some(&i) = session.visible.get(session.sel) {
                session.push_undo("tag", &[i]);
                session.msgs[i].env.tagged = !session.msgs[i].env.tagged;
            }
            PagerEffect::Stay
        }
    })
}

/// To the next or previous message, the selection moved; the end of
/// the list said instead.
pub fn step(session: &mut rmut_session::Session, dir: Direction, landing: Landing) -> PagerEffect {
    match session.step_message(dir, landing) {
        Some(pos) => {
            session.select(pos);
            PagerEffect::Open
        }
        None => match dir {
            Direction::Next => PagerEffect::Error("last message"),
            Direction::Prev => PagerEffect::Error("first message"),
        },
    }
}

/// u, F and N on the message shown: refused when the mailbox is
/// read-only, otherwise one undo step named `what`, the change, and
/// the message marked for the next sync.
fn change_selected(
    session: &mut rmut_session::Session,
    what: &str,
    change: impl FnOnce(&mut rmut_core::maildir::MailFile),
) -> PagerEffect {
    if session.deny_readonly() {
        return PagerEffect::Stay;
    }
    if let Some(&i) = session.visible.get(session.sel) {
        session.push_undo(what, &[i]);
        change(&mut session.msgs[i].env.file);
        session.msgs[i].dirty = true;
    }
    PagerEffect::Stay
}

/// A motion within the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    Down,
    Up,
    PageDown,
    PageUp,
    HalfDown,
    HalfUp,
    Top,
    Bottom,
}

/// Where the scroll lands after `motion`: `page` rows on screen,
/// `step` of them paged at once ($pager_context kept back), `max` the
/// start of the last full page. A search may leave the scroll past
/// `max`; a line down from there stays put rather than jumping back.
pub fn scrolled(motion: Scroll, scroll: usize, page: usize, step: usize, max: usize) -> usize {
    let half = (page / 2).max(1);
    match motion {
        Scroll::Down => (scroll + 1).min(max.max(scroll)),
        Scroll::Up => scroll.saturating_sub(1),
        Scroll::PageDown => (scroll + step).min(max),
        Scroll::PageUp => scroll.saturating_sub(step),
        Scroll::HalfDown => (scroll + half).min(max),
        Scroll::HalfUp => scroll.saturating_sub(half),
        Scroll::Top => 0,
        Scroll::Bottom => max,
    }
}

/// The body as text to paste: the lines the pager shows, unwrapped,
/// without its own `[-- ... --]` notices (attachment announcements,
/// PGP verdicts) and the blank line each leaves behind.
pub fn body_text(view: &MessageView) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut dropped = false;
    for line in view.body.lines() {
        if is_marker(line) {
            dropped = true;
            continue;
        }
        if dropped && line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        dropped = false;
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let mut text = out.join("\n");
    text.push('\n');
    text.trim_start_matches('\n').to_string()
}

/// Pager rows back as the lines they show: a wrapped row rejoins the
/// one above, without the marker or indent the wrap put on it.
pub fn rows_text(rows: &[Row]) -> String {
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        match row.wrap {
            Some(wrap) if i > 0 => {
                if wrap.space {
                    out.push(' ');
                }
                out.extend(row.text.chars().skip(wrap.skip));
            }
            _ => {
                if i > 0 {
                    out.push('\n');
                }
                out.push_str(&row.text);
            }
        }
    }
    out.push('\n');
    out
}

fn is_marker(line: &str) -> bool {
    line.starts_with("[-- ") && line.ends_with(" --]")
}

/// Quote depth of a body line under $quote_regexp: the number of
/// quote characters in the prefix match, 0 for unquoted text.
pub fn quote_depth(line: &str, re: &regex_lite::Regex) -> usize {
    match re.find(line) {
        Some(m) if m.start() == 0 => m
            .as_str()
            .chars()
            .filter(|c| !c.is_whitespace())
            .count()
            .max(1),
        _ => 0,
    }
}

/// What the config says about drawing a message: which lines count as
/// quoted, whether a wrapped line is marked, and whether it breaks at
/// a word.
pub struct PagerStyle<'a> {
    pub quote_re: &'a regex_lite::Regex,
    /// mutt's $markers.
    pub markers: bool,
    /// mutt's $smart_wrap.
    pub smart_wrap: bool,
}

impl<'a> PagerStyle<'a> {
    pub fn of(config: &'a rmut_core::config::Config, quote_re: &'a regex_lite::Regex) -> Self {
        PagerStyle {
            quote_re,
            markers: config.pager.markers.unwrap_or(true),
            smart_wrap: config.pager.smart_wrap.unwrap_or(true),
        }
    }
}

/// The rows of the message on show, built once per layout. The pager
/// draws every frame, its status line counts the rows, and each
/// motion key needs the count too: rebuilt from the text each time, a
/// big patch or log (tens of thousands of lines) cost tens of
/// milliseconds a keystroke. A front end keeps one beside the view it
/// shows and drops it with that view; anything that changes the rows
/// (the width, a toggle, a `:set`) is in the key.
#[derive(Default)]
pub struct RowCache {
    built: std::cell::RefCell<Option<(RowKey, std::rc::Rc<Vec<Row>>)>>,
}

#[derive(PartialEq)]
struct RowKey {
    width: usize,
    full_headers: bool,
    hide_quoted: bool,
    markers: bool,
    smart_wrap: bool,
    quote_re: String,
}

impl RowCache {
    /// [`pager_rows`], from the cache when nothing it depends on moved.
    pub fn rows(
        &self,
        view: &MessageView,
        width: usize,
        full_headers: bool,
        style: &PagerStyle,
        hide_quoted: bool,
    ) -> std::rc::Rc<Vec<Row>> {
        let key = RowKey {
            width,
            full_headers,
            hide_quoted,
            markers: style.markers,
            smart_wrap: style.smart_wrap,
            quote_re: style.quote_re.as_str().to_string(),
        };
        let mut built = self.built.borrow_mut();
        if let Some((k, rows)) = built.as_ref()
            && *k == key
        {
            return rows.clone();
        }
        let rows = std::rc::Rc::new(pager_rows(view, width, full_headers, style, hide_quoted));
        *built = Some((key, rows.clone()));
        rows
    }
}

/// The pager display: header block, separator, wrapped body (with
/// mutt's `+` continuation markers), each row classified for
/// coloring. The scroll math, the body search, and the drawing all
/// share this; T (hide_quoted) drops quoted rows here, so every
/// consumer agrees on what a line number means.
pub fn pager_rows(
    view: &MessageView,
    width: usize,
    full_headers: bool,
    style: &PagerStyle,
    hide_quoted: bool,
) -> Vec<Row> {
    let quote_re = style.quote_re;
    let headers = if full_headers { &view.all } else { &view.brief };
    let mut rows: Vec<Row> = Vec::new();
    for (name, value) in headers {
        header_rows(&format!("{name}: {value}"), width, &mut rows);
    }
    rows.push(Row {
        text: String::new(),
        kind: RowKind::Text,
        links: Vec::new(),
        wrap: None,
    });
    for line in view.body.lines() {
        // Marker lines like the PGP verdict get the header treatment.
        let marker = is_marker(line);
        let depth = if marker {
            0
        } else {
            quote_depth(line, quote_re)
        };
        if hide_quoted && depth > 0 {
            continue;
        }
        let kind = if marker {
            RowKind::Marker
        } else if depth > 0 {
            RowKind::Quoted(depth)
        } else {
            RowKind::Text
        };
        let expanded = line.replace('\t', "    ");
        let chars: Vec<char> = expanded.chars().collect();
        let urls = url_ranges(&expanded);
        let mut last_end = None;
        for (from, to) in wrap_ranges(&chars, width.saturating_sub(1), style.smart_wrap) {
            let wrapped: String = chars[from..to].iter().collect();
            // mutt's $markers: a wrapped line says it is one.
            let marker = last_end.is_some() && style.markers;
            let text = match marker {
                true => format!("+{wrapped}"),
                false => wrapped,
            };
            let links = row_links(&urls, from, to, usize::from(marker));
            let wrap = last_end.map(|end| Wrap {
                skip: usize::from(marker),
                space: from > end,
            });
            last_end = Some(to);
            rows.push(Row {
                text,
                kind,
                links,
                wrap,
            });
        }
    }
    rows
}

/// How far a header's continuation rows sit in, as a folded header.
const HEADER_INDENT: &str = "    ";

/// One header line as pager rows: a long one (a Cc of forty people)
/// wraps between words, and its continuation rows are indented, so
/// they never read as a header of their own.
fn header_rows(line: &str, width: usize, rows: &mut Vec<Row>) {
    let line = line.replace('\t', " ");
    let chars: Vec<char> = line.chars().collect();
    let urls = url_ranges(&line);
    let width = width.saturating_sub(1);
    let indent = HEADER_INDENT.chars().count();
    let (_, mut start) = wrap_ranges(&chars, width, true)[0];
    rows.push(Row {
        text: chars[..start].iter().collect(),
        kind: RowKind::Header,
        links: row_links(&urls, 0, start, 0),
        wrap: None,
    });
    let mut last_end = start;
    while chars.get(start) == Some(&' ') {
        start += 1;
    }
    if start >= chars.len() {
        return;
    }
    let rest = &chars[start..];
    for (from, to) in wrap_ranges(rest, width.saturating_sub(indent), true) {
        let (from, to) = (start + from, start + to);
        let text: String = chars[from..to].iter().collect();
        rows.push(Row {
            text: format!("{HEADER_INDENT}{text}"),
            kind: RowKind::Header,
            links: row_links(&urls, from, to, indent),
            wrap: Some(Wrap {
                skip: indent,
                space: from > last_end,
            }),
        });
        last_end = to;
    }
}

/// Wrap one body line to `width` columns, tabs expanded first. With
/// mutt's $smart_wrap (`smart`) a long line breaks at the last space
/// before the column (hard when a single word is longer than the
/// line); without it, at the column.
pub fn wrap_line_with(line: &str, width: usize, smart: bool) -> Vec<String> {
    let expanded = line.replace('\t', "    ");
    let chars: Vec<char> = expanded.chars().collect();
    wrap_ranges(&chars, width, smart)
        .into_iter()
        .map(|(from, to)| chars[from..to].iter().collect())
        .collect()
}

/// The wrap as char ranges of the (tab-expanded) line, one per row,
/// each at most `width` display columns: a CJK ideograph or an emoji
/// takes two, a combining mark none.
fn wrap_ranges(chars: &[char], width: usize, smart: bool) -> Vec<(usize, usize)> {
    use unicode_width::UnicodeWidthChar as _;
    let width = width.max(4);
    let cols = |c: char| c.width().unwrap_or(0);
    if chars.iter().map(|&c| cols(c)).sum::<usize>() <= width {
        return vec![(0, chars.len())];
    }
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        // As many chars as fit, one at least.
        let mut window_end = start;
        let mut used = 0;
        while window_end < chars.len() && used + cols(chars[window_end]) <= width {
            used += cols(chars[window_end]);
            window_end += 1;
        }
        let window_end = window_end.max(start + 1);
        if window_end >= chars.len() {
            out.push((start, chars.len()));
            break;
        }
        let brk = match smart {
            true => (start + 1..window_end)
                .rev()
                .find(|&i| chars[i] == ' ')
                .unwrap_or(window_end),
            false => window_end,
        };
        out.push((start, brk));
        start = if chars.get(brk) == Some(&' ') {
            brk + 1
        } else {
            brk
        };
    }
    out
}

/// mutt's $menu_scroll, $menu_context and $menu_move_off, as the
/// index's recentering reads them.
#[derive(Clone, Copy)]
pub struct Menu {
    pub scroll: bool,
    pub context: usize,
    pub move_off: bool,
}

/// Where the index's first row goes so the cursor stays on screen:
/// mutt's menu_check_recenter, line for line. `top` is the row now at
/// the top, `sel` the cursor, `rows` the screen, `max` the entries.
/// With `scroll` the view moves just far enough (keeping `context`
/// lines beyond the cursor); without it a whole page turns. Unless
/// `move_off`, the last entry never scrolls up past the bottom.
pub fn recenter(top: usize, sel: usize, rows: usize, max: usize, menu: Menu) -> usize {
    let (mut top, sel, rows, max) = (top as i64, sel as i64, rows as i64, max as i64);
    let c = (menu.context as i64).min(rows / 2);
    if !menu.move_off && max <= rows {
        top = 0;
    } else if menu.scroll || rows <= 0 || c < menu.context as i64 {
        if sel < top + c {
            top = sel - c;
        } else if sel >= top + rows - c {
            top = sel - rows + c + 1;
        }
    } else if sel < top + c {
        top -= (rows - c) * ((top + rows - 1 - sel) / (rows - c)) - c;
    } else if sel >= top + rows - c {
        top += (rows - c) * ((sel - top) / (rows - c)) - c;
    }
    if !menu.move_off {
        top = top.min(max - rows);
    }
    top.max(0) as usize
}

pub use rmut_core::links::link_spans;

/// mutt's skip-quoted (S): the first row after the next quoted block
/// from `scroll`, held to `max_scroll` (but never back above where it
/// is); None when there is no more quoted text.
pub fn skip_quoted(rows: &[Row], scroll: usize, max_scroll: usize) -> Option<usize> {
    let quoted = |i: usize| matches!(rows[i].kind, RowKind::Quoted(_));
    let mut i = scroll;
    while i < rows.len() && !quoted(i) {
        i += 1;
    }
    while i < rows.len() && quoted(i) {
        i += 1;
    }
    (i < rows.len()).then(|| i.min(max_scroll.max(scroll)))
}

/// Where `n`/`N` lands in a pager: the first line it scrolls to, and
/// the note when the search went round the end.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    At {
        scroll: usize,
        wrapped: Option<&'static str>,
    },
    NotFound,
}

/// One step of the pager's text search over the rows it shows (from
/// its cache, so `n` lays nothing out again), `width` the wrap. The
/// hit becomes the top line even near the end, like mutt (otherwise
/// hits close to the end would be indistinguishable and n would
/// stall); $search_context keeps a few lines above it.
#[allow(clippy::too_many_arguments)]
pub fn search_step(
    session: &rmut_session::Session,
    view: &MessageView,
    rows: &RowCache,
    width: usize,
    full_headers: bool,
    hide_quoted: bool,
    scroll: usize,
    matcher: &rmut_core::pattern::Matcher,
    forward: bool,
) -> Found {
    let rows = rows.rows(
        view,
        width,
        full_headers,
        &PagerStyle::of(&session.config, &session.quote_re),
        hide_quoted,
    );
    let lines: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
    match search_lines(&lines, matcher, scroll, forward) {
        Some((hit, wrapped)) => Found::At {
            scroll: hit.saturating_sub(session.config.pager.search_context),
            wrapped: wrapped.then_some(match forward {
                true => "Search wrapped to top.",
                false => "Search wrapped to bottom.",
            }),
        },
        None => Found::NotFound,
    }
}

/// The pager's text search: the next line matching `m` from `from`,
/// wrapping around, and whether it wrapped. Both front ends step
/// their pagers with this.
pub fn search_lines<S: AsRef<str>>(
    lines: &[S],
    m: &rmut_core::pattern::Matcher,
    from: usize,
    forward: bool,
) -> Option<(usize, bool)> {
    rmut_session::wrap_order(lines.len(), from, forward)
        .into_iter()
        .find(|&(idx, _)| m.is_match(lines[idx].as_ref()))
}

#[cfg(test)]
mod tests {
    use super::{
        Menu, PagerEffect, PagerStyle, RowKind, Scroll, apply, humanize_size, pager_rows,
        quote_depth, recenter, scrolled, wrap_line_with,
    };
    use crate::keymap::PagerAction;
    use rmut_session::Session;

    /// A maildir of `n` messages a day apart, opened; the directory lives as long as the session needs it.
    use crate::testing::session;

    fn flags(session: &Session) -> (bool, bool, bool) {
        let m = &session.msgs[session.visible[session.sel]];
        (
            m.env.file.flags.deleted,
            m.env.file.flags.flagged,
            m.env.tagged,
        )
    }

    /// The scroll arithmetic both pagers share: clamps at the ends,
    /// a half page of a one-row page still moves, and a line down
    /// from past the last page (where a search can leave it) stays.
    #[test]
    fn scrolling_lands_where_mutt_lands() {
        let (page, step, max) = (10, 8, 30);
        let at = |how, scroll| scrolled(how, scroll, page, step, max);
        assert_eq!(at(Scroll::Down, 5), 6);
        assert_eq!(at(Scroll::Down, 30), 30);
        assert_eq!(at(Scroll::Down, 34), 34, "over-scrolled: stays");
        assert_eq!(at(Scroll::Up, 0), 0);
        assert_eq!(at(Scroll::PageDown, 25), 30);
        assert_eq!(at(Scroll::PageUp, 5), 0);
        assert_eq!(at(Scroll::HalfDown, 0), 5);
        assert_eq!(at(Scroll::HalfUp, 7), 2);
        assert_eq!(at(Scroll::Top, 17), 0);
        assert_eq!(at(Scroll::Bottom, 3), 30);
        assert_eq!(
            scrolled(Scroll::HalfDown, 0, 1, 1, 9),
            1,
            "a one-row page moves"
        );
    }

    /// The message actions: a part view refuses every one of them,
    /// delete moves on (and out to the index from the last), the
    /// steps say where the list ends, and other actions are not
    /// apply's to handle.
    #[test]
    fn the_pager_acts_on_its_message_as_mutt_does() {
        let (_dir, mut s) = session(3);
        // The open puts the cursor on the newest; start from the top.
        s.sel = 0;
        for &action in PagerAction::all() {
            let refused = apply(&mut s, action, true);
            match action.acts_on_message() {
                true => assert_eq!(
                    refused,
                    Some(PagerEffect::Error("Not available in this menu.")),
                    "{action:?}"
                ),
                false => assert_eq!(refused, None, "{action:?}"),
            }
        }
        assert_eq!(
            flags(&s),
            (false, false, false),
            "a part view changed nothing"
        );
        assert_eq!(
            apply(&mut s, PagerAction::PrevMsg, false),
            Some(PagerEffect::Error("first message"))
        );
        assert_eq!(
            apply(&mut s, PagerAction::Flag, false),
            Some(PagerEffect::Stay)
        );
        assert_eq!(
            apply(&mut s, PagerAction::Tag, false),
            Some(PagerEffect::Stay)
        );
        assert_eq!(flags(&s), (false, true, true));
        assert_eq!(
            apply(&mut s, PagerAction::Delete, false),
            Some(PagerEffect::Open)
        );
        assert_eq!(s.sel, 1, "on to the next undeleted");
        assert!(s.msgs[s.visible[0]].env.file.flags.deleted);
        assert_eq!(
            apply(&mut s, PagerAction::NextMsg, false),
            Some(PagerEffect::Open)
        );
        assert_eq!(
            apply(&mut s, PagerAction::NextMsg, false),
            Some(PagerEffect::Error("last message"))
        );
        assert_eq!(
            apply(&mut s, PagerAction::Delete, false),
            Some(PagerEffect::Index)
        );
        s.read_only = true;
        assert_eq!(
            apply(&mut s, PagerAction::Undelete, false),
            Some(PagerEffect::Stay)
        );
        assert!(flags(&s).0, "read-only: still deleted");
    }

    /// The pager deletes by the index's rules: $flag_safe keeps a
    /// flagged message, $delete_untag takes the tag off, and undelete
    /// takes a purge mark off with the deletion.
    #[test]
    fn the_pagers_delete_follows_the_index_rules() {
        let (_dir, mut s) = session(3);
        s.sel = 0;
        s.config.mail.flag_safe = true;
        let i = s.visible[0];
        s.msgs[i].env.file.flags.flagged = true;
        apply(&mut s, PagerAction::Delete, false);
        assert!(!s.msgs[i].env.file.flags.deleted, "flag_safe kept it");
        s.sel = 1;
        let i = s.visible[1];
        s.msgs[i].env.tagged = true;
        apply(&mut s, PagerAction::Delete, false);
        assert!(s.msgs[i].env.file.flags.deleted);
        assert!(!s.msgs[i].env.tagged, "delete_untag");
        s.sel = 1;
        s.msgs[i].purge = true;
        apply(&mut s, PagerAction::Undelete, false);
        assert!(!s.msgs[i].env.file.flags.deleted);
        assert!(!s.msgs[i].purge);
    }

    /// What the pager hands the session is the index function of the
    /// same name (a muttrc binds it by that name in either menu), and
    /// never one of the moves and marks apply makes with the pager's
    /// own rules.
    #[test]
    fn the_pagers_functions_are_the_index_ones_of_its_name() {
        let mut handed = 0;
        for &action in PagerAction::all() {
            let Some(function) = action.function() else {
                continue;
            };
            handed += 1;
            assert_eq!(function.name(), action.name(), "{action:?}");
            assert!(!action.acts_on_message(), "{action:?} is apply's");
        }
        assert_eq!(handed, 27);
    }
    use rmut_core::message::MessageView;
    use rmut_session::default_quote_re;

    #[test]
    fn body_text_drops_the_pagers_notices() {
        use super::body_text;
        let view = MessageView {
            brief: vec![("Subject".into(), "Plan".into())],
            all: vec![],
            body: "[-- PGP signature verified --]\n\nHi Jane,\n\nsee below.\n\n\
                   [-- Attachment #2: notes.txt --]\n\
                   [-- Type: text/plain, Encoding: 7bit, Size: 0.0K --]\n\n\
                   one\ntwo\n\n[-- Attachment #3: plan.pdf --]\n"
                .into(),
        };
        assert_eq!(body_text(&view), "Hi Jane,\n\nsee below.\n\none\ntwo\n");
        let empty = MessageView {
            brief: vec![],
            all: vec![],
            body: "[-- no displayable text part --]".into(),
        };
        assert_eq!(body_text(&empty), "");
    }

    #[test]
    fn rows_text_rejoins_what_the_wrap_broke() {
        use super::rows_text;
        let view = MessageView {
            brief: vec![(
                "Cc".into(),
                "jane@example.com, joe@example.com, ann@example.com".into(),
            )],
            all: vec![],
            body: "a long line that has to wrap twice at this width\n+plus\n\
                   abcdefghijklmnopqrstuvwxyz"
                .into(),
        };
        let re = default_quote_re();
        for (markers, smart_wrap) in [(true, true), (false, true), (true, false), (false, false)] {
            let style = PagerStyle {
                quote_re: &re,
                markers,
                smart_wrap,
            };
            let rows = pager_rows(&view, 20, false, &style, false);
            assert!(rows.len() > 6, "{markers} {smart_wrap}");
            assert_eq!(
                rows_text(&rows),
                "Cc: jane@example.com, joe@example.com, ann@example.com\n\n\
                 a long line that has to wrap twice at this width\n+plus\n\
                 abcdefghijklmnopqrstuvwxyz\n",
                "markers {markers}, smart_wrap {smart_wrap}"
            );
        }
        // A page that starts on a continuation row starts mid-line.
        let style = PagerStyle {
            quote_re: &re,
            markers: true,
            smart_wrap: true,
        };
        let rows = pager_rows(&view, 20, false, &style, false);
        let cont = rows
            .iter()
            .position(|r| r.wrap.is_some() && r.kind == RowKind::Text);
        let cont = cont.expect("a wrapped body row");
        assert!(rows_text(&rows[cont..]).starts_with('+'));
    }

    #[test]
    fn quote_depth_counts_prefix_marks() {
        let re = default_quote_re();
        assert_eq!(quote_depth("plain text", &re), 0);
        assert_eq!(quote_depth("> quoted", &re), 1);
        assert_eq!(quote_depth("> > deeper", &re), 2);
        assert_eq!(quote_depth(">>tight", &re), 2);
        assert_eq!(quote_depth("  | indented pipe", &re), 1);
        // A > later in the line is not a quote.
        assert_eq!(quote_depth("2 > 1", &re), 0);
    }

    #[test]
    fn wide_characters_wrap_by_the_columns_they_take() {
        use unicode_width::UnicodeWidthStr as _;
        // Ten ideographs are twenty columns: two rows at twelve.
        let rows = wrap_line_with("日本語のテキストです", 12, false);
        assert_eq!(rows, ["日本語のテキ", "ストです"]);
        assert!(rows.iter().all(|r| r.width() <= 12));
        // Latin text with accents is one column a char, as before.
        assert_eq!(
            wrap_line_with("Schůzka zítra ráno", 12, true),
            ["Schůzka", "zítra ráno"]
        );
        // A combining mark adds no width.
        assert_eq!(
            wrap_line_with("e\u{301}e\u{301}e\u{301}e\u{301}", 4, false).len(),
            1
        );
    }

    #[test]
    fn a_wrapped_url_links_every_row_to_the_whole_url() {
        use super::{Row, view_urls};
        let url = "https://example.com/a/very/long/path/that/wraps";
        let view = MessageView {
            brief: vec![("List-Help".into(), "<https://lists.example/help>".into())],
            all: vec![],
            body: format!("see {url} now\nsee {url} again"),
        };
        let re = default_quote_re();
        let style = PagerStyle {
            quote_re: &re,
            markers: true,
            smart_wrap: false,
        };
        let rows = pager_rows(&view, 21, false, &style, false);
        // The header wraps too, its URL linked whole from each row,
        // the continuation's link past the indent.
        let header = rows
            .iter()
            .take_while(|r| r.kind == RowKind::Header)
            .count();
        assert!(header > 1, "{header}");
        let linked: Vec<&Row> = rows[..header]
            .iter()
            .filter(|r| !r.links.is_empty())
            .collect();
        assert!(!linked.is_empty());
        for r in &linked {
            assert!(
                r.links
                    .iter()
                    .all(|l| l.url == "https://lists.example/help")
            );
        }
        let covered: String = linked
            .iter()
            .flat_map(|r| r.links.iter().map(|l| r.text[l.start..l.end].to_string()))
            .collect();
        assert_eq!(covered, "https://lists.example/help");
        // Every row the URL touches links to all of it; the text the
        // link covers is what is on the row, after the "+" marker.
        let body: Vec<&Row> = rows[header + 1..]
            .iter()
            .filter(|r| !r.links.is_empty())
            .collect();
        assert!(body.len() >= 4, "{}", body.len());
        assert!(body.iter().all(|r| r.links.iter().all(|l| l.url == url)));
        // The first line's rows run up to the one holding " now".
        let end = rows.iter().position(|r| r.text.contains("now")).unwrap();
        let covered: String = rows[header + 1..=end]
            .iter()
            .flat_map(|r| {
                r.links.iter().map(|l| {
                    r.text
                        .chars()
                        .skip(l.start)
                        .take(l.end - l.start)
                        .collect::<String>()
                })
            })
            .collect();
        assert_eq!(covered, url);
        assert_eq!(
            rows[header + 2].links[0].start,
            1,
            "after the marker: {:?}",
            rows[header + 2].text
        );
        assert_eq!(
            view_urls(&view),
            vec!["https://lists.example/help".to_string(), url.to_string()]
        );
    }

    #[test]
    fn a_long_header_wraps_between_addresses_with_indented_rows() {
        let cc: Vec<String> = (1..=12).map(|i| format!("p{i}@example.com")).collect();
        let cc = cc.join(", ");
        let view = MessageView {
            brief: vec![
                ("Cc".into(), cc.clone()),
                ("Subject".into(), "hi https://example.com/x".into()),
            ],
            all: Vec::new(),
            body: "body".into(),
        };
        let re = default_quote_re();
        let style = PagerStyle {
            quote_re: &re,
            markers: true,
            smart_wrap: false,
        };
        let rows = pager_rows(&view, 60, false, &style, false);
        let cc_rows: Vec<&super::Row> = rows
            .iter()
            .take_while(|r| !r.text.starts_with("Subject"))
            .collect();
        assert!(
            cc_rows.len() > 1,
            "{:?}",
            cc_rows.iter().map(|r| &r.text).collect::<Vec<_>>()
        );
        assert!(cc_rows[0].text.starts_with("Cc: p1@example.com,"));
        for r in &cc_rows {
            assert_eq!(r.kind, RowKind::Header);
            assert!(r.text.chars().count() < 60, "{:?}", r.text);
        }
        for r in &cc_rows[1..] {
            assert!(r.text.starts_with("    p"), "{:?}", r.text);
        }
        // Nothing lost: the rows put back together are the header.
        let joined: Vec<&str> = cc_rows.iter().map(|r| r.text.trim()).collect();
        assert_eq!(joined.join(" "), format!("Cc: {cc}"));
        // A short header stays one row, its link where it was.
        let subject = &rows[cc_rows.len()];
        assert_eq!(subject.text, "Subject: hi https://example.com/x");
        assert_eq!(subject.links[0].start, 12);
    }

    #[test]
    fn rows_classify_and_hide_quoted() {
        let view = MessageView {
            brief: vec![("From".into(), "jane@example.com".into())],
            all: vec![("From".into(), "jane@example.com".into())],
            body: "top\n> one\n> > two\n[-- marker --]\ntail".into(),
        };
        let re = default_quote_re();
        let style = PagerStyle {
            quote_re: &re,
            markers: true,
            smart_wrap: true,
        };
        let rows = pager_rows(&view, 80, false, &style, false);
        let kinds: Vec<RowKind> = rows.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            vec![
                RowKind::Header,
                RowKind::Text, // separator
                RowKind::Text,
                RowKind::Quoted(1),
                RowKind::Quoted(2),
                RowKind::Marker,
                RowKind::Text,
            ]
        );
        // T drops the quoted rows for every consumer at once.
        let hidden = pager_rows(&view, 80, false, &style, true);
        assert_eq!(hidden.len(), rows.len() - 2);
        assert!(hidden.iter().all(|r| !matches!(r.kind, RowKind::Quoted(_))));
    }

    #[test]
    fn wrap_short_line_untouched() {
        assert_eq!(wrap_line_with("hello", 10, true), vec!["hello"]);
        assert_eq!(wrap_line_with("", 10, true), vec![""]);
    }

    #[test]
    fn wrap_breaks_at_word_boundary() {
        assert_eq!(
            wrap_line_with("the quick brown fox", 10, true),
            vec!["the quick", "brown fox"]
        );
    }

    #[test]
    fn without_smart_wrap_a_line_breaks_at_the_column() {
        // mutt's $smart_wrap off: the break lands on the width, not
        // on the last space before it.
        assert_eq!(
            wrap_line_with("alpha beta gamma", 10, false),
            vec!["alpha beta", "gamma"]
        );
        assert_eq!(
            wrap_line_with("alpha beta gamma", 10, true),
            vec!["alpha", "beta gamma"]
        );
    }

    #[test]
    fn wrap_hard_breaks_long_words() {
        assert_eq!(
            wrap_line_with("abcdefghij", 4, true),
            vec!["abcd", "efgh", "ij"]
        );
    }

    #[test]
    fn humanize_size_ranges() {
        assert_eq!(humanize_size(0), "0");
        assert_eq!(humanize_size(999), "999");
        assert_eq!(humanize_size(2048), "2.0K");
        assert_eq!(humanize_size(204800), "200K");
        assert_eq!(humanize_size(2 * 1024 * 1024), "2.0M");
    }

    #[test]
    fn recenter_scrolls_a_line_or_turns_a_page() {
        let scroll = Menu {
            scroll: true,
            context: 0,
            move_off: true,
        };
        let page = Menu {
            scroll: false,
            context: 0,
            move_off: true,
        };
        // Moving down off a 10-row screen: scrolling shows one more
        // line, paging turns the whole page (mutt's default).
        assert_eq!(recenter(0, 10, 10, 100, scroll), 1);
        assert_eq!(recenter(0, 10, 10, 100, page), 10);
        // Moving up off the top is symmetrical.
        assert_eq!(recenter(20, 19, 10, 100, scroll), 19);
        assert_eq!(recenter(20, 19, 10, 100, page), 10);
        // On screen already: nothing moves.
        assert_eq!(recenter(20, 25, 10, 100, scroll), 20);
        assert_eq!(recenter(20, 25, 10, 100, page), 20);
    }

    #[test]
    fn recenter_keeps_context_lines() {
        let m = Menu {
            scroll: true,
            context: 3,
            move_off: true,
        };
        // The cursor stays three rows clear of the bottom edge.
        assert_eq!(recenter(0, 7, 10, 100, m), 1);
        // And of the top edge.
        assert_eq!(recenter(20, 22, 10, 100, m), 19);
        // Context is capped at half the screen (a 4-row screen: 2).
        let big = Menu {
            scroll: true,
            context: 9,
            move_off: true,
        };
        assert_eq!(recenter(0, 2, 4, 100, big), 1);
    }

    #[test]
    fn recenter_move_off_pins_the_bottom() {
        let stuck = Menu {
            scroll: true,
            context: 0,
            move_off: false,
        };
        // Fewer entries than rows: the top is always the top.
        assert_eq!(recenter(3, 4, 10, 5, stuck), 0);
        // The last page stays full: top never passes max - rows.
        assert_eq!(recenter(95, 99, 10, 100, stuck), 90);
        // With move_off (the default) it may.
        let free = Menu {
            scroll: true,
            context: 0,
            move_off: true,
        };
        assert_eq!(recenter(95, 99, 10, 100, free), 95);
    }

    #[test]
    fn search_lines_steps_and_wraps() {
        use super::search_lines;
        use rmut_core::pattern::Matcher;
        let lines: Vec<String> = ["alpha", "the needle", "beta", "a Needle too"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let m = Matcher::new("needle");
        // Forward from the top: the next hit, no wrap; case-insensitive.
        assert_eq!(search_lines(&lines, &m, 0, true), Some((1, false)));
        assert_eq!(search_lines(&lines, &m, 1, true), Some((3, false)));
        // Past the last hit it wraps to the first.
        assert_eq!(search_lines(&lines, &m, 3, true), Some((1, true)));
        // Backwards, with and without the wrap.
        assert_eq!(search_lines(&lines, &m, 3, false), Some((1, false)));
        assert_eq!(search_lines(&lines, &m, 1, false), Some((3, true)));
        // No match, and the empty pager.
        assert_eq!(search_lines(&lines, &Matcher::new("zzz"), 0, true), None);
        assert_eq!(search_lines::<&str>(&[], &m, 0, true), None);
        // A regex argument works like the patterns do.
        let re = Matcher::new("^bet.");
        assert_eq!(search_lines(&lines, &re, 0, true), Some((2, false)));
    }
}
