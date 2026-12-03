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
    let Some(c) = session.draft() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let body_size = std::fs::metadata(&c.path).map(|m| m.len()).unwrap_or(0);
    out.push(format!(
        "{:<28} {:>8}  text/plain",
        "(message body)",
        humanize_size(body_size)
    ));
    if let Some(orig) = &c.attach {
        let size = std::fs::metadata(orig).map(|m| m.len()).unwrap_or(0);
        out.push(format!(
            "{:<28} {:>8}  message/rfc822  forwarded original",
            orig.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
            humanize_size(size)
        ));
    }
    let text = draft_full(c).unwrap_or_default();
    for a in compose::extract_attachments(&text).1 {
        let size = match std::fs::metadata(&a.path) {
            Ok(m) => humanize_size(m.len()),
            Err(_) => "missing!".into(),
        };
        // mutt's table shows the disposition and the unlink mark
        // as one-letter columns; here they read as words.
        let mut marks = String::new();
        if a.inline {
            marks += " [inline]";
        }
        if a.unlink {
            marks += " [unlink]";
        }
        if let Some(name) = &a.name {
            let _ = write!(marks, " as {name}");
        }
        out.push(format!(
            "{:<28} {:>8}  {}{}{}",
            a.path.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
            size,
            a.mime
                .as_deref()
                .unwrap_or_else(|| compose::content_type(&a.path)),
            marks,
            a.description
                .as_deref()
                .map(|d| format!("  ({d})"))
                .unwrap_or_default(),
        ));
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
        let entries = rmut_core::mailcap::load();
        let Some(viewer) = rmut_core::mailcap::viewer_for(&entries, &mimetype) else {
            return Shown::Error(format!("no mailcap entry for {mimetype}"));
        };
        let quoted = format!("'{}'", name.replace('\'', "'\\''"));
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
