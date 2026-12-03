//! The prompt line and what hangs off it: help and the error
//! history, the triage review, what-key, line and key prompts with
//! their history and Tab completion, and the file browser a prompt
//! opens.

use super::*;

impl App {
    pub(super) fn open_help(&mut self) {
        self.mode = Mode::Help {
            lines: self.keymap.help_lines(),
            scroll: 0,
        };
    }

    /// mutt's error-history: the recent complaints on the help
    /// screen's machinery, oldest first.
    pub(super) fn open_error_history(&mut self, errors: Vec<String>) {
        let mut lines = vec!["Error history".to_string(), String::new()];
        if errors.is_empty() {
            lines.push("  (no errors yet)".to_string());
        }
        lines.extend(errors.into_iter().map(|e| format!("  {e}")));
        self.mode = Mode::Help { lines, scroll: 0 };
    }

    /// The triage review, once nothing else is in its way: over the
    /// index or a message, never over a menu or a prompt.
    pub(super) fn show_triage_when_free(&mut self) {
        if self.prompt.is_some() || !matches!(self.mode, Mode::Index | Mode::Pager(_)) {
            return;
        }
        if let Some(triage) = self.triage_waiting.take() {
            self.mode = Mode::Triage {
                review: Box::new(rmut_front::triage::Review::new(*triage)),
            };
        }
    }

    pub(super) fn handle_triage_key(&mut self, key: KeyEvent, page: usize) {
        let Mode::Triage { review } = &mut self.mode else {
            return;
        };
        match review.key(&key, page) {
            rmut_front::triage::Step::Stay => {}
            rmut_front::triage::Step::Close => {
                self.mode = Mode::Index;
                self.note("triage discarded");
            }
            rmut_front::triage::Step::Apply => {
                let Mode::Triage { review } = mem::replace(&mut self.mode, Mode::Index) else {
                    return;
                };
                self.session.apply_triage(&review.triage);
            }
        }
    }

    /// mutt's what-key: from here until Ctrl+G, every key is named.
    pub(super) fn start_what_key(&mut self) {
        self.what_key = true;
        self.note("Enter keys (^G to abort): ");
    }

    pub(super) fn handle_help_key(&mut self, key: KeyEvent, page: usize) {
        let Mode::Help { lines, scroll } = &mut self.mode else {
            return;
        };
        let max_scroll = lines.len().saturating_sub(page);
        match key.code {
            KeyCode::Char('q') | KeyCode::Char('i') | KeyCode::Esc | KeyCode::Char('?') => {
                self.mode = Mode::Index;
                // Leaving the attachment review resumes the send flow.
                if self.session.draft().is_some() {
                    self.open_compose_menu();
                }
            }
            KeyCode::Char('j') | KeyCode::Down => *scroll = (*scroll + 1).min(max_scroll),
            KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
            KeyCode::Char(' ') | KeyCode::PageDown => *scroll = (*scroll + page).min(max_scroll),
            KeyCode::Char('-') | KeyCode::PageUp => *scroll = scroll.saturating_sub(page),
            KeyCode::Home => *scroll = 0,
            KeyCode::End => *scroll = max_scroll,
            _ => {}
        }
    }

    // ---- prompts ----

