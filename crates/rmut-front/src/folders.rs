//! mutt's folder browser (c then `?`, or `y`), as both front ends
//! run it: the mailboxes there are to open (the configured ones, the
//! maildirs next to this one, the account's folders) or a directory's
//! subdirectories, and the commands over them: browse, create,
//! delete, rename, (un)subscribe. Each front end draws the list.

use std::path::{Path, PathBuf};

use rmut_core::maildir;
use rmut_session::{Session, expand_tilde};

use crate::KeyCode;
use crate::prompt::{KeyKind, LineKind, Prompt};

/// The browser's list and where its cursor is.
pub struct Browser {
    /// Paths or `imap:` specs, ready to open, with their new counts.
    /// A trailing `/` marks a plain directory (Enter descends); `..`
    /// goes up.
    pub dirs: Vec<(String, usize)>,
    pub sel: usize,
    /// The directory being browsed; None for the mailbox candidates
    /// the browser opens with.
    pub root: Option<PathBuf>,
    /// Opened from Esc c: what is picked opens read-only.
    pub read_only: bool,
}

/// What a key in the browser comes to, for the front end.
pub enum FolderKey {
    /// Moved, or nothing: draw it again.
    Stay,
    /// q or Esc: leave the browser.
    Close,
    /// Enter on a mailbox: open it, read-only when the browser was
    /// opened that way.
    Open { spec: String, read_only: bool },
    /// Enter on a directory, or `..`: list that one instead.
    Browse(String),
    /// A prompt that asks for the rest (c, C, d, r).
    Prompt(Prompt),
    /// The session has work queued for the front end (s, u): run its
    /// requests.
    Requests,
    /// What the list shows changed (T): list it again.
    Relist,
}

impl Browser {
    /// The mailbox candidates, the cursor on the open mailbox. None
    /// when this mailbox cannot be left yet (the session said why).
    /// The server's list is the last one it gave; a fresh one follows
    /// as `FoldersChanged`, for [`Browser::take_fresh`].
    pub fn candidates(session: &mut Session) -> Result<Option<Browser>, String> {
        if !session.ready_to_leave() {
            return Ok(None);
        }
        session.refresh_folders();
        let dirs = session.folder_candidates();
        if dirs.is_empty() && session.busy().is_none() {
            return Err("no maildirs found next to this one".into());
        }
        let sel = dirs
            .iter()
            .position(|d| d.0 == session.title || expand_tilde(&d.0) == session.dir)
            .unwrap_or(0);
        Ok(Some(Browser {
            dirs,
            sel,
            root: None,
            read_only: false,
        }))
    }

    /// `input`'s subdirectories: maildirs openable with their new
    /// counts, plain directories marked with a trailing `/` to
    /// descend into, `..` on top.
    pub fn directory(input: &str) -> Result<Browser, String> {
        let root = expand_tilde(input);
        let entries = std::fs::read_dir(&root)
            .map_err(|err| format!("cannot browse {}: {err}", root.display()))?;
        let inside_maildir = root.join("cur").is_dir();
        let mut dirs: Vec<(String, usize)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if inside_maildir && matches!(name.as_str(), "cur" | "new" | "tmp") {
                continue;
            }
            if path.join("cur").is_dir() {
                // Maildir++-style dot folders are maildirs, keep them.
                dirs.push((path.display().to_string(), maildir::new_count(&path)));
            } else if !name.starts_with('.') {
                dirs.push((format!("{}/", path.display()), 0));
            }
        }
        dirs.sort();
        dirs.insert(0, ("..".into(), 0));
        Ok(Browser {
            dirs,
            sel: 0,
            root: Some(root),
            read_only: false,
        })
    }

    /// The list again, after a command changed what is there.
    pub fn relist(&self, session: &mut Session) -> Result<Option<Browser>, String> {
        let next = match &self.root {
            Some(root) => Some(Browser::directory(&root.display().to_string())?),
            None => Browser::candidates(session)?,
        };
        Ok(next.map(|mut next| {
            next.read_only = self.read_only;
            next
        }))
    }

    /// The server's folder list came in: a browser showing the
    /// candidates takes it, the cursor staying on the same entry.
    pub fn take_fresh(&mut self, session: &mut Session) {
        if self.root.is_some() {
            return;
        }
        let fresh = session.folder_candidates();
        let on = self.dirs.get(self.sel).map(|d| d.0.clone());
        self.sel = on
            .and_then(|on| fresh.iter().position(|d| d.0 == on))
            .unwrap_or(0);
        self.dirs = fresh;
    }

    /// The selected entry's spec (a local path or an imap: spec),
    /// without a trailing directory slash.
    pub fn selected(&self) -> Option<String> {
        self.dirs
            .get(self.sel)
            .map(|d| d.0.trim_end_matches('/').to_string())
            .filter(|s| s != "..")
    }

    /// One key in the browser.
    pub fn key(&mut self, session: &mut Session, code: KeyCode) -> FolderKey {
        match code {
            KeyCode::Char('j') | KeyCode::Down => {
                self.sel = (self.sel + 1).min(self.dirs.len().saturating_sub(1));
            }
            KeyCode::Char('k') | KeyCode::Up => self.sel = self.sel.saturating_sub(1),
            KeyCode::Char('q') | KeyCode::Esc => return FolderKey::Close,
            KeyCode::Char('c') => {
                let here = match &self.root {
                    Some(root) => root.display().to_string(),
                    None => session
                        .dir
                        .parent()
                        .unwrap_or(&session.dir)
                        .display()
                        .to_string(),
                };
                return FolderKey::Prompt(Prompt::line(
                    "Browse directory: ",
                    here,
                    LineKind::BrowseDir,
                ));
            }
            KeyCode::Char('C') => {
                return FolderKey::Prompt(Prompt::line(
                    "Create mailbox: ",
                    String::new(),
                    LineKind::CreateDir,
                ));
            }
            KeyCode::Char('d') => {
                if let Some(spec) = self.selected() {
                    return FolderKey::Prompt(Prompt::Key {
                        label: format!("Delete mailbox {spec}? (y/n): "),
                        question: format!("Delete mailbox {spec}?"),
                        kind: KeyKind::DeleteMailbox { spec },
                    });
                }
            }
            KeyCode::Char('r') => {
                if let Some(spec) = self.selected() {
                    return FolderKey::Prompt(Prompt::line(
                        "Rename to: ",
                        String::new(),
                        LineKind::RenameMailbox { from: spec },
                    ));
                }
            }
            KeyCode::Char(c @ ('s' | 'u')) => {
                if let Some(spec) = self.selected() {
                    session.set_subscribed(&spec, c == 's');
                    return FolderKey::Requests;
                }
            }
            KeyCode::Char('T') => {
                session.toggle_subscribed_only();
                return FolderKey::Relist;
            }
            KeyCode::Enter => {
                let Some(spec) = self.dirs.get(self.sel).map(|d| d.0.clone()) else {
                    return FolderKey::Stay;
                };
                if spec == ".." {
                    if let Some(parent) = self.root.as_ref().and_then(|r| r.parent()) {
                        return FolderKey::Browse(parent.display().to_string());
                    }
                    return FolderKey::Stay;
                }
                return match spec.strip_suffix('/') {
                    // A plain directory: descend instead of opening.
                    Some(dir) => FolderKey::Browse(dir.to_string()),
                    None => FolderKey::Open {
                        spec,
                        read_only: self.read_only,
                    },
                };
            }
            _ => {}
        }
        FolderKey::Stay
    }
}

