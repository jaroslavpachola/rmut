use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Local, TimeZone};
use mailparse::{MailHeaderMap, ParsedMail};

use crate::maildir::MailFile;
use crate::rfc2047;

/// Summary of one message for the index view.
#[derive(Debug, Clone)]
pub struct Envelope {
    pub file: MailFile,
    /// Short display form of the sender (name when there is one).
    pub from: String,
    /// The whole decoded From header, so `~f` can match the address
    /// too, like mutt (empty in entries from a pre-1.24 header cache).
    pub from_full: String,
    pub subject: String,
    /// Unix epoch seconds from the Date header, 0 if missing/unparsable.
    pub date: i64,
    /// Normalized `<...>` Message-ID, if present.
    pub msg_id: Option<String>,
    /// References chain (oldest first), In-Reply-To appended if novel.
    pub references: Vec<String>,
    /// Runtime tag mark (mutt's `t`); never persisted.
    pub tagged: bool,
    /// Bare lowercase To / Cc addresses, for the "addressed to me"
    /// index mark.
    pub to: Vec<String>,
    pub cc: Vec<String>,
    /// Who the mail went to, as mutt's index names it in place of the
    /// author when I wrote it: `To <first To>`, else `Cc ...`, else
    /// `Bcc ...`, each by name when it has one (`addressee`). None with
    /// no recipient at all.
    pub addressee: Option<String>,
    /// Body line count for `%l`; None for header-only IMAP cache
    /// files, whose `%?l?…&…?` else branch shows until the body is
    /// fetched.
    pub lines: Option<usize>,
    /// Mailing-list name from List-Id, for `%L` (`To <name>`).
    pub list: Option<String>,
    /// mutt's X-Label header, for `%y`, `~y`, and sort by label.
    pub label: Option<String>,
    /// The user broke this message out of its thread: rmut's own
    /// `X-Rmut-Thread: broken`, written by break-thread. mutt has
    /// nothing like it and its subject grouping hangs a broken
    /// message straight back where it was; rmut's break-thread
    /// sticks instead, and this is the header that makes it.
    pub broken: bool,
    /// The top-level Content-Type says files ride along: a
    /// multipart/mixed, or a single part that is not text. Read from
    /// the header, so an IMAP envelope knows before its body is
    /// fetched; a mixed body inside a signed or encrypted one is not
    /// seen (mutt's `%X` counts the parts, which needs the body).
    pub attachments: bool,
}

/// The header break-thread leaves behind, so that the subject
/// grouping knows to leave the message alone.
pub const BROKEN_HEADER: &str = "X-Rmut-Thread";
const BROKEN_VALUE: &str = "broken";

/// Header text on its way to a one-line slot in the display. A tab
/// or a stray control character would be written to the terminal as
/// it stands: a tab jumps to the next tab stop, pushing the rest of
/// an index row past the window edge and wrapping it onto a second
/// line. Mail carries them often enough (a header the sender folded
/// by hand, an RFC 2047 word that decoded to one), so every such
/// field passes through here.
pub fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| match c.is_control() {
            true => ' ',
            false => c,
        })
        .collect()
}

/// mutt's list-action menu, in its order: the RFC 2369 List-* headers
/// a message may carry, each with the URL mutt would act on. mutt
/// takes the first `<mailto:...>` in the header and nothing else;
/// here a header holding only other schemes keeps its first URL, so
/// the answer can be "only mailto: is supported" rather than "none".
pub const LIST_ACTIONS: [(&str, &str); 6] = [
    ("Help", "List-Help"),
    ("Post", "List-Post"),
    ("Subscribe", "List-Subscribe"),
    ("Unsubscribe", "List-Unsubscribe"),
    ("Archives", "List-Archive"),
    ("Owner", "List-Owner"),
];

/// The list actions a raw message offers: one entry per action in
/// [`LIST_ACTIONS`] order, None where the header is absent.
pub fn list_actions(raw: &[u8]) -> Vec<(&'static str, Option<String>)> {
    let headers = mailparse::parse_headers(raw)
        .map(|(headers, _)| headers)
        .unwrap_or_default();
    LIST_ACTIONS
        .iter()
        .map(|&(name, header)| {
            let url = headers
                .get_first_value(header)
                .and_then(|value| list_url(&value));
            (name, url)
        })
        .collect()
}

/// mutt's mutt_parse_list_header: the first `<mailto:...>` among the
/// angle-bracketed URLs of a List-* value, else the first URL of any
/// scheme (mutt would have nothing; this lets the error name it).
fn list_url(value: &str) -> Option<String> {
    let urls: Vec<&str> = value
        .split('<')
        .skip(1)
        .filter_map(|rest| rest.split_once('>').map(|(url, _)| url.trim()))
        .filter(|url| !url.is_empty())
        .collect();
    urls.iter()
        .find(|url| url.to_ascii_lowercase().starts_with("mailto:"))
        .or(urls.first())
        .map(|url| url.to_string())
}

/// How deep a message's parts may nest. mailparse and the walks over
/// what it builds recurse once per level, and a crafted message a few
/// KB per thousand levels would overflow the stack, which aborts the
/// process rather than failing the one message. Real mail nests a
/// handful deep.
pub const MAX_NESTING: usize = 64;

/// A message parsed into its parts, refused when they nest deeper
/// than [`MAX_NESTING`]: every parse of a whole message goes through
/// here rather than `mailparse::parse_mail`.
pub fn parse(raw: &[u8]) -> Result<ParsedMail<'_>> {
    if nesting(raw) > MAX_NESTING {
        anyhow::bail!("the message's parts nest more than {MAX_NESTING} deep");
    }
    Ok(mailparse::parse_mail(raw)?)
}

/// How deep the multipart parts of `raw` nest, read off its
/// Content-Type headers and closing boundaries in one pass, without
/// the recursion it guards against: each multipart opens a level that
/// its `--boundary--` line closes. A header-looking line inside a body
/// only makes the count higher. Stops counting past [`MAX_NESTING`].
fn nesting(raw: &[u8]) -> usize {
    let mut open: Vec<String> = Vec::new();
    let mut deepest = 0;
    let mut lines = raw.split(|&b| b == b'\n').peekable();
    while let Some(line) = lines.next() {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let name = b"content-type:";
        if line.len() >= name.len() && line[..name.len()].eq_ignore_ascii_case(name) {
            let mut value = String::from_utf8_lossy(&line[name.len()..]).into_owned();
            while let Some(next) = lines.peek()
                && next.first().is_some_and(|b| *b == b' ' || *b == b'\t')
            {
                value.push_str(&String::from_utf8_lossy(next));
                lines.next();
            }
            let ctype = mailparse::parse_content_type(&value);
            if ctype.mimetype.starts_with("multipart/")
                && let Some(boundary) = ctype.params.get("boundary")
            {
                open.push(format!("--{boundary}--"));
                deepest = deepest.max(open.len());
                if deepest > MAX_NESTING {
                    return deepest;
                }
            }
        } else if line.starts_with(b"--")
            && let Some(at) = open
                .iter()
                .rposition(|close| line.starts_with(close.as_bytes()))
        {
            open.truncate(at);
        }
    }
    deepest
}

pub fn envelope(file: MailFile) -> Result<Envelope> {
    let raw = fs::read(&file.path).with_context(|| format!("reading {}", file.path.display()))?;
    // Headers only: the index needs nothing from the parts.
    let (headers, _) = mailparse::parse_headers(&raw)
        .with_context(|| format!("parsing {}", file.path.display()))?;
    let headers: &[mailparse::MailHeader] = &headers;
    let from_full = one_line(&rfc2047::first(headers, "From").unwrap_or_default());
    let from = if from_full.trim().is_empty() {
        "(unknown)".into()
    } else {
        short_from(&from_full)
    };
    let subject = rfc2047::first(headers, "Subject")
        .map(|s| one_line(&s))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "(no subject)".into());
    let date = headers
        .get_first_value("Date")
        .and_then(|d| mailparse::dateparse(&d).ok())
        .unwrap_or(0);
    let msg_id = headers
        .get_first_value("Message-ID")
        .and_then(|v| parse_msg_ids(&v).into_iter().next());
    let to_field = rfc2047::all(headers, "To").join(", ");
    let cc_field = rfc2047::all(headers, "Cc").join(", ");
    let bcc_field = rfc2047::all(headers, "Bcc").join(", ");
    let addressee = addressee(&to_field, &cc_field, &bcc_field);
    let to = field_addresses(&to_field);
    let cc = field_addresses(&cc_field);
    let mut references = headers
        .get_first_value("References")
        .map(|v| parse_msg_ids(&v))
        .unwrap_or_default();
    if let Some(irt) = headers.get_first_value("In-Reply-To")
        && let Some(id) = parse_msg_ids(&irt).into_iter().next()
        && references.last() != Some(&id)
    {
        references.push(id);
    }
    // Only the nearest ancestors count for threading; a crafted header
    // naming thousands would sit in memory and in the header cache.
    let far = references
        .len()
        .saturating_sub(crate::thread::MAX_REFERENCES);
    references.drain(..far);
    let lines = if headers.get_first_value("X-Rmut-Partial").is_some() {
        None // header-only IMAP cache file: the body is elsewhere
    } else {
        Some(body_lines(&raw))
    };
    let list = rfc2047::first(headers, "List-Id")
        .and_then(|v| list_name(&v))
        .map(|n| one_line(&n));
    let label = rfc2047::first(headers, "X-Label")
        .map(|v| one_line(&v))
        .filter(|v| !v.trim().is_empty());
    let broken = headers
        .get_first_value(BROKEN_HEADER)
        .is_some_and(|v| v.trim().eq_ignore_ascii_case(BROKEN_VALUE));
    let attachments = headers
        .get_first_value("Content-Type")
        .is_some_and(|v| carries_files(&mailparse::parse_content_type(&v).mimetype));
    Ok(Envelope {
        file,
        from,
        from_full,
        subject,
        date,
        msg_id,
        references,
        tagged: false,
        to,
        cc,
        addressee,
        lines,
        list,
        label,
        broken,
        attachments,
    })
}

