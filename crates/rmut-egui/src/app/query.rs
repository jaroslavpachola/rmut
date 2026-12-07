//! The query menu ($query_command), the URL menu, and notmuch search.

use super::*;

impl Gui {
    /// `Q` submitted: the address book for the query (R136).
    pub(super) fn run_query(&mut self, input: &str) {
        match rmut_front::book::Book::open(&self.session, input) {
            Ok(book) => self.mode = Mode::Query { book },
            Err(said) => self.note(said),
        }
    }

    /// The address book read again once a question about it is
    /// answered (an alias made, an entry gone).
    pub(super) fn refresh_book(&mut self) {
        if self.prompt.is_none()
            && let Mode::Query { book } = &mut self.mode
        {
            book.refresh(&self.session);
        }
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
        use rmut_front::book::BookKey;
        let Mode::Query { book } = &mut self.mode else {
            return;
        };
        match rmut_front::book::key(book, &self.session, key.code) {
            BookKey::Stay => {}
            BookKey::Close => self.mode = Mode::Index,
            BookKey::Compose(addr) => {
                self.mode = Mode::Index;
                // The normal compose chain, with To prefilled.
                let ask = self.session.start_compose_to(&addr);
                self.open_ask(ask);
            }
            BookKey::Ask(ask) => self.open_ask(Some(ask)),
            BookKey::Prompt(prompt) => self.prompt = Some(prompt),
            BookKey::Say(said) => self.note(said),
        }
    }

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
}
