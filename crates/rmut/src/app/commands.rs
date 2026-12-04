//! The `:` line and what it runs: set, bind, push, exec, mailto, the
//! startup commands, and macro replay.

use super::*;

impl App {
    /// mutt's enter-command: `:` takes one config line for this
    /// session (the config file itself is never rewritten).
    pub(super) fn open_command_prompt(&mut self) {
        self.prompt = Some(Prompt::line(":", String::new(), LineKind::EnterCommand));
    }

    /// Run one `:` line: apply every command it holds, then recompile
    /// whatever the change touched so it shows without a restart. The
    /// first failing command reports and stops the line, like mutt.
    pub(super) fn run_command_line(&mut self, line: &str) {
        // The sidebar's runtime toggle is the front end's, so only a
        // config change moves it, not a recompile.
        let sidebar_before = self.session.config.sidebar.visible;
        let run = self.session.run_command_line(line);
        let mut reports = run.reports;
        reports.extend(run.warnings);
        reports.extend(self.run_requests());
        if self.session.config.sidebar.visible != sidebar_before {
            self.sidebar_visible = self.session.config.sidebar.visible;
            // Its entries are only kept while it shows.
            self.refresh_sidebar();
        }
        if !reports.is_empty() {
            self.note(reports.join("; "));
        }
    }

    // ---- hooks (folder-hook, message-hook, reply-hook, fcc-hook) ----

    /// Rebuild what the front end derives from the config: the
    /// theme, the key tables and the colour rules. The session
    /// recompiles its own half and says so with a request.
    pub(super) fn recompile_ui(&mut self) -> Vec<String> {
        let (derived, warnings) = Derived::from_config(&self.session.config);
        self.theme = derived.theme;
        self.keymap = derived.keymap;
        self.index_rules = derived.index_rules;
        self.body_rules = derived.body_rules;
        warnings
    }

    /// `push SEQUENCE`: keys into the input queue, the same path a
    /// macro takes.
    pub(super) fn push_command(&mut self, seq: &str) -> Result<Option<String>, String> {
        let keys = parse_sequence(seq).ok_or_else(|| format!("bad key sequence {seq:?}"))?;
        self.replay(keys);
        Ok(None)
    }

    /// `exec FUNCTION`: run one action straight away, in whichever
    /// menu is on screen.
    pub(super) fn exec_command(&mut self, function: &str) -> Result<Option<String>, String> {
        let rmut_front::ViewSize {
            rows: page,
            cols: width,
        } = self.view_size;
        match self.mode {
            Mode::Pager(_) => {
                let name = resolve_function(command::Menu::Pager, function)
                    .ok_or_else(|| format!("no such pager function {function:?}"))?;
                let action = PagerAction::from_name(&name)
                    .ok_or_else(|| format!("no such pager function {function:?}"))?;
                self.run_pager_action(action, self.pager_wrap(width), page);
            }
            _ => {
                let name = resolve_function(command::Menu::Index, function)
                    .ok_or_else(|| format!("no such index function {function:?}"))?;
                let action = Function::from_name(&name)
                    .ok_or_else(|| format!("no such index function {function:?}"))?;
                self.run_index_action(action, false, page);
            }
        }
        Ok(None)
    }

    /// `rmut mailto:...`: a new draft with To/Cc/Bcc/Subject/body
    /// already filled in, straight into the editor, skipping the
    /// prompts the `m` key would ask.
    pub fn start_mailto(&mut self, m: &rmut_core::mailto::Mailto) {
        let from = self.session.compose_from(None, &m.to);
        let text = compose::draft_text(
            &compose::DraftHeaders {
                from,
                to: m.to.clone(),
                cc: m.cc.clone(),
                subject: m.subject.clone(),
                in_reply_to: None,
                references: None,
            },
            &m.body,
        );
        // DraftHeaders has no Bcc slot; it goes ahead of the blank
        // line, where the send path strips it off the wire copy.
        let text = match m.bcc.as_deref().filter(|b| !b.trim().is_empty()) {
            Some(bcc) => match text.split_once("\n\n") {
                Some((head, body)) => format!("{head}\nBcc: {bcc}\n\n{body}"),
                None => text,
            },
            None => text,
        };
        match self.session.stage_draft(&text) {
            Ok((path, hidden_head)) => {
                self.pending_editor = Some(Compose {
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

    /// `rmut -p`: straight into the postponed picker.
    pub fn open_postponed(&mut self) {
        self.recall_postponed();
    }

    /// `rmut -y`: straight into the mailbox list.
    pub fn open_folders(&mut self) {
        self.open_folder_browser();
    }

    /// `rmut -e COMMAND`: one `:` line applied before the first draw.
    pub fn run_startup_command(&mut self, line: &str) {
        self.run_command_line(line);
    }

    /// Queue a macro's keys in front of whatever is already queued (a
    /// macro fired mid-replay expands in place, like mutt's input
    /// stack). The cap breaks self-referencing macros.
    pub(super) fn replay(&mut self, seq: Vec<KeyEvent>) {
        if !rmut_front::key::push_front(&mut self.pending_keys, seq) {
            self.error("macro expansion too deep, stopped");
        }
    }
}
