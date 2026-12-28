//! The man pages as the help's reference (R138): rmut.1 and
//! rmut-egui.1 read by a roff subset of our own, the one they are
//! written in. A section (`.SH`) with a title here is a page; `.SS`
//! a heading; `.TP` an entry ([`Block::Term`]) whose anchor the
//! guide's `{set:NAME}` and links reach. What a reader would not miss
//! is dropped: `.RS`/`.RE` nesting, `.IP` tags, font changes beyond
//! bold and italic.

use super::markdown::slug;
use super::{Block, Inline, Page, Section};

/// A man page's sections that become pages: its `.SH` name, and the
/// title in the tree. A section not listed is left out.
pub struct Manual {
    pub source: &'static str,
    /// Put before a section's slug for the page's id.
    pub prefix: &'static str,
    pub titles: &'static [(&'static str, &'static str)],
}

pub const RMUT: Manual = Manual {
    source: include_str!("../../docs/rmut.1"),
    prefix: "ref",
    titles: &[
        ("DESCRIPTION", "What rmut is"),
        ("OPTIONS", "Command-line options"),
        ("MAILBOXES", "Mailboxes"),
        ("KEYS", "Keys in detail"),
        ("TRIAGE", "Triage"),
        ("RULES", "Rules"),
        ("ENTER\\-COMMAND", "Commands at the : prompt"),
        ("PATTERNS", "Patterns"),
        ("CONFIGURATION", "Settings"),
        ("FORMAT STRINGS", "Format strings"),
        ("MUTTRC IMPORT", "Importing a muttrc"),
        ("CREDENTIALS", "Passwords and tokens"),
        ("FILES", "Files"),
        ("ENVIRONMENT", "Environment variables"),
    ],
};

pub const WINDOW: Manual = Manual {
    source: include_str!("../../docs/rmut-egui.1"),
    prefix: "ref-window",
    titles: &[
        ("DESCRIPTION", "The window"),
        ("OPTIONS", "The window's options"),
        ("THE WINDOW", "The window in detail"),
        ("EDITING", "Editing in the window"),
        ("CONFIGURATION", "The window's settings"),
        ("FILES", "The window's files"),
    ],
};

/// The page id for a section of `manual`.
pub fn page_id(manual: &Manual, section: &str) -> String {
    format!("{}-{}", manual.prefix, slug(&text(section)))
}

/// The manual's sections as pages, in its order.
pub fn pages(manual: &Manual) -> Vec<Page> {
    let mut out: Vec<Page> = Vec::new();
    let mut reader = Reader::default();
    let mut current: Option<Page> = None;
    let mut lines = manual.source.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with(".\\\"") || line.starts_with("'") {
            continue;
        }
        let (request, args) = match line.strip_prefix('.') {
            Some(rest) => match rest.split_once(' ') {
                Some((r, a)) => (r, a.trim()),
                None => (rest.trim(), ""),
            },
            None => ("", line),
        };
        if request == "SH" {
            reader.end(current.as_mut());
            if let Some(page) = current.take() {
                out.push(page);
            }
            let name = args.trim_matches('"');
            current = manual
                .titles
                .iter()
                .find(|(sh, _)| *sh == name)
                .map(|(_, title)| Page {
                    id: page_id(manual, name),
                    section: Section::Reference,
                    title: title.to_string(),
                    blocks: vec![Block::Heading {
                        level: 1,
                        text: title.to_string(),
                        anchor: slug(title),
                    }],
                });
            reader = Reader::default();
            continue;
        }
        let Some(page) = current.as_mut() else {
            continue;
        };
        match request {
            "SS" => {
                reader.end(Some(page));
                let heading = text(args.trim_matches('"'));
                page.blocks.push(Block::Heading {
                    level: 2,
                    anchor: reader.anchor(&heading),
                    text: heading,
                });
            }
            "TP" => {
                reader.end(Some(page));
                // The term is the next line, a request or text.
                let Some(term_line) = lines.next() else {
                    break;
                };
                let term = line_inlines(term_line);
                let name = super::plain(&term);
                let first = name.split([',', ' ']).next().unwrap_or(&name).trim();
                reader.term = Some((term, reader.anchor_for(first)));
            }
            "PP" | "P" | "LP" | "IP" | "br" | "sp" => reader.paragraph(),
            "RS" | "RE" | "TH" | "ad" | "na" | "hy" | "nh" | "ne" | "in" | "ft" => {}
            "nf" | "EX" => {
                reader.paragraph();
                let mut code = Vec::new();
                for raw in lines.by_ref() {
                    if raw.starts_with(".fi") || raw.starts_with(".EE") {
                        break;
                    }
                    code.push(super::plain(&line_inlines(raw)));
                }
                reader.push(Block::Code(code.join("\n")));
            }
            _ => reader.text(line_inlines(line)),
        }
    }
    reader.end(current.as_mut());
    if let Some(page) = current.take() {
        out.push(page);
    }
    out
}

