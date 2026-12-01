//! Drafts on screen: starting one, the compose menu, postponed
//! messages, mailto:, resending, and attaching files (the portal
//! chooser and dropped files).

use super::*;

impl Gui {
    /// mutt asks before a new message when there are postponed
    /// drafts, since recalling one is a menu rather than an answer.
    pub(super) fn start_compose(&mut self, kind: ComposeKind) {
        if kind == ComposeKind::New && self.session.has_postponed() {
            match self
                .session
                .config
                .mail
                .recall
                .as_deref()
                .unwrap_or("ask-yes")
                .trim()
                .to_lowercase()
                .as_str()
            {
                "no" => {}
                "yes" => {
                    self.recall_postponed();
                    return;
                }
                _ => {
                    self.prompt = Some(Prompt::Key {
                        label: "(n)ew message or (r)ecall postponed? ".into(),
                        kind: KeyKind::Recall,
                    });
                    return;
                }
            }
        }
        let ask = self.session.start_compose(kind);
        self.open_ask(ask);
    }

    /// One of the draft's headers, edited from the compose menu.
    pub(super) fn ask_header(&mut self, name: &str) {
        let ask = self.session.ask_header(name);
        self.open_ask(ask);
    }

    /// mutt's compose menu: entered after the editor, and again after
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
        let get = |n: &str| header_value(&head, n).unwrap_or_default();
        let from = match header_value(&head, "From") {
            Some(f) => f,
            None => self
                .session
                .current_identity(&[])
                .from_line()
                .unwrap_or_else(|| default_from(&rmut_core::maildir::hostname())),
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
        for a in rmut_core::compose::extract_attachments(&text).1 {
            let size = match std::fs::metadata(&a.path) {
                Ok(m) => rmut_front::pager::humanize_size(m.len()),
                Err(_) => "missing!".into(),
            };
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
                    .unwrap_or_else(|| rmut_core::compose::content_type(&a.path)),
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
        let ctrl = key.modifiers.contains(rmut_front::KeyModifiers::CONTROL);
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
                    self.start_editor(c);
                }
            }
            KeyCode::Char('t') if ctrl => {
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
            KeyCode::Char('d') if ctrl => {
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
            KeyCode::Char('o') if ctrl => {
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
                    self.start_shell(&command);
                }
            }
            KeyCode::Char('V') => self.view_compose_entry_with(View::Mailcap),
            KeyCode::Char('v') if key.modifiers.contains(rmut_front::KeyModifiers::ALT) => {
                self.view_compose_entry_with(View::Text)
            }
            KeyCode::Enter => self.view_compose_entry(),
            KeyCode::Char('D') => {
                let sel = *sel;
                self.session.detach(sel);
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

    /// Enter in the compose menu: the selected entry as text - the
    /// draft body, the forwarded original, or an attached file
    /// (text directly, other types through their [filters] command).
    pub(super) fn view_compose_entry(&mut self) {
        self.view_compose_entry_with(View::Filter);
    }

    /// mutt's view-mailcap (V) and view-text (Esc v) on a compose-menu
    /// file: a copiousoutput viewer's text in the window, an
    /// interactive viewer in the terminal (like `!`), or the bytes as
    /// text whatever the type.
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
                .unwrap_or_else(|| rmut_core::compose::content_type(&a.path).to_string());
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
                                self.spawn_viewer(&command, viewer.needsterminal, None);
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
                rmut_core::message::body_text(&path).unwrap_or_default(),
            )
        } else {
            let k = sel - 1 - usize::from(has_orig);
            let full = draft_full(c).unwrap_or_default();
            let Some(a) = rmut_core::compose::extract_attachments(&full)
                .1
                .into_iter()
                .nth(k)
            else {
                return;
            };
            let mimetype = a
                .mime
                .clone()
                .unwrap_or_else(|| rmut_core::compose::content_type(&a.path).to_string());
            let name = a.path.display().to_string();
            match self.session.display.filters.get(mimetype.as_str()).cloned() {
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

    /// Recall a postponed draft: straight into the editor when there
    /// is one, a picker when there are several.
    pub(super) fn recall_postponed(&mut self) {
        let mut files = self
            .session
            .postponed_dir()
            .and_then(|dir| rmut_core::maildir::scan(&dir).ok())
            .unwrap_or_default();
        if files.is_empty() {
            self.error("no postponed messages");
            return;
        }
        if files.len() == 1 {
            let file = files.remove(0);
            if let Some(compose) = self.session.recall_file(file.path) {
                self.start_editor(compose);
            }
            return;
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.path.metadata().and_then(|m| m.modified()).ok()));
        let drafts = files
            .into_iter()
            .map(|f| {
                let label = match rmut_core::message::envelope(f.clone()) {
                    Ok(env) => format!(
                        "{}  {}",
                        rmut_core::message::format_index_date(env.date),
                        env.subject
                    ),
                    Err(_) => f.path.display().to_string(),
                };
                (f.path, label)
            })
            .collect();
        self.mode = Mode::Postponed { drafts, sel: 0 };
    }

    /// `-p`: straight into the postponed picker.
    pub fn open_postponed(&mut self) {
        self.recall_postponed();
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
                    if let Some(compose) = self.session.recall_file(path) {
                        self.start_editor(compose);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn start_mailto(&mut self, m: &rmut_core::mailto::Mailto) {
        let from = self.session.compose_from(None, &m.to);
        let text = rmut_core::compose::draft_text(
            &rmut_core::compose::DraftHeaders {
                from,
                to: m.to.clone(),
                cc: m.cc.clone(),
                subject: m.subject.clone(),
                in_reply_to: None,
                references: None,
            },
            &m.body,
        );
        let text = match m.bcc.as_deref().filter(|b| !b.trim().is_empty()) {
            Some(bcc) => match text.split_once("\n\n") {
                Some((head, body)) => format!("{head}\nBcc: {bcc}\n\n{body}"),
                None => text,
            },
            None => text,
        };
        match self.session.stage_draft(&text) {
            Ok((path, hidden_head)) => {
                self.start_editor(Compose {
                    path,
                    recall_source: None,
                    security: self.session.default_security(),
                    attach: None,
                    hidden_head,
                    fcc: None,
                    opportunistic: false,
                });
            }
            Err(err) => self.error(format!("cannot write draft: {err:#}")),
        }
    }

    /// Open a copy of the message as a new draft (mutt's resend).
    pub(super) fn resend_current(&mut self) {
        if self.session.full_message_bytes().is_none() {
            return;
        }
        let Some(base) = self.session.compose_base() else {
            self.error("no message selected");
            return;
        };
        let body = self.session.body_text(&base.path).unwrap_or_default();
        let text = rmut_core::compose::draft_text(
            &rmut_core::compose::DraftHeaders {
                from: self.session.compose_from(None, &base.orig_to),
                to: base.orig_to.clone(),
                cc: (!base.orig_cc.trim().is_empty()).then(|| base.orig_cc.clone()),
                subject: base.subject.clone(),
                in_reply_to: None,
                references: None,
            },
            &body,
        );
        match self.session.stage_draft(&text) {
            Ok((path, hidden_head)) => {
                self.start_editor(Compose {
                    path,
                    recall_source: None,
                    security: self.session.default_security(),
                    attach: None,
                    hidden_head,
                    fcc: None,
                    opportunistic: false,
                });
            }
            Err(err) => self.error(format!("cannot write draft: {err:#}")),
        }
    }

    /// Attach these files to the draft, each as the attach prompt
    /// would have taken it typed.
    pub fn attach_paths(&mut self, paths: &[std::path::PathBuf]) {
        for path in paths {
            let typed = files::tilde(path);
            self.history.push("file", &typed);
            self.answer_ask(AskKind::AttachFile, Answer::Line(&typed));
        }
        if paths.len() > 1 {
            self.note(format!("attached {} files", paths.len()));
        }
    }

    /// The compose menu with its draft gone (postponed, discarded)
    /// gives way to the index.
    pub(super) fn leave_compose_without_draft(&mut self) {
        if matches!(self.mode, Mode::Compose { .. }) && self.session.draft().is_none() {
            self.mode = Mode::Index;
        }
    }

    /// Files dropped on the window: on the compose menu they are
    /// attached, as many as were dropped; anywhere else there is no
    /// draft to take them.
    pub fn drop_files(&mut self, paths: Vec<std::path::PathBuf>) {
        if !matches!(self.mode, Mode::Compose { .. }) || self.session.draft().is_none() {
            self.error("drop files on the compose menu to attach them");
            return;
        }
        let (files, dirs): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_file());
        self.attach_paths(&files);
        if !dirs.is_empty() {
            self.error("Can't attach a directory!");
        }
    }

    /// The desktop's file chooser (the XDG portal), from the compose
    /// menu: what is chosen is attached when the dialog closes, the
    /// window drawing on meanwhile.
    pub fn choose_files(&mut self) {
        if !matches!(self.mode, Mode::Compose { .. }) || self.session.draft().is_none() {
            self.error("files are chosen to attach from the compose menu");
            return;
        }
        if self.chooser.is_some() {
            self.note("the file chooser is open already");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::chooser::pick_files("Attach files"));
            if let Some(ctx) = ctx {
                ctx.request_repaint();
            }
        });
        self.chooser = Some(rx);
    }

    /// The chooser's answer, once it has one.
    pub(super) fn poll_chooser(&mut self) {
        let Some(rx) = &self.chooser else {
            return;
        };
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the file chooser went away".into())
            }
        };
        self.chooser = None;
        match answer {
            Ok(crate::chooser::Chosen::Files(paths)) if self.session.draft().is_some() => {
                self.attach_paths(&paths)
            }
            Ok(crate::chooser::Chosen::Files(_)) => {
                self.error("the draft was gone by the time the files were chosen")
            }
            Ok(crate::chooser::Chosen::Cancelled) => {}
            Err(err) => self.error(err),
        }
    }
}
