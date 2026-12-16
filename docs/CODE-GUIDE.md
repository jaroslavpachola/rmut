# rmut code guide: Rust through a real mail client

Written against rmut 2.23.0 (tag `v2.23.0`); later rounds have fixed most of what it lists. Each shortcoming below says whether it is **fixed** (and where to look) or **open**, as checked against the code at 2.52.0 (R160); the teaching text and its line numbers are left as they were, so search for the quoted code. `docs/PLAN.md` (Code health, R108 to R118, and R160) has the detail.

## How to read this guide

This guide teaches Rust by walking through rmut: about 82,000 lines of edition-2024 Rust (57,000 at 2.23.0) that ship as five crates on crates.io. Each section takes one language topic, shows where rmut does it well (with `file:line` references you can open), and then says where it falls short. The last sections collect the code smells and give you exercises.

It is written for someone who knows another language and has read the first half of *The Rust Programming Language*. You do not need to know mail. The few mail terms that matter are a **maildir** (one file per message), an **mbox** (one file holding many), **IMAP** (mail on a server), and **MIME parts** (the body and attachments inside a message).

Read the guide with the repo open. Line numbers are as of release 2.23.0 (tag `v2.23.0`) and will drift, so search for the quoted code if a line has moved.

### The workspace

rmut is a Cargo workspace. The root `Cargo.toml` holds the shared version, the edition and every dependency version in `[workspace.dependencies]`, and each crate inherits them with `anyhow = { workspace = true }`. Dependencies point one way only, from the bottom of this table to the top:

| Crate | Lines (2.52.0) | Role | Depends on |
| --- | --- | --- | --- |
| `rmut-core` | 27,159 | Mail as data: parsing messages, maildir, mbox, IMAP, SMTP, threading, search patterns, the muttrc and TOML config. It has no UI and no notion of a cursor. | mailparse, rustls, chrono, serde |
| `rmut-session` | 18,929 | An open mailbox and everything you can do to it: selection, marks, sync, compose, prompts. Works without a screen. | rmut-core |
| `rmut-front` | 11,739 | What every front end needs and no toolkit provides: the key vocabulary, the keymap, pager layout, status lines. "Nothing in here draws." | rmut-core, rmut-session |
| `rmut` | 4,471 | The terminal front end, built on ratatui and crossterm. | the three above |
| `rmut-egui` | 19,914 | The window front end, built on eframe/egui 0.38, with an embedded Neovim, a portal file chooser and a look of its own. | the three above |

```text
     rmut (terminal)                 rmut-egui (window)
     ratatui, crossterm              eframe/egui, Neovim, portal
            |    \                      /    |
            |     v                    v     |
            |           rmut-front           |
            |   keys, keymap, pager layout,  |
            |   status lines; draws nothing  |
            |               |                |
            v               v                v
                       rmut-session
          an open mailbox: selection, marks, sync,
          compose, prompts; works without a screen
                            |
                            v
                        rmut-core
          mail as data: messages, maildir, mbox, IMAP,
          SMTP, threading, patterns, muttrc and config

   calls go down; results come back up as values
   (Outcome, FrontOp, notices), never as UI calls
```

Both front ends also call `rmut-session` and `rmut-core` directly. Results never go up as UI calls; they go up as values that the front end chooses how to show.

On top of that come about 7,000 lines of Python end-to-end tests under `tests/e2e/` (run with `tests/e2e/run.py`), which drive the real terminal binary.

The layering is the first lesson. Anything that can be tested without a screen is pushed down into a crate that has no screen. `rmut-session` tells the front end *what* happened, as notices and operations, and never *how* to show it. That is why two very different UI toolkits can sit on one session. Section 7 shows how the contract works.

## Ownership and borrowing

rmut's signatures follow the rule you want to learn first: **take borrowed views (`&str`, `&[u8]`, `&Path`) and return owned values (`String`, `Vec`, `PathBuf`)**. Most of the interesting borrow-checker moments are about `&mut self` on a large struct, and the code solves them in a handful of repeatable ways.

### Borrow when you can, own when you must: `Cow`

Headers are nearly always valid UTF-8, but sometimes they are Latin-1 bytes. `unfold` (`crates/rmut-core/src/rfc2047.rs:43`) pays for a copy only in the rare case:

```rust
let text = match std::str::from_utf8(raw) {
    Ok(s) => Cow::Borrowed(s),
    Err(_) => Cow::Owned(raw.iter().map(|&b| char::from(b)).collect()),
};
```

`Cow<str>` ("clone on write") is either a borrowed `&str` or an owned `String`. It derefs to `&str` either way, so the code that follows does not care which it got.

### Lifetimes on an enum: a typed handle into the config

`:set index_format=...` has to reach one field of a big `Config` struct by name. `crates/rmut-core/src/command.rs:314` does it without reflection or macros, using an enum whose variants *hold mutable borrows*:

```rust
enum Slot<'a> {
    Text(&'a mut Option<String>),
    Flag(&'a mut bool),
    Num16(&'a mut u16),
    // ..
}

fn slot<'a>(cfg: &'a mut Config, name: &str) -> Option<Slot<'a>> {
    use Slot::*;
    Some(match name {
        "index_format" => Text(&mut cfg.index.format),
        // ..
        _ => return None,
    })
}
```

The `'a` says that the returned `Slot` cannot outlive the `&mut Config` it came from. While a `Slot` exists, nobody else can touch the config, and the compiler enforces that. The caller then writes through it with `Slot::Flag(field) => *field = is_yes(value)`. The `Some(match .. { _ => return None })` shape is a neat way to turn a match with a fallback into an `Option`.

### Ownership as a state transition

STARTTLS upgrades a plain connection to TLS. `crates/rmut-core/src/smtp.rs:73` does it by *consuming* the old connection:

```rust
let tcp = conn.into_stream().into_tcp()?;
conn = Conn::new(net::wrap_tls(tcp, host)?, /* .. */);
```

`into_*` methods take `self` by value, so after the upgrade the plaintext connection no longer exists, and you cannot write a password to it by mistake. When a value should not be usable after a step, make the step take `self`.

### Four ways out of a `&mut self` conflict

The `Session` struct is large, and most of its methods take `&mut self`. That creates the classic problem: you need part of `self` while another part is already borrowed mutably. rmut uses four answers, and you will reuse them for years:

1. **Copy a small value out first.** `mark_selected` takes `&mut self` and a closure, so the closure cannot also read `self.config`. The fix is to snapshot the two settings into a `Copy` struct before the call (`crates/rmut-session/src/function.rs:642`):

```rust
let rules = self.delete_rules();          // #[derive(Clone, Copy)] struct DeleteRules
self.mark_selected(tagged, "delete", move |m| { rules.mark(m); })
```

2. **Swap instead of move.** You cannot move a field out of `&mut self`, but you can replace it. Switching mailboxes builds a whole new `Session` and carries over the user's parts (`crates/rmut-session/src/lib.rs:1079`):

```rust
next.notices = mem::replace(&mut self.notices, Box::new(Silence));
next.outbox = mem::take(&mut self.outbox);
*self = next;
```

`mem::take` leaves `Default::default()` behind, and `mem::replace` leaves a value you choose. `*self = next` drops the old session in place. Learn these two functions early; they come up whenever ownership feels stuck.

3. **Pass the borrow in rather than capturing it.** A stored callback is `Box<dyn FnOnce(&mut Session, Result<Done>)>`. It is handed the session when it runs instead of capturing it when it is created (section 6).
4. **Clone and move on.** Sometimes cloning is the honest answer. In the window, `copy_text` does `let ctx = self.ctx.clone();` before calling `self.note(..)`. An `egui::Context` is an `Arc` inside, so the clone is a reference-count bump. Know what your clone costs before you reach for it.

### Option and iterator plumbing

The header cache shows `Option` combinators replacing four levels of `match` (`crates/rmut-core/src/hdrcache.rs:137`):

```rust
let mut cached: HashMap<String, Entry> = read_cache(cache_file)
    .filter(|c| c.decoder == DECODER)
    .map(|c| c.entries.into_iter().map(|e| (e.key.clone(), e)).collect())
    .unwrap_or_default();
```