/// mutt's `make_from` for mail I wrote: the first To by name (or
/// address), prefixed `To `, else the first Cc, else the first Bcc.
/// None when all three are empty.
pub fn addressee(to: &str, cc: &str, bcc: &str) -> Option<String> {
    [("To", to), ("Cc", cc), ("Bcc", bcc)]
        .into_iter()
        .find(|(_, field)| !field.trim().is_empty())
        .map(|(prefix, field)| one_line(&format!("{prefix} {}", short_from(field))))
}

/// Whether a message of top-level type `mimetype` carries files: a
/// mixed multipart, or one part that is no text and no other
/// multipart (alternative, related, signed, encrypted).
fn carries_files(mimetype: &str) -> bool {
    let mimetype = mimetype.to_ascii_lowercase();
    match mimetype.split_once('/') {
        Some(("multipart", sub)) => sub == "mixed",
        Some(("text", _)) | None => false,
        Some(_) => true,
    }
}

/// Lines in the body part (after the first blank line), counted on the
/// raw bytes, cheap enough to do for every envelope.
pub fn body_lines(raw: &[u8]) -> usize {
    let mut offset = None;
    let mut i = 0;
    while i < raw.len() {
        let Some(end) = raw[i..].iter().position(|&b| b == b'\n').map(|p| i + p) else {
            break;
        };
        let line = &raw[i..end];
        if line.is_empty() || line == b"\r" {
            offset = Some(end + 1);
            break;
        }
        i = end + 1;
    }
    let Some(offset) = offset else { return 0 };
    let body = &raw[offset..];
    body.iter().filter(|&&b| b == b'\n').count()
        + usize::from(!body.is_empty() && !body.ends_with(b"\n"))
}

/// A short list name from a List-Id value: the display name when
/// there is one ("Dev talk <dev.lists.example.com>"), otherwise the
/// id's first dot-separated label.
fn list_name(value: &str) -> Option<String> {
    if let Some((name, _)) = value.split_once('<') {
        let name = name.trim().trim_matches('"').trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    let inner = value.trim().trim_start_matches('<').trim_end_matches('>');
    let label = inner.split('.').next().unwrap_or(inner).trim();
    (!label.is_empty()).then(|| label.to_string())
}

/// Bare lowercase addresses in an address header value.
fn field_addresses(value: &str) -> Vec<String> {
    mailboxes(value)
        .into_iter()
        .map(|m| m.addr.to_lowercase())
        .collect()
}

/// Every mailbox an address field names, the members of a group
/// among them, in order; none when it does not parse.
pub fn mailboxes(field: &str) -> Vec<mailparse::SingleInfo> {
    let Ok(list) = mailparse::addrparse(field) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for addr in list.into_inner() {
        match addr {
            mailparse::MailAddr::Single(single) => out.push(single),
            mailparse::MailAddr::Group(group) => out.extend(group.addrs),
        }
    }
    out
}

/// Extract all `<...>` message-id tokens from a header value.
pub fn parse_msg_ids(value: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find('<') {
        let Some(len) = rest[start..].find('>') else {
            break;
        };
        ids.push(rest[start..=start + len].to_string());
        rest = &rest[start + len + 1..];
    }
    ids
}

/// Display name if present, otherwise the bare address.
pub fn short_from(from: &str) -> String {
    if let Ok(list) = mailparse::addrparse(from) {
        for addr in list.iter() {
            match addr {
                mailparse::MailAddr::Single(info) => {
                    return match &info.display_name {
                        Some(name) if !name.trim().is_empty() => name.clone(),
                        _ => info.addr.clone(),
                    };
                }
                mailparse::MailAddr::Group(group) => {
                    if let Some(info) = group.addrs.first() {
                        return info
                            .display_name
                            .clone()
                            .unwrap_or_else(|| info.addr.clone());
                    }
                }
            }
        }
    }
    from.trim().to_string()
}

pub fn format_index_date(epoch: i64) -> String {
    format_index_date_with(epoch, None)
}

/// Index date column, with an optional strftime override (mutt's
/// date_format); "%b %e" when unset, like mutt's default index date.
pub fn format_index_date_with(epoch: i64, format: Option<&str>) -> String {
    match Local.timestamp_opt(epoch, 0) {
        chrono::LocalResult::Single(dt) | chrono::LocalResult::Ambiguous(dt, _) => {
            dt.format(format.unwrap_or("%b %e")).to_string()
        }
        chrono::LocalResult::None => "      ".into(),
    }
}

/// A date as a mail list shows it, relative to `now`: the time today,
/// the weekday within the week before, day and month this year, and
/// the year too before that. Both are epoch seconds, read in local
/// time; a date that cannot be read is empty.
pub fn relative_date(epoch: i64, now: i64) -> String {
    let (Some(then), Some(now)) = (local(epoch), local(now)) else {
        return String::new();
    };
    let days = (now.date_naive() - then.date_naive()).num_days();
    let format = match days {
        0 => "%H:%M",
        1..=6 => "%a",
        _ if then.format("%Y").to_string() == now.format("%Y").to_string() => "%-d %b",
        _ => "%-d %b %Y",
    };
    then.format(format).to_string()
}

fn local(epoch: i64) -> Option<chrono::DateTime<Local>> {
    match Local.timestamp_opt(epoch, 0) {
        chrono::LocalResult::Single(dt) | chrono::LocalResult::Ambiguous(dt, _) => Some(dt),
        chrono::LocalResult::None => None,
    }
}

/// Full message ready for the pager: mutt-style brief header block, the
/// complete header list for the `h` toggle, and the decoded text body.
#[derive(Debug, Clone)]
pub struct MessageView {
    pub brief: Vec<(String, String)>,
    pub all: Vec<(String, String)>,
    pub body: String,
}

/// mutt's ignore/unignore/hdr_order: which headers the pager's brief
/// view shows, and in what order. Entries are lowercase name
/// prefixes; `*` matches everything; unignore wins over ignore.
#[derive(Debug, Clone)]
pub struct HeaderRules {
    pub ignore: Vec<String>,
    pub unignore: Vec<String>,
    pub order: Vec<String>,
}

impl Default for HeaderRules {
    /// The classic view: everything hidden except the usual five, in
    /// their usual order.
    fn default() -> HeaderRules {
        let five = || {
            ["date", "from", "to", "cc", "subject"]
                .map(String::from)
                .to_vec()
        };
        HeaderRules {
            ignore: vec!["*".into()],
            unignore: five(),
            order: five(),
        }
    }
}

fn prefix_match(prefixes: &[String], name: &str) -> bool {
    prefixes.iter().any(|p| p == "*" || name.starts_with(p))
}

/// The brief header view under `rules`: weeded (ignore minus
/// unignore), then sorted by hdr_order position; unlisted names
/// keep message order after the listed ones.
pub fn weed(all: &[(String, String)], rules: &HeaderRules) -> Vec<(String, String)> {
    let mut shown: Vec<(String, String)> = all
        .iter()
        .filter(|(name, _)| {
            let name = name.to_lowercase();
            !prefix_match(&rules.ignore, &name) || prefix_match(&rules.unignore, &name)
        })
        .cloned()
        .collect();
    shown.sort_by_key(|(name, _)| {
        let name = name.to_lowercase();
        rules
            .order
            .iter()
            .position(|p| name.starts_with(p))
            .unwrap_or(rules.order.len())
    });
    shown
}

/// Everything the pager needs to turn a message into text: mutt's
/// auto_view filters, the header weeding rules, $reflow_text and
/// $alternative_order.
#[derive(Debug, Clone)]
pub struct Display {
    /// MIME type → shell command rendering the part (stdin → stdout),
    /// mutt's auto_view. Types are lowercase.
    pub filters: std::collections::HashMap<String, String>,
    pub rules: HeaderRules,
    /// mutt's $reflow_text: put a `format=flowed` part back into
    /// paragraphs rather than keeping the sender's line breaks.
    pub reflow: bool,
    /// mutt's $alternative_order: MIME types (`text/*` allowed), most
    /// wanted first, consulted before anything else in a
    /// multipart/alternative.
    pub alternative_order: Vec<String>,
    /// text/html through [`crate::html::to_text`] when no auto_view
    /// filter claims it (`[pager] html`; "raw" restores mutt's
    /// literal source view). Not mutt's; on by default.
    pub html_to_text: bool,
}

impl Default for Display {
    fn default() -> Display {
        Display {
            filters: std::collections::HashMap::new(),
            rules: HeaderRules::default(),
            reflow: true,
            alternative_order: Vec::new(),
            html_to_text: true,
        }
    }
}

pub fn load(path: &Path) -> Result<MessageView> {
    load_with(path, &Display::default())
}

/// Like `load`, but under an explicit `Display`.
pub fn load_with(path: &Path, disp: &Display) -> Result<MessageView> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    load_bytes(&raw, disp).with_context(|| format!("parsing {}", path.display()))
}

/// `load_with` of a message in memory (one opened by PGP, say).
pub fn load_bytes(raw: &[u8], disp: &Display) -> Result<MessageView> {
    let mail = parse(raw)?;
    let all: Vec<(String, String)> = mail
        .headers
        .iter()
        .map(|h| (h.get_key(), one_line(&rfc2047::value(h))))
        .collect();
    let brief = weed(&all, &disp.rules);
    let mut body = String::new();
    if !render(&mail, disp, &mut body, 0) && body.is_empty() {
        body = "[-- no displayable text part --]".into();
    }
    Ok(MessageView { brief, all, body })
}

/// Render a MIME entity that is not a file of its own (the plaintext
/// gpg hands back for a PGP/MIME message) exactly as the pager
/// renders a message body: the whole tree, attachments announced,
/// filters applied. Text that is not MIME at all comes back as it is.
pub fn render_entity(raw: &[u8], disp: &Display) -> String {
    let Ok(mail) = parse(raw) else {
        return String::from_utf8_lossy(raw).into_owned();
    };
    let mut out = String::new();
    // Nothing displayable means it was not really a MIME entity (a
    // sender who armored plain text without headers): show the text.
    if !render(&mail, disp, &mut out, 0) || out.trim().is_empty() {
        return String::from_utf8_lossy(raw).into_owned();
    }
    out
}

