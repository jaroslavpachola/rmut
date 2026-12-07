//! The address history (R130): whom the user writes to, learned from
//! the mail they send and never from mail that comes in, so that Tab
//! at an address prompt finds a person by any part of their name or
//! address without an alias made first.
//!
//! One file, `addresses` in rmut's data directory, plain text with one
//! address per line: `address<TAB>name<TAB>times written to<TAB>last
//! used` (Unix seconds). It is bounded ([`MAX_ENTRIES`] lines, names
//! and addresses of a bounded length) and replaced whole, readable by
//! the user alone. Two rmut processes sending at the same moment may
//! lose one of the two records (each reads, adds and writes back);
//! nothing worse, as the file is only ever replaced whole.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The most addresses kept: past it the least used go first.
pub const MAX_ENTRIES: usize = 2000;
/// The longest address kept (RFC 5321's path limit); longer ones are
/// not addresses anyone types.
const MAX_ADDR: usize = 254;
/// The longest name kept, in characters; a longer one is cut.
const MAX_NAME: usize = 120;
/// The most of the file read: far past what [`MAX_ENTRIES`] lines
/// take, so a file grown by something else cannot be read whole.
const MAX_FILE: u64 = 4 << 20;

/// The history file under a data directory.
pub fn path_in(data_base: &Path) -> PathBuf {
    data_base.join("addresses")
}

/// One address written to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The bare address, as it was written.
    pub addr: String,
    /// The display name last written with it; empty when none.
    pub name: String,
    /// How many messages went to it.
    pub count: u32,
    /// When it was last written to, Unix seconds.
    pub last: i64,
}

impl Entry {
    /// The address as it goes into a To line: `Name <addr>`, the name
    /// quoted when it holds a character with a meaning there (a comma
    /// would split it in two).
    pub fn mailbox(&self) -> String {
        mailbox(&self.name, &self.addr)
    }

    /// Frequent and recent first: the count, halved for every 90 days
    /// since it was last used, so last month's correspondent outranks
    /// one written to often years ago.
    fn score(&self, now: i64) -> f64 {
        let days = (now.saturating_sub(self.last)).max(0) as f64 / 86_400.0;
        f64::from(self.count) * 0.5f64.powf(days / 90.0)
    }
}

/// `Name <addr>`, or the bare address when there is no name; a name
/// with a special character is quoted (RFC 5322's specials).
pub fn mailbox(name: &str, addr: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return addr.to_string();
    }
    match name.contains(|c| "()<>[]:;@\\,.\"".contains(c)) {
        true => {
            let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\" <{addr}>")
        }
        false => format!("{name} <{addr}>"),
    }
}

/// The address history, most used first once [`History::ranked`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    entries: Vec<Entry>,
}

