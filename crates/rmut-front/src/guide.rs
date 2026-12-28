//! The window's help (R137 on): pages that teach rmut, as data. The
//! written pages are Markdown (a subset, [`markdown`]) built into the
//! binary from `guide/` in this crate; the keys of each screen are
//! pages made from the keymap when the help opens, so a `bind` shows.
//! A page never spells a key out: `{key:reply}` is drawn as the keys
//! bound to reply now. Nothing here draws: the window does, from
//! [`Block`]s, and the keys and the search live in [`view`].

pub mod markdown;
pub mod news;
pub mod roff;
pub mod view;

use rmut_core::addresses::fold;
use rmut_session::Function;

use crate::keymap::{Keymap, PagerAction};
use crate::palette::Extra;

/// A run of text in a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Strong(String),
    Em(String),
    Code(String),
    /// To a page (`id`), a heading in one (`id#anchor`), or a heading
    /// in this one (`#anchor`).
    Link {
        text: String,
        target: String,
    },
    /// `{key:NAME}` as written: a function not resolved (yet, or at
    /// all: [`Guide::problems`] names it).
    Key(String),
    /// A function and the keys bound to it now; none means unbound.
    Keys {
        name: String,
        keys: Vec<String>,
    },
    /// A fixed key, as it reads (`Ctrl+A`).
    Kbd(String),
    /// `{set:NAME}` as written, not resolved (yet, or at all).
    Set(String),
    /// `{try:NAME}` as written, not resolved (yet, or at all).
    Try(String),
    /// A button that leaves the help and runs a function (R140): an
    /// index function, `pager/ACTION` or `window/ENTRY`.
    TryIt(String),
    /// A setting, with its entry in the reference (`page#anchor`) and
    /// its value when the configuration sets one.
    Setting {
        name: String,
        target: Option<String>,
        value: Option<String>,
    },
}

/// One block of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        text: String,
        anchor: String,
    },
    Para(Vec<Inline>),
    List {
        ordered: bool,
        items: Vec<Vec<Inline>>,
    },
    Code(String),
    /// A note or a tip, set apart.
    Note(Vec<Inline>),
    Table {
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    /// An entry of the reference (a man page's `.TP`): its term, the
    /// anchor links reach it by, and its paragraphs.
    Term {
        term: Vec<Inline>,
        anchor: String,
        body: Vec<Vec<Inline>>,
    },
}

impl Block {
    /// The anchor a link can reach this block by.
    pub fn anchor(&self) -> Option<&str> {
        match self {
            Block::Heading { anchor, .. } | Block::Term { anchor, .. } => Some(anchor),
            _ => None,
        }
    }
}

/// Where a page sits in the tree, in the tree's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Start,
    HowTo,
    Keys,
    Reference,
    About,
}

impl Section {
    pub const ALL: [Section; 5] = [
        Section::Start,
        Section::HowTo,
        Section::Keys,
        Section::Reference,
        Section::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Start => "Getting started",
            Section::HowTo => "How to",
            Section::Keys => "Keys and mouse",
            Section::Reference => "Reference",
            Section::About => "About",
        }
    }
}

/// One page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub section: Section,
    pub title: String,
    pub blocks: Vec<Block>,
}

/// The pages written in Markdown, in the tree's order within each
/// section: (id, section, text).
const WRITTEN: &[(&str, Section, &str)] = &[
    (
        "start-welcome",
        Section::Start,
        include_str!("../guide/start-welcome.md"),
    ),
    (
        "start-window",
        Section::Start,
        include_str!("../guide/start-window.md"),
    ),
    (
        "start-account",
        Section::Start,
        include_str!("../guide/start-account.md"),
    ),
    (
        "start-reading",
        Section::Start,
        include_str!("../guide/start-reading.md"),
    ),
    (
        "start-writing",
        Section::Start,
        include_str!("../guide/start-writing.md"),
    ),
    (
        "start-finding",
        Section::Start,
        include_str!("../guide/start-finding.md"),
    ),
    (
        "start-words",
        Section::Start,
        include_str!("../guide/start-words.md"),
    ),
    (
        "howto-tags",
        Section::HowTo,
        include_str!("../guide/howto-tags.md"),
    ),
    (
        "howto-threads",
        Section::HowTo,
        include_str!("../guide/howto-threads.md"),
    ),
    (
        "howto-filing",
        Section::HowTo,
        include_str!("../guide/howto-filing.md"),
    ),
    (
        "howto-deleting",
        Section::HowTo,
        include_str!("../guide/howto-deleting.md"),
    ),
    (
        "howto-undo",
        Section::HowTo,
        include_str!("../guide/howto-undo.md"),
    ),
    (
        "howto-flags",
        Section::HowTo,
        include_str!("../guide/howto-flags.md"),
    ),
    (
        "howto-attachments",
        Section::HowTo,
        include_str!("../guide/howto-attachments.md"),
    ),
    (
        "howto-addresses",
        Section::HowTo,
        include_str!("../guide/howto-addresses.md"),
    ),
    (
        "howto-identities",
        Section::HowTo,
        include_str!("../guide/howto-identities.md"),
    ),
    (
        "howto-imap",
        Section::HowTo,
        include_str!("../guide/howto-imap.md"),
    ),
    (
        "howto-lists",
        Section::HowTo,
        include_str!("../guide/howto-lists.md"),
    ),
    (
        "howto-html",
        Section::HowTo,
        include_str!("../guide/howto-html.md"),
    ),
    (
        "howto-pgp",
        Section::HowTo,
        include_str!("../guide/howto-pgp.md"),
    ),
    (
        "howto-notmuch",
        Section::HowTo,
        include_str!("../guide/howto-notmuch.md"),
    ),
    (
        "howto-triage",
        Section::HowTo,
        include_str!("../guide/howto-triage.md"),
    ),
    (
        "howto-rules",
        Section::HowTo,
        include_str!("../guide/howto-rules.md"),
    ),
    (
        "howto-keys",
        Section::HowTo,
        include_str!("../guide/howto-keys.md"),
    ),
    (
        "howto-look",
        Section::HowTo,
        include_str!("../guide/howto-look.md"),
    ),
    (
        "howto-editor",
        Section::HowTo,
        include_str!("../guide/howto-editor.md"),
    ),
    (
        "howto-print",
        Section::HowTo,
        include_str!("../guide/howto-print.md"),
    ),
    (
        "howto-command-line",
        Section::HowTo,
        include_str!("../guide/howto-command-line.md"),
    ),
    (
        "keys-window",
        Section::Keys,
        include_str!("../guide/keys-window.md"),
    ),
    (
        "keys-line",
        Section::Keys,
        include_str!("../guide/keys-line.md"),
    ),
    (
        "about-help",
        Section::About,
        include_str!("../guide/about-help.md"),
    ),
];

