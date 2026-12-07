//! Programs that take the terminal: the raw-message editor, shell
//! commands, suspending, and resending.

use super::*;

/// Hand the real terminal to something else for the length of `f`
/// (an editor, a shell, a stop), then take it back and repaint. The
/// screen is re-entered in place rather than through `ratatui::init()`
/// again, which would stack one more panic hook on the first each
/// time; init is raw mode, the alternate screen and that hook.
pub(super) fn released<R>(terminal: &mut DefaultTerminal, f: impl FnOnce() -> R) -> R {
    bracketed_paste(false);
    ratatui::restore();
    // The TUI draws with the cursor hidden, and restore() leaves it
    // so: a shell, a `!` command or the wait-key line would have none.
    let _ = ratatui::crossterm::execute!(std::io::stdout(), ratatui::crossterm::cursor::Show);
    let out = f();
    let _ = ratatui::crossterm::terminal::enable_raw_mode();
    let _ = ratatui::crossterm::execute!(
        std::io::stdout(),
        ratatui::crossterm::terminal::EnterAlternateScreen
    );
    bracketed_paste(true);
    let _ = repaint_all(terminal);
    out
}

/// Wipe the screen and have the next draw paint every cell. Not
/// `Terminal::clear`: since ratatui 0.30 it asks the terminal where
/// its cursor is and waits for the answer, which costs a round trip
/// per Ctrl+L and fails (ending the program) where nothing answers,
/// as in a pty that does not speak for a terminal. Swapping the
/// buffers twice leaves the "previous" one empty, so the next diff
/// covers the whole screen.
pub(super) fn repaint_all(terminal: &mut DefaultTerminal) -> std::io::Result<()> {
    use ratatui::backend::{Backend as _, ClearType};
    terminal.backend_mut().clear_region(ClearType::All)?;
    terminal.swap_buffers();
    terminal.swap_buffers();
    Ok(())
}

/// The editor on `path`, the terminal handed over while it runs.
pub(super) fn run_editor(
    terminal: &mut DefaultTerminal,
    editor: &str,
    path: &Path,
) -> std::io::Result<std::process::ExitStatus> {
    released(terminal, || {
        Command::new("sh")
            .arg("-c")
            .arg(format!("{editor} \"$1\""))
            .arg("rmut-editor")
            .arg(path)
            .status()
    })
}

impl App {
    /// mutt's edit function (`e`): the selected message's raw bytes go
    /// through $EDITOR, and a changed result replaces the original:
    /// in place for maildirs, append + delete-mark on IMAP.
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
        self.pending_raw_edit = self.session.selected_path();
    }

    /// mutt's `!`: stand the TUI down, run the command on the real
    /// terminal, and wait before painting over whatever it printed.
    pub(super) fn run_shell(&mut self, terminal: &mut DefaultTerminal, command: &str) {
        // mutt's bare `!`: an interactive $shell ($SHELL, then sh);
        // anything typed runs under sh -c, as mutt_system does.
        let shell = self
            .session
            .config
            .mail
            .shell
            .clone()
            .or_else(|| std::env::var("SHELL").ok())
            .unwrap_or_else(|| "sh".into());
        let wait_key = self.session.config.ui.wait_key.unwrap_or(true);
        let status = released(terminal, || {
            let status = if command.trim().is_empty() {
                Command::new(shell).status()
            } else {
                Command::new("sh").arg("-c").arg(command).status()
            };
            // mutt's $wait_key: what the command printed is worth
            // reading, so the index waits before painting over it.
            // Off, the screen comes straight back.
            if wait_key {
                use std::io::BufRead as _;
                let mut out = std::io::stdout();
                let _ = write!(out, "\nPress Enter to continue... ");
                let _ = out.flush();
                let mut line = String::new();
                let _ = std::io::stdin().lock().read_line(&mut line);
            }
            status
        });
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
        released(terminal, || {
            // SAFETY: raise(3) on the calling process, no handler of ours.
            unsafe { libc::raise(libc::SIGTSTP) };
        });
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
        let editor = self.session.config.mail.editor_command();
        let status = run_editor(terminal, &editor, &temp);
        let success = matches!(status, Ok(s) if s.success());
        self.session
            .finish_raw_edit(&path, &temp, &original, success);
        self.refresh_sidebar();
    }

    /// Open a copy of the message as a new draft (mutt's resend): its
    /// To/Cc/Subject and body prefill the editor, then the normal send
    /// prompt takes over.
    pub(super) fn resend_current(&mut self) {
        if let Some(compose) = self.session.resend_draft() {
            self.pending_editor = Some(compose);
        }
    }
}
