//! The Markdown the guide's pages are written in (R137): a subset of
//! our own, enough for a page that teaches and small enough to read in
//! one sitting. No HTML, no nesting beyond a list's own lines.
//!
//! Blocks: `#`, `##`, `###` headings (an explicit `{#anchor}` at the
//! end, else one made from the words); paragraphs; `- ` or `* ` and
//! `1. ` lists, a line indented two spaces continuing the item; fenced
//! code; `> ` notes; tables of `|` rows under a `|---|` line.
//!
//! Inlines: `**strong**`, `*emphasis*`, `` `code` ``, `[text](page)`
//! and `[text](page#anchor)` or `[text](#anchor)` links, `{key:NAME}`
//! (the keys bound to a function now), `{kbd:Ctrl+A}` (a fixed key)
//! and `{set:NAME}` (a setting), `{try:NAME}` (a button that runs the
//! function, R140). A backslash takes the next character as it is.

use super::{Block, Inline};

/// A page's text as blocks.
pub fn parse(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            i += 1;
            continue;
        }
        if let Some(fence) = trimmed.trim_start().strip_prefix("```") {
            let _ = fence;
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            i += 1;
            blocks.push(Block::Code(code.join("\n")));
            continue;
        }
        if let Some((level, rest)) = heading(trimmed) {
            let (text, anchor) = match rest.rsplit_once("{#") {
                Some((text, tail)) if tail.ends_with('}') => (
                    text.trim().to_string(),
                    tail.trim_end_matches('}').to_string(),
                ),
                _ => (rest.trim().to_string(), slug(rest)),
            };
            blocks.push(Block::Heading {
                level,
                text,
                anchor,
            });
            i += 1;
            continue;
        }
        if trimmed.starts_with('|') {
            let mut rows: Vec<Vec<Vec<Inline>>> = Vec::new();
            let mut head = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                let cells = cells(lines[i]);
                let rule = cells
                    .iter()
                    .all(|c| !c.is_empty() && c.chars().all(|ch| "-: ".contains(ch)));
                match rule {
                    true => head = rows.pop().unwrap_or_default(),
                    false => rows.push(cells.iter().map(|c| inlines(c)).collect()),
                }
                i += 1;
            }
            blocks.push(Block::Table { head, rows });
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            let mut text = vec![rest.trim().to_string()];
            i += 1;
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                text.push(lines[i].trim_start()[1..].trim().to_string());
                i += 1;
            }
            blocks.push(Block::Note(inlines(&text.join(" "))));
            continue;
        }
        if let Some((ordered, _)) = item(trimmed) {
            let mut items = Vec::new();
            while i < lines.len() {
                let Some((o, rest)) = item(lines[i].trim_end()) else {
                    break;
                };
                if o != ordered {
                    break;
                }
                let mut text = vec![rest.trim().to_string()];
                i += 1;
                while i < lines.len()
                    && lines[i].starts_with("  ")
                    && !lines[i].trim().is_empty()
                    && item(lines[i].trim_end()).is_none()
                {
                    text.push(lines[i].trim().to_string());
                    i += 1;
                }
                items.push(inlines(&text.join(" ")));
            }
            blocks.push(Block::List { ordered, items });
            continue;
        }
        let mut text = Vec::new();
        while i < lines.len() {
            let l = lines[i].trim_end();
            if l.trim().is_empty()
                || heading(l).is_some()
                || item(l).is_some()
                || l.starts_with('|')
                || l.starts_with('>')
                || l.trim_start().starts_with("```")
            {
                break;
            }
            text.push(l.trim().to_string());
            i += 1;
        }
        blocks.push(Block::Para(inlines(&text.join(" "))));
    }
    blocks
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    match (1..=3).contains(&hashes) {
        true => line[hashes..]
            .strip_prefix(' ')
            .map(|rest| (hashes as u8, rest)),
        false => None,
    }
}

/// A list item's start: `- `, `* ` or `1. `.
fn item(line: &str) -> Option<(bool, &str)> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some((false, rest));
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    match digits {
        0 => None,
        n => line[n..].strip_prefix(". ").map(|rest| (true, rest)),
    }
}

/// A table row's cells, the outer bars dropped.
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let inner = line.strip_prefix('|').unwrap_or(line);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut out = Vec::new();
    let mut cell = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    if next != '|' {
                        cell.push('\\');
                    }
                    cell.push(next);
                }
            }
            '|' => out.push(std::mem::take(&mut cell).trim().to_string()),
            c => cell.push(c),
        }
    }
    out.push(cell.trim().to_string());
    out
}

/// An anchor from a heading's words: lower case, letters and digits,
/// words joined with `-`.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        if !out.is_empty() {
            out.push('-');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