/// A screen the front end shows, for its keys page: its help line is
/// the one drawn under it, "q:Back j/k:Move ...".
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub id: &'static str,
    pub title: &'static str,
    /// What the screen is, a sentence or two.
    pub about: &'static str,
    pub help: &'static str,
}

/// What the pages are made with: the keymap, the front end's screens
/// and its own palette entries (`window/NAME` keys).
pub struct Context<'a> {
    pub keymap: &'a Keymap,
    pub screens: &'a [Screen],
    pub window: &'a [Extra],
    /// For the values `{set:NAME}` shows; none shows none.
    pub config: Option<&'a rmut_core::config::Config>,
}

/// Every page, in the tree's order.
#[derive(Clone, Debug, Default)]
pub struct Guide {
    pub pages: Vec<Page>,
}

impl Guide {
    /// The pages, the written ones and the ones made from `cx`, their
    /// keys resolved against the keymap now.
    pub fn build(cx: &Context) -> Guide {
        let mut pages: Vec<Page> = WRITTEN
            .iter()
            .map(|(id, section, text)| written(id, *section, text))
            .collect();
        pages.push(index_keys(cx.keymap));
        pages.push(pager_keys(cx.keymap));
        for screen in cx.screens {
            pages.push(screen_keys(screen));
        }
        pages.extend(roff::pages(&roff::RMUT));
        pages.extend(roff::pages(&roff::WINDOW));
        pages.push(news::page());
        let settings = settings_index(&pages);
        for page in &mut pages {
            resolve(&mut page.blocks, cx, &settings);
        }
        // The tree's order: by section, then as listed.
        pages.sort_by_key(|p| p.section);
        Guide { pages }
    }

    /// A page's place, by id.
    pub fn find(&self, id: &str) -> Option<usize> {
        self.pages.iter().position(|p| p.id == id)
    }

    /// Where a link goes: the page and the anchor in it, `from` the
    /// page it is on. None when it goes nowhere.
    pub fn target(&self, from: usize, target: &str) -> Option<(usize, Option<String>)> {
        let (page, anchor) = match target.split_once('#') {
            Some(("", anchor)) => (from, Some(anchor.to_string())),
            Some((id, anchor)) => (self.find(id)?, Some(anchor.to_string())),
            None => (self.find(target)?, None),
        };
        if let Some(anchor) = &anchor
            && !self.pages[page]
                .blocks
                .iter()
                .any(|b| b.anchor() == Some(anchor))
        {
            return None;
        }
        Some((page, anchor))
    }

