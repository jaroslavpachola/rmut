//! The command palette: every function by its name and what it does,
//! found by typing a few letters of either, with the keys it is bound
//! to. Over a message the pager's own actions come first; a front end
//! adds entries of its own (a window's preferences, its zoom). Picking
//! one runs it as its key would; nothing here is a command of its own.

use rmut_session::Function;

use crate::keymap::{Keymap, PagerAction};

/// What a palette entry runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Index(Function),
    Pager(PagerAction),
    /// One of the front end's own entries, by its name.
    Window(&'static str),
    /// A place in the help (R140): `page` or `page#anchor`.
    Help(String),
}

/// Where the palette was opened, which says what it lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The index functions.
    Index,
    /// The pager's actions, then the index functions it has no
    /// action of the same name for.
    Pager,
    /// Neither: the front end's own entries only.
    Other,
}

/// An entry of the front end's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extra {
    pub name: &'static str,
    pub describe: &'static str,
    /// The keys, as they read; "" for none.
    pub keys: &'static str,
}

/// One line of the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub pick: Pick,
    pub name: std::borrow::Cow<'static, str>,
    pub describe: std::borrow::Cow<'static, str>,
    /// The keys bound to it, "" for none.
    pub keys: String,
}

/// The entries matching `query` in `scope`, `extra` after the rest:
/// every word of it found in the name or the description, case aside.
/// A name that starts with the query comes first, then one that holds
/// it, then the rest, each in the order listed.
pub fn matches(keymap: &Keymap, query: &str, scope: Scope, extra: &[Extra]) -> Vec<Entry> {
    let mut all: Vec<Entry> = Vec::new();
    if scope == Scope::Pager {
        for &action in PagerAction::all() {
            all.push(Entry {
                pick: Pick::Pager(action),
                name: action.name().into(),
                describe: action.describe().into(),
                keys: keymap.pager_keys(action).join(" "),
            });
        }
    }
    if scope != Scope::Other {
        for &function in Function::all() {
            let name = function.name();
            if scope == Scope::Pager && PagerAction::all().iter().any(|a| a.name() == name) {
                continue;
            }
            all.push(Entry {
                pick: Pick::Index(function),
                name: name.into(),
                describe: function.describe().into(),
                keys: keymap.index_keys(function).join(" "),
            });
        }
    }
    for e in extra {
        all.push(Entry {
            pick: Pick::Window(e.name),
            name: e.name.into(),
            describe: e.describe.into(),
            keys: e.keys.to_string(),
        });
    }
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut out: Vec<(u8, Entry)> = all
        .into_iter()
        .filter(|e| {
            let hay = format!("{} {}", e.name, e.describe.to_lowercase());
            words.iter().all(|w| hay.contains(w))
        })
        .map(|e| {
            let rank = match (e.name.starts_with(&query), e.name.contains(&query)) {
                (true, _) => 0,
                (false, true) => 1,
                _ => 2,
            };
            (rank, e)
        })
        .collect();
    out.sort_by_key(|(rank, _)| *rank);
    out.into_iter().map(|(_, e)| e).collect()
}

/// The help's places a palette query finds (R140), after the
/// functions: "help: Page > Heading", a few at most, and none for a
/// query shorter than two letters.
pub fn help_entries(guide: &crate::guide::Guide, query: &str) -> Vec<Entry> {
    if query.trim().chars().count() < 2 {
        return Vec::new();
    }
    guide
        .search(query)
        .into_iter()
        .take(5)
        .map(|hit| {
            let page = &guide.pages[hit.page];
            let target = match &hit.anchor {
                Some(anchor) => format!("{}#{anchor}", page.id),
                None => page.id.clone(),
            };
            Entry {
                pick: Pick::Help(target),
                name: format!("help: {}", hit.place).into(),
                describe: hit.snippet.into(),
                keys: String::new(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn keymap() -> Keymap {
        let none = HashMap::new();
        Keymap::with_config(&none, &none, &none, &none).0
    }

    /// Typing a name's start finds it first, with its key; words match
    /// the description too; nothing typed lists everything.
    #[test]
    fn the_palette_finds_by_name_and_by_description() {
        let keymap = keymap();
        let reply = matches(&keymap, "reply", Scope::Index, &[]);
        assert_eq!(reply[0].pick, Pick::Index(Function::Reply));
        assert_eq!(reply[0].keys, "r");
        assert!(
            reply
                .iter()
                .any(|e| e.pick == Pick::Index(Function::GroupReply))
        );
        let by_words = matches(&keymap, "mailing list", Scope::Index, &[]);
        assert!(
            by_words
                .iter()
                .any(|e| e.pick == Pick::Index(Function::ListReply)),
            "{by_words:?}"
        );
        assert_eq!(
            matches(&keymap, "", Scope::Index, &[]).len(),
            Function::all().len()
        );
        assert!(matches(&keymap, "no such thing at all", Scope::Index, &[]).is_empty());
    }

    const WINDOW: [Extra; 2] = [
        Extra {
            name: "preferences",
            describe: "open the window's preferences",
            keys: "",
        },
        Extra {
            name: "zoom-in",
            describe: "make everything larger",
            keys: "Ctrl+=",
        },
    ];

    /// Over a message the pager's own actions come first, with the
    /// pager's keys; an index function of the same name is not listed
    /// twice, and the others are still there. The front end's own
    /// entries are found like the rest, in every scope.
    #[test]
    fn the_palette_lists_the_pagers_actions_and_the_windows() {
        let keymap = keymap();
        let headers = matches(&keymap, "headers", Scope::Pager, &WINDOW);
        assert_eq!(headers[0].pick, Pick::Pager(PagerAction::Headers));
        assert_eq!(headers[0].keys, "h");
        assert!(
            matches(&keymap, "headers", Scope::Index, &WINDOW)
                .iter()
                .all(|e| e.pick != Pick::Pager(PagerAction::Headers)),
            "the index has no pager actions"
        );
        let reply = matches(&keymap, "reply", Scope::Pager, &WINDOW);
        assert_eq!(reply[0].pick, Pick::Pager(PagerAction::Reply));
        assert_eq!(reply.iter().filter(|e| e.name == "reply").count(), 1);
        assert!(
            matches(&keymap, "limit", Scope::Pager, &WINDOW)
                .iter()
                .any(|e| e.pick == Pick::Index(Function::Limit))
        );
        let zoom = matches(&keymap, "larger", Scope::Index, &WINDOW);
        assert_eq!(zoom[0].pick, Pick::Window("zoom-in"));
        assert_eq!(zoom[0].keys, "Ctrl+=");
        let other = matches(&keymap, "", Scope::Other, &WINDOW);
        assert_eq!(other.len(), 2, "elsewhere only the window's own");
    }
}