/// Mutt's pager rendering: the whole MIME tree, depth-first. Text
/// parts (any subtype, like mutt, including raw html) and filtered
/// types show inline, multipart/alternative collapses to its best
/// subpart, message/rfc822 shows its weeded headers then its own
/// tree, and every subpart of a multipart is announced with mutt's
/// `[-- Attachment #N --]` / `[-- Type: ... --]` marker block. Parts
/// that cannot display leave a one-line stub. Returns whether
/// anything actually displayed (as opposed to only stubs), so the
/// caller can tell an empty body from an undisplayable message.
fn render(part: &ParsedMail, disp: &Display, out: &mut String, depth: usize) -> bool {
    // A message embedded in a message embedded in ... nests with no
    // multipart for `parse` to count, one level per few bytes.
    if depth > MAX_NESTING {
        gap(out);
        let _ = writeln!(
            out,
            "[-- parts nested more than {MAX_NESTING} deep not shown --]"
        );
        return false;
    }
    let ty = part.ctype.mimetype.clone();
    if ty == "multipart/alternative" {
        return match pick_alternative(&part.subparts, disp) {
            Some(best) => render(best, disp, out, depth + 1),
            None => {
                gap(out);
                out.push_str("[-- multipart/alternative: no displayable part --]\n");
                false
            }
        };
    }
    if ty.starts_with("multipart/") {
        let mut shown = false;
        for (i, sub) in part.subparts.iter().enumerate() {
            marker(sub, i + 1, out);
            shown |= render(sub, disp, out, depth + 1);
        }
        return shown;
    }
    if let Some(command) = disp.filters.get(&ty) {
        gap(out);
        let text = part
            .get_body_raw()
            .map_err(anyhow::Error::from)
            .and_then(|raw| run_filter(command, &raw));
        return match text {
            Ok(text) => {
                let _ = write!(out, "[-- Autoview using {command} --]\n\n{text}");
                ensure_newline(out);
                true
            }
            Err(err) => {
                let _ = writeln!(out, "[-- filter {command} failed: {err:#} --]");
                false
            }
        };
    }
    if let Some(what) = deleted_part(part) {
        gap(out);
        let _ = writeln!(out, "[-- This {what} attachment has been deleted --]");
        return false;
    }
    if ty == "message/rfc822" {
        if let Ok(raw) = part.get_body_raw()
            && let Ok(embedded) = parse(&raw)
        {
            gap(out);
            let all: Vec<(String, String)> = embedded
                .headers
                .iter()
                .map(|h| (h.get_key(), rfc2047::value(h)))
                .collect();
            for (name, value) in weed(&all, &disp.rules) {
                let _ = writeln!(out, "{name}: {value}");
            }
            out.push('\n');
            return render(&embedded, disp, out, depth + 1);
        }
        gap(out);
        out.push_str("[-- message/rfc822: cannot parse --]\n");
        return false;
    }
    if ty.starts_with("text/")
        && let Ok(text) = text_body(part)
    {
        gap(out);
        if ty == "text/html" && disp.html_to_text {
            // The built-in fallback: readable text instead of mutt's
            // raw source, unless the config asked for raw.
            out.push_str(&crate::html::to_text(&text));
            ensure_newline(out);
            return true;
        }
        // RFC 3676: a flowed part goes back to one line per paragraph
        // so the pager wraps it at the display width, rather than
        // keeping whatever width the sender happened to use.
        match flowed_delsp(part).filter(|_| disp.reflow) {
            Some(delsp) => out.push_str(&crate::flowed::unflow(&text, delsp)),
            None => out.push_str(&text),
        }
        ensure_newline(out);
        return true;
    }
    gap(out);
    let _ = writeln!(
        out,
        "[-- {ty} is unsupported (use 'v' to view this part) --]"
    );
    false
}

/// `Some(delsp)` when the part is `text/plain; format=flowed`, with
/// the DelSp parameter (default no) alongside.
fn flowed_delsp(part: &ParsedMail) -> Option<bool> {
    let value = |name: &str| {
        part.ctype
            .params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_lowercase())
    };
    if part.ctype.mimetype != "text/plain" || value("format").as_deref() != Some("flowed") {
        return None;
    }
    Some(value("delsp").as_deref() == Some("yes"))
}

/// Mutt's alternative_handler order: $alternative_order first, most
/// wanted type first; then a part with an auto_view filter; then the
/// richest text part (html < plain < enriched, later parts win ties,
/// like mutt); then anything displayable at all.
fn pick_alternative<'a, 'b>(
    subs: &'a [ParsedMail<'b>],
    disp: &Display,
) -> Option<&'a ParsedMail<'b>> {
    for want in &disp.alternative_order {
        if let Some(p) = subs
            .iter()
            .find(|p| type_matches(want, &p.ctype.mimetype) && displayable(p, &disp.filters))
        {
            return Some(p);
        }
    }
    if let Some(p) = subs
        .iter()
        .rev()
        .find(|p| disp.filters.contains_key(&p.ctype.mimetype))
    {
        return Some(p);
    }
    let rank = |p: &ParsedMail| match p.ctype.mimetype.as_str() {
        "text/enriched" => 3,
        "text/plain" => 2,
        "text/html" => 1,
        _ => 0,
    };
    if let Some((_, p)) = subs
        .iter()
        .enumerate()
        .filter(|(_, p)| rank(p) > 0)
        .max_by_key(|&(i, p)| (rank(p), i))
    {
        return Some(p);
    }
    subs.iter().find(|p| displayable(p, &disp.filters))
}

/// An $alternative_order entry against a part's type: an exact match,
/// or mutt's `type/*` wildcard (a bare `type` means the same).
fn type_matches(want: &str, mimetype: &str) -> bool {
    let want = want.trim().to_lowercase();
    if want.is_empty() {
        return false;
    }
    match want.strip_suffix("/*").unwrap_or(&want) {
        main if main == want && want.contains('/') => want == mimetype,
        main => mimetype.split('/').next() == Some(main),
    }
}

/// Can this part (or anything inside it) show in the pager?
fn displayable(part: &ParsedMail, filters: &std::collections::HashMap<String, String>) -> bool {
    let ty = &part.ctype.mimetype;
    ty.starts_with("text/")
        || ty == "message/rfc822"
        || filters.contains_key(ty)
        || (ty.starts_with("multipart/") && part.subparts.iter().any(|s| displayable(s, filters)))
}

/// Mutt's attachment announcement in the pager:
/// `[-- Attachment #2: report.pdf --]`
/// `[-- Type: application/pdf, Encoding: base64, Size: 12K --]`
fn marker(part: &ParsedMail, count: usize, out: &mut String) {
    gap(out);
    let name =
        rfc2047::first(&part.get_headers(), "Content-Description").or_else(|| part_filename(part));
    let _ = match name {
        Some(n) => writeln!(out, "[-- Attachment #{count}: {n} --]"),
        None => writeln!(out, "[-- Attachment #{count} --]"),
    };
    let encoding = part
        .get_headers()
        .get_first_value("Content-Transfer-Encoding")
        .map(|e| e.to_lowercase())
        .unwrap_or_else(|| "7bit".into());
    let size = part.get_body_raw().map(|b| b.len()).unwrap_or(0);
    let _ = writeln!(
        out,
        "[-- Type: {}, Encoding: {encoding}, Size: {} --]",
        part.ctype.mimetype,
        pretty_size(size)
    );
}

/// One blank separator line between rendered pieces, none at the top.
fn gap(out: &mut String) {
    if out.is_empty() {
        return;
    }
    while !out.ends_with("\n\n") {
        out.push('\n');
    }
}

fn ensure_newline(out: &mut String) {
    if !out.ends_with('\n') {
        out.push('\n');
    }
}

/// Mutt's mutt_pretty_size: 0K, 3.2K, 128K, 1.3M, 12M.
pub fn pretty_size(n: usize) -> String {
    if n == 0 {
        "0K".into()
    } else if n < 10189 {
        format!("{:.1}K", n as f64 / 1024.0)
    } else if n < 1023949 {
        format!("{}K", (n + 51) / 1024)
    } else if n < 10433332 {
        format!("{:.1}M", n as f64 / 1048576.0)
    } else {
        format!("{}M", n / 1048576)
    }
}

/// Decoded part rendered through a filter command (attachment viewer).
pub fn filter_part(path: &Path, index: usize, command: &str) -> Result<String> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    filter_part_in(&raw, index, command)
}

/// `filter_part` of a message in memory.
pub fn filter_part_in(raw: &[u8], index: usize, command: &str) -> Result<String> {
    run_filter(command, &part_bytes_in(raw, index)?)
}

/// sh -c `command` with the part on stdin, capturing stdout. A
/// mailcap command with `%s` wants the part in a file instead
/// (RFC 1524), so it gets a temporary one, removed afterwards.
fn run_filter(command: &str, input: &[u8]) -> Result<String> {
    match command.contains("%s") {
        true => {
            let file = TempPart::new(input)?;
            let quoted = crate::shell_quote(&file.path.display().to_string());
            run_piped(&command.replace("%s", &quoted), b"")
        }
        false => run_piped(command, input),
    }
}

/// A part written out for a `%s` filter, deleted when it drops.
struct TempPart {
    path: std::path::PathBuf,
}

impl TempPart {
    fn new(input: &[u8]) -> Result<TempPart> {
        let path = crate::scratch::write("part", "", input)?;
        Ok(TempPart { path })
    }
}

