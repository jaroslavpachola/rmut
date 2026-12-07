//! The compose menu as text: the draft's header lines and its
//! attachment table, what both front ends draw on the compose screen.

use rmut_core::{compose, maildir};
use rmut_session::{Session, default_from, draft_full, header_value};
use std::fmt::Write as _;

use crate::pager::humanize_size;

/// Header lines the compose menu shows; From falls back to the
/// identity that send would use.
pub fn header_lines(session: &Session) -> Vec<(&'static str, String)> {
    let head = session.draft_head();
    let get = |n: &str| header_value(&head, n).unwrap_or_default();
    let from = match header_value(&head, "From") {
        Some(f) => f,
        None => session
            .current_identity(&[])
            .from_line()
            .unwrap_or_else(|| default_from(&maildir::hostname())),
    };
    let security = session
        .draft()
        .map(|c| c.security_label())
        .filter(|l| !l.is_empty())
        .unwrap_or("none");
    let fcc = match session.draft().and_then(|c| c.fcc.clone()) {
        Some(fcc) if fcc.is_empty() => "(no copy)".into(),
        Some(fcc) => fcc,
        None if session.config.mail.copy == Some(false) => "(no copy)".into(),
        None => {
            let default = session.default_fcc(session.draft());
            if default.is_empty() {
                "(nearby Sent maildir)".into()
            } else {
                default
            }
        }
    };
    vec![
        ("From", from),
        ("To", get("To")),
        ("Cc", get("Cc")),
        ("Bcc", get("Bcc")),
        ("Subject", get("Subject")),
        ("Fcc", fcc),
        ("Security", security.to_string()),
        (
            "Markdown",
            match session.draft_markdown() {
                true => "yes (text and html)",
                false => "no",
            }
            .to_string(),
        ),
    ]
}

/// Attachment-table entries: the body, the forwarded original,
/// then every Attach: file, in detach order.
pub fn entries(session: &Session) -> Vec<String> {
    entry_infos(session)
        .into_iter()
        .map(|e| match e.kind {
            EntryKind::Body => format!("{:<28} {:>8}  {}", "(message body)", e.size, e.mime),
            EntryKind::Original => format!(
                "{:<28} {:>8}  {}  forwarded original",
                e.name, e.size, e.mime
            ),
            EntryKind::File => {
                // mutt's table shows the disposition and the unlink
                // mark as one-letter columns; here they read as words.
                let mut marks = String::new();
                if e.inline {
                    marks += " [inline]";
                }
                if e.unlink {
                    marks += " [unlink]";
                }
                if let Some(name) = &e.send_as {
                    let _ = write!(marks, " as {name}");
                }
                format!(
                    "{:<28} {:>8}  {}{}{}",
                    e.name,
                    e.size,
                    e.mime,
                    marks,
                    e.description
                        .as_deref()
                        .map(|d| format!("  ({d})"))
                        .unwrap_or_default(),
                )
            }
        })
        .collect()
}

/// What a compose-menu row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// The draft's text.
    Body,
    /// The message a forward attaches whole.
    Original,
    /// An `Attach:` file.
    File,
}

/// One row of the attachment table, as data, for a front end that
/// lays it out itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryInfo {
    pub kind: EntryKind,
    /// The file's name ("" for the body).
    pub name: String,
    /// Its size, humanized, or "missing!" for a file that is gone.
    pub size: String,
    pub missing: bool,
    pub mime: String,
    pub inline: bool,
    pub unlink: bool,
    /// The name it goes out under, when renamed.
    pub send_as: Option<String>,
    pub description: Option<String>,
}

