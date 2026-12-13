//! What is new (R140): the release notes `CHANGELOG.md` keeps for
//! users (its `## X.Y.Z (released DATE)` sections, written for them;
//! the roadmap in `docs/PLAN.md` is not built in, R150),
//! built in as a page of the help, and the card a start offers: a
//! welcome the first time, what is new since the version last seen
//! after an update.

use super::markdown::{self, slug};
use super::{Block, Inline, Page, Section};

const NOTES_SOURCE: &str = include_str!("../../docs/CHANGELOG.md");

/// How many releases the page shows, newest first.
const ON_PAGE: usize = 20;

/// How many releases the card shows at most.
const ON_CARD: usize = 3;

/// One release's notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub blocks: Vec<Block>,
}

impl Release {
    /// Where its notes start on the page.
    pub fn anchor(&self) -> String {
        slug(&format!("v{}", self.version))
    }
}

/// A version's numbers, for ordering; None for one that is not three.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.trim().split('.').map(|p| p.parse::<u32>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// Every release in `text` (a plan's), newest first.
pub fn releases_in(text: &str) -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    let mut current: Option<(String, String, Vec<&str>)> = None;
    let finish = |current: &mut Option<(String, String, Vec<&str>)>, out: &mut Vec<Release>| {
        if let Some((version, date, body)) = current.take() {
            out.push(Release {
                version,
                date,
                blocks: markdown::parse(&body.join("\n")),
            });
        }
    };
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            finish(&mut current, &mut out);
            if let Some((version, rest)) = heading.split_once(" (released ")
                && parse_version(version).is_some()
                && let Some(date) = rest.strip_suffix(')')
            {
                current = Some((version.to_string(), date.to_string(), Vec::new()));
            }
            continue;
        }
        if let Some((_, _, body)) = current.as_mut() {
            body.push(line);
        }
    }
    finish(&mut current, &mut out);
    out.sort_by_key(|r| std::cmp::Reverse(parse_version(&r.version)));
    out
}

/// This build's release notes, newest first.
pub fn releases() -> Vec<Release> {
    releases_in(NOTES_SOURCE)
}

/// The help's "What's new" page.
pub fn page() -> Page {
    let mut blocks = vec![
        Block::Heading {
            level: 1,
            text: "What's new".into(),
            anchor: "whats-new".into(),
        },
        Block::Para(vec![Inline::Text(format!(
            "The notes of the last {ON_PAGE} releases, newest first."
        ))]),
    ];
    for release in releases().into_iter().take(ON_PAGE) {
        blocks.push(Block::Heading {
            level: 2,
            text: format!("rmut {} ({})", release.version, release.date),
            anchor: release.anchor(),
        });
        blocks.extend(release.blocks);
    }
    Page {
        id: "whats-new".into(),
        section: Section::About,
        title: "What's new".into(),
        blocks,
    }
}

/// What a start of the window offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intro {
    /// The first start: what rmut is and where the help is.
    Welcome,
    /// An update: what is new since the version last seen.
    News(Vec<Release>),
}

/// What to offer this start, if anything: `seen` is the version the
/// window last offered its card at, `used_before` whether it has run
/// before at all (it kept a size), `current` this version. A window
/// that ran before the card existed is told what is new in this
/// version, not welcomed; an older version run after a newer one
/// offers nothing.
pub fn intro(
    seen: Option<&str>,
    used_before: bool,
    current: &str,
    releases: &[Release],
) -> Option<Intro> {
    let now = parse_version(current)?;
    let since = match seen.map(parse_version) {
        None if !used_before => return Some(Intro::Welcome),
        // Before the card: what this version brought.
        None | Some(None) => {
            let mut before = now;
            before.2 = before.2.saturating_sub(1);
            if now.2 == 0 {
                before = (now.0, now.1.saturating_sub(1), u32::MAX);
            }
            before
        }
        Some(Some(seen)) if seen >= now => return None,
        Some(Some(seen)) => seen,
    };
    let news: Vec<Release> = releases
        .iter()
        .filter(|r| parse_version(&r.version).is_some_and(|v| v > since && v <= now))
        .take(ON_CARD)
        .cloned()
        .collect();
    match news.is_empty() {
        true => None,
        false => Some(Intro::News(news)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: &str = "# Plan\n\n## R1: a round (done, 1.0.0)\n\n- [x] item\n\n## 1.1.0 (released 2026-01-02)\n\n- Newer: `x`.\n\n## After 1.1.0\n\nnot notes\n\n## 1.0.0 (released 2026-01-01)\n\n- First.\n\n## 1.2.0 (released 2026-01-03)\n\n- Newest.\n";

    #[test]
    fn notes_are_read_newest_first() {
        let releases = releases_in(NOTES);
        let versions: Vec<&str> = releases.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(versions, ["1.2.0", "1.1.0", "1.0.0"]);
        assert_eq!(releases[1].date, "2026-01-02");
        assert_eq!(
            releases[1].blocks,
            vec![Block::List {
                ordered: false,
                items: vec![vec![
                    Inline::Text("Newer: ".into()),
                    Inline::Code("x".into()),
                    Inline::Text(".".into()),
                ]]
            }],
            "the text after it, not the plan's other sections"
        );
        assert_eq!(releases[0].anchor(), "v1-2-0");
    }

    #[test]
    fn a_start_offers_welcome_news_or_nothing() {
        let releases = releases_in(NOTES);
        assert_eq!(intro(None, false, "1.2.0", &releases), Some(Intro::Welcome));
        // Ran before the card existed: this version's news.
        let Some(Intro::News(news)) = intro(None, true, "1.2.0", &releases) else {
            panic!("news");
        };
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].version, "1.2.0");
        // Since 1.0.0: both newer ones.
        let Some(Intro::News(news)) = intro(Some("1.0.0"), true, "1.2.0", &releases) else {
            panic!("news");
        };
        assert_eq!(news.len(), 2);
        assert_eq!(intro(Some("1.2.0"), true, "1.2.0", &releases), None);
        assert_eq!(
            intro(Some("1.3.0"), true, "1.2.0", &releases),
            None,
            "a downgrade"
        );
        assert_eq!(parse_version("1.2"), None);
    }

    /// What the window builds in is the release notes alone: no
    /// round, checklist or proposal of the roadmap rides along in
    /// the binary.
    #[test]
    fn only_the_notes_are_built_in() {
        let headings: Vec<&str> = NOTES_SOURCE
            .lines()
            .filter_map(|l| l.strip_prefix("## "))
            .collect();
        assert!(headings.len() > 10);
        for heading in headings {
            assert!(
                heading
                    .split_once(" (released ")
                    .is_some_and(|(v, rest)| { parse_version(v).is_some() && rest.ends_with(')') }),
                "not a release: {heading}"
            );
        }
        assert!(!NOTES_SOURCE.contains("- [ ]"), "an open plan item");
    }

    /// This build's notes read, its own version among them.
    #[test]
    fn this_builds_notes() {
        let releases = releases();
        assert!(releases.len() > 10);
        assert!(page().blocks.len() > 20);
        assert!(
            releases
                .iter()
                .any(|r| parse_version(&r.version) <= parse_version(env!("CARGO_PKG_VERSION")))
        );
    }
}
