//! The prompt line: line prompts, Tab completion and the file browser
//! a prompt opens, and the help screen.

use super::*;

impl Gui {
    pub(super) fn handle_prompt_key(&mut self, key: KeyEvent) {
        match &mut self.prompt {
            Some(Prompt::Key { .. }) => {
                let Some(Prompt::Key { kind, .. }) = self.prompt.take() else {
                    return;
                };
                // The window's own questions take Y, N and R as y, n
                // and r (the session's fold its own).
                let key = match key.code {
                    KeyCode::Char(c) if !matches!(kind, KeyKind::Ask(_)) => {
                        KeyEvent::new(KeyCode::Char(c.to_ascii_lowercase()), key.modifiers)
                    }
                    _ => key,
                };
                match kind {
                    KeyKind::Ask(what) => {
                        let answer = match key.code {
                            // Ctrl+G calls a question off, as Esc does.
                            KeyCode::Char(_)
                                if key.modifiers.contains(rmut_front::KeyModifiers::CONTROL) =>
                            {
                                Key::Other
                            }
                            KeyCode::Char(c) => Key::Char(c),
                            KeyCode::Enter => Key::Enter,
                            _ => Key::Other,
                        };
                        self.answer_ask(Answer::Key(what, answer));
                    }
                    KeyKind::PrintPart => {
                        if key.code == KeyCode::Char('y') {
                            self.print_part();
                        }
                    }
                    KeyKind::Recall => match key.code {
                        KeyCode::Char('r') => self.recall_postponed(),
                        KeyCode::Char('n') => {
                            let ask = self.session.start_compose(ComposeKind::New);
                            self.open_ask(ask);
                        }
                        _ => {}
                    },
                }
            }
            // mutt's "('?' for list)": the file browser, before
            // anything is typed.
            Some(Prompt::Line { edit, kind, .. })
                if key.code == KeyCode::Char('?')
                    && key.modifiers.is_empty()
                    && edit.buf.is_empty()
                    && kind.file_prompt().is_some() =>
            {
                let multiple = kind.file_prompt() == Some(true);
                self.open_file_browser(None, "", multiple);
            }
            Some(Prompt::Line { edit, .. }) => match edit.key(key) {
                Edit::Cancel => {
                    self.prompt = None;
                    self.session.cancel_setup();
                }
                Edit::History(older) => {
                    if let Some(Prompt::Line { edit, kind, .. }) = &mut self.prompt {
                        edit.history_step(self.history.get(kind.history_bucket()), older);
                    }
                }
                Edit::Complete => self.tab_complete(),
                Edit::Submit => {
                    if let Some(Prompt::Line { edit, kind, .. }) = self.prompt.take() {
                        self.history.push(kind.history_bucket(), &edit.buf);
                        if let Some(path) = self.history_path() {
                            let cap = self.session.config.ui.save_history.unwrap_or(100);
                            self.history.save(&path, cap);
                        }
                        self.run_line_prompt(kind, edit.buf.trim());
                    }
                }
                Edit::Edited | Edit::Ignored => {}
            },
            None => {}
        }
    }

    pub(super) fn run_line_prompt(&mut self, kind: LineKind, input: &str) {
        let expanded;
        let input = match &kind {
            LineKind::ChangeDir { .. } => {
                expanded = rmut_core::config::expand_folder(
                    input,
                    self.session.config.mail.folder.as_deref(),
                );
                expanded.as_str()
            }
            _ => input,
        };
        match kind {
            LineKind::Ask { what, .. } => self.answer_ask(Answer::Line(what, input)),
            LineKind::ChangeDir { read_only } => {
                if input.is_empty() {
                    return;
                }
                // mutt's Alt+c: this one mailbox opens read-only.
                self.switch_mailbox(input, read_only);
            }
            LineKind::Query => self.run_query(input),
            LineKind::Notmuch => self.notmuch_search(input),
            LineKind::PagerSearch => {
                if !input.is_empty() {
                    self.pager_search = Some(rmut_core::pattern::Matcher::new(input));
                    self.pager_search_off = false;
                    self.pager_search_text = input.to_string();
                }
                if self.pager_search.is_some() {
                    self.pager_search_step(true);
                } else {
                    self.error("No search pattern.");
                }
            }
            LineKind::SavePart => self.save_part(input),
            LineKind::FileChdir => {
                if let Mode::Files { browser, .. } = &mut self.mode
                    && !input.is_empty()
                    && let Err(err) = browser.chdir(rmut_session::expand_tilde(input), None)
                {
                    self.error(err);
                }
            }
            LineKind::PipePart => self.pipe_part(input),
            LineKind::EnterCommand => {
                if input.is_empty() {
                    return;
                }
                // The sidebar's runtime toggle is the front end's, so
                // only a config change moves it, not a recompile.
                let sidebar_before = self.session.config.sidebar.visible;
                let run = self.session.run_command_line(input);
                let mut reports = run.reports;
                reports.extend(run.warnings);
                self.run_requests();
                if self.session.config.sidebar.visible != sidebar_before {
                    self.sidebar_visible = self.session.config.sidebar.visible;
                    self.refresh_sidebar();
                }
                if !reports.is_empty() {
                    self.note(reports.join("; "));
                }
            }
        }
    }