/// The attachment table's rows: the body, the forwarded original,
/// then every Attach: file, in detach order.
pub fn entry_infos(session: &Session) -> Vec<EntryInfo> {
    let Some(c) = session.draft() else {
        return Vec::new();
    };
    let file_name = |p: &std::path::Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string()
    };
    let mut out = Vec::new();
    let body_size = std::fs::metadata(&c.path).map(|m| m.len()).unwrap_or(0);
    out.push(EntryInfo {
        kind: EntryKind::Body,
        name: String::new(),
        size: humanize_size(body_size),
        missing: false,
        mime: "text/plain".into(),
        inline: true,
        unlink: false,
        send_as: None,
        description: None,
    });
    if let Some(orig) = &c.attach {
        let size = std::fs::metadata(orig).map(|m| m.len()).unwrap_or(0);
        out.push(EntryInfo {
            kind: EntryKind::Original,
            name: file_name(orig),
            size: humanize_size(size),
            missing: false,
            mime: "message/rfc822".into(),
            inline: false,
            unlink: false,
            send_as: None,
            description: None,
        });
    }
    let text = draft_full(c).unwrap_or_default();
    for a in compose::extract_attachments(&text).1 {
        let (size, missing) = match std::fs::metadata(&a.path) {
            Ok(m) => (humanize_size(m.len()), false),
            Err(_) => ("missing!".into(), true),
        };
        out.push(EntryInfo {
            kind: EntryKind::File,
            name: file_name(&a.path),
            size,
            missing,
            mime: a
                .mime
                .clone()
                .unwrap_or_else(|| compose::content_type(&a.path).to_string()),
            inline: a.inline,
            unlink: a.unlink,
            send_as: a.name.clone(),
            description: a.description.clone(),
        });
    }
    out
}

/// How a compose-menu file is shown: through its `[filters]` command
/// (Enter), its mailcap viewer (V), or as text (Esc v).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Filter,
    Mailcap,
    Text,
}

/// What showing a compose-menu entry comes to, for the front end to
/// put on screen.
#[derive(Debug, PartialEq, Eq)]
pub enum Shown {
    /// Text to read, under a title.
    Text { title: String, text: String },
    /// An interactive mailcap viewer to run; on a terminal of its own
    /// when the entry says it needs one.
    Viewer {
        command: String,
        needs_terminal: bool,
    },
    /// Something failed: an error for the message line.
    Error(String),
    /// Nothing to show, and why.
    Note(String),
    /// No entry under the cursor.
    Nothing,
}

/// The compose menu's entry `sel` shown `how`: the body or the
/// forwarded original as text, an attachment through its `[filters]`
/// command (text/* as it is), its mailcap viewer, or its bytes as
/// text whatever the type.
pub fn view_entry(session: &mut Session, sel: usize, how: View) -> Shown {
    if how != View::Filter {
        let Some(k) = session.attach_index(sel) else {
            return Shown::Nothing;
        };
        let Some(a) = session.attachments().into_iter().nth(k) else {
            return Shown::Nothing;
        };
        let mimetype = a
            .mime
            .clone()
            .unwrap_or_else(|| compose::content_type(&a.path).to_string());
        let name = a.path.display().to_string();
        if how == View::Text {
            return match std::fs::read(&a.path) {
                Ok(bytes) => Shown::Text {
                    title: name,
                    text: String::from_utf8_lossy(&bytes).into_owned(),
                },
                Err(err) => Shown::Error(format!("cannot read {name}: {err}")),
            };
        }
        let entries = session.mailcap();
        let Some(viewer) = rmut_core::mailcap::viewer_for(&entries, &mimetype) else {
            return Shown::Error(format!("no mailcap entry for {mimetype}"));
        };
        let quoted = rmut_core::shell_quote(&name);
        let command = viewer.command.replace("%s", &quoted);
        if !viewer.copious {
            return Shown::Viewer {
                command,
                needs_terminal: viewer.needsterminal,
            };
        }
        return match run_file_filter(&command, &a.path) {
            Ok(text) => Shown::Text { title: name, text },
            Err(err) => Shown::Error(format!("viewer failed: {err}")),
        };
    }
    let Some(c) = session.draft() else {
        return Shown::Nothing;
    };
    let has_orig = c.attach.is_some();
    if sel == 0 {
        // The body is the file as edited, minus a header block when
        // edit_headers keeps one in the file.
        let content = std::fs::read_to_string(&c.path).unwrap_or_default();
        let text = match &c.hidden_head {
            Some(_) => content,
            None => match content.split_once("\n\n") {
                Some((_, b)) => b.to_string(),
                None => content,
            },
        };
        return Shown::Text {
            title: "Message body".into(),
            text,
        };
    }
    if has_orig && sel == 1 {
        let path = c.attach.clone().unwrap_or_default();
        return Shown::Text {
            title: "Forwarded original".into(),
            text: rmut_core::message::body_text(&path).unwrap_or_default(),
        };
    }
    let k = sel - 1 - usize::from(has_orig);
    let full = draft_full(c).unwrap_or_default();
    let Some(a) = compose::extract_attachments(&full).1.into_iter().nth(k) else {
        return Shown::Nothing;
    };
    let mimetype = a
        .mime
        .clone()
        .unwrap_or_else(|| compose::content_type(&a.path).to_string());
    let name = a.path.display().to_string();
    match session.display.filters.get(mimetype.as_str()) {
        Some(command) => match run_file_filter(command, &a.path) {
            Ok(text) => Shown::Text { title: name, text },
            Err(err) => Shown::Error(format!("filter failed: {err}")),
        },
        None if mimetype.starts_with("text/") => match std::fs::read_to_string(&a.path) {
            Ok(text) => Shown::Text { title: name, text },
            Err(err) => Shown::Error(format!("cannot read {name}: {err}")),
        },
        None => Shown::Note(format!("no [filters] entry for {mimetype}")),
    }
}

