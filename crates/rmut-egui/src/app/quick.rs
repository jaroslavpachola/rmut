//! The quick filter bar over the index (the modern look): words and
//! toggles narrowing the list as they are typed. The filter itself is
//! `rmut_front::quick`; here is what the window keeps around it: who
//! has the keyboard, and which limit is the bar's own, so a limit set
//! with `l` stays under it, and `l` or a new mailbox takes over.

use rmut_front::quick::{QuickFilter, QuickKey};

use super::*;

/// The bar's state between frames.
#[derive(Default)]
pub(crate) struct QuickBar {
    pub(crate) filter: QuickFilter,
    /// Whether the bar has the keyboard (a click on it, Ctrl+Shift+K).
    pub(crate) focused: bool,
    /// The limit under the bar's own: the one in place when the bar
    /// started filtering.
    base: Option<String>,
    /// The limit the bar last set; a different one means `l` (or a
    /// new mailbox) took over.
    applied: Option<String>,
    /// The mailbox the bar is filtering.
    dir: std::path::PathBuf,
    /// Why the last filter could not be set.
    pub(crate) error: Option<String>,
    /// With the body searched, when the words typed are applied: a
    /// pause in the typing, so IMAP is not asked for every letter
    /// (R144).
    due: Option<std::time::Instant>,
}

/// How long typing must pause before the body is searched.
const BODY_PAUSE: std::time::Duration = std::time::Duration::from_millis(400);

/// A toggle on the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Toggle {
    Unread,
    Flagged,
    ToMe,
    Attachments,
    Body,
}

impl Gui {
    /// Whether the bar is up: the modern look, over the index (alone,
    /// or beside an open message).
    pub(crate) fn quick_shown(&self) -> bool {
        self.session.config.gui.look() == rmut_core::config::GuiLook::Modern
            && match &self.mode {
                Mode::Index => true,
                Mode::Pager(p) => {
                    p.back.is_none()
                        && self.session.config.gui.layout() == rmut_core::config::GuiLayout::Split
                }
                _ => false,
            }
    }

    /// Give the bar the keyboard (Ctrl+Shift+K, a click on it).
    pub(crate) fn quick_focus(&mut self) {
        self.quick_sync();
        if self.quick_shown() {
            self.quick.focused = true;
        }
    }

    /// A key while the bar has the keyboard.
    pub(crate) fn quick_key(&mut self, key: KeyEvent) {
        match self.quick.filter.key(key) {
            QuickKey::Changed if self.quick.filter.body => {
                self.quick.due = Some(std::time::Instant::now() + BODY_PAUSE);
            }
            QuickKey::Changed => self.quick_apply(),
            QuickKey::Leave => self.quick.focused = false,
            QuickKey::Clear => {
                self.quick.focused = false;
                self.quick_apply();
            }
            QuickKey::Ignored => {}
        }
    }

    /// A toggle clicked.
    pub(crate) fn quick_toggle(&mut self, which: Toggle) {
        self.quick_sync();
        let f = &mut self.quick.filter;
        let on = match which {
            Toggle::Unread => &mut f.unread,
            Toggle::Flagged => &mut f.flagged,
            Toggle::ToMe => &mut f.to_me,
            Toggle::Attachments => &mut f.attachments,
            Toggle::Body => &mut f.body,
        };
        *on = !*on;
        self.quick_apply();
    }

    /// Empty the bar (its clear button), the limit under it kept.
    pub(crate) fn quick_clear(&mut self) {
        self.quick.filter = QuickFilter::default();
        self.quick.focused = false;
        self.quick_apply();
    }

    /// Each frame: words typed with the body searched are applied
    /// once the typing has paused. How long until then, for a repaint.
    pub(crate) fn quick_tick(&mut self, now: std::time::Instant) -> Option<std::time::Duration> {
        let due = self.quick.due?;
        if now < due {
            return Some(due - now);
        }
        self.quick_apply();
        None
    }

    /// Set the limit the bar asks for, over the one it found.
    pub(super) fn quick_apply(&mut self) {
        self.quick.due = None;
        let current = self.current_limit();
        if self.quick.applied.is_none() || current != self.quick.applied {
            // Starting out (or after a takeover): what is in place now
            // is the limit underneath.
            self.quick.base = current.clone();
        }
        let wanted = self.quick.filter.limit_over(self.quick.base.as_deref());
        self.quick.dir = self.session.dir.clone();
        if wanted == current {
            self.quick.applied = wanted;
            self.quick.error = None;
            return;
        }
        match self.session.set_quick_limit(wanted.as_deref()) {
            Ok(()) => {
                self.quick.applied = wanted;
                self.quick.error = None;
            }
            Err(err) => self.quick.error = Some(err),
        }
    }

    /// Before each frame: a limit the bar did not set (`l`, or a new
    /// mailbox opening without one) ends the bar's filter, and a
    /// mailbox change starts it afresh.
    pub(crate) fn quick_sync(&mut self) {
        let moved = self.quick.dir != self.session.dir;
        let taken = self.quick.applied.is_some() && self.current_limit() != self.quick.applied;
        if moved || taken {
            let focused = self.quick.focused && !moved;
            self.quick = QuickBar {
                focused,
                dir: self.session.dir.clone(),
                ..QuickBar::default()
            };
        }
        if !self.quick_shown() {
            self.quick.focused = false;
        }
    }

    /// The limit in place, or the one the bar asked for while the
    /// server is still searching the bodies for it: the bar's own
    /// either way, not a takeover.
    fn current_limit(&self) -> Option<String> {
        if let Some(waiting) = &self.session.quick_waiting {
            return Some(waiting.clone());
        }
        self.session.limit.as_ref().map(|(text, _)| text.clone())
    }
}
