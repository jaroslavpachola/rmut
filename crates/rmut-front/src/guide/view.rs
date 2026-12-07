//! The help open (R137): which page, where it came from, and the
//! search line. The keys are here, the drawing in the front end; a
//! scroll is handed back as a [`Scroll`] for it to carry out.

use super::{Guide, Hit};
use crate::{KeyCode, KeyEvent, KeyModifiers};

/// A move the front end makes in the page it draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    Lines(i32),
    Pages(i32),
    Top,
    Bottom,
}

/// What a key in the help comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKey {
    /// Done here: draw it again.
    Stay,
    /// Esc or q: back to where the help was opened.
    Close,
    Scroll(Scroll),
}

/// The search line while it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub query: String,
    pub hits: Vec<Hit>,
    pub sel: usize,
}

/// The help as it stands.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub page: usize,
    /// A heading to bring into view, taken by the front end once it
    /// has scrolled there.
    pub anchor: Option<String>,
    back: Vec<usize>,
    forward: Vec<usize>,
    pub search: Option<Search>,
}

impl View {
    /// The help on `page`, or the first page.
    pub fn new(guide: &Guide, page: &str) -> View {
        View {
            page: guide.find(page).unwrap_or(0),
            ..View::default()
        }
    }

    /// The help at a page and a heading in it.
    pub fn at(page: usize, anchor: Option<String>) -> View {
        View {
            page,
            anchor,
            ..View::default()
        }
    }

    /// Go to a page (and a heading in it), Back coming here again.
    pub fn open(&mut self, page: usize, anchor: Option<String>) {
        if page != self.page {
            self.back.push(self.page);
            self.forward.clear();
            self.page = page;
        }
        self.anchor = anchor;
    }

    /// Follow a link on the page shown. False when it goes nowhere.
    pub fn follow(&mut self, guide: &Guide, target: &str) -> bool {
        match guide.target(self.page, target) {
            Some((page, anchor)) => {
                self.open(page, anchor);
                true
            }
            None => false,
        }
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    pub fn go_back(&mut self) {
        if let Some(page) = self.back.pop() {
            self.forward.push(self.page);
            self.page = page;
            self.anchor = None;
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(page) = self.forward.pop() {
            self.back.push(self.page);
            self.page = page;
            self.anchor = None;
        }
    }

    /// Open the search line, empty.
    pub fn start_search(&mut self) {
        self.search = Some(Search::default());
    }

    /// The search line's text changed: find again.
    pub fn set_query(&mut self, guide: &Guide, query: &str) {
        let search = self.search.get_or_insert_with(Search::default);
        search.query = query.to_string();
        search.hits = guide.search(query);
        search.sel = 0;
    }

    /// Open a hit of the search, the search line closing.
    pub fn open_hit(&mut self, at: usize) {
        let Some(hit) = self.search.as_ref().and_then(|s| s.hits.get(at)).cloned() else {
            return;
        };
        self.search = None;
        self.open(hit.page, hit.anchor);
    }

    /// One key.
    pub fn key(&mut self, guide: &Guide, key: KeyEvent) -> ViewKey {
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if let Some(search) = &mut self.search {
            match key.code {
                KeyCode::Esc => self.search = None,
                KeyCode::Enter => {
                    let sel = search.sel;
                    self.open_hit(sel);
                }
                KeyCode::Down => {
                    search.sel = (search.sel + 1).min(search.hits.len().saturating_sub(1))
                }
                KeyCode::Up => search.sel = search.sel.saturating_sub(1),
                KeyCode::Backspace => {
                    let mut query = search.query.clone();
                    match query.pop() {
                        Some(_) => self.set_query(guide, &query),
                        None => self.search = None,
                    }
                }
                KeyCode::Char('g') if ctrl => self.search = None,
                KeyCode::Char(c) if !ctrl && !alt => {
                    let query = format!("{}{c}", search.query);
                    self.set_query(guide, &query);
                }
                _ => {}
            }
            return ViewKey::Stay;
        }
        let last = guide.pages.len().saturating_sub(1);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return ViewKey::Close,
            KeyCode::Char('g') if ctrl => return ViewKey::Close,
            KeyCode::Char('/') => self.start_search(),
            KeyCode::Left if alt => self.go_back(),
            KeyCode::Right if alt => self.go_forward(),
            KeyCode::Backspace => self.go_back(),
            KeyCode::Char('n') | KeyCode::Tab => self.open((self.page + 1).min(last), None),
            KeyCode::Char('p') => self.open(self.page.saturating_sub(1), None),
            KeyCode::Char('j') | KeyCode::Down => return ViewKey::Scroll(Scroll::Lines(1)),
            KeyCode::Char('k') | KeyCode::Up => return ViewKey::Scroll(Scroll::Lines(-1)),
            KeyCode::Char(' ') | KeyCode::PageDown => return ViewKey::Scroll(Scroll::Pages(1)),
            KeyCode::Char('-') | KeyCode::PageUp => return ViewKey::Scroll(Scroll::Pages(-1)),
            KeyCode::Home => return ViewKey::Scroll(Scroll::Top),
            KeyCode::End => return ViewKey::Scroll(Scroll::Bottom),
            _ => {}
        }
        ViewKey::Stay
    }
}

/// The help line under the help.
pub const HELP: &str = "Esc:Back /:Search Alt+Left/Alt+Right:History n/p:Page j/k:Scroll";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::tests::guide;