/// A shell command over a file's bytes (its stdin), its stdout as
/// text: a `[filters]` entry, or a copiousoutput mailcap viewer.
pub fn run_file_filter(command: &str, path: &std::path::Path) -> Result<String, String> {
    let file =
        std::fs::File::open(path).map_err(|err| format!("opening {}: {err}", path.display()))?;
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(std::process::Stdio::from(file))
        .output()
        .map_err(|err| format!("running {command}: {err}"))?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        false => Err(format!("{command} exited with {}", out.status)),
    }
}

/// What a key in the recall list comes to (R132).
#[derive(Debug, PartialEq, Eq)]
pub enum PostponedKey {
    /// Moved, marked, or nothing: draw it again.
    Stay,
    /// q or Esc: the list closes; `purge` is what goes, asked about
    /// first when `ask`.
    Leave {
        purge: Vec<std::path::PathBuf>,
        ask: bool,
    },
    /// Enter: recall this one; the other marked drafts go, unasked.
    Pick {
        path: std::path::PathBuf,
        purge: Vec<std::path::PathBuf>,
    },
}

/// One key in the recall list, mutt's postponed menu (postpone.c,
/// select_msg): `d` and `u` set and clear the mark on the draft at the
/// cursor and move on (mutt's $resolve, on by default there); leaving
/// purges the marked drafts as `delete` ($delete) says, which asks by
/// default; a pick purges the others marked without asking. The one
/// picked is never purged here: rmut keeps a recalled draft until it
/// is sent.
pub fn postponed_key(
    code: crate::KeyCode,
    sel: &mut usize,
    deleted: &mut Vec<bool>,
    drafts: &[(std::path::PathBuf, String)],
    delete: Option<rmut_core::config::Quad>,
) -> PostponedKey {
    use crate::KeyCode;
    use crate::list::{ListKey, key};
    use rmut_core::config::Quad;
    deleted.resize(drafts.len(), false);
    let marked = |deleted: &[bool], except: Option<usize>| -> Vec<std::path::PathBuf> {
        drafts
            .iter()
            .enumerate()
            .filter(|(i, _)| deleted[*i] && Some(*i) != except)
            .map(|(_, (path, _))| path.clone())
            .collect()
    };
    match code {
        KeyCode::Char(c @ ('d' | 'u')) if *sel < drafts.len() => {
            deleted[*sel] = c == 'd';
            *sel = (*sel + 1).min(drafts.len() - 1);
            return PostponedKey::Stay;
        }
        _ => {}
    }
    match key(code, sel, drafts.len(), None) {
        ListKey::Stay => PostponedKey::Stay,
        ListKey::Close => {
            let purge = marked(deleted, None);
            match (purge.is_empty(), delete.unwrap_or(Quad::AskYes)) {
                (true, _) | (false, Quad::No) => PostponedKey::Leave {
                    purge: Vec::new(),
                    ask: false,
                },
                (false, Quad::Yes) => PostponedKey::Leave { purge, ask: false },
                (false, _) => PostponedKey::Leave { purge, ask: true },
            }
        }
        ListKey::Pick(at) => PostponedKey::Pick {
            path: drafts[at].0.clone(),
            purge: marked(deleted, Some(at)),
        },
    }
}