impl History {
    /// The file's text: a malformed line is skipped, an address seen
    /// twice keeps its first line, and no more than [`MAX_ENTRIES`]
    /// lines are taken.
    pub fn parse(text: &str) -> History {
        let mut history = History::default();
        for line in text.lines() {
            if history.entries.len() >= MAX_ENTRIES {
                break;
            }
            let mut fields = line.split('\t');
            let (Some(addr), Some(name), Some(count), Some(last)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let (Ok(count), Ok(last)) = (count.trim().parse(), last.trim().parse()) else {
                continue;
            };
            let Some(addr) = clean_addr(addr) else {
                continue;
            };
            if history.find(&addr).is_some() {
                continue;
            }
            history.entries.push(Entry {
                addr,
                name: clean_name(name),
                count,
                last,
            });
        }
        history
    }

    /// The history at `path`; empty when there is none (or it cannot
    /// be read: the history is a convenience, never a reason to fail).
    pub fn load(path: &Path) -> History {
        use std::io::Read as _;
        let mut text = String::new();
        match std::fs::File::open(path) {
            Ok(file) => {
                let _ = file.take(MAX_FILE).read_to_string(&mut text);
                History::parse(&text)
            }
            Err(_) => History::default(),
        }
    }

    /// The file's text, most used first.
    pub fn to_text(&self, now: i64) -> String {
        let mut out = String::new();
        for e in self.ranked(now) {
            let _ = writeln!(out, "{}\t{}\t{}\t{}", e.addr, e.name, e.count, e.last);
        }
        out
    }

    /// Replace the file at `path` with this history, readable by the
    /// user alone.
    pub fn save(&self, path: &Path, now: i64) -> anyhow::Result<()> {
        crate::scratch::save_private(path, self.to_text(now).as_bytes())
    }

    /// Every address, most used first.
    pub fn ranked(&self, now: i64) -> Vec<&Entry> {
        let mut out: Vec<&Entry> = self.entries.iter().collect();
        out.sort_by(|a, b| {
            b.score(now)
                .total_cmp(&a.score(now))
                .then(b.last.cmp(&a.last))
                .then(a.addr.cmp(&b.addr))
        });
        out
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entry for an address, any case.
    pub fn find(&self, addr: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|e| e.addr.eq_ignore_ascii_case(addr.trim()))
    }

    /// One more message to `addr`, sent at `now`. A name given
    /// replaces the one kept; an empty one keeps it. An address that
    /// cannot be one (empty, too long, no `@`) is ignored.
    pub fn record(&mut self, name: &str, addr: &str, now: i64) {
        self.merge(name, addr, 1, now, false);
    }

    /// What an old message says, as a floor rather than one more:
    /// the count becomes at least `count` and the last use at least
    /// `last`, so learning the same folder twice counts nothing twice.
    pub fn floor(&mut self, name: &str, addr: &str, count: u32, last: i64) {
        self.merge(name, addr, count, last, true);
    }

    fn merge(&mut self, name: &str, addr: &str, count: u32, last: i64, floor: bool) {
        let Some(addr) = clean_addr(addr) else {
            return;
        };
        let name = clean_name(name);
        match self
            .entries
            .iter_mut()
            .find(|e| e.addr.eq_ignore_ascii_case(&addr))
        {
            Some(e) => {
                e.count = match floor {
                    true => e.count.max(count),
                    false => e.count.saturating_add(count),
                };
                // A newer message's name wins; an older one only
                // fills a name that is missing.
                if !name.is_empty() && (last >= e.last || e.name.is_empty()) {
                    e.name = name;
                }
                e.last = e.last.max(last);
            }
            None => self.entries.push(Entry {
                addr,
                name,
                count,
                last,
            }),
        }
        if self.entries.len() > MAX_ENTRIES {
            // The least used goes: ranked by the newest use there is,
            // which is the best "now" the history knows.
            let now = self.entries.iter().map(|e| e.last).max().unwrap_or(0);
            let keep: Vec<Entry> = self
                .ranked(now)
                .into_iter()
                .take(MAX_ENTRIES)
                .cloned()
                .collect();
            self.entries = keep;
        }
    }

    /// Forget an address; whether it was there.
    pub fn forget(&mut self, addr: &str) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|e| !e.addr.eq_ignore_ascii_case(addr.trim()));
        self.entries.len() != before
    }

    /// The addresses `word` begins a word of (in the name or the
    /// address, accents and case aside), most used first.
    pub fn matching(&self, word: &str, now: i64) -> Vec<&Entry> {
        self.ranked(now)
            .into_iter()
            .filter(|e| word_starts(&e.name, word) || word_starts(&e.addr, word))
            .collect()
    }
}

fn clean_addr(addr: &str) -> Option<String> {
    let addr = addr.trim();
    let ok = !addr.is_empty()
        && addr.len() <= MAX_ADDR
        && addr.contains('@')
        && !addr.contains(|c: char| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c));
    ok.then(|| addr.to_string())
}

fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_NAME)
        .collect();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `word` begins a word of `text`: at its start, or after a
/// character that is not a letter or digit ("nov" in "Petr Novák",
/// "petr@" and "example" in "petr@example.com"). Case and accents do
/// not count ("nova" finds Novák); an empty word begins nothing.
pub fn word_starts(text: &str, word: &str) -> bool {
    let word = fold(word.trim());
    if word.is_empty() {
        return false;
    }
    let text = fold(text);
    let mut prev_alnum = false;
    for (at, c) in text.char_indices() {
        if !prev_alnum && text[at..].starts_with(&word) {
            return true;
        }
        prev_alnum = c.is_alphanumeric();
    }
    false
}