impl Drop for TempPart {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// `text` through `sh -c command`, stdin to stdout: mutt's
/// $display_filter over the pager's body.
pub fn filter_text(command: &str, text: &str) -> Result<String> {
    run_piped(command, text.as_bytes())
}

fn run_piped(command: &str, input: &[u8]) -> Result<String> {
    use std::io::Write as _;
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .with_context(|| format!("running {command}"))?;
    let mut stdin = child.stdin.take().context("no stdin on filter child")?;
    let input = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let out = child.wait_with_output()?;
    let _ = writer.join();
    anyhow::ensure!(out.status.success(), "{command} exited with {}", out.status);
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A raw message split at its first blank line, in LF or CRLF: the
/// header block with its last line ending, and the body from the
/// blank line on. No blank line, and it is all header.
pub fn split_raw(raw: &[u8]) -> (&[u8], &[u8]) {
    let mut at = 0;
    for line in raw.split_inclusive(|&b| b == b'\n') {
        if line == b"\n" || line == b"\r\n" {
            return raw.split_at(at);
        }
        at += line.len();
    }
    (raw, &raw[raw.len()..])
}

/// The message with one header replaced: every existing line for
/// `name` (folded continuations included) is dropped, and, when
/// `value` is Some and non-empty, one `name: value` line is written
/// at the end of the header block. Used by edit-label; the line
/// ending of the original is kept.
pub fn with_header(raw: &[u8], name: &str, value: Option<&str>) -> Vec<u8> {
    let (head, body) = split_raw(raw);
    let crlf = head.windows(2).any(|w| w == b"\r\n");
    let eol: &[u8] = if crlf { b"\r\n" } else { b"\n" };
    let prefix = format!("{}:", name.to_ascii_lowercase());
    let mut out = Vec::with_capacity(raw.len() + name.len() + 32);
    let mut skipping = false;
    for line in head.split_inclusive(|&b| b == b'\n') {
        let folded = line.first().is_some_and(|b| *b == b' ' || *b == b'\t');
        if folded && skipping {
            continue;
        }
        let lower: Vec<u8> = line
            .iter()
            .take(prefix.len())
            .map(u8::to_ascii_lowercase)
            .collect();
        skipping = lower == prefix.as_bytes();
        if !skipping {
            out.extend_from_slice(line);
        }
    }
    if let Some(v) = value.filter(|v| !v.trim().is_empty()) {
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(v.as_bytes());
        out.extend_from_slice(eol);
    }
    out.extend_from_slice(body);
    out
}

/// The message with its threading headers replaced: In-Reply-To and
/// References (folded continuation lines included) are dropped, and
/// the given ones written at the end of the header block, when there
/// are any. This is what break-thread and link-threads write back;
/// mutt does the same to the message itself (`mutt_break_thread`
/// clears both, `link_threads` sets In-Reply-To to the parent's id).
/// The line ending of the original is kept.
pub fn with_thread_headers(
    raw: &[u8],
    in_reply_to: Option<&str>,
    references: &[String],
    broken: bool,
) -> Vec<u8> {
    let (head, body) = split_raw(raw);
    let crlf = head.windows(2).any(|w| w == b"\r\n");
    let eol: &[u8] = if crlf { b"\r\n" } else { b"\n" };
    let mut out = Vec::with_capacity(raw.len() + 128);
    let mut skipping = false;
    for line in head.split_inclusive(|&b| b == b'\n') {
        let folded = line.first().is_some_and(|b| *b == b' ' || *b == b'\t');
        if folded && skipping {
            continue;
        }
        let lower: Vec<u8> = line.iter().take(14).map(u8::to_ascii_lowercase).collect();
        skipping = lower.starts_with(b"in-reply-to:")
            || lower.starts_with(b"references:")
            || lower.starts_with(b"x-rmut-thread:");
        if !skipping {
            out.extend_from_slice(line);
        }
    }
    if let Some(id) = in_reply_to {
        out.extend_from_slice(b"In-Reply-To: ");
        out.extend_from_slice(id.as_bytes());
        out.extend_from_slice(eol);
    }
    if !references.is_empty() {
        out.extend_from_slice(b"References: ");
        out.extend_from_slice(references.join(" ").as_bytes());
        out.extend_from_slice(eol);
    }
    if broken {
        out.extend_from_slice(format!("{BROKEN_HEADER}: {BROKEN_VALUE}").as_bytes());
        out.extend_from_slice(eol);
    }
    out.extend_from_slice(body);
    out
}

/// Decoded value of the first `name` header, read from disk (used by
/// the `~e` Sender pattern).
pub fn first_header(path: &Path, name: &str) -> Option<String> {
    let raw = fs::read(path).ok()?;
    let mail = parse(&raw).ok()?;
    rfc2047::first(&mail.get_headers(), name)
}

/// The whole decoded header block as `Name: value` lines, for the
/// `~h` pattern (mutt matches the header text, not one field).
pub fn header_text(path: &Path) -> Option<String> {
    let raw = fs::read(path).ok()?;
    let mail = parse(&raw).ok()?;
    let mut out = String::new();
    for header in mail.get_headers() {
        out.push_str(&header.get_key());
        out.push_str(": ");
        out.push_str(&rfc2047::value(header));
        out.push('\n');
    }
    Some(out)
}

/// Decoded text body only (used by `~b` pattern matching).
pub fn body_text(path: &Path) -> Result<String> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    body_text_in(&raw)
}

/// `body_text` of a message in memory (one opened by PGP, say).
pub fn body_text_in(raw: &[u8]) -> Result<String> {
    let mail = parse(raw).context("parsing the message")?;
    Ok(extract_text(&mail).unwrap_or_default())
}

/// A text part's body, transfer encoding and charset decoded. A part
/// that declares no charset gets no conversion, as in mutt (handler.c,
/// mutt_decode_attachment: no charset parameter and no
/// $assumed_charset opens no iconv), so its bytes are read as the UTF-8
/// they almost always are, where mailparse would assume us-ascii and
/// decode them as windows-1252.
pub(crate) fn text_body(part: &ParsedMail) -> Result<String> {
    if part.ctype.params.contains_key("charset") {
        return Ok(part.get_body()?);
    }
    Ok(String::from_utf8_lossy(&part.get_body_raw()?).into_owned())
}

/// Depth-first search for the first text/plain part (falling back to any
/// text/* part), with transfer encoding and charset decoded by mailparse.
pub(crate) fn extract_text(mail: &ParsedMail) -> Option<String> {
    text_body(text_leaf(mail)?).ok()
}

/// The part `extract_text` reads.
pub(crate) fn text_leaf<'a, 'b>(mail: &'a ParsedMail<'b>) -> Option<&'a ParsedMail<'b>> {
    if mail.subparts.is_empty() {
        return mail.ctype.mimetype.starts_with("text/").then_some(mail);
    }
    if let Some(plain) = mail
        .subparts
        .iter()
        .find(|sub| sub.ctype.mimetype == "text/plain" && sub.subparts.is_empty())
    {
        return Some(plain);
    }
    mail.subparts.iter().find_map(text_leaf)
}

/// One leaf MIME part, for the attachment menu.
#[derive(Debug, Clone)]
pub struct Part {
    pub mimetype: String,
    pub filename: Option<String>,
    /// Decoded size in bytes.
    pub size: usize,
    pub is_text: bool,
    /// How many attached messages down it sits: 0 for the message's
    /// own parts, 1 for those of a message attached to it.
    pub depth: usize,
    /// An attached message's Subject, to tell it by in the list.
    pub subject: Option<String>,
}

/// How many attached messages down the attachment list (and PGP's
/// look inside attached messages) goes. A base64 attached message
/// hides its insides from [`parse`]'s nesting count, so the walks
/// bound themselves.
pub const MAX_ATTACHED: usize = 16;

/// The attachment list's entries of `raw`, in order: its leaves, and
/// after an attached message (message/rfc822) the entries of the
/// message inside, one level down, as mutt's recvattach.c lists
/// them. `visit` gets each with its depth and says whether to stop;
/// the answer is whether one did. An attached message that does not
/// parse lists nothing inside.
fn visit_parts(
    raw: &[u8],
    depth: usize,
    visit: &mut dyn FnMut(&ParsedMail, usize) -> bool,
) -> Result<bool> {
    let mail = parse(raw)?;
    let mut all = Vec::new();
    leaves(&mail, &mut all);
    for part in all {
        if visit(part, depth) {
            return Ok(true);
        }
        if part.ctype.mimetype == "message/rfc822"
            && depth < MAX_ATTACHED
            && let Ok(body) = part.get_body_raw()
            && let Ok(true) = visit_parts(&body, depth + 1, visit)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `f` over the entry at `index`, as [`parts_in`] counts them.
fn with_part<T>(raw: &[u8], index: usize, f: impl FnOnce(&ParsedMail) -> Result<T>) -> Result<T> {
    let mut seen = 0;
    let mut f = Some(f);
    let mut out = None;
    visit_parts(raw, 0, &mut |part, _| match seen == index {
        true => {
            out = f.take().map(|f| f(part));
            true
        }
        false => {
            seen += 1;
            false
        }
    })?;
    out.context("no such part")?
}

/// An attached message's Subject, decoded, on one line.
fn attached_subject(part: &ParsedMail) -> Option<String> {
    let body = part.get_body_raw().ok()?;
    let (headers, _) = mailparse::parse_headers(&body).ok()?;
    headers
        .iter()
        .find(|h| h.get_key().eq_ignore_ascii_case("Subject"))
        .map(|h| one_line(&rfc2047::value(h)))
}

fn leaves<'a, 'b>(mail: &'a ParsedMail<'b>, out: &mut Vec<&'a ParsedMail<'b>>) {
    if mail.subparts.is_empty() {
        out.push(mail);
    } else {
        for sub in &mail.subparts {
            leaves(sub, out);
        }
    }
}

pub fn parts(path: &Path) -> Result<Vec<Part>> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    parts_in(&raw)
}

/// `parts` of a message in memory.
pub fn parts_in(raw: &[u8]) -> Result<Vec<Part>> {
    let mut all = Vec::new();
    visit_parts(raw, 0, &mut |p, depth| {
        let rfc822 = p.ctype.mimetype == "message/rfc822";
        all.push(Part {
            mimetype: p.ctype.mimetype.clone(),
            filename: part_filename(p),
            size: p.get_body_raw().map(|b| b.len()).unwrap_or(0),
            is_text: p.ctype.mimetype.starts_with("text/"),
            depth,
            subject: rfc822.then(|| attached_subject(p)).flatten(),
        });
        false
    })
    .context("parsing the message")?;
    Ok(all)
}

/// mutt's `~X` count (parse.c, count_body_parts), under the
/// `attachments` rules of mutt's system Muttrc, which rmut takes as
/// fixed: a part sent as an attachment counts unless it is a vCard,
/// a PGP or S/MIME piece or a deleted attachment's stub; an inline
/// part past the first counts when it is text/plain; the containers
/// at the top, the first part and a multipart/alternative's insides
/// (mutt's $count_alternatives, unset) do not (R144).
pub fn attachment_count_in(raw: &[u8]) -> Result<usize> {
    let mail = parse(raw).context("parsing the message")?;
    Ok(count_parts(&[&mail], Count::TOP))
}

/// [`attachment_count_in`] for the message in a file.
pub fn attachment_count(path: &Path) -> Result<usize> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    attachment_count_in(&raw)
}

/// count_body_parts' flags: the parts at the top, and a
/// multipart/alternative met at the root or below it.
#[derive(Clone, Copy, Default)]
struct Count {
    top: bool,
    root_alt: bool,
    nonroot_alt: bool,
}

impl Count {
    const TOP: Count = Count {
        top: true,
        root_alt: false,
        nonroot_alt: false,
    };
}

fn count_parts(parts: &[&ParsedMail], flags: Count) -> usize {
    let mut count = 0;
    // As mutt's recurse_flags: once set by a part, kept for the
    // parts after it at this level.
    let mut inner = Count::default();
    for (i, bp) in parts.iter().enumerate() {
        let mime = bp.ctype.mimetype.to_ascii_lowercase();
        let (major, minor) = mime.split_once('/').unwrap_or((mime.as_str(), ""));
        let mut counts = true;
        let mut recurse = false;
        match major {
            "message" => {
                recurse = minor != "external-body";
                counts = !flags.top;
            }
            "multipart" => {
                recurse = true;
                if minor == "alternative" {
                    recurse = false;
                    match i == 0 {
                        true => inner.root_alt = true,
                        false => inner.nonroot_alt = true,
                    }
                }
                counts = !flags.top;
            }
            _ => {}
        }
        if counts {
            let attached =
                bp.get_content_disposition().disposition == mailparse::DispositionType::Attachment;
            counts = match attached {
                // attachments +A */.*, -A text/x-vcard application/pgp.*
                // application/pkcs7-.* message/external-body
                true => {
                    !(mime == "text/x-vcard"
                        || mime.starts_with("application/pgp")
                        || mime.starts_with("application/pkcs7-")
                        || mime == "message/external-body")
                }
                // No root rules: a root part never counts.
                false if (i == 0 && !flags.nonroot_alt) || flags.root_alt => false,
                // attachments +I text/plain, -I message/external-body
                false => mime == "text/plain",
            };
        }
        count += usize::from(counts);
        if recurse {
            count += match major {
                // The message inside, as mutt's bp->parts holds it.
                "message" => bp
                    .get_body_raw()
                    .ok()
                    .and_then(|body| parse(&body).ok().map(|m| count_parts(&[&m], inner)))
                    .unwrap_or(0),
                _ => {
                    let subs: Vec<&ParsedMail> = bp.subparts.iter().collect();
                    count_parts(&subs, inner)
                }
            };
        }
    }
    count
}

/// The part's file name: Content-Disposition filename, or the
/// Content-Type name parameter.
fn part_filename(p: &ParsedMail) -> Option<String> {
    p.get_content_disposition()
        .params
        .get("filename")
        .cloned()
        .or_else(|| p.ctype.params.get("name").cloned())
        .map(|n| one_line(&n))
}

/// mutt's delete-entry, carried out: the message with the leaves at
/// `indices` (as `parts` counts them) replaced by mutt's own stub for
/// a deleted attachment, a message/external-body with access-type
/// x-mutt-deleted that keeps the part's header fields, so mutt and
/// rmut alike can say what was there. `when` goes in as its
/// expiration date. The whole message is not a part to delete.
pub fn without_parts(raw: &[u8], indices: &[usize], when: &str) -> Result<Vec<u8>> {
    let mail = parse(raw)?;
    let mut all = Vec::new();
    leaves(&mail, &mut all);
    // The list's entries, each with its place among the message's own
    // leaves; one inside an attached message has none.
    let mut tops = Vec::new();
    visit_parts(raw, 0, &mut |_, depth| {
        let top = tops.iter().flatten().count();
        tops.push((depth == 0).then_some(top));
        false
    })?;
    let crlf = raw.windows(2).any(|w| w == b"\r\n");
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut spans = Vec::new();
    for &i in indices {
        let top = tops.get(i).with_context(|| format!("no part {}", i + 1))?;
        let top = top.with_context(|| {
            format!(
                "part {} is inside an attached message, which is not rewritten",
                i + 1
            )
        })?;
        let part = all.get(top).with_context(|| format!("no part {}", i + 1))?;
        let start = part.raw_bytes.as_ptr() as usize - raw.as_ptr() as usize;
        anyhow::ensure!(
            start > 0,
            "a message of one part has nothing to delete but itself"
        );
        let (head, body) = split_entity(part.raw_bytes);
        let mut stub = format!(
            "Content-Type: message/external-body; access-type=x-mutt-deleted;{nl}\texpiration=\"{when}\"; length={}{nl}{nl}",
            body.len()
        )
        .into_bytes();
        stub.extend_from_slice(head);
        spans.push((start, start + part.raw_bytes.len(), stub));
    }
    // Back to front, so the earlier spans stay where they were.
    spans.sort_by_key(|span| std::cmp::Reverse(span.0));
    spans.dedup_by_key(|span| span.0);
    let mut out = raw.to_vec();
    for (start, end, stub) in spans {
        out.splice(start..end, stub);
    }
    Ok(out)
}

/// An entity's header block (its fields, without the blank line) and
/// its body.
fn split_entity(entity: &[u8]) -> (&[u8], &[u8]) {
    let mut at = 0;
    for line in entity.split_inclusive(|&b| b == b'\n') {
        if line == b"\n" || line == b"\r\n" {
            return (&entity[..at], &entity[at + line.len()..]);
        }
        at += line.len();
    }
    (entity, &[])
}

/// A part mutt's delete-entry left behind: what it was, for the
/// pager's line and the attachment menu.
fn deleted_part(part: &ParsedMail) -> Option<String> {
    if part.ctype.mimetype != "message/external-body"
        || part.ctype.params.get("access-type").map(String::as_str) != Some("x-mutt-deleted")
    {
        return None;
    }
    let body = part.get_body_raw().ok()?;
    let (headers, _) = mailparse::parse_headers(&body).ok()?;
    let ctype = headers
        .get_first_value("Content-Type")
        .map(|v| mailparse::parse_content_type(&v));
    let mimetype = ctype
        .as_ref()
        .map_or("text/plain".to_string(), |c| c.mimetype.clone());
    let name = headers
        .get_first_value("Content-Disposition")
        .map(|v| mailparse::parse_content_disposition(&v))
        .and_then(|d| d.params.get("filename").cloned())
        .or_else(|| ctype.and_then(|c| c.params.get("name").cloned()));
    Some(match name {
        Some(name) => format!("{mimetype} ({})", one_line(&name)),
        None => mimetype,
    })
}

/// Decoded text of the given leaf part.
pub fn part_text(path: &Path, index: usize) -> Result<String> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    part_text_in(&raw, index)
}