/// One row of the recall list: its number, a D when the draft is
/// marked for deletion, and the label; marked, it wears the theme's
/// deleted color, as a deleted message does in the index (R133).
pub fn postponed_row(
    number: usize,
    label: &str,
    deleted: bool,
    theme: &crate::theme::Theme,
) -> (String, crate::style::Style) {
    let mark = match deleted {
        true => 'D',
        false => ' ',
    };
    let style = match deleted {
        true => crate::style::Style::new().fg(theme.deleted),
        false => crate::style::Style::new(),
    };
    (format!("{number:>3} {mark} {label}"), style)
}

/// The question leaving the recall list asks about the marked drafts.
pub fn purge_question(paths: Vec<std::path::PathBuf>) -> crate::prompt::Prompt {
    let n = paths.len();
    crate::prompt::Prompt::Key {
        label: format!("Purge {n} deleted draft(s)? (y/n): "),
        question: format!("Purge {n} deleted draft(s)?"),
        kind: crate::prompt::KeyKind::PurgeDrafts { paths },
    }
}

/// Whether a key answers the purge question yes: y, or Enter, as
/// $delete's ask takes it.
pub fn purges(code: crate::KeyCode) -> bool {
    matches!(
        code,
        crate::KeyCode::Char('y' | 'Y') | crate::KeyCode::Enter
    )
}

/// What recalling a postponed draft comes to.
pub enum Postponed {
    /// The only one, recalled (None when the session refused it and
    /// has said why).
    Recalled(Option<rmut_session::Compose>),
    /// Several: (file, label) for a list to pick from, newest first.
    Several(Vec<(std::path::PathBuf, String)>),
}

/// mutt's recall-message: the one postponed draft straight back, or
/// a list of them; an error when there are none.
pub fn postponed(session: &mut Session) -> Result<Postponed, String> {
    let mut files = session
        .postponed_dir()
        .and_then(|dir| maildir::scan(&dir).ok())
        .unwrap_or_default();
    match files.len() {
        0 => return Err("no postponed messages".into()),
        1 => {
            return Ok(Postponed::Recalled(
                session.recall_file(files.remove(0).path),
            ));
        }
        _ => {}
    }
    files.sort_by_key(|f| std::cmp::Reverse(f.path.metadata().and_then(|m| m.modified()).ok()));
    let drafts = files
        .into_iter()
        .map(|f| {
            let label = match rmut_core::message::envelope(f.clone()) {
                Ok(env) => format!(
                    "{}  {}",
                    rmut_core::message::format_index_date(env.date),
                    env.subject
                ),
                Err(_) => f.path.display().to_string(),
            };
            (f.path, label)
        })
        .collect();
    Ok(Postponed::Several(drafts))
}

