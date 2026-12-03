//! The folder browser and changing mailbox.

use super::*;

impl App {
    pub(super) fn handle_folders_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if let Mode::Folders { dirs, sel, .. } = &mut self.mode {
                    *sel = (*sel + 1).min(dirs.len().saturating_sub(1));
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Mode::Folders { sel, .. } = &mut self.mode {
                    *sel = sel.saturating_sub(1);
                }
            }
            KeyCode::Char('q') | KeyCode::Esc => self.mode = Mode::Index,
            KeyCode::Char('c') => {
                let buf = match &self.mode {
                    Mode::Folders {
                        root: Some(root), ..
                    } => root.display().to_string(),
                    _ => self
                        .session
                        .dir
                        .parent()
                        .unwrap_or(&self.session.dir)
                        .display()
                        .to_string(),
                };
                self.prompt = Some(Prompt::line("Browse directory: ", buf, LineKind::BrowseDir));
            }
            KeyCode::Char('C') => {
                self.prompt = Some(Prompt::line(
                    "Create mailbox: ",
                    String::new(),
                    LineKind::CreateDir,
                ));
            }
            KeyCode::Char('d') => {
                if let Some(spec) = self.selected_folder() {
                    self.prompt = Some(Prompt::Key {
                        label: format!("Delete mailbox {spec}? (y/n): "),
                        kind: KeyKind::DeleteMailbox { spec },
                    });
                }
            }
            KeyCode::Char('r') => {
                if let Some(spec) = self.selected_folder() {
                    self.prompt = Some(Prompt::line(
                        "Rename to: ",
                        String::new(),
                        LineKind::RenameMailbox { from: spec },
                    ));
                }
            }
            KeyCode::Char('s') => self.subscribe_selected(true),
            KeyCode::Char('u') => self.subscribe_selected(false),
            KeyCode::Char('T') => {
                self.session.toggle_subscribed_only();
                self.refresh_folders();
            }
            KeyCode::Enter => {
                let (spec, root) = match &self.mode {
                    Mode::Folders { dirs, sel, root } => {
                        (dirs.get(*sel).map(|d| d.0.clone()), root.clone())
                    }
                    _ => (None, None),
                };
                let Some(spec) = spec else { return };
                if spec == ".." {
                    if let Some(parent) = root.as_ref().and_then(|r| r.parent()) {
                        self.browse_dir(&parent.display().to_string());
                    }
                    return;
                }
                match spec.strip_suffix('/') {
                    // A plain directory: descend instead of opening.
                    Some(dir) => self.browse_dir(dir),
                    None => self.open_mailbox_spec(&spec),
                }
            }
            _ => {}
        }
    }

    /// List `input` in the folder browser: subdirectories only,
    /// maildirs openable with their new counts, plain directories
    /// marked with a trailing `/` to descend into, `..` on top.
    pub(super) fn browse_dir(&mut self, input: &str) {
        let root = expand_tilde(input);
        let entries = match std::fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(err) => {
                self.error(format!("cannot browse {}: {err}", root.display()));
                return;
            }
        };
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
        self.mode = Mode::Folders {
            dirs,
            sel: 0,
            root: Some(root),
        };
    }

    /// Create a maildir (cur/new/tmp) at `input`, relative to the
    /// browsed directory when the path isn't absolute.
    /// The selected browser entry's spec (a local path or an
    /// imap: spec), without a trailing directory slash.
    pub(super) fn selected_folder(&self) -> Option<String> {
        match &self.mode {
            Mode::Folders { dirs, sel, .. } => dirs
                .get(*sel)
                .map(|d| d.0.trim_end_matches('/').to_string())
                .filter(|s| s != ".."),
            _ => None,
        }
    }

    /// Re-list the browser after a management op changed it.
    pub(super) fn refresh_folders(&mut self) {
        let root = match &self.mode {
            Mode::Folders { root, .. } => root.clone(),
            _ => None,
        };
        match root {
            Some(root) => self.browse_dir(&root.display().to_string()),
            None => self.open_folder_browser(),
        }
    }

    pub(super) fn subscribe_selected(&mut self, on: bool) {
        let Some(spec) = self.selected_folder() else {
            return;
        };
        self.session.set_subscribed(&spec, on);
        self.run_requests_quietly();
    }

    /// A folder command's answer, worded; the browser lists again
    /// when it went through.
    pub(super) fn managed(&mut self, op: rmut_session::FolderOp, done: anyhow::Result<String>) {
        let shown = match done {
            Ok(shown) => shown,
            Err(err) => {
                self.error(format!("{err:#}"));
                return;
            }
        };
        self.note(rmut_front::files::managed_note(op, &shown));
        self.refresh_folders();
    }

    pub(super) fn create_maildir(&mut self, input: &str) {
        if input.is_empty() {
            return;
        }
        // An imap: spec (or a name under a browsed imap account) goes
        // to the server; a plain path stays local.
        if rmut_core::remote::parse_spec(input).is_some() {
            self.session.create_folder(input);
            self.run_requests_quietly();
            return;
        }
        let root = match &self.mode {
            Mode::Folders { root, .. } => root.clone(),
            _ => None,
        };
        let given = expand_tilde(input);
        let path = if given.is_absolute() {
            given
        } else {
            root.clone()
                .or_else(|| self.session.dir.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| self.session.dir.clone())
                .join(given)
        };
        for sub in ["cur", "new", "tmp"] {
            if let Err(err) = std::fs::create_dir_all(path.join(sub)) {
                self.error(format!("cannot create {}: {err}", path.display()));
                return;
            }
        }
        self.note(format!("created maildir {}", path.display()));
        if let Some(root) = root {
            // Re-list so the new maildir shows up.
            self.browse_dir(&root.display().to_string());
        }
    }

    pub(super) fn open_folder_browser(&mut self) {
        if !self.session.ready_to_leave() {
            return;
        }
        // The server's list is the last one it gave; a fresh one
        // follows as FoldersChanged, and the browser takes it in.
        self.session.refresh_folders();
        let dirs = self.session.folder_candidates();
        if dirs.is_empty() && self.session.busy().is_none() {
            self.error("no maildirs found next to this one");
            return;
        }
        let sel = dirs
            .iter()
            .position(|d| d.0 == self.session.title || expand_tilde(&d.0) == self.session.dir)
            .unwrap_or(0);
        self.mode = Mode::Folders {
            dirs,
            sel,
            root: None,
        };
    }

    /// The server's folder list came in: a browser showing the
    /// candidates takes it, the cursor staying on the same entry.
    pub(super) fn folders_changed(&mut self) {
        if !matches!(self.mode, Mode::Folders { root: None, .. }) {
            return;
        }
        let fresh = self.session.folder_candidates();
        if let Mode::Folders { dirs, sel, .. } = &mut self.mode {
            let on = dirs.get(*sel).map(|d| d.0.clone());
            *sel = on
                .and_then(|on| fresh.iter().position(|d| d.0 == on))
                .unwrap_or(0);
            *dirs = fresh;
        }
    }

    /// mutt's Esc c: open it, then refuse to write to it. `-R` is
    /// the session-wide version and outlives the switch either way.
    /// mutt's virtual mailboxes, near enough: a notmuch query
    /// mirrored into a maildir of symlinks, opened read-only.
    pub(super) fn notmuch_search(&mut self, query: &str) {
        let Some((dir, count)) = self.session.notmuch_mirror(query) else {
            return;
        };
        self.open_mailbox_spec(&dir.display().to_string());
        if self.session.dir == dir {
            // The virtual mailbox: never write through the symlinks.
            self.session.read_only = true;
            self.session.title = format!("notmuch: {query}");
            self.note(format!("{count} matching message(s)"));
        }
    }

    pub(super) fn open_mailbox_read_only(&mut self, spec: &str) {
        self.switch_mailbox(spec, true);
    }

    pub(super) fn open_mailbox_spec(&mut self, spec: &str) {
        self.switch_mailbox(spec, false);
    }

    /// Leave for another mailbox. One on the server opens in the
    /// background, and [`App::opened`] finishes the job when the
    /// session says it is there.
    pub(super) fn switch_mailbox(&mut self, spec: &str, read_only: bool) {
        self.session.mark_old_unread();
        // Message-hook settings belong to the message being left, not
        // to the config the new mailbox inherits.
        self.session.clear_message_hooks();
        self.session.switch_to(spec, read_only);
        self.run_requests_quietly();
    }

    /// The mailbox asked for is open: whatever menu asked for the
    /// switch is done with, and the new mailbox opens on its index,
    /// at the top.
    pub(super) fn opened(&mut self, warnings: Vec<String>) {
        self.mode = Mode::Index;
        self.index_offset = 0;
        self.tag_next = false;
        self.complete = None;
        if !warnings.is_empty() {
            self.note(warnings.join("; "));
        } else if self.session.read_only && !self.session.read_only_session {
            self.note(format!("{} (read-only)", self.session.title));
        }
        self.refresh_sidebar();
        self.session.run_folder_hooks();
    }

    // ---- compose ----
}
