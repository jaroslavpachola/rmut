//! The pager: its keys, the actions they run, and search within a
//! message.

use super::*;

impl App {
    /// Is the pager showing a single attachment part (not a message)?
    /// Message-motion keys refuse there, like mutt's "Not available".
    pub(super) fn part_pager(&self) -> bool {
        matches!(&self.mode, Mode::Pager(p) if p.back.is_some())
    }

    pub(super) fn handle_pager_key(&mut self, key: KeyEvent, width: usize, page: usize) {
        // $wrap narrows the text, so all row math follows it.
        let width = self.pager_wrap(width);
        if let Some(seq) = self.keymap.lookup_pager_macro(&key) {
            self.replay(seq.to_vec());
            return;
        }
        let Some(action) = self.keymap.lookup_pager(&key) else {
            return;
        };
        self.run_pager_action(action, width, page);
    }

    /// One pager action, however it arrived (key, macro, or `:exec`).
    /// Every `PagerAction` has an arm, and the lint keeps it so: a new
    /// one fails this build until the terminal says what it does, as
    /// the window's does.
    #[deny(clippy::wildcard_enum_match_arm)]
    pub(super) fn run_pager_action(&mut self, action: PagerAction, width: usize, page: usize) {
        /// What is left once the actions that do something else have
        /// returned: moving through the message or changing its
        /// layout, both of which need the page's geometry.
        #[derive(PartialEq)]
        enum Motion {
            Headers,
            Down,
            Up,
            PageDown,
            PageUp,
            HalfDown,
            HalfUp,
            Top,
            Bottom,
            ToggleQuoted,
            SkipQuoted,
        }
        if action.acts_on_message() && self.part_pager() {
            self.error("Not available in this menu.");
            return;
        }
        let motion = match action {
            PagerAction::Back => {
                // A part view returns to its attachment menu.
                if let Mode::Pager(p) = &mut self.mode
                    && let Some(menu) = p.back.take()
                {
                    self.mode = *menu;
                } else {
                    self.mode = Mode::Index;
                }
                return;
            }
            PagerAction::NextMsg | PagerAction::NextUndeleted => {
                match self
                    .session
                    .step_message(true, action == PagerAction::NextUndeleted)
                {
                    Some(pos) => {
                        self.session.sel = pos;
                        self.open_selected();
                    }
                    None => self.error("last message"),
                }
                return;
            }
            PagerAction::PrevMsg | PagerAction::PrevUndeleted => {
                match self
                    .session
                    .step_message(false, action == PagerAction::PrevUndeleted)
                {
                    Some(pos) => {
                        self.session.sel = pos;
                        self.open_selected();
                    }
                    None => self.error("first message"),
                }
                return;
            }
            PagerAction::Delete => {
                if self.session.deny_readonly() {
                    return;
                }
                if let Some(&i) = self.session.visible.get(self.session.sel) {
                    self.session.push_undo("delete", &[i]);
                    self.session.msgs[i].env.file.flags.deleted = true;
                    self.session.msgs[i].dirty = true;
                }
                // mutt's $resolve: advance to the next undeleted.
                match self.session.step_message(true, true) {
                    Some(pos) => {
                        self.session.sel = pos;
                        self.open_selected();
                    }
                    None => self.mode = Mode::Index,
                }
                return;
            }
            PagerAction::Undelete => {
                rmut_front::pager::change_selected(&mut self.session, "undelete", |file| {
                    file.flags.deleted = false;
                });
                return;
            }
            PagerAction::Flag => {
                rmut_front::pager::change_selected(&mut self.session, "flag", |file| {
                    file.flags.flagged = !file.flags.flagged;
                });
                return;
            }
            PagerAction::ToggleNew => {
                rmut_front::pager::change_selected(&mut self.session, "toggle read", |file| {
                    file.flags.seen = !file.flags.seen;
                    file.is_new = false;
                });
                return;
            }
            PagerAction::Tag => {
                if let Some(&i) = self.session.visible.get(self.session.sel) {
                    self.session.push_undo("tag", &[i]);
                    self.session.msgs[i].env.tagged = !self.session.msgs[i].env.tagged;
                }
                return;
            }
            PagerAction::Redraw => {
                self.redraw = true;
                return;
            }
            PagerAction::Suspend => {
                self.session.request_suspend();
                self.run_requests_quietly();
                return;
            }
            PagerAction::Undo => {
                self.undo_last();
                return;
            }
            PagerAction::Search => {
                self.prompt = Some(Prompt::line(
                    "Search for: ",
                    self.pager_search_text.clone(),
                    LineKind::PagerSearch,
                ));
                return;
            }
            PagerAction::SearchToggle => {
                if self.pager_search.is_none() {
                    self.note("no search to toggle");
                } else {
                    self.pager_search_off = !self.pager_search_off;
                    self.note(if self.pager_search_off {
                        "search highlighting off"
                    } else {
                        "search highlighting on"
                    });
                }
                return;
            }
            PagerAction::SearchNext => {
                self.pager_search_step(true);
                return;
            }
            PagerAction::SearchPrev => {
                self.pager_search_step(false);
                return;
            }
            PagerAction::Attachments => {
                self.open_attachments();
                return;
            }
            PagerAction::Compose => {
                self.start_compose(ComposeKind::New);
                return;
            }
            PagerAction::Reply => {
                self.start_compose(ComposeKind::Reply);
                return;
            }
            PagerAction::GroupReply => {
                self.start_compose(ComposeKind::GroupReply);
                return;
            }
            PagerAction::ListReply => {
                let ask = self.session.start_list_reply();
                self.open_ask(ask);
                return;
            }
            PagerAction::Forward => {
                self.start_compose(ComposeKind::Forward);
                return;
            }
            PagerAction::Print => {
                let ask = self.session.ask_print(false);
                self.open_ask(ask);
                return;
            }
            PagerAction::Save => {
                let ask = self.session.ask_copy(true, false);
                self.open_ask(ask);
                return;
            }
            PagerAction::Copy => {
                let ask = self.session.ask_copy(false, false);
                self.open_ask(ask);
                return;
            }
            PagerAction::DecryptSave | PagerAction::DecryptCopy => {
                let delete = action == PagerAction::DecryptSave;
                let ask =
                    self.session
                        .ask_copy_decode(delete, false, rmut_session::CopyForm::Decrypted);
                self.open_ask(ask);
                return;
            }
            PagerAction::ExtractKeys => {
                self.session.extract_keys(false);
                return;
            }
            PagerAction::MailKey => {
                let ask = self.session.ask_mail_key();
                self.open_ask(ask);
                return;
            }
            PagerAction::Pipe => {
                let ask = self.session.ask_pipe(false);
                self.open_ask(ask);
                return;
            }
            PagerAction::Bounce => {
                let ask = self.session.ask_bounce(false);
                self.open_ask(ask);
                return;
            }
            PagerAction::Resend => {
                self.resend_current();
                return;
            }
            PagerAction::Edit => {
                self.mode = Mode::Index;
                self.start_raw_edit();
                return;
            }
            PagerAction::CreateAlias => {
                let ask = self.session.ask_alias();
                self.open_ask(ask);
                return;
            }
            PagerAction::EnterCommand => {
                self.open_command_prompt();
                return;
            }
            PagerAction::Help => {
                self.open_help();
                return;
            }
            PagerAction::ListAction => {
                let ask = self.session.ask_list_action();
                self.open_ask(ask);
                return;
            }
            PagerAction::Urls => {
                self.open_urls();
                return;
            }
            PagerAction::CopyBody => {
                if let Mode::Pager(pager) = &self.mode {
                    let copied = rmut_front::copy::body(&pager.view);
                    self.copy_or_say(copied);
                }
                return;
            }
            PagerAction::ErrorHistory => {
                let outcome = self
                    .session
                    .run_function(Function::ErrorHistory, false, page);
                if let Outcome::Front(FrontOp::ErrorHistory(lines)) = outcome {
                    self.open_error_history(lines);
                }
                return;
            }
            PagerAction::WhatKey => {
                self.start_what_key();
                return;
            }
            PagerAction::Headers => Motion::Headers,
            PagerAction::Down => Motion::Down,
            PagerAction::Up => Motion::Up,
            PagerAction::PageDown => Motion::PageDown,
            PagerAction::PageUp => Motion::PageUp,
            PagerAction::HalfDown => Motion::HalfDown,
            PagerAction::HalfUp => Motion::HalfUp,
            PagerAction::Top => Motion::Top,
            PagerAction::Bottom => Motion::Bottom,
            PagerAction::ToggleQuoted => Motion::ToggleQuoted,
            PagerAction::SkipQuoted => Motion::SkipQuoted,
        };
        // The mini-index (pager.index_lines) shrinks the pager
        // viewport; pager.context keeps overlap when paging.
        let page = page
            .saturating_sub(self.session.config.pager.index_lines as usize)
            .max(1);
        let step = page
            .saturating_sub(self.session.config.pager.context)
            .max(1);
        let Mode::Pager(pager) = &mut self.mode else {
            return;
        };
        let lines = pager
            .rows
            .rows(
                &pager.view,
                width,
                pager.full_headers,
                &rmut_front::pager::PagerStyle::of(&self.session.config, &self.session.quote_re),
                pager.hide_quoted,
            )
            .len();
        let max_scroll = lines.saturating_sub(page);
        // mutt's $pager_stop = no: paging past the end opens the next
        // message, except in a part view, which returns to its
        // attachment menu like mutt.
        if motion == Motion::PageDown && pager.scroll >= max_scroll {
            if let Some(menu) = pager.back.take() {
                self.mode = *menu;
                return;
            }
            // mutt's $pager_stop: stay on the last page instead.
            if self.session.config.pager.pager_stop {
                return;
            }
            // mutt falls through to next-undeleted here.
            match self.session.step_message(true, true) {
                Some(pos) => {
                    self.session.sel = pos;
                    self.open_selected();
                }
                None => self.error("last message"),
            }
            return;
        }
        match motion {
            Motion::Headers => {
                pager.full_headers = !pager.full_headers;
                pager.scroll = 0;
            }
            // max(scroll): a search may have over-scrolled past
            // max_scroll; stay put rather than jump back up.
            Motion::Down => pager.scroll = (pager.scroll + 1).min(max_scroll.max(pager.scroll)),
            Motion::Up => pager.scroll = pager.scroll.saturating_sub(1),
            Motion::PageDown => pager.scroll = (pager.scroll + step).min(max_scroll),
            Motion::PageUp => pager.scroll = pager.scroll.saturating_sub(step),
            Motion::HalfDown => pager.scroll = (pager.scroll + (page / 2).max(1)).min(max_scroll),
            Motion::HalfUp => pager.scroll = pager.scroll.saturating_sub((page / 2).max(1)),
            Motion::Top => pager.scroll = 0,
            Motion::Bottom => pager.scroll = max_scroll,
            Motion::ToggleQuoted => {
                pager.hide_quoted = !pager.hide_quoted;
                // The row count changed: keep the scroll in range.
                let lines = pager
                    .rows
                    .rows(
                        &pager.view,
                        width,
                        pager.full_headers,
                        &rmut_front::pager::PagerStyle::of(
                            &self.session.config,
                            &self.session.quote_re,
                        ),
                        pager.hide_quoted,
                    )
                    .len();
                pager.scroll = pager.scroll.min(lines.saturating_sub(page));
            }
            Motion::SkipQuoted => {
                let rows = pager.rows.rows(
                    &pager.view,
                    width,
                    pager.full_headers,
                    &rmut_front::pager::PagerStyle::of(
                        &self.session.config,
                        &self.session.quote_re,
                    ),
                    pager.hide_quoted,
                );
                let quoted =
                    |i: usize| matches!(rows[i].kind, rmut_front::pager::RowKind::Quoted(_));
                // Past the next quoted block: find it, then leave it.
                let mut i = pager.scroll;
                while i < rows.len() && !quoted(i) {
                    i += 1;
                }
                while i < rows.len() && quoted(i) {
                    i += 1;
                }
                if i < rows.len() {
                    pager.scroll = i.min(max_scroll.max(pager.scroll));
                } else {
                    self.error("No more quoted text.");
                }
            }
        }
    }

