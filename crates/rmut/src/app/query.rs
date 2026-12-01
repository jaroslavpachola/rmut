//! The query menu ($query_command), the URL menu, and the clipboard
//! (OSC 52).

use super::*;

impl App {
    /// `Q` submitted: run query_command and list what it found.
    pub(super) fn run_query(&mut self, input: &str) {
        if input.is_empty() {
            return;
        }
        let Some(command) = self.session.config.mail.query_command.clone() else {
            return;
        };
        let results = alias::query(&command, input);
        if results.is_empty() {
            self.note("query returned nothing");
            return;
        }
        self.mode = Mode::Query { results, sel: 0 };
    }

    pub(super) fn handle_query_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if let Mode::Query { results, sel } = &mut self.mode {
                    *sel = (*sel + 1).min(results.len().saturating_sub(1));
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Mode::Query { sel, .. } = &mut self.mode {
                    *sel = sel.saturating_sub(1);
                }
            }
            KeyCode::Char('q') | KeyCode::Esc => self.mode = Mode::Index,
            KeyCode::Enter | KeyCode::Char('m') => {
                let addr = match &self.mode {
                    Mode::Query { results, sel } => results.get(*sel).cloned(),
                    _ => None,
                };
                let Some(addr) = addr else { return };
                self.mode = Mode::Index;
                // The normal compose chain, with To prefilled.
                self.start_compose(ComposeKind::New);
                if let Some(Prompt::Line { edit, .. }) = &mut self.prompt {
                    edit.set(&addr);
                }
            }
            _ => {}
        }
    }

    // ---- the URL list ----

    /// The message's links in a list: the pager's message, or the
    /// selected one from the index.
    pub(super) fn open_urls(&mut self) {
        let urls = match &self.mode {
            Mode::Pager(pager) => rmut_front::pager::view_urls(&pager.view),
            _ => {
                let Some(&i) = self.session.visible.get(self.session.sel) else {
                    return;
                };
                let path = self.session.msgs[i].env.file.path.clone();
                match self.session.load_view(&path) {
                    Ok(view) => rmut_front::pager::view_urls(&view),
                    Err(err) => {
                        self.error(format!("cannot open message: {err:#}"));
                        return;
                    }
                }
            }
        };
        if urls.is_empty() {
            self.error("no URLs in this message");
            return;
        }
        let back = match mem::replace(&mut self.mode, Mode::Index) {
            Mode::Pager(pager) => Some(pager),
            other => {
                self.mode = other;
                None
            }
        };
        self.mode = Mode::Urls { urls, sel: 0, back };
    }

    pub(super) fn handle_urls_key(&mut self, key: KeyEvent) {
        let picked = match &self.mode {
            Mode::Urls { urls, sel, .. } => urls.get(*sel).cloned(),
            _ => None,
        };
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if let Mode::Urls { urls, sel, .. } = &mut self.mode {
                    *sel = (*sel + 1).min(urls.len().saturating_sub(1));
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Mode::Urls { sel, .. } = &mut self.mode {
                    *sel = sel.saturating_sub(1);
                }
            }
            KeyCode::Char('q') | KeyCode::Esc => {
                self.mode = match mem::replace(&mut self.mode, Mode::Index) {
                    Mode::Urls {
                        back: Some(pager), ..
                    } => Mode::Pager(pager),
                    _ => Mode::Index,
                };
            }
            KeyCode::Enter => {
                if let Some(url) = picked {
                    self.session.open_url(&url);
                }
            }
            KeyCode::Char('y') => {
                if let Some(url) = picked {
                    self.copy_to_clipboard(&url);
                }
            }
            _ => {}
        }
    }

    /// OSC 52: the terminal puts the text on the system clipboard,
    /// over ssh too, with nothing installed on either end. A terminal
    /// that does not take OSC 52 ignores it, which is why the note
    /// says what was sent rather than promising it landed.
    pub(super) fn copy_to_clipboard(&mut self, text: &str) {
        self.osc52(text, format!("copied {text} (OSC 52)"));
    }

    /// A copy action's text through OSC 52, or what kept it from
    /// being one. Some terminals cap OSC 52 (often near 100 KB) and
    /// drop a longer one without a word.
    pub(super) fn copy_or_say(&mut self, copied: Result<String, String>) {
        match copied {
            Ok(text) => {
                let note = format!("{} (OSC 52)", rmut_front::copy::note(&text));
                self.osc52(&text, note);
            }
            Err(err) => self.error(err),
        }
    }

    pub(super) fn osc52(&mut self, text: &str, note: String) {
        let osc = format!("\x1b]52;c;{}\x07", rmut_core::smtp::b64(text.as_bytes()));
        let mut out = std::io::stdout();
        match out.write_all(osc.as_bytes()).and_then(|()| out.flush()) {
            Ok(()) => self.note(note),
            Err(err) => self.error(format!("cannot copy: {err}")),
        }
    }
}
