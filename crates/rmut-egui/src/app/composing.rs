//! Drafts on screen: starting one, the compose menu, postponed
//! messages, mailto:, resending, and attaching files (the portal
//! chooser and dropped files).

use super::*;

/// How long a file chooser request may stand unanswered before a
/// second one replaces it, rather than being told one is open.
const CHOOSER_PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);

impl Gui {
    /// A draft: the session asks its way in, $recall first for a new
    /// message with drafts postponed.
    pub(super) fn start_compose(&mut self, kind: ComposeKind) {
        let ask = self.session.start_compose(kind);
        self.open_ask(ask);
    }

    /// mutt's compose menu: entered after the editor, and again after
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
                self.start_editor(draft);
            }
            MenuKey::Shell(command) => self.start_shell(&command),
            MenuKey::View(None) => self.view_compose_entry(),
            MenuKey::View(Some(how)) => self.view_compose_entry_with(how),
            MenuKey::Quit(ask) => {
                self.open_ask(ask);
                self.leave_compose_without_draft();
            }
        }
    }

    /// Enter in the compose menu: the selected entry as text - the
    /// draft body, the forwarded original, or an attached file
    /// (text directly, other types through their [filters] command).
    pub(super) fn view_compose_entry(&mut self) {
        self.view_compose_entry_with(View::Filter);
    }

    /// mutt's view-mailcap (V) and view-text (Esc v) on a compose-menu
    /// file: a copiousoutput viewer's text in the window, an
    /// interactive viewer in the terminal (like `!`), or the bytes as
    /// text whatever the type.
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
            Shown::Viewer {
                command,
                needs_terminal,
            } => self.spawn_viewer(&command, needs_terminal, None),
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
                self.start_editor(compose)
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

    /// `-p`: straight into the postponed picker.
    pub fn open_postponed(&mut self) {
        self.recall_postponed();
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
                    self.start_editor(compose);
                }
            }
        }
    }

    pub fn start_mailto(&mut self, m: &rmut_core::mailto::Mailto) {
        if let Some(compose) = self.session.mailto_draft(m) {
            self.start_editor(compose);
        }
    }

    /// Open a copy of the message as a new draft (mutt's resend).
    pub(super) fn resend_current(&mut self) {
        if let Some(compose) = self.session.resend_draft() {
            self.start_editor(compose);
        }
    }

    /// Attach these files to the draft, each as the attach prompt
    /// would have taken it typed.
    pub fn attach_paths(&mut self, paths: &[std::path::PathBuf]) {
        for path in paths {
            let typed = files::tilde(path);
            self.history.push("file", &typed);
            self.answer_ask(Answer::Line(LineAsk::AttachFile, &typed));
        }
        if paths.len() > 1 {
            self.note(format!("attached {} files", paths.len()));
        }
    }

    /// The compose menu with its draft gone (postponed, discarded)
    /// gives way to the index.
    pub(super) fn leave_compose_without_draft(&mut self) {
        if matches!(self.mode, Mode::Compose { .. }) && self.session.draft().is_none() {
            self.mode = Mode::Index;
        }
    }

    /// Files dropped on the window: on the compose menu they are
    /// attached, as many as were dropped; anywhere else there is no
    /// draft to take them.
    pub fn drop_files(&mut self, paths: Vec<std::path::PathBuf>) {
        if !matches!(self.mode, Mode::Compose { .. }) || self.session.draft().is_none() {
            self.error("drop files on the compose menu to attach them");
            return;
        }
        let (files, dirs): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_file());
        self.attach_paths(&files);
        if !dirs.is_empty() {
            self.error("Can't attach a directory!");
        }
    }

    /// The desktop's file chooser (the XDG portal), from the compose
    /// menu: what is chosen is attached when the dialog closes, the
    /// window drawing on meanwhile.
    pub fn choose_files(&mut self) {
        if !matches!(self.mode, Mode::Compose { .. }) || self.session.draft().is_none() {
            self.error("files are chosen to attach from the compose menu");
            return;
        }
        // A portal that never shows its dialog would hold the slot
        // for good; past a while, asking again starts over (the old
        // request's answer, should it come, goes nowhere).
        match &self.chooser {
            Some(c) if c.asked.elapsed() < CHOOSER_PATIENCE => {
                self.note("the file chooser is open already");
                return;
            }
            // The old request is taken back, which ends the thread
            // still waiting on it.
            Some(old) => {
                old.withdraw.withdraw();
                self.note("the file chooser never answered; asking again");
            }
            None => {}
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        let withdraw = crate::chooser::Withdraw::default();
        let held = withdraw.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::chooser::pick_files("Attach files", &held));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        self.chooser = Some(crate::chooser::Asking {
            answer: rx,
            asked: std::time::Instant::now(),
            withdraw,
        });
    }

    /// The chooser's answer, once it has one.
    pub(super) fn poll_chooser(&mut self) {
        let Some(asking) = &self.chooser else {
            return;
        };
        let answer = match asking.answer.try_recv() {
            Ok(answer) => answer,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the file chooser went away".into())
            }
        };
        self.chooser = None;
        match answer {
            Ok(crate::chooser::Chosen::Files(paths)) if self.session.draft().is_some() => {
                self.attach_paths(&paths)
            }
            Ok(crate::chooser::Chosen::Files(_)) => {
                self.error("the draft was gone by the time the files were chosen")
            }
            Ok(crate::chooser::Chosen::Cancelled) => {}
            Err(err) => self.error(err),
        }
    }
}