    pub(super) fn handle_prompt_key(&mut self, key: KeyEvent) {
        match &mut self.prompt {
            Some(Prompt::Key { kind, .. }) => {
                let kind = kind.clone();
                self.prompt = None;
                // Ctrl+G calls a question off, as Esc does.
                let code = match is_ctrl(&key) {
                    true => KeyCode::Esc,
                    false => key.code,
                };
                self.run_key_prompt(kind, code);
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
                    // Escaping a sub-prompt of the send flow (attach
                    // file) returns to the compose menu; the file
                    // browser's own prompt returns to the browser.
                    if self.session.draft().is_some() && !matches!(self.mode, Mode::Files { .. }) {
                        self.open_compose_menu();
                    }
                }
                Edit::History(older) => self.history_step(older),
                Edit::Complete => self.tab_complete(),
                Edit::Submit => {
                    if let Some(Prompt::Line { edit, kind, .. }) = self.prompt.take() {
                        self.history.push(kind.history_bucket(), &edit.buf);
                        self.run_line_prompt(kind, edit.buf.trim());
                    }
                }
                Edit::Edited | Edit::Ignored => {}
            },
            None => {}
        }
    }

    /// Up/Down at a line prompt: recall the kind's history (newest
    /// first); stepping back past the newest restores the line that
    /// was being typed.
    /// mutt's $history_file: the file path, expanded.
    pub(super) fn history_path(&self) -> Option<std::path::PathBuf> {
        self.session
            .config
            .ui
            .history_file
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .map(expand_tilde)
    }

    pub(super) fn load_history(&mut self) {
        if let Some(path) = self.history_path() {
            self.history.load(&path);
        }
    }

    /// Write the history back, capped at save_history entries per
    /// bucket, so the next session recalls it.
    pub(super) fn save_history(&mut self) {
        if let Some(path) = self.history_path() {
            let cap = self.session.config.ui.save_history.unwrap_or(100);
            self.history.save(&path, cap);
        }
    }

    pub(super) fn history_step(&mut self, older: bool) {
        if let Some(Prompt::Line { edit, kind, .. }) = &mut self.prompt {
            edit.history_step(self.history.get(kind.history_bucket()), older);
        }
    }

    pub(super) fn run_key_prompt(&mut self, kind: KeyKind, code: KeyCode) {
        // The front end's own questions take Y, N and R as y, n and r
        // (the session's fold its own).
        let code = match code {
            KeyCode::Char(c) if !matches!(kind, KeyKind::Ask(_)) => {
                KeyCode::Char(c.to_ascii_lowercase())
            }
            other => other,
        };
        match kind {
            KeyKind::Ask(what) => {
                let key = match code {
                    KeyCode::Char(c) => Key::Char(c),
                    KeyCode::Enter => Key::Enter,
                    _ => Key::Other,
                };
                self.answer_ask(Answer::Key(what, key));
            }
            KeyKind::Recall => match code {
                KeyCode::Char('r') => self.recall_postponed(),
                KeyCode::Char('n') => {
                    let ask = self.session.start_compose(ComposeKind::New);
                    self.open_ask(ask);
                }
                _ => {}
            },
            KeyKind::DeleteMailbox { spec } => {
                if matches!(code, KeyCode::Char('y')) {
                    match self.session.delete_folder(&spec) {
                        Ok(id) => {
                            self.note(format!("deleted {id}"));
                            self.refresh_folders();
                        }
                        Err(err) => self.error(format!("{err:#}")),
                    }
                } else {
                    self.note("");
                }
            }
            KeyKind::PrintPart => {
                if code == KeyCode::Char('y') {
                    self.print_part();
                }
            }
        }
    }

    /// Tab at a prompt: at an address prompt, complete the token under
    /// the cursor against aliases and query_command; at a mailbox
    /// prompt (c, save, copy), complete the buffer against the folder
    /// candidates, and with nothing typed at the c prompt, open the
    /// folder browser instead. Repeated Tab cycles the candidates.
    pub(super) fn tab_complete(&mut self) {
        let (buf_now, cursor, kind) = match &self.prompt {
            Some(Prompt::Line { edit, kind, .. }) => (edit.buf.clone(), edit.cursor, kind.clone()),
            _ => return,
        };
        if let Some(multiple) = kind.file_prompt() {
            self.file_tab_complete(&buf_now, cursor, multiple);
            return;
        }
        // A session question says what its answer is; the front end's
        // own prompts are classified here.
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
            } | LineKind::ChangeDir
                | LineKind::BrowseDir
        );
        if !is_addr && !is_mbox {
            return;
        }
        if matches!(kind, LineKind::ChangeDir) && buf_now.trim().is_empty() {
            self.prompt = None;
            self.complete = None;
            self.open_folder_browser();
            return;
        }
        let set_buf = |app: &mut App, (text, at): &(String, usize)| {
            if let Some(Prompt::Line { edit, .. }) = &mut app.prompt {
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
            alias::complete(
                &word,
                &alias::load(self.session.config.mail.alias_file.as_deref()),
                self.session.config.mail.query_command.as_deref(),
                self.session.config.mail.sort_alias.as_deref(),
            )
        } else {
            let specs = self.session.folder_candidates();
            // Match the typed prefix against the spec as written and
            // tilde-expanded, so ~/Mail and /home/jane/Mail both hit.
            let wexp = expand_tilde(&word).display().to_string();
            specs
                .into_iter()
                .map(|(spec, _)| spec)
                .filter(|s| {
                    s.starts_with(&word) || expand_tilde(s).display().to_string().starts_with(&wexp)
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
    /// changes nothing opens the file browser where it points.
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
    pub(super) fn open_file_browser(&mut self, dir: Option<PathBuf>, prefix: &str, multiple: bool) {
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
                let back = mem::replace(&mut self.mode, Mode::Index);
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

    pub(super) fn handle_files_key(&mut self, key: KeyEvent, page: usize) {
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
                self.prompt = Some(Prompt::line("Chdir to: ", here, LineKind::FileChdir));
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
    pub(super) fn close_file_browser(&mut self, paths: Vec<PathBuf>) {
        let Mode::Files {
            browser,
            prompt,
            back,
        } = mem::replace(&mut self.mode, Mode::Index)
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
            ) => {
                for path in &paths {
                    let typed = files::tilde(path);
                    self.history.push("file", &typed);
                    self.answer_ask(Answer::Line(LineAsk::AttachFile, &typed));
                }
                if paths.len() > 1 {
                    self.note(format!("attached {} files", paths.len()));
                }
            }
            (_, [path, ..]) => {
                edit.set(&files::tilde(path));
                self.prompt = Some(prompt);
            }
        }
    }

    pub(super) fn run_line_prompt(&mut self, kind: LineKind, input: &str) {
        // mutt's +x / =x: a mailbox under $folder, wherever one is
        // typed. Macros come through here too, which is what makes an
        // imported "<save-message>=archive<enter>" work.
        let expanded;
        let input = match kind.takes_mailbox() {
            true => {
                expanded = rmut_core::config::expand_folder(
                    input,
                    self.session.config.mail.folder.as_deref(),
                );
                expanded.as_str()
            }
            false => input,
        };
        match kind {
            LineKind::Ask { what, .. } => self.answer_ask(Answer::Line(what, input)),
            LineKind::PagerSearch => {
                if !input.is_empty() {
                    self.pager_search = Some(pattern::Matcher::new(input));
                    self.pager_search_off = false;
                    self.pager_search_text = input.to_string();
                }
                if self.pager_search.is_some() {
                    self.pager_search_step(true);
                } else {
                    self.error("No search pattern.");
                }
            }
            LineKind::ChangeDir => self.open_mailbox_spec(input),
            LineKind::ChangeDirReadOnly => self.open_mailbox_read_only(input),
            LineKind::BrowseDir => self.browse_dir(input),
            LineKind::CreateDir => self.create_maildir(input),
            LineKind::RenameMailbox { from } => match self.session.rename_folder(&from, input) {
                Ok(to) => {
                    self.note(format!("renamed to {to}"));
                    self.refresh_folders();
                }
                Err(err) => self.error(format!("{err:#}")),
            },
            LineKind::SavePart => self.save_part(input),
            LineKind::FileChdir => {
                if let Mode::Files { browser, .. } = &mut self.mode
                    && !input.is_empty()
                    && let Err(err) = browser.chdir(expand_tilde(input), None)
                {
                    self.error(err);
                }
            }
            LineKind::PipePart => self.pipe_part(input),
            LineKind::Query => self.run_query(input),
            LineKind::Notmuch => self.notmuch_search(input),
            LineKind::EnterCommand => self.run_command_line(input),
        }
    }

    // ---- index ----
}
