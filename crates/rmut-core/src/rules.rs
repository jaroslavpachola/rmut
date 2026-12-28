//! Saved rules: a pattern, and what to do with the mail it matches.
//!
//! The rules live in a file of their own, `rules.toml` beside the
//! config (or where `[mail] rules_file` says), a `[[rules]]` table
//! each:
//!
//! ```toml
//! [[rules]]
//! name = "News"
//! pattern = "~f news@example.com"
//! action = "move"
//! to = "=News"
//!
//! [[rules]]
//! name = "Build notices"
//! pattern = "~s \"^\\[ci\\]\""
//! action = "read"
//! ```
//!
//! This module reads the file and says what is wrong with it; the
//! pattern is the session's to compile, against the mailbox it runs
//! over. The order of the file is the order the rules run in.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use serde::Deserialize;

/// What a rule does with a message its pattern matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// To this mailbox (`=name` under $folder, a path, or
    /// `imap:account/folder`), when the deleted messages are purged.
    Move(String),
    Delete,
    Flag,
    /// Mark read.
    Read,
    /// Write this X-Label.
    Label(String),
}

impl Action {
    /// In words, for a list of rules and for the log: "move to =News".
    pub fn describe(&self) -> String {
        match self {
            Action::Move(to) => format!("move to {to}"),
            Action::Delete => "delete".into(),
            Action::Flag => "flag".into(),
            Action::Read => "mark read".into(),
            Action::Label(word) => format!("label {word}"),
        }
    }

    /// Whether the message leaves the mailbox by it: such a rule is
    /// the last one a message meets.
    pub fn ends(&self) -> bool {
        matches!(self, Action::Move(_) | Action::Delete)
    }
}

/// One rule, as the file has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: String,
    /// A limit pattern, as typed at `l`.
    pub pattern: String,
    pub action: Action,
    /// Off, a rule is kept and not run.
    pub on: bool,
}

/// The file's rules, in its order, and what was wrong with the ones
/// left out: a rule that cannot be understood is said and skipped,
/// the rest still run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub rules: Vec<Rule>,
    pub problems: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    rules: Vec<Entry>,
}

/// A `[[rules]]` table as written. Keys it does not know are passed
/// over, as the config's are, so a file a later rmut wrote still
/// loads.
#[derive(Deserialize)]
struct Entry {
    name: Option<String>,
    pattern: Option<String>,
    action: Option<String>,
    to: Option<String>,
    label: Option<String>,
    on: Option<bool>,
}

/// The rules in `text`. An error is a file that is not TOML, or not
/// of this shape, at all: nothing in it can be run then.
pub fn parse(text: &str) -> Result<Rules> {
    let file: File = toml::from_str(text).map_err(|err| {
        // The first line says what and where; the rest is a drawing.
        let said = err.to_string();
        anyhow::anyhow!("{}", said.lines().next().unwrap_or("not valid TOML"))
    })?;
    let mut out = Rules::default();
    for (n, entry) in file.rules.into_iter().enumerate() {
        let name = entry
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map_or_else(|| format!("rule {}", n + 1), str::to_string);
        match rule(&name, entry) {
            Ok(rule) => out.rules.push(rule),
            Err(why) => out.problems.push(format!("{name}: {why}")),
        }
    }
    Ok(out)
}

fn rule(name: &str, entry: Entry) -> std::result::Result<Rule, String> {
    let pattern = entry.pattern.unwrap_or_default().trim().to_string();
    if pattern.is_empty() {
        // An empty pattern matches every message there is.
        return Err("no pattern (one that takes every message is ~A)".into());
    }
    let word = |value: Option<String>| {
        value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let action = match entry.action.as_deref().map(str::trim) {
        Some("move") => match word(entry.to) {
            Some(to) => Action::Move(to),
            None => return Err("a move needs to = \"mailbox\"".into()),
        },
        Some("delete") => Action::Delete,
        Some("flag") => Action::Flag,
        Some("read") => Action::Read,
        Some("label") => match word(entry.label) {
            Some(label) if !label.contains(char::is_whitespace) => Action::Label(label),
            Some(_) => return Err("a label is one word".into()),
            None => return Err("a label needs label = \"word\"".into()),
        },
        Some(other) => {
            return Err(format!(
                "unknown action \"{other}\" (move, delete, flag, read, label)"
            ));
        }
        None => return Err("no action (move, delete, flag, read, label)".into()),
    };
    Ok(Rule {
        name: name.to_string(),
        pattern,
        action,
        on: entry.on.unwrap_or(true),
    })
}

/// The rules in the file at `path`; none when there is no such file.
pub fn load(path: &Path) -> Result<Rules> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Rules::default()),
        Err(err) => {
            return Err(anyhow::Error::new(err).context(format!("cannot read {}", path.display())));
        }
    };
    parse(&text).with_context(|| path.display().to_string())
}

