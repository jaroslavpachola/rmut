//! The prompt line and what hangs off it: help and the error
//! history, the triage review, what-key, line and key prompts with
//! their history and Tab completion, and the file browser a prompt
//! opens.

use super::*;
use rmut_front::prompt::Tab;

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

    /// The triage review, or the rules', once nothing else is in its
    /// way: over the index or a message, never over a menu or a
    /// prompt.
    pub(super) fn show_triage_when_free(&mut self) {
        if self.prompt.is_some() || !matches!(self.mode, Mode::Index | Mode::Pager(_)) {
            return;
        }
        if let Some(triage) = self.triage_waiting.take() {
            self.mode = Mode::Triage {
                review: Box::new(rmut_front::triage::Review::new(*triage)),
            };
        } else if let Some(run) = self.rules_waiting.take() {
            self.mode = Mode::Rules {
                review: Box::new(rmut_front::rules::Review::new(*run)),
            };
        }
    }

    pub(super) fn handle_rules_key(&mut self, key: KeyEvent, page: usize) {
        let Mode::Rules { review } = &mut self.mode else {
            return;
        };
        match review.key(&key, page) {
            rmut_front::rules::Step::Stay => {}
            rmut_front::rules::Step::Close => {
                self.mode = Mode::Index;
                self.note("rules discarded");
            }
            rmut_front::rules::Step::Apply => {
                let Mode::Rules { review } = mem::replace(&mut self.mode, Mode::Index) else {
                    return;
                };
                self.session.apply_rules(&review.run);
            }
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
        self.note(rmut_front::keymap::WHAT_KEY_PROMPT);
    }

    pub(super) fn handle_help_key(&mut self, key: KeyEvent, page: usize) {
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

    // ---- prompts ----

    /// A paste: into a line prompt as text, never keys. With no line
    /// open it is dropped, as pasted text in the index would run as
    /// commands.
    pub(super) fn paste(&mut self, raw: &str) {
        if let Some(prompt) = &mut self.prompt
            && let Some(cut_short) = prompt.paste(raw)
        {
            self.clear_notice();
            if cut_short {
                self.note(rmut_front::editor::paste_cut_note());
            }
        }
    }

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
                // Esc at Alt+a's "Alias as: ": the address prompt back.
                Edit::Cancel if rmut_front::prompt::unpark(&mut self.prompt) => {}
                Edit::Alias => {
                    if let Err(err) = rmut_front::prompt::alias_from_line(&mut self.prompt, None) {
                        self.error(err);
                    }
                }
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
                Edit::CompleteBack => self.step_candidates(true, true),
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

    /// Up/Down at a line prompt: over the candidates a Tab put up,
    /// the previous or next one (R142); else recall the kind's history
    /// (newest first), where stepping back past the newest restores
    /// the line that was being typed.
    pub(super) fn history_step(&mut self, older: bool) {
        if let Some(tab) = rmut_front::prompt::step(
            &mut self.prompt,
            &mut self.complete,
            &mut self.session,
            older,
            false,
        ) {
            self.on_tab(tab);
            return;
        }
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
            KeyKind::Rule { step, form } => {
                let key = match code {
                    KeyCode::Char(c) => Key::Char(c),
                    KeyCode::Enter => Key::Enter,
                    _ => Key::Other,
                };
                self.prompt = rmut_front::rule_form::answer_key(step, form, key, &self.session);
            }
            KeyKind::DeleteRule { at, rule } => match code {
                KeyCode::Char('y') => self.delete_rule(at, &rule),
                _ => self.note(""),
            },
            KeyKind::DeleteMailbox { spec } => {
                if matches!(code, KeyCode::Char('y')) {
                    self.session.delete_folder(&spec);
                    self.run_requests_quietly();
                } else {
                    self.note("");
                }
            }
            KeyKind::PrintPart => {
                if code == KeyCode::Char('y') {
                    self.print_part();
                }
            }
            KeyKind::PurgeDrafts { paths } => {
                if rmut_front::compose::purges(code) {
                    self.session.delete_postponed(&paths);
                } else {
                    self.note("");
                }
            }
            KeyKind::Forget(what) => {
                if rmut_front::book::answer_forget(&what, code, &mut self.session) {
                    self.refresh_book();
                } else {
                    self.note("");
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
        let tab = rmut_front::prompt::tab(&mut self.prompt, &mut self.complete, &mut self.session);
        self.on_tab(tab);
    }

    /// Shift+Tab (and Up/Down over a list): the previous or next
    /// candidate, starting a Tab's list when `start` (R142).
    pub(super) fn step_candidates(&mut self, back: bool, start: bool) {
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
    /// changes nothing opens the file browser where it points.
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
        // typed. Macros come through here too, which is what makes
        // "s=archive<enter>" work.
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
            LineKind::ChangeDir { read_only: false } => self.open_mailbox_spec(input),
            LineKind::ChangeDir { read_only: true } => self.open_mailbox_read_only(input),
            LineKind::BrowseDir => self.browse_dir(input),
            LineKind::CreateDir => self.create_maildir(input),
            LineKind::RenameMailbox { from } => {
                self.session.rename_folder(&from, input);
                self.run_requests_quietly();
            }
            kind @ LineKind::AliasAs { .. } => {
                self.prompt = rmut_front::prompt::alias_answer(kind, input, &mut self.session);
            }
            LineKind::Rule { step, form } => {
                self.prompt =
                    rmut_front::rule_form::answer_line(step, form, input, &mut self.session);
                self.rule_prompts_done();
                self.run_requests_quietly();
            }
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
