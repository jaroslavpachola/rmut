//! The keys of a plain pick-list (the postponed drafts, the query
//! menu's addresses): move, pick, or leave.

use crate::KeyCode;

/// What a key in a pick-list comes to.
#[derive(Debug, PartialEq, Eq)]
pub enum ListKey {
    /// Moved, or nothing: draw it again.
    Stay,
    /// q or Esc: leave the list.
    Close,
    /// Enter: this entry.
    Pick(usize),
}

/// One key in a list of `len` entries, the cursor at `sel`; `also`
/// is a key that picks as Enter does (the query menu's m).
pub fn key(code: KeyCode, sel: &mut usize, len: usize, also: Option<char>) -> ListKey {
    match code {
        KeyCode::Char('j') | KeyCode::Down => *sel = (*sel + 1).min(len.saturating_sub(1)),
        KeyCode::Char('k') | KeyCode::Up => *sel = sel.saturating_sub(1),
        KeyCode::Char('q') | KeyCode::Esc => return ListKey::Close,
        KeyCode::Enter if *sel < len => return ListKey::Pick(*sel),
        KeyCode::Char(c) if Some(c) == also && *sel < len => return ListKey::Pick(*sel),
        _ => {}
    }
    ListKey::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_moves_within_itself_and_picks() {
        let mut sel = 0;
        assert_eq!(key(KeyCode::Char('k'), &mut sel, 3, None), ListKey::Stay);
        assert_eq!(sel, 0);
        for _ in 0..5 {
            key(KeyCode::Down, &mut sel, 3, None);
        }
        assert_eq!(sel, 2);
        assert_eq!(key(KeyCode::Enter, &mut sel, 3, None), ListKey::Pick(2));
        assert_eq!(
            key(KeyCode::Char('m'), &mut sel, 3, Some('m')),
            ListKey::Pick(2)
        );
        assert_eq!(key(KeyCode::Char('m'), &mut sel, 3, None), ListKey::Stay);
        assert_eq!(key(KeyCode::Esc, &mut sel, 3, None), ListKey::Close);
        let mut none = 0;
        assert_eq!(key(KeyCode::Enter, &mut none, 0, None), ListKey::Stay);
    }
}
