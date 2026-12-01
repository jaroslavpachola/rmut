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
        if !self.session.ready_to_leave() {
            self.run_requests();
            return;
        }
        self.session.switch_to(spec, read_only);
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
        // The server's list is the last one it gave; a fresh one
        // follows as FoldersChanged, and the browser takes it in.
        self.session.refresh_folders();
        let dirs = self.session.folder_candidates();
        self.mode = Mode::Folders { dirs, sel: 0 };
    }

    /// The server's folder list came in: a browser on screen takes
    /// it, the cursor staying on the same entry.
    pub(super) fn folders_changed(&mut self) {
        if !matches!(self.mode, Mode::Folders { .. }) {
            return;
        }
        let fresh = self.session.folder_candidates();
        if let Mode::Folders { dirs, sel } = &mut self.mode {
            let on = dirs.get(*sel).map(|d| d.0.clone());
            *sel = on
                .and_then(|on| fresh.iter().position(|d| d.0 == on))
                .unwrap_or(0);
            *dirs = fresh;
        }
    }

    pub(super) fn handle_folders_key(&mut self, key: KeyEvent) {
        let Mode::Folders { dirs, sel } = &mut self.mode else {
            return;
        };
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.mode = Mode::Index,
            KeyCode::Char('j') | KeyCode::Down => {
                *sel = (*sel + 1).min(dirs.len().saturating_sub(1))
            }
            KeyCode::Char('k') | KeyCode::Up => *sel = sel.saturating_sub(1),
            KeyCode::Enter => {
                if let Some((spec, _)) = dirs.get(*sel).cloned() {
                    self.open_mailbox_spec(&spec);
                }
            }
            KeyCode::Char('T') => {
                self.session.toggle_subscribed_only();
                self.folders_changed();
            }
            _ => {}
        }
    }
}
