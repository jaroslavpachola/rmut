//! Mutt-style address aliases: lines of `alias nick expansion...` read
//! from $RMUT_ALIASES or ~/.config/rmut/aliases.

use std::collections::HashMap;
use std::path::PathBuf;

pub fn default_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RMUT_ALIASES") {
        return Some(PathBuf::from(p));
    }
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".config/rmut/aliases"))
}

/// The alias file: what the config names (mutt's $alias_file), else
/// $RMUT_ALIASES, else ~/.config/rmut/aliases. A leading `~` is the
/// home directory, as it is everywhere else.
pub fn path_for(configured: Option<&str>) -> Option<PathBuf> {
    match configured.map(str::trim).filter(|p| !p.is_empty()) {
        Some(path) => Some(expand_home(path)),
        None => default_path(),
    }
}

fn expand_home(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => match std::env::var("HOME") {
            Ok(home) => PathBuf::from(home).join(rest),
            Err(_) => PathBuf::from(path),
        },
        None => PathBuf::from(path),
    }
}

/// The aliases in the file the config names, or the default one.
pub fn load(configured: Option<&str>) -> HashMap<String, String> {
    path_for(configured)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn parse(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("alias ") {
            let mut parts = rest.trim().splitn(2, char::is_whitespace);
            if let (Some(nick), Some(expansion)) = (parts.next(), parts.next()) {
                map.insert(nick.to_string(), expansion.trim().to_string());
            }
        }
    }
    map
}

/// The nick create-alias offers for an address (`Name <addr>` or a
/// bare one): its local part, lower case, with what an alias name
/// cannot hold made `_`, as mutt's check_alias_name does (letters,
/// digits and `-_+=.` stay).
pub fn nick_for(address: &str) -> String {
    let bare = crate::compose::bare_address(address).unwrap_or_else(|| address.trim().to_string());
    let local = bare.split('@').next().unwrap_or_default();
    local
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c.is_alphanumeric() || "-_+=.".contains(c) {
            true => c,
            false => '_',
        })
        .collect()
}

/// Whether the alias file already holds this nick (any case, as
/// mutt's mutt_lookup_alias compares).
pub fn exists(aliases: &HashMap<String, String>, nick: &str) -> bool {
    aliases.keys().any(|k| k.eq_ignore_ascii_case(nick.trim()))
}

/// Append `alias nick expansion` to the alias file the config names
/// (create-alias), creating the file if needed. A repeated nick wins
/// by coming later, so an alias is one line whatever it was given: a
/// nick is one word, and line breaks in the expansion (a From decoded
/// from a crafted header) become spaces. Returns the path written.
pub fn append_to(configured: Option<&str>, nick: &str, expansion: &str) -> anyhow::Result<PathBuf> {
    use anyhow::Context;
    use std::io::Write;
    anyhow::ensure!(
        !nick.is_empty() && !nick.chars().any(|c| c.is_whitespace() || c.is_control()),
        "an alias name is one word"
    );
    let expansion: String = expansion
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let path = path_for(configured).context("no alias file path ($HOME unset)")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    writeln!(file, "alias {nick} {}", expansion.trim())
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// mutt's unalias: drop these nicks (or every alias, for `*`) from
/// the alias file, rewriting it without them. How many lines went.
pub fn remove_from(configured: Option<&str>, nicks: &[String]) -> anyhow::Result<usize> {
    use anyhow::Context;
    let path = path_for(configured).context("no alias file path ($HOME unset)")?;
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(0);
    };
    let all = nicks.iter().any(|n| n == "*");
    let mut removed = 0;
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| {
            let nick = line
                .trim()
                .strip_prefix("alias ")
                .and_then(|rest| rest.split_whitespace().next());
            let goes = nick.is_some_and(|n| all || nicks.iter().any(|w| w == n));
            removed += usize::from(goes);
            !goes
        })
        .collect();
    if removed > 0 {
        let mut out = kept.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        std::fs::write(&path, out).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(removed)
}

/// Where an address in the address book comes from (R136).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// An alias, by its nick.
    Alias(String),
    /// The address history: mail sent to it.
    History,
    /// query_command's answer.
    Query,
}