A missing file, a corrupt file and an outdated format all collapse into "start with an empty cache", which is exactly the intent. (Since R153 the file is rmut's own length-prefixed binary rather than TOML, and `decode` is the same idea inside: every read a checked `Option`, so a damaged file ends in `None`.)

An `Option` is also an iterator of zero or one items, so you can chain it onto a list (`crates/rmut-session/src/lib.rs:695`):

```rust
for spec in config.mail.mailboxes.iter_mut()
    .chain(config.mail.trash.as_mut())
    .chain(config.mail.postponed.as_mut())
{ *spec = remote::canonical_spec(spec); }
```

### Where it falls short

- **506 `.clone()` calls in non-test code**, 181 of them in `rmut-session`. Many are cheap or necessary, but some are only there to satisfy the borrow checker (**open**: about 580 now, 197 in `rmut-session`):
  - `self.config.mail.mailboxes.clone()` (`lib.rs:1753`) clones a whole `Vec<String>` just to loop over it while `self` is borrowed. Collect the few values you need, or restructure so the loop borrows `self.config` alone. (Open: now `crates/rmut-session/src/network.rs:522`.)
  - `Session::open(&imap.facts.cache.clone(), ..)` (`lib.rs:1000`) clones a value only to borrow it. `&imap.facts.cache` is enough. (Fixed for IMAP: `Remote::locally` hands the cache in. Open for mbox: `open_mbox` still does `let cache = mbox.cache.clone();` before `Session::open(&cache, ..)`.)
- **Allocation inside a sort comparator.** `apply_sort` calls `to_lowercase()` on *both* sides of every comparison (`lib.rs:2123`). That is about 2·n·log n allocations. The same file already shows the fix at `lib.rs:6056`: `sort_by_cached_key(|m| m.env.from.to_lowercase())` computes each key once. (Fixed: `apply_sort` sorts by cached keys, `crates/rmut-session/src/index.rs`.)
- **`Vec::remove(0)` as a queue.** `take_request` (`crates/rmut-session/src/ask.rs:1302`), the undo stack (`lib.rs:1907`) and the outbox (`lib.rs:4604`) pop from the front of a `Vec`, which shifts every remaining element. `VecDeque::pop_front` is O(1), and the session already uses `VecDeque` for `deferred`. (Fixed: none of the three pops from the front of a `Vec` any more.)

## Types that carry meaning

rmut's best idea is that every user action is an enum variant, and the compiler checks that each place dispatching on it handles every variant. Its most common weakness is the opposite: state that should be one enum is spread over several `Option` and `bool` fields, or kept as a string.

### Actions as enums, and exhaustive matches as a checklist

`Function` (in `rmut-session`) and `PagerAction` (in `rmut-front`) list everything a user can do. Each variant has a `name()` for config files, a `describe()` for help, and a dispatch arm. None of those matches has a `_ =>` arm, so adding a variant breaks the build in every place that has not yet decided what to do with it. That is the compiler acting as your checklist.

Across crates that guarantee is weaker, because a downstream `match` might use `_`. So the front ends opt in to a *restriction* lint on the one function that dispatches `FrontOp` (`crates/rmut-egui/src/app.rs:2642`):

```rust
/// Every `FrontOp` has an arm here, and the lint keeps it so: a
/// new one fails this build until the window says what it does with it.
#[deny(clippy::wildcard_enum_match_arm)]
fn run_front_op(&mut self, op: FrontOp) {
```

Putting a lint on a single function instead of the whole crate is a good technique to copy. The comment is honest about its limit: an arm that just calls `self.not_yet("..")` satisfies the lint as well as a real implementation does.

### Enums that carry the state of a half-finished operation

A question on the prompt line ("Bounce to?", then "Bounce message to jane@example.com? (y/n)") is a small state machine. rmut keeps all of its state *in the token handed to the front end*: `KeyAsk::BounceConfirm { to, tagged }` (`crates/rmut-session/src/ask.rs`). A question is either a line or a key, and so is its token: `LineAsk` rides on `Ask::Line`, `KeyAsk` on `Ask::Key`. The front end hands the token back unchanged inside the answer, `Answer::Line(LineAsk, &str)` or `Answer::Key(KeyAsk, Key)`, so a key cannot answer a line question, and `answer_line` and `answer_key` each match their token exhaustively:

```rust
match what {
    LineAsk::Limit => { self.set_limit(input); None }
    // ..
    LineAsk::BounceTo { tagged } => { /* ask: "Bounce message to {to}? (y/n)" */ }
    // ..
}
// and in answer_key:
    KeyAsk::BounceConfirm { to, tagged } => { /* bounce on y */ }
```

Each arm reads as "in this state, on this input", and a new question that no arm handles does not compile.

### An enum instead of a trait object

A connection is either plain TCP or TLS. `crates/rmut-core/src/net.rs:52` uses an enum rather than `Box<dyn Read + Write>`:

```rust
pub(crate) enum Stream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}
impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self { Stream::Plain(s) => s.read(buf), Stream::Tls(s) => s.read(buf) }
    }
}
```

When the set of variants is closed and known, an enum beats `dyn`: no vtable, no allocation for the small case, and you can still match on it. The TLS variant is `Box`ed because it is much larger than a `TcpStream`, and an enum is as big as its largest variant.

### Patterns worth knowing

- **Guards on `Result`** (`crates/rmut-core/src/maildir.rs:98`). Another mail client may move a file while rmut scans the folder, and that is expected, not an error:

```rust
let meta = match std::fs::metadata(entry.path()) {
    Ok(meta) if meta.is_file() => meta,
    Ok(_) => continue,
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
    Err(e) => return Err(e).with_context(|| format!("reading {}", entry.path().display())),
};
```

- **`@` bindings with or-patterns** (`crates/rmut-core/src/pattern.rs:435`): `Some(Tok::Op(op @ ('(' | '<' | '>')))` matches any of three characters and names the one it found.
- **Slice patterns** for msgpack-RPC messages (`crates/rmut-egui/src/nvim.rs:182`): `[kind, method, params] if kind.as_u64() == Some(2) => ..`. The pattern checks the length and binds the elements in one step.
- **`let .. else`** for early exits. There are 50 of them in `rmut-core` alone, for example `let (Some(action), Some(key)) = (.., ..) else { warnings.push(..); continue; };` in the keymap loader.

### The house style: `match` on a `bool`

You will see this about 57 times in non-test code:

```rust
// crates/rmut-core/src/flowed.rs:37
let content = match flowed && delsp {
    true => &rest[..rest.len() - 1],
    false => rest,
};
```

The argument for it is that two symmetric branches that each produce a value line up visually as a table. The argument against is that the same code base has about 2,200 `if`s, clippy's pedantic `match_bool` flags every one, and a reader new to Rust may wonder what the `match` is buying. It is a matter of taste, not a bug. In your own code, pick one form and use it consistently. `if .. { } else { }` is what most Rust readers expect.

### Where it falls short: states the types allow but the program forbids

"Make illegal states unrepresentable" is the most useful design rule Rust's type system offers. These spots break it:

- **Two `Option`s that must not both be `Some`.** `Session` has `imap: Option<Imap>` and `mbox: Option<Mbox>` (`crates/rmut-session/src/lib.rs:450`). Code has to check `self.imap.is_none() && self.mbox.is_none()` to mean "a maildir". Better: `enum Backend { Maildir, Mbox(Mbox), Imap { imap, idle, backfill } }`. The window has the same shape with `editing: Option<(Child, PendingEdit)>` next to `nvim: Option<(Embedded, PendingEdit)>`. Make that an `enum Editor { Terminal(Child), Nvim(Embedded) }`. (Fixed: `enum Backend` in `crates/rmut-session/src/lib.rs`, `enum Editor` in `crates/rmut-egui/src/app.rs`.)
- **Six parallel vectors.** `thread_depth`, `thread_root`, `thread_pseudo`, `thread_parent`, `thread_children` and `thread_members` (`lib.rs:467`) must all stay the same length as `msgs`. One `Vec<ThreadInfo>` makes that automatic. (Fixed: `pub thread: Vec<ThreadInfo>` on `Session`.)
- **Anonymous tuples.** `opened: Option<(String, u64, Option<SystemTime>, Vec<u8>)>` (`lib.rs:551`). Nobody can tell what the `u64` is at a use site. A named struct costs four lines. (Fixed: `opened: Option<Decrypted>`.)
- **Strings where an enum belongs.** mutt's "quad options" (`yes`, `no`, `ask-yes`, `ask-no`) are kept as `Option<String>` and compared by hand at more than eight sites. Some test `quad != "ask-no"` (`crates/rmut-session/src/ask.rs:595`) and others test `== "ask-yes"` (`ask.rs:529`), so an unknown value behaves differently depending on where it is read. A `#[derive(Deserialize)] #[serde(rename_all = "kebab-case")] enum Quad { Yes, No, AskYes, AskNo }` would reject typos when the config loads. (Fixed: `enum Quad` in the config, matched at every site.)
- **Meaning hidden in text.** An expired or revoked signing key comes back as `Sig::Good(format!("{} (revoked key)", uid()))` (`crates/rmut-core/src/pgp.rs:106`). A caller cannot tell a revoked key from a good one without searching the string. `Sig::Good { uid, caveat: Option<KeyState> }` puts it in the type. (Fixed: `Sig::Good { uid, key: KeyState }`.)
- **A wildcard where exhaustiveness was promised.** `answer` ends with `_ => None` (`ask.rs:1294`), so a new `AskKind` that no arm handles is silently ignored. Splitting it into `AskKind::Line(..)` and `AskKind::Key(..)`, each matched exhaustively, would let the compiler catch it. (Done in R112: `LineAsk` and `KeyAsk`, described above.)
- **Bare `bool` arguments.** `step_message(true, true)` and `thread_mark(true, ThreadOp::Delete)` cannot be read at the call site. Two-variant enums (`Direction::Forward`, `Skip::Deleted`) cost nothing at runtime and make the call self-describing. (Done in R112 for these and for save/copy: `step_message(Direction::Next, Landing::Undeleted)`, `thread_mark(ThreadScope::Subthread, ..)`, `ask_copy(CopyOp::Save, ..)`.)
- **Lists kept in sync by hand.** `PagerAction::name()`, `describe()` and `all()` each list 53 variants (`crates/rmut-front/src/keymap.rs:182`, `:241`, `:300`). A variant missing from `all()` still compiles. A small `macro_rules!` that generates the enum and its tables from one list removes the risk. (Done in R113: `rmut_core::named_enum!`.)

## Errors

rmut uses `anyhow` for anything that can fail for an operational reason: I/O, the network, a malformed message. It uses `Result<_, String>` for parsers whose messages go straight to the status line. The anyhow side is done well. The weak spots are where the two styles meet, and where an error travels as a side effect instead of as a `Result`.

### anyhow: context, not replacement

Most fallible functions return `anyhow::Result<T>` and propagate with `?`. On the way up they add a description of what they were doing, with `.context(..)` or, when building the message costs something, `.with_context(|| ..)`. There are 115 of those calls, plus 33 `bail!` and 33 `ensure!`.

The key lesson is in `crates/rmut-core/src/net.rs:289`. An I/O error is wrapped with the peer name and the timeout, but **the original `io::Error` stays in the chain**:

```rust
/// "imap.example.com:993 timed out after 30s while reading", or
/// the plain error with the server named.
fn io_error(&self, err: std::io::Error, doing: &str) -> anyhow::Error {
    // The io error stays in the chain: `is_timeout` and
    // `is_connection_error` read it, and IDLE ticks on it.
```

Because of that, code higher up can still ask what *kind* of failure it was:

```rust
pub(crate) fn is_timeout(err: &anyhow::Error) -> bool {
    err.downcast_ref::<std::io::Error>().is_some_and(|e| {
        matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
    })
}
```

If you replace an error with `format!("{e}")`, you keep the words and lose the type. Wrap with context instead, and callers can both print the full story and branch on the cause.

Two printing details are worth knowing. `{e}` prints only the outermost message, and `{e:#}` prints the whole chain on one line, `outer: inner: root`. Error text in rmut is lowercase, has no final period, and its contexts read as "what I was doing": `"reading {}"`, `"writing the export"`, `"renaming to {}"`. That is the Rust convention, because the messages get joined into chains.

### Panics stay at the boundary

The export command runs over thousands of messages from the wild. `guarded` (`crates/rmut-session/src/export.rs:222`) makes sure that one malformed message cannot abort the whole run:

```rust
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T, String> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(err)) => Err(format!("{err:#}")),
        Err(payload) => { /* downcast to &str or String */ Err(format!("rmut bug: {what}")) }
    }
}
```

`catch_unwind` is not exception handling. It is a firewall at a boundary you choose. Note the `downcast_ref::<&str>()` then `downcast_ref::<String>()`: `panic!("literal")` and `panic!("{x}")` produce payloads of different types.

Apart from that boundary, panics are rare. There are 19 `.unwrap()` and 18 `.expect(..)` in non-test code across 57,000 lines, mostly on invariants or `Mutex::lock()`. Unwrapping a lock is defensible, because a poisoned mutex means another thread already panicked. (Since R160 there are no bare `.unwrap()`s outside tests: clippy's `unwrap_used` is in the workspace lints, `clippy.toml` allows it in tests, and the 25 `.expect(..)`s left in library and binary code each name the invariant they rely on.)

### Where it falls short

- **A server can crash the SMTP client.** (Fixed in R108: `line.get(..3)`.) `crates/rmut-core/src/smtp.rs:177`:

```rust
ensure!(line.len() >= 3, "short SMTP reply: {line}");
let code: u16 = line[..3].parse()?;
```

`line.len()` counts *bytes*, and `line[..3]` panics if byte 3 falls inside a multi-byte character. A reply such as `"2€0 ok"` is long enough but panics on the slice. Use `line.get(..3)`, which returns `None` instead of panicking, or parse from `line.as_bytes()`. Never slice a `String` that came from the network at a fixed byte offset.

- **Overflow on user input.** The `~z` size pattern does `.map(|n| n * scale)` (`crates/rmut-core/src/pattern.rs:693`). `~z 20000000000G` panics in a debug build and silently wraps in release. `n.checked_mul(scale).ok_or_else(err)` turns it into a normal error. (Fixed in R108.)
- **Deciding by error text.** `is_connection_error` (`net.rs:136`) checks `c.to_string().contains("server closed the connection")`. That works only as long as the `bail!` at `net.rs:322` keeps the same wording. Return `io::Error::new(ErrorKind::UnexpectedEof, ..)` there instead, and the existing `downcast_ref::<io::Error>()` catches it by type. (Fixed in R115: a typed `NetError`.)
- **Errors reported as side effects.** `deliver(&mut self, held)` returns `()` and reports failure through the notice sink, so `flush_on_exit` later reads the error back off the message line (`take_error`, `crates/rmut-session/src/lib.rs:4639`). `deny_readonly()` is a predicate that also posts an error. This is why nearly every session method needs `&mut self`, even ones that only read. A cleaner split: core operations return `Result`, and only the `run_function`/`answer` boundary turns errors into notices. (Fixed in R115: `deliver` returns `anyhow::Result<()>`, and `Session::writable()` is the query beside `deny_readonly`.)
- **`String` on both sides.** `create_folder` returns `Result<String, String>` (`lib.rs:3152`), where both arms are display text. Inside, one closure formats with `{e:#}` and the next with `{e}` (`lib.rs:3157` and `:3171`), so one shows the full cause and the other drops it. Returning `anyhow::Result<FolderId>` and letting the caller word the message would remove both problems. (Fixed in R115: the folder operations return `anyhow::Result<String>`, and the front end words the note with `{err:#}`.)

### A note on `anyhow` in a library

`rmut-core` is published on crates.io, yet its API returns `anyhow::Error`. The usual advice is: **applications use anyhow, libraries define error types** (often with `thiserror`), so that callers can match on failures. Here the only callers are rmut's own crates, so anyhow is a reasonable shortcut. But `is_timeout` and `is_connection_error`, which work out the error's kind after the fact, show what a typed `enum NetError { Timeout, Closed, Io(io::Error), .. }` would have given for free.

## Text, iterators and Unicode

A mail client is mostly a text-processing program, and Rust makes you face what other languages hide: a string has **bytes** (what `len()` and slicing use), **chars** (Unicode scalar values) and **columns** (how wide it is on screen). rmut handles all three carefully, and its comments say which one each line is about.

### Three measures of one string

| Measure | Rust API | Used in rmut for |
| --- | --- | --- |
| Bytes | `s.len()`, `&s[a..b]`, `find()` offsets | Storage, protocol parsing, search highlight ranges |
| Chars | `s.chars()`, `char_indices()` | The cursor in the line editor, wrapping |
| Columns | `unicode_width::UnicodeWidthChar::width()` | Fitting text to the terminal: CJK and emoji take 2 columns, combining marks 0 |

The line editor keeps its cursor as a *char* index, then converts it to a byte offset only when it edits the `String` (`crates/rmut-front/src/editor.rs:12`):

```rust
/// Byte offset of the `cursor`-th char (the length when past the end).
pub fn byte_at(buf: &str, cursor: usize) -> usize {
    buf.char_indices().nth(cursor).map(|(i, _)| i).unwrap_or(buf.len())
}
```

The pager wraps a line by *columns*, but works on a `&[char]` so that it can index positions safely (`crates/rmut-front/src/pager.rs:406`):

```rust
fn wrap_ranges(chars: &[char], width: usize, smart: bool) -> Vec<(usize, usize)> {
    use unicode_width::UnicodeWidthChar as _;
    let cols = |c: char| c.width().unwrap_or(0);
    if chars.iter().map(|&c| cols(c)).sum::<usize>() <= width {
        return vec![(0, chars.len())];
    }
```

`use Trait as _;` imports a trait's methods without its name. You need the trait in scope to call `c.width()`, but you never write `UnicodeWidthChar` yourself. A test pins the behaviour down: `wide_characters_wrap_by_the_columns_they_take` (`pager.rs:583`).

### Byte offsets that are safe by construction

Sometimes you do want byte offsets, because they are fast and `find` returns them. rmut keeps them safe by making sure both ends sit on ASCII, and it says so:

- `crates/rmut-core/src/rfc2047.rs:71`: `// Both ends sit on ASCII, so these slices are on char boundaries.`
- `crates/rmut-core/src/pattern.rs:46`, where search highlighting needs byte ranges into the *original* text:

```rust
/// Byte ranges of every match in `text`, for highlighters. The
/// substring fallback compares ASCII-case-insensitively (which
/// keeps offsets valid, unlike full lowercasing).
pub fn find_ranges(&self, text: &str) -> Vec<(usize, usize)> {
    let hay = text.to_ascii_lowercase();
```

This is a subtle point worth remembering. `to_lowercase()` can change a string's byte length (`"İ"` is 2 bytes, and its lowercase form is 3), so offsets found in the lowered copy would not fit the original. `to_ascii_lowercase()` never changes the length. The SMTP panic in section 4 is exactly what happens when this care slips.

### Memoising with interior mutability

Re-wrapping a long message on every frame would be wasteful, so the pager caches its rows (`pager.rs:211`):

```rust
#[derive(Default)]
pub struct RowCache {
    built: std::cell::RefCell<Option<(RowKey, std::rc::Rc<Vec<Row>>)>>,
}

#[derive(PartialEq)]
struct RowKey { width: usize, full_headers: bool, hide_quoted: bool, /* .. */ }
```

Three ideas in a few lines:

- `RefCell` lets a method that takes `&self` update the cache. Reading is logically immutable even though it fills the cache.
- The key is *every input that changes the result*, compared with `PartialEq`. Forget one field and the cache serves stale rows, so the struct doubles as documentation.
- Handing out `Rc<Vec<Row>>` makes each "copy" a reference-count increment instead of a clone of thousands of rows.

This is the only `RefCell` in the workspace, and there is no `Rc<RefCell<..>>` anywhere. That is a sign of a design that mostly passes ownership around instead of sharing it.

### A hand-written parser over `Peekable`

mutt's search patterns (`~f jane ~s report | ~N`) are parsed by a small recursive-descent parser in `crates/rmut-core/src/pattern.rs:316`. It first lexes the input into a `Tok` enum, then parses `or` → `and` → unary over a `Peekable` iterator of tokens:

```rust
while !matches!(toks.peek(), None | Some(Tok::Or) | Some(Tok::RParen)) { /* .. */ }
```

`matches!` turns a pattern into a `bool`, and `peek()` looks one token ahead without consuming it. A local closure, `let mut arg = || match toks.next() { .. }` (`pattern.rs:451`), removes the repetition from about 35 operator arms. Here is the trade-off. A parser combinator crate such as `nom` or `chumsky` would be shorter, but this has no dependency, gives exactly mutt's error messages, and is easy to step through in a debugger.

### Treat input from outside as hostile

- **Bound what you allocate.** An IMAP server announces the size of a literal before sending it. `crates/rmut-core/src/imap.rs:436` refuses absurd sizes and does not trust the number for preallocation either:

```rust
ensure!(n <= 256 << 20, "literal too large ({n} bytes)");
let mut lit = Vec::with_capacity(n.min(1 << 20));
```

- **Validate before you format a protocol line.** `smtp.rs:43` rejects envelope addresses that contain spaces, control characters, `<` or `>` before building `RCPT TO:<..>`. A CR or LF in a crafted address "would start another command". That is the same bug class as SQL injection, in SMTP.
- **Avoid pipe deadlocks.** When you pipe a large input into a child process *and* read its output, write stdin from a separate thread (`crates/rmut-core/src/pgp.rs:76`). Otherwise the child fills its stdout pipe while you are still blocked writing to its stdin, and both sides wait forever.

### Where it falls short

- **`s += &format!(..)`, 179 times.** It is most common in `muttrc.rs`, which writes TOML by hand. Each call builds a temporary `String` and then copies it. `use std::fmt::Write;` then `write!(s, "..", ..)` writes straight into the buffer. (Fixed: the hand-written TOML went in R113, and `format_push_string` is in the workspace lints.)
- **Hand-rolled TOML quoting is incomplete.** `quote` (`crates/rmut-core/src/muttrc.rs:2535`) escapes only `\\` and `"`, but TOML also requires control characters to be escaped. A muttrc value with a tab or an escape character produces an invalid `config.toml`. Since the `toml` crate is already a dependency, `toml::Value::String(v.into()).to_string()` quotes correctly. (Fixed: the `toml` crate writes the config.)
- **A line reader written twice.** `imap::read_line` (`imap.rs:421`) re-implements `Conn::read_text_line` (`crates/rmut-core/src/net.rs:333`), including the CR stripping and its own `1 << 20` limit. One `read_raw_line() -> Vec<u8>` and a named `MAX_LINE` constant would serve both. (Fixed: `Conn::read_line_bytes` and `net::MAX_LINE`, which IMAP uses too.)
- **The same check spelled three ways.** `["to", "cc", "bcc"].contains(&x.to_lowercase().as_str())` appears three times in `crates/rmut-core/src/compose.rs` (`:323`, `:983`, `:1102`), next to an existing `ADDRESS_HEADERS` constant in `rfc2047.rs:228`. Each one also allocates a lowercase copy where `eq_ignore_ascii_case` would not. (Mostly fixed: `compose.rs` has `RECIPIENT_HEADERS`; one inline copy is left in `crates/rmut-session/src/postponed.rs:273`.)

## Concurrency and I/O

rmut has no async runtime. Slow work (IMAP, opening a mailbox, a file chooser, an embedded Neovim) runs on plain `std::thread`s. Each thread talks to the UI through `std::sync::mpsc` channels, and the UI loop **polls** for results every frame. This is the simplest concurrency model Rust offers, and for one network connection it is enough.

### The IMAP worker: one thread, two channels

`crates/rmut-session/src/worker.rs:165` moves an open connection onto its own thread:

```rust
pub fn new(remote: Remote) -> Imap {
    let (jobs, inbox) = channel::<Job>();
    let (outbox, answers) = channel::<Result<Done>>();
    let progress = Arc::new(Mutex::new(None));
    let thread = std::thread::spawn({
        let progress = progress.clone();
        move || run(remote, inbox, outbox, progress)
    });
    Imap { jobs, answers, thread: Some(thread), progress, /* .. */ }
}
```

Four things to learn here:

- **The clone-then-move block.** `spawn({ let progress = progress.clone(); move || .. })` clones the `Arc` inside a block expression, so the closure captures the clone and the original stays with `Imap`. This is the standard way to share one `Arc` with a thread without renaming variables.
- **`Send` is checked for you.** `spawn` requires the closure, and everything it captures, to be `Send + 'static`. `Remote` owns its socket, so it can move to the thread. If it held an `Rc`, this would not compile.
- **The worker loop ends on its own.** `run` loops with `while let Ok(job) = jobs.recv()`. `recv` returns `Err` once every `Sender` is gone, so dropping the sender shuts the thread down. No stop flag is needed.
- **A shared progress slot.** `Arc<Mutex<Option<String>>>` is written by the thread and emptied by the UI with `take()`. It holds only the latest line, so nothing queues up.

Shutdown is a small lesson in `Drop` (`worker.rs:277`):

```rust
impl Drop for Imap {
    fn drop(&mut self) {
        let (jobs, _) = channel();
        let _ = std::mem::replace(&mut self.jobs, jobs);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
```

`drop` only gets `&mut self`, so you cannot move `self.jobs` out to drop it. `mem::replace` swaps in a dead sender instead, which closes the channel. Storing the handle as `Option<JoinHandle>` lets `take()` move it out so it can be joined.

### Polling from the UI loop, one job in flight

The front end calls `session.poll_network()` every frame (`crates/rmut/src/app.rs:763`). It drains the answer channel with `try_recv`, which never blocks, and treats `Disconnected` as "the connection is gone". So a panic on the worker thread becomes an error line, not a crash.

The session allows one conversation on the connection at a time: `pending: Option<Pending>` is the job in flight, and `deferred: VecDeque<Deferred>` holds what is waiting (`crates/rmut-session/src/lib.rs:1494`):

```rust
while self.pending.is_none()
    && let Some(next) = self.deferred.pop_front()
{
    match next {
        Deferred::Again(again) => self.run_again(again),
        Deferred::Job(job, then) => { self.start(job, then); }
    }
}
```

That loop condition is an edition-2024 **let chain**: a boolean and a pattern match in one `while`. It also explains why the unbounded `mpsc` channels are safe. The `pending` slot already caps the work in flight at one job.

### Continuations: as data, or as closures

When a job finishes, the session needs to know what to do next. rmut stores that in two ways (`lib.rs:363` and `lib.rs:412`):

```rust
type Then = Box<dyn FnOnce(&mut Session, Result<Done>) + Send>;

enum Again { View, Copy { input: String, delete: bool, tagged: bool, form: CopyForm }, /* .. */ }
```

- **`Again` is a continuation stored as data** (a *defunctionalised* continuation). Once the missing message bodies arrive, `run_again` simply replays the original call. Data can be inspected, logged and matched on.
- **`Then` is a boxed `FnOnce`** for one-off follow-ups. The key detail is that it *receives* `&mut Session` as an argument instead of capturing it. A closure that captured `&mut self` would hold the borrow for as long as it was stored, which the borrow checker forbids. Passing the session in at call time sidesteps that completely. Remember this pattern whenever you are tempted by `Rc<RefCell<Self>>`.

### The window: threads plus `request_repaint`

egui only redraws when something happens, so a background thread must wake it. `Boot::open` (`crates/rmut-egui/src/boot.rs:86`) opens the mailbox on a thread. Each progress line, and the final result, is sent on a channel followed by `ctx.request_repaint()`, and the next frame drains it with `try_recv`. `Boot` itself is a state machine enum: `Opening`, `Ready(Box<Gui>)` and `Failed`.

Two other pieces are worth reading:

- **Embedded Neovim** (`crates/rmut-egui/src/nvim.rs:99`) spawns `nvim --embed` with piped stdio. A reader thread decodes msgpack-RPC with `rmpv` and sends `Value::Nil` as an end-of-stream marker. `Drop` kills and reaps the child process, so no zombie is left behind.
- **The portal file chooser** (`crates/rmut-egui/src/chooser.rs:90`) uses zbus's *blocking* API on a thread. It subscribes to the reply signal on the request path it can predict *before* sending the call, so a fast answer cannot be missed. That is a race fixed by ordering, not by locks.

### Where it falls short

- **`Imap::drop` joins without cutting the socket.** If a job is still running when you switch mailboxes, the UI thread blocks until the network times out. The cancel switch exists (`cutoff.cut()`, used by Ctrl+G), so `drop` should call it before `join`. (Done in R108: switching away from a slow fetch cuts the socket, then joins.)
- **Detached threads with no way to stop them.** `open_in_background` (`lib.rs:1047`), the triage command (`triage.rs:291`) and `Boot::open` drop their `JoinHandle`. A hung `triage_command` stays "still running" for the rest of the session. Keep the handle, and check `is_finished()` or set a cancel flag. (Done in R114 another way: Ctrl+G kills a hung triage command's whole process group, and cuts a background open's socket through its `Cutoff`, so neither thread is left waiting.)
- **Blocking calls still on the UI thread.** `imap.blocking(..)` is still used at `lib.rs:2004`, `2922`, `3273` and `4009`. `worker.rs:241` itself calls the move to background jobs "a migration in progress". In the window, `terminal_program` runs up to nine `sh -c 'command -v ..'` probes every time it is called (`crates/rmut-egui/src/app.rs:1306`), and the result should be cached. (Done: the probe is cached in R114; in R116 reply, list-action, urls, copy-body, resend, edit, the folder commands and `$trash` fetch on the worker and carry on when the answer lands, and `blocking` is left to `rmut --export` and one fallback.)
- **A process-global lock held across a subprocess.** The password cache, `static CACHE: Mutex<Option<HashMap<..>>>` (`lib.rs:6007`), stays locked while `password_command` runs. Wrap it in `LazyLock<Mutex<HashMap<..>>>` and release the lock before calling out. (Open: now `account_password_saying`, `crates/rmut-session/src/lib.rs:1907`.)
- **A zombie per desktop notification.** `notify-send` is spawned and its `Child` dropped (`crates/rmut-egui/src/app.rs:3697`). In Rust, dropping a `Child` neither waits for nor kills the process, so each one lingers as a zombie until rmut exits. (Fixed in R108: the child is reaped on a thread.)
- **Hidden terminal I/O in the screen-less crate.** `notify` writes a BEL byte straight to stdout (`lib.rs:5926`), even under the egui window. That contradicts the crate's own promise that "everything here works without a screen". It should be a `Request::Bell` that the front end performs. (Fixed in R108: `NoticeSink::bell`; the terminal writes the BEL itself, `crates/rmut/src/app.rs`.)

## Two front ends over one session

The session decides, `rmut-front` translates, and the front ends only draw and do I/O. That split works: the terminal and the window share one keymap, one set of functions and one config. Where it slips, the two `App`s duplicate behaviour and have already drifted apart.

### The contract

A front end does five things with a `Session`:

1. It installs a `NoticeSink`, the trait object that receives every note and error.
2. It turns a key into a `Function` through the shared `Keymap` and calls `session.run_function(f, tagged, page)`.
3. It handles the `Outcome` that comes back:

```rust
pub enum Outcome { Done, Ask(Ask), Front(FrontOp) }
```

`Done` means the session handled it. `Ask` is a question to put on the prompt line, and the answer goes back via `session.answer(what, Answer::Line(..))`. `FrontOp` is the explicit list of things a library *cannot* do, because it owns no screen and no editor: `OpenSelected`, `Compose(kind)`, `PageMove(Top)`, `CopyBody` and so on.

4. Every frame it calls `poll_network()` and `tick_outbox()`.
5. It drains `take_request()` for work such as "run the editor" or "quit".

A small idiom makes the dispatch read like a table. `impl From<Option<Ask>> for Outcome` (`crates/rmut-session/src/function.rs:505`) lets a helper that may or may not ask a question become an outcome with `.into()`:

```rust
Save => return self.ask_copy(CopyOp::Save, tagged).into(),
```

### Why `rmut-front` has its own `KeyCode` and `Color`

`rmut-front/src/key.rs` defines a `KeyCode` "shaped like crossterm's", and `style.rs` defines its own `Color`. You might ask why it doesn't just use crossterm's. Because the window does not use crossterm, and a shared crate must not depend on either toolkit.

The adapters are free functions, such as `fn front_key(key: crossterm::event::KeyEvent) -> KeyEvent` (`crates/rmut/src/app.rs:3775`). They are not `From` impls, and this is the **orphan rule** in action. Inside the `rmut` crate, both `crossterm::KeyEvent` and `rmut_front::KeyEvent` are foreign types, so `impl From<crossterm::KeyEvent> for rmut_front::KeyEvent` would not compile there. You may only implement a trait if the trait or the type belongs to your crate.

`key.rs:28` also shows a **bitflag newtype** written by hand: `struct KeyModifiers(u8)`, with `pub const SHIFT`, `CONTROL` and `ALT`, a `contains()` method, and `BitOr`/`BitAnd` impls. It is twenty lines instead of a dependency on `bitflags`.

### Two flavours of immediate mode

Both toolkits are *immediate mode*: the state lives in your struct, and every frame redraws everything from it.

- **ratatui**: `ui::draw(frame, &mut App)` (`crates/rmut/src/ui.rs:36`) rebuilds the layout every frame. It takes `&mut App` rather than `&App` because layout facts flow back into state, for example `app.index_offset = recenter(..)` at `ui.rs:309`.
- **egui**: `Gui::frame_with` (`crates/rmut-egui/src/app.rs:3616`) polls the session, handles keys, calls `paint::draw`, then asks to be woken again with `ctx.request_repaint_after(..)`, sooner while the network is busy.

egui teaches one borrow-checker lesson well. While drawing the index rows, the code only *records* what was clicked, then changes state after the loop (`crates/rmut-egui/src/paint.rs:930`):

```rust
let response = ui.add(egui::Label::new(job).selectable(false)
        .sense(egui::Sense::click()));
if response.clicked() || response.secondary_clicked() {
    clicked = Some((vi, response.double_clicked()));
}
```

Drawing borrows `gui` immutably, and acting on a click needs `&mut gui`. Collecting a small value such as `Option<(usize, bool)>` during the loop and acting after it keeps the two borrows from overlapping.

A related trick appears at `paint.rs:437`: match on `&gui.mode` to choose a branch, call `&mut gui` helpers, *then* re-borrow the variant mutably with `let .. else`:

```rust
Mode::Help { .. } => {
    let wheel = wheel_rows(gui, ui, size, region);
    let Mode::Help { lines, scroll } = &mut gui.mode else { return; };
```

### The window's two looks

The window draws everything twice over, in a sense: a *classic* look that is the terminal in a window (mutt's text rows, the reversed cursor, the help, status and message lines), and a *modern* look of its own, the default since 2.30.0. `[gui] look` picks one. What is shown comes from the same places in both, the session's state and `rmut-front`'s tables; only the painting differs. The files:

- `look.rs`: `Look`, a plain `Copy` struct of colors and measures (canvas, raised and sunken surfaces, text and a weaker text, an accent, the unread, flagged and tagged colors, quote colors, a radius and a spacing scale). `Look::of` makes it from the config and the desktop's light or dark; the dark and light presets are constants, and a test holds every text role to WCAG AA contrast on them. It also makes egui's `Visuals` from it and installs the bundled fonts (Inter, JetBrains Mono, Phosphor's icons by code point, all subset), with egui's own behind them.
- `paint.rs` computes the frame's `Look` first and keeps it in a thread-local, `LOOK`, so the drawing functions below it read it without another parameter. Each screen then asks `look.modern` and takes one of two paths.
- `chrome.rs`: what surrounds the mail in the modern look. The help line becomes key-hint chips (parsed from the same help strings, `hints`), the status line a footer of chips, notes become toasts, the prompt a floating command bar, and the sidebar and the command palette live here.
- `rows.rs`: the index's rows as columns, from the envelope rather than from `$index_format` (only while that format is the default; one of your own keeps its text rows).
- `lists.rs`: every other list (attachments, postponed drafts, query answers, links, the folder and file browsers, the triage review) as rows of one shape: an `Item` with an icon, a title, a detail, a mark and a right-hand column, under a `heading`.
- A one-key question is a dialog (`chrome::question_dialog`) whose buttons come from data, not from the question's text: the session's `Ask::Key` carries the question in plain words beside mutt's label, and `KeyAsk::choices()` lists each answer's key, its words and whether Enter takes it, next to `answer_key`, which reads the same keys. A click queues the key, so the answer goes the way a typed one does.
- `compose_view.rs` and `prefs_view.rs`: the compose menu as a form and Preferences as a settings window. Both send keys rather than act: a click on the Subject row is `s`, as a menu item is its key (next section).

Two habits run through all of it. A painted widget names itself for assistive tech (`response.widget_info(..)` with the row's sender, subject and date, or a hint's key and label), and the window tests find widgets by those names, so the accessibility tree is also the test interface. And the modern rows are taller than a text line, so wherever the code counts a page in rows it counts them in the height being drawn (`rows::row_height`, `lists::row_height`).

### Menus are the keymap made clickable

In the window, a menu item does not call an action. It *queues the keys* bound to that action (`crates/rmut-egui/src/app.rs:836`):

```rust
pub fn click(&mut self, keys: &str) {
    if let Some(seq) = parse_sequence(keys) { self.pending_keys.extend(seq); }
}
```

The doc comment on `menu_bar` states the rule: "never a second list of what rmut can do". So a menu can never do something the keys can't, and every keyboard fix fixes the menu too.

### Terminal lifecycle without an RAII guard

The terminal front end has to leave the terminal usable even when it fails. It does this with three tools rather than a guard type:

- `ratatui::init()` (`crates/rmut/src/main.rs:273`) installs a **panic hook** that restores the terminal before the panic message prints.
- `main` holds on to the error: `let result = app.run(terminal);`, then `ratatui::restore()`, then `result`. The error is only reported after cleanup.
- After a hangup, `std::mem::forget(terminal)` (`app.rs:740`) deliberately *skips* a `Drop` that would panic writing to a dead tty. Use `forget` rarely, and comment it when you do.

Signals are handled with atomics only (`crates/rmut-front/src/signals.rs:12`). The handler swaps an `AtomicI32` and the main loop checks it. That is the right shape, because a signal handler may only touch async-signal-safe things.

### Where the two looks fall short

- **Two paths per screen.** Each list screen in `paint.rs` holds its classic row and its modern one side by side. They share the data and the click handling, not the painting, so a change to one look is easy to forget in the other; the window tests that matter run in both (`a_long_list_scrolls_to_its_cursor`, the triage review).
- **Row arithmetic.** The pager still counts its page, its selection and its scrollbar in equal rows of text. That is why the reading view has a header card but no large subject or initials: a taller first row would throw the count off. A reading view that is laid out rather than counted would lift it.
- **A thread-local look.** `LOOK` saves a parameter through every drawing function, at the price of a global that a function outside `draw` reads stale. Passing `&Look` down, as `chrome.rs` and `lists.rs` already take it, is the cleaner shape.
- **Checked headless.** kittest renders the frames and the tests query them, but the real window (Wayland and X11, the desktop switching light and dark while it runs, a drag by mouse, the fonts' first frame) is checked by hand.

### Where the two front ends drift

At 2.23.0 the terminal `App` and the window `Gui` were each about 4,000 lines. They shared types but not behaviour, and the copies had started to differ (all four items below are fixed):

- **A missing guard (a likely bug).** In the terminal, `d` in an attachment's text view is refused with "Not available in this menu." (`crates/rmut/src/app.rs:1683`). The window's `Delete` arm (`crates/rmut-egui/src/app.rs:3398`) has no such check, so it would act on the message underneath. No test covers it.
- **Scroll clamps differ.** Down is `.min(max_scroll.max(pager.scroll))` in the terminal (`app.rs:1957`) but `.min(max_scroll)` in egui (`:3301`). HalfDown is `(page / 2).max(1)` in one and `page / 2` in the other, so a one-row page never moves.
- **Copied blocks.** `view_compose_entry_with` is 114 lines in each crate with about six lines different. `file_tab_complete` and `compose_header_lines` are identical apart from import paths. The `$VISUAL`/`$EDITOR`/`vi` lookup is written four times. (Done in R111: each is a short wrapper over shared code, `compose::view_entry`, `compose::header_lines`, `files::tab` and `Mail::editor_command`.)
- **Uneven exhaustiveness.** The window's `run_pager_action` has `#[deny(clippy::wildcard_enum_match_arm)]`. The terminal's version ends both of its matches in `_ => {}` (`app.rs:1903`, `:2013`). So a new `PagerAction` fails the window's build but silently does nothing in the terminal: the opposite of what the lint is for. (Done in R109: both carry the lint.)

The fix follows the pattern the code already uses for the index. Move the message-state half of each pager action into `rmut-front` or the session, as something like `fn apply(session, action, in_part_view) -> PagerEffect`, and leave each front end only the drawing. `copy.rs` and `triage.rs` are already shared this way. Once the logic lives there, it can be unit-tested, which matters because the terminal crate has exactly one `#[test]`. (Done: `pager::apply` makes the moves and marks; after 2.27.1, `PagerAction::function()` hands the 27 actions the index also has to `run_function`, so each front end's pager keeps only its motion, search and layout.)

## Testing

rmut has 897 `#[test]` functions and 124 end-to-end scenarios (591 and 101 at 2.23.0), and it tests at every layer except one. The layering from section 1 pays off here: the more logic sits below the UI, the more of it plain unit tests can reach.

| Crate | `#[test]`s | Style |
| --- | --- | --- |
| `rmut-core` | 424 | Unit tests in each file, scripted fake IMAP and SMTP servers |
| `rmut-session` | 184 | A temp-maildir fixture with a recording notice sink |
| `rmut-egui` | 160 | A headless window driven by simulated input in `tests.rs` (49 `egui_kittest` harnesses, and frames run through a bare `egui::Context`); plain unit tests in the other files |
| `rmut-front` | 127 | Unit tests over a shared temp-maildir session (`testing.rs`) |
| `rmut` (terminal) | 2 | The argument parser and `--learn-addresses`; the rest by the Python e2e suite |

### Make time and places injectable

Code that reads the clock or a fixed path is hard to test. rmut's fix needs no mocking library. Each such function gets a twin that takes the outside world as an argument:

- `pattern::parse_at(input, now)` (`crates/rmut-core/src/pattern.rs:386`), so `~d <3d` ("newer than three days") can be tested at a fixed instant.
- `hdrcache::load_envelopes_at(dir, cache_file)` (`crates/rmut-core/src/hdrcache.rs:136`).
- `Mbox::open_at(path, cache)` (`crates/rmut-core/src/mbox.rs:228`).

The public function calls the `_at` version with the real clock or path, and the tests call it with their own. The same idea serves the network. `crates/rmut-core/src/testserver.rs`, compiled only under `#[cfg(test)]`, is a scripted fake server built with `Expect::new(..)`, `Expect::fail(..)` and `Expect::drop_conn()`. The real IMAP and SMTP clients talk to it over a real socket.

### A fixture that owns its temp directory

Session tests build a real maildir in a temporary directory (`crates/rmut-session/src/tests.rs:23`):

```rust
struct Fixture {
    /// Kept for its Drop: the mailbox lives as long as the fixture.
    _dir: tempfile::TempDir,
    session: Session,
    log: Log,
}
```

The `_dir` field is never read, but it must exist. `TempDir` deletes the directory in its `Drop`, so if the fixture didn't hold it, the mailbox would vanish while the test was still using it. A leading underscore tells the compiler, and the reader, that a field is kept for its lifetime alone. Note that `_dir` is a named binding that lives to the end of scope, while a bare `_` pattern drops the value immediately.

The fixture also installs a recording `Log` as the notice sink, so tests assert on what the user would have seen: `f.log.said("..")`. And tests run actions by name, `run("delete")`, through `Function::from_name`, the same path a key binding takes.

One helper is a lesson in flaky tests. New-mail detection compares directory modification times, and a file written in the same clock tick as the fixture is invisible to it. `touch_dirs` pushes the mtimes of `new/` and `cur/` one second forward "as time would" (`tests.rs:163`). The alternative, `sleep(1s)`, would make every such test a second slower.

### Driving a GUI without a screen

`egui_kittest` runs the real `Gui` headless and lets a test feed it input events. This test (`crates/rmut-egui/src/tests.rs:1945`) right-clicks the message text, picks a menu item by its label, presses Ctrl+C and checks what reached the clipboard:

```rust
let mut harness = egui_kittest::Harness::new_ui_state(|ui, gui: &mut Gui| gui.frame(ui), gui);
let at = Pos2::new(300.0, 200.0);
for pressed in [true, false] {
    harness.event(Event::PointerMoved(at));
    harness.event(Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Default::default() });
    harness.step();
}
harness.get_by_label("Select page").click();
harness.run();
harness.event(Event::Copy);
harness.step();
// then read harness.output().platform_output.commands for OutputCommand::CopyText
```

`get_by_label` searches the accessibility tree, so the test finds widgets the way a screen reader would, not by pixel position. Another test checks `accesskit_node().is_disabled()` on a greyed-out menu item. `step()` runs one frame and `run()` runs until the UI settles. A spinner never settles, so `Boot` tests use `run_steps(2)` instead.

### End-to-end through a real terminal

`tests/e2e/run.py` (about 7,000 lines of Python, split since R151 into `harness/`, the driver and fake servers, and `scenarios/`, a module per part of rmut, whose `scenario_*` functions are found rather than listed) starts the real binary under a pseudo-terminal with `pty.fork()`, at 30 × 160, with `RMUT_CONFIG` and the XDG directories pointed at a temp dir. It types keys, strips ANSI codes from the output and asserts on the screen text and on the maildir files on disk. In-process `FakeImap` and `FakeSmtp` servers stand in for the network.

One trick is worth knowing if you ever test a TUI. ratatui redraws only the cells that changed, so the raw output never contains the full screen. The harness forces a full repaint by resizing the pty from 160 to 159 columns and back (`_force_redraw`, in `harness/terminal.py`).

All fixtures use generic data (`jane@example.com`, `sam@example.com`). That is a project rule, because a mail client's test data is an easy place for real addresses to leak into a public repo.

### Where it falls short

- **Fixed in R111. The terminal crate had two unit tests,** and `crates/rmut/src/app.rs:3885` holds an empty `mod tests {}`. Its logic is checked only end to end, which is slow and tells you *that* something broke, not *where*. `parse_args` takes `impl Iterator<Item = String>`, which was clearly designed to be fed a test vector, yet no test does so. (Now `the_command_line_parses_as_mutt_reads_it` in `crates/rmut/src/main.rs` feeds it a table of argument vectors, and the empty `mod tests {}` is gone; the rest of the terminal is still checked end to end.)
- **Fixed: environment variables changed in parallel tests.** The chooser test now hands the private bus's address to zbus, and `remote.rs` no longer sets the environment. What was wrong: `crates/rmut-egui/src/chooser.rs:201` calls `unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", ..) }`. Cargo runs tests on several threads, and other tests read the environment at the same time, which is a data race in glibc. That is exactly why edition 2024 made `set_var` `unsafe`. Pass the address to the zbus builder instead. `crates/rmut-core/src/remote.rs:944` has the same pattern behind a lock that covers only some readers.
- **Fixed: no cleanup on failure.** `chooser.rs`'s `Daemon` guard kills and reaps the daemon. What was wrong: If an assertion fails in the chooser test, the `dbus-daemon` it started keeps running. Wrap the child in a guard struct whose `Drop` kills it, the same way `TempDir` cleans up.
- **Fixed: a behaviour drift with no test.** `rmut_front::pager::apply` makes the message actions for both front ends, and its test refuses each one in a part view. What was wrong: The window's missing attachment-view check from section 7 would have been caught by one test per front end for "`d` in a part view is refused". Shared behaviour moved into `rmut-front` needs that test only once.

## Tooling and project hygiene

One command, `just check`, runs the tests, clippy with `-D warnings`, a `cargo fmt --check`, rustdoc with `-D warnings` and the end-to-end suite. CI runs the same recipe on every push, after `cargo fetch --locked` (so `Cargo.lock` must match `Cargo.toml`), on a pinned toolchain so that a new clippy arrives with a deliberate bump; a second job checks the workspace on its `rust-version`. Default clippy is clean across the workspace. That single gate is the most copyable habit in the repo: what CI checks is exactly what you can check locally.

### Workspace inheritance

The root `Cargo.toml` is a *virtual manifest*: it has a `[workspace]` but no `[package]` of its own. Shared facts live there once:

```toml
[workspace.package]
version = "2.23.0"
edition = "2024"

[workspace.dependencies]
rmut-core = { path = "crates/rmut-core", version = "2.23.0" }
# ratatui's own crossterm, with the poll(2) event source: the default
# mio one is edge-triggered and, when a resize and a key arrive in the
# same wakeup, returns the resize and leaves the key unread until the
# next one is typed.
crossterm = { version = "0.28.1", features = ["use-dev-tty"] }
```

Two idioms are worth stealing:

- **A path plus a version on internal crates.** The path is used during development, and the version is what crates.io records when you publish. Without the version, `cargo publish` refuses the crate.
- **A comment on every non-obvious dependency choice.** The crossterm comment records a bug that was hard to find, so that no one "simplifies" the feature flag away later.

### Lints: default, surgical, and what pedantic says

rmut keeps default clippy at zero warnings and adds one *restriction* lint on purpose. The lint is `#[deny(clippy::wildcard_enum_match_arm)]`, placed on the three functions that dispatch UI operations (`crates/rmut/src/app.rs:1533`, `crates/rmut-egui/src/app.rs:2643` and `:3281`). Section 3 explains why. There are only five `#[allow]`s in the whole workspace.

Running `cargo clippy -- -W clippy::pedantic` gives 1,489 warnings from 56 lints. Pedantic is opinionated, so do not chase it to zero. But the top lints are a map of where the code departs from common idiom:

| Pedantic lint | Count | What it teaches |
| --- | --- | --- |
| `doc_markdown` | 403 | Identifiers in doc comments should be in backticks, so rustdoc links and formats them. |
| `must_use_candidate` | 217 | Pure functions whose result you could forget to use deserve `#[must_use]`. rmut has none. |
| `format_push_string` | 179 | `s += &format!(..)` allocates a temporary `String`. Write into the existing one with `write!(s, ..)` (`use std::fmt::Write`). |
| `missing_errors_doc` | 136 | A public fn returning `Result` should have a `# Errors` section saying when it fails. |
| `match_bool` | 56 | The house style `match x { true => .., false => .. }`. See section 3. |
| `cast_*` (five lints) | \~107 | `as` silently truncates or wraps. Prefer `u16::try_from(n)` or `n.min(u16::MAX as usize) as u16`, and say why. |
| `too_many_lines` | 33 | Functions over 100 lines. See section 10. |

**Fixed since:** the root `Cargo.toml` now has a `[workspace.lints]` table, `rust-version = "1.95"` and `resolver = "3"`, and the `deny` sits on four dispatch functions. R160 added `unwrap_used` to the table and a `clippy.toml` with `allow-unwrap-in-tests = true`. What the guide said at 2.23.0: there was no `[workspace.lints]` table, no `clippy.toml` and no `rust-version`. The surgical `deny`s are good, but a workspace table would make the policy visible in one place:

```toml
[workspace.lints.clippy]
format_push_string = "warn"
cast_possible_truncation = "warn"

# each crate's Cargo.toml
[lints]
workspace = true
```

One more detail: the workspace sets `resolver = "2"`. A virtual manifest does not infer its resolver from the edition, so an edition-2024 workspace should say `resolver = "3"`, which makes dependency resolution respect `rust-version`.

### Dependencies chosen to stay light

The terminal build pulls in 98 crates in total, and the window build pulls in 219, almost all of them from eframe's windowing stack. The choices behind that are deliberate:

- `regex-lite` instead of `regex`, because rmut's search patterns do not need Unicode classes or top speed.
- `rustls` with `default-features = false` and only `ring`, instead of OpenSSL.
- zbus with `blocking-api`, and **no async runtime anywhere**. Background work uses plain threads and channels (section 6).

One cheap fix: `webpki-roots = "0.26"` is now a shim that re-exports 1.0, so bumping the pin to 1.x drops a duplicate crate from `Cargo.lock`.

### Release

A `v*` tag triggers `.github/workflows/release.yml`, which builds both binaries with `--locked` and attaches a tarball to a GitHub release. `just publish` publishes the five crates to crates.io in dependency order. `docs/PLAN.md` records why you publish from a clean checkout of the tag: 2.0.1 went out from a checkout 14 commits behind and had to be superseded by 2.0.2 the same day. Both halves are now enforced: the release workflow stops when the tag is not the version in `Cargo.toml`, and `just publish` refuses a checkout with changes or a `HEAD` that is not that tag.

## Shortcomings and code smells

rmut is careful at its edges and well commented, but its debt is **size by accretion**. A few files and structs grew one feature at a time until they hold too much, and the two front ends copy behaviour instead of sharing it. The defects below were real (each was checked against the code at 2.23.0); every one of them has since been fixed, and the last column says how.

### Defects to fix first

| Defect | Where | Effect | Fix (all done) |
| --- | --- | --- | --- |
| Byte slice of a network string | `crates/rmut-core/src/smtp.rs:178` | A reply with a multi-byte character in its first 3 bytes panics the sending thread | `line.get(..3)` |
| Unchecked multiply | `crates/rmut-core/src/pattern.rs:693` | `~z 20000000000G` panics in debug and wraps in release | `checked_mul` |
| Missing attachment-view check | `crates/rmut-egui/src/app.rs:3398` | In the window, `d` (and probably flag and undelete) in a part view acts on the message underneath; the terminal refuses | Share the pager action logic (section 7) |
| Incomplete TOML escaping | `crates/rmut-core/src/muttrc.rs:2535` | A muttrc value with a control character produces an invalid `config.toml` | Let the `toml` crate quote it |
| Random keymap order | `crates/rmut-front/src/keymap.rs:615` | Two actions remapped to one key: which one wins depends on `HashMap`'s per-process random seed | Iterate in sorted order, and warn on conflicts |
| A zombie per notification | `crates/rmut-egui/src/app.rs:3697` | Every desktop notification leaves a zombie `notify-send` until exit | Reap the child on a thread, or keep it in `viewers` |
| `set_var` in parallel tests | `crates/rmut-egui/src/chooser.rs:201` | A data race with tests that read the environment | Pass the bus address to zbus directly |
| Error type decided by text | `crates/rmut-core/src/net.rs:136` | Rewording one `bail!` breaks reconnects | Return an `io::Error` of kind `UnexpectedEof` |

### Files and functions that grew too big

| Item | Size | What is in it |
| --- | --- | --- |
| `crates/rmut-session/src/lib.rs` | 6,444 lines (2,255 now, split into `network.rs`, `sync.rs`, `outbox.rs` and more) | Types, open and switch, network plumbing, undo, threads, sync, folders, copy, outbox, postponed drafts, send and attachments, free helpers, with no section markers |
| `crates/rmut-egui/src/app.rs` | 4,034 lines (1,464 now, split under `app/`) | One `impl Gui` for keys, prompts, compose, the pager, the file browser, preferences and zoom |
| `crates/rmut-core/src/muttrc.rs` | 3,940 lines (3,269 now) | The muttrc importer: one `State` struct with about 150 fields |
| `crates/rmut/src/app.rs` | 3,886 lines (1,197 now, split under `app/`) | One `impl App`, plus an empty `mod tests {}` |
| `State::set`, `muttrc.rs:691` | 743 lines (437 now: the two-way flags are the `FLAGS` table) | One `match name` arm per mutt option |
| `paint::draw`, `crates/rmut-egui/src/paint.rs:137` | 700 lines (386 now) | The preferences dialog, About box, bars, sidebar and an inline renderer for 12 modes |
| `State::to_toml`, `muttrc.rs:1720` | 689 lines (fixed: the `Config` is serialized by `toml`) | TOML written by hand with `out += &format!(..)` |
| `answer`, `crates/rmut-session/src/ask.rs:842` | 455 lines (open: split by R112 into `answer_line`, 228, and `answer_key`, 279) | Every prompt's answer handler |
| `run_pager_action`, `crates/rmut/src/app.rs:1635` | 381 lines (209 now, in `app/pager.rs`) | The terminal pager's dispatch, ending in two wildcard arms |

The median function in the workspace is 12 lines long, so these are outliers, not the norm. Splitting the files costs nothing in Rust: a type can have any number of `impl` blocks in any child module, and child modules see the parent's private fields. `rmut-session` already does this for `ask.rs`, `drafts.rs` and `function.rs`, so finishing the job (`network.rs`, `sync.rs`, `folders.rs`, `outbox.rs`, `attach.rs`) requires no API change. Long `match`-as-table functions such as `run_function` are defensible. `State::set` plus `to_toml` are not, as the next point shows.

### One fact, written in four places

**Mostly fixed:** the importer fills a `Config` that `toml` serializes, so steps 2 and 3 below are one, and the importer's `color`, `ignore` and the like now go through `command::apply`. What the guide said:

Adding one mutt option means touching:

1. a field on the importer's `State`,
2. an arm in `State::set`,
3. an emission in `to_toml`, including the condition that decides whether its TOML section is empty (forget it and the option is silently dropped),
4. the `slot()` table in `command.rs` if it can be changed at runtime,
5. the `Config` struct itself.

That is shotgun surgery. The idiomatic fix is to derive `Serialize` on `Config` with `#[serde(skip_serializing_if = "Option::is_none")]`, let the importer fill a `Config`, and call `toml::to_string`. That deletes `to_toml` entirely. The same disease, on a smaller scale: `name()`/`describe()`/`all()` on each action enum, `header_named` copied in `command.rs:600` and `muttrc.rs:659`, and the `$VISUAL`/`$EDITOR`/`vi` lookup written four times.

### Structs that know too much

**Open, by decision** (R118): `Session` has 58 fields at 2.52, 26 of them `pub`. Outside tests the front ends write two of those: `config` (binding a key in both, the window's preferences) and, through `rmut-front`'s pager and its shared delete and flag rules, `msgs`; the other 24 are only read. R118 split off `Drafting` and `Network` and kept the rest readable: an accessor at every read in five crates buys no behaviour.

`Session` has 69 fields, 32 of them `pub`, and `rmut-session` exports 221 `pub fn`s. `Gui` has 45 fields. Public fields mean that every front end and every test can reach in and change anything, so the struct's invariants are only as strong as its least careful caller. Group related fields into sub-structs (`DraftState`, `ThreadIndex`, `Backend`) with methods, and expose read-only accessors. Section 3 lists the specific `Option`/`bool` groups that should be enums.

### Hidden global state

- **Open, halved:** `Net::default()` now takes its defaults from `net.rs`'s constants, so the copies cannot drift; the atomics stay. `crates/rmut-core/src/net.rs:18` keeps the connect and I/O timeouts in process-wide atomics. It repeats the defaults that `Net::default()` also sets (`config.rs:635`), so the two copies can drift. The comment explains why (threads carry an account, not a config), which makes it a conscious trade-off, but an `Arc<NetSettings>` passed to each connection would remove it.
- **Fixed (removed):** the terminal's `TUI_ACTIVE` and `PROGRESS_DIRTY` statics (`crates/rmut/src/app.rs:3841`) let a progress callback write to the screen behind ratatui's back. The callback is already a boxed closure, so it could capture an `Arc<AtomicBool>` instead.
- **Open, renamed:** the window's `thread_local! CANVAS` (`crates/rmut-egui/src/paint.rs:52`) is set at the start of every frame and read deep inside the style helpers. That is an implicit parameter. Pass a small paint context instead. (Since the window's modernization, R120 to R123, the thread-local is `LOOK`, the frame's whole `Look`, in `crates/rmut-egui/src/paint.rs`; the same shape, see "Where the two looks fall short".)
- **Fixed:** the TLS root store was rebuilt from the OS on every connection (`net.rs:225`). Cache an `Arc<ClientConfig>` in a `OnceLock`.

### `unsafe` without a `SAFETY:` comment

**Fixed:** six `unsafe` blocks are left and each carries a `// SAFETY:` comment; `isatty` and `flock` went to `IsTerminal` and `File::try_lock`. At 2.23.0 there were 11 `unsafe` blocks, and 2 carried the conventional `// SAFETY:` comment (`crates/rmut/src/main.rs:221` is a good model). Several need no `unsafe` at all on today's toolchain (1.99):

- `libc::isatty` (`main.rs:267`, `:338`, `:453`) → `std::io::IsTerminal`, stable since 1.70.
- `libc::flock` (`crates/rmut-core/src/mbox.rs:94`, `:248`) → `File::lock` / `File::try_lock`, stable since 1.89.

The signal handlers in `crates/rmut-front/src/signals.rs` genuinely need `unsafe`, but they explain themselves in prose rather than with the convention, and the return value of `sigaction` is ignored.

### Comments that drifted from the code

The comments are one of rmut's strengths, which makes the stale ones more misleading. **Fixed:** the three below, and a sweep in R118 that moved 33 more doc blocks back onto their items. What the guide found:

- `crates/rmut-egui/src/app.rs:3756`: the doc comment of `zoom_path` ("Where the window remembers its zoom") sits on top of `is_abort`.
- `crates/rmut-session/src/lib.rs:305`: a stray line ("and calls \[`Session::poll_network`\] until the answer lands.") heads the doc comment of `DeleteRules`.
- `crates/rmut-core/src/remote.rs:720` mentions "the socket's 60 s read timeout". The timeout is now configurable, and its default is 30 s.

Rustdoc can't catch a comment attached to the wrong item. A reviewer reading the diff with context can.

### What *not* to count as debt

To be fair, some things look like smells and are deliberate:

- **Hand-written parsers** (IMAP, RFC 2047, patterns, HTML to text, CLI flags). They keep the dependency count low and match mutt's behaviour exactly, and they are heavily tested.
- **Threads instead of async.** For one connection, threads and channels are simpler to read and debug.
- **`Result<_, String>` in user-facing parsers.** The string *is* the product: it goes straight to the status line.
- **Panicking on a poisoned lock.** It is the standard choice. Since R160 rmut spells it `.lock().expect("..")` with the invariant (no thread panics while holding it), or takes the value anyway with `unwrap_or_else(|e| e.into_inner())` where a half-written value is still good, as the message line does.

## Reading path and exercises

Read from the bottom of the crate stack up, small files first. Then do the exercises in order. Each one fixes a real problem from this guide, and the early ones take an evening.

### A reading path

1. `crates/rmut-front/src/key.rs` (short). A newtype, hand-written operator traits and a tiny state machine.
2. `crates/rmut-core/src/net.rs`. An enum over two stream types, error context that keeps its cause, and cancellation through a shared socket.
3. `crates/rmut-core/src/pattern.rs`, from `:316`. A lexer and a recursive-descent parser over `Peekable`.
4. `crates/rmut-session/src/function.rs`, from `:493`. `Function`, `Outcome` and `FrontOp`: the contract every front end is built on.
5. `crates/rmut-session/src/worker.rs`. A worker thread, two channels and a `Drop` that shuts it all down.
6. `crates/rmut-front/src/pager.rs`. Wrapping by display columns, and the `RefCell` row cache.
7. `crates/rmut-egui/src/boot.rs`. Background work, an enum state machine and `request_repaint`.
8. `crates/rmut-session/src/tests.rs` and `crates/rmut-egui/src/tests.rs`, to see how all of the above is pinned down.

Keep `cargo doc --workspace --no-deps --open` open while you read. The module docs (`//!`) explain *why* each file exists, and 59 of the 65 files have one.

### Exercises

Every exercise below has since been done in rmut itself (ticked), so each is also a worked answer: do it against tag `v2.23.0`, then compare with today's code.

Run `just check` after each one. If it passes, your change kept everything else working.

**Warm-up: small, local fixes**

- [x] Make `smtp::expect` safe on any input: replace `line[..3]` with `line.get(..3)`. Then add a test that feeds the fake server a reply starting with `"2€0"` and asserts that you get an error, not a panic.
- [x] Make `~z` sizes overflow-safe with `checked_mul`, and add a test for `~z 20000000000G`.
- [x] Replace the three `libc::isatty` calls in `crates/rmut/src/main.rs` with `std::io::IsTerminal`, and remove their `unsafe` blocks.
- [x] Replace `Vec::remove(0)` in `take_request` with a `VecDeque`. Look at every place that pushes to it, and convince yourself the order is unchanged.
- [x] Change `apply_sort` to use `sort_by_cached_key` for the case-insensitive keys, then measure it on a folder of 50,000 messages.

**Types: make illegal states unrepresentable**

- [x] Introduce `enum Quad { Yes, No, AskYes, AskNo }` with `#[derive(Deserialize)]` in `rmut-core`'s config. Replace the eight string comparisons in `rmut-session` with a `match`, and note which call sites used to disagree about unknown values.
- [x] Turn `Sig::Good(String)` into `Sig::Good { uid: String, caveat: Option<KeyState> }` and follow the compiler errors to every caller.
- [x] Replace the window's `editing` and `nvim` fields with a single `Option<(Editor, PendingEdit)>`, where `enum Editor { Terminal(Child), Nvim(Embedded) }`.

**Structure: share instead of copy**

- [x] Write a kittest that presses `d` in an attachment's text view and expects "Not available in this menu.". It should fail today. Then move the message-changing half of `Delete`, `Undelete`, `Flag` and `ToggleNew` into `rmut-front`, so both front ends call one function and the test passes.
- [x] Add `#[deny(clippy::wildcard_enum_match_arm)]` to the terminal's `run_pager_action` and make it compile. You will have to decide what each scrolling action does instead of using `_ => {}`.
- [x] Move `rmut-session/src/lib.rs`'s sync code into `sync.rs` as a second `impl Session` block. Note how little has to change, and why child modules may touch private fields.

**Bigger: remove a whole class of bugs**

- [x] Write a `macro_rules!` that takes one list of `(Variant, "name", "description")` and generates `PagerAction` with its `name()`, `describe()` and `all()`. Check that `cargo expand` output matches the hand-written code.
- [x] Derive `Serialize` on `Config` and replace `muttrc::State::to_toml` with `toml::to_string`. Use the existing muttrc import tests as your safety net, and compare the output before and after on `tests/e2e/muttrc-parity.rc`.
- [x] Give `rmut-core` a typed network error, `enum NetError { Timeout, Closed, Io(io::Error), .. }`, with `std::error::Error` implemented by `thiserror`. Then delete `is_connection_error`'s string search.

When you can do the last three comfortably, you know Rust well enough to work on any codebase of this size.
