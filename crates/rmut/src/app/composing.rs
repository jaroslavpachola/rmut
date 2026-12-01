//! Drafts on screen: the editor round, the compose menu, undo, and
//! postponed messages.

use super::*;

impl App {
    pub(super) fn edit_draft(&mut self, terminal: &mut DefaultTerminal, compose: Compose) {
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
            .arg(&compose.path)
            .status();
        *terminal = ratatui::init();
        let _ = terminal.clear();
        match status {
            Ok(s) if s.success() => {
                self.session.set_draft(compose);
                self.open_compose_menu();
            }
            _ => {
                self.error(format!(
                    "editor failed; draft kept at {}",
                    compose.path.display()
                ));
            }
        }
    }

    /// A plain file into the editor (mutt's new-mime), the compose
    /// menu back afterwards.
    pub(super) fn edit_file(&mut self, terminal: &mut DefaultTerminal, path: &Path) {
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
            .arg(path)
            .status();
        *terminal = ratatui::init();
        let _ = terminal.clear();
        if !status.is_ok_and(|s| s.success()) {
            self.error(format!("editor failed on {}", path.display()));
        }
        self.open_compose_menu();
    }

    /// Mutt's compose menu: entered after the editor, and again after
    /// every sub-prompt, until y sends, P/q postpones, or q discards.
    pub(super) fn open_compose_menu(&mut self) {
        if self.session.draft().is_some() {
            let sel = match self.mode {
                Mode::Compose { sel } => sel,
                _ => 0,
            };
            self.mode = Mode::Compose { sel };
        }
    }

    /// Header lines the compose menu shows; From falls back to the
    /// identity that send would use.
    pub fn compose_header_lines(&self) -> Vec<(&'static str, String)> {
        let head = self.session.draft_head();
        let get = |n: &str| rmut_session::header_value(&head, n).unwrap_or_default();
        let from = match rmut_session::header_value(&head, "From") {
            Some(f) => f,
            None => self
                .session
                .current_identity(&[])
                .from_line()
                .unwrap_or_else(|| default_from(&maildir::hostname())),
        };
        let security = self
            .session
            .draft()
            .map(|c| c.security_label())
            .filter(|l| !l.is_empty())
            .unwrap_or("none");
        let fcc = match self.session.draft().and_then(|c| c.fcc.clone()) {
            Some(fcc) if fcc.is_empty() => "(no copy)".into(),
            Some(fcc) => fcc,
            None if self.session.config.mail.copy == Some(false) => "(no copy)".into(),
            None => {
                let default = self.session.default_fcc(self.session.draft());
                if default.is_empty() {
                    "(nearby Sent maildir)".into()
                } else {
                    default
                }
            }
        };
        vec![
            ("From", from),
            ("To", get("To")),
            ("Cc", get("Cc")),
            ("Bcc", get("Bcc")),
            ("Subject", get("Subject")),
            ("Fcc", fcc),
            ("Security", security.to_string()),
            (
                "Markdown",
                match self.session.draft_markdown() {
                    true => "yes (text and html)",
                    false => "no",
                }
                .to_string(),
            ),
        ]
    }

    /// Attachment-table entries: the body, the forwarded original,
    /// then every Attach: file, in detach order.
    pub fn compose_entries(&self) -> Vec<String> {
        let Some(c) = self.session.draft() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let body_size = std::fs::metadata(&c.path).map(|m| m.len()).unwrap_or(0);
        out.push(format!(
            "{:<28} {:>8}  text/plain",
            "(message body)",
            rmut_front::pager::humanize_size(body_size)
        ));
        if let Some(orig) = &c.attach {
            let size = std::fs::metadata(orig).map(|m| m.len()).unwrap_or(0);
            out.push(format!(
                "{:<28} {:>8}  message/rfc822  forwarded original",
                orig.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
                rmut_front::pager::humanize_size(size)
            ));
        }
        let text = draft_full(c).unwrap_or_default();
        for a in compose::extract_attachments(&text).1 {
            let size = match std::fs::metadata(&a.path) {
                Ok(m) => rmut_front::pager::humanize_size(m.len()),
                Err(_) => "missing!".into(),
            };
            // mutt's table shows the disposition and the unlink mark
            // as one-letter columns; here they read as words.
            let mut marks = String::new();
            if a.inline {
                marks += " [inline]";
            }
            if a.unlink {
                marks += " [unlink]";
            }
            if let Some(name) = &a.name {
                marks += &format!(" as {name}");
            }
            out.push(format!(
                "{:<28} {:>8}  {}{}{}",
                a.path.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
                size,
                a.mime
                    .as_deref()
                    .unwrap_or_else(|| compose::content_type(&a.path)),
                marks,
                a.description
                    .as_deref()
                    .map(|d| format!("  ({d})"))
                    .unwrap_or_default(),
            ));
        }
        out
    }

