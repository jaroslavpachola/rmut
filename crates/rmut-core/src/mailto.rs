//! RFC 6068 `mailto:` URLs, for `rmut mailto:...` as a desktop mail
//! handler. Only the headers a compose window can honor are read
//! (to, cc, bcc, subject, body); anything else is ignored rather than
//! smuggled into the draft, since a URL is untrusted input.

/// The pieces of a `mailto:` URL that reach a draft.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Mailto {
    pub to: String,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub subject: String,
    pub body: String,
}

/// Parse a `mailto:` URL. Not one is `None`; a malformed query simply
/// contributes nothing, which is what a mail handler should do rather
/// than refusing to open.
pub fn parse(url: &str) -> Option<Mailto> {
    let rest = url
        .get(..7)
        .filter(|scheme| scheme.eq_ignore_ascii_case("mailto:"))
        .map(|_| &url[7..])?;
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (rest, None),
    };
    let mut out = Mailto {
        to: address(path),
        ..Default::default()
    };
    let mut extra_to: Vec<String> = Vec::new();
    for pair in query.into_iter().flat_map(|q| q.split('&')) {
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        // Header names are case-insensitive in a mailto URL.
        match decode(name, Plus::Space).to_ascii_lowercase().as_str() {
            "to" => {
                let value = address(value);
                if !value.is_empty() {
                    extra_to.push(value);
                }
            }
            "cc" => out.cc = non_empty(address(value)),
            "bcc" => out.bcc = non_empty(address(value)),
            "subject" => out.subject = one_line(&decode(value, Plus::Space)),
            "body" => out.body = decode(value, Plus::Space),
            _ => {}
        }
    }
    for more in extra_to {
        if out.to.is_empty() {
            out.to = more;
        } else {
            out.to = format!("{}, {more}", out.to);
        }
    }
    Some(out)
}

/// An address field: `+` is part of a name, and a header is one
/// line whatever the URL encoded into it.
fn address(value: &str) -> String {
    one_line(&decode(value, Plus::Literal))
}

fn non_empty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

/// A header value cannot carry newlines: folding them away keeps a
/// crafted URL from injecting extra headers into the draft.
fn one_line(value: &str) -> String {
    value
        .replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string()
}

/// What a `+` means: a space in free text, as browsers write it, and
/// itself in an address.
#[derive(Clone, Copy, PartialEq)]
enum Plus {
    Space,
    Literal,
}

/// Percent-decoding. Invalid escapes stay literal instead of being
/// dropped.
fn decode(input: &str, plus: Plus) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' if plus == Plus::Space => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    None => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_address() {
        let m = parse("mailto:jane@example.com").unwrap();
        assert_eq!(m.to, "jane@example.com");
        assert_eq!(m.subject, "");
        assert_eq!(m.body, "");
    }

    #[test]
    fn query_headers_and_escapes() {
        let m = parse(
            "mailto:jane@example.com?subject=Lunch%20on%20Friday&cc=petr@example.com\
             &body=Hi%20Jane%2C%0Aare%20you%20free%3F",
        )
        .unwrap();
        assert_eq!(m.to, "jane@example.com");
        assert_eq!(m.subject, "Lunch on Friday");
        assert_eq!(m.cc.as_deref(), Some("petr@example.com"));
        assert_eq!(m.body, "Hi Jane,\nare you free?");
        assert_eq!(m.bcc, None);
    }

    #[test]
    fn several_recipients_join() {
        let m = parse("mailto:a@x,b@x?to=c@x").unwrap();
        assert_eq!(m.to, "a@x,b@x, c@x");
        let m = parse("mailto:?to=only@x").unwrap();
        assert_eq!(m.to, "only@x");
    }

    #[test]
    fn plus_is_a_space_and_bad_escapes_stay() {
        let m = parse("mailto:a@x?subject=one+two%zz%2").unwrap();
        assert_eq!(m.subject, "one two%zz%2");
    }

    #[test]
    fn a_crafted_subject_cannot_add_headers() {
        let m = parse("mailto:a@x?subject=hi%0ABcc:%20evil@x").unwrap();
        assert!(!m.subject.contains('\n'), "{:?}", m.subject);
        assert_eq!(m.subject, "hi Bcc: evil@x");
        assert_eq!(m.bcc, None);
    }

    /// Every header a URL fills is one line: a list's List-* mailto
    /// comes from a received message, so a crafted one must not add
    /// a Bcc through to, cc or bcc any more than through the subject.
    #[test]
    fn no_crafted_address_field_can_add_headers() {
        let m = parse(
            "mailto:a@x%0ABcc:%20p@x?to=b@x%0D%0ABcc:%20q@x\
             &cc=c@x%0ABcc:%20r@x&bcc=d@x%0AX-Evil:%201",
        )
        .unwrap();
        for field in [&m.to, m.cc.as_ref().unwrap(), m.bcc.as_ref().unwrap()] {
            assert!(!field.contains(['\r', '\n']), "{field:?}");
        }
        assert_eq!(m.to, "a@x Bcc: p@x, b@x Bcc: q@x");
    }

    /// RFC 6068 gives `+` no meaning, and in an address it is part of
    /// the name (`jane+lists@`); only the free text keeps the browser
    /// habit of `+` for a space. The scheme is case-insensitive.
    #[test]
    fn a_plus_in_an_address_stays_and_any_case_of_scheme_works() {
        let m = parse("mailto:jane+lists@example.com?cc=sam+x@example.com&subject=a+b").unwrap();
        assert_eq!(m.to, "jane+lists@example.com");
        assert_eq!(m.cc.as_deref(), Some("sam+x@example.com"));
        assert_eq!(m.subject, "a b");
        let m = parse("Mailto:jane@example.com").unwrap();
        assert_eq!(m.to, "jane@example.com");
    }

    #[test]
    fn not_a_mailto() {
        assert_eq!(parse("https://example.com"), None);
        assert_eq!(parse("/home/alex/Maildir"), None);
    }
}
