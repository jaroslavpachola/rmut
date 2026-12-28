//! The folder browser and changing mailbox.

use super::*;

impl Gui {
    pub fn open_mailbox_spec(&mut self, spec: &str) {
        self.switch_mailbox(spec, false);
    }

    /// Leave for another mailbox. One on the server opens in the
    /// background, and [`Gui::opened`] finishes the job when the
    /// session says it is there.
    pub(super) fn switch_mailbox(&mut self, spec: &str, read_only: bool) {
        self.session.leave_for(spec, read_only);
        self.complete = None;
        self.run_requests();
    }

    /// The mailbox asked for is open: back to its index, at the top.
    pub(super) fn opened(&mut self, warnings: Vec<String>) {
        self.mode = Mode::Index;
        self.index_offset = 0;
        self.tag_next = false;
        if !warnings.is_empty() {
            self.note(warnings.join("; "));
        } else if self.session.read_only && !self.session.read_only_session {
            self.note(format!("{} (read-only)", self.session.title));
        }
        self.refresh_sidebar();
        self.session.run_folder_hooks();
    }

    pub fn open_folder_browser(&mut self) {
        match rmut_front::folders::Browser::candidates(&mut self.session) {
            Ok(Some(browser)) => self.mode = Mode::Folders(browser),
            Ok(None) => {}
            Err(err) => self.error(err),
        }
    }

    /// The server's folder list came in: a browser on screen takes
    /// it, and the rule's dialog.
    pub(super) fn folders_changed(&mut self) {
        if let Mode::Folders(browser) = &mut self.mode {
            browser.take_fresh(&mut self.session);
        }
        if let Some(dialog) = &mut self.rule_form {
            dialog.form.load_folders(&mut self.session);
        }
    }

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
            FolderKey::Requests => self.run_requests(),
            FolderKey::Relist => self.refresh_folders(),
        }
    }

    /// List `input`'s subdirectories in the folder browser.
    pub(crate) fn browse_dir(&mut self, input: &str) {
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

    /// The answer to C: a maildir, or a folder on the server.
    pub(super) fn create_maildir(&mut self, input: &str) {
        let root = match &self.mode {
            Mode::Folders(browser) => browser.root.clone(),
            _ => None,
        };
        match rmut_front::folders::create(&mut self.session, root.as_deref(), input) {
            rmut_front::folders::Created::Nothing => {}
            rmut_front::folders::Created::OnServer => self.run_requests(),
            rmut_front::folders::Created::Local(Ok(note)) => {
                self.note(note);
                if root.is_some() {
                    self.refresh_folders();
                }
            }
            rmut_front::folders::Created::Local(Err(err)) => self.error(err),
        }
    }

    /// A click on the browser's row `row`: what Enter does there.
    pub(crate) fn folder_clicked(&mut self, row: usize) {
        if let Mode::Folders(browser) = &mut self.mode {
            browser.sel = row;
        }
        self.handle_folders_key(KeyEvent::new(
            KeyCode::Enter,
            rmut_front::KeyModifiers::NONE,
        ));
    }

    /// Index row `vi` dropped on mailbox `spec` in the sidebar: mutt's
    /// save, the `s` key with `spec` typed.
    pub(crate) fn drop_on_mailbox(&mut self, vi: usize, spec: &str) {
        self.click_row(vi);
        self.session.copy_message(
            spec,
            rmut_session::CopyOp::Save,
            false,
            rmut_session::CopyForm::Raw,
        );
        self.run_requests();
    }
}
