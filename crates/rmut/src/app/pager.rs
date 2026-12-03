//! The pager: its keys, the actions they run, and search within a
//! message.

use rmut_front::pager::{PagerEffect, Scroll, scrolled};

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
            Scroll(Scroll),
            ToggleQuoted,
            SkipQuoted,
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
            PagerAction::NextMsg
            | PagerAction::NextUndeleted
            | PagerAction::PrevMsg
            | PagerAction::PrevUndeleted
            | PagerAction::Delete
            | PagerAction::Undelete
            | PagerAction::Flag
            | PagerAction::ToggleNew
            | PagerAction::Tag => {
                let in_part_view = self.part_pager();
                if let Some(effect) =
                    rmut_front::pager::apply(&mut self.session, action, in_part_view)
                {
                    self.follow(effect);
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
                let ask = self.session.ask_copy(rmut_session::CopyOp::Save, false);
                self.open_ask(ask);
                return;
            }
            PagerAction::Copy => {
                let ask = self.session.ask_copy(rmut_session::CopyOp::Copy, false);
                self.open_ask(ask);
                return;
            }
            PagerAction::DecryptSave | PagerAction::DecryptCopy => {
                let op = match action == PagerAction::DecryptSave {
                    true => rmut_session::CopyOp::Save,
                    false => rmut_session::CopyOp::Copy,
                };
                let ask =
                    self.session
                        .ask_copy_decode(op, false, rmut_session::CopyForm::Decrypted);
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
            PagerAction::Down => Motion::Scroll(Scroll::Down),
            PagerAction::Up => Motion::Scroll(Scroll::Up),
            PagerAction::PageDown => Motion::Scroll(Scroll::PageDown),
            PagerAction::PageUp => Motion::Scroll(Scroll::PageUp),
            PagerAction::HalfDown => Motion::Scroll(Scroll::HalfDown),
            PagerAction::HalfUp => Motion::Scroll(Scroll::HalfUp),
            PagerAction::Top => Motion::Scroll(Scroll::Top),
            PagerAction::Bottom => Motion::Scroll(Scroll::Bottom),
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
        if motion == Motion::Scroll(Scroll::PageDown) && pager.scroll >= max_scroll {
            if let Some(menu) = pager.back.take() {
                self.mode = *menu;
                return;
            }
            // mutt's $pager_stop: stay on the last page instead.
            if self.session.config.pager.pager_stop {
                return;
            }
            // mutt falls through to next-undeleted here.
            let effect = rmut_front::pager::step(
                &mut self.session,
                rmut_session::Direction::Next,
                rmut_session::Landing::Undeleted,
            );
            self.follow(effect);
            return;
        }
        match motion {
            Motion::Headers => {
                pager.full_headers = !pager.full_headers;
                pager.scroll = 0;
            }
            Motion::Scroll(how) => {
                pager.scroll = scrolled(how, pager.scroll, page, step, max_scroll)
            }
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

    /// The screen's half of a pager action on a message: open what
    /// is selected now, go back to the index, or say what stopped it.
    fn follow(&mut self, effect: PagerEffect) {
        match effect {
            PagerEffect::Open => self.open_selected(),
            PagerEffect::Index => self.mode = Mode::Index,
            PagerEffect::Error(text) => self.error(text),
            PagerEffect::Stay => {}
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
