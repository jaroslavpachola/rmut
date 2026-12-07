//! Drafts on screen: the editor round, the compose menu, undo, and
//! postponed messages.

use super::*;

impl App {
    pub(super) fn edit_draft(&mut self, terminal: &mut DefaultTerminal, compose: Compose) {
        let editor = self.session.config.mail.editor_command();
        let status = external::run_editor(terminal, &editor, &compose.path);
        match status {
            Ok(s) if s.success() => {
                self.session.set_draft(compose);
                self.open_compose_menu();
            }
            _ => {
                self.error(format!(
                    "editor failed; draft kept at {}",
                    compose.path.display()
                ));
            }
        }
    }

    /// A plain file into the editor (mutt's new-mime), the compose
    /// menu back afterwards.
    pub(super) fn edit_file(&mut self, terminal: &mut DefaultTerminal, path: &Path) {
        let editor = self.session.config.mail.editor_command();
        let status = external::run_editor(terminal, &editor, path);
        if !status.is_ok_and(|s| s.success()) {
            self.error(format!("editor failed on {}", path.display()));
        }
        self.open_compose_menu();
    }

    /// Mutt's compose menu: entered after the editor, and again after
    /// every sub-prompt, until y sends, P/q postpones, or q discards.
    pub(super) fn open_compose_menu(&mut self) {
        if self.session.draft().is_some() {
            let sel = match self.mode {
                Mode::Compose { sel } => sel,
                _ => 0,
            };
            self.mode = Mode::Compose { sel };
        }
    }

    /// Header lines the compose menu shows; From falls back to the
    /// identity that send would use.
    pub fn compose_header_lines(&self) -> Vec<(&'static str, String)> {
        rmut_front::compose::header_lines(&self.session)
    }

    /// Attachment-table entries: the body, the forwarded original,
    /// then every Attach: file, in detach order.
    pub fn compose_entries(&self) -> Vec<String> {
        rmut_front::compose::entries(&self.session)
    }

    pub(super) fn handle_compose_key(&mut self, key: KeyEvent) {
        use rmut_front::compose::MenuKey;
        let Mode::Compose { sel } = &mut self.mode else {
            return;
        };
        match rmut_front::compose::on_key(&mut self.session, sel, key) {
            MenuKey::Stay => {}
            MenuKey::Ask(ask) => self.open_ask(ask),
            MenuKey::Leave(ask) => {
                self.mode = Mode::Index;
                self.open_ask(ask);
            }
            MenuKey::Edit(draft) => {
                self.mode = Mode::Index;
                self.pending_editor = Some(draft);
            }
            MenuKey::Shell(command) => self.pending_shell = Some(command),
            MenuKey::View(None) => self.view_compose_entry(),
            MenuKey::View(Some(how)) => self.view_compose_entry_with(how),
            MenuKey::Quit(ask) => {
                self.open_ask(ask);
                self.leave_compose_without_draft();
            }
        }
    }

    /// Enter in the compose menu: show the selected entry: the
    /// draft body, the forwarded original, or an attached file (text
    /// directly, other types through their `[filters]` command).
    pub(super) fn view_compose_entry(&mut self) {
        self.view_compose_entry_with(View::Filter);
    }

    /// mutt's view-mailcap (V) and view-text (Esc v) on a compose-menu
    /// file: the mailcap viewer for its type on the real terminal, or
    /// its bytes as text whatever the type.
    pub(super) fn view_compose_entry_with(&mut self, how: View) {
        let Mode::Compose { sel } = self.mode else {
            return;
        };
        match rmut_front::compose::view_entry(&mut self.session, sel, how) {
            Shown::Text { title, text } => {
                let mut lines = vec![title, String::new()];
                lines.extend(text.lines().map(String::from));
                self.mode = Mode::Help { lines, scroll: 0 };
            }
            Shown::Viewer { command, .. } => self.pending_shell = Some(command),
            Shown::Error(err) => self.error(err),
            Shown::Note(note) => self.note(note),
            Shown::Nothing => {}
        }
    }

    /// Recall a postponed draft: straight into the editor when there
    /// is one, a picker when there are several.
    pub(super) fn recall_postponed(&mut self) {
        match rmut_front::compose::postponed(&mut self.session) {
            Ok(rmut_front::compose::Postponed::Recalled(Some(compose))) => {
                self.pending_editor = Some(compose)
            }
            Ok(rmut_front::compose::Postponed::Recalled(None)) => {}
            Ok(rmut_front::compose::Postponed::Several(drafts)) => {
                let deleted = vec![false; drafts.len()];
                self.mode = Mode::Postponed {
                    drafts,
                    sel: 0,
                    deleted,
                };
            }
            Err(err) => self.error(err),
        }
    }

    pub(super) fn handle_postponed_key(&mut self, key: KeyEvent) {
        use rmut_front::compose::PostponedKey;
        let delete = self.session.config.mail.delete;
        let Mode::Postponed {
            drafts,
            sel,
            deleted,
        } = &mut self.mode
        else {
            return;
        };
        match rmut_front::compose::postponed_key(key.code, sel, deleted, drafts, delete) {
            PostponedKey::Stay => {}
            PostponedKey::Leave { purge, ask } => {
                self.mode = Mode::Index;
                match (purge.is_empty(), ask) {
                    (true, _) => {}
                    (false, true) => {
                        self.prompt = Some(rmut_front::compose::purge_question(purge));
                    }
                    (false, false) => {
                        self.session.delete_postponed(&purge);
                    }
                }
            }
            PostponedKey::Pick { path, purge } => {
                self.mode = Mode::Index;
                if !purge.is_empty() {
                    self.session.delete_postponed(&purge);
                }
                if let Some(compose) = self.session.recall_file(path) {
                    self.pending_editor = Some(compose);
                }
            }
        }
    }

    // ---- shared helpers ----
}