/// A run of text as inlines.
pub fn inlines(text: &str) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut i = 0;
    let flush = |plain: &mut String, out: &mut Vec<Inline>| {
        if !plain.is_empty() {
            out.push(Inline::Text(std::mem::take(plain)));
        }
    };
    // The text up to `end` from `from`, if `end` closes it.
    let until = |from: usize, end: &str| -> Option<(String, usize)> {
        let end: Vec<char> = end.chars().collect();
        let mut j = from;
        while j + end.len() <= chars.len() {
            if chars[j..j + end.len()] == end[..] {
                return Some((chars[from..j].iter().collect(), j + end.len()));
            }
            j += 1;
        }
        None
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            plain.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '`'
            && let Some((code, next)) = until(i + 1, "`")
        {
            flush(&mut plain, &mut out);
            out.push(Inline::Code(code));
            i = next;
            continue;
        }
        if c == '*'
            && chars.get(i + 1) == Some(&'*')
            && let Some((strong, next)) = until(i + 2, "**")
        {
            flush(&mut plain, &mut out);
            out.push(Inline::Strong(strong));
            i = next;
            continue;
        }
        if c == '*'
            && chars.get(i + 1).is_some_and(|n| !n.is_whitespace())
            && let Some((em, next)) = until(i + 1, "*")
        {
            flush(&mut plain, &mut out);
            out.push(Inline::Em(em));
            i = next;
            continue;
        }
        if c == '['
            && let Some((label, after)) = until(i + 1, "](")
            && let Some((target, next)) = until(after, ")")
        {
            flush(&mut plain, &mut out);
            out.push(Inline::Link {
                text: label,
                target,
            });
            i = next;
            continue;
        }
        if c == '{'
            && let Some((inner, next)) = until(i + 1, "}")
            && let Some((kind, name)) = inner.split_once(':')
            && matches!(kind, "key" | "kbd" | "set" | "try")
        {
            flush(&mut plain, &mut out);
            let name = name.trim().to_string();
            out.push(match kind {
                "key" => Inline::Key(name),
                "kbd" => Inline::Kbd(name),
                "try" => Inline::Try(name),
                _ => Inline::Set(name),
            });
            i = next;
            continue;
        }
        plain.push(c);
        i += 1;
    }
    flush(&mut plain, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_of_every_kind() {
        let text = "# Title\n\nA paragraph\nover two lines.\n\n## A part {#part}\n\n- one\n  more\n- two\n\n1. first\n2. second\n\n> a note\n\n| Key | What |\n|---|---|\n| `a` | alias |\n\n```\ncode here\n```\n";
        let blocks = parse(text);
        assert_eq!(
            blocks,
            vec![
                Block::Heading {
                    level: 1,
                    text: "Title".into(),
                    anchor: "title".into()
                },
                Block::Para(vec![Inline::Text("A paragraph over two lines.".into())]),
                Block::Heading {
                    level: 2,
                    text: "A part".into(),
                    anchor: "part".into()
                },
                Block::List {
                    ordered: false,
                    items: vec![
                        vec![Inline::Text("one more".into())],
                        vec![Inline::Text("two".into())]
                    ]
                },
                Block::List {
                    ordered: true,
                    items: vec![
                        vec![Inline::Text("first".into())],
                        vec![Inline::Text("second".into())]
                    ]
                },
                Block::Note(vec![Inline::Text("a note".into())]),
                Block::Table {
                    head: vec![
                        vec![Inline::Text("Key".into())],
                        vec![Inline::Text("What".into())]
                    ],
                    rows: vec![vec![
                        vec![Inline::Code("a".into())],
                        vec![Inline::Text("alias".into())]
                    ]]
                },
                Block::Code("code here".into()),
            ]
        );
    }

    #[test]
    fn inlines_of_every_kind() {
        assert_eq!(
            inlines(
                "Press {key:reply} or {kbd:Ctrl+A}, see [patterns](patterns#dates), **bold** *it* `x` {set:sort} \\*not\\*"
            ),
            vec![
                Inline::Text("Press ".into()),
                Inline::Key("reply".into()),
                Inline::Text(" or ".into()),
                Inline::Kbd("Ctrl+A".into()),
                Inline::Text(", see ".into()),
                Inline::Link {
                    text: "patterns".into(),
                    target: "patterns#dates".into()
                },
                Inline::Text(", ".into()),
                Inline::Strong("bold".into()),
                Inline::Text(" ".into()),
                Inline::Em("it".into()),
                Inline::Text(" ".into()),
                Inline::Code("x".into()),
                Inline::Text(" ".into()),
                Inline::Set("sort".into()),
                Inline::Text(" *not*".into()),
            ]
        );
        // Unclosed markers stay text.
        assert_eq!(
            inlines("a * b [c d {e"),
            vec![Inline::Text("a * b [c d {e".into())]
        );
    }

    #[test]
    fn slugs_are_words_joined() {
        assert_eq!(slug("Tags, and acting on many!"), "tags-and-acting-on-many");
        assert_eq!(slug("Až příště"), "až-příště");
    }
}
