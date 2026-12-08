//! The quick filter bar: a few words and toggles that narrow the
//! index as they are typed, the way a desktop mail client's list
//! does. Underneath it is mutt's limit: the bar writes a pattern, and
//! a limit the user set with `l` stays under it. Nothing in here
//! draws; the window paints the bar and feeds it keys.

use crate::{KeyCode, KeyEvent, KeyModifiers};

/// What is typed and toggled.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct QuickFilter {
    /// Words, each matched in the sender, the recipients or the
    /// subject; all of them must match.
    pub text: String,
    /// Only unread mail (`~U`).
    pub unread: bool,
    /// Only flagged mail (`~F`).
    pub flagged: bool,
    /// Only mail addressed to me (`~p`).
    pub to_me: bool,
    /// Only mail with attachments (`~X 1-`, R144).
    pub attachments: bool,
    /// The words are looked for in the body too (`~b`, R144); on
    /// IMAP that is a server search per word, so the window waits
    /// for typing to pause before it asks.
    pub body: bool,
}

/// What a key did to the bar while it had the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickKey {
    /// The filter changed: apply it again.
    Changed,
    /// Back to the list, the filter kept (Enter, Down, Tab).
    Leave,
    /// Back to the list, the filter emptied (Esc on an empty bar, or
    /// Esc twice).
    Clear,
    /// Nothing happened.
    Ignored,
}

impl QuickFilter {
    /// Nothing typed and nothing toggled: the bar filters nothing.
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
            && !self.unread
            && !self.flagged
            && !self.to_me
            && !self.attachments
    }

    /// The bar as a limit pattern, or None when it filters nothing.
    /// Each word is a literal, not a regex, as it is typed into a
    /// search box: `c++` is three characters.
    pub fn pattern(&self) -> Option<String> {
        let mut terms: Vec<String> = self
            .text
            .split_whitespace()
            .map(|word| {
                let w = literal(word);
                match self.body {
                    true => format!("(~L {w} | ~s {w} | ~b {w})"),
                    false => format!("(~L {w} | ~s {w})"),
                }
            })
            .collect();
        for (on, term) in [
            (self.unread, "~U"),
            (self.flagged, "~F"),
            (self.to_me, "~p"),
            (self.attachments, "~X 1-"),
        ] {
            if on {
                terms.push(term.to_string());
            }
        }
        (!terms.is_empty()).then(|| terms.join(" "))
    }

    /// The limit to set: the bar's pattern under a limit already in
    /// place (`l`'s, kept as it was typed), either alone, or none.
    pub fn limit_over(&self, base: Option<&str>) -> Option<String> {
        let base = base.map(str::trim).filter(|b| !b.is_empty() && *b != "all");
        match (base, self.pattern()) {
            (None, None) => None,
            (Some(base), None) => Some(base.to_string()),
            (None, Some(own)) => Some(own),
            (Some(base), Some(own)) => Some(format!("({base}) {own}")),
        }
    }

    /// A key while the bar has the keyboard: letters type, Backspace
    /// and Ctrl+U take back, Esc empties the text (and on an empty
    /// one leaves), Enter, Down and Tab go back to the list.
    pub fn key(&mut self, key: KeyEvent) -> QuickKey {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Esc, or Ctrl+G as at every rmut prompt.
        if key.code == KeyCode::Esc || (ctrl && key.code == KeyCode::Char('g')) {
            return match self.text.is_empty() {
                true => {
                    *self = QuickFilter::default();
                    QuickKey::Clear
                }
                false => {
                    self.text.clear();
                    QuickKey::Changed
                }
            };
        }
        match key.code {
            KeyCode::Enter | KeyCode::Down | KeyCode::Tab => QuickKey::Leave,
            KeyCode::Backspace => match self.text.pop() {
                Some(_) => QuickKey::Changed,
                None => QuickKey::Ignored,
            },
            KeyCode::Char('u') if ctrl => match self.text.is_empty() {
                true => QuickKey::Ignored,
                false => {
                    self.text.clear();
                    QuickKey::Changed
                }
            },
            KeyCode::Char(c) if !ctrl && !key.modifiers.contains(KeyModifiers::ALT) => {
                self.text.push(c);
                QuickKey::Changed
            }
            _ => QuickKey::Ignored,
        }
    }

    /// A paste while the bar has the keyboard: the clipboard's text as
    /// one line, put at the end of what is typed. Whether it was cut
    /// short ([`crate::editor::PASTE_MAX`]).
    pub fn paste(&mut self, raw: &str) -> bool {
        let (line, cut_short) = crate::editor::paste_line(raw, false);
        self.text.push_str(&line);
        cut_short
    }
}