    fn press(view: &mut View, g: &Guide, keys: &str) {
        for c in keys.chars() {
            view.key(g, KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
    }

    fn code(view: &mut View, g: &Guide, code: KeyCode) -> ViewKey {
        view.key(g, KeyEvent::new(code, KeyModifiers::NONE))
    }

    /// `/` opens the search, letters narrow it, Enter opens the first
    /// hit; Back and Forward walk the pages seen.
    #[test]
    fn search_then_back_and_forward() {
        let g = guide();
        let mut view = View::new(&g, "about-help");
        let start = view.page;
        press(&mut view, &g, "/mouse");
        assert_eq!(view.search.as_ref().unwrap().query, "mouse");
        assert!(!view.search.as_ref().unwrap().hits.is_empty());
        code(&mut view, &g, KeyCode::Enter);
        assert!(view.search.is_none());
        assert_eq!(g.pages[view.page].id, "keys-window");
        assert!(view.can_go_back());
        view.key(&g, KeyEvent::new(KeyCode::Left, KeyModifiers::ALT));
        assert_eq!(view.page, start);
        view.key(&g, KeyEvent::new(KeyCode::Right, KeyModifiers::ALT));
        assert_eq!(g.pages[view.page].id, "keys-window");
        code(&mut view, &g, KeyCode::Backspace);
        assert_eq!(view.page, start);
    }

    /// While searching, Esc and an emptied line close the search, not
    /// the help; outside it, Esc and q close the help.
    #[test]
    fn esc_closes_the_search_first() {
        let g = guide();
        let mut view = View::new(&g, "about-help");
        press(&mut view, &g, "/x");
        assert_eq!(code(&mut view, &g, KeyCode::Esc), ViewKey::Stay);
        assert!(view.search.is_none());
        press(&mut view, &g, "/x");
        code(&mut view, &g, KeyCode::Backspace);
        assert!(view.search.as_ref().unwrap().query.is_empty());
        code(&mut view, &g, KeyCode::Backspace);
        assert!(view.search.is_none());
        assert_eq!(code(&mut view, &g, KeyCode::Char('q')), ViewKey::Close);
        assert_eq!(code(&mut view, &g, KeyCode::Esc), ViewKey::Close);
        assert_eq!(
            code(&mut view, &g, KeyCode::Char('j')),
            ViewKey::Scroll(Scroll::Lines(1))
        );
    }

    /// n and p walk the tree; a link follows to a heading.
    #[test]
    fn pages_in_order_and_links() {
        let g = guide();
        let mut view = View::new(&g, "keys-index");
        let at = view.page;
        press(&mut view, &g, "n");
        assert_eq!(view.page, at + 1);
        press(&mut view, &g, "p");
        assert_eq!(view.page, at);
        assert!(view.follow(&g, "keys-index#with-no-key"));
        assert_eq!(view.anchor.as_deref(), Some("with-no-key"));
        assert!(!view.follow(&g, "nowhere"));
    }
}