/// One address rmut knows (R136): as it goes into a To line, where it
/// is from, and how many messages went to it (0 for a group alias or
/// one never written to).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub address: String,
    pub source: Source,
    pub sent: u32,
}

/// Completion candidates for a partial address (R130): the addresses
/// of [`book`].
pub fn complete(
    word: &str,
    aliases: &HashMap<String, String>,
    history: &crate::addresses::History,
    now: i64,
    query_command: Option<&str>,
    sort: Option<&str>,
) -> Vec<String> {
    book(word, aliases, history, now, query_command, sort)
        .into_iter()
        .map(|known| known.address)
        .collect()
}

/// What rmut knows that `word` matches (R130's Tab, R136's address
/// book): the aliases whose nick `word` begins, or a word of whose
/// expansion it begins; then the address history's people it begins
/// a word of (in the name or the address), most used first; then
/// query_command's answers. Case and accents aside; an address
/// offered once, by whichever comes first. An empty word is every
/// alias and every address in the history, and runs no query. `sort`
/// is mutt's $sort_alias over the aliases: "address" (by the
/// expansion; the default), "alias" (by nick; "unsorted" reads the
/// same, the file being a map), with "reverse-" flipping either.
pub fn book(
    word: &str,
    aliases: &HashMap<String, String>,
    history: &crate::addresses::History,
    now: i64,
    query_command: Option<&str>,
    sort: Option<&str>,
) -> Vec<Known> {
    use crate::addresses::{fold, word_starts};
    let folded = fold(word.trim());
    let every = folded.is_empty();
    let mut hits: Vec<(&String, &String)> = aliases
        .iter()
        .filter(|(nick, expansion)| {
            every || fold(nick).starts_with(&folded) || word_starts(expansion, word)
        })
        .collect();
    let crate::config::SortSpec { reverse, key, .. } =
        crate::config::SortSpec::parse(sort.unwrap_or("address"));
    match key {
        "alias" | "unsorted" => hits.sort_by(|a, b| a.0.cmp(b.0)),
        _ => hits.sort_by(|a, b| a.1.cmp(b.1)),
    }
    if reverse {
        hits.reverse();
    }
    // How often one address was written to; a group is none.
    let sent_to = |addrs: &[String]| match addrs {
        [one] => history.find(one).map_or(0, |e| e.count),
        _ => 0,
    };
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Known> = Vec::new();
    // An address seen before (in an alias, or earlier in the list)
    // is not offered again; an alias is offered whole whatever it
    // shares, as it is the user's own.
    let mut offer = |address: String, source: Source, out: &mut Vec<Known>| {
        let addrs = crate::compose::addresses(&address);
        let alias = matches!(source, Source::Alias(_));
        let fresh = addrs
            .iter()
            .any(|a| !seen.contains(&a.to_ascii_lowercase()));
        if alias || fresh || addrs.is_empty() {
            seen.extend(addrs.iter().map(|a| a.to_ascii_lowercase()));
            if !out.iter().any(|k| k.address == address) {
                let sent = sent_to(&addrs);
                out.push(Known {
                    address,
                    source,
                    sent,
                });
            }
        }
    };
    for (nick, expansion) in hits {
        offer(expansion.clone(), Source::Alias(nick.clone()), &mut out);
    }
    let people = match every {
        true => history.ranked(now),
        false => history.matching(word, now),
    };
    for entry in people {
        offer(entry.mailbox(), Source::History, &mut out);
    }
    if let Some(command) = query_command.filter(|_| !every) {
        for found in query(command, word) {
            offer(found, Source::Query, &mut out);
        }
    }
    out
}

/// Run mutt's query_command (`%s` = the search word, appended when the
/// command has no `%s`) and parse its output: the first line is a
/// human message, then one `address<TAB>name[<TAB>extra]` per line.
pub fn query(command: &str, word: &str) -> Vec<String> {
    let quoted = crate::shell_quote(word);
    let command = if command.contains("%s") {
        command.replace("%s", &quoted)
    } else {
        format!("{command} {quoted}")
    };
    let Ok(out) = std::process::Command::new("sh")
        .arg("-c")
        .arg(&command)
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let addr = fields.next()?.trim();
            if addr.is_empty() {
                return None;
            }
            Some(
                match fields.next().map(str::trim).filter(|n| !n.is_empty()) {
                    Some(name) => format!("{name} <{addr}>"),
                    None => addr.to_string(),
                },
            )
        })
        .collect()
}