/// The rules file: what the config names (`[mail] rules_file`, a
/// leading `~` the home directory), else `rules.toml` beside the
/// config file.
pub fn path_for(configured: Option<&str>) -> Option<PathBuf> {
    match configured.map(str::trim).filter(|p| !p.is_empty()) {
        Some(path) => Some(match path.strip_prefix("~/") {
            Some(rest) => match std::env::var("HOME") {
                Ok(home) => PathBuf::from(home).join(rest),
                Err(_) => PathBuf::from(path),
            },
            None => PathBuf::from(path),
        }),
        None => crate::config::path().map(|config| config.with_file_name("rules.toml")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_rules_reads_in_its_order() {
        let got = parse(
            r#"
[[rules]]
name = "News"
pattern = "~f news@example.com"
action = "move"
to = "=News"

[[rules]]
name = "Build notices"
pattern = '~s "^\[ci\]"'
action = "read"
on = false
later = "a key a later rmut wrote"

[[rules]]
pattern = "~f sam@example.com"
action = "label"
label = "friends"

[[rules]]
name = "Old"
pattern = "~d >1y"
action = "delete"

[[rules]]
name = "Boss"
pattern = "~f jane@example.com"
action = "flag"
"#,
        )
        .unwrap();
        assert_eq!(got.problems, Vec::<String>::new());
        let seen: Vec<(String, String, bool)> = got
            .rules
            .iter()
            .map(|r| (r.name.clone(), r.action.describe(), r.on))
            .collect();
        assert_eq!(
            seen,
            [
                ("News".into(), "move to =News".into(), true),
                ("Build notices".into(), "mark read".into(), false),
                ("rule 3".into(), "label friends".into(), true),
                ("Old".into(), "delete".into(), true),
                ("Boss".into(), "flag".into(), true),
            ]
        );
        assert_eq!(got.rules[1].pattern, r#"~s "^\[ci\]""#);
        assert!(got.rules[0].action.ends() && got.rules[3].action.ends());
        assert!(!got.rules[1].action.ends());
    }

    #[test]
    fn a_rule_that_cannot_be_understood_is_said_and_the_rest_kept() {
        let got = parse(
            r#"
[[rules]]
name = "Everything"
pattern = "  "
action = "delete"

[[rules]]
name = "Nowhere"
pattern = "~f news@example.com"
action = "move"

[[rules]]
name = "Shred"
pattern = "~f news@example.com"
action = "shred"

[[rules]]
name = "Two words"
pattern = "~f news@example.com"
action = "label"
label = "two words"

[[rules]]
name = "Nothing"
pattern = "~f news@example.com"

[[rules]]
name = "Kept"
pattern = "~f news@example.com"
action = "flag"
"#,
        )
        .unwrap();
        assert_eq!(got.rules.len(), 1);
        assert_eq!(got.rules[0].name, "Kept");
        assert_eq!(
            got.problems,
            [
                "Everything: no pattern (one that takes every message is ~A)",
                "Nowhere: a move needs to = \"mailbox\"",
                "Shred: unknown action \"shred\" (move, delete, flag, read, label)",
                "Two words: a label is one word",
                "Nothing: no action (move, delete, flag, read, label)",
            ]
        );
    }

    #[test]
    fn a_file_that_is_not_toml_runs_nothing() {
        let err = parse("[[rules]]\nname = \n").unwrap_err();
        assert!(format!("{err:#}").contains("line 2"), "{err:#}");
        // No rules at all is not an error.
        assert_eq!(parse("").unwrap(), Rules::default());
    }

    #[test]
    fn a_missing_file_holds_no_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rules.toml");
        assert_eq!(load(&path).unwrap(), Rules::default());
        std::fs::write(
            &path,
            "[[rules]]\nname = \"x\"\npattern = \"~F\"\naction = \"read\"\n",
        )
        .unwrap();
        assert_eq!(load(&path).unwrap().rules.len(), 1);
        std::fs::write(&path, "rules = 3\n").unwrap();
        let err = format!("{:#}", load(&path).unwrap_err());
        assert!(err.contains("rules.toml"), "{err}");
        assert_eq!(
            path_for(Some("/etc/rmut/rules.toml")),
            Some(PathBuf::from("/etc/rmut/rules.toml"))
        );
    }
}