    /// Move the pager to the next (or previous) line matching the
    /// stored search, wrapping around with a note; the hit becomes the
    /// top line, like mutt.
    pub(super) fn pager_search_step(&mut self, forward: bool) {
        let Some(matcher) = self.pager_search.clone() else {
            // n/N with nothing searched yet: ask for the pattern
            // first (mutt falls through to search the same way).
            self.prompt = Some(Prompt::line(
                "Search for: ",
                self.pager_search_text.clone(),
                LineKind::PagerSearch,
            ));
            return;
        };
        let width = self.pager_wrap(self.view_size.0);
        let Mode::Pager(pager) = &mut self.mode else {
            return;
        };
        // The rows the pager shows, from its cache: n and N no longer
        // lay the whole message out again.
        let rows = pager.rows.rows(
            &pager.view,
            width,
            pager.full_headers,
            &rmut_front::pager::PagerStyle::of(&self.session.config, &self.session.quote_re),
            pager.hide_quoted,
        );
        let lines: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
        let context = self.session.config.pager.search_context;
        match rmut_front::pager::search_lines(&lines, &matcher, pager.scroll, forward) {
            Some((hit, wrapped)) => {
                // The hit becomes the top line even near the end (past
                // max_scroll), like mutt; otherwise close-to-the-end
                // hits would be indistinguishable and n would stall.
                // mutt's $search_context keeps a few lines above it.
                pager.scroll = hit.saturating_sub(context);
                if wrapped {
                    self.note(match forward {
                        true => "Search wrapped to top.",
                        false => "Search wrapped to bottom.",
                    });
                }
            }
            None => self.error("Not found."),
        }
    }

    // ---- attachments ----
}
