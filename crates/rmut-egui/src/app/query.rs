//! The query menu ($query_command), the URL menu, and notmuch search.

use super::*;

impl Gui {
    pub(super) fn run_query(&mut self, input: &str) {
        if input.is_empty() {
            return;
        }
        let Some(command) = self.session.config.mail.query_command.clone() else {
            return;
        };
        let results = rmut_core::alias::query(&command, input);
        if results.is_empty() {
            self.note("query returned nothing");
            return;
        }
        self.mode = Mode::Query { results, sel: 0 };
    }

    /// The message's links in a list: the pager's message, or the
    /// selected one from the index. Its entries click like any list,
    /// a double click opening the link.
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
        let back = match std::mem::replace(&mut self.mode, Mode::Index) {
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
                self.mode = match std::mem::replace(&mut self.mode, Mode::Index) {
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
                    // The window has the clipboard itself; no OSC 52.
                    match &self.ctx {
                        Some(ctx) => {
                            ctx.copy_text(url.clone());
                            self.note(format!("copied {url}"));
                        }
                        None => self.error("no clipboard"),
                    }
                }
            }
            _ => {}
        }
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
}
