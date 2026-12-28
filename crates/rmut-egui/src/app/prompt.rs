//! The prompt line: line prompts, Tab completion and the file browser
//! a prompt opens, and the help screen.

use super::*;
use rmut_front::prompt::Tab;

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
                    KeyKind::PurgeDrafts { paths } => {
                        if rmut_front::compose::purges(key.code) {
                            self.session.delete_postponed(&paths);
                        } else {
                            self.session.clear_notice();
                        }
                    }
                    KeyKind::Forget(what) => {
                        if rmut_front::book::answer_forget(&what, key.code, &mut self.session) {
                            self.refresh_book();
                        } else {
                            self.session.clear_notice();
                        }
                    }
                    // The terminal's way to make a rule: the window
                    // has a dialog, and never asks these.
                    KeyKind::Rule { step, form } => {
                        let answer = match key.code {
                            KeyCode::Char(c) if key.modifiers.is_empty() => Key::Char(c),
                            KeyCode::Enter => Key::Enter,
                            _ => Key::Other,
                        };
                        self.prompt =
                            rmut_front::rule_form::answer_key(step, form, answer, &self.session);
                    }
                    KeyKind::DeleteRule { at, rule } => match key.code {
                        KeyCode::Char('y') => self.delete_rule(at, &rule),
                        _ => self.session.clear_notice(),
                    },
                    KeyKind::DeleteMailbox { spec } => {
                        if key.code == KeyCode::Char('y') {
                            self.session.delete_folder(&spec);
                            self.run_requests();
                        } else {
                            self.session.clear_notice();
                        }
                    }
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
                // Esc at Alt+a's "Alias as: ": the address prompt back.
                Edit::Cancel if rmut_front::prompt::unpark(&mut self.prompt) => {}
                Edit::Alias => self.alias_from_prompt(),
                Edit::Cancel => {
                    self.prompt = None;
                    self.session.cancel_setup();
                }
                Edit::History(older) => self.history_step(older),
                Edit::Complete => self.tab_complete(),
                Edit::CompleteBack => self.step_candidates(true, true),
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
        // mutt's +x / =x: a mailbox under $folder, wherever one is
        // typed.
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
            LineKind::ChangeDir { read_only } => {
                if input.is_empty() {
                    return;
                }
                // mutt's Alt+c: this one mailbox opens read-only.
                self.switch_mailbox(input, read_only);
            }
            LineKind::Query => self.run_query(input),
            LineKind::Notmuch => self.notmuch_search(input),
            LineKind::BrowseDir => self.browse_dir(input),
            LineKind::CreateDir => self.create_maildir(input),
            LineKind::RenameMailbox { from } => {
                self.session.rename_folder(&from, input);
                self.run_requests();
            }
            kind @ LineKind::AliasAs { .. } => {
                self.prompt = rmut_front::prompt::alias_answer(kind, input, &mut self.session);
            }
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
            LineKind::Rule { step, form } => {
                self.prompt =
                    rmut_front::rule_form::answer_line(step, form, input, &mut self.session);
                if self.prompt.is_none() {
                    self.rule_saved();
                }
                self.run_requests();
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
    /// R131: Alt+a at an address prompt: an alias of the address at
    /// the cursor, or of the first suggestion on the bar for a word
    /// half typed.
    pub(super) fn alias_from_prompt(&mut self) {
        let suggestion = match (&self.prompt, &self.suggest) {
            (Some(Prompt::Line { edit, .. }), Some((buf, cursor, list)))
                if *buf == edit.buf && *cursor == edit.cursor =>
            {
                list.first().cloned()
            }
            _ => None,
        };
        if let Err(err) =
            rmut_front::prompt::alias_from_line(&mut self.prompt, suggestion.as_deref())
        {
            self.error(err);
        }
    }

    /// R130: the address prompt's suggestions, worked out again when
    /// its line or cursor moved (the alias file and the history are
    /// read then, not every frame).
    pub(super) fn refresh_suggestions(&mut self) {
        let Some(Prompt::Line { edit, .. }) = &self.prompt else {
            self.suggest = None;
            return;
        };
        let (buf, cursor) = (edit.buf.clone(), edit.cursor);
        if self
            .suggest
            .as_ref()
            .is_some_and(|(b, c, _)| *b == buf && *c == cursor)
        {
            return;
        }
        let list = rmut_front::prompt::suggestions(&self.prompt, &self.session);
        self.suggest = Some((buf, cursor, list));
    }

    /// Up/Down at a line prompt: over the candidates a Tab put up or
    /// the suggestions on the bar, the previous or next one (R142);
    /// else the kind's history.
    fn history_step(&mut self, older: bool) {
        self.refresh_suggestions();
        let suggesting = match (&self.prompt, &self.suggest) {
            (Some(Prompt::Line { edit, .. }), Some((buf, cursor, list))) => {
                *buf == edit.buf && *cursor == edit.cursor && !list.is_empty()
            }
            _ => false,
        };
        if let Some(tab) = rmut_front::prompt::step(
            &mut self.prompt,
            &mut self.complete,
            &mut self.session,
            older,
            suggesting,
        ) {
            self.on_tab(tab);
            return;
        }
        if let Some(Prompt::Line { edit, kind, .. }) = &mut self.prompt {
            edit.history_step(self.history.get(kind.history_bucket()), older);
        }
    }

    /// Shift+Tab: the previous candidate, starting a Tab's list (R142).
    fn step_candidates(&mut self, back: bool, start: bool) {
        if let Some(tab) = rmut_front::prompt::step(
            &mut self.prompt,
            &mut self.complete,
            &mut self.session,
            back,
            start,
        ) {
            self.on_tab(tab);
        }
    }

    pub(super) fn tab_complete(&mut self) {
        let tab = rmut_front::prompt::tab(&mut self.prompt, &mut self.complete, &mut self.session);
        self.on_tab(tab);
    }

    /// What a Tab came to: a note, an error, a file or folder browser.
    fn on_tab(&mut self, tab: Tab) {
        match tab {
            Tab::Nothing => {}
            Tab::Note(note) => self.note(note),
            Tab::Error(err) => self.error(err),
            Tab::Files {
                buf,
                cursor,
                multiple,
            } => self.file_tab_complete(&buf, cursor, multiple),
            Tab::FolderBrowser { read_only } => {
                self.open_folder_browser();
                if let Mode::Folders(browser) = &mut self.mode {
                    browser.read_only = read_only;
                }
            }
        }
    }

    /// Tab at a file prompt, mutt's way: the path before the cursor
    /// grows to what its directory's names agree on, and a Tab that
    /// changes nothing opens the file browser where it points. The
    /// TUI's, ported.
    pub(super) fn file_tab_complete(&mut self, buf: &str, cursor: usize, multiple: bool) {
        use rmut_front::prompt::FileTab;
        match rmut_front::prompt::file_tab(&mut self.prompt, &mut self.file_tab, buf, cursor) {
            FileTab::Done => {}
            FileTab::Note(note) => self.note(note),
            FileTab::Error(err) => self.error(err),
            FileTab::Browse { dir, prefix } => self.open_file_browser(dir, &prefix, multiple),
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
        let page = self.view_size.rows.max(1);
        let Mode::Files { browser, .. } = &mut self.mode else {
            return;
        };
        match browser.on_key(key.code, page) {
            Ok(files::OnKey::Picked(files::Picked::Files(paths))) => self.close_file_browser(paths),
            Ok(files::OnKey::Picked(files::Picked::Nothing)) => {}
            Ok(files::OnKey::Chdir(here)) => {
                self.prompt = Some(Prompt::line("Chdir to: ", here, LineKind::FileChdir));
            }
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
        let page = self.view_size.rows;
        let Mode::Help { lines, scroll } = &mut self.mode else {
            return;
        };
        if rmut_front::keymap::text_screen_key(key.code, scroll, lines.len(), page) {
            self.mode = Mode::Index;
            // Leaving the attachment review resumes the send flow: a
            // staged draft means the compose menu is what q returns
            // to, never the bare index.
            if self.session.draft().is_some() {
                self.open_compose_menu();
            }
        }
    }
}
