//! The terminal, and everything that runs in it or beside the window:
//! mailcap viewers, $EDITOR, the built-in editor, embedded Neovim,
//! shell commands and the raw-message editor.

use super::*;

impl Gui {
    /// The terminal emulator that hosts $EDITOR and `!`:
    /// `[gui] terminal`, $TERMINAL, then the usual suspects.
    pub(super) fn terminal_program(&self) -> Option<String> {
        if let Some(term) = &self.session.config.gui.terminal {
            return Some(term.clone());
        }
        if let Ok(term) = std::env::var("TERMINAL")
            && !term.trim().is_empty()
        {
            return Some(term);
        }
        // The probe runs a shell per candidate, so it runs once: what
        // is installed does not change under a running window.
        static PROBED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        PROBED
            .get_or_init(|| {
                [
                    "foot",
                    "alacritty",
                    "kitty",
                    "gnome-terminal",
                    "konsole",
                    "xfce4-terminal",
                    "terminator",
                    "xterm",
                    "x-terminal-emulator",
                ]
                .iter()
                .find(|t| {
                    std::process::Command::new("sh")
                        .arg("-c")
                        .arg(format!("command -v {t}"))
                        .stdout(std::process::Stdio::null())
                        .status()
                        .is_ok_and(|s| s.success())
                })
                .map(|t| t.to_string())
            })
            .clone()
    }

    /// Run `sh -c SCRIPT args...` inside the terminal, without
    /// blocking the window; `what` says how the exit continues.
    pub(super) fn spawn_terminal(
        &mut self,
        script: &str,
        args: &[&std::ffi::OsStr],
        what: PendingEdit,
    ) {
        let Some(term) = self.terminal_program() else {
            self.error("no terminal found (set [gui] terminal or $TERMINAL)");
            return;
        };
        let mut cmd = std::process::Command::new(&term);
        for flag in terminal_invocation(&term) {
            cmd.arg(flag);
        }
        cmd.arg("sh").arg("-c").arg(script).arg("rmut-egui");
        cmd.args(args);
        match cmd.spawn() {
            Ok(child) => self.editor = Some((Editor::Terminal(child), what)),
            Err(err) => self.error(format!("cannot run {term}: {err}")),
        }
    }

    /// Run a mailcap viewer without taking the keyboard: bare when
    /// it is a windowed program (a browser, an image viewer - the
    /// entry says nothing about a terminal), inside the terminal
    /// when the entry says `needsterminal`. A browser that becomes
    /// the browser's first instance lives as long as the browser;
    /// the window has no reason to wait for that.
    pub(super) fn spawn_viewer(
        &mut self,
        command: &str,
        needs_terminal: bool,
        temp: Option<std::path::PathBuf>,
    ) {
        let mut cmd = if needs_terminal {
            let Some(term) = self.terminal_program() else {
                self.error("no terminal found (set [gui] terminal or $TERMINAL)");
                if let Some(temp) = temp {
                    rmut_core::scratch::discard(&temp);
                }
                return;
            };
            let mut cmd = std::process::Command::new(&term);
            for flag in terminal_invocation(&term) {
                cmd.arg(flag);
            }
            cmd.arg("sh");
            cmd
        } else {
            let mut cmd = std::process::Command::new("sh");
            cmd.stdin(std::process::Stdio::null());
            cmd
        };
        cmd.arg("-c").arg(command).arg("rmut-egui");
        match cmd.spawn() {
            Ok(child) => self.viewers.push((child, temp)),
            Err(err) => {
                self.error(format!("cannot run viewer: {err}"));
                if let Some(temp) = temp {
                    rmut_core::scratch::discard(&temp);
                }
            }
        }
    }

    /// On the way out: the parts the viewers still running were
    /// handed are removed (a viewer that has one open keeps reading
    /// it; mutt waits for its viewers, so leaves nothing either).
    pub fn discard_viewer_files(&mut self) {
        for (_, temp) in self.viewers.drain(..) {
            if let Some(temp) = temp {
                rmut_core::scratch::discard(&temp);
            }
        }
    }

