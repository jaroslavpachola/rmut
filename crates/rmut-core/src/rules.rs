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

use std::fmt::Write as _;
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
    /// The tag, as `t` sets it: a mark for this session, to act on
    /// with the tag prefix.
    Tag,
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
            Action::Tag => "tag".into(),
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
        Some("tag") => Action::Tag,
        Some("label") => match word(entry.label) {
            Some(label) if !label.contains(char::is_whitespace) => Action::Label(label),
            Some(_) => return Err("a label is one word".into()),
            None => return Err("a label needs label = \"word\"".into()),
        },
        Some(other) => {
            return Err(format!(
                "unknown action \"{other}\" (move, delete, flag, read, tag, label)"
            ));
        }
        None => return Err("no action (move, delete, flag, read, tag, label)".into()),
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

/// The file's text for these rules, as rmut writes it: a table a
/// rule, in order, every string quoted the way TOML wants it.
pub fn render(rules: &[Rule]) -> String {
    let quoted = |text: &str| toml::Value::String(text.to_string()).to_string();
    let mut out = String::from(
        "# rmut's saved rules, in the order they run. rmut rewrites this file\n\
         # when a rule is made or changed in it: comments are not kept (the\n\
         # text it replaced the first time is in rules.toml.bak).\n",
    );
    for rule in rules {
        out.push_str("\n[[rules]]\n");
        let _ = writeln!(out, "name = {}", quoted(&rule.name));
        let _ = writeln!(out, "pattern = {}", quoted(&rule.pattern));
        let (action, extra) = match &rule.action {
            Action::Move(to) => ("move", Some(("to", to))),
            Action::Delete => ("delete", None),
            Action::Flag => ("flag", None),
            Action::Read => ("read", None),
            Action::Tag => ("tag", None),
            Action::Label(word) => ("label", Some(("label", word))),
        };
        let _ = writeln!(out, "action = {}", quoted(action));
        if let Some((key, value)) = extra {
            let _ = writeln!(out, "{key} = {}", quoted(value));
        }
        if !rule.on {
            out.push_str("on = false\n");
        }
    }
    out
}

/// Change the rules in the file at `path`: read as they are now (two
/// rmuts may be open, and the file may have been edited by hand),
/// handed to `change`, and written back whole, readable by the user
/// alone. The rules as written come back.
///
/// Nothing is written over a file rmut cannot read whole: one that
/// is not TOML, or that holds a rule it does not understand, would
/// lose what a person wrote, so the error says what to fix by hand.
/// A file whose text is not rmut's own (written by hand, comments
/// and all) is kept beside it as `rules.toml.bak` before the first
/// rewrite. `change` may refuse with its own reason.
pub fn edit(
    path: &Path,
    change: impl FnOnce(&mut Vec<Rule>) -> std::result::Result<(), String>,
) -> Result<Vec<Rule>> {
    let before = match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Err(anyhow::Error::new(err).context(format!("cannot read {}", path.display())));
        }
    };
    let loaded = match &before {
        Some(text) => parse(text).with_context(|| path.display().to_string())?,
        None => Rules::default(),
    };
    if let Some(problem) = loaded.problems.first() {
        anyhow::bail!(
            "{} holds a rule rmut cannot keep ({problem}): fix or remove it by hand first",
            path.display()
        );
    }
    // rmut's own text is what it would write for the rules read.
    let own = render(&loaded.rules);
    let mut rules = loaded.rules;
    change(&mut rules).map_err(|why| anyhow::anyhow!("{why}"))?;
    let text = render(&rules);
    if let Some(before) = before.filter(|before| *before != own) {
        let backup = path.with_extension("toml.bak");
        crate::scratch::save_private(&backup, before.as_bytes())
            .with_context(|| format!("keeping {}", backup.display()))?;
    }
    crate::scratch::save_private(path, text.as_bytes())?;
    Ok(rules)
}

/// A name for a rule nobody has named: what it matches by, then what
/// it does, e.g. "From jane@example.com: move to =News".
pub fn name_for(matches: &str, action: &Action) -> String {
    format!("{}: {}", matches.trim(), action.describe())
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
                "Shred: unknown action \"shred\" (move, delete, flag, read, tag, label)",
                "Two words: a label is one word",
                "Nothing: no action (move, delete, flag, read, tag, label)",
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

    fn rule(name: &str, pattern: &str, action: Action) -> Rule {
        Rule {
            name: name.into(),
            pattern: pattern.into(),
            action,
            on: true,
        }
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let rules = vec![
            rule(
                "News \"weekly\"",
                r#"~f "news@example\.com" ~s '^\[ci\]'"#,
                Action::Move("=News".into()),
            ),
            Rule {
                on: false,
                ..rule("Old", "~d >1y", Action::Delete)
            },
            rule("Tag", "~f sam@example.com", Action::Label("friends".into())),
            rule("Boss", "~f jane@example.com", Action::Flag),
            rule("Seen", "~l", Action::Read),
            rule("Mine", "~p", Action::Tag),
        ];
        let text = render(&rules);
        let back = parse(&text).unwrap();
        assert_eq!(back.problems, Vec::<String>::new());
        assert_eq!(back.rules, rules);
        assert_eq!(
            text.matches("\non = ").count(),
            1,
            "only a rule that is off says so"
        );
    }

    #[test]
    fn an_edit_reads_the_file_again_and_keeps_what_a_person_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rules.toml");
        // No file yet: the first rule makes it.
        let now = edit(&path, |rules| {
            rules.push(rule("One", "~F", Action::Read));
            Ok(())
        })
        .unwrap();
        assert_eq!(now.len(), 1);
        assert!(
            !dir.path().join("rules.toml.bak").exists(),
            "rmut's own text"
        );
        // Written by hand since, with a comment: the edit starts from
        // that, and the hand-written text is kept beside it.
        let by_hand =
            "# my rules\n[[rules]]\nname = \"Hand\"\npattern = \"~N\"\naction = \"flag\"\n";
        std::fs::write(&path, by_hand).unwrap();
        let now = edit(&path, |rules| {
            rules.push(rule("Two", "~F", Action::Delete));
            Ok(())
        })
        .unwrap();
        let names: Vec<&str> = now.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Hand", "Two"]);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("rules.toml.bak")).unwrap(),
            by_hand
        );
        assert_eq!(load(&path).unwrap().rules, now);
        // A change that refuses writes nothing.
        let err = edit(&path, |_| Err("no such rule".into())).unwrap_err();
        assert_eq!(format!("{err:#}"), "no such rule");
        assert_eq!(load(&path).unwrap().rules, now);
    }

    #[test]
    fn a_file_rmut_cannot_read_whole_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rules.toml");
        let add = |rules: &mut Vec<Rule>| {
            rules.push(rule("New", "~F", Action::Read));
            Ok(())
        };
        let broken = "[[rules]]\nname = \n";
        std::fs::write(&path, broken).unwrap();
        assert!(edit(&path, add).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        let half = "[[rules]]\nname = \"Shred\"\npattern = \"~A\"\naction = \"shred\"\n";
        std::fs::write(&path, half).unwrap();
        let err = format!("{:#}", edit(&path, add).unwrap_err());
        assert!(err.contains("Shred") && err.contains("by hand"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), half);
    }

    #[test]
    fn a_rule_gets_a_name_from_what_it_does() {
        assert_eq!(
            name_for("From jane@example.com", &Action::Move("=News".into())),
            "From jane@example.com: move to =News"
        );
    }
}
