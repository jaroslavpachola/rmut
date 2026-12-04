//! The command palette: every index function by its name and what it
//! does, found by typing a few letters of either, with the keys it is
//! bound to. Picking one runs it as its key would; nothing here is a
//! command of its own.

use rmut_session::Function;

use crate::keymap::Keymap;

/// One line of the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub function: Function,
    pub name: &'static str,
    pub describe: &'static str,
    /// The keys bound to it, "" for none.
    pub keys: String,
}

/// The functions matching `query`: every word of it found in the name
/// or the description, case aside. A name that starts with the query
/// comes first, then one that holds it, then the rest, each in the
/// order the functions are listed.
pub fn matches(keymap: &Keymap, query: &str) -> Vec<Entry> {
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut out: Vec<(u8, Entry)> = Vec::new();
    for &function in Function::all() {
        let name = function.name();
        let describe = function.describe();
        let hay = format!("{name} {}", describe.to_lowercase());
        if !words.iter().all(|w| hay.contains(w)) {
            continue;
        }
        let rank = match (name.starts_with(&query), name.contains(&query)) {
            (true, _) => 0,
            (false, true) => 1,
            _ => 2,
        };
        out.push((
            rank,
            Entry {
                function,
                name,
                describe,
                keys: keymap.index_keys(function).join(" "),
            },
        ));
    }
    out.sort_by_key(|(rank, _)| *rank);
    out.into_iter().map(|(_, e)| e).collect()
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
        let reply = matches(&keymap, "reply");
        assert_eq!(reply[0].function, Function::Reply);
        assert_eq!(reply[0].keys, "r");
        assert!(reply.iter().any(|e| e.function == Function::GroupReply));
        let by_words = matches(&keymap, "mailing list");
        assert!(
            by_words.iter().any(|e| e.function == Function::ListReply),
            "{by_words:?}"
        );
        assert_eq!(matches(&keymap, "").len(), Function::all().len());
        assert!(matches(&keymap, "no such thing at all").is_empty());
    }
}