/// What is being read: a paragraph's inlines, and the entry they
/// belong to when a `.TP` is open.
#[derive(Default)]
struct Reader {
    para: Vec<Inline>,
    term: Option<(Vec<Inline>, String)>,
    body: Vec<Vec<Inline>>,
    done: Vec<Block>,
    anchors: Vec<String>,
}

impl Reader {
    /// An anchor not taken yet on this page.
    fn anchor(&mut self, text: &str) -> String {
        let base = slug(text);
        let mut anchor = base.clone();
        let mut n = 2;
        while self.anchors.contains(&anchor) {
            anchor = format!("{base}-{n}");
            n += 1;
        }
        self.anchors.push(anchor.clone());
        anchor
    }

    fn anchor_for(&mut self, name: &str) -> String {
        self.anchor(name)
    }

    fn text(&mut self, inlines: Vec<Inline>) {
        if inlines.is_empty() {
            return;
        }
        if !self.para.is_empty() {
            self.para.push(Inline::Text(" ".into()));
        }
        self.para.extend(inlines);
    }

    fn paragraph(&mut self) {
        let para = merge(std::mem::take(&mut self.para));
        if para.is_empty() {
            return;
        }
        match self.term.is_some() {
            true => self.body.push(para),
            false => self.done.push(Block::Para(para)),
        }
    }

    fn push(&mut self, block: Block) {
        // A code block inside an entry ends the entry's text there.
        self.close_term();
        self.done.push(block);
    }

    fn close_term(&mut self) {
        if let Some((term, anchor)) = self.term.take() {
            self.done.push(Block::Term {
                term,
                anchor,
                body: std::mem::take(&mut self.body),
            });
        }
    }

    /// Everything read goes onto `page`.
    fn end(&mut self, page: Option<&mut Page>) {
        self.paragraph();
        self.close_term();
        if let Some(page) = page {
            page.blocks.append(&mut self.done);
        }
        self.done.clear();
    }
}

/// Adjacent text joined, so a paragraph is a few runs, not a word a
/// run.
fn merge(inlines: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for inline in inlines {
        match (out.last_mut(), inline) {
            (Some(Inline::Text(a)), Inline::Text(b)) => a.push_str(&b),
            (_, inline) => out.push(inline),
        }
    }
    while matches!(out.last(), Some(Inline::Text(t)) if t.trim().is_empty()) {
        out.pop();
    }
    out
}

/// One line of the source as inlines: a font request (`.B`, `.BR`,
/// ...) or text with `\fB` changes in it.
fn line_inlines(line: &str) -> Vec<Inline> {
    let Some(rest) = line.strip_prefix('.') else {
        return styled(line);
    };
    let (request, args) = rest.split_once(' ').unwrap_or((rest, ""));
    let fonts: &[char] = match request {
        "B" => &['B'],
        "I" => &['I'],
        "BR" => &['B', 'R'],
        "RB" => &['R', 'B'],
        "IR" => &['I', 'R'],
        "RI" => &['R', 'I'],
        "BI" => &['B', 'I'],
        "IB" => &['I', 'B'],
        // Any other request on a term line: its text as it is.
        _ => return styled(args),
    };
    let words = arguments(args);
    if fonts.len() == 1 {
        return vec![font(fonts[0], text(&words.join(" ")))];
    }
    // The alternating requests run their arguments together.
    words
        .iter()
        .enumerate()
        .map(|(i, word)| font(fonts[i % 2], text(word)))
        .filter(|i| !matches!(i, Inline::Text(t) if t.is_empty()))
        .collect()
}

fn font(which: char, text: String) -> Inline {
    match which {
        'B' => Inline::Strong(text),
        'I' => Inline::Em(text),
        _ => Inline::Text(text),
    }
}

