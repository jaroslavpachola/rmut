//! mutt's attachment menu (v), as both front ends run it: its keys,
//! and saving, piping and printing the part under the cursor. Each
//! front end keeps what is its own: showing a part, and where the
//! menu goes back to.

use std::path::Path;

use rmut_core::message::Part;
use rmut_session::{Ask, Session, expand_tilde, pipe_to};

use crate::KeyCode;
use crate::prompt::{KeyKind, LineKind, Prompt};

/// What a key in the attachment menu comes to, for the front end.
pub enum OnKey {
    /// Moved, marked, or nothing at all: draw the menu again.
    Stay,
    /// q, i or Esc: leave the menu.
    Close,
    /// Enter: show the part.
    View,
    /// m: through its mailcap viewer.
    Mailcap,
    /// T: as text, whatever its type.
    Text,
    /// R: rendered (an HTML part through the built-in renderer).
    Rendered,
    /// f: the session asks its way into forwarding the part.
    Ask(Option<Ask>),
    /// y: the part's text for the clipboard, or why not.
    Copy(Result<String, String>),
    /// |, p or s: the prompt that asks for the rest.
    Prompt(Prompt),
}

/// What a part is called in the list: its file name, an attached
/// message's subject, else "(inline)".
pub fn part_title(part: &Part) -> &str {
    part.filename
        .as_deref()
        .or(part.subject.as_deref())
        .unwrap_or("(inline)")
}

/// What goes before a part's title in a row of text: nothing for the
/// message's own parts, mutt's `-> under an attached message, three
/// columns in per level past the first.
pub fn part_tree(part: &Part) -> String {
    match part.depth {
        0 => String::new(),
        depth => format!("{}`-> ", "   ".repeat(depth - 1)),
    }
}

/// One key in the menu over `parts` of the message at `msg_path`,
/// the cursor at `sel`.
pub fn on_key(
    session: &mut Session,
    msg_path: &Path,
    parts: &[Part],
    sel: &mut usize,
    code: KeyCode,
) -> OnKey {
    let last = parts.len().saturating_sub(1);
    match code {
        KeyCode::Char('j') | KeyCode::Down => *sel = (*sel + 1).min(last),
        KeyCode::Char('k') | KeyCode::Up => *sel = sel.saturating_sub(1),
        KeyCode::Char('q') | KeyCode::Char('i') | KeyCode::Esc => return OnKey::Close,
        // mutt's delete-entry / undelete-entry: d marks the part for
        // deletion and moves on, u takes the mark off.
        KeyCode::Char(c @ ('d' | 'u')) => {
            if session.mark_part(msg_path, *sel, c == 'd') {
                *sel = (*sel + 1).min(last);
            }
        }
        KeyCode::Enter => return OnKey::View,
        KeyCode::Char('m') => return OnKey::Mailcap,
        KeyCode::Char('T') => return OnKey::Text,
        KeyCode::Char('R') => return OnKey::Rendered,
        // mutt's forward-message on the part under the cursor.
        KeyCode::Char('f') => return OnKey::Ask(session.start_forward_part(*sel)),
        KeyCode::Char('y') => {
            if let Some(part) = parts.get(*sel) {
                return OnKey::Copy(crate::copy::part(session, msg_path, *sel, part));
            }
        }
        KeyCode::Char('|') => {
            return OnKey::Prompt(Prompt::line(
                "Pipe part to command: ",
                String::new(),
                LineKind::PipePart,
            ));
        }
        KeyCode::Char('p') => {
            return OnKey::Prompt(Prompt::Key {
                label: "Print part? (y/n): ".into(),
                question: "Print this part?".into(),
                kind: KeyKind::PrintPart,
            });
        }
        KeyCode::Char('s') => {
            if let Some(part) = parts.get(*sel) {
                let default = part
                    .filename
                    .clone()
                    .unwrap_or_else(|| format!("part-{}.bin", *sel + 1));
                return OnKey::Prompt(Prompt::line("Save to file: ", default, LineKind::SavePart));
            }
        }
        _ => {}
    }
    OnKey::Stay
}

/// The part's decoded bytes, or the error to say.
fn bytes(session: &mut Session, msg_path: &Path, index: usize) -> Result<Vec<u8>, String> {
    session
        .part_bytes(msg_path, index)
        .map_err(|err| format!("cannot decode part: {err:#}"))
}

