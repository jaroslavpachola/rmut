//! The folder browser and changing mailbox.

use super::*;

impl App {
    pub(super) fn handle_folders_key(&mut self, key: KeyEvent) {
        use rmut_front::folders::FolderKey;
        let Mode::Folders(browser) = &mut self.mode else {
            return;
        };
        match browser.key(&mut self.session, key.code) {
            FolderKey::Stay => {}
            FolderKey::Close => self.mode = Mode::Index,
            FolderKey::Open { spec, read_only } => self.switch_mailbox(&spec, read_only),
            FolderKey::Browse(dir) => self.browse_dir(&dir),
            FolderKey::Prompt(prompt) => self.prompt = Some(prompt),
            FolderKey::Requests => self.run_requests_quietly(),
            FolderKey::Relist => self.refresh_folders(),
        }
    }

    /// List `input`'s subdirectories in the folder browser.
    pub(super) fn browse_dir(&mut self, input: &str) {
        let read_only = matches!(&self.mode, Mode::Folders(b) if b.read_only);
        match rmut_front::folders::Browser::directory(input).map(|mut b| {
            b.read_only = read_only;
            b
        }) {
            Ok(browser) => self.mode = Mode::Folders(browser),
            Err(err) => self.error(err),
        }
    }

    /// Re-list the browser after a command changed what it shows.
    pub(super) fn refresh_folders(&mut self) {
        let Mode::Folders(browser) = &self.mode else {
            return;
        };
        match browser.relist(&mut self.session) {
            Ok(Some(browser)) => self.mode = Mode::Folders(browser),
            Ok(None) => {}
            Err(err) => self.error(err),
        }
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

    /// The answer to C: a maildir, or a folder on the server.
    pub(super) fn create_maildir(&mut self, input: &str) {
        let root = match &self.mode {
            Mode::Folders(browser) => browser.root.clone(),
            _ => None,
        };
        match rmut_front::folders::create(&mut self.session, root.as_deref(), input) {
            rmut_front::folders::Created::Nothing => {}
            rmut_front::folders::Created::OnServer => self.run_requests_quietly(),
            rmut_front::folders::Created::Local(Ok(note)) => {
                self.note(note);
                // Re-list so the new maildir shows up.
                if root.is_some() {
                    self.refresh_folders();
                }
            }
            rmut_front::folders::Created::Local(Err(err)) => self.error(err),
        }
    }

    pub(super) fn open_folder_browser(&mut self) {
        match rmut_front::folders::Browser::candidates(&mut self.session) {
            Ok(Some(browser)) => self.mode = Mode::Folders(browser),
            Ok(None) => {}
            Err(err) => self.error(err),
        }
    }

    /// The server's folder list came in: a browser on screen takes it.
    pub(super) fn folders_changed(&mut self) {
        if let Mode::Folders(browser) = &mut self.mode {
            browser.take_fresh(&mut self.session);
        }
    }

    /// mutt's virtual mailboxes, near enough: a notmuch query
    /// mirrored into a maildir of symlinks, opened read-only.
    pub(super) fn notmuch_search(&mut self, query: &str) {
        let Some((dir, count)) = self.session.notmuch_mirror(query) else {
            return;
        };
        self.open_mailbox_spec(&dir.display().to_string());
        if self.session.dir == dir {
            // The virtual mailbox: never write through the symlinks.
            self.session.as_notmuch_result(query);
            self.note(format!("{count} matching message(s)"));
        }
    }

    /// mutt's Esc c: open it, then refuse to write to it. `-R` is
    /// the session-wide version and outlives the switch either way.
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
        self.session.leave_for(spec, read_only);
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
