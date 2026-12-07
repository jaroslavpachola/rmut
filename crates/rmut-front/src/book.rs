//! The address book on `Q` (R136): what rmut knows that a query
//! matches (the aliases, the address history, then query_command's
//! answers), in a list both front ends draw. mutt's query menu
//! (query.c, query_menu) composes to an entry on Enter and `m`
//! (OP_GENERIC_SELECT_ENTRY falls through to OP_MAIL) and makes an
//! alias of it on `a` (OP_CREATE_ALIAS); `d`, which forgets an
//! address or removes an alias, is rmut's own.

use rmut_core::alias::{Known, Source};
use rmut_session::{Ask, Session};

use crate::KeyCode;
use crate::list::ListKey;
use crate::prompt::{KeyKind, Prompt};

/// The help line's keys.
pub const HELP: &str = "q:Back j/k:Move Enter:Compose a:Alias d:Forget";

/// The address book open: the query, what it found, the cursor.
pub struct Book {
    pub query: String,
    pub entries: Vec<Known>,
    pub sel: usize,
    /// query_command's answers, kept so reading the book again does
    /// not run the command again.
    answers: Vec<Known>,
}

/// What `d` takes away, asked about first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forget {
    /// An address out of the history.
    Address(String),
    /// An alias out of the alias file, by its nick.
    Alias(String),
}

/// What a key in the book comes to.
pub enum BookKey {
    /// Moved, or nothing: draw it again.
    Stay,
    /// q or Esc.
    Close,
    /// Enter or m: a draft to this address.
    Compose(String),
    /// a: the session's "Alias as: ".
    Ask(Ask),
    /// d: the question before the entry goes.
    Prompt(Prompt),
    /// Something to say instead (a on an alias, a query's answer
    /// that d cannot take away).
    Say(String),
}

impl Book {
    /// The book for `query`, or what to say when it finds nothing.
    /// An empty query lists every alias and every address in the
    /// history, and runs no query_command.
    pub fn open(session: &Session, query: &str) -> Result<Book, String> {
        let query = query.trim().to_string();
        let mail = &session.config.mail;
        let entries = search(session, &query, mail.query_command.as_deref());
        if entries.is_empty() {
            return Err(match query.is_empty() {
                true => "no aliases and no addresses written to yet".into(),
                false => format!("nothing found for {query}"),
            });
        }
        let answers = entries
            .iter()
            .filter(|k| k.source == Source::Query)
            .cloned()
            .collect();
        Ok(Book {
            query,
            entries,
            sel: 0,
            answers,
        })
    }

    /// Read again, after an alias is made or an entry goes: the
    /// aliases and the history afresh, the query's answers as they
    /// were. The cursor stays where it was, or on the last entry.
    pub fn refresh(&mut self, session: &Session) {
        let mut entries = search(session, &self.query, None);
        for answer in &self.answers {
            if !entries.iter().any(|k| k.address == answer.address) {
                entries.push(answer.clone());
            }
        }
        self.entries = entries;
        self.sel = self.sel.min(self.entries.len().saturating_sub(1));
    }

    /// The entry under the cursor.
    pub fn selected(&self) -> Option<&Known> {
        self.entries.get(self.sel)
    }

    /// What the window's list shows of entry `i`: the name (else the
    /// address) and the rest, for a row's title and detail.
    pub fn parts(&self, i: usize) -> (String, String) {
        let Some(known) = self.entries.get(i) else {
            return (String::new(), String::new());
        };
        let (title, address) = match known.address.rsplit_once(" <") {
            Some((name, rest)) if !name.trim().is_empty() => (
                name.trim().trim_matches('"').to_string(),
                rest.trim_end_matches('>').to_string(),
            ),
            _ => (known.address.clone(), String::new()),
        };
        let detail = [address, about(known)]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        (title, detail)
    }

    /// The terminal's row (and the window's classic one) for entry
    /// `i`: the address and where it is from.
    pub fn row(&self, i: usize) -> String {
        let Some(known) = self.entries.get(i) else {
            return String::new();
        };
        match about(known) {
            about if about.is_empty() => known.address.clone(),
            about => format!("{}  ({about})", known.address),
        }
    }

    /// Every row, for a front end's list.
    pub fn rows(&self) -> Vec<String> {
        (0..self.entries.len()).map(|i| self.row(i)).collect()
    }
}