    /// What does not resolve: a `{key:..}` naming no function, a link
    /// going nowhere. Empty for a guide in order.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (at, page) in self.pages.iter().enumerate() {
            each_inline(&page.blocks, &mut |inline| match inline {
                Inline::Key(name) | Inline::Try(name) => {
                    out.push(format!("{}: no function {name}", page.id))
                }
                Inline::Set(name)
                | Inline::Setting {
                    name, target: None, ..
                } => out.push(format!("{}: no setting {name}", page.id)),
                Inline::Link { target, .. } if self.target(at, target).is_none() => {
                    out.push(format!("{}: no page or heading {target}", page.id))
                }
                _ => {}
            });
        }
        out
    }

    /// The pages' sections that hold every word of `query` (case and
    /// accents aside), best first: a page's title, then a heading,
    /// then the text.
    pub fn search(&self, query: &str) -> Vec<Hit> {
        let words: Vec<String> = fold(query).split_whitespace().map(String::from).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, usize, Hit)> = Vec::new();
        for (at, page) in self.pages.iter().enumerate() {
            for part in parts(page) {
                let all = fold(&format!("{} {} {}", page.title, part.heading, part.text));
                if !words.iter().all(|w| all.contains(w.as_str())) {
                    continue;
                }
                let title = fold(&page.title);
                let heading = fold(&part.heading);
                let rank = match () {
                    _ if words.iter().all(|w| title.contains(w.as_str())) => 0,
                    _ if words.iter().all(|w| heading.contains(w.as_str())) => 1,
                    _ => 2,
                };
                let place = match part.heading.is_empty() {
                    true => page.title.clone(),
                    false => format!("{} \u{203a} {}", page.title, part.heading),
                };
                hits.push((
                    rank,
                    hits.len(),
                    Hit {
                        page: at,
                        anchor: part.anchor,
                        place,
                        snippet: snippet(&part.text, &words[0]),
                    },
                ));
            }
        }
        hits.sort_by_key(|(rank, order, _)| (*rank, *order));
        hits.into_iter().map(|(_, _, hit)| hit).take(50).collect()
    }
}

/// The help's page for a prompt (R138): the patterns at a pattern
/// prompt, completing at an address prompt, and so on; `page` or
/// `page#anchor`.
pub fn prompt_page(prompt: &crate::prompt::Prompt) -> &'static str {
    use crate::prompt::{KeyKind, LineKind, Prompt};
    use crate::rule_form::LineStep;
    use rmut_session::Wants;
    match prompt {
        Prompt::Key {
            kind: KeyKind::Rule { .. },
            ..
        } => "howto-rules#making",
        Prompt::Key { .. } => "keys-line#questions",
        Prompt::Line { kind, .. } => match kind {
            LineKind::Ask { wants, .. } => match wants {
                Wants::Pattern => "ref-patterns",
                Wants::Address => "keys-line#completing",
                Wants::Mailbox => "ref-mailboxes",
                Wants::Command => "ref-enter-command",
                Wants::File => "keys-files",
                Wants::Other => "keys-line#editing",
            },
            LineKind::EnterCommand => "ref-enter-command",
            LineKind::ChangeDir { .. } => "ref-mailboxes",
            LineKind::SavePart | LineKind::FileChdir => "keys-files",
            LineKind::Query => "keys-book",
            LineKind::PagerSearch => "keys-pager",
            LineKind::AliasAs { .. } => "keys-line#completing",
            LineKind::Rule {
                step: LineStep::Pattern,
                ..
            } => "ref-patterns",
            LineKind::Rule { .. } => "howto-rules#making",
            LineKind::BrowseDir | LineKind::CreateDir | LineKind::RenameMailbox { .. } => {
                "keys-folders"
            }
            LineKind::PipePart | LineKind::Notmuch => "keys-line#editing",
        },
    }
}

/// The welcome card's text (R140), its keys resolved as a page's.
pub fn welcome_card(cx: &Context) -> Vec<Block> {
    let mut blocks = markdown::parse(include_str!("../guide/welcome-card.md"));
    resolve(&mut blocks, cx, &[]);
    blocks
}

/// A place the search found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub page: usize,
    pub anchor: Option<String>,
    /// "Page › Heading".
    pub place: String,
    /// A line of the text around the first word.
    pub snippet: String,
}

/// A page cut at its headings: each part's heading, anchor and text.
struct Part {
    heading: String,
    anchor: Option<String>,
    text: String,
}

fn parts(page: &Page) -> Vec<Part> {
    let mut out = vec![Part {
        heading: String::new(),
        anchor: None,
        text: String::new(),
    }];
    for block in &page.blocks {
        match block {
            Block::Heading { level: 1, .. } => {}
            Block::Heading { text, anchor, .. } => out.push(Part {
                heading: text.clone(),
                anchor: Some(anchor.clone()),
                text: String::new(),
            }),
            Block::Term { term, anchor, body } => out.push(Part {
                heading: plain(term),
                anchor: Some(anchor.clone()),
                text: body.iter().map(|p| plain(p)).collect::<Vec<_>>().join(" "),
            }),
            other => {
                if let Some(last) = out.last_mut() {
                    last.text.push_str(&block_text(other));
                    last.text.push(' ');
                }
            }
        }
    }
    out.retain(|p| !p.heading.is_empty() || !p.text.trim().is_empty());
    out
}