/// What creating a mailbox came to.
pub enum Created {
    /// Nothing asked for.
    Nothing,
    /// A folder on the server: the session has the request queued.
    OnServer,
    /// A local maildir: what to say, or why not.
    Local(Result<String, String>),
}

/// mutt's create-mailbox: an `imap:` spec goes to the server; a path
/// becomes a maildir (cur/new/tmp), relative to `root` (the browsed
/// directory, else the one this mailbox sits in) unless absolute.
pub fn create(session: &mut Session, root: Option<&Path>, input: &str) -> Created {
    if input.is_empty() {
        return Created::Nothing;
    }
    if rmut_core::remote::parse_spec(input).is_some() {
        session.create_folder(input);
        return Created::OnServer;
    }
    let given = expand_tilde(input);
    let path = match given.is_absolute() {
        true => given,
        false => root
            .map(Path::to_path_buf)
            .or_else(|| session.dir.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| session.dir.clone())
            .join(given),
    };
    for sub in ["cur", "new", "tmp"] {
        if let Err(err) = std::fs::create_dir_all(path.join(sub)) {
            return Created::Local(Err(format!("cannot create {}: {err}", path.display())));
        }
    }
    Created::Local(Ok(format!("created maildir {}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::session;

    /// A directory lists its maildirs with their counts and its plain
    /// subdirectories to descend into, `..` first; Enter descends or
    /// opens, and `..` goes back up.
    #[test]
    fn a_directory_lists_and_enter_descends_or_opens() {
        let (dir, mut s) = session(1);
        let root = dir.path().join("mail");
        for sub in ["cur", "new", "tmp"] {
            std::fs::create_dir_all(root.join("work").join(sub)).unwrap();
        }
        std::fs::create_dir_all(root.join("archive")).unwrap();
        let mut b = Browser::directory(&root.display().to_string()).unwrap();
        let names: Vec<&str> = b.dirs.iter().map(|d| d.0.as_str()).collect();
        let archive = format!("{}/archive/", root.display());
        let work = format!("{}/work", root.display());
        assert_eq!(names, ["..", archive.as_str(), work.as_str()]);
        b.sel = 1;
        assert!(matches!(
            b.key(&mut s, KeyCode::Enter),
            FolderKey::Browse(d) if d == archive.trim_end_matches('/')
        ));
        b.sel = 2;
        assert!(matches!(
            b.key(&mut s, KeyCode::Enter),
            FolderKey::Open { spec, read_only: false } if spec == work
        ));
        b.sel = 0;
        assert!(matches!(
            b.key(&mut s, KeyCode::Enter),
            FolderKey::Browse(up) if up == dir.path().display().to_string()
        ));
        assert_eq!(b.selected(), None, "`..` is not a mailbox");
    }

    /// C's answer makes a maildir beside the browsed directory's
    /// others, or says why not.
    #[test]
    fn create_makes_a_maildir_under_the_browsed_directory() {
        let (dir, mut s) = session(1);
        match create(&mut s, Some(dir.path()), "lists") {
            Created::Local(Ok(note)) => assert!(note.starts_with("created maildir"), "{note}"),
            _ => panic!("a local maildir"),
        }
        assert!(dir.path().join("lists/cur").is_dir());
        assert!(matches!(create(&mut s, None, ""), Created::Nothing));
    }
}
