//! Programs that take the terminal: the raw-message editor, shell
//! commands, suspending, and resending.

use super::*;

impl App {
    /// mutt's edit function (`e`): the selected message's raw bytes go
    /// through $EDITOR, and a changed result replaces the original:
    /// in place for maildirs, append + delete-mark on IMAP.
    pub(super) fn start_raw_edit(&mut self) {
        if self.session.deny_readonly() {
            return;
        }
        if self.session.mbox.is_some() {
            self.error("editing in place is not supported for mbox spools");
            return;
        }
        if self.session.full_message_bytes().is_none() {
            return;
        }
        self.pending_raw_edit = self.session.selected_path();
    }

    /// mutt's `!`: stand the TUI down, run the command on the real
    /// terminal, and wait before painting over whatever it printed.
    pub(super) fn run_shell(&mut self, terminal: &mut DefaultTerminal, command: &str) {
        ratatui::restore();
        // mutt's bare `!`: an interactive $shell ($SHELL, then sh);
        // anything typed runs under sh -c, as mutt_system does.
        let status = if command.trim().is_empty() {
            let shell = self
                .session
                .config
                .mail
                .shell
                .clone()
                .or_else(|| std::env::var("SHELL").ok())
                .unwrap_or_else(|| "sh".into());
            Command::new(shell).status()
        } else {
            Command::new("sh").arg("-c").arg(command).status()
        };
        // mutt's $wait_key: what the command printed is worth reading,
        // so the index waits before painting over it. Off, the screen
        // comes straight back.
        if self.session.config.ui.wait_key.unwrap_or(true) {
            use std::io::BufRead as _;
            let mut out = std::io::stdout();
            let _ = write!(out, "\nPress Enter to continue... ");
            let _ = out.flush();
            let mut line = String::new();
            let _ = std::io::stdin().lock().read_line(&mut line);
        }
        *terminal = ratatui::init();
        let _ = terminal.clear();
        match status {
            Ok(s) if s.success() => self.note(format!("{command} finished")),
            Ok(s) => self.error(format!("{command} exited with {s}")),
            Err(err) => self.error(format!("cannot run {command}: {err}")),
        }
    }

    /// mutt's Ctrl+Z: hand the terminal back and stop, the way any
    /// job does. The default SIGTSTP action does the stopping, so the
    /// shell's fg resumes us right here, and the screen is repainted.
    pub(super) fn suspend(&mut self, terminal: &mut DefaultTerminal) {
        ratatui::restore();
        // SAFETY: raise(3) on the calling process, no handler of ours.
        unsafe { libc::raise(libc::SIGTSTP) };
        *terminal = ratatui::init();
        let _ = terminal.clear();
        self.redraw = true;
    }

    pub(super) fn edit_raw(&mut self, terminal: &mut DefaultTerminal, path: PathBuf) {
        let original = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.error(format!("cannot read message: {err}"));
                return;
            }
        };
        let temp = match write_draft("").and_then(|p| {
            std::fs::write(&p, &original)?;
            Ok(p)
        }) {
            Ok(p) => p,
            Err(err) => {
                self.error(format!("cannot write edit copy: {err:#}"));
                return;
            }
        };
        let editor = self.session.config.mail.editor.clone().unwrap_or_else(|| {
            std::env::var("VISUAL")
                .or_else(|_| std::env::var("EDITOR"))
                .unwrap_or_else(|_| "vi".into())
        });
        ratatui::restore();
        let status = Command::new("sh")
            .arg("-c")
            .arg(format!("{editor} \"$1\""))
            .arg("rmut-editor")
            .arg(&temp)
            .status();
        *terminal = ratatui::init();
        let _ = terminal.clear();
        let edited = std::fs::read(&temp).unwrap_or_default();
        let _ = std::fs::remove_file(&temp);
        if !matches!(status, Ok(s) if s.success()) {
            self.error("editor failed, message unchanged");
            return;
        }
        if edited == original {
            self.note("message unchanged");
            return;
        }
        self.session.store_edited(&path, &edited);
        self.refresh_sidebar();
    }

    /// Open a copy of the message as a new draft (mutt's resend): its
    /// To/Cc/Subject and body prefill the editor, then the normal send
    /// prompt takes over.
    pub(super) fn resend_current(&mut self) {
        // Completes a partial IMAP file so the body is really there.
        if self.session.full_message_bytes().is_none() {
            return;
        }
        let Some(base) = self.session.compose_base() else {
            self.error("no message selected");
            return;
        };
        let body = self.session.body_text(&base.path).unwrap_or_default();
        let text = compose::draft_text(
            &compose::DraftHeaders {
                from: self.session.compose_from(None, &base.orig_to),
                to: base.orig_to.clone(),
                cc: (!base.orig_cc.trim().is_empty()).then(|| base.orig_cc.clone()),
                subject: base.subject.clone(),
                in_reply_to: None,
                references: None,
            },
            &body,
        );
        match self.session.stage_draft(&text) {
            Ok((path, hidden_head)) => {
                self.pending_editor = Some(Compose {
                    path,
                    recall_source: None,
                    security: self.session.default_security(),
                    attach: None,
                    hidden_head,
                    fcc: None,
                    opportunistic: false,
                });
            }
            Err(err) => self.error(format!("cannot write draft: {err:#}")),
        }
    }
}