/// A request's arguments: words, or "quoted words".
fn arguments(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in args.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            ' ' if !quoted => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                any = false;
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

/// Text with `\fB`, `\fI`, `\fR` and `\fP` in it.
fn styled(line: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut current = 'R';
    let mut rest = line;
    while let Some(at) = rest.find("\\f") {
        let (before, after) = rest.split_at(at);
        if !before.is_empty() {
            out.push(font(current, text(before)));
        }
        let mut chars = after[2..].chars();
        current = match chars.next() {
            Some('B') => 'B',
            Some('I') => 'I',
            _ => 'R',
        };
        rest = chars.as_str();
    }
    if !rest.is_empty() {
        out.push(font(current, text(rest)));
    }
    out
}

/// The escapes the pages use, as plain text. An em dash reads as a
/// hyphen and an arrow as `>`: the classic look's font has neither.
pub fn text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('-') => out.push('-'),
            Some('e') | Some('\\') => out.push('\\'),
            Some('&') | Some('c') => {}
            Some('.') => out.push('.'),
            Some(' ') => out.push(' '),
            Some('(') => {
                let name: String = chars.by_ref().take(2).collect();
                out.push_str(match name.as_str() {
                    "em" | "en" => "-",
                    "->" => ">",
                    "dq" => "\"",
                    "aq" => "'",
                    "bu" => "*",
                    "lq" | "rq" => "\"",
                    _ => "",
                });
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Manual = Manual {
        source: ".TH X 1\n.SH NAME\nx \\- a test\n.SH KEYS\nSome \\fBbold\\fR text\nand more.\n.PP\nSecond.\n.SS Index\n.TP\n.B q\nquit, see\n.BR rmut (1)\n\\(em and \\(-> on\n.TP\n.BR sort \" (\" reverse )\nthe order\n.nf\ncode \\- line\n.fi\nafter\n.SH SEE ALSO\nnothing\n",
        prefix: "t",
        titles: &[("KEYS", "Keys")],
    };

    #[test]
    fn sections_terms_and_text() {
        let pages = pages(&SAMPLE);
        assert_eq!(pages.len(), 1, "NAME and SEE ALSO are left out");
        let page = &pages[0];
        assert_eq!(page.id, "t-keys");
        assert_eq!(page.title, "Keys");
        assert_eq!(
            page.blocks,
            vec![
                Block::Heading {
                    level: 1,
                    text: "Keys".into(),
                    anchor: "keys".into()
                },
                Block::Para(vec![
                    Inline::Text("Some ".into()),
                    Inline::Strong("bold".into()),
                    Inline::Text(" text and more.".into()),
                ]),
                Block::Para(vec![Inline::Text("Second.".into())]),
                Block::Heading {
                    level: 2,
                    text: "Index".into(),
                    anchor: "index".into()
                },
                Block::Term {
                    term: vec![Inline::Strong("q".into())],
                    anchor: "q".into(),
                    body: vec![vec![
                        Inline::Text("quit, see ".into()),
                        Inline::Strong("rmut".into()),
                        Inline::Text("(1) - and > on".into()),
                    ]],
                },
                Block::Term {
                    term: vec![
                        Inline::Strong("sort".into()),
                        Inline::Text(" (".into()),
                        Inline::Strong("reverse".into()),
                        Inline::Text(")".into()),
                    ],
                    anchor: "sort".into(),
                    body: vec![vec![Inline::Text("the order".into())]],
                },
                Block::Code("code - line".into()),
                Block::Para(vec![Inline::Text("after".into())]),
            ]
        );
    }

    /// Both man pages read: every section with a title is a page, and
    /// no em dash or arrow is left to draw.
    #[test]
    fn the_man_pages_read() {
        for manual in [&RMUT, &WINDOW] {
            let pages = pages(manual);
            assert_eq!(pages.len(), manual.titles.len(), "{}", manual.prefix);
            for page in &pages {
                let all: String = page.blocks.iter().map(super::super::block_text).collect();
                assert!(
                    !all.contains('\u{2014}') && !all.contains('\u{2192}'),
                    "{}",
                    page.id
                );
                assert!(
                    !all.contains("\\f") && !all.contains("\\("),
                    "{}: {all}",
                    page.id
                );
            }
        }
        let settings = pages(&RMUT)
            .into_iter()
            .find(|p| p.id == "ref-configuration")
            .unwrap();
        assert!(
            settings
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Term { anchor, .. } if anchor == "address-history"))
        );
    }
}
