//! What every rmut front end needs and no toolkit provides: the key
//! vocabulary, the keymap over [`rmut_session::Function`], and (as
//! the rounds move it here) the layout and formatting that turn a
//! session into rows of text. Nothing in here draws.

pub mod attach;
pub mod book;
pub mod compose;
pub mod copy;
pub mod derived;
pub mod editor;
pub mod files;
pub mod folders;
pub mod guide;
pub mod index;
pub mod key;
pub mod keymap;
pub mod list;
pub mod pager;
pub mod palette;
pub mod prompt;
pub mod quick;
pub mod rule_form;
pub mod rule_list;
pub mod rules;
pub mod signals;
pub mod start;
pub mod status;
pub mod style;
pub mod theme;
pub mod triage;

#[cfg(test)]
pub(crate) mod testing;

/// The size of the content area a front end last drew: rows of
/// text and columns, the same way round in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewSize {
    pub rows: usize,
    pub cols: usize,
}

pub use key::{EscPrefix, KeyCode, KeyEvent, KeyModifiers};
pub use keymap::{KeyPattern, Keymap, PagerAction, parse_key, parse_sequence, resolve_function};