/// A block as plain text, for the search.
pub fn block_text(block: &Block) -> String {
    match block {
        Block::Heading { text, .. } => text.clone(),
        Block::Para(inlines) | Block::Note(inlines) => plain(inlines),
        Block::List { items, .. } => items.iter().map(|i| plain(i)).collect::<Vec<_>>().join(" "),
        Block::Code(code) => code.clone(),
        Block::Table { head, rows } => std::iter::once(head)
            .chain(rows)
            .flat_map(|row| row.iter().map(|c| plain(c)))
            .collect::<Vec<_>>()
            .join(" "),
        Block::Term { term, body, .. } => std::iter::once(term)
            .chain(body)
            .map(|p| plain(p))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Inlines as plain text: a key as its keys and its function's name.
pub fn plain(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|i| match i {
            Inline::Text(t) | Inline::Strong(t) | Inline::Em(t) | Inline::Code(t) => t.clone(),
            Inline::Link { text, .. } => text.clone(),
            Inline::Key(name)
            | Inline::Kbd(name)
            | Inline::Set(name)
            | Inline::Try(name)
            | Inline::TryIt(name) => name.clone(),
            Inline::Keys { name, keys } => format!("{} {name}", keys.join(" ")),
            Inline::Setting { name, .. } => name.clone(),
        })
        .collect()
}

/// The text around the first place `word` is, a line long.
fn snippet(text: &str, word: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = words
        .iter()
        .position(|w| fold(w).contains(word))
        .unwrap_or(0);
    let from = at.saturating_sub(6);
    let mut out: String = words[from..(from + 18).min(words.len())].join(" ");
    if from > 0 {
        out.insert_str(0, "\u{2026} ");
    }
    if from + 18 < words.len() {
        out.push_str(" \u{2026}");
    }
    out
}

fn each_inline(blocks: &[Block], f: &mut impl FnMut(&Inline)) {
    for block in blocks {
        match block {
            Block::Para(inlines) | Block::Note(inlines) => inlines.iter().for_each(&mut *f),
            Block::List { items, .. } => items.iter().flatten().for_each(&mut *f),
            Block::Table { head, rows } => head
                .iter()
                .chain(rows.iter().flatten())
                .flatten()
                .for_each(&mut *f),
            Block::Term { term, body, .. } => {
                term.iter().chain(body.iter().flatten()).for_each(&mut *f)
            }
            Block::Heading { .. } | Block::Code(_) => {}
        }
    }
}

fn each_inline_mut(blocks: &mut [Block], f: &mut impl FnMut(&mut Inline)) {
    for block in blocks {
        match block {
            Block::Para(inlines) | Block::Note(inlines) => inlines.iter_mut().for_each(&mut *f),
            Block::List { items, .. } => items.iter_mut().flatten().for_each(&mut *f),
            Block::Table { head, rows } => head
                .iter_mut()
                .chain(rows.iter_mut().flatten())
                .flatten()
                .for_each(&mut *f),
            Block::Term { term, body, .. } => term
                .iter_mut()
                .chain(body.iter_mut().flatten())
                .for_each(&mut *f),
            Block::Heading { .. } | Block::Code(_) => {}
        }
    }
}

/// The settings' entries in the reference: each name an entry's term
/// holds ("sent, postponed" holds two), as an anchor, to the
/// `page#anchor` of the entry; rmut's settings first, the first entry
/// naming a setting kept.
fn settings_index(pages: &[Page]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for id in ["ref-configuration", "ref-window-configuration"] {
        let Some(page) = pages.iter().find(|p| p.id == id) else {
            continue;
        };
        for block in &page.blocks {
            if let Block::Term { term, anchor, .. } = block {
                let names = plain(term);
                for name in names
                    .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
                    .filter(|n| !n.is_empty())
                {
                    let key = markdown::slug(name);
                    if !out.iter().any(|(k, _)| *k == key) {
                        out.push((key, format!("{id}#{anchor}")));
                    }
                }
            }
        }
    }
    out
}

/// The keys bound to `name` now: an index function, `pager/ACTION`,
/// or `window/ENTRY`. None for a name that is none of these.
pub fn keys_of(name: &str, cx: &Context) -> Option<Vec<String>> {
    if let Some(action) = name.strip_prefix("pager/") {
        let action = PagerAction::from_name(action)?;
        return Some(once(cx.keymap.pager_keys(action)));
    }
    if let Some(entry) = name.strip_prefix("window/") {
        let extra = cx.window.iter().find(|e| e.name == entry)?;
        return Some(match extra.keys {
            "" => Vec::new(),
            keys => vec![keys.to_string()],
        });
    }
    let function = Function::from_name(name)?;
    Some(once(cx.keymap.index_keys(function)))
}

/// Keys as listed once each, in their order.
fn once(keys: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in keys {
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

fn resolve(blocks: &mut [Block], cx: &Context, settings: &[(String, String)]) {
    each_inline_mut(blocks, &mut |inline| match inline {
        Inline::Key(name) => {
            if let Some(keys) = keys_of(name, cx) {
                *inline = Inline::Keys {
                    name: std::mem::take(name),
                    keys,
                };
            }
        }
        Inline::Try(name) => {
            if keys_of(name, cx).is_some() {
                *inline = Inline::TryIt(std::mem::take(name));
            }
        }
        Inline::Set(name) => {
            let anchor = markdown::slug(name);
            let target = settings
                .iter()
                .find(|(a, _)| *a == anchor)
                .map(|(_, t)| t.clone());
            let value = cx
                .config
                .and_then(|c| rmut_core::command::value_set(c, name));
            *inline = Inline::Setting {
                name: std::mem::take(name),
                target,
                value,
            };
        }
        _ => {}
    });
}

/// A written page: its first heading is its title.
fn written(id: &str, section: Section, text: &str) -> Page {
    let blocks = markdown::parse(text);
    let title = blocks
        .iter()
        .find_map(|b| match b {
            Block::Heading { level: 1, text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_else(|| id.to_string());
    Page {
        id: id.to_string(),
        section,
        title,
        blocks,
    }
}

fn key_row(keys: Vec<Inline>, what: &str) -> Vec<Vec<Inline>> {
    vec![keys, vec![Inline::Text(what.to_string())]]
}

/// A row of the index's or the pager's table: the keys, what they
/// do, and the name `bind` and `:exec` take.
fn named_row(keys: Vec<Inline>, what: &str, name: &str) -> Vec<Vec<Inline>> {
    vec![
        keys,
        vec![Inline::Text(what.to_string())],
        vec![Inline::Code(name.to_string())],
    ]
}

fn named_head() -> Vec<Vec<Inline>> {
    let mut head = keys_head();
    head.push(vec![Inline::Text("Name".into())]);
    head
}

fn keys_head() -> Vec<Vec<Inline>> {
    vec![
        vec![Inline::Text("Keys".into())],
        vec![Inline::Text("What they do".into())],
    ]
}

/// The index's keys, from the keymap: what is bound, then what can be
/// run but has no key, then the macros.
fn index_keys(keymap: &Keymap) -> Page {
    let mut rows = Vec::new();
    let mut unbound = Vec::new();
    for &function in Function::all() {
        let keys = once(keymap.index_keys(function));
        let name = function.name().to_string();
        match keys.is_empty() {
            true => unbound.push(vec![
                Inline::Code(name),
                Inline::Text(format!(": {}", function.describe())),
            ]),
            false => rows.push(named_row(
                vec![Inline::Keys {
                    name: name.clone(),
                    keys,
                }],
                function.describe(),
                &name,
            )),
        }
    }
    let mut blocks = vec![
        Block::Heading {
            level: 1,
            text: "The index".into(),
            anchor: "the-index".into(),
        },
        Block::Para(markdown::inlines(
            "The list of messages, mutt's index. These are the keys bound now: a `bind` in your config shows here. Everything also runs from the command palette ({key:window/palette}) by name.",
        )),
        Block::Table {
            head: named_head(),
            rows,
        },
    ];
    if !unbound.is_empty() {
        blocks.push(Block::Heading {
            level: 2,
            text: "With no key".into(),
            anchor: "with-no-key".into(),
        });
        blocks.push(Block::Para(markdown::inlines(
            "These have no key now. Run one from the command palette, or with `:exec NAME`, or give it a key with `bind index KEY NAME`.",
        )));
        blocks.push(Block::List {
            ordered: false,
            items: unbound,
        });
    }
    macros(&mut blocks, &keymap.macros_index);
    Page {
        id: "keys-index".into(),
        section: Section::Keys,
        title: "The index".into(),
        blocks,
    }
}

/// The pager's keys, from the keymap.
fn pager_keys(keymap: &Keymap) -> Page {
    let mut rows = Vec::new();
    let mut unbound = Vec::new();
    for &action in PagerAction::all() {
        let keys = once(keymap.pager_keys(action));
        let name = action.name().to_string();
        match keys.is_empty() {
            true => unbound.push(vec![
                Inline::Code(name),
                Inline::Text(format!(": {}", action.describe())),
            ]),
            false => rows.push(named_row(
                vec![Inline::Keys {
                    name: format!("pager/{name}"),
                    keys,
                }],
                action.describe(),
                &name,
            )),
        }
    }
    let mut blocks = vec![
        Block::Heading {
            level: 1,
            text: "The pager".into(),
            anchor: "the-pager".into(),
        },
        Block::Para(markdown::inlines(
            "A message open for reading, mutt's pager. These are the keys bound now; `bind pager KEY NAME` changes one.",
        )),
        Block::Table {
            head: named_head(),
            rows,
        },
    ];
    if !unbound.is_empty() {
        blocks.push(Block::Heading {
            level: 2,
            text: "With no key".into(),
            anchor: "with-no-key".into(),
        });
        blocks.push(Block::List {
            ordered: false,
            items: unbound,
        });
    }
    macros(&mut blocks, &keymap.macros_pager);
    Page {
        id: "keys-pager".into(),
        section: Section::Keys,
        title: "The pager".into(),
        blocks,
    }
}

fn macros(
    blocks: &mut Vec<Block>,
    table: &[(crate::keymap::KeyPattern, Vec<crate::KeyEvent>, String)],
) {
    if table.is_empty() {
        return;
    }
    blocks.push(Block::Heading {
        level: 2,
        text: "Your macros".into(),
        anchor: "macros".into(),
    });
    blocks.push(Block::Table {
        head: vec![
            vec![Inline::Text("Key".into())],
            vec![Inline::Text("Replays".into())],
        ],
        rows: table
            .iter()
            .map(|(key, _, raw)| {
                vec![
                    vec![Inline::Kbd(key.display())],
                    vec![Inline::Code(raw.clone())],
                ]
            })
            .collect(),
    });
}

/// A screen's keys page, from the help line drawn under it.
fn screen_keys(screen: &Screen) -> Page {
    let rows = help_line(screen.help)
        .into_iter()
        .map(|(keys, what)| key_row(keys.into_iter().map(Inline::Kbd).collect(), &what))
        .collect();
    Page {
        id: format!("keys-{}", screen.id),
        section: Section::Keys,
        title: screen.title.to_string(),
        blocks: vec![
            Block::Heading {
                level: 1,
                text: screen.title.to_string(),
                anchor: markdown::slug(screen.title),
            },
            Block::Para(markdown::inlines(screen.about)),
            Block::Table {
                head: keys_head(),
                rows,
            },
        ],
    }
}

/// A help line ("q:Back j/k:Move Enter:Compose") as its keys and
/// what they do: `j/k` is two keys, `/:Find` the one key `/`; words
/// with no colon go on with the one before.
pub fn help_line(help: &str) -> Vec<(Vec<String>, String)> {
    let mut out: Vec<(Vec<String>, String)> = Vec::new();
    for token in help.split_whitespace() {
        let split = token
            .char_indices()
            .skip(1)
            .find(|&(_, c)| c == ':')
            .map(|(at, _)| (&token[..at], &token[at + 1..]));
        match split {
            Some((keys, what)) if !what.is_empty() => {
                let keys = match keys {
                    "/" => vec!["/".to_string()],
                    keys => keys
                        .split('/')
                        .filter(|k| !k.is_empty())
                        .map(String::from)
                        .collect(),
                };
                out.push((keys, what.to_string()));
            }
            _ => match out.last_mut() {
                Some((_, what)) => {
                    what.push(' ');
                    what.push_str(token);
                }
                None => out.push((Vec::new(), token.to_string())),
            },
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn context_parts() -> (Keymap, Vec<Screen>) {
        let empty = std::collections::HashMap::new();
        let (keymap, _) = Keymap::with_config(&empty, &empty, &empty, &empty);
        // The window's screens (rmut-egui's paint::guide_screens), so
        // links to their pages resolve here as they do there.
        let mut screens = vec![Screen {
            id: "book",
            title: "The address book",
            about: "What rmut knows.",
            help: crate::book::HELP,
        }];
        for id in [
            "compose",
            "attach",
            "postponed",
            "urls",
            "folders",
            "files",
            "triage",
            "rules",
            "rule-list",
            "editor",
        ] {
            screens.push(Screen {
                id,
                title: id,
                about: "",
                help: "q:Back",
            });
        }
        (keymap, screens)
    }

    pub(crate) const WINDOW: &[Extra] = &[
        Extra {
            name: "palette",
            describe: "the command palette",
            keys: "Ctrl+Shift+P",
        },
        Extra {
            name: "guide",
            describe: "this help",
            keys: "F1",
        },
        Extra {
            name: "quick-filter",
            describe: "the quick filter",
            keys: "Ctrl+Shift+K",
        },
        Extra {
            name: "save-filter-as-rule",
            describe: "the quick filter as a rule",
            keys: "",
        },
        Extra {
            name: "zoom-in",
            describe: "larger",
            keys: "Ctrl+=",
        },
        Extra {
            name: "zoom-out",
            describe: "smaller",
            keys: "Ctrl+-",
        },
        Extra {
            name: "zoom-reset",
            describe: "usual size",
            keys: "Ctrl+0",
        },
        Extra {
            name: "preferences",
            describe: "the preferences",
            keys: "",
        },
        Extra {
            name: "about",
            describe: "about",
            keys: "",
        },
        Extra {
            name: "choose-files",
            describe: "the file chooser",
            keys: "",
        },
    ];

    pub(crate) fn guide() -> Guide {
        let (keymap, screens) = context_parts();
        Guide::build(&Context {
            keymap: &keymap,
            screens: &screens,
            window: WINDOW,
            config: None,
        })
    }

    /// Every key named, every link followed: the guide as written
    /// resolves.
    #[test]
    fn the_guide_resolves() {
        assert_eq!(guide().problems(), Vec::<String>::new());
    }

    /// A key that names no function, and a link to nowhere, are
    /// problems.
    #[test]
    fn problems_are_named() {
        let mut g = guide();
        g.pages[0].blocks.push(Block::Para(markdown::inlines(
            "{key:no-such} [x](nowhere) [y](#nope)",
        )));
        let (keymap, screens) = context_parts();
        resolve(
            &mut g.pages[0].blocks,
            &Context {
                keymap: &keymap,
                screens: &screens,
                window: WINDOW,
                config: None,
            },
            &[],
        );
        let id = g.pages[0].id.clone();
        assert_eq!(
            g.problems(),
            [
                format!("{id}: no function no-such"),
                format!("{id}: no page or heading nowhere"),
                format!("{id}: no page or heading #nope"),
            ]
        );
    }

    /// The index's page shows the keys bound now: a bind moves them.
    #[test]
    fn the_index_page_shows_the_keys_bound_now() {
        let g = guide();
        let index = &g.pages[g.find("keys-index").unwrap()];
        let text = index
            .blocks
            .iter()
            .map(block_text)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(text.contains("r reply"), "{text}");
        let empty = std::collections::HashMap::new();
        let over = std::collections::HashMap::from([("reply".to_string(), "R".to_string())]);
        let (keymap, _) = Keymap::with_config(&over, &empty, &empty, &empty);
        let page = index_keys(&keymap);
        let text = page
            .blocks
            .iter()
            .map(block_text)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(text.contains("R reply"), "{text}");
    }

    /// A screen's page is its help line, key by key.
    #[test]
    fn a_help_line_reads_as_keys() {
        assert_eq!(
            help_line("q:Back j/k:Move /:Find d/u:Del/Undel Esc:Abandon (the draft is kept)"),
            [
                (vec!["q".to_string()], "Back".to_string()),
                (vec!["j".to_string(), "k".to_string()], "Move".to_string()),
                (vec!["/".to_string()], "Find".to_string()),
                (
                    vec!["d".to_string(), "u".to_string()],
                    "Del/Undel".to_string()
                ),
                (
                    vec!["Esc".to_string()],
                    "Abandon (the draft is kept)".to_string()
                ),
            ]
        );
        let g = guide();
        assert!(g.find("keys-book").is_some());
    }

    /// The search finds a section by all its words, a title first.
    #[test]
    fn the_search_finds_sections() {
        let g = guide();
        let hits = g.search("mouse");
        assert!(!hits.is_empty());
        assert_eq!(g.pages[hits[0].page].id, "keys-window");
        assert!(g.search("").is_empty());
        assert!(g.search("zzzz-nothing").is_empty());
        // A key's function name finds its row.
        let hits = g.search("group-reply");
        assert!(hits.iter().any(|h| g.pages[h.page].id == "keys-index"));
    }

    /// R138: a setting named in a page links to its entry in the
    /// reference, and shows its value when the configuration sets one;
    /// a setting with no entry is a problem.
    #[test]
    fn settings_link_to_the_reference() {
        let (keymap, screens) = context_parts();
        let mut config = rmut_core::config::Config::default();
        config.index.sort = Some("threads".into());
        let mut g = Guide::build(&Context {
            keymap: &keymap,
            screens: &screens,
            window: WINDOW,
            config: Some(&config),
        });
        let mut blocks = vec![Block::Para(markdown::inlines(
            "{set:sort} {set:sig_dashes} {set:no_such}",
        ))];
        resolve(
            &mut blocks,
            &Context {
                keymap: &keymap,
                screens: &screens,
                window: WINDOW,
                config: Some(&config),
            },
            &settings_index(&g.pages),
        );
        let Block::Para(inlines) = &blocks[0] else {
            panic!("a paragraph");
        };
        let Inline::Setting { target, value, .. } = &inlines[0] else {
            panic!("a setting");
        };
        assert_eq!(target.as_deref(), Some("ref-configuration#sort"));
        assert_eq!(value.as_deref(), Some("threads"));
        assert!(g.target(0, "ref-configuration#sort").is_some());
        let Inline::Setting { target, value, .. } = &inlines[2] else {
            panic!("a setting");
        };
        assert_eq!(value, &None, "unset: no value guessed");
        assert_eq!(
            target.as_deref(),
            Some("ref-configuration#signature"),
            "the second name of a pair"
        );
        g.pages[0].blocks.extend(blocks);
        let id = g.pages[0].id.clone();
        assert_eq!(g.problems(), [format!("{id}: no setting no_such")]);
        // A window setting is found in the window's reference.
        assert!(g.target(0, "ref-window-configuration#look").is_some());
    }

    /// R138: every prompt's page is there, in the guide the window
    /// builds (its screens' pages included).
    #[test]
    fn every_prompt_has_its_page() {
        use crate::prompt::{KeyKind, LineKind, Prompt};
        use rmut_session::{LineAsk, Wants};
        let (keymap, _) = context_parts();
        let screens: Vec<Screen> = ["files", "folders", "book"]
            .into_iter()
            .map(|id| Screen {
                id,
                title: id,
                about: "",
                help: "q:Back",
            })
            .collect();
        let g = Guide::build(&Context {
            keymap: &keymap,
            screens: &screens,
            window: WINDOW,
            config: None,
        });
        let line = |kind| Prompt::line("x", String::new(), kind);
        let mut prompts = vec![
            Prompt::Key {
                label: "Quit? (y/n)".into(),
                question: "Quit?".into(),
                kind: KeyKind::PrintPart,
            },
            line(LineKind::EnterCommand),
            line(LineKind::ChangeDir { read_only: false }),
            line(LineKind::SavePart),
            line(LineKind::Query),
            line(LineKind::PagerSearch),
            line(LineKind::BrowseDir),
            line(LineKind::Notmuch),
        ];
        for wants in [
            Wants::Pattern,
            Wants::Address,
            Wants::Mailbox,
            Wants::Command,
            Wants::File,
            Wants::Other,
        ] {
            prompts.push(line(LineKind::Ask {
                what: LineAsk::Limit,
                wants,
            }));
        }
        for prompt in &prompts {
            let page = prompt_page(prompt);
            assert!(g.target(0, page).is_some(), "{page}");
        }
    }

    /// R140: `{try:NAME}` is a button for a function that exists, and
    /// a problem for one that does not.
    #[test]
    fn try_buttons_resolve() {
        let mut g = guide();
        g.pages[0].blocks.push(Block::Para(markdown::inlines(
            "{try:limit} {try:pager/search} {try:window/palette} {try:no-such}",
        )));
        let (keymap, screens) = context_parts();
        resolve(
            &mut g.pages[0].blocks,
            &Context {
                keymap: &keymap,
                screens: &screens,
                window: WINDOW,
                config: None,
            },
            &[],
        );
        let Some(Block::Para(inlines)) = g.pages[0].blocks.last() else {
            panic!("a paragraph");
        };
        assert_eq!(inlines[0], Inline::TryIt("limit".into()));
        assert_eq!(inlines[2], Inline::TryIt("pager/search".into()));
        assert_eq!(inlines[4], Inline::TryIt("window/palette".into()));
        let id = g.pages[0].id.clone();
        assert_eq!(g.problems(), [format!("{id}: no function no-such")]);
    }

    /// R140 (H9): every index function, pager action and `set` option is
    /// named in a written page or a man page. The keys pages, made from
    /// the keymap, name every function by construction and do not
    /// count: a new function, action or setting must be taught.
    #[test]
    fn nothing_ships_unnamed() {
        let g = guide();
        let generated = |id: &str| id.starts_with("keys-") && WRITTEN.iter().all(|w| w.0 != id);
        let mut named: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut words = String::new();
        for page in g.pages.iter().filter(|p| !generated(&p.id)) {
            each_inline(&page.blocks, &mut |i| match i {
                Inline::Keys { name, .. } | Inline::TryIt(name) | Inline::Key(name) => {
                    named.insert(name.clone());
                }
                _ => {}
            });
            for block in &page.blocks {
                words.push(' ');
                words.push_str(&block_text(block));
            }
        }
        let word = |name: &str| {
            words.match_indices(name).any(|(at, _)| {
                let before = words[..at].chars().next_back();
                let after = words[at + name.len()..].chars().next();
                let edge = |c: Option<char>| {
                    c.is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_'))
                };
                edge(before) && edge(after)
            })
        };
        let mut missing = Vec::new();
        for f in Function::all() {
            if !named.contains(f.name()) && !word(f.name()) {
                missing.push(format!("function {}", f.name()));
            }
        }
        for a in PagerAction::all() {
            if !named.contains(&format!("pager/{}", a.name())) && !word(a.name()) {
                missing.push(format!("pager action {}", a.name()));
            }
        }
        for name in rmut_core::command::set_names() {
            if !word(name) {
                missing.push(format!("setting {name}"));
            }
        }
        assert_eq!(missing, Vec::<String>::new(), "named in no page");
    }

    /// R140: the welcome card names only keys that exist.
    #[test]
    fn the_welcome_card_resolves() {
        let (keymap, screens) = context_parts();
        let blocks = welcome_card(&Context {
            keymap: &keymap,
            screens: &screens,
            window: WINDOW,
            config: None,
        });
        let mut unresolved = Vec::new();
        each_inline(&blocks, &mut |i| {
            if let Inline::Key(name) = i {
                unresolved.push(name.clone());
            }
        });
        assert_eq!(unresolved, Vec::<String>::new());
        assert!(blocks.len() >= 3);
    }

    /// R139: the search finds a task by the words a reader would use,
    /// its page among the first hits.
    #[test]
    fn the_search_finds_a_task() {
        let g = guide();
        for (query, page) in [
            ("attach a file", "howto-attachments"),
            ("undo", "howto-undo"),
            ("encrypt", "howto-pgp"),
            ("trash", "howto-deleting"),
            ("alias", "howto-addresses"),
            ("password", "start-account"),
        ] {
            let hits = g.search(query);
            let top: Vec<&str> = hits
                .iter()
                .take(5)
                .map(|h| g.pages[h.page].id.as_str())
                .collect();
            assert!(top.contains(&page), "{query}: {top:?}");
        }
    }

    /// Links resolve to a page and an anchor in it.
    #[test]
    fn links_go_to_pages_and_headings() {
        let g = guide();
        let at = g.find("keys-index").unwrap();
        assert_eq!(g.target(0, "keys-index"), Some((at, None)));
        assert_eq!(
            g.target(0, "keys-index#with-no-key"),
            Some((at, Some("with-no-key".into())))
        );
        assert_eq!(g.target(0, "keys-index#nope"), None);
    }
}
