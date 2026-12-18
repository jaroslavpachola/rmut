//! mutt's attachment menu (v): viewing a part in the pager, through
//! mailcap or as text, and piping, printing or saving it.

use super::*;

/// The name egui keeps a part's decoded bytes under. Not `#<index>`:
/// egui_extras reads a trailing `#<number>` as an animated image's
/// frame and looks the bytes up without it, so such a part never
/// loaded and the window drew its error mark instead of the picture.
pub(crate) fn part_uri(msg_path: &std::path::Path, index: usize) -> String {
    format!("bytes://{}#part{index}", msg_path.display())
}

impl Gui {
    pub(super) fn handle_attach_key(&mut self, key: KeyEvent) {
        let Mode::Attach {
            msg_path,
            parts,
            sel,
            ..
        } = &mut self.mode
        else {
            return;
        };
        let msg_path = msg_path.clone();
        match rmut_front::attach::on_key(&mut self.session, &msg_path, parts, sel, key.code) {
            rmut_front::attach::OnKey::Stay => {}
            rmut_front::attach::OnKey::Close => {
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
            rmut_front::attach::OnKey::View => self.view_part(),
            rmut_front::attach::OnKey::Mailcap => self.view_part_mailcap(),
            rmut_front::attach::OnKey::Text => self.view_part_text(),
            rmut_front::attach::OnKey::Rendered => self.view_part_rendered(),
            rmut_front::attach::OnKey::Ask(ask) => self.open_ask(ask),
            rmut_front::attach::OnKey::Copy(copied) => self.copy_or_say(copied),
            rmut_front::attach::OnKey::Prompt(prompt) => self.prompt = Some(prompt),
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
                    let uri = part_uri(&msg_path, index);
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
        // An attached message shows as a message (mutt_needs_mailcap
        // says no for TYPEMESSAGE): its header fields over its body,
        // decrypted when it was encrypted.
        if mimetype == "message/rfc822" && filter.is_none() {
            match self.session.part_message(&msg_path, index) {
                Ok(view) => self.part_pager_view(view),
                Err(err) => self.error(format!("cannot show the message: {err:#}")),
            }
            return;
        }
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
            let entries = self.session.mailcap();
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
        self.part_pager_view(rmut_core::message::MessageView {
            brief: headers.clone(),
            all: headers,
            body,
        });
    }

    /// `part_pager` over a view with header fields of its own: an
    /// attached message's.
    pub(super) fn part_pager_view(&mut self, view: rmut_core::message::MessageView) {
        let menu = std::mem::replace(&mut self.mode, Mode::Index);
        self.mode = Mode::Pager(Pager {
            view,
            scroll: 0,
            full_headers: false,
            hide_quoted: false,
            back: Some(Box::new(menu)),
            rows: Default::default(),
            page_selected: None,
            picked: Default::default(),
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
        let entries = self.session.mailcap();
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
        let quoted = rmut_core::shell_quote(&temp.display().to_string());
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

    pub(super) fn save_part(&mut self, input: &str) {
        let Mode::Attach { msg_path, sel, .. } = &self.mode else {
            return;
        };
        let (path, at) = (msg_path.clone(), *sel);
        let saved = rmut_front::attach::save(&mut self.session, &path, at, input);
        self.note_or_error(saved);
    }

    /// A note for what worked, an error for what did not.
    fn note_or_error(&mut self, said: Result<String, String>) {
        match said {
            Ok(note) => self.note(note),
            Err(err) => self.error(err),
        }
    }

    // ---- the terminal, and everything that runs in it ----

    pub(super) fn pipe_part(&mut self, command: &str) {
        let Mode::Attach { msg_path, sel, .. } = &self.mode else {
            return;
        };
        let (path, at) = (msg_path.clone(), *sel);
        let piped = rmut_front::attach::pipe(&mut self.session, &path, at, command);
        self.note_or_error(piped);
    }

    /// p on the attachment menu: the decoded part to print_command.
    pub(super) fn print_part(&mut self) {
        let Mode::Attach { msg_path, sel, .. } = &self.mode else {
            return;
        };
        let (path, at) = (msg_path.clone(), *sel);
        let printed = rmut_front::attach::print(&mut self.session, &path, at);
        self.note_or_error(printed);
    }
}