/// `|`: the decoded part to `command`. The note to say, or the error.
pub fn pipe(
    session: &mut Session,
    msg_path: &Path,
    index: usize,
    command: &str,
) -> Result<String, String> {
    if command.is_empty() {
        return Err("no command given".into());
    }
    let bytes = bytes(session, msg_path, index)?;
    pipe_to(command, &bytes)
        .map(|()| format!("piped to {command}"))
        .map_err(|err| format!("pipe failed: {err:#}"))
}

/// `p`, confirmed: the decoded part to $print_command (lpr).
pub fn print(session: &mut Session, msg_path: &Path, index: usize) -> Result<String, String> {
    let bytes = bytes(session, msg_path, index)?;
    let command = session
        .config
        .mail
        .print
        .clone()
        .unwrap_or_else(|| "lpr".into());
    pipe_to(&command, &bytes)
        .map(|()| format!("printed via {command}"))
        .map_err(|err| format!("print failed: {err:#}"))
}

/// `s`: the decoded part into a new file at `input`, never over one
/// that is there.
pub fn save(
    session: &mut Session,
    msg_path: &Path,
    index: usize,
    input: &str,
) -> Result<String, String> {
    if input.is_empty() {
        return Err("no filename given".into());
    }
    let target = expand_tilde(input);
    // create_new refuses any name that exists, a link included
    // (exists() is false for a dangling one, and a plain write would
    // follow it).
    let failed = |why: String| format!("save failed: {why}");
    let bytes = session
        .part_bytes(msg_path, index)
        .map_err(|err| failed(format!("{err:#}")))?;
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
    {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(failed(format!(
                "{} exists, not overwriting",
                target.display()
            )));
        }
        Err(err) => return Err(failed(err.to_string())),
    };
    use std::io::Write as _;
    file.write_all(&bytes)
        .map_err(|err| failed(err.to_string()))?;
    Ok(format!(
        "saved {} bytes to {}",
        bytes.len(),
        target.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::session;

    /// `s` writes the decoded part to a new file and never over one;
    /// `|` without a command says so.
    #[test]
    fn save_makes_a_new_file_and_pipe_wants_a_command() {
        let (dir, mut s) = session(1);
        let path = s.msgs[0].env.file.path.clone();
        let target = dir.path().join("part.txt");
        let to = target.display().to_string();
        let said = save(&mut s, &path, 0, &to).unwrap();
        assert!(said.starts_with("saved "), "{said}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "body 0\n");
        let err = save(&mut s, &path, 0, &to).unwrap_err();
        assert!(err.ends_with("exists, not overwriting"), "{err}");
        assert_eq!(pipe(&mut s, &path, 0, "").unwrap_err(), "no command given");
    }

    /// The keys: j/k move within the parts, q leaves, s asks where to
    /// save with the part's own name (or a made-up one) filled in.
    #[test]
    fn keys_move_leave_and_ask() {
        let (_dir, mut s) = session(1);
        let path = s.msgs[0].env.file.path.clone();
        let parts = s.parts(&path).unwrap();
        let mut sel = 0;
        assert!(matches!(
            on_key(&mut s, &path, &parts, &mut sel, KeyCode::Char('j')),
            OnKey::Stay
        ));
        assert_eq!(sel, parts.len() - 1, "never past the last part");
        assert!(matches!(
            on_key(&mut s, &path, &parts, &mut sel, KeyCode::Char('q')),
            OnKey::Close
        ));
        match on_key(&mut s, &path, &parts, &mut sel, KeyCode::Char('s')) {
            OnKey::Prompt(Prompt::Line { edit, .. }) => {
                assert_eq!(edit.buf, format!("part-{}.bin", sel + 1))
            }
            _ => panic!("a save prompt"),
        }
    }

    #[test]
    fn a_part_inside_an_attached_message_shows_under_it() {
        let part = |depth, filename: Option<&str>, subject: Option<&str>| Part {
            mimetype: "text/plain".into(),
            filename: filename.map(Into::into),
            size: 1,
            is_text: true,
            depth,
            subject: subject.map(Into::into),
        };
        assert_eq!(part_tree(&part(0, None, None)), "");
        assert_eq!(part_tree(&part(1, None, None)), "`-> ");
        assert_eq!(part_tree(&part(2, None, None)), "   `-> ");
        assert_eq!(part_title(&part(0, None, None)), "(inline)");
        assert_eq!(part_title(&part(0, None, Some("plans"))), "plans");
        assert_eq!(part_title(&part(0, Some("a.pdf"), Some("plans"))), "a.pdf");
    }
}
