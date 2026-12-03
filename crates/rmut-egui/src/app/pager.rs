//! The pager: its keys, the actions they run, inline images, and
//! search within a message.

use rmut_front::pager::{PagerEffect, Scroll, scrolled};

use super::*;

impl Gui {
    pub(super) fn handle_pager_key(&mut self, key: KeyEvent) {
        if let Some(seq) = self.keymap.lookup_pager_macro(&key) {
            let seq: Vec<KeyEvent> = seq.to_vec();
            self.replay(seq);
            return;
        }
        let Some(action) = self.keymap.lookup_pager(&key) else {
            return;
        };
        self.run_pager_action(action);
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

    /// The k-th image part of the open message, decoded once per
    /// message: the body's image Type markers and the leaf walk are
    /// both depth-first, so the k-th marker is the k-th image leaf.
    /// (An alternative branch left unrendered could shift the pair;
    /// then the guard below simply draws nothing.)
    pub fn pager_image(&mut self, k: usize) -> Option<PagerImage> {
        let path = self.session.selected_path()?;
        if self.pager_images.as_ref().map(|(p, _)| p.as_path()) != Some(path.as_path()) {
            let mut list = Vec::new();
            if let Ok(parts) = self.session.parts(&path) {
                for (i, part) in parts.iter().enumerate() {
                    if part.mimetype.starts_with("image/") {
                        list.push(self.session.part_bytes(&path, i).ok().map(|bytes| {
                            let uri = format!("bytes://{}#{i}", path.display());
                            (uri, std::sync::Arc::from(bytes))
                        }));
                    }
                }
            }
            self.pager_images = Some((path, list));
        }
        self.pager_images.as_ref()?.1.get(k)?.clone()
    }

    /// Total pager display lines at this width, for the wheel.
    pub fn pager_line_total(&self, width: usize) -> usize {
        let Mode::Pager(pager) = &self.mode else {
            return 0;
        };
        let wrap = rmut_front::status::pager_wrap(&self.session.config, width);
        pager
            .rows
            .rows(
                &pager.view,
                wrap,
                pager.full_headers,
                &PagerStyle::of(&self.session.config, &self.session.quote_re),
                pager.hide_quoted,
            )
            .len()
    }

    pub(super) fn pager_lines(&self) -> usize {
        let Mode::Pager(pager) = &self.mode else {
            return 0;
        };
        let width = rmut_front::status::pager_wrap(&self.session.config, self.view_size.1);
        pager
            .rows
            .rows(
                &pager.view,
                width,
                pager.full_headers,
                &PagerStyle::of(&self.session.config, &self.session.quote_re),
                pager.hide_quoted,
            )
            .len()
    }

    /// The pager's own page: the mini-index (pager.index_lines)
    /// shrinks the viewport, and $pager_context keeps overlap.
    pub(super) fn pager_page(&self) -> usize {
        self.view_size
            .0
            .saturating_sub(self.session.config.pager.index_lines as usize)
            .max(1)
    }

    pub(super) fn pager_search_step(&mut self, forward: bool) {
        let Some(matcher) = self.pager_search.clone() else {
            // n/N with nothing searched yet: ask for the pattern
            // first (mutt falls through to search the same way).
            self.prompt = Some(Prompt::Line {
                label: "Search for: ".into(),
                edit: LineEdit::new(self.pager_search_text.clone()),
                kind: LineKind::PagerSearch,
            });
            return;
        };
        let width = status::pager_wrap(&self.session.config, self.view_size.1);
        let context = self.session.config.pager.search_context;
        let Mode::Pager(pager) = &mut self.mode else {
            return;
        };
        // The rows the pager shows, from its cache: n and N no longer
        // lay the whole message out again.
        let rows = pager.rows.rows(
            &pager.view,
            width,
            pager.full_headers,
            &PagerStyle::of(&self.session.config, &self.session.quote_re),
            pager.hide_quoted,
        );
        let lines: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
        match rmut_front::pager::search_lines(&lines, &matcher, pager.scroll, forward) {
            Some((hit, wrapped)) => {
                // The hit becomes the top line even near the end,
                // like mutt; $search_context keeps lines above it.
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

    /// The pager's own dispatch, and the reason a key can work in the
    /// index while the pager refuses it: the index reaches the
    /// session generically through `Function`, this match names every
    /// action by hand.
    #[deny(clippy::wildcard_enum_match_arm)]
    pub(super) fn run_pager_action(&mut self, action: PagerAction) {
        let page = self.pager_page();
        let step = page
            .saturating_sub(self.session.config.pager.context)
            .max(1);
        let total = self.pager_lines();
        let Mode::Pager(pager) = &mut self.mode else {
            return;
        };
        let max_scroll = total.saturating_sub(page);
        let at = pager.scroll;
        let to = |how| scrolled(how, at, page, step, max_scroll);
        match action {
            PagerAction::Back => {
                let back = pager.back.take();
                self.mode = match back {
                    Some(menu) => *menu,
                    None => Mode::Index,
                };
            }
            PagerAction::Down => pager.scroll = to(Scroll::Down),
            PagerAction::Up => pager.scroll = to(Scroll::Up),
            PagerAction::PageDown => {
                if pager.scroll < max_scroll {
                    pager.scroll = to(Scroll::PageDown);
                } else if let Some(menu) = pager.back.take() {
                    // A part view: mutt returns to the attachment
                    // menu rather than reading on into the next
                    // message.
                    self.mode = *menu;
                } else if self.session.config.pager.pager_stop {
                    // mutt's $pager_stop: stay on the last page.
                } else {
                    // mutt's default: paging past the end reads on,
                    // falling through to next-undeleted.
                    let effect = rmut_front::pager::step(
                        &mut self.session,
                        rmut_session::Direction::Next,
                        rmut_session::Landing::Undeleted,
                    );
                    self.follow(effect);
                }
            }
            PagerAction::PageUp => pager.scroll = to(Scroll::PageUp),
            PagerAction::HalfDown => pager.scroll = to(Scroll::HalfDown),
            PagerAction::HalfUp => pager.scroll = to(Scroll::HalfUp),
            PagerAction::Top => pager.scroll = to(Scroll::Top),
            PagerAction::Bottom => pager.scroll = to(Scroll::Bottom),
            PagerAction::ToggleQuoted => {
                pager.hide_quoted = !pager.hide_quoted;
                pager.scroll = 0;
            }
            PagerAction::Headers => {
                pager.full_headers = !pager.full_headers;
                pager.scroll = 0;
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
                let in_part_view = pager.back.is_some();
                if let Some(effect) =
                    rmut_front::pager::apply(&mut self.session, action, in_part_view)
                {
                    self.follow(effect);
                }
            }
            PagerAction::Redraw => {}
            PagerAction::Help => {
                self.mode = Mode::Help {
                    lines: self.keymap.help_lines(),
                    scroll: 0,
                }
            }
            PagerAction::EnterCommand => self.run_front_op(FrontOp::CommandPrompt),
            PagerAction::ErrorHistory => {
                let lines = self.session.error_history();
                self.mode = Mode::Help { lines, scroll: 0 };
            }
            PagerAction::WhatKey => self.run_front_op(FrontOp::WhatKey),
            PagerAction::Search => {
                self.prompt = Some(Prompt::Line {
                    label: "Search for: ".into(),
                    edit: LineEdit::new(self.pager_search_text.clone()),
                    kind: LineKind::PagerSearch,
                });
            }
            PagerAction::SearchNext => self.pager_search_step(true),
            PagerAction::SearchPrev => self.pager_search_step(false),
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
            }
            PagerAction::SkipQuoted => self.not_yet("skip-quoted"),
            PagerAction::Undo => {
                // A message still inside its $undo_send window is the
                // most recent thing done, so it is what undo takes
                // back first.
                if self.session.cancel_send() {
                    self.run_requests();
                } else {
                    self.session.undo_last();
                }
            }
            PagerAction::Suspend => self.not_yet("suspend"),
            PagerAction::Attachments => self.open_attachments(),
            PagerAction::Compose => self.start_compose(ComposeKind::New),
            PagerAction::Reply => self.start_compose(ComposeKind::Reply),
            PagerAction::GroupReply => self.start_compose(ComposeKind::GroupReply),
            PagerAction::ListReply => {
                let ask = self.session.start_list_reply();
                self.open_ask(ask);
            }
            PagerAction::Forward => self.start_compose(ComposeKind::Forward),
            PagerAction::Resend => self.resend_current(),
            PagerAction::Edit => {
                // The editor replaces the file the pager is showing,
                // so the pager stands down first, as in the TUI.
                self.mode = Mode::Index;
                self.start_raw_edit();
            }
            PagerAction::CreateAlias => {
                let ask = self.session.ask_alias();
                self.open_ask(ask);
            }
            PagerAction::Bounce => {
                let ask = self.session.ask_bounce(false);
                self.open_ask(ask);
            }
            PagerAction::Print => {
                let ask = self.session.ask_print(false);
                self.open_ask(ask);
            }
            PagerAction::Pipe => {
                let ask = self.session.ask_pipe(false);
                self.open_ask(ask);
            }
            PagerAction::Save => {
                let ask = self.session.ask_copy(rmut_session::CopyOp::Save, false);
                self.open_ask(ask);
            }
            PagerAction::Copy => {
                let ask = self.session.ask_copy(rmut_session::CopyOp::Copy, false);
                self.open_ask(ask);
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
            }
            PagerAction::ExtractKeys => self.session.extract_keys(false),
            PagerAction::MailKey => {
                let ask = self.session.ask_mail_key();
                self.open_ask(ask);
            }
            PagerAction::ListAction => {
                let ask = self.session.ask_list_action();
                self.open_ask(ask);
            }
            PagerAction::Urls => self.open_urls(),
            PagerAction::CopyBody => {
                let copied = rmut_front::copy::body(&pager.view);
                self.copy_or_say(copied);
            }
        }
    }
}
