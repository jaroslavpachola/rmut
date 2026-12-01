//! mutt's attachment menu (v): viewing a part in the pager, through
//! mailcap or as text, and piping, printing or saving it.

use super::*;

impl Gui {
    pub(super) fn handle_attach_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => {
                if let Mode::Attach { parts, sel, .. } = &mut self.mode {
                    *sel = (*sel + 1).min(parts.len().saturating_sub(1));
                }
            }
            KeyCode::Char('k') | KeyCode::Up => {
                if let Mode::Attach { sel, .. } = &mut self.mode {
                    *sel = sel.saturating_sub(1);
                }
            }
            KeyCode::Char('q') | KeyCode::Char('i') | KeyCode::Esc => {
                let back = match &mut self.mode {
                    Mode::Attach { back, .. } => back.take(),
                    _ => None,
                };
                // Marked parts are deleted on the way out, if the
                // question says so; the pager would show the message
                // as it was, so the index takes over then.
                let ask = self.session.ask_delete_parts();
                self.mode = match back {
                    Some(pager) if ask.is_none() => Mode::Pager(pager),
                    _ => Mode::Index,
                };
                self.open_ask(ask);
            }
            // mutt's delete-entry / undelete-entry.
            KeyCode::Char('d') | KeyCode::Char('u') => {
                if let Mode::Attach {
                    msg_path,
                    parts,
                    sel,
                    ..
                } = &self.mode
                {
                    let (path, at, last) = (msg_path.clone(), *sel, parts.len());
                    let on = key.code == KeyCode::Char('d');
                    if self.session.mark_part(&path, at, on)
                        && let Mode::Attach { sel, .. } = &mut self.mode
                    {
                        *sel = (at + 1).min(last.saturating_sub(1));
                    }
                }
            }
            KeyCode::Enter => self.view_part(),
            KeyCode::Char('m') => self.view_part_mailcap(),
            KeyCode::Char('T') => self.view_part_text(),
            KeyCode::Char('R') => self.view_part_rendered(),
            // mutt's forward-message on the part under the cursor.
            KeyCode::Char('f') => {
                if let Mode::Attach { sel, .. } = &self.mode {
                    let ask = self.session.start_forward_part(*sel);
                    self.open_ask(ask);
                }
            }
            KeyCode::Char('y') => {
                if let Mode::Attach {
                    msg_path,
                    parts,
                    sel,
                    ..
                } = &self.mode
                {
                    let (path, at, part) = (msg_path.clone(), *sel, parts[*sel].clone());
                    let copied = rmut_front::copy::part(&mut self.session, &path, at, &part);
                    self.copy_or_say(copied);
                }
            }
            KeyCode::Char('|') => {
                self.prompt = Some(Prompt::Line {
                    label: "Pipe part to command: ".into(),
                    edit: LineEdit::new(String::new()),
                    kind: LineKind::PipePart,
                });
            }
            KeyCode::Char('p') => {
                self.prompt = Some(Prompt::Key {
                    label: "Print part? (y/n): ".into(),
                    kind: KeyKind::PrintPart,
                });
            }
            KeyCode::Char('s') => {
                if let Mode::Attach { parts, sel, .. } = &self.mode {
                    let default = parts[*sel]
                        .filename
                        .clone()
                        .unwrap_or_else(|| format!("part-{}.bin", *sel + 1));
                    self.prompt = Some(Prompt::Line {
                        label: "Save to file: ".into(),
                        edit: LineEdit::new(default),
                        kind: LineKind::SavePart,
                    });
                }
            }
            _ => {}
        }
    }

    pub fn open_attachments(&mut self) {
        let Some(&i) = self.session.visible.get(self.session.sel) else {
            return;
        };
        let msg_path = self.session.msgs[i].env.file.path.clone();
        match self.session.parts(&msg_path) {
            Ok(parts) if !parts.is_empty() => {
                let back = match std::mem::replace(&mut self.mode, Mode::Index) {
                    Mode::Pager(pager) => Some(pager),
                    _ => None,
                };
                self.mode = Mode::Attach {
                    msg_path,
                    parts,
                    sel: 0,
                    back,
                };
            }
            Ok(_) => self.error("message has no parts"),
            Err(err) => self.error(format!("cannot list parts: {err:#}")),
        }
    }

    /// Enter on the attachment menu: text and filtered parts in a
    /// pager, images decoded in a view of their own, the rest said.
    pub(super) fn view_part(&mut self) {
        let (msg_path, index, is_text, mimetype) = match &self.mode {
            Mode::Attach {
                msg_path,
                parts,
                sel,
                ..
            } => {
                let part = &parts[*sel];
                (msg_path.clone(), *sel, part.is_text, part.mimetype.clone())
            }
            _ => return,
        };
        if mimetype.starts_with("image/") {
            match self.session.part_bytes(&msg_path, index) {
                Ok(bytes) => {
                    let uri = format!("bytes://{}#{index}", msg_path.display());
                    let back = std::mem::replace(&mut self.mode, Mode::Index);
                    self.mode = Mode::Image {
                        uri,
                        bytes: bytes.into(),
                        back: Box::new(back),
                    };
                }
                Err(err) => self.error(format!("cannot decode part: {err:#}")),
            }
            return;
        }
        // An auto_view filter overrides even a text part (mutt's
        // "we can display any text, overridable by auto_view").
        let filter = self.session.display.filters.get(&mimetype).cloned();
        let body = if let Some(command) = filter {
            self.session
                .filter_part(&msg_path, index, &command)
                .map_err(|err| format!("filter failed: {err:#}"))
        } else if is_text {
            // The part as the message pager would show it: html
            // through the built-in renderer unless raw is asked for
            // (T always shows the source).
            self.session
                .part_text(&msg_path, index)
                .map(|text| {
                    if mimetype == "text/html" && self.session.display.html_to_text {
                        rmut_core::html::to_text(&text)
                    } else {
                        text
                    }
                })
                .map_err(|err| format!("cannot decode part: {err:#}"))
        } else {
            // mutt's view-attach on a type that needs mailcap goes
            // through it; with no entry, mutt says so and shows the
            // bytes as text.
            let entries = rmut_core::mailcap::load();
            if rmut_core::mailcap::viewer_for(&entries, &mimetype).is_some() {
                self.view_part_mailcap();
            } else {
                self.error("no matching mailcap entry found, viewing as text");
                self.view_part_text();
            }
            return;
        };
        match body {
            Ok(body) => self.part_pager(mimetype, body),
            Err(err) => self.error(err),
        }
    }

    /// A decoded part (or a viewer's text over it) in a pager that
    /// knows its way back to the attachment menu.
    pub(super) fn part_pager(&mut self, mimetype: String, body: String) {
        let headers = vec![("Content-Type".to_string(), mimetype)];
        let menu = std::mem::replace(&mut self.mode, Mode::Index);
        self.mode = Mode::Pager(Pager {
            view: rmut_core::message::MessageView {
                brief: headers.clone(),
                all: headers,
                body,
            },
            scroll: 0,
            full_headers: false,
            hide_quoted: false,
            back: Some(Box::new(menu)),
            rows: Default::default(),
            page_selected: None,
            menu: None,
        });
    }

    /// mutt's view-mailcap (m): the part decoded to a temp file, its
    /// mailcap viewer over it - a copiousoutput viewer's text in a
    /// part pager, an interactive one in the terminal; the temp file
    /// goes when the view ends.
    pub(super) fn view_part_mailcap(&mut self) {
        let (msg_path, index, mimetype, filename) = match &self.mode {
            Mode::Attach {
                msg_path,
                parts,
                sel,
                ..
            } => {
                let part = &parts[*sel];
                (
                    msg_path.clone(),
                    *sel,
                    part.mimetype.clone(),
                    part.filename.clone(),
                )
            }
            _ => return,
        };
        let entries = rmut_core::mailcap::load();
        let Some(viewer) = rmut_core::mailcap::viewer_for(&entries, &mimetype) else {
            self.error(format!("no mailcap entry for {mimetype}"));
            return;
        };
        let bytes = match self.session.part_bytes(&msg_path, index) {
            Ok(bytes) => bytes,
            Err(err) => {
                self.error(format!("cannot decode part: {err:#}"));
                return;
            }
        };
        // %s wants a file: the part's own name (basename only, like
        // mutt's sanitizer) in a directory of ours, shaped by the
        // entry's nametemplate - a browser handed an extensionless
        // file sniffs it as text and shows source.
        let name = filename
            .as_deref()
            .and_then(|n| std::path::Path::new(n).file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("part-{}", index + 1));
        let name = rmut_core::mailcap::apply_nametemplate(viewer.nametemplate.as_deref(), &name);
        let temp = match rmut_core::scratch::write_named("view", &name, &bytes) {
            Ok(temp) => temp,
            Err(err) => {
                self.error(format!("cannot write the part: {err:#}"));
                return;
            }
        };
        let quoted = format!("'{}'", temp.display().to_string().replace('\'', "'\\''"));
        let command = viewer.command.replace("%s", &quoted);
        if viewer.copious {
            let shown = run_file_filter(&command, &temp);
            rmut_core::scratch::discard(&temp);
            match shown {
                Ok(text) => self.part_pager(mimetype, text),
                Err(err) => self.error(format!("viewer failed: {err:#}")),
            }
        } else {
            self.spawn_viewer(&command, viewer.needsterminal, Some(temp));
        }
    }

    /// The internal html renderer, asked for by name (R): the
    /// decoded bytes through html::to_text whatever the type claims
    /// and whatever filters or [pager] html say - the way to compare
    /// it against an auto_view filter, or to read a part whose
    /// Content-Type lies. Not mutt's; added on request.
    pub(super) fn view_part_rendered(&mut self) {
        let (msg_path, index, mimetype) = match &self.mode {
            Mode::Attach {
                msg_path,
                parts,
                sel,
                ..
            } => (msg_path.clone(), *sel, parts[*sel].mimetype.clone()),
            _ => return,
        };
        match self.session.part_bytes(&msg_path, index) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                self.part_pager(mimetype, rmut_core::html::to_text(&text));
            }
            Err(err) => self.error(format!("cannot decode part: {err:#}")),
        }
    }

    /// mutt's view-text (T): the decoded bytes as text, whatever the
    /// type claims.
    pub(super) fn view_part_text(&mut self) {
        let (msg_path, index, mimetype) = match &self.mode {
            Mode::Attach {
                msg_path,
                parts,
                sel,
                ..
            } => (msg_path.clone(), *sel, parts[*sel].mimetype.clone()),
            _ => return,
        };
        match self.session.part_bytes(&msg_path, index) {
            Ok(bytes) => self.part_pager(mimetype, String::from_utf8_lossy(&bytes).into_owned()),
            Err(err) => self.error(format!("cannot decode part: {err:#}")),
        }
    }

    /// The selected attachment's decoded bytes, from the menu state.
    pub(super) fn selected_part_bytes(&mut self) -> Option<Vec<u8>> {
        let (msg_path, index) = match &self.mode {
            Mode::Attach { msg_path, sel, .. } => (msg_path.clone(), *sel),
            _ => return None,
        };
        match self.session.part_bytes(&msg_path, index) {
            Ok(bytes) => Some(bytes),
            Err(err) => {
                self.error(format!("cannot decode part: {err:#}"));
                None
            }
        }
    }

    pub(super) fn save_part(&mut self, input: &str) {
        let (msg_path, index) = match &self.mode {
            Mode::Attach { msg_path, sel, .. } => (msg_path.clone(), *sel),
            _ => return,
        };
        if input.is_empty() {
            self.error("no filename given");
            return;
        }
        let target = rmut_session::expand_tilde(input);
        // Never over something already there: create_new refuses any
        // name that exists, a link included (exists() is false for a
        // dangling one, and a plain write would follow it).
        let result = self.session.part_bytes(&msg_path, index).and_then(|bytes| {
            use std::io::Write as _;
            let mut file = match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
            {
                Ok(file) => file,
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    anyhow::bail!("{} exists, not overwriting", target.display())
                }
                Err(err) => return Err(err.into()),
            };
            file.write_all(&bytes)?;
            Ok(bytes.len())
        });
        match result {
            Ok(n) => self.note(format!("saved {n} bytes to {}", target.display())),
            Err(err) => self.error(format!("save failed: {err:#}")),
        }
    }

    // ---- the terminal, and everything that runs in it ----

    pub(super) fn pipe_part(&mut self, command: &str) {
        if command.is_empty() {
            self.error("no command given");
            return;
        }
        let Some(bytes) = self.selected_part_bytes() else {
            return;
        };
        match rmut_session::pipe_to(command, &bytes) {
            Ok(()) => self.note(format!("piped to {command}")),
            Err(err) => self.error(format!("pipe failed: {err:#}")),
        }
    }

    /// p on the attachment menu: the decoded part to print_command.
    pub(super) fn print_part(&mut self) {
        let Some(bytes) = self.selected_part_bytes() else {
            return;
        };
        let command = self
            .session
            .config
            .mail
            .print
            .clone()
            .unwrap_or_else(|| "lpr".into());
        match rmut_session::pipe_to(&command, &bytes) {
            Ok(()) => self.note(format!("printed via {command}")),
            Err(err) => self.error(format!("print failed: {err:#}")),
        }
    }
}
