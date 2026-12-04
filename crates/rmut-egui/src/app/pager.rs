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
            // The last message's images, decoded and kept by egui,
            // are let go.
            if let Some((_, old)) = self.pager_images.replace((path, list)) {
                for (uri, _) in old.into_iter().flatten() {
                    self.forget_image(&uri);
                }
            }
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
        let width = rmut_front::status::pager_wrap(&self.session.config, self.view_size.cols);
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
    /// The pager's rows as text, at the width it lays them out to.
    #[cfg(test)]
    pub(crate) fn pager_row_texts(&self) -> Vec<String> {
        let Mode::Pager(pager) = &self.mode else {
            return Vec::new();
        };
        let width = rmut_front::status::pager_wrap(&self.session.config, self.view_size.cols);
        pager
            .rows
            .rows(
                &pager.view,
                width,
                pager.full_headers,
                &PagerStyle::of(&self.session.config, &self.session.quote_re),
                pager.hide_quoted,
            )
            .iter()
            .map(|row| row.text.clone())
            .collect()
    }

    pub(super) fn pager_page(&self) -> usize {
        self.view_size
            .rows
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
        let width = status::pager_wrap(&self.session.config, self.view_size.cols);
        let Mode::Pager(pager) = &mut self.mode else {
            return;
        };
        match rmut_front::pager::search_step(
            &self.session,
            &pager.view,
            &pager.rows,
            width,
            pager.full_headers,
            pager.hide_quoted,
            pager.scroll,
            &matcher,
            forward,
        ) {
            rmut_front::pager::Found::At { scroll, wrapped } => {
                pager.scroll = scroll;
                if let Some(note) = wrapped {
                    self.note(note);
                }
            }
            rmut_front::pager::Found::NotFound => self.error("Not found."),
        }
    }

    /// The pager's dispatch: what the index has too goes to the
    /// session as the index function of that name; what is left is
    /// the pager's own, its motion, search and layout.
    #[deny(clippy::wildcard_enum_match_arm)]
    pub(crate) fn run_pager_action(&mut self, action: PagerAction) {
        // The session's half: the index function of the same name, on
        // the message shown.
        if let Some(function) = action.function() {
            self.run_index_action(function, false);
            return;
        }
        let page = self.pager_page();
        let step = page
            .saturating_sub(self.session.config.pager.context)
            .max(1);
        let total = self.pager_lines();
        let width = rmut_front::status::pager_wrap(&self.session.config, self.view_size.cols);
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
                // The row count changed: keep the place, in range.
                let lines = pager
                    .rows
                    .rows(
                        &pager.view,
                        width,
                        pager.full_headers,
                        &PagerStyle::of(&self.session.config, &self.session.quote_re),
                        pager.hide_quoted,
                    )
                    .len();
                pager.scroll = pager.scroll.min(lines.saturating_sub(page));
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
            PagerAction::SkipQuoted => {
                let rows = pager.rows.rows(
                    &pager.view,
                    width,
                    pager.full_headers,
                    &PagerStyle::of(&self.session.config, &self.session.quote_re),
                    pager.hide_quoted,
                );
                match rmut_front::pager::skip_quoted(&rows, pager.scroll, max_scroll) {
                    Some(at) => pager.scroll = at,
                    None => self.error("No more quoted text."),
                }
            }
            // Handed to the session above.
            PagerAction::Undo
            | PagerAction::Redraw
            | PagerAction::Suspend
            | PagerAction::Attachments
            | PagerAction::Compose
            | PagerAction::Reply
            | PagerAction::GroupReply
            | PagerAction::ListReply
            | PagerAction::Forward
            | PagerAction::Print
            | PagerAction::Save
            | PagerAction::Copy
            | PagerAction::DecryptSave
            | PagerAction::DecryptCopy
            | PagerAction::ExtractKeys
            | PagerAction::MailKey
            | PagerAction::Pipe
            | PagerAction::Bounce
            | PagerAction::Resend
            | PagerAction::Edit
            | PagerAction::CreateAlias
            | PagerAction::EnterCommand
            | PagerAction::Help
            | PagerAction::ListAction
            | PagerAction::ErrorHistory
            | PagerAction::WhatKey
            | PagerAction::Urls => {}
            PagerAction::CopyBody => {
                let copied = rmut_front::copy::body(&pager.view);
                self.copy_or_say(copied);
            }
        }
    }
}
