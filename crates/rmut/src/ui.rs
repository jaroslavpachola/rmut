use ratatui::Frame;
use ratatui::backend::{Backend, CrosstermBackend};
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use rmut_core::message::Part;
use std::fmt::Write as _;

use rmut_front::pager::{Menu, PagerStyle, Row, RowKind, humanize_size, recenter};
use rmut_front::status;

use crate::app::{App, Mode, Pager, Prompt};
use crate::theme;

const INDEX_HELP: &str = "?:Help q:Quit Enter:View m:New r:Reply g:Grp f:Fwd d:Del u:Undel F:Flag t:Tag s:Save o:Sort l:Limit /:Find c:Mbox y:Fldrs v:Parts p:Print $:Sync";
const PAGER_HELP: &str = "?:Help q:Back Enter:Scroll Space/-:Page j/k:Msg /:Find r:Reply f:Fwd d:Del s:Save h:Hdrs v:Parts p:Print";
const ATTACH_HELP: &str = "q:Back j/k:Move Enter:View m:Mailcap T:Text R:Render s:Save y:Copy |:Pipe p:Print f:Fwd d/u:Del/Undel";
const FOLDERS_HELP: &str = "q:Back j/k:Move Enter:Open c:Browse C:Create d:Del r:Rename s/u:Sub";
const COMPOSE_HELP: &str = "y:Send e:Edit Enter:View t:To c:Cc b:Bcc s:Subj a:Attach A:AttMsg n:New D:Detach d:Desc ^T:Type ^O:Name u:Unlink K/J:Move w:Write i:Spell f:Fcc p:PGP M:Markdown P:Postpone q:Quit";
const HELP_HELP: &str = "q:Back j/k:Scroll Space/-:Page";
const POSTPONED_HELP: &str = "q:Back j/k:Move Enter:Recall d:Del u:Undel";
const URLS_HELP: &str = "q:Back j/k:Move Enter:Open y:Copy";
const FILES_HELP: &str = "q:Back j/k:Move Enter:Select t:Tag c:Chdir";

/// The help bar's height: mutt's $help, without which the top line
/// goes to the content.
pub fn help_rows(config: &rmut_core::config::Config) -> u16 {
    match config.ui.help() {
        true => 1,
        false => 0,
    }
}

/// The rows left for the index or the message: the screen less the
/// help bar, the status bar and the message line.
pub fn content_rows(config: &rmut_core::config::Config, height: usize) -> usize {
    height
        .saturating_sub(usize::from(help_rows(config)) + 2)
        .max(1)
}