    /// Tab at a prompt: at an address prompt, complete the token
    /// against aliases and query_command; at a mailbox prompt,
    /// against the folder candidates; with nothing typed at the c
    /// prompt, the folder browser opens instead. Repeated Tab
    /// cycles. The TUI's, ported.
    pub(super) fn tab_complete(&mut self) {
        let (buf_now, cursor, kind) = match &self.prompt {
            Some(Prompt::Line { edit, kind, .. }) => (edit.buf.clone(), edit.cursor, kind.clone()),
            _ => return,
        };
        if let Some(multiple) = kind.file_prompt() {
            self.file_tab_complete(&buf_now, cursor, multiple);
            return;
        }
        let is_addr = matches!(
            kind,
            LineKind::Ask {
                wants: Wants::Address,
                ..
            }
        );
        let is_mbox = matches!(
            kind,
            LineKind::Ask {
                wants: Wants::Mailbox,
                ..
            } | LineKind::ChangeDir { .. }
        );
        if !is_addr && !is_mbox {
            return;
        }
        if matches!(kind, LineKind::ChangeDir { .. }) && buf_now.trim().is_empty() {
            self.prompt = None;
            self.complete = None;
            self.open_folder_browser();
            return;
        }
        let set_buf = |gui: &mut Gui, (text, at): &(String, usize)| {
            if let Some(Prompt::Line { edit, .. }) = &mut gui.prompt {
                edit.set(text);
                edit.cursor = *at;
            }
        };
        if let Some(c) = &mut self.complete
            && let Some((next, note)) = c.cycle(&buf_now)
        {
            set_buf(self, &next);
            self.note(note);
            return;
        }
        self.complete = None;
        let (start, word) = Complete::token(&buf_now, cursor, is_addr);
        if word.is_empty() {
            self.error("nothing to complete");
            return;
        }
        let candidates = if is_addr {
            rmut_core::alias::complete(
                &word,
                &rmut_core::alias::load(self.session.config.mail.alias_file.as_deref()),
                self.session.config.mail.query_command.as_deref(),
                self.session.config.mail.sort_alias.as_deref(),
            )
        } else {
            let specs = self.session.folder_candidates();
            // The typed prefix against the spec as written and
            // tilde-expanded, so both spellings hit.
            let wexp = rmut_session::expand_tilde(&word).display().to_string();
            specs
                .into_iter()
                .map(|(spec, _)| spec)
                .filter(|s| {
                    s.starts_with(&word)
                        || rmut_session::expand_tilde(s)
                            .display()
                            .to_string()
                            .starts_with(&wexp)
                })
                .collect()
        };
        if candidates.is_empty() {
            self.error(format!("no matches for {word}"));
            return;
        }
        let (state, next, note) = Complete::first(&buf_now, cursor, start, candidates);
        set_buf(self, &next);
        if let Some(note) = note {
            self.note(note);
        }
        self.complete = Some(state);
    }

    /// Tab at a file prompt, mutt's way: the path before the cursor
    /// grows to what its directory's names agree on, and a Tab that
    /// changes nothing opens the file browser where it points. The
    /// TUI's, ported.
    pub(super) fn file_tab_complete(&mut self, buf: &str, cursor: usize, multiple: bool) {
        let (head, tail) = buf.split_at(byte_at(buf, cursor));
        match files::tab(head, self.file_tab.as_deref()) {
            files::Tab::Fill(line, n) => {
                if let Some(Prompt::Line { edit, .. }) = &mut self.prompt {
                    edit.set(&format!("{line}{tail}"));
                    edit.cursor = line.chars().count();
                }
                if n > 1 {
                    self.note(format!("{n} matches; Tab again lists them"));
                }
                self.file_tab = Some(line);
            }
            files::Tab::NoMatch => {
                self.file_tab = None;
                self.error(format!("no matches for {head}"));
            }
            files::Tab::Browse { dir, prefix } => self.open_file_browser(dir, &prefix, multiple),
        }
    }