/// Where an entry is from and how often it was written to: "alias
/// jane, 5 sent", "5 sent", "query".
fn about(known: &Known) -> String {
    let from = match &known.source {
        Source::Alias(nick) => format!("alias {nick}"),
        Source::History => String::new(),
        Source::Query => "query".into(),
    };
    let sent = match known.sent {
        0 => String::new(),
        n => format!("{n} sent"),
    };
    [from, sent]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn search(session: &Session, query: &str, query_command: Option<&str>) -> Vec<Known> {
    let mail = &session.config.mail;
    let history = session
        .config
        .address_history_path()
        .map(|path| rmut_core::addresses::History::load(&path))
        .unwrap_or_default();
    rmut_core::alias::book(
        query,
        &rmut_core::alias::load(mail.alias_file.as_deref()),
        &history,
        rmut_core::addresses::now(),
        query_command,
        mail.sort_alias.as_deref(),
    )
}

/// One key in the book.
pub fn key(book: &mut Book, session: &Session, code: KeyCode) -> BookKey {
    match code {
        KeyCode::Char('a') => {
            return match book.selected() {
                None => BookKey::Stay,
                Some(Known {
                    source: Source::Alias(nick),
                    ..
                }) => BookKey::Say(format!("already an alias: {nick}")),
                Some(known) => BookKey::Ask(session.ask_alias_of(&known.address)),
            };
        }
        KeyCode::Char('d') => {
            return match book.selected() {
                None => BookKey::Stay,
                Some(known) => match forget_what(known) {
                    Some(what) => BookKey::Prompt(question(what)),
                    None => BookKey::Say("a query_command answer: rmut does not keep it".into()),
                },
            };
        }
        _ => {}
    }
    match crate::list::key(code, &mut book.sel, book.entries.len(), Some('m')) {
        ListKey::Stay => BookKey::Stay,
        ListKey::Close => BookKey::Close,
        ListKey::Pick(at) => BookKey::Compose(book.entries[at].address.clone()),
    }
}

/// What `d` would take away from an entry: the alias for an alias,
/// the address for a history entry; nothing for a query's answer.
fn forget_what(known: &Known) -> Option<Forget> {
    match &known.source {
        Source::Alias(nick) => Some(Forget::Alias(nick.clone())),
        Source::History => {
            let bare = rmut_core::compose::bare_address(&known.address)
                .unwrap_or_else(|| known.address.clone());
            Some(Forget::Address(bare))
        }
        Source::Query => None,
    }
}

/// The question `d` asks.
fn question(what: Forget) -> Prompt {
    let question = match &what {
        Forget::Address(addr) => format!("Forget {addr}?"),
        Forget::Alias(nick) => format!("Remove alias {nick}?"),
    };
    Prompt::Key {
        label: format!("{question} (y/n): "),
        question,
        kind: KeyKind::Forget(what),
    }
}

/// The answer to `d`'s question: y does it, anything else (Enter
/// too) keeps the entry. True when something went.
pub fn answer_forget(what: &Forget, code: KeyCode, session: &mut Session) -> bool {
    if !matches!(code, KeyCode::Char('y' | 'Y')) {
        return false;
    }
    match what {
        Forget::Address(addr) => session.forget_address(addr),
        Forget::Alias(nick) => session.remove_alias(nick),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::session;

    fn ready(s: &mut Session, dir: &std::path::Path) {
        let aliases = dir.join("aliases");
        std::fs::write(&aliases, "alias jane Jane Doe <jane@example.com>\n").unwrap();
        s.config.mail.alias_file = Some(aliases.display().to_string());
        let now = rmut_core::addresses::now();
        let mut history = rmut_core::addresses::History::default();
        for _ in 0..3 {
            history.record("Jane Doe", "jane@example.com", now);
        }
        history.record("Sam Roe", "sam@exmaple.com", now);
        history
            .save(&s.config.address_history_path().unwrap(), now)
            .unwrap();
    }

    /// R136: the book lists the aliases, then the history; its rows
    /// say which is an alias and how often each was written to.
    #[test]
    fn the_book_says_what_each_entry_is() {
        let (dir, mut s) = session(1);
        ready(&mut s, dir.path());
        let book = Book::open(&s, "").unwrap();
        assert_eq!(
            book.row(0),
            "Jane Doe <jane@example.com>  (alias jane, 3 sent)"
        );
        assert_eq!(book.row(1), "Sam Roe <sam@exmaple.com>  (1 sent)");
        assert_eq!(
            book.parts(0),
            (
                "Jane Doe".to_string(),
                "jane@example.com \u{b7} alias jane, 3 sent".to_string()
            )
        );
        assert_eq!(Book::open(&s, "roe").unwrap().entries.len(), 1);
        assert_eq!(
            Book::open(&s, "nobody").err().unwrap(),
            "nothing found for nobody"
        );
    }

    /// R136: Enter and m compose to the entry, a asks for an alias
    /// (an alias says it is one), d asks before an entry goes and y
    /// takes it away; the book read again no longer has it.
    #[test]
    fn the_book_keys_compose_alias_and_forget() {
        let (dir, mut s) = session(1);
        ready(&mut s, dir.path());
        let mut book = Book::open(&s, "").unwrap();
        assert!(matches!(
            key(&mut book, &s, KeyCode::Enter),
            BookKey::Compose(a) if a == "Jane Doe <jane@example.com>"
        ));
        assert!(matches!(
            key(&mut book, &s, KeyCode::Char('a')),
            BookKey::Say(said) if said == "already an alias: jane"
        ));
        assert!(matches!(
            key(&mut book, &s, KeyCode::Char('j')),
            BookKey::Stay
        ));
        assert!(matches!(
            key(&mut book, &s, KeyCode::Char('m')),
            BookKey::Compose(a) if a == "Sam Roe <sam@exmaple.com>"
        ));
        assert!(matches!(
            key(&mut book, &s, KeyCode::Char('a')),
            BookKey::Ask(Ask::Line { prefill, .. }) if prefill == "sam"
        ));
        let BookKey::Prompt(Prompt::Key { label, kind, .. }) =
            key(&mut book, &s, KeyCode::Char('d'))
        else {
            panic!("d asks");
        };
        assert_eq!(label, "Forget sam@exmaple.com? (y/n): ");
        let KeyKind::Forget(what) = kind else {
            panic!("a forget question");
        };
        assert!(!answer_forget(&what, KeyCode::Enter, &mut s), "Enter is no");
        assert!(answer_forget(&what, KeyCode::Char('y'), &mut s));
        book.refresh(&s);
        assert_eq!(book.entries.len(), 1);
        assert_eq!(book.sel, 0, "the cursor on what is left");
        let BookKey::Prompt(Prompt::Key { label, kind, .. }) =
            key(&mut book, &s, KeyCode::Char('d'))
        else {
            panic!("d asks");
        };
        assert_eq!(label, "Remove alias jane? (y/n): ");
        let KeyKind::Forget(what) = kind else {
            panic!("a forget question");
        };
        assert!(answer_forget(&what, KeyCode::Char('y'), &mut s));
        book.refresh(&s);
        // Jane is still in the history: no longer an alias.
        assert_eq!(book.row(0), "Jane Doe <jane@example.com>  (3 sent)");
        assert!(matches!(
            key(&mut book, &s, KeyCode::Char('q')),
            BookKey::Close
        ));
    }

    /// R136: a query_command answer stays in the book read again,
    /// without the command running again, and d cannot take it away.
    #[test]
    fn a_query_answer_is_kept_and_not_forgotten() {
        let (dir, mut s) = session(1);
        // Never the user's own alias file.
        s.config.mail.alias_file = Some(dir.path().join("aliases").display().to_string());
        let ran = dir.path().join("ran");
        s.config.mail.query_command = Some(format!(
            "echo x >> {}; printf 'found\\nq@example.com\\tQ Person\\n'",
            ran.display()
        ));
        let mut book = Book::open(&s, "q").unwrap();
        assert_eq!(book.row(0), "Q Person <q@example.com>  (query)");
        book.refresh(&s);
        assert_eq!(book.entries.len(), 1);
        assert_eq!(std::fs::read_to_string(&ran).unwrap().lines().count(), 1);
        assert!(matches!(
            key(&mut book, &s, KeyCode::Char('d')),
            BookKey::Say(_)
        ));
    }
}