    /// Reap the viewers that closed: their temp file goes, a
    /// failure is said. Public for the tests, which have no frame.
    pub fn poll_viewers(&mut self) {
        let mut failed = 0;
        self.viewers
            .retain_mut(|(child, temp)| match child.try_wait() {
                Ok(None) => true,
                done => {
                    if let Some(temp) = temp {
                        rmut_core::scratch::discard(temp);
                    }
                    if !matches!(done, Ok(Some(status)) if status.success()) {
                        failed += 1;
                    }
                    false
                }
            });
        if failed > 0 {
            self.error("viewer failed");
        }
    }

    /// Viewers still running, for the tests.
    pub fn viewers_running(&self) -> usize {
        self.viewers.len()
    }

    pub(super) fn editor_program(&self) -> String {
        self.session.config.mail.editor_command()
    }

    /// The editor is a choice, never a surprise: mutt's identity is
    /// $EDITOR in a terminal, and the window honours that unless the
    /// config names the built-in box or embedded nvim.
    pub(super) fn editor_mode(&self) -> EditorMode {
        match self.session.config.gui.editor.as_deref() {
            Some("builtin") => EditorMode::Builtin,
            Some("nvim") => EditorMode::Nvim,
            _ => EditorMode::External,
        }
    }

    pub(super) fn builtin_editor(&self) -> bool {
        self.editor_mode() == EditorMode::Builtin
    }

    /// Real nvim on this file, the window as its terminal. Trouble
    /// falls back to the external editor rather than losing the flow.
    pub(super) fn start_nvim(&mut self, path: &std::path::Path, what: PendingEdit) {
        let (rows, cols) = self.view_size;
        let wake = self.ctx.clone();
        match crate::nvim::Embedded::start(path, cols.max(20), rows.max(5), move || {
            if let Some(ctx) = &wake {
                ctx.request_repaint();
            }
        }) {
            Ok(nvim) => {
                self.editor = Some((Editor::Nvim(nvim), what));
                self.mode = Mode::NvimEdit;
            }
            Err(err) => {
                self.error(format!("cannot start nvim ({err}); using the terminal"));
                match what {
                    PendingEdit::Draft(compose) => {
                        let editor = self.editor_program();
                        let path = compose.path.clone();
                        self.spawn_terminal(
                            &format!("{editor} \"$1\""),
                            &[path.as_os_str()],
                            PendingEdit::Draft(compose),
                        );
                    }
                    other => {
                        let editor = self.editor_program();
                        let path = path.to_path_buf();
                        self.spawn_terminal(
                            &format!("{editor} \"$1\""),
                            &[path.as_os_str()],
                            other,
                        );
                    }
                }
            }
        }
    }

    /// The draft into an editor: the window's own text box when
    /// configured, else $EDITOR in the terminal; the compose menu
    /// comes back either way.
    pub(super) fn start_editor(&mut self, compose: Compose) {
        if self.editor_mode() == EditorMode::Nvim {
            let path = compose.path.clone();
            self.start_nvim(&path, PendingEdit::Draft(compose));
            return;
        }
        if self.builtin_editor() {
            match std::fs::read_to_string(&compose.path) {
                Ok(text) => {
                    self.mode = Mode::Edit {
                        text,
                        target: EditTarget::Draft(compose),
                    };
                }
                Err(err) => self.error(format!("cannot read draft: {err}")),
            }
            return;
        }
        let editor = self.editor_program();
        let path = compose.path.clone();
        self.spawn_terminal(
            &format!("{editor} \"$1\""),
            &[path.as_os_str()],
            PendingEdit::Draft(compose),
        );
    }

    /// Ctrl+Enter (or the Done button) in the built-in editor.
    pub fn finish_edit(&mut self, save: bool) {
        let Mode::Edit { text, target } = std::mem::replace(&mut self.mode, Mode::Index) else {
            return;
        };
        match target {
            EditTarget::Draft(compose) => {
                if save && let Err(err) = std::fs::write(&compose.path, &text) {
                    self.error(format!("cannot write draft: {err}"));
                    return;
                }
                if save {
                    self.session.set_draft(compose);
                    self.open_compose_menu();
                } else {
                    self.error(format!(
                        "edit abandoned; draft kept at {}",
                        compose.path.display()
                    ));
                }
            }
            EditTarget::File(path) => {
                if save && let Err(err) = std::fs::write(&path, &text) {
                    self.error(format!("cannot write {}: {err}", path.display()));
                }
                self.open_compose_menu();
            }
            EditTarget::Raw { orig, original } => {
                if !save || text == original {
                    self.note("message unchanged");
                } else {
                    self.session.store_edited(&orig, text.as_bytes());
                    self.refresh_sidebar();
                }
            }
        }
    }