/// What a key in the compose menu comes to, for the front end.
pub enum MenuKey {
    /// Moved, toggled or changed in place: draw the menu again.
    Stay,
    /// The session asks something (or has nothing to ask).
    Ask(Option<rmut_session::Ask>),
    /// The menu is done (y sent the draft, P postponed it): back to
    /// the index, then this question, if any.
    Leave(Option<rmut_session::Ask>),
    /// e: back to the index, this draft into the editor.
    Edit(rmut_session::Compose),
    /// i: run this on the terminal ($ispell).
    Shell(String),
    /// Enter, V or Esc v: show the entry under the cursor this way;
    /// None is Enter's own way (the body or a filter).
    View(Option<View>),
    /// q: this question (postpone?), and the menu goes once the draft
    /// has.
    Quit(Option<rmut_session::Ask>),
}

/// One key in the compose menu, the cursor at `sel`.
pub fn on_key(session: &mut Session, sel: &mut usize, key: crate::KeyEvent) -> MenuKey {
    use crate::{KeyCode, KeyModifiers};
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let last = entries(session).len().saturating_sub(1);
    match key.code {
        KeyCode::Char('j') | KeyCode::Down => *sel = (*sel + 1).min(last),
        KeyCode::Char('k') | KeyCode::Up => *sel = sel.saturating_sub(1),
        KeyCode::Char('y') => return MenuKey::Leave(session.send_draft()),
        KeyCode::Char('e') => match session.take_draft() {
            Some(draft) => return MenuKey::Edit(draft),
            None => return MenuKey::Leave(None),
        },
        // Before plain t: ctrl+t edits the selected attachment's
        // content-type (mutt's edit-type).
        KeyCode::Char('t') if ctrl => return MenuKey::Ask(session.ask_attach_field(*sel, true)),
        KeyCode::Char('t') => return MenuKey::Ask(session.ask_header("To")),
        KeyCode::Char('c') => return MenuKey::Ask(session.ask_header("Cc")),
        KeyCode::Char('b') => return MenuKey::Ask(session.ask_header("Bcc")),
        KeyCode::Char('s') => return MenuKey::Ask(session.ask_header("Subject")),
        KeyCode::Char('F') => return MenuKey::Ask(session.ask_header("From")),
        KeyCode::Char('r') => return MenuKey::Ask(session.ask_header("Reply-To")),
        // Before plain d: ctrl+d toggles the disposition.
        KeyCode::Char('d') if ctrl => session.toggle_disposition(*sel),
        KeyCode::Char('d') => return MenuKey::Ask(session.ask_attach_field(*sel, false)),
        KeyCode::Char('f') => return MenuKey::Ask(session.ask_fcc()),
        KeyCode::Char('a') => return MenuKey::Ask(session.ask_attach_file()),
        KeyCode::Char('A') => session.attach_messages(),
        KeyCode::Char('o') if ctrl => return MenuKey::Ask(session.ask_rename_attachment(*sel)),
        KeyCode::Char('u') => session.toggle_unlink(*sel),
        KeyCode::Char('n') => return MenuKey::Ask(session.ask_new_mime()),
        KeyCode::Char(c @ ('K' | 'J')) => {
            let up = c == 'K';
            if session.move_attachment(*sel, up) {
                *sel = if up { *sel - 1 } else { *sel + 1 };
            }
        }
        KeyCode::Char('w') => return MenuKey::Ask(session.ask_write_fcc()),
        KeyCode::Char('i') => {
            if let Some(command) = session.ispell_command() {
                return MenuKey::Shell(command);
            }
        }
        KeyCode::Char('V') => return MenuKey::View(Some(View::Mailcap)),
        KeyCode::Char('v') if key.modifiers.contains(KeyModifiers::ALT) => {
            return MenuKey::View(Some(View::Text));
        }
        KeyCode::Enter => return MenuKey::View(None),
        KeyCode::Char('D') => {
            session.detach(*sel);
            // A row may have gone: keep the cursor on the table.
            *sel = (*sel).min(entries(session).len().saturating_sub(1));
        }
        KeyCode::Char('p') => return MenuKey::Ask(session.ask_security()),
        // Markdown compose, for this draft (rmut's own).
        KeyCode::Char('M') => session.toggle_draft_markdown(),
        KeyCode::Char('P') => {
            if let Some(draft) = session.take_draft() {
                session.postpone_draft(draft);
            }
            return MenuKey::Leave(None);
        }
        // The menu stays on screen while mutt's "Postpone this
        // message?" is asked; the index once the draft goes.
        KeyCode::Char('q') => return MenuKey::Quit(session.ask_postpone()),
        _ => {}
    }
    MenuKey::Stay
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::session;

    /// R132: d and u mark and unmark the draft at the cursor and move
    /// on, as mutt's postponed menu does; leaving purges the marked
    /// ones as `[mail] delete` says, and a pick purges the others
    /// without asking, never the one picked.
    /// R133: a draft marked in the recall list looks like a deleted
    /// message in the index: a D, and the theme's deleted color.
    #[test]
    fn a_marked_draft_looks_deleted() {
        let theme = crate::theme::Theme::from_config(&rmut_core::config::Config::default()).0;
        let (text, style) = postponed_row(2, "Mar 04  old draft", true, &theme);
        assert_eq!(text, "  2 D Mar 04  old draft");
        assert_eq!(style.fg, Some(theme.deleted));
        let (text, style) = postponed_row(2, "Mar 04  old draft", false, &theme);
        assert_eq!(text, "  2   Mar 04  old draft");
        assert_eq!(style.fg, None);
    }

    #[test]
    fn the_recall_list_marks_and_purges() {
        use crate::KeyCode;
        use rmut_core::config::Quad;
        let drafts: Vec<(std::path::PathBuf, String)> = (0..3)
            .map(|i| {
                (
                    std::path::PathBuf::from(format!("/p/{i}")),
                    format!("draft {i}"),
                )
            })
            .collect();
        let path = |i: usize| drafts[i].0.clone();
        let mut sel = 0;
        let mut deleted = vec![false; 3];
        let key = |code, sel: &mut usize, deleted: &mut Vec<bool>, quad| {
            postponed_key(code, sel, deleted, &drafts, quad)
        };
        assert_eq!(
            key(KeyCode::Char('d'), &mut sel, &mut deleted, None),
            PostponedKey::Stay
        );
        assert_eq!((sel, deleted.clone()), (1, vec![true, false, false]));
        key(KeyCode::Char('d'), &mut sel, &mut deleted, None);
        key(KeyCode::Char('d'), &mut sel, &mut deleted, None);
        assert_eq!(
            (sel, deleted.clone()),
            (2, vec![true, true, true]),
            "stays on the last"
        );
        key(KeyCode::Char('u'), &mut sel, &mut deleted, None);
        assert_eq!(deleted, [true, true, false]);
        // Leaving, as [mail] delete says.
        let marked = vec![path(0), path(1)];
        assert_eq!(
            key(KeyCode::Char('q'), &mut sel, &mut deleted, None),
            PostponedKey::Leave {
                purge: marked.clone(),
                ask: true
            }
        );
        assert_eq!(
            key(KeyCode::Esc, &mut sel, &mut deleted, Some(Quad::Yes)),
            PostponedKey::Leave {
                purge: marked.clone(),
                ask: false
            }
        );
        assert_eq!(
            key(KeyCode::Char('q'), &mut sel, &mut deleted, Some(Quad::No)),
            PostponedKey::Leave {
                purge: Vec::new(),
                ask: false
            }
        );
        // A pick: the others marked go, the one picked stays.
        sel = 1;
        assert_eq!(
            key(KeyCode::Enter, &mut sel, &mut deleted, Some(Quad::No)),
            PostponedKey::Pick {
                path: path(1),
                purge: vec![path(0)]
            }
        );
        let mut clean = vec![false; 3];
        assert_eq!(
            key(KeyCode::Char('q'), &mut sel, &mut clean, None),
            PostponedKey::Leave {
                purge: Vec::new(),
                ask: false
            }
        );
    }

    /// A draft in hand, at `dir/draft`, with `head` in its header.
    fn draft(s: &mut Session, dir: &std::path::Path, head: &str) {
        let path = dir.join("draft");
        std::fs::write(
            &path,
            format!("To: sam@example.com\nSubject: notes\n{head}\nthe body\n"),
        )
        .unwrap();
        s.set_draft(rmut_session::Compose {
            path,
            recall_source: None,
            security: rmut_session::Security::None,
            attach: None,
            hidden_head: None,
            fcc: None,
            opportunistic: false,
        });
    }

    /// The menu's header lines: what the draft says, From from the
    /// identity when it says none, and the Fcc as it will be kept.
    #[test]
    fn the_header_lines_say_what_send_will_do() {
        let (dir, mut s) = session(1);
        s.config.identity.email = Some("jane@example.com".into());
        draft(&mut s, dir.path(), "");
        let lines: std::collections::HashMap<_, _> = header_lines(&s).into_iter().collect();
        assert_eq!(lines["To"], "sam@example.com");
        assert_eq!(lines["Subject"], "notes");
        assert!(
            lines["From"].contains("jane@example.com"),
            "{}",
            lines["From"]
        );
        assert_eq!(lines["Security"], "none");
        assert_eq!(lines["Markdown"], "no");
        s.config.mail.copy = Some(false);
        let lines: std::collections::HashMap<_, _> = header_lines(&s).into_iter().collect();
        assert_eq!(lines["Fcc"], "(no copy)");
    }

    /// The attachment table: the body first, then each file with its
    /// type, its marks and its description; a file gone says so.
    #[test]
    fn the_table_lists_the_body_then_the_files() {
        let (dir, mut s) = session(1);
        let notes = dir.path().join("notes.txt");
        std::fs::write(&notes, "the notes\n").unwrap();
        let head = format!(
            "Attach: {} @inline @unlink @name=n.txt the notes\nAttach: {}\n",
            notes.display(),
            dir.path().join("gone.pdf").display()
        );
        draft(&mut s, dir.path(), &head);
        let rows = entries(&s);
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert!(rows[0].starts_with("(message body)"), "{}", rows[0]);
        assert!(rows[1].starts_with("notes.txt"), "{}", rows[1]);
        assert!(
            rows[1].contains("text/plain [inline] [unlink] as n.txt  (the notes)"),
            "{}",
            rows[1]
        );
        assert!(rows[2].contains("missing!"), "{}", rows[2]);
    }

    /// Enter on the body shows it without the header block; a text
    /// file is shown as it is; a type with neither a filter nor a
    /// text form says so.
    #[test]
    fn entries_show_as_text_or_say_why_not() {
        let (dir, mut s) = session(1);
        let notes = dir.path().join("notes.txt");
        std::fs::write(&notes, "the notes\n").unwrap();
        let blob = dir.path().join("blob.bin");
        std::fs::write(&blob, [0u8, 1, 2]).unwrap();
        let head = format!("Attach: {}\nAttach: {}\n", notes.display(), blob.display());
        draft(&mut s, dir.path(), &head);
        assert_eq!(
            view_entry(&mut s, 0, View::Filter),
            Shown::Text {
                title: "Message body".into(),
                text: "the body\n".into()
            }
        );
        assert!(matches!(
            view_entry(&mut s, 1, View::Filter),
            Shown::Text { text, .. } if text == "the notes\n"
        ));
        assert_eq!(
            view_entry(&mut s, 2, View::Filter),
            Shown::Note("no [filters] entry for application/octet-stream".into())
        );
        assert_eq!(view_entry(&mut s, 9, View::Filter), Shown::Nothing);
    }

    #[test]
    fn a_filter_reads_the_file_on_its_stdin() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.txt");
        std::fs::write(&file, "abc").unwrap();
        assert_eq!(run_file_filter("tr a-z A-Z", &file).unwrap(), "ABC");
        let err = run_file_filter("exit 3", &file).unwrap_err();
        assert!(err.contains("exit status: 3"), "{err}");
    }
}