    pub(super) fn handle_compose_key(&mut self, key: KeyEvent) {
        let entries = self.compose_entries().len();
        let Mode::Compose { sel } = &mut self.mode else {
            return;
        };
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => *sel = (*sel + 1).min(entries.saturating_sub(1)),
            KeyCode::Char('k') | KeyCode::Up => *sel = sel.saturating_sub(1),
            KeyCode::Char('y') => {
                self.mode = Mode::Index;
                let ask = self.session.send_draft();
                self.open_ask(ask);
            }
            KeyCode::Char('e') => {
                self.mode = Mode::Index;
                if let Some(c) = self.session.take_draft() {
                    self.pending_editor = Some(c);
                }
            }
            // Before plain t: ctrl+t edits the selected attachment's
            // content-type (mutt's edit-type).
            KeyCode::Char('t') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let sel = *sel;
                let ask = self.session.ask_attach_field(sel, true);
                self.open_ask(ask);
            }
            KeyCode::Char('t') => self.ask_header("To"),
            KeyCode::Char('c') => self.ask_header("Cc"),
            KeyCode::Char('b') => self.ask_header("Bcc"),
            KeyCode::Char('s') => self.ask_header("Subject"),
            KeyCode::Char('F') => self.ask_header("From"),
            KeyCode::Char('r') => self.ask_header("Reply-To"),
            // Before plain d: ctrl+d toggles the disposition.
            KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let sel = *sel;
                self.session.toggle_disposition(sel);
            }
            KeyCode::Char('d') => {
                let sel = *sel;
                let ask = self.session.ask_attach_field(sel, false);
                self.open_ask(ask);
            }
            KeyCode::Char('f') => {
                let ask = self.session.ask_fcc();
                self.open_ask(ask);
            }
            KeyCode::Char('a') => {
                let ask = self.session.ask_attach_file();
                self.open_ask(ask);
            }
            KeyCode::Char('A') => self.session.attach_messages(),
            KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                let sel = *sel;
                let ask = self.session.ask_rename_attachment(sel);
                self.open_ask(ask);
            }
            KeyCode::Char('u') => {
                let sel = *sel;
                self.session.toggle_unlink(sel);
            }
            KeyCode::Char('n') => {
                let ask = self.session.ask_new_mime();
                self.open_ask(ask);
            }
            KeyCode::Char('K') | KeyCode::Char('J') => {
                let up = key.code == KeyCode::Char('K');
                let at = *sel;
                if self.session.move_attachment(at, up)
                    && let Mode::Compose { sel } = &mut self.mode
                {
                    *sel = if up { at - 1 } else { at + 1 };
                }
            }
            KeyCode::Char('w') => {
                let ask = self.session.ask_write_fcc();
                self.open_ask(ask);
            }
            KeyCode::Char('i') => {
                if let Some(command) = self.session.ispell_command() {
                    self.pending_shell = Some(command);
                }
            }
            KeyCode::Char('V') => self.view_compose_entry_with(View::Mailcap),
            KeyCode::Char('v') if key.modifiers.contains(KeyModifiers::ALT) => {
                self.view_compose_entry_with(View::Text)
            }
            KeyCode::Enter => self.view_compose_entry(),
            KeyCode::Char('D') => {
                let sel = *sel;
                self.session.detach(sel);
                // A row may have gone: keep the cursor on the table.
                let len = self.compose_entries().len();
                if let Mode::Compose { sel } = &mut self.mode {
                    *sel = (*sel).min(len.saturating_sub(1));
                }
            }
            KeyCode::Char('p') => {
                let ask = self.session.ask_security();
                self.open_ask(ask);
            }
            // Markdown compose, for this draft (rmut's own).
            KeyCode::Char('M') => self.session.toggle_draft_markdown(),
            KeyCode::Char('P') => {
                self.mode = Mode::Index;
                if let Some(draft) = self.session.take_draft() {
                    self.session.postpone_draft(draft);
                }
            }
            KeyCode::Char('q') => {
                // The menu stays on screen while mutt's "Postpone this
                // message?" is asked; the index once the draft goes.
                let ask = self.session.ask_postpone();
                self.open_ask(ask);
                self.leave_compose_without_draft();
            }
            _ => {}
        }
    }

    /// Enter in the compose menu: show the selected entry: the
    /// draft body, the forwarded original, or an attached file (text
    /// directly, other types through their `[filters]` command).
    pub(super) fn view_compose_entry(&mut self) {
        self.view_compose_entry_with(View::Filter);
    }

    /// mutt's view-mailcap (V) and view-text (Esc v) on a compose-menu
    /// file: the mailcap viewer for its type on the real terminal, or
    /// its bytes as text whatever the type.
    pub(super) fn view_compose_entry_with(&mut self, how: View) {
        let Mode::Compose { sel } = self.mode else {
            return;
        };
        if how != View::Filter {
            let Some(k) = self.session.attach_index(sel) else {
                return;
            };
            let Some(a) = self.session.attachments().into_iter().nth(k) else {
                return;
            };
            let mimetype = a
                .mime
                .clone()
                .unwrap_or_else(|| compose::content_type(&a.path).to_string());
            let name = a.path.display().to_string();
            match how {
                View::Text => match std::fs::read(&a.path) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        let mut lines = vec![name, String::new()];
                        lines.extend(text.lines().map(String::from));
                        self.mode = Mode::Help { lines, scroll: 0 };
                    }
                    Err(err) => self.error(format!("cannot read {name}: {err}")),
                },
                _ => {
                    let entries = rmut_core::mailcap::load();
                    match rmut_core::mailcap::viewer_for(&entries, &mimetype) {
                        Some(viewer) => {
                            let quoted = format!("'{}'", name.replace('\'', "'\\''"));
                            let command = viewer.command.replace("%s", &quoted);
                            if viewer.copious {
                                match run_file_filter(&command, &a.path) {
                                    Ok(text) => {
                                        let mut lines = vec![name, String::new()];
                                        lines.extend(text.lines().map(String::from));
                                        self.mode = Mode::Help { lines, scroll: 0 };
                                    }
                                    Err(err) => self.error(format!("viewer failed: {err:#}")),
                                }
                            } else {
                                self.pending_shell = Some(command);
                            }
                        }
                        None => self.error(format!("no mailcap entry for {mimetype}")),
                    }
                }
            }
            return;
        }
        let Some(c) = self.session.draft() else {
            return;
        };
        let has_orig = c.attach.is_some();
        let (title, text) = if sel == 0 {
            // The body is the file as edited, minus a header block
            // when edit_headers keeps one in the file.
            let content = std::fs::read_to_string(&c.path).unwrap_or_default();
            let body = match &c.hidden_head {
                Some(_) => content,
                None => match content.split_once("\n\n") {
                    Some((_, b)) => b.to_string(),
                    None => content,
                },
            };
            ("Message body".to_string(), body)
        } else if has_orig && sel == 1 {
            let path = c.attach.clone().unwrap_or_default();
            (
                "Forwarded original".to_string(),
                message::body_text(&path).unwrap_or_default(),
            )
        } else {
            let k = sel - 1 - usize::from(has_orig);
            let full = draft_full(c).unwrap_or_default();
            let Some(a) = compose::extract_attachments(&full).1.into_iter().nth(k) else {
                return;
            };
            let mimetype = a
                .mime
                .clone()
                .unwrap_or_else(|| compose::content_type(&a.path).to_string());
            let mimetype = mimetype.as_str();
            let name = a.path.display().to_string();
            match self.session.display.filters.get(mimetype).cloned() {
                Some(command) => match run_file_filter(&command, &a.path) {
                    Ok(text) => (name, text),
                    Err(err) => {
                        self.error(format!("filter failed: {err:#}"));
                        return;
                    }
                },
                None if mimetype.starts_with("text/") => match std::fs::read_to_string(&a.path) {
                    Ok(text) => (name, text),
                    Err(err) => {
                        self.error(format!("cannot read {name}: {err}"));
                        return;
                    }
                },
                None => {
                    self.note(format!("no [filters] entry for {mimetype}"));
                    return;
                }
            }
        };
        let mut lines = vec![title, String::new()];
        lines.extend(text.lines().map(String::from));
        self.mode = Mode::Help { lines, scroll: 0 };
    }

    /// mutt has no undo; rmut's walks back the last step. A message
    /// still inside its $undo_send window is the most recent thing
    /// done, so it is what undo takes back first.
    pub(super) fn undo_last(&mut self) {
        // A message still inside its $undo_send window is the most
        // recent thing done, so it is what undo takes back first.
        if self.session.cancel_send() {
            self.run_requests_quietly();
            return;
        }
        self.session.undo_last();
    }

    /// Recall a postponed draft: straight into the editor when there
    /// is one, a picker when there are several.
    pub(super) fn recall_postponed(&mut self) {
        let files = self
            .session
            .postponed_dir()
            .and_then(|dir| maildir::scan(&dir).ok())
            .unwrap_or_default();
        let mut files = files;
        if files.is_empty() {
            self.error("no postponed messages");
            return;
        }
        if files.len() == 1 {
            let file = files.remove(0);
            self.pending_editor = self.session.recall_file(file.path);
            return;
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.path.metadata().and_then(|m| m.modified()).ok()));
        let drafts = files
            .into_iter()
            .map(|f| {
                let label = match message::envelope(f.clone()) {
                    Ok(env) => format!("{}  {}", message::format_index_date(env.date), env.subject),
                    Err(_) => f.path.display().to_string(),
                };
                (f.path, label)
            })
            .collect();
        self.mode = Mode::Postponed { drafts, sel: 0 };
    }

    pub(super) fn handle_postponed_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if let Mode::Postponed { drafts, sel } = &mut self.mode {
                    *sel = (*sel + 1).min(drafts.len().saturating_sub(1));
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Mode::Postponed { sel, .. } = &mut self.mode {
                    *sel = sel.saturating_sub(1);
                }
            }
            KeyCode::Char('q') | KeyCode::Esc => self.mode = Mode::Index,
            KeyCode::Enter => {
                let path = match &self.mode {
                    Mode::Postponed { drafts, sel } => drafts.get(*sel).map(|d| d.0.clone()),
                    _ => None,
                };
                if let Some(path) = path {
                    self.mode = Mode::Index;
                    self.pending_editor = self.session.recall_file(path);
                }
            }
            _ => {}
        }
    }

    // ---- shared helpers ----
}