    /// A plain file into the editor (mutt's new-mime), the compose
    /// menu back afterwards.
    pub(super) fn start_file_edit(&mut self, path: &std::path::Path) {
        if self.editor_mode() == EditorMode::Nvim {
            self.start_nvim(path, PendingEdit::File);
            return;
        }
        if self.builtin_editor() {
            match std::fs::read_to_string(path) {
                Ok(text) => {
                    self.mode = Mode::Edit {
                        text,
                        target: EditTarget::File(path.to_path_buf()),
                    };
                }
                Err(err) => self.error(format!("cannot read {}: {err}", path.display())),
            }
            return;
        }
        let editor = self.editor_program();
        self.spawn_terminal(
            &format!("{editor} \"$1\""),
            &[path.as_os_str()],
            PendingEdit::File,
        );
    }

    /// mutt's `!`: the command (or an interactive $shell) in the
    /// terminal, the window waiting politely.
    pub(super) fn start_shell(&mut self, command: &str) {
        let label = if command.trim().is_empty() {
            "shell".to_string()
        } else {
            command.to_string()
        };
        let script = if command.trim().is_empty() {
            self.session
                .config
                .mail
                .shell
                .clone()
                .or_else(|| std::env::var("SHELL").ok())
                .unwrap_or_else(|| "sh".into())
        } else {
            command.to_string()
        };
        self.spawn_terminal(&script, &[], PendingEdit::Shell(label));
    }

    /// mutt's edit function (`e`): the raw bytes through $EDITOR; a
    /// changed result replaces the original.
    pub(super) fn start_raw_edit(&mut self) {
        if self.session.deny_readonly() {
            return;
        }
        if self.session.is_mbox() {
            self.error("editing in place is not supported for mbox spools");
            return;
        }
        if self.session.full_message_bytes().is_none() {
            return;
        }
        let Some(orig) = self.session.selected_path() else {
            return;
        };
        let original = match std::fs::read(&orig) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.error(format!("cannot read message: {err}"));
                return;
            }
        };
        if self.editor_mode() == EditorMode::Nvim {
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
            self.start_nvim(
                &temp.clone(),
                PendingEdit::Raw {
                    orig,
                    temp,
                    original,
                },
            );
            return;
        }
        // The built-in editor is a text box: only clean UTF-8 can go
        // through it unharmed; anything else keeps the terminal.
        if self.builtin_editor()
            && let Ok(text) = String::from_utf8(original.clone())
        {
            self.mode = Mode::Edit {
                target: EditTarget::Raw {
                    orig,
                    original: text.clone(),
                },
                text,
            };
            return;
        }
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
        let editor = self.editor_program();
        let temp_os = temp.clone();
        self.spawn_terminal(
            &format!("{editor} \"$1\""),
            &[temp_os.as_os_str()],
            PendingEdit::Raw {
                orig,
                temp,
                original,
            },
        );
    }

    /// The terminal child closed: pick the flow back up.
    pub(super) fn editor_done(&mut self, what: PendingEdit, success: bool) {
        match what {
            PendingEdit::Draft(compose) => {
                if success {
                    self.session.set_draft(compose);
                    self.open_compose_menu();
                } else {
                    self.error(format!(
                        "editor failed; draft kept at {}",
                        compose.path.display()
                    ));
                }
            }
            PendingEdit::File => {
                if !success {
                    self.error("editor failed");
                }
                self.open_compose_menu();
            }
            PendingEdit::Raw {
                orig,
                temp,
                original,
            } => {
                let edited = std::fs::read(&temp).unwrap_or_default();
                let _ = std::fs::remove_file(&temp);
                if !success {
                    self.error("editor failed, message unchanged");
                } else if edited == original {
                    self.note("message unchanged");
                } else {
                    self.session.store_edited(&orig, &edited);
                    self.refresh_sidebar();
                }
            }
            PendingEdit::Shell(label) => {
                if success {
                    self.note(format!("{label} finished"));
                } else {
                    self.error(format!("{label} failed"));
                }
                self.run_requests();
            }
        }
    }

    // ---- composing ----
}