/// Lower case with the accents of the Latin alphabets taken off: "Novák"
/// and "Šťastný" read as "novak" and "stastny". A table of the
/// letters used across Europe, no Unicode decomposition: what it does
/// not know stays as it is.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => out.push('c'),
            'ď' | 'đ' => out.push('d'),
            'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ğ' | 'ĝ' | 'ġ' | 'ģ' => out.push('g'),
            'ĥ' | 'ħ' => out.push('h'),
            'í' | 'ì' | 'î' | 'ï' | 'ī' | 'ĭ' | 'į' | 'ı' => out.push('i'),
            'ĵ' => out.push('j'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ō' | 'ŏ' | 'ő' => out.push('o'),
            'ŕ' | 'ŗ' | 'ř' => out.push('r'),
            'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => out.push('s'),
            'ß' => out.push_str("ss"),
            'ţ' | 'ť' | 'ŧ' | 'ț' => out.push('t'),
            'ú' | 'ù' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'ŵ' => out.push('w'),
            'ý' | 'ÿ' | 'ŷ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            other => out.push(other),
        }
    }
    out
}

/// The To, Cc and Bcc of a message as it was sent, names decoded:
/// what the history learns from it.
pub fn recipients(text: &[u8]) -> Vec<(String, String)> {
    header_mailboxes(text, &["to", "cc", "bcc"])
}

