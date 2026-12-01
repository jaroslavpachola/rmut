//! The compose menu as text: the draft's header lines and its
//! attachment table, what both front ends draw on the compose screen.

use rmut_core::{compose, maildir};
use rmut_session::{Session, default_from, draft_full, header_value};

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
            marks += &format!(" as {name}");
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