/// `part_text` of a message in memory.
pub fn part_text_in(raw: &[u8], index: usize) -> Result<String> {
    with_part(raw, index, text_body)
}

/// Decoded bytes of the given leaf part (for saving to a file).
pub fn part_bytes(path: &Path, index: usize) -> Result<Vec<u8>> {
    let raw = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    part_bytes_in(&raw, index)
}

/// `part_bytes` of a message in memory.
pub fn part_bytes_in(raw: &[u8], index: usize) -> Result<Vec<u8>> {
    with_part(raw, index, |part| Ok(part.get_body_raw()?))
}

#[cfg(test)]
mod tests {

    /// The header block ends at the first blank line, whatever its
    /// line ending: a message in LF whose body holds a CRLF blank line
    /// (an attachment's own) gets its new header in the header block,
    /// not in the middle of the body.
    #[test]
    fn a_new_header_goes_before_the_first_blank_line() {
        let raw = b"From: jane@example.com\nSubject: hi\n\nbody\r\n\r\nmore\n";
        let labelled = with_header(raw, "X-Label", Some("work"));
        assert_eq!(
            String::from_utf8_lossy(&labelled),
            "From: jane@example.com\nSubject: hi\nX-Label: work\n\nbody\r\n\r\nmore\n"
        );
        let linked = with_thread_headers(raw, Some("<p@example.com>"), &[], false);
        let linked = String::from_utf8_lossy(&linked);
        let head = linked.split("\n\n").next().unwrap();
        assert!(head.contains("In-Reply-To: <p@example.com>"), "{linked}");
        assert!(linked.ends_with("\n\nbody\r\n\r\nmore\n"), "{linked}");
    }

    use super::*;

    /// Today a time, this week a weekday, this year day and month,
    /// before that the year too; noon keeps the test clear of
    /// midnight in any time zone.
    #[test]
    fn dates_read_relative_to_now() {
        let noon = Local.with_ymd_and_hms(2026, 3, 18, 12, 0, 0).unwrap();
        let now = noon.timestamp();
        let at = |y, m, d, h, min| {
            Local
                .with_ymd_and_hms(y, m, d, h, min, 0)
                .unwrap()
                .timestamp()
        };
        assert_eq!(relative_date(at(2026, 3, 18, 9, 5), now), "09:05");
        assert_eq!(relative_date(at(2026, 3, 16, 9, 5), now), "Mon");
        assert_eq!(relative_date(at(2026, 1, 3, 9, 5), now), "3 Jan");
        assert_eq!(relative_date(at(2024, 7, 9, 9, 5), now), "9 Jul 2024");
    }
    use mailparse::parse_mail;