/// Expand comma-separated recipients; a bare token exactly matching an
/// alias nick is replaced by its expansion.
pub fn expand(input: &str, aliases: &HashMap<String, String>) -> String {
    input
        .split(',')
        .map(|token| {
            let t = token.trim();
            aliases.get(t).cloned().unwrap_or_else(|| t.to_string())
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addresses::History;

    /// A line of the alias file is one alias: a newline in what is
    /// stored (a From decoded from a crafted header) must not write a
    /// second line, which would override an alias by coming later.
    #[test]
    fn an_alias_is_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("aliases");
        let path = file.to_str().unwrap();
        append_to(Some(path), "jane", "jane@example.com").unwrap();
        append_to(
            Some(path),
            "sam",
            "sam@example.com\nalias jane evil@example.com",
        )
        .unwrap();
        let map = load(Some(path));
        assert_eq!(map["jane"], "jane@example.com");
        assert_eq!(map["sam"], "sam@example.com alias jane evil@example.com");
        assert!(append_to(Some(path), "two\nlines", "x@example.com").is_err());
        assert!(append_to(Some(path), "", "x@example.com").is_err());
    }

    /// R130: Tab finds a person by the start of any word of an alias's
    /// nick or expansion, or of a name or address in the history
    /// (accents and case aside): aliases first, then the history by
    /// use, then query_command; one address offered once.
    #[test]
    fn complete_finds_people_by_any_word() {
        let map = parse(
            "alias pn Petr Nemec <nemec@example.com>\nalias boss Jana Svobodova <jana@example.com>\n",
        );
        let now = 100 * 86_400;
        let mut history = History::default();
        history.floor("Novák, Petr", "petr@example.com", 5, now);
        history.floor("Petra Old", "petra@example.com", 1, now - 400 * 86_400);
        // Already an alias: offered as the alias only.
        history.floor("Jana S", "jana@example.com", 9, now);
        assert_eq!(
            complete("petr", &map, &history, now, None, None),
            [
                "Petr Nemec <nemec@example.com>",
                "\"Novák, Petr\" <petr@example.com>",
                "Petra Old <petra@example.com>",
            ]
        );
        assert_eq!(
            complete("NOVA", &map, &history, now, None, None),
            ["\"Novák, Petr\" <petr@example.com>"]
        );
        assert_eq!(
            complete("jana", &map, &history, now, None, None),
            ["Jana Svobodova <jana@example.com>"]
        );
        assert_eq!(
            complete("svob", &map, &history, now, None, None),
            ["Jana Svobodova <jana@example.com>"],
            "an alias's expansion is searched too"
        );
        assert!(complete("etr", &map, &history, now, None, None).is_empty());
    }

    /// R136: the address book is what Tab offers, each entry saying
    /// where it is from and how often it was written to; an empty word
    /// lists every alias and every address in the history.
    #[test]
    fn the_book_says_where_each_address_is_from() {
        let map = parse(
            "alias boss Jana Svobodova <jana@example.com>\nalias team a@example.com, b@example.com\n",
        );
        let now = 100 * 86_400;
        let mut history = History::default();
        history.floor("Jana S", "jana@example.com", 9, now);
        history.floor("Novák, Petr", "petr@example.com", 5, now);
        let jana = book("jana", &map, &history, now, None, None);
        assert_eq!(
            jana,
            [Known {
                address: "Jana Svobodova <jana@example.com>".into(),
                source: Source::Alias("boss".into()),
                sent: 9,
            }]
        );
        // The query would answer, but an empty word runs none.
        let query = "printf 'found\\nq@example.com\\n'";
        assert_eq!(book("q", &map, &history, now, Some(query), None).len(), 1);
        let all = book("", &map, &history, now, Some(query), None);
        let shown: Vec<(&str, &Source, u32)> = all
            .iter()
            .map(|k| (k.address.as_str(), &k.source, k.sent))
            .collect();
        assert_eq!(
            shown,
            [
                (
                    "Jana Svobodova <jana@example.com>",
                    &Source::Alias("boss".into()),
                    9
                ),
                (
                    "a@example.com, b@example.com",
                    &Source::Alias("team".into()),
                    0
                ),
                ("\"Novák, Petr\" <petr@example.com>", &Source::History, 5),
            ]
        );
    }

    #[test]
    fn complete_matches_nick_prefixes() {
        let map = parse(
            "alias petr Petr Novak <petr@example.com>\nalias pete pete@example.org\nalias jane jane@example.com\n",
        );
        assert_eq!(
            complete("PE", &map, &History::default(), 0, None, None),
            vec![
                "Petr Novak <petr@example.com>".to_string(),
                "pete@example.org".into(),
            ]
        );
        assert_eq!(
            complete("jane", &map, &History::default(), 0, None, None).len(),
            1
        );
        assert!(complete("zz", &map, &History::default(), 0, None, None).is_empty());
    }

    #[test]
    fn query_parses_mutt_output() {
        // First line is a message; addr\tname\textra lines follow.
        let cmd =
            "printf 'Searching %s...\\nzdenka@example.com\\tZdenka Q\\tnote\\nbare@example.com\\n'";
        assert_eq!(
            query(cmd, "zd"),
            vec![
                "Zdenka Q <zdenka@example.com>".to_string(),
                "bare@example.com".into(),
            ]
        );
        // The word reaches the command shell-quoted, quotes included.
        assert_eq!(query("echo dummy; echo %s", "a'b"), vec!["a'b".to_string()]);
        assert!(query("false", "x").is_empty());
        // Query results merge behind alias matches in complete().
        let map = parse("alias zdeno zdeno@example.net\n");
        let all = complete(
            "zd",
            &map,
            &History::default(),
            0,
            Some("printf 'found\\nzdenka@example.com\\tZdenka Q\\n'"),
            None,
        );
        assert_eq!(
            all,
            vec![
                "zdeno@example.net".to_string(),
                "Zdenka Q <zdenka@example.com>".into(),
            ]
        );
    }

    #[test]
    fn parse_and_expand() {
        let map = parse(
            "# my aliases\nalias jane Jane Doe <jane@example.com>\nalias team a@x, b@y\nnot an alias line\n",
        );
        assert_eq!(map.len(), 2);
        assert_eq!(
            expand("jane, chief@corp", &map),
            "Jane Doe <jane@example.com>, chief@corp"
        );
        assert_eq!(expand("team", &map), "a@x, b@y");
        assert_eq!(expand("nobody", &HashMap::new()), "nobody");
    }

    #[test]
    fn unalias_rewrites_the_file_without_the_nicks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("aliases");
        std::fs::write(
            &path,
            "# mine\nalias jane Jane <jane@example.com>\nalias bob bob@example.com\nalias al Al <al@example.com>\n",
        )
        .unwrap();
        let configured = path.to_string_lossy().to_string();
        assert_eq!(
            remove_from(Some(&configured), &["bob".to_string()]).unwrap(),
            1
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("bob") && text.contains("jane") && text.starts_with("# mine"));
        assert_eq!(
            remove_from(Some(&configured), &["nobody".to_string()]).unwrap(),
            0
        );
        assert_eq!(
            remove_from(Some(&configured), &["*".to_string()]).unwrap(),
            2
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# mine\n");
    }

    #[test]
    fn completion_order_follows_sort_alias() {
        let aliases: HashMap<String, String> = [
            ("zed".to_string(), "Aaron <aaron@example.com>".to_string()),
            ("amy".to_string(), "Zoe <zoe@example.com>".to_string()),
        ]
        .into_iter()
        .collect();
        let by_address = complete("", &aliases, &History::default(), 0, None, None);
        assert!(by_address[0].starts_with("Aaron"), "{by_address:?}");
        let by_alias = complete("", &aliases, &History::default(), 0, None, Some("alias"));
        assert!(
            by_alias[0].starts_with("Zoe"),
            "amy before zed: {by_alias:?}"
        );
        let reversed = complete(
            "",
            &aliases,
            &History::default(),
            0,
            None,
            Some("reverse-alias"),
        );
        assert!(reversed[0].starts_with("Aaron"), "{reversed:?}");
    }
}