/// A URL on screen: `width` cells from (`x`, `y`). The frame is
/// drawn first; these are written over it as OSC 8 hyperlinks.
pub struct ScreenLink {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub url: String,
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    let mut links = Vec::new();
    // mutt's four regions: the help bar, the mailbox or message, the
    // status bar, and the message line under it. The message line is
    // always there, empty when there is nothing to say, so a note
    // never crowds the status bar out and the content never jumps.
    // mutt's $status_on_top: the status and message rows go just under
    // the help bar rather than at the bottom.
    let on_top = app.session.config.ui.status_on_top();
    let help_rows = help_rows(&app.session.config);
    let areas: [Rect; 4] = if on_top {
        Layout::vertical([
            Constraint::Length(help_rows),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(frame.area())
    } else {
        Layout::vertical([
            Constraint::Length(help_rows),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(frame.area())
    };
    let (help_area, content_area, status_area, message_area) = if on_top {
        (areas[0], areas[3], areas[1], areas[2])
    } else {
        (areas[0], areas[1], areas[2], areas[3])
    };

    let help = match app.mode {
        Mode::Index => INDEX_HELP,
        Mode::Pager(_) => PAGER_HELP,
        Mode::Attach { .. } => ATTACH_HELP,
        Mode::Compose { .. } => COMPOSE_HELP,
        Mode::Folders(_) => FOLDERS_HELP,
        Mode::Postponed { .. } => POSTPONED_HELP,
        Mode::Query { .. } => rmut_front::book::HELP,
        Mode::Urls { .. } => URLS_HELP,
        Mode::Help { .. } => HELP_HELP,
        Mode::Files { .. } => FILES_HELP,
        Mode::Triage { .. } => rmut_front::triage::HELP,
        Mode::Rules { .. } => rmut_front::rules::HELP,
        Mode::RuleList { .. } => rmut_front::rule_list::HELP,
    };
    if help_rows > 0 {
        frame.render_widget(
            Line::from(help).style(theme::style(app.theme.bar_style())),
            help_area,
        );
    }

    if matches!(app.mode, Mode::Pager(_)) {
        // Optionally keep a slice of the index visible above the pager
        // (mutt's pager_index_lines).
        let index_lines = app
            .session
            .config
            .pager
            .index_lines
            .min(content_area.height.saturating_sub(1));
        let pager_area = if index_lines > 0 {
            let [index_area, pager_area] =
                Layout::vertical([Constraint::Length(index_lines), Constraint::Min(1)])
                    .areas(content_area);
            draw_index(frame, index_area, app);
            pager_area
        } else {
            content_area
        };
        if let Mode::Pager(pager) = &app.mode {
            links = draw_pager(frame, pager_area, app, pager);
        }
    } else {
        // The sidebar takes a left slice of the index view.
        let content_area = if matches!(app.mode, Mode::Index) && app.sidebar_visible {
            let width = app
                .session
                .config
                .sidebar
                .width
                .clamp(10, (content_area.width / 2).max(10));
            let [side_area, rest] =
                Layout::horizontal([Constraint::Length(width), Constraint::Min(1)])
                    .areas(content_area);
            draw_sidebar(frame, side_area, app);
            rest
        } else {
            content_area
        };
        match &app.mode {
            Mode::Index => draw_index(frame, content_area, app),
            Mode::Pager(_) => unreachable!(),
            Mode::Compose { sel } => draw_compose(frame, content_area, app, *sel),
            Mode::Attach {
                msg_path,
                parts,
                sel,
                ..
            } => {
                let marked = |i: usize| app.session.part_marked(msg_path, i);
                draw_attach(frame, content_area, parts, *sel, &marked)
            }
            Mode::Folders(rmut_front::folders::Browser { dirs, sel, .. }) => {
                let several = app.session.config.accounts.len() > 1;
                draw_folders(frame, content_area, dirs, *sel, several)
            }
            Mode::Postponed {
                drafts,
                sel,
                deleted,
            } => draw_postponed(frame, content_area, drafts, *sel, deleted, &app.theme),
            Mode::Query { book } => draw_list(frame, content_area, &book.rows(), book.sel),
            Mode::Urls { urls, sel, .. } => {
                draw_list(frame, content_area, urls, *sel);
                // Each entry is a link itself, after its number, on the
                // rows the list shows.
                let rows = content_area.height as usize;
                let first = first_row(*sel, rows);
                for (row, url) in urls.iter().skip(first).take(rows).enumerate() {
                    links.push(ScreenLink {
                        x: content_area.x + 4,
                        y: content_area.y + row as u16,
                        width: (Span::raw(url.as_str()).width() as u16)
                            .min(content_area.width.saturating_sub(4)),
                        url: url.clone(),
                    });
                }
            }
            Mode::Help { lines, scroll } => draw_help(frame, content_area, lines, *scroll),
            Mode::Files { browser, .. } => draw_files(frame, content_area, browser),
            Mode::Triage { review } => draw_triage(frame, content_area, review),
            Mode::Rules { review } => draw_rules(frame, content_area, review.lines(), review.top),
            Mode::RuleList { list } => draw_rules(frame, content_area, list.lines(), list.top),
        }
    }
    draw_status_bar(frame, status_area, app, content_area.height);
    draw_message_line(frame, message_area, app);
    app.screen_links = links;
}

/// A link's URL and the cells it covers, positions and all.
pub type LinkCells = (String, Vec<(u16, u16, Cell)>);

/// The cells under each screen link, as the frame left them: what
/// [`write_hyperlinks`] writes again, inside the link.
pub fn link_cells(buffer: &Buffer, links: &[ScreenLink]) -> Vec<LinkCells> {
    links
        .iter()
        // A URL that could smuggle a terminal sequence stays plain.
        .filter(|l| !l.url.chars().any(char::is_control))
        .map(|l| {
            let cells = (l.x..l.x.saturating_add(l.width))
                .filter_map(|x| buffer.cell((x, l.y)).map(|c| (x, l.y, c.clone())))
                .collect();
            (l.url.clone(), cells)
        })
        .collect()
}

/// OSC 8 over the frame just drawn: each link's cells written again
/// between the open and close sequences, in their own styles, with the
/// cursor put back where the frame left it. The pieces of a URL the
/// pager wrapped share an id, so a terminal treats them as one link.
pub fn write_hyperlinks(
    backend: &mut CrosstermBackend<std::io::Stdout>,
    links: &[LinkCells],
) -> std::io::Result<()> {
    use std::io::Write;
    write!(backend, "\x1b7")?;
    for (url, cells) in links {
        let id = links.iter().position(|(u, _)| u == url).unwrap_or(0);
        write!(backend, "\x1b]8;id=rmut{id};{url}\x1b\\")?;
        backend.draw(cells.iter().map(|(x, y, cell)| (*x, *y, cell)))?;
        write!(backend, "\x1b]8;;\x1b\\")?;
    }
    write!(backend, "\x1b8")?;
    Backend::flush(backend)
}

/// Mutt's compose menu: header lines, then the attachment table with
/// the selection highlighted.
fn draw_compose(frame: &mut Frame, area: Rect, app: &App, sel: usize) {
    let mut lines: Vec<Line> = Vec::new();
    let header_color = theme::color(app.theme.header);
    for (name, value) in app.compose_header_lines() {
        lines.push(Line::from(vec![
            Span::styled(format!("{name:>9}: "), Style::new().fg(header_color).bold()),
            Span::raw(value),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "-- Attachments",
        Style::new().fg(header_color).bold(),
    ));
    for (i, entry) in app.compose_entries().into_iter().enumerate() {
        let text = format!(" {:>2} {entry}", i + 1);
        lines.push(if i == sel {
            Line::styled(text, Style::new().add_modifier(Modifier::REVERSED))
        } else {
            Line::raw(text)
        });
    }
    frame.render_widget(Paragraph::new(lines), area);
}

// ---- sidebar ----

/// A short label for a sidebar entry: the folder part of an `imap:`
/// spec, the last path component of a local maildir.
fn sidebar_label(spec: &str, several_accounts: bool) -> &str {
    if spec.starts_with("imap:") {
        return rmut_core::remote::display_spec(spec, several_accounts);
    }
    spec.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(spec)
}

fn draw_sidebar(frame: &mut Frame, area: Rect, app: &App) {
    let width = area.width as usize;
    let several = app.session.config.accounts.len() > 1;
    let mut lines = Vec::new();
    for (i, (spec, new)) in app.sidebar.iter().enumerate().take(area.height as usize) {
        let open = app.sidebar_open == Some(i);
        let label = sidebar_label(spec, several);
        let mut text = format!("{}{label}", if open { ">" } else { " " });
        if *new > 0 {
            let _ = write!(text, " ({new})");
        }
        let mut chars: Vec<char> = text.chars().collect();
        chars.truncate(width.saturating_sub(1));
        let text: String = chars.into_iter().collect();
        let mut style = Style::new();
        if i == app.sidebar_sel {
            style = style.add_modifier(Modifier::REVERSED);
        }
        if *new > 0 {
            style = style.add_modifier(Modifier::BOLD);
        }
        lines.push(Line::from(Span::styled(
            format!("{:<w$}\u{2502}", text, w = width.saturating_sub(1)),
            style,
        )));
    }
    // Continue the separator down the empty rows.
    for _ in lines.len()..area.height as usize {
        lines.push(Line::from(format!(
            "{:<w$}\u{2502}",
            "",
            w = width.saturating_sub(1)
        )));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

// ---- index ----

fn draw_index(frame: &mut Frame, area: Rect, app: &mut App) {
    if app.session.visible.is_empty() {
        let text = if app.session.limit.is_some() {
            "No messages match the limit (l clears it)."
        } else {
            "No mail in mailbox."
        };
        frame.render_widget(Paragraph::new(text).dim(), area);
        return;
    }
    let rows = area.height as usize;
    let ui = &app.session.config.ui;
    let arrow = ui.arrow_cursor();
    // Keep the selection visible, the way mutt's menu does.
    app.index_offset = recenter(
        app.index_offset,
        app.session.sel,
        rows,
        app.session.visible.len(),
        Menu {
            scroll: ui.menu_scroll(),
            context: ui.menu_context,
            move_off: ui.menu_move_off(),
        },
    );
    let width = area.width as usize;
    let mut lines = Vec::with_capacity(rows);
    let id_counts = rmut_front::index::id_counts(&app.session, &app.index_rules);
    for (vi, &mi) in app
        .session
        .visible
        .iter()
        .enumerate()
        .skip(app.index_offset)
        .take(rows)
    {
        let (text, style) = rmut_front::index::row(
            &app.session,
            &app.theme,
            &app.index_rules,
            &id_counts,
            vi,
            mi,
        );
        let text = format!("{text:<width$}");
        let mut style = theme::style(style);
        // mutt's $arrow_cursor: an arrow marks the selection instead
        // of reverse video.
        let text = if arrow {
            format!("{}{text}", if vi == app.session.sel { "->" } else { "  " })
        } else {
            if vi == app.session.sel {
                style = style.add_modifier(Modifier::REVERSED);
            }
            text
        };
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn draw_pager(frame: &mut Frame, area: Rect, app: &App, pager: &Pager) -> Vec<ScreenLink> {
    let rows = pager.rows.rows(
        &pager.view,
        app.pager_wrap(area.width as usize),
        pager.full_headers,
        &PagerStyle::of(&app.session.config, &app.session.quote_re),
        pager.hide_quoted,
    );
    let mut visible: Vec<Line> = rows
        .iter()
        .skip(pager.scroll)
        .take(area.height as usize)
        .map(|row| style_row(row, app))
        .collect();
    let mut links = Vec::new();
    for (y, row) in rows
        .iter()
        .skip(pager.scroll)
        .take(area.height as usize)
        .enumerate()
    {
        for link in &row.links {
            let cols = |from: usize, to: usize| {
                let text: String = row.text.chars().skip(from).take(to - from).collect();
                Span::raw(text).width() as u16
            };
            let x = cols(0, link.start);
            if x >= area.width {
                continue;
            }
            links.push(ScreenLink {
                x: area.x + x,
                y: area.y + y as u16,
                width: cols(link.start, link.end).min(area.width - x),
                url: link.url.clone(),
            });
        }
    }
    // mutt's $tilde: mark the void below end-of-message.
    if app.session.config.pager.tilde {
        while visible.len() < area.height as usize {
            visible.push(Line::raw("~"));
        }
    }
    frame.render_widget(Paragraph::new(visible), area);
    links
}

/// One pager row as styled spans: the base from its kind, then
/// `[[color_body]]` spans, then search hits on top (body rows only).
fn style_row(row: &Row, app: &App) -> Line<'static> {
    let header_style = Style::new().fg(theme::color(app.theme.header)).bold();
    match row.kind {
        // A wrapped header's continuation row is all value.
        RowKind::Header if row.text.starts_with(' ') => Line::raw(row.text.clone()),
        RowKind::Header => match row.text.split_once(": ") {
            Some((name, value)) => Line::from(vec![
                Span::styled(format!("{name}: "), header_style),
                Span::raw(value.to_string()),
            ]),
            None => Line::styled(row.text.clone(), header_style),
        },
        RowKind::Marker => Line::styled(row.text.clone(), header_style),
        RowKind::Quoted(depth) => {
            let base = match app.theme.quoted.len() {
                0 => Style::new(),
                n => Style::new().fg(theme::color(app.theme.quoted[(depth - 1) % n])),
            };
            body_line(&row.text, base, app)
        }
        RowKind::Text => body_line(&row.text, Style::new(), app),
    }
}

fn body_line(text: &str, base: Style, app: &App) -> Line<'static> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.is_empty() {
        return Line::raw(String::new());
    }
    let mut styles = vec![base; chars.len()];
    let paint = |styles: &mut Vec<Style>, start: usize, end: usize, patch: Style| {
        for (i, (off, _)) in chars.iter().enumerate() {
            if *off >= start && *off < end {
                styles[i] = styles[i].patch(patch);
            }
        }
    };
    for (re, style) in &app.body_rules {
        for m in re.find_iter(text) {
            paint(&mut styles, m.start(), m.end(), theme::style(*style));
        }
    }
    if !app.pager_search_off
        && let Some(matcher) = &app.pager_search
    {
        for (start, end) in matcher.find_ranges(text) {
            paint(&mut styles, start, end, theme::style(app.theme.search));
        }
    }
    // Group equal-style runs into spans.
    let mut spans: Vec<Span> = Vec::new();
    let mut cur = String::new();
    let mut cur_style = styles[0];
    for (i, (_, c)) in chars.iter().enumerate() {
        if styles[i] != cur_style {
            spans.push(Span::styled(std::mem::take(&mut cur), cur_style));
            cur_style = styles[i];
        }
        cur.push(*c);
    }
    spans.push(Span::styled(cur, cur_style));
    Line::from(spans)
}

// ---- help ----

fn draw_help(frame: &mut Frame, area: Rect, lines: &[String], scroll: usize) {
    let visible: Vec<Line> = lines
        .iter()
        .skip(scroll)
        .take(area.height as usize)
        .map(|l| Line::raw(l.as_str()))
        .collect();
    frame.render_widget(Paragraph::new(visible), area);
}

/// The triage review: the digest, then the proposals, the one under
/// the cursor reversed, scrolled to the review's own `top`.
fn draw_triage(frame: &mut Frame, area: Rect, review: &rmut_front::triage::Review) {
    use rmut_front::triage::Line as Row;
    let visible: Vec<Line> = review
        .lines()
        .into_iter()
        .skip(review.top)
        .take(area.height as usize)
        .map(|row| match row {
            Row::Text(text) => Line::raw(text),
            Row::Heading(text) => Line::styled(text, Style::new().add_modifier(Modifier::BOLD)),
            Row::Item { selected, text, .. } => {
                let style = match selected {
                    true => Style::new().add_modifier(Modifier::REVERSED),
                    false => Style::new(),
                };
                Line::styled(
                    format!("{text:<width$}", width = area.width as usize),
                    style,
                )
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(visible), area);
}

/// The rules' two screens, the review of a run and the list of the
/// saved ones: their rows from `top` on, the one under the cursor
/// reversed.
fn draw_rules(frame: &mut Frame, area: Rect, lines: Vec<rmut_front::rules::Line>, top: usize) {
    use rmut_front::rules::Line as Row;
    let visible: Vec<Line> = lines
        .into_iter()
        .skip(top)
        .take(area.height as usize)
        .map(|row| match row {
            Row::Text(text) => Line::raw(text),
            Row::Heading(text) => Line::styled(text, Style::new().add_modifier(Modifier::BOLD)),
            Row::Item { selected, text, .. } => {
                let style = match selected {
                    true => Style::new().add_modifier(Modifier::REVERSED),
                    false => Style::new(),
                };
                Line::styled(
                    format!("{text:<width$}", width = area.width as usize),
                    style,
                )
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(visible), area);
}

// ---- attachments ----

fn draw_attach(
    frame: &mut Frame,
    area: Rect,
    parts: &[Part],
    sel: usize,
    marked: &dyn Fn(usize) -> bool,
) {
    let width = area.width as usize;
    let rows = area.height as usize;
    let mut lines = Vec::new();
    for (i, part) in parts
        .iter()
        .enumerate()
        .skip(first_row(sel, rows))
        .take(rows)
    {
        let text = format!(
            "{:>3} {} [{:<24}] {:>6}  {}{}",
            i + 1,
            if marked(i) { 'D' } else { ' ' },
            part.mimetype,
            humanize_size(part.size as u64),
            rmut_front::attach::part_tree(part),
            rmut_front::attach::part_title(part),
        );
        let text = format!("{text:<width$}");
        let mut style = Style::new();
        if i == sel {
            style = style.add_modifier(Modifier::REVERSED);
        }
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

// ---- folders ----

fn draw_folders(
    frame: &mut Frame,
    area: Rect,
    dirs: &[(String, usize)],
    sel: usize,
    several_accounts: bool,
) {
    let width = area.width as usize;
    let rows = area.height as usize;
    // Keep the selection on screen in deep directory listings.
    let mut lines = Vec::new();
    for (i, (dir, new)) in dirs
        .iter()
        .enumerate()
        .skip(first_row(sel, rows))
        .take(rows)
    {
        let dir = rmut_core::remote::display_spec(dir, several_accounts);
        let mut text = format!("{:>3} {dir}", i + 1);
        if *new > 0 {
            let _ = write!(text, " ({new} new)");
        }
        let text = format!("{text:<width$}");
        let mut style = Style::new();
        if i == sel {
            style = style.add_modifier(Modifier::REVERSED);
        }
        if *new > 0 {
            style = style.add_modifier(Modifier::BOLD);
        }
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// The first row a list of `rows` lines shows so that `sel` is on
/// screen: the top until the selection runs past the bottom.
fn first_row(sel: usize, rows: usize) -> usize {
    (sel + 1).saturating_sub(rows)
}

/// A plain numbered pick-list (query results).
fn draw_list(frame: &mut Frame, area: Rect, items: &[String], sel: usize) {
    let width = area.width as usize;
    let rows = area.height as usize;
    let mut lines = Vec::new();
    for (i, item) in items
        .iter()
        .enumerate()
        .skip(first_row(sel, rows))
        .take(rows)
    {
        let text = format!("{:>3} {}", i + 1, item);
        let text = format!("{text:<width$}");
        let mut style = Style::new();
        if i == sel {
            style = style.add_modifier(Modifier::REVERSED);
        }
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn draw_postponed(
    frame: &mut Frame,
    area: Rect,
    drafts: &[(std::path::PathBuf, String)],
    sel: usize,
    deleted: &[bool],
    theme_slots: &rmut_front::theme::Theme,
) {
    let width = area.width as usize;
    let rows = area.height as usize;
    let mut lines = Vec::new();
    for (i, (_, label)) in drafts
        .iter()
        .enumerate()
        .skip(first_row(sel, rows))
        .take(rows)
    {
        // A draft marked with d looks as a deleted message does in
        // the index: a D, the theme's deleted color (R133).
        let marked = deleted.get(i).copied().unwrap_or(false);
        let (text, style) = rmut_front::compose::postponed_row(i + 1, label, marked, theme_slots);
        let text = format!("{text:<width$}");
        let mut style = theme::style(style);
        if i == sel {
            style = style.add_modifier(Modifier::REVERSED);
        }
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

/// The file browser: one row per entry, scrolled to keep the cursor
/// in view, tagged rows marked.
fn draw_files(frame: &mut Frame, area: Rect, browser: &rmut_front::files::Browser) {
    let width = area.width as usize;
    let height = (area.height as usize).max(1);
    let top = browser.sel.saturating_sub(height - 1);
    let mut lines = Vec::new();
    for (i, entry) in browser.entries.iter().enumerate().skip(top).take(height) {
        let text = format!("{:>3} {}", i + 1, entry.row());
        let text = format!("{text:<width$}");
        let mut style = Style::new();
        if entry.tagged {
            style = style.add_modifier(Modifier::BOLD);
        }
        if i == browser.sel {
            style = style.add_modifier(Modifier::REVERSED);
        }
        lines.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

// ---- the two bottom lines: status bar, then the message line ----

/// mutt's status bar: what mailbox this is and what is in it. It says
/// the same thing whatever else is going on, so a note or a prompt
/// never costs you the mailbox you are looking at.
fn draw_status_bar(frame: &mut Frame, area: Rect, app: &App, content_height: u16) {
    let text = match &app.mode {
        Mode::Pager(pager) => {
            let height = content_height.saturating_sub(app.session.config.pager.index_lines);
            status::pager_status(
                &app.session,
                &status::PagerView {
                    view: &pager.view,
                    rows: &pager.rows,
                    scroll: pager.scroll,
                    full_headers: pager.full_headers,
                    hide_quoted: pager.hide_quoted,
                },
                height as usize,
                area.width as usize,
            )
        }
        Mode::Compose { .. } => format!(
            "---rmut: compose [Atts:{}]",
            app.compose_entries().len().saturating_sub(1)
        ),
        Mode::Attach { parts, .. } => format!("---rmut: attachments [Parts:{}]", parts.len()),
        Mode::Folders(browser) => format!("---rmut: mailboxes [Found:{}]", browser.dirs.len()),
        Mode::Postponed { drafts, .. } => {
            format!("---rmut: postponed drafts [Found:{}]", drafts.len())
        }
        Mode::Query { book } => {
            format!("---rmut: address book [Found:{}]", book.entries.len())
        }
        Mode::Urls { urls, .. } => format!("---rmut: links [URLs:{}]", urls.len()),
        Mode::Help { .. } => "---rmut: help".to_string(),
        Mode::Triage { review } => review.status(),
        Mode::Rules { review } => review.status(),
        Mode::RuleList { list } => list.status(),
        Mode::Files { browser, .. } => match browser.tagged_count() {
            0 => format!(
                "---rmut: {} [Files:{}]",
                browser.title(),
                browser.entries.len()
            ),
            n => format!(
                "---rmut: {} [Files:{} Tagged:{n}]",
                browser.title(),
                browser.entries.len()
            ),
        },
        Mode::Index => status::index_status(
            &app.session,
            app.index_offset,
            area.width as usize,
            content_height as usize,
        ),
    };
    frame.render_widget(
        Line::from(text).style(theme::style(app.theme.bar_style())),
        area,
    );
}

/// mutt's message line: the prompt you are answering, or the last
/// thing rmut had to say, and empty when it has nothing.
fn draw_message_line(frame: &mut Frame, area: Rect, app: &App) {
    if let Some(prompt) = &app.prompt {
        let mut spans: Vec<Span> = match prompt {
            // The marker sits at the cursor, which stays in view; a
            // selection is in reverse video (R147).
            Prompt::Line { label, edit, .. } => {
                rmut_front::editor::prompt_line_parts(label, edit, area.width as usize)
                    .into_iter()
                    .map(|(text, selected)| match selected {
                        true => Span::styled(text, Style::new().reversed()),
                        false => Span::raw(text),
                    })
                    .collect()
            }
            Prompt::Key { label, .. } => vec![Span::raw(label.clone())],
        };
        // Completion hints and the like show behind the input.
        if let Some(notice) = app.notice() {
            spans.push(Span::raw(format!("  [{}]", notice.text())));
        }
        frame.render_widget(Line::from(spans), area);
        return;
    }
    let Some(notice) = app.notice() else {
        return;
    };
    let line = Line::from(notice.text());
    let line = match notice.is_error() {
        true => line.style(theme::style(app.theme.error)),
        false => line,
    };
    frame.render_widget(line, area);
}