/// A word as a pattern argument that matches itself: the regex
/// characters escaped, and quotes spelled as their hex codes, since a
/// quoted argument has no escape of its own.
pub fn literal(word: &str) -> String {
    let mut out = String::from("\"");
    for c in word.chars() {
        match c {
            '"' => out.push_str("\\x22"),
            '\'' => out.push_str("\\x27"),
            c if r"\.+*?()|[]{}^$#&-~".contains(c) => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn a_paste_types_into_the_bar() {
        let mut f = QuickFilter {
            text: "lunch ".into(),
            ..QuickFilter::default()
        };
        assert!(!f.paste("sam@example.com\n"));
        assert_eq!(f.text, "lunch sam@example.com");
        assert!(!f.paste("\n budget\nplans "));
        assert_eq!(f.text, "lunch sam@example.combudget plans");
    }

    #[test]
    fn words_and_toggles_make_one_pattern() {
        let mut f = QuickFilter::default();
        assert_eq!(f.pattern(), None);
        assert!(f.is_empty());
        f.text = "  lunch  sam ".into();
        assert_eq!(
            f.pattern().as_deref(),
            Some("(~L \"lunch\" | ~s \"lunch\") (~L \"sam\" | ~s \"sam\")")
        );
        f.text.clear();
        f.unread = true;
        f.to_me = true;
        assert_eq!(f.pattern().as_deref(), Some("~U ~p"));
        f.flagged = true;
        assert_eq!(f.pattern().as_deref(), Some("~U ~F ~p"));
        // R144: attachments, and the words in the body too.
        let mut f = QuickFilter {
            attachments: true,
            ..Default::default()
        };
        assert!(!f.is_empty());
        assert_eq!(f.pattern().as_deref(), Some("~X 1-"));
        f.attachments = false;
        f.body = true;
        assert!(f.is_empty(), "the body toggle alone filters nothing");
        f.text = "lunch".into();
        assert_eq!(
            f.pattern().as_deref(),
            Some("(~L \"lunch\" | ~s \"lunch\" | ~b \"lunch\")")
        );
        assert!(rmut_core::pattern::parse(&f.pattern().unwrap()).is_ok());
    }

    #[test]
    fn a_typed_word_matches_itself() {
        let envelope = |subject: &str| rmut_core::message::Envelope {
            file: rmut_core::maildir::MailFile {
                path: "/nonexistent".into(),
                is_new: false,
                flags: Default::default(),
                size: 0,
            },
            from: "Jane".into(),
            from_full: "Jane <jane@example.com>".into(),
            subject: subject.into(),
            date: 0,
            msg_id: None,
            references: vec![],
            tagged: false,
            to: vec![],
            cc: vec![],
            lines: None,
            list: None,
            label: None,
            broken: false,
            attachments: false,
        };
        for (word, hit, miss) in [
            ("c++", "about c++ today", "about c today"),
            ("a.b", "see a.b", "see axb"),
            ("it's", "it's here", "its here"),
            ("\"x\"", "say \"x\" now", "say x now"),
            ("[draft]", "cost [draft]", "cost draft"),
            ("re-org", "the re-org plan", "the reorg plan"),
            ("a~b&c#", "x a~b&c# y", "x ab&c y"),
        ] {
            let f = QuickFilter {
                text: word.into(),
                ..Default::default()
            };
            let patterns = rmut_core::pattern::parse(&f.pattern().unwrap())
                .unwrap_or_else(|e| panic!("{word}: {e}"));
            let matches = |s: &str| rmut_core::pattern::matches(&patterns, &envelope(s), &[]);
            assert!(matches(hit), "{word} finds {hit}");
            assert!(!matches(miss), "{word} passes over {miss}");
        }
    }

    #[test]
    fn the_bar_narrows_a_limit_already_set() {
        let f = QuickFilter {
            unread: true,
            ..Default::default()
        };
        assert_eq!(f.limit_over(None).as_deref(), Some("~U"));
        assert_eq!(f.limit_over(Some("all")).as_deref(), Some("~U"));
        assert_eq!(
            f.limit_over(Some("~d <1w | ~F")).as_deref(),
            Some("(~d <1w | ~F) ~U")
        );
        let empty = QuickFilter::default();
        assert_eq!(empty.limit_over(Some("~F")).as_deref(), Some("~F"));
        assert_eq!(empty.limit_over(None), None);
    }

    #[test]
    fn keys_type_take_back_and_leave() {
        let mut f = QuickFilter::default();
        for c in "lun".chars() {
            assert_eq!(f.key(key(KeyCode::Char(c))), QuickKey::Changed);
        }
        assert_eq!(f.key(key(KeyCode::Backspace)), QuickKey::Changed);
        assert_eq!(f.text, "lu");
        assert_eq!(f.key(key(KeyCode::Enter)), QuickKey::Leave);
        assert_eq!(f.text, "lu", "Enter keeps the filter");
        // Esc empties the text first, then leaves with the toggles off.
        f.unread = true;
        assert_eq!(f.key(key(KeyCode::Esc)), QuickKey::Changed);
        assert_eq!(f.text, "");
        assert!(f.unread);
        assert_eq!(f.key(key(KeyCode::Esc)), QuickKey::Clear);
        assert!(f.is_empty());
        // A key with Control or Alt is not typed.
        let ctrl_x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL);
        assert_eq!(f.key(ctrl_x), QuickKey::Ignored);
        assert_eq!(f.key(key(KeyCode::Backspace)), QuickKey::Ignored);
    }
}