/// Every (name, address) in the message's headers of these names, in
/// the order they come, names decoded. Parsed before decoding: an
/// encoded name may hold a comma ("Novák, Petr"), which decoded first
/// would split the address in two.
pub fn header_mailboxes(text: &[u8], names: &[&str]) -> Vec<(String, String)> {
    let Ok((headers, _)) = mailparse::parse_headers(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for name in names {
        for header in &headers {
            if !header.get_key().eq_ignore_ascii_case(name) {
                continue;
            }
            let Ok(list) = mailparse::addrparse_header(header) else {
                continue;
            };
            for addr in list.into_inner() {
                let singles = match addr {
                    mailparse::MailAddr::Single(single) => vec![single],
                    mailparse::MailAddr::Group(group) => group.addrs,
                };
                for single in singles {
                    out.push((single.display_name.unwrap_or_default(), single.addr));
                }
            }
        }
    }
    out
}

/// Seconds since the epoch, now.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;

    #[test]
    fn a_word_begins_anywhere_a_word_does() {
        assert!(word_starts("Petr Novák", "nov"));
        assert!(word_starts("Petr Novák", "NOVA"), "accents and case aside");
        assert!(word_starts("Petr Novák", "petr n"));
        assert!(word_starts("petr@example.com", "petr@"));
        assert!(word_starts("petr@example.com", "exa"));
        assert!(word_starts("jan.svoboda@example.com", "svo"));
        assert!(!word_starts("Petr Novák", "etr"), "not inside a word");
        assert!(!word_starts("Petr Novák", ""));
        assert!(word_starts("Šťastný", "stast"));
        assert_eq!(fold("Straße Ærø Ж"), "strasse aero ж");
    }

    #[test]
    fn a_send_counts_and_the_name_follows() {
        let mut h = History::default();
        h.record("Jane Doe", "jane@example.com", 10 * DAY);
        h.record("", "JANE@example.com", 11 * DAY);
        h.record("Sam", "sam@example.com", 11 * DAY);
        let jane = h.find("jane@example.com").unwrap();
        assert_eq!(
            (jane.count, jane.name.as_str(), jane.last),
            (2, "Jane Doe", 11 * DAY)
        );
        h.record("Jane D.", "jane@example.com", 12 * DAY);
        assert_eq!(h.find("jane@example.com").unwrap().name, "Jane D.");
        // Not addresses: nothing kept.
        for bad in ["", "no-at-sign", "two words@example.com", "a<b@example.com"] {
            h.record("x", bad, 0);
        }
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn learning_twice_counts_nothing_twice() {
        let mut h = History::default();
        h.record("Jane", "jane@example.com", 30 * DAY);
        h.floor("Jane Old", "jane@example.com", 3, 5 * DAY);
        h.floor("Jane Old", "jane@example.com", 3, 5 * DAY);
        let jane = h.find("jane@example.com").unwrap();
        assert_eq!((jane.count, jane.last), (3, 30 * DAY));
        assert_eq!(jane.name, "Jane", "an older message's name loses");
        h.floor("Sam", "sam@example.com", 2, 5 * DAY);
        h.floor("Sam", "sam@example.com", 2, 5 * DAY);
        assert_eq!(h.find("sam@example.com").unwrap().count, 2);
    }

    #[test]
    fn frequent_and_recent_come_first() {
        let now = 1000 * DAY;
        let mut h = History::default();
        // Often, but years ago.
        h.floor("Old Friend", "old@example.com", 40, now - 800 * DAY);
        // Twice, last week.
        h.floor("New Colleague", "new@example.com", 2, now - 7 * DAY);
        // Once, today.
        h.floor("Once", "once@example.com", 1, now);
        let order: Vec<&str> = h.ranked(now).iter().map(|e| e.addr.as_str()).collect();
        assert_eq!(
            order,
            ["new@example.com", "once@example.com", "old@example.com"]
        );
        let found: Vec<&str> = h
            .matching("o", now)
            .iter()
            .map(|e| e.addr.as_str())
            .collect();
        assert_eq!(found, ["once@example.com", "old@example.com"]);
    }

    #[test]
    fn the_file_round_trips_and_is_bounded() {
        let now = 100 * DAY;
        let mut h = History::default();
        h.record("Novák, Petr", "petr@example.com", now);
        h.record("Tab\there", "tab@example.com", now);
        let text = h.to_text(now);
        let back = History::parse(&text);
        assert_eq!(back, {
            let mut sorted = History::default();
            for e in h.ranked(now) {
                sorted.entries.push(e.clone());
            }
            sorted
        });
        assert_eq!(back.find("tab@example.com").unwrap().name, "Tab here");
        // Junk lines are skipped, a repeated address keeps its first.
        let junk = "x\n\njane@example.com\tJane\t2\t5\njane@example.com\tOther\t9\t9\nbad\tline\tnot\tnumbers\n";
        let parsed = History::parse(junk);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed.find("jane@example.com").unwrap().count, 2);
        // Never more than MAX_ENTRIES: the least used go.
        let mut big = History::default();
        for i in 0..MAX_ENTRIES + 5 {
            big.floor("", &format!("p{i}@example.com"), 1 + u32::from(i < 5), now);
        }
        assert_eq!(big.len(), MAX_ENTRIES);
        assert!(big.find("p0@example.com").is_some(), "the most used stay");
        let long = "n".repeat(500);
        big.record(&long, "p0@example.com", now);
        assert_eq!(
            big.find("p0@example.com").unwrap().name.chars().count(),
            MAX_NAME
        );
    }

    #[test]
    fn a_name_with_a_comma_is_quoted() {
        assert_eq!(
            mailbox("Novák, Petr", "petr@example.com"),
            "\"Novák, Petr\" <petr@example.com>"
        );
        assert_eq!(
            mailbox("Jane Doe", "jane@example.com"),
            "Jane Doe <jane@example.com>"
        );
        assert_eq!(mailbox(" ", "jane@example.com"), "jane@example.com");
    }

    #[test]
    fn the_recipients_of_a_sent_message() {
        let text = b"From: me@example.com\nTo: Jane Doe <jane@example.com>, sam@example.com\nCc: =?utf-8?q?Petr_Nov=C3=A1k?= <petr@example.com>, \"=?utf-8?q?Nov=C3=A1k=2C_Petr?=\" <pn@example.com>\nBcc: alex@example.com\nSubject: hi\n\nbody\nTo: not@example.com\n";
        assert_eq!(
            recipients(text),
            [
                ("Jane Doe".to_string(), "jane@example.com".to_string()),
                (String::new(), "sam@example.com".into()),
                ("Petr Novák".into(), "petr@example.com".into()),
                ("Novák, Petr".into(), "pn@example.com".into()),
                (String::new(), "alex@example.com".into()),
            ]
        );
    }
}