    /// A crafted message nesting its parts thousands deep, a few bytes
    /// a level, must not overflow the stack: that aborts the process,
    /// so one message in a mailbox would kill rmut every time it was
    /// indexed or opened. Run on a thread with a 2 MB stack, as small
    /// as a test thread's; the old code aborted at about 1000 levels.
    #[test]
    fn deep_nesting_cannot_overflow_the_stack() {
        let n = 20_000;
        let mut multipart = String::from("From: jane@example.com\nSubject: deep\n");
        for i in 0..n {
            let _ = write!(
                multipart,
                "Content-Type: multipart/mixed; boundary=b{i}\n\n--b{i}\n"
            );
        }
        multipart.push_str("Content-Type: text/plain\n\nhi\n");
        let mut embedded = String::from("From: jane@example.com\nSubject: deep\n");
        for _ in 0..n {
            embedded.push_str("Content-Type: message/rfc822\n\n");
        }
        embedded.push_str("Content-Type: text/plain\n\nhi\n");
        let survived = std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || {
                let disp = Display::default();
                assert!(load_bytes(multipart.as_bytes(), &disp).is_err());
                assert!(parts_in(multipart.as_bytes()).is_err());
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("deep");
                fs::write(&path, &multipart).unwrap();
                let file = MailFile {
                    path,
                    is_new: false,
                    flags: Default::default(),
                    size: 0,
                };
                // The index reads only the headers.
                assert_eq!(envelope(file).unwrap().subject, "deep");
                let view = load_bytes(embedded.as_bytes(), &disp).unwrap();
                assert!(
                    view.body.contains("nested more than 64 deep"),
                    "{}",
                    view.body
                );
            })
            .unwrap()
            .join();
        assert!(survived.is_ok());
    }

    /// The count follows the boundaries: parts side by side are one
    /// level however many there are, and a closing boundary ends its
    /// level.
    #[test]
    fn nesting_counts_levels_not_parts() {
        let mut raw = String::from("Content-Type: multipart/mixed; boundary=out\n\n");
        for i in 0..200 {
            let _ = write!(
                raw,
                "--out\nContent-Type: multipart/alternative;\n boundary=\"in{i}\"\n\n\
                 --in{i}\nContent-Type: text/plain\n\nx\n--in{i}--\n"
            );
        }
        raw.push_str("--out--\n");
        assert_eq!(nesting(raw.as_bytes()), 2);
        assert!(parse(raw.as_bytes()).is_ok());
    }

    #[test]
    fn weed_applies_ignore_unignore_and_order() {
        let all: Vec<(String, String)> = [
            ("Received", "relay"),
            ("Subject", "hi"),
            ("X-Topic", "budget"),
            ("From", "jane@example.com"),
            ("X-Spam-Score", "0"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .to_vec();
        let names = |v: &[(String, String)]| v.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        // The classic default: only the usual five, in their order.
        assert_eq!(
            names(&weed(&all, &HeaderRules::default())),
            ["From", "Subject"]
        );
        // Prefix ignore with an unignore exception; no order keeps
        // message order.
        let rules = HeaderRules {
            ignore: vec!["x-".into(), "received".into()],
            unignore: vec!["x-topic".into()],
            order: vec![],
        };
        assert_eq!(names(&weed(&all, &rules)), ["Subject", "X-Topic", "From"]);
        // hdr_order sorts the listed prefixes first, the rest after.
        let rules = HeaderRules {
            ignore: vec!["*".into()],
            unignore: vec!["subject".into(), "x-topic".into(), "from".into()],
            order: vec!["x-topic".into(), "from".into()],
        };
        assert_eq!(names(&weed(&all, &rules)), ["X-Topic", "From", "Subject"]);
    }

    const MULTIPART: &str = concat!(
        "From: a@example.com\r\n",
        "Subject: multi\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/mixed; boundary=\"b\"\r\n",
        "\r\n",
        "--b\r\n",
        "Content-Type: text/plain\r\n",
        "\r\n",
        "plain text\r\n",
        "--b\r\n",
        "Content-Type: application/pdf; name=\"report.pdf\"\r\n",
        "Content-Disposition: attachment; filename=\"report.pdf\"\r\n",
        "Content-Transfer-Encoding: base64\r\n",
        "\r\n",
        "JVBERg==\r\n",
        "--b--\r\n",
    );

    /// What mutt's index shows for mail I wrote: the first To by
    /// name, else the first Cc, else the first Bcc, read from the
    /// message's headers (R162).
    #[test]
    fn the_addressee_is_the_first_recipient_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let env = |head: &str| {
            let raw = format!("From: Jane <jane@example.com>\r\n{head}Subject: s\r\n\r\nbody\r\n");
            let path = tmp.path().join("msg");
            std::fs::write(&path, &raw).unwrap();
            envelope(crate::maildir::MailFile {
                path,
                is_new: false,
                flags: Default::default(),
                size: raw.len() as u64,
            })
            .unwrap()
            .addressee
        };
        assert_eq!(
            env("To: Sam Roe <sam@example.com>, pat@example.com\r\nCc: alex@example.com\r\n")
                .as_deref(),
            Some("To Sam Roe")
        );
        assert_eq!(
            env("To: pat@example.com\r\n").as_deref(),
            Some("To pat@example.com")
        );
        assert_eq!(
            env("Cc: =?UTF-8?Q?Ji=C5=99=C3=AD?= <jiri@example.com>\r\n").as_deref(),
            Some("Cc Jiří")
        );
        assert_eq!(
            env("Bcc: alex@example.com\r\n").as_deref(),
            Some("Bcc alex@example.com")
        );
        assert_eq!(env(""), None);
    }

    #[test]
    fn control_characters_never_reach_a_one_line_field() {
        // A tab is the one that bites: the terminal expands it, so the
        // rest of an index row is pushed past the window edge and the
        // row wraps onto a second line.
        assert_eq!(one_line("before\ttab after"), "before tab after");
        assert_eq!(one_line("two\u{7}bells\u{1b}"), "two bells ");
        assert_eq!(one_line("nothing to do"), "nothing to do");

        let raw = concat!(
            "From: Tabbed\tSender <t@example.com>\r\n",
            "Subject: before\ttab after\r\n",
            "Date: Mon, 6 Jul 2026 10:00:00 +0200\r\n",
            "\r\nbody\r\n",
        );
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cur-msg");
        std::fs::write(&path, raw).unwrap();
        let file = crate::maildir::MailFile {
            path: path.clone(),
            is_new: false,
            flags: Default::default(),
            size: raw.len() as u64,
        };
        let env = envelope(file).unwrap();
        assert_eq!(env.subject, "before tab after");
        assert_eq!(env.from, "Tabbed Sender");
        assert!(!env.from_full.contains('\t'));
        // The pager's header block is a set of one-line slots too.
        let view = load(&path).unwrap();
        assert!(
            view.all.iter().all(|(_, v)| !v.contains('\t')),
            "{:?}",
            view.all
        );
    }

    #[test]
    fn short_from_prefers_display_name() {
        assert_eq!(short_from("Jane Doe <jane@example.com>"), "Jane Doe");
        assert_eq!(short_from("jane@example.com"), "jane@example.com");
        assert_eq!(short_from(""), "");
    }

    #[test]
    fn extract_text_picks_plain_from_multipart() {
        let mail = parse_mail(MULTIPART.as_bytes()).unwrap();
        assert_eq!(extract_text(&mail).unwrap().trim(), "plain text");
    }

    #[test]
    fn parts_lists_leaves_with_filenames() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("msg");
        std::fs::write(&path, MULTIPART).unwrap();
        let parts = parts(&path).unwrap();
        assert_eq!(parts.len(), 2);
        assert!(parts[0].is_text && parts[0].filename.is_none());
        assert_eq!(parts[1].mimetype, "application/pdf");
        assert_eq!(parts[1].filename.as_deref(), Some("report.pdf"));
        // base64 "JVBERg==" decodes to %PDF.
        assert_eq!(part_bytes(&path, 1).unwrap(), b"%PDF");
        assert_eq!(part_text(&path, 0).unwrap().trim(), "plain text");
    }

    #[test]
    fn parse_msg_ids_handles_lists_and_garbage() {
        assert_eq!(parse_msg_ids("<a@x> <b@y>"), vec!["<a@x>", "<b@y>"]);
        assert_eq!(parse_msg_ids("junk <a@x> junk"), vec!["<a@x>"]);
        assert!(parse_msg_ids("no ids here <broken").is_empty());
    }

    #[test]
    fn envelope_counts_lines_and_finds_the_list() {
        let tmp = tempfile::tempdir().unwrap();
        let file = |name: &str, content: &str| {
            let path = tmp.path().join(name);
            std::fs::write(&path, content).unwrap();
            envelope(crate::maildir::MailFile {
                path,
                is_new: false,
                flags: Default::default(),
                size: 0,
            })
            .unwrap()
        };
        let env = file(
            "listed",
            "From: a@x\r\nList-Id: Dev talk <dev.lists.example.com>\r\nSubject: s\r\n\r\none\r\ntwo\r\nthree",
        );
        assert_eq!(env.lines, Some(3)); // last line unterminated
        assert_eq!(env.list.as_deref(), Some("Dev talk"));
        let env = file(
            "bare-list",
            "From: a@x\r\nList-Id: <announce.example.com>\r\nSubject: s\r\n\r\nhi\r\n",
        );
        assert_eq!(env.list.as_deref(), Some("announce"));
        assert_eq!(env.lines, Some(1));
        let env = file("plain", "From: a@x\r\nSubject: s\r\n\r\n");
        assert!(env.list.is_none());
        assert_eq!(env.lines, Some(0));
        // Header-only IMAP cache file: the count is unknown.
        let env = file(
            "partial",
            "X-Rmut-Partial: 1\r\nFrom: a@x\r\nSubject: s\r\n\r\n",
        );
        assert_eq!(env.lines, None);
    }

    /// The header says whether files ride along: a mixed multipart, or
    /// a single part that is not text; an alternative or a related
    /// body (text and its inline pictures) is no attachment. A header
    /// is all an IMAP envelope has, so this works before the body is
    /// fetched.
    /// R144: `~X`'s count, as mutt's count_body_parts makes it under
    /// its system Muttrc's `attachments` rules.
    #[test]
    fn attachments_count_as_mutt_counts_them() {
        let n = |raw: &str| attachment_count_in(raw.replace('\n', "\r\n").as_bytes()).unwrap();
        // A plain message, and text with an HTML twin: none.
        assert_eq!(n("Subject: x\n\nhello\n"), 0);
        let alt = "Content-Type: multipart/alternative; boundary=a\n\n\
            --a\nContent-Type: text/plain\n\nhi\n\
            --a\nContent-Type: text/html\n\n<p>hi</p>\n--a--\n";
        assert_eq!(n(alt), 0);
        // Text and two attached files, one of them a vCard: one.
        let mixed = "Content-Type: multipart/mixed; boundary=m\n\n\
            --m\nContent-Type: text/plain\n\nsee attached\n\
            --m\nContent-Type: application/pdf\nContent-Disposition: attachment; filename=a.pdf\n\nPDF\n\
            --m\nContent-Type: text/x-vcard\nContent-Disposition: attachment\n\nVCARD\n\
            --m\nContent-Type: image/png\nContent-Disposition: attachment\n\nPNG\n--m--\n";
        assert_eq!(n(mixed), 2);
        // An inline text/plain past the first part counts, an inline
        // image does not; a signature is never one.
        let inline = "Content-Type: multipart/mixed; boundary=m\n\n\
            --m\nContent-Type: text/plain\n\nbody\n\
            --m\nContent-Type: text/plain\n\nnotes\n\
            --m\nContent-Type: image/png\n\nPNG\n--m--\n";
        assert_eq!(n(inline), 1);
        let signed = "Content-Type: multipart/signed; boundary=s\n\n\
            --s\nContent-Type: text/plain\n\nsigned\n\
            --s\nContent-Type: application/pgp-signature\n\nSIG\n--s--\n";
        assert_eq!(n(signed), 0);
    }

    #[test]
    fn envelope_reads_attachments_from_the_content_type() {
        let tmp = tempfile::tempdir().unwrap();
        let file = |name: &str, ctype: Option<&str>| {
            let path = tmp.path().join(name);
            let head = match ctype {
                Some(c) => format!("Content-Type: {c}\r\n"),
                None => String::new(),
            };
            std::fs::write(
                &path,
                format!("X-Rmut-Partial: 1\r\nFrom: a@x\r\n{head}Subject: s\r\n\r\n"),
            )
            .unwrap();
            envelope(crate::maildir::MailFile {
                path,
                is_new: false,
                flags: Default::default(),
                size: 0,
            })
            .unwrap()
            .attachments
        };
        assert!(file("mixed", Some("multipart/mixed; boundary=\"b\"")));
        assert!(file("pdf", Some("application/pdf")));
        assert!(file("picture", Some("image/png")));
        assert!(!file("plain", Some("text/plain; charset=utf-8")));
        assert!(!file("html", Some("text/html")));
        assert!(!file(
            "alternative",
            Some("multipart/alternative; boundary=b")
        ));
        assert!(!file("related", Some("multipart/related; boundary=b")));
        assert!(!file("signed", Some("multipart/signed; boundary=b")));
        assert!(!file("none", None));
    }

    #[test]
    fn envelope_decodes_rfc2047_subject() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("msg");
        std::fs::write(
            &path,
            "From: Jane <j@example.com>\r\nSubject: =?utf-8?q?p=C5=99=C3=ADli=C5=A1?=\r\nDate: Mon, 6 Jul 2026 10:00:00 +0200\r\nMessage-ID: <one@x>\r\nReferences: <root@x>\r\nIn-Reply-To: <parent@x>\r\n\r\nhi\r\n",
        )
        .unwrap();
        let env = envelope(crate::maildir::MailFile {
            path,
            is_new: true,
            flags: Default::default(),
            size: 0,
        })
        .unwrap();
        assert_eq!(env.subject, "příliš");
        assert_eq!(env.from, "Jane");
        assert!(env.date > 0);
        assert_eq!(env.msg_id.as_deref(), Some("<one@x>"));
        assert_eq!(env.references, vec!["<root@x>", "<parent@x>"]);
    }

    #[test]
    fn load_collects_brief_and_all_headers() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("msg");
        std::fs::write(
            &path,
            "From: a@x\r\nTo: b@y\r\nSubject: s\r\nX-Custom: z\r\n\r\nbody\r\n",
        )
        .unwrap();
        let view = load(&path).unwrap();
        assert_eq!(view.brief.len(), 3); // From, To, Subject (no Date/Cc)
        assert_eq!(view.all.len(), 4);
        assert!(view.all.iter().any(|(k, _)| k == "X-Custom"));
    }

    fn body_of(raw: &str) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("msg");
        std::fs::write(&path, raw).unwrap();
        load(&path).unwrap().body
    }

    #[test]
    fn render_shows_text_attachments_with_markers() {
        let body = body_of(concat!(
            "From: a@example.com\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"b\"\r\n",
            "\r\n",
            "--b\r\n",
            "Content-Type: text/plain\r\n",
            "\r\n",
            "the body\r\n",
            "--b\r\n",
            "Content-Type: text/plain; name=\"notes.txt\"\r\n",
            "Content-Disposition: attachment; filename=\"notes.txt\"\r\n",
            "\r\n",
            "attached notes\r\n",
            "--b--\r\n",
        ));
        assert!(body.contains("[-- Attachment #1 --]"), "{body}");
        assert!(body.contains("the body"), "{body}");
        assert!(body.contains("[-- Attachment #2: notes.txt --]"), "{body}");
        assert!(
            body.contains("[-- Type: text/plain, Encoding: 7bit, Size: 0.0K --]"),
            "{body}"
        );
        assert!(body.contains("attached notes"), "{body}");
    }

    #[test]
    fn render_stubs_non_text_attachments() {
        let body = body_of(MULTIPART);
        assert!(body.contains("plain text"), "{body}");
        assert!(body.contains("[-- Attachment #2: report.pdf --]"), "{body}");
        assert!(
            body.contains("[-- Type: application/pdf, Encoding: base64, Size: 0.0K --]"),
            "{body}"
        );
        assert!(
            body.contains("[-- application/pdf is unsupported (use 'v' to view this part) --]"),
            "{body}"
        );
    }

    const ALTERNATIVE: &str = concat!(
        "From: a@example.com\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/alternative; boundary=\"b\"\r\n",
        "\r\n",
        "--b\r\n",
        "Content-Type: text/plain\r\n",
        "\r\n",
        "plain version\r\n",
        "--b\r\n",
        "Content-Type: text/html\r\n",
        "\r\n",
        "<b>html version</b>\r\n",
        "--b--\r\n",
    );

    const FLOWED: &str = concat!(
        "From: a@example.com\r\n",
        "Subject: flowed\r\n",
        "MIME-Version: 1.0\r\n",
        "Content-Type: text/plain; charset=us-ascii; Format=Flowed\r\n",
        "\r\n",
        "This paragraph was \r\n",
        "split by the sender.\r\n",
        "\r\n",
        "> quoted and \r\n",
        "> continued\r\n",
        "-- \r\n",
        "Jane\r\n",
    );

    #[test]
    fn flowed_parts_come_back_as_paragraphs() {
        // The parameter is matched case-insensitively, like its value.
        let body = body_of(FLOWED);
        assert!(
            body.contains("This paragraph was split by the sender."),
            "{body}"
        );
        assert!(body.contains("> quoted and continued"), "{body}");
        // RFC 3676 keeps the signature separator a fixed line.
        assert!(body.contains("-- \nJane"), "{body:?}");
        // reflow_text = false leaves the sender's line breaks alone.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("msg");
        std::fs::write(&path, FLOWED).unwrap();
        let plain = load_with(
            &path,
            &Display {
                reflow: false,
                ..Display::default()
            },
        )
        .unwrap()
        .body;
        // Untouched, CRLF and all, exactly as the part arrived.
        assert!(plain.contains("This paragraph was \r\nsplit"), "{plain:?}");
    }

    #[test]
    fn alternative_order_outranks_the_text_ranking() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("msg");
        std::fs::write(&path, ALTERNATIVE).unwrap();
        let order = |types: &[&str]| Display {
            alternative_order: types.iter().map(|t| t.to_string()).collect(),
            ..Display::default()
        };
        // html asked for by name beats plain, which the ranking
        // prefers - and it renders through the built-in html-to-text
        // (raw source is a [pager] html = "raw" away).
        let body = load_with(&path, &order(&["text/html"])).unwrap().body;
        assert!(body.contains("html version"), "{body}");
        assert!(!body.contains("<b>"), "{body}");
        assert!(!body.contains("plain version"), "{body}");
        let raw = Display {
            html_to_text: false,
            ..order(&["text/html"])
        };
        let body = load_with(&path, &raw).unwrap().body;
        assert!(body.contains("<b>html version</b>"), "{body}");
        // First entry that is actually there wins.
        let body = load_with(&path, &order(&["text/enriched", "text/plain"]))
            .unwrap()
            .body;
        assert!(body.contains("plain version"), "{body}");
        // A wildcard takes the first part of that main type.
        let body = load_with(&path, &order(&["text/*"])).unwrap().body;
        assert!(body.contains("plain version"), "{body}");
        // Nothing listed matches: back to the ranking.
        let body = load_with(&path, &order(&["application/pdf"])).unwrap().body;
        assert!(body.contains("plain version"), "{body}");
        // An order entry beats an auto_view filter, unlike the ranking.
        let body = load_with(
            &path,
            &Display {
                filters: std::collections::HashMap::from([(
                    "text/html".to_string(),
                    "cat".to_string(),
                )]),
                alternative_order: vec!["text/plain".into()],
                ..Display::default()
            },
        )
        .unwrap()
        .body;
        assert!(body.contains("plain version"), "{body}");
    }

    /// A forward as attachment: a note, then the attached message,
    /// itself a text and a pdf, then a file after it; `encoding` is
    /// the attached message's Content-Transfer-Encoding line, if any.
    fn forwarded(encoding: &str, inner: &str) -> String {
        format!(
            "From: jane@example.com\r\nSubject: fwd\r\n\
             Content-Type: multipart/mixed; boundary=\"o\"\r\n\r\n\
             --o\r\nContent-Type: text/plain\r\n\r\nsee attached\r\n\
             --o\r\nContent-Type: message/rfc822\r\n{encoding}\r\n{inner}\r\n\
             --o\r\nContent-Type: text/csv; name=\"after.csv\"\r\n\r\na,b\r\n\
             --o--\r\n"
        )
    }

    const INNER: &str = "From: sam@example.com\r\nSubject: =?utf-8?q?the_plans?=\r\n\
         Content-Type: multipart/mixed; boundary=\"i\"\r\n\r\n\
         --i\r\nContent-Type: text/plain\r\n\r\ninner words\r\n\
         --i\r\nContent-Type: application/pdf; name=\"plan.pdf\"\r\n\
         Content-Transfer-Encoding: base64\r\n\r\nJVBERg==\r\n\
         --i--";

    /// mutt's attachment menu lists an attached message and then its
    /// own parts one level down (recvattach.c,
    /// mutt_generate_recvattach_list): its pdf is there to view, save
    /// or forward, and the parts after it keep their own place.
    #[test]
    fn parts_list_what_an_attached_message_holds() {
        for raw in [
            forwarded("", INNER),
            forwarded(
                "Content-Transfer-Encoding: base64\r\n",
                &crate::smtp::b64(INNER.as_bytes()),
            ),
        ] {
            let raw = raw.as_bytes();
            let parts = parts_in(raw).unwrap();
            let shape: Vec<(&str, usize)> = parts
                .iter()
                .map(|p| (p.mimetype.as_str(), p.depth))
                .collect();
            assert_eq!(
                shape,
                [
                    ("text/plain", 0),
                    ("message/rfc822", 0),
                    ("text/plain", 1),
                    ("application/pdf", 1),
                    ("text/csv", 0),
                ]
            );
            assert_eq!(parts[1].subject.as_deref(), Some("the plans"));
            assert_eq!(parts[3].filename.as_deref(), Some("plan.pdf"));
            assert_eq!(part_text_in(raw, 2).unwrap().trim(), "inner words");
            assert_eq!(part_bytes_in(raw, 3).unwrap(), b"%PDF");
            assert_eq!(part_text_in(raw, 4).unwrap().trim(), "a,b");
            assert!(part_bytes_in(raw, 1).unwrap().starts_with(b"From: sam@"));
            assert!(part_bytes_in(raw, 5).is_err());
        }
    }

    /// Deleting goes by the same count: a part after an attached
    /// message is the one deleted, the attached message whole can
    /// go, and a part inside one is refused (rewriting a message
    /// inside a message is not done).
    #[test]
    fn deleting_parts_counts_past_an_attached_message() {
        let raw = forwarded("", INNER);
        let raw = raw.as_bytes();
        let out = without_parts(raw, &[4], "now").unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.contains("x-mutt-deleted") && !out.contains("a,b"),
            "{out}"
        );
        assert!(out.contains("plan.pdf"), "{out}");
        let out = without_parts(raw, &[1], "now").unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(!out.contains("inner words") && out.contains("a,b"), "{out}");
        let err = without_parts(raw, &[3], "now").unwrap_err();
        assert!(
            format!("{err:#}").contains("inside an attached message"),
            "{err:#}"
        );
    }

    #[test]
    fn deleted_parts_leave_mutts_stub_behind() {
        let raw = MULTIPART.as_bytes();
        let out = without_parts(raw, &[1], "Thu, 8 Oct 2026 20:00:00 +0200").unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(text.contains(
            "Content-Type: message/external-body; access-type=x-mutt-deleted;\r\n\texpiration=\"Thu, 8 Oct 2026 20:00:00 +0200\"; length="
        ), "{text}");
        // The part's own header fields stay, inside the stub.
        assert!(text.contains("Content-Disposition: attachment; filename=\"report.pdf\""));
        assert!(text.contains("plain text"), "the rest stays");
        let mail = parse_mail(&out).unwrap();
        let mut body = String::new();
        render(&mail, &Display::default(), &mut body, 0);
        assert!(
            body.contains("[-- This application/pdf (report.pdf) attachment has been deleted --]"),
            "{body}"
        );
        assert_eq!(parts_in(&out).unwrap().len(), 2, "the stub is still a part");
        // A one-part message has nothing to delete but itself.
        assert!(without_parts(b"Subject: x\n\nbody\n", &[0], "now").is_err());
    }

    #[test]
    fn render_entity_shows_the_whole_tree() {
        // What gpg hands back for an encrypted message with an
        // attachment: text plus a part that only a marker can show.
        let entity = concat!(
            "Content-Type: multipart/mixed; boundary=\"m\"\r\n",
            "\r\n",
            "--m\r\n",
            "Content-Type: text/plain\r\n",
            "\r\n",
            "the secret plan\r\n",
            "--m\r\n",
            "Content-Type: application/pdf\r\n",
            "Content-Disposition: attachment; filename=\"plan.pdf\"\r\n",
            "Content-Transfer-Encoding: base64\r\n",
            "\r\n",
            "cGxhbg==\r\n",
            "--m--\r\n",
        );
        let body = render_entity(entity.as_bytes(), &Display::default());
        assert!(body.contains("the secret plan"), "{body}");
        assert!(body.contains("[-- Attachment #2: plan.pdf --]"), "{body}");
        // Not MIME at all: the text comes back as it stands.
        assert_eq!(
            render_entity(b"just words", &Display::default()),
            "just words"
        );
    }

    #[test]
    fn an_undeclared_charset_is_read_as_utf8() {
        let undeclared = |entity: &str, text: &str| {
            let body = render_entity(entity.as_bytes(), &Display::default());
            assert!(body.contains(text), "{body}");
        };
        // No Content-Type at all, as an old rmut sent plain mail; a
        // character of each width UTF-8 has.
        for text in [
            "Καλημέρα κόσμε",
            "Příliš žluťoučký kůň",
            "来週の会議",
            "done 🎉",
        ] {
            undeclared(
                &format!("From: jane@example.com\r\nSubject: hi\r\n\r\n{text}\r\n"),
                text,
            );
        }
        // A Content-Type with no charset parameter: the same.
        undeclared(
            "Content-Type: text/plain\r\n\r\nΚαλημέρα κόσμε\r\n",
            "Καλημέρα κόσμε",
        );
        // A declared charset is still honoured.
        let latin = b"Content-Type: text/plain; charset=iso-8859-1\r\n\r\nse\xf1or\r\n";
        assert!(render_entity(latin, &Display::default()).contains("señor"));
    }

    #[test]
    fn render_alternative_prefers_plain_but_autoview_wins() {
        // No filter: mutt's text ranking picks plain over html, no markers.
        let body = body_of(ALTERNATIVE);
        assert!(body.contains("plain version"), "{body}");
        assert!(!body.contains("html version"), "{body}");
        assert!(!body.contains("Attachment #"), "{body}");
        // An auto_view filter for text/html beats the text ranking.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("msg");
        std::fs::write(&path, ALTERNATIVE).unwrap();
        let filters =
            std::collections::HashMap::from([("text/html".to_string(), "cat".to_string())]);
        let body = load_with(
            &path,
            &Display {
                filters,
                ..Display::default()
            },
        )
        .unwrap()
        .body;
        assert!(body.contains("[-- Autoview using cat --]"), "{body}");
        assert!(body.contains("<b>html version</b>"), "{body}");
        assert!(!body.contains("plain version"), "{body}");
    }

    #[test]
    fn render_rfc822_shows_embedded_headers_and_body() {
        let body = body_of(concat!(
            "From: a@example.com\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"b\"\r\n",
            "\r\n",
            "--b\r\n",
            "Content-Type: text/plain\r\n",
            "\r\n",
            "see below\r\n",
            "--b\r\n",
            "Content-Type: message/rfc822\r\n",
            "\r\n",
            "From: jane@example.com\r\n",
            "Subject: inner\r\n",
            "\r\n",
            "inner body\r\n",
            "--b--\r\n",
        ));
        assert!(body.contains("[-- Attachment #2 --]"), "{body}");
        assert!(body.contains("[-- Type: message/rfc822"), "{body}");
        assert!(body.contains("From: jane@example.com"), "{body}");
        assert!(body.contains("Subject: inner"), "{body}");
        assert!(body.contains("inner body"), "{body}");
    }

    #[test]
    fn thread_headers_are_replaced_whole() {
        let raw = b"From: a@x\r\nReferences: <a@x>\r\n <b@x>\r\nSubject: s\r\nIn-Reply-To: <b@x>\r\n\r\nbody\r\n";
        let out = with_thread_headers(raw, None, &[], false);
        assert_eq!(out, b"From: a@x\r\nSubject: s\r\n\r\nbody\r\n");
        // break-thread's marker goes on, and comes off again when the
        // message is linked back under a parent.
        let broken = with_thread_headers(raw, None, &[], true);
        assert_eq!(
            broken,
            b"From: a@x\r\nSubject: s\r\nX-Rmut-Thread: broken\r\n\r\nbody\r\n"
        );
        let out = with_thread_headers(
            &broken,
            Some("<p@x>"),
            &["<r@x>".into(), "<p@x>".into()],
            false,
        );
        assert_eq!(
            out,
            b"From: a@x\r\nSubject: s\r\nIn-Reply-To: <p@x>\r\nReferences: <r@x> <p@x>\r\n\r\nbody\r\n"
        );
        // LF mail stays LF, and a message with no body is fine.
        let out = with_thread_headers(b"From: a@x\nSubject: s\n", Some("<p@x>"), &[], false);
        assert_eq!(out, b"From: a@x\nSubject: s\nIn-Reply-To: <p@x>\n");
    }

    #[test]
    fn list_actions_take_the_first_mailto_of_each_header() {
        let raw = b"From: a@x\r\nList-Id: <dev.example.com>\r\n\
List-Unsubscribe: <https://lists.example.com/leave>, <mailto:dev-leave@example.com?subject=x>\r\n\
List-Help: <https://lists.example.com/help>\r\nSubject: s\r\n\r\nbody\r\n";
        let actions = list_actions(raw);
        assert_eq!(actions.len(), 6);
        assert_eq!(
            actions[3],
            (
                "Unsubscribe",
                Some("mailto:dev-leave@example.com?subject=x".to_string())
            ),
            "the mailto wins over the https that came first"
        );
        assert_eq!(
            actions[0],
            ("Help", Some("https://lists.example.com/help".to_string())),
            "no mailto: the first URL, so the refusal can name it"
        );
        assert_eq!(actions[1], ("Post", None));
    }
}