    /// The file browser over the open prompt, which waits in it. From
    /// the browser's own `c` prompt, the browser moves instead.
    pub(super) fn open_file_browser(
        &mut self,
        dir: Option<std::path::PathBuf>,
        prefix: &str,
        multiple: bool,
    ) {
        self.file_tab = None;
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        if let Mode::Files { browser, .. } = &mut self.mode {
            if let Err(err) = browser.chdir(dir.unwrap_or_else(|| browser.dir.clone()), None) {
                self.error(err);
            }
            return;
        }
        match files::Browser::open(dir, self.last_file_dir.as_deref(), prefix, multiple) {
            Ok(browser) => {
                let back = std::mem::replace(&mut self.mode, Mode::Index);
                self.mode = Mode::Files {
                    browser,
                    prompt: Box::new(prompt),
                    back: Box::new(back),
                };
            }
            Err(err) => {
                self.prompt = Some(prompt);
                self.error(err);
            }
        }
    }

    pub(super) fn handle_files_key(&mut self, key: KeyEvent) {
        let page = self.view_size.0.max(1);
        let Mode::Files { browser, .. } = &mut self.mode else {
            return;
        };
        let last = browser.entries.len().saturating_sub(1);
        let picked = match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                browser.sel = (browser.sel + 1).min(last);
                Ok(None)
            }
            KeyCode::Char('k') | KeyCode::Up => {
                browser.sel = browser.sel.saturating_sub(1);
                Ok(None)
            }
            KeyCode::Char(' ') | KeyCode::PageDown => {
                browser.sel = (browser.sel + page).min(last);
                Ok(None)
            }
            KeyCode::Char('-') | KeyCode::PageUp => {
                browser.sel = browser.sel.saturating_sub(page);
                Ok(None)
            }
            KeyCode::Home => {
                browser.sel = 0;
                Ok(None)
            }
            KeyCode::End => {
                browser.sel = last;
                Ok(None)
            }
            KeyCode::Char('t') => browser.toggle_tag().map(|()| None),
            KeyCode::Enter => browser.select().map(Some),
            KeyCode::Char('q') | KeyCode::Esc => Ok(Some(browser.exit())),
            KeyCode::Char('c') => {
                let here = format!("{}/", browser.title());
                self.prompt = Some(Prompt::Line {
                    label: "Chdir to: ".into(),
                    edit: LineEdit::new(here),
                    kind: LineKind::FileChdir,
                });
                Ok(None)
            }
            _ => Ok(None),
        };
        match picked {
            Ok(Some(files::Picked::Files(paths))) => self.close_file_browser(paths),
            Ok(_) => {}
            Err(err) => self.error(err),
        }
    }

    /// Leave the file browser with what was picked: the attach prompt
    /// attaches every file (mutt's MUTT_SEL_MULTI), any other takes
    /// the one path into its line to be confirmed, and nothing picked
    /// returns to the prompt as it was.
    pub fn close_file_browser(&mut self, paths: Vec<std::path::PathBuf>) {
        let Mode::Files {
            browser,
            prompt,
            back,
        } = std::mem::replace(&mut self.mode, Mode::Index)
        else {
            return;
        };
        self.last_file_dir = Some(browser.dir);
        self.mode = *back;
        let mut prompt = *prompt;
        let Prompt::Line { edit, kind, .. } = &mut prompt else {
            return;
        };
        match (kind.clone(), paths.as_slice()) {
            (_, []) => self.prompt = Some(prompt),
            (
                LineKind::Ask {
                    what: LineAsk::AttachFile,
                    ..
                },
                _,
            ) => self.attach_paths(&paths),
            (_, [path, ..]) => {
                edit.set(&files::tilde(path));
                self.prompt = Some(prompt);
            }
        }
    }

    pub(super) fn handle_help_key(&mut self, key: KeyEvent) {
        let page = self.view_size.0;
        let Mode::Help { lines, scroll } = &mut self.mode else {
            return;
        };
        let max = lines.len().saturating_sub(page);
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc | KeyCode::Char('?') => {
                self.mode = Mode::Index;
                // Leaving the entry preview resumes the send flow,
                // the TUI's way: a staged draft means the compose
                // menu is what q returns to, never the bare index.
                if self.session.draft().is_some() {
                    self.open_compose_menu();
                }
            }
            KeyCode::Char('j') | KeyCode::Down => *scroll = (*scroll + 1).min(max),
            KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
            KeyCode::Char(' ') | KeyCode::PageDown => *scroll = (*scroll + page).min(max),
            KeyCode::Char('-') | KeyCode::PageUp => *scroll = scroll.saturating_sub(page),
            _ => {}
        }
    }
}
