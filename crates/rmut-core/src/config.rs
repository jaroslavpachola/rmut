//! TOML configuration from $RMUT_CONFIG or ~/.config/rmut/config.toml.
//!
//! ```toml
//! [identity]
//! name = "Jane Doe"
//! email = "jane@example.com"
//! reverse_name = false  # reply From = the address the mail came to
//!
//! [[identities]]        # conditional identity (folder-/send-hook)
//! folder = "*work*"     # glob on the open mailbox, and/or:
//! recipient = "*@work.example.com"   # glob on a draft recipient
//! name = "Jane Work"
//! email = "jane@work.example.com"
//!
//! [mail]
//! alternates = ["jane@old\\.example\\.com"]  # my other addresses
//! my_hdr = ["Organization: Acme"]        # on every draft
//! mailboxes = ["~/Maildir", "~/Maildir/.Sent"]
//! sent = "~/Maildir/.Sent"
//! postponed = "~/Maildir/.Drafts"
//! sendmail = "/usr/sbin/sendmail"
//! editor = "vim"
//! poll_seconds = 5
//! print = "lpr"
//! triage_command = "claude -p"   # Alt+i: digest + proposed marks
//! rules_file = "~/.config/rmut/rules.toml"   # the saved rules
//!
//! [index]
//! format = "%4C %Z %-6d %-15.15L (%?l?%4l&%4c?) %s"
//!
//! [ui]
//! theme = "default"   # or "mono"
//!
//! [colors]            # overrides: status_fg status_bg deleted flagged header
//! deleted = "red"
//!
//! [keys.index]        # action = key, e.g. sync = "w", delete = "ctrl+d"
//! [keys.pager]
//!
//! [[accounts]]        # remote account, opened as imap:name/FOLDER
//! name = "work"
//! user = "jane@example.com"
//! password_command = "pass show mail/work"   # or: password = "..."
//! imap_host = "imap.example.com"   # imap_port = 993, imap_tls = true
//! smtp_host = "smtp.example.com"   # smtp_port = 587, smtp_tls = true
//! sent_folder = "Sent"             # Fcc target via IMAP APPEND
//!
//! [[folder_hooks]]      # mutt's folder-hook, any `:` command line
//! folder = "*work*"
//! command = "set index_format=\"%4C %Z %-6d %-20.20F %s\""
//!
//! [[message_hooks]]     # applied while the message is selected
//! pattern = "~f boss@example.com"
//! command = "set pager_context=5"
//!
//! [[reply_hooks]]       # applied while a reply to it is built
//! pattern = "~t @work.example.com"
//! command = "set from=jane@work.example.com"
//!
//! [[fcc_hooks]]         # where the sent copy goes
//! pattern = "~t @work.example.com"
//! mailbox = "~/Maildir/.WorkSent"
//!
//! [[crypt_hooks]]       # encrypt to this key for this recipient
//! address = "boss@example.com"
//! key = "0xDEADBEEF"
//!
//! [pgp]
//! command = "gpg"              # runs via $PATH; passphrases come from
//! sign_key = "jane@example.com"  # the gpg agent, never from rmut
//! sign_by_default = false
//! encrypt_by_default = false
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, Serializer};

/// Serializing a config writes only what differs from the defaults:
/// every field says when it holds its default, and such a field is
/// left out, a section with nothing in it too. So
/// `toml::to_string(&config)` is the smallest file that loads back
/// as the same config, which is what the muttrc importer writes.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    #[serde(skip_serializing_if = "is_default")]
    pub identity: Identity,
    #[serde(skip_serializing_if = "is_default")]
    pub mail: Mail,
    #[serde(skip_serializing_if = "is_default")]
    pub index: Index,
    #[serde(skip_serializing_if = "is_default")]
    pub pager: Pager,
    #[serde(skip_serializing_if = "is_default")]
    pub ui: Ui,
    #[serde(skip_serializing_if = "is_default")]
    pub gui: Gui,
    #[serde(skip_serializing_if = "is_default")]
    pub net: Net,
    #[serde(skip_serializing_if = "is_default")]
    pub sidebar: Sidebar,
    #[serde(skip_serializing_if = "is_default")]
    pub colors: HashMap<String, String>,
    /// Pattern → color rules for index lines, evaluated in order.
    #[serde(skip_serializing_if = "is_default")]
    pub color_index: Vec<ColorRule>,
    /// Regex → color rules for pager body spans (mutt's `color body`),
    /// applied in order; `pattern` here is a plain regex, not a
    /// message pattern.
    #[serde(skip_serializing_if = "is_default")]
    pub color_body: Vec<ColorRule>,
    /// MIME type → shell command that renders the part (stdin → stdout),
    /// e.g. "text/html" = "w3m -dump -T text/html", mutt's auto_view.
    /// Applied to matching parts wherever they sit in the message,
    /// preferred in multipart/alternative, and used in the attachment
    /// viewer. An empty command means mutt's arrangement: the command
    /// comes from mailcap, from the first `copiousoutput` entry for
    /// the type; a type with no such entry simply does not autoview.
    #[serde(skip_serializing_if = "is_default")]
    pub filters: HashMap<String, String>,
    #[serde(skip_serializing_if = "is_default")]
    pub keys: Keys,
    /// Macros: a key that replays a sequence of keys, per menu:
    /// [macros.index] / [macros.pager], `key = "sequence"`. The
    /// sequence is literal characters plus `<enter>`/`<esc>`/
    /// `<ctrl+x>`/... names in angle brackets; it feeds the input
    /// queue, so it can drive prompts.
    #[serde(skip_serializing_if = "is_default")]
    pub macros: Keys,
    #[serde(skip_serializing_if = "is_default")]
    pub accounts: Vec<Account>,
    /// Conditional identities, applied in order over `identity` when
    /// their globs match: the minimal folder-hook / send-hook.
    #[serde(skip_serializing_if = "is_default")]
    pub identities: Vec<IdentityRule>,
    /// mutt's folder-hook with an arbitrary command: enter-command
    /// lines run when a matching mailbox is opened.
    #[serde(skip_serializing_if = "is_default")]
    pub folder_hooks: Vec<FolderHook>,
    /// mutt's message-hook: lines applied while a matching message is
    /// the selected one, and taken back off when it stops matching.
    #[serde(skip_serializing_if = "is_default")]
    pub message_hooks: Vec<MessageHook>,
    /// mutt's reply-hook: lines applied while a reply to a matching
    /// message is built.
    #[serde(skip_serializing_if = "is_default")]
    pub reply_hooks: Vec<MessageHook>,
    /// mutt's fcc-hook: where a matching outgoing message's copy goes.
    #[serde(skip_serializing_if = "is_default")]
    pub fcc_hooks: Vec<FccHook>,
    /// mutt's crypt-hook: the PGP key to encrypt to for a recipient.
    #[serde(skip_serializing_if = "is_default")]
    pub crypt_hooks: Vec<CryptHook>,
    #[serde(skip_serializing_if = "is_default")]
    pub pgp: Pgp,
    /// Where the caches go instead of `~/.cache/rmut`. Not a setting:
    /// it is never read from a config file, and only code sets it, so
    /// the tests keep their header caches in their own temporary
    /// directories. A config travels with every session the first one
    /// opens, and so does this.
    #[serde(skip)]
    pub cache_dir: Option<std::path::PathBuf>,
    /// Where what rmut keeps goes instead of `~/.local/share/rmut`
    /// (the address history): not a setting either, for the tests'
    /// temporary directories, as [`Config::cache_dir`] is.
    #[serde(skip)]
    pub data_dir: Option<std::path::PathBuf>,
}

/// One `[[folder_hooks]]` entry: mutt's folder-hook. Like mutt, a
/// folder-hook is not undone when you leave the mailbox, so a
/// catch-all entry (`folder = "*"`) is the way to put a setting back.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct FolderHook {
    /// Glob (`*`) on the opened mailbox: a path or an `imap:` spec.
    pub folder: String,
    /// One enter-command line, e.g. `set index_format="%s"`.
    pub command: String,
}

/// One `[[message_hooks]]` or `[[reply_hooks]]` entry: a message
/// pattern and the enter-command line it runs.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct MessageHook {
    pub pattern: String,
    pub command: String,
}

/// One `[[fcc_hooks]]` entry: the mailbox a matching outgoing
/// message's copy goes to (a local maildir path).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct FccHook {
    /// Message pattern matched against the draft being sent.
    pub pattern: String,
    pub mailbox: String,
}

/// One `[[crypt_hooks]]` entry: encrypt to `key` for any recipient
/// address matching `address` (a case-insensitive regex).
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct CryptHook {
    pub address: String,
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Identity {
    #[serde(skip_serializing_if = "is_default")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub email: Option<String>,
    /// mutt's reverse_name: a reply's From becomes whichever of your
    /// addresses the original was sent to.
    #[serde(skip_serializing_if = "is_default")]
    pub reverse_name: bool,
    /// mutt's $reverse_realname: the display name comes over with the
    /// address reverse_name found. True unless set otherwise, as in
    /// mutt; false keeps the configured name and takes the address
    /// alone.
    #[serde(skip_serializing_if = "is_default")]
    pub reverse_realname: Option<bool>,
}

/// One `[[identities]]` entry. With both globs set, both must match;
/// with neither, it always applies. Unset name/email keep the value
/// from the layer below.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct IdentityRule {
    /// Glob (`*`) on the open mailbox: a path or an `imap:` spec.
    #[serde(skip_serializing_if = "is_default")]
    pub folder: Option<String>,
    /// Glob (`*`) on any recipient address of the draft.
    #[serde(skip_serializing_if = "is_default")]
    pub recipient: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub email: Option<String>,
}

/// A mutt quadoption: do it, don't, or ask first with Enter taking
/// yes or no. Read from "yes", "no", "ask-yes" and "ask-no", in any
/// case and with spaces around, and from "ask", neomutt's spelling
/// of the asking kind, as "ask-yes". Anything else is refused: in the
/// config file when it loads, at `:set` when it is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "&'static str")]
pub enum Quad {
    Yes,
    No,
    AskYes,
    AskNo,
}

impl Quad {
    /// Whether it asks rather than deciding.
    pub fn asks(self) -> bool {
        matches!(self, Quad::AskYes | Quad::AskNo)
    }

    /// mutt's own spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Quad::Yes => "yes",
            Quad::No => "no",
            Quad::AskYes => "ask-yes",
            Quad::AskNo => "ask-no",
        }
    }
}

impl std::str::FromStr for Quad {
    type Err = String;

    fn from_str(text: &str) -> Result<Quad, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "yes" => Ok(Quad::Yes),
            "no" => Ok(Quad::No),
            "ask-yes" | "ask" => Ok(Quad::AskYes),
            "ask-no" => Ok(Quad::AskNo),
            _ => Err(format!("wants yes, no, ask-yes or ask-no, got {text:?}")),
        }
    }
}

impl TryFrom<String> for Quad {
    type Error = String;

    fn try_from(text: String) -> Result<Quad, String> {
        text.parse()
    }
}

impl From<Quad> for &'static str {
    fn from(quad: Quad) -> &'static str {
        quad.as_str()
    }
}

impl std::fmt::Display for Quad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Mail {
    /// mutt's $folder: where mailboxes live, so `=x` and `+x` name a
    /// mailbox under it, at a prompt or in a macro. An IMAP account
    /// spec works too ("imap:work"), making `=Archive` mean
    /// imap:work/Archive.
    #[serde(skip_serializing_if = "is_default")]
    pub folder: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub mailboxes: Vec<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub sent: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub postponed: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub sendmail: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub editor: Option<String>,
    /// mutt's $ispell: the spell checker the compose menu's `i` runs
    /// over the draft, as `ispell -x FILE`. "ispell" when unset.
    #[serde(skip_serializing_if = "is_default")]
    pub ispell: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub poll_seconds: Option<u64>,
    /// Shell command the printed message is piped to (default lpr).
    #[serde(skip_serializing_if = "is_default")]
    pub print: Option<String>,
    /// mutt's $pipe_decode: pipe the decoded message (brief headers,
    /// decoded body) rather than the raw one. Off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub pipe_decode: Option<bool>,
    /// mutt's $print_decode: print the decoded message. On by
    /// default, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub print_decode: Option<bool>,
    /// mutt's $pipe_split / $print_split: run the command once per
    /// tagged message instead of once over them all. Off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub pipe_split: Option<bool>,
    #[serde(skip_serializing_if = "is_default")]
    pub print_split: Option<bool>,
    /// mutt's $pipe_sep: what separates concatenated messages in one
    /// pipe run. Newline by default.
    #[serde(skip_serializing_if = "is_default")]
    pub pipe_sep: Option<String>,
    /// Default target offered by `s` (save message to a mailbox).
    #[serde(skip_serializing_if = "is_default")]
    pub save: Option<String>,
    /// "inline" (quoted text, the default) or "attach" (the original
    /// goes along as a message/rfc822 part, mutt's mime_forward).
    #[serde(skip_serializing_if = "is_default")]
    pub forward: Option<String>,
    /// mutt's $imap_list_subscribed: the folder browser lists only the
    /// subscribed IMAP folders (INBOX and the configured mailboxes
    /// always); `T` in the browser toggles. Off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub imap_list_subscribed: bool,
    /// mutt's $display_filter: a shell command the pager's body text
    /// goes through before it is shown (stdin to stdout); the header
    /// lines stay rmut's. A failing command shows the body unfiltered.
    #[serde(skip_serializing_if = "is_default")]
    pub display_filter: Option<String>,
    /// mutt's query_command: external address lookup for Tab
    /// completion at the To prompt (`%s` = the word, or appended),
    /// e.g. "khard email --parsable %s".
    #[serde(skip_serializing_if = "is_default")]
    pub query_command: Option<String>,
    /// rmut's triage (Alt+i): a shell command that reads a prompt and
    /// the visible messages on stdin and answers with a digest and
    /// proposed marks, e.g. "claude -p" or "llm". Unset, triage is off.
    #[serde(skip_serializing_if = "is_default")]
    pub triage_command: Option<String>,
    /// How many visible messages triage hands over, from the top
    /// (100 when unset).
    #[serde(skip_serializing_if = "is_default")]
    pub triage_limit: Option<u64>,
    /// mutt's $trash: purged messages move here (a maildir path, or
    /// `imap:account/folder` of the open account) instead of being
    /// erased; purging inside the trash itself deletes for real.
    #[serde(skip_serializing_if = "is_default")]
    pub trash: Option<String>,
    /// mutt's edit_headers (default false, like mutt): true puts the
    /// draft's header block (From/To/Cc/Subject, Attach: lines) into
    /// the editor buffer. Off, the prompts set To/Subject and
    /// attachments go through the compose menu's a.
    #[serde(skip_serializing_if = "is_default")]
    pub edit_headers: Option<bool>,
    /// notmuch(1) search (`X`): false disables the key; unset/true
    /// leaves it on (notmuch itself must be installed; keep the
    /// database fresh with `notmuch new` in a hook or cron).
    #[serde(skip_serializing_if = "is_default")]
    pub notmuch: Option<bool>,
    /// mutt's $fast_reply: replies skip the To and Subject prompts,
    /// forwards skip Subject (the ask-yes questions still run).
    #[serde(skip_serializing_if = "is_default")]
    pub fast_reply: bool,
    /// mutt's $quit: "ask-yes" (rmut's default; mutt's is "yes") and
    /// "ask-no" ask first, "yes" leaves at once, "no" refuses.
    #[serde(skip_serializing_if = "is_default")]
    pub quit: Option<Quad>,
    /// mutt's $postpone: leaving a draft. "ask-yes" (the default) and
    /// "ask-no" ask whether to postpone (else discard); "yes"
    /// postpones without asking, "no" discards without asking.
    #[serde(skip_serializing_if = "is_default")]
    pub postpone: Option<Quad>,
    /// mutt's $recall: composing when postponed drafts exist. "no"
    /// never offers to recall (always a new message); "yes" recalls
    /// the newest without asking; "ask-yes" / "ask-no" (the default
    /// is to ask) offer the new/recall choice.
    #[serde(skip_serializing_if = "is_default")]
    pub recall: Option<Quad>,
    /// mutt's $confirmappend: ask before adding messages to a mailbox
    /// that already exists. Off by default, where mutt asks: rmut has
    /// never asked, and a save is one keystroke either way.
    #[serde(skip_serializing_if = "is_default")]
    pub confirmappend: bool,
    /// mutt's $save_name: the default save target is the sender's
    /// local part under $folder, when such a mailbox exists.
    #[serde(skip_serializing_if = "is_default")]
    pub save_name: bool,
    /// mutt's $force_name: the same, whether or not it exists.
    #[serde(skip_serializing_if = "is_default")]
    pub force_name: bool,
    /// mutt's $mark_old: unread mail left behind in the mailbox ages
    /// to old (O in the index, out of the new count) when you leave.
    /// True unless set otherwise, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub mark_old: Option<bool>,
    /// mutt's $delete_untag: marking a tagged message for deletion
    /// (d, or a save) takes its tag off. True unless set otherwise,
    /// as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub delete_untag: Option<bool>,
    /// mutt's $flag_safe: a flagged message cannot be marked for
    /// deletion, by any of the ways of doing so. Off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub flag_safe: bool,
    /// mutt's $maildir_trash: a purge gives deleted messages the
    /// maildir T flag instead of unlinking them; they stay in the
    /// index marked D. Maildir only. Off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub maildir_trash: bool,
    /// mutt's $mail_check_recent: "new mail in X" only when X has
    /// grown since the last look. False announces any mailbox holding
    /// new mail, once, until it empties. True unless set otherwise.
    #[serde(skip_serializing_if = "is_default")]
    pub mail_check_recent: Option<bool>,
    /// mutt's $sort_alias: the order address completion offers alias
    /// expansions in: "address" (by the expansion, the default here),
    /// "alias" (by nick). "unsorted" reads as "alias": the alias file
    /// is a map. A "reverse-" prefix flips it.
    #[serde(skip_serializing_if = "is_default")]
    pub sort_alias: Option<String>,
    /// mutt's $shell: what a bare `!` (an empty shell command) runs
    /// interactively. $SHELL, then sh, when unset.
    #[serde(skip_serializing_if = "is_default")]
    pub shell: Option<String>,
    /// mutt's $tmpdir: where temporary files go (drafts on their way
    /// to the editor, parts on their way to a viewer). $TMPDIR, then
    /// /tmp, when unset.
    #[serde(skip_serializing_if = "is_default")]
    pub tmpdir: Option<String>,
    /// mutt's $check_new: look for mail delivered to the open maildir
    /// while it is open. False stops the rescan (IMAP is unaffected,
    /// as in mutt). True unless set otherwise.
    #[serde(skip_serializing_if = "is_default")]
    pub check_new: Option<bool>,
    /// mutt's $print: what `p` does. "ask-no" (the default) asks with
    /// Enter declining, "ask-yes" asks with Enter printing, "yes"
    /// prints without asking and "no" refuses to print at all.
    #[serde(skip_serializing_if = "is_default")]
    pub print_confirm: Option<Quad>,
    /// mutt's $alias_file: where aliases are read from and where
    /// create-alias appends. $RMUT_ALIASES, then
    /// ~/.config/rmut/aliases, when unset.
    #[serde(skip_serializing_if = "is_default")]
    pub alias_file: Option<String>,
    /// rmut's own: the file the saved rules are read from (see
    /// [`crate::rules`]). `rules.toml` beside the config file when
    /// unset.
    #[serde(skip_serializing_if = "is_default")]
    pub rules_file: Option<String>,
    /// rmut's own: keep a history of the addresses written to (To,
    /// Cc and Bcc of every message sent, never of mail received), for
    /// Tab at an address prompt to find them by any part of the name
    /// or address. In `addresses` in rmut's data directory. True
    /// unless set otherwise.
    #[serde(skip_serializing_if = "is_default")]
    pub address_history: Option<bool>,
    /// rmut's own: the third message sent to an address with no alias
    /// says so, with how to make one. False unless set.
    #[serde(skip_serializing_if = "is_default")]
    pub alias_nudge: Option<bool>,
    /// mutt's $attribution: the line a quoted reply opens with, over
    /// the message being replied to (%a address, %n name, %f the From
    /// header, %s subject, %i message-id, %d date, %{...} strftime).
    #[serde(skip_serializing_if = "is_default")]
    pub attribution: Option<String>,
    /// mutt's $indent_string: what each quoted line is prefixed with,
    /// `"> "` by default.
    #[serde(skip_serializing_if = "is_default")]
    pub indent_string: Option<String>,
    /// mutt's $forward_format: the subject a forward carries, the
    /// same format string over the message being forwarded.
    #[serde(skip_serializing_if = "is_default")]
    pub forward_format: Option<String>,
    /// mutt's $wrap_search: `n` wraps around the ends of the index.
    /// True by default, as in mutt; false stops at the last / first
    /// match instead.
    #[serde(skip_serializing_if = "is_default")]
    pub wrap_search: Option<bool>,
    /// mutt's $simple_search: the template a bare-word search expands
    /// to, `%s` the word. Default `~f %s | ~s %s` (from or subject),
    /// which is what a bare word already did; set it to add `~b %s`
    /// for the body, say. Only a single word with no `~` expands.
    #[serde(skip_serializing_if = "is_default")]
    pub simple_search: Option<String>,
    /// mutt's $reply_regexp: what a reply's subject may already start
    /// with ("Re:" with an optional `[n]`, by default). Replying takes
    /// it off and puts "Re: " on, so prefixes never pile up; a
    /// locale's own prefixes go in as `^(re|aw|sv):[ \t]*`.
    /// Case-insensitive unless the regex has an uppercase letter, as
    /// mutt compiles it.
    #[serde(skip_serializing_if = "is_default")]
    pub reply_regexp: Option<String>,
    /// mutt's $include: quote the original in a reply? "ask-yes" (the
    /// default) and "ask-no" ask, "yes" and "no" decide it.
    #[serde(skip_serializing_if = "is_default")]
    pub include: Option<Quad>,
    /// mutt's $forward_quote: the forwarded text inside the
    /// "----- Forwarded message" markers is quoted with
    /// $indent_string, the way a reply is.
    #[serde(skip_serializing_if = "is_default")]
    pub forward_quote: bool,
    /// mutt's $signature: a file whose contents end every new draft,
    /// or, when the name ends in `|`, a command whose output does.
    /// `~` is expanded. Unset (the default) appends nothing.
    #[serde(skip_serializing_if = "is_default")]
    pub signature: Option<String>,
    /// mutt's $sig_dashes: the signature is introduced by a line
    /// holding "-- ". True unless set otherwise, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub sig_dashes: Option<bool>,
    /// mutt's $sig_on_top: the signature goes above the quoted
    /// original rather than below it. Off by default, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub sig_on_top: Option<bool>,
    /// mutt's $hostname: the host in a generated Message-ID. The
    /// system hostname when unset.
    #[serde(skip_serializing_if = "is_default")]
    pub hostname: Option<String>,
    /// mutt's $user_agent: add a `User-Agent: rmut/VERSION` header to
    /// outgoing mail. Off by default, as neomutt has it.
    #[serde(skip_serializing_if = "is_default")]
    pub user_agent: Option<bool>,
    /// mutt's $abort_nosubject: a draft with an empty subject.
    /// "ask-yes" (the default) asks with Enter aborting, "ask-no"
    /// asks with Enter sending it on, "yes" aborts without asking,
    /// "no" never asks.
    #[serde(skip_serializing_if = "is_default")]
    pub abort_nosubject: Option<Quad>,
    /// mutt's $abort_unmodified: the first editor pass came back with
    /// the body untouched, so the draft is dropped. True unless set
    /// otherwise, as in mutt; only the first edit is checked.
    #[serde(skip_serializing_if = "is_default")]
    pub abort_unmodified: Option<bool>,
    /// mutt's $askcc / $askbcc: ask for those recipients when a draft
    /// is started, prefilled with what a group reply worked out.
    #[serde(skip_serializing_if = "is_default")]
    pub ask_cc: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub ask_bcc: bool,
    /// mutt's $autoedit (needs edit_headers): skip every initial
    /// prompt and question, straight into the editor; the compose
    /// menu follows as usual.
    #[serde(skip_serializing_if = "is_default")]
    pub autoedit: bool,
    /// mutt's $copy: false skips the sent copy (Fcc) entirely; an
    /// Fcc set in the compose menu still wins.
    #[serde(skip_serializing_if = "is_default")]
    pub copy: Option<bool>,
    /// mutt's `lists`: address patterns naming mailing lists you know
    /// of. They drive `~l`, the `L` list-reply target, and the
    /// Mail-Followup-To rmut sets on mail to a list.
    #[serde(skip_serializing_if = "is_default")]
    pub lists: Vec<String>,
    /// mutt's `subscribe`: lists you are on. Subscribed lists count as
    /// known lists too, and a reply to one leaves your own address out
    /// of Mail-Followup-To, so the list copy is the only one you get.
    #[serde(skip_serializing_if = "is_default")]
    pub subscribed: Vec<String>,
    /// mutt's `alternates`: regexes matching your other addresses
    /// (aliases, an old domain, a role address). They join the
    /// identity addresses everywhere rmut asks "is this me?": `~p`
    /// and `~P`, the `+`/`T`/`C`/`F` index marks, reverse_name, the
    /// group-reply dedup, and Mail-Followup-To.
    #[serde(skip_serializing_if = "is_default")]
    pub alternates: Vec<String>,
    /// mutt's `my_hdr`: header lines added to every draft, e.g.
    /// "Organization: Acme" or "Bcc: me@example.com". One naming a
    /// header rmut already wrote replaces it (so `From:` and
    /// `Reply-To:` win); To/Cc/Bcc gain the address instead.
    #[serde(skip_serializing_if = "is_default")]
    pub my_hdr: Vec<String>,
    /// mutt's $metoo: keep your own address among a group reply's
    /// recipients instead of dropping it.
    #[serde(skip_serializing_if = "is_default")]
    pub metoo: bool,
    /// mutt's $text_flowed: outgoing text/plain is declared
    /// `format=flowed` and space-stuffed (RFC 3676), so a reader can
    /// rewrap it. The paragraphs themselves come from your editor,
    /// which has to leave a trailing space on a line that continues.
    #[serde(skip_serializing_if = "is_default")]
    pub text_flowed: bool,
    /// Shell command run when new mail arrives (neomutt's
    /// new_mail_command): `%f` = the mailbox, `%n` = how many, e.g.
    /// "notify-send 'rmut: %n new in %f'". Fire-and-forget.
    #[serde(skip_serializing_if = "is_default")]
    pub new_mail_command: Option<String>,
    /// mutt's $delete (a quadoption): what `$` and quitting do with
    /// messages marked for deletion. "ask" (the default) asks, with
    /// Enter taking the yes; "yes" purges them without asking; "no"
    /// never purges, so the marks stay for a later change of mind.
    #[serde(skip_serializing_if = "is_default")]
    pub delete: Option<Quad>,
    /// neomutt's $abort_noattach: what to do when the body mentions
    /// an attachment and none is attached. "no" (the default) never
    /// checks, "ask" asks before sending, "yes" refuses the send.
    /// neomutt's ask-yes / ask-no both import as "ask".
    #[serde(skip_serializing_if = "is_default", serialize_with = "neomutt_quad")]
    pub abort_noattach: Option<Quad>,
    /// neomutt's $abort_noattach_regex: what counts as mentioning one.
    /// Case-insensitive; the default is
    /// `\b(attach|attached|attaching|attachment|attachments)\b`.
    #[serde(skip_serializing_if = "is_default")]
    pub attach_keyword: Option<String>,
    /// Seconds a sent message waits before it actually goes out, so
    /// `z` can take it back (rmut's own; mutt sends at once). 0 is
    /// off. A held message is sent when the timer runs out or when
    /// rmut exits; batch sends (-s and friends) never hold.
    #[serde(skip_serializing_if = "is_default")]
    pub undo_send: u64,
    /// mutt's $use_envelope_from: tell sendmail the envelope sender
    /// (`-f`), which is `envelope_from_address` when set and the
    /// message's From otherwise. Over SMTP the envelope sender is
    /// always given; this only decides whether it is the From.
    #[serde(skip_serializing_if = "is_default")]
    pub use_envelope_from: bool,
    /// mutt's $envelope_from_address: the envelope sender (bounces
    /// go there) when `use_envelope_from` is on.
    #[serde(skip_serializing_if = "is_default")]
    pub envelope_from_address: Option<String>,
    /// mutt's $dsn_notify: when delivery status notifications come
    /// back, e.g. "failure,delay" (or "never"). Passed to sendmail as
    /// `-N`, and to an SMTP server that offers DSN as NOTIFY=.
    #[serde(skip_serializing_if = "is_default")]
    pub dsn_notify: Option<String>,
    /// mutt's $dsn_return: how much of the message a notification
    /// carries back, "hdrs" or "full". sendmail's `-R`, SMTP's RET=.
    #[serde(skip_serializing_if = "is_default")]
    pub dsn_return: Option<String>,
    /// mutt's $reply_self: a reply to a message I sent goes to me.
    /// Off (mutt's default), it goes to that message's recipients.
    #[serde(skip_serializing_if = "is_default")]
    pub reply_self: bool,
    /// mutt's $fcc_attach (a quadoption, "yes" by default): whether
    /// the sent copy keeps the attachments. "no" keeps the text
    /// alone; "ask-yes" / "ask-no" ask at send time.
    #[serde(skip_serializing_if = "is_default")]
    pub fcc_attach: Option<Quad>,
    /// mutt's $fcc_clear: the sent copy of a signed or encrypted
    /// message is kept in the clear.
    #[serde(skip_serializing_if = "is_default")]
    pub fcc_clear: bool,
    /// mutt's $forward_edit (a quadoption, "yes" by default): whether
    /// a forward opens the editor before the compose menu.
    #[serde(skip_serializing_if = "is_default")]
    pub forward_edit: Option<Quad>,
    /// mutt's $forward_decrypt (a quadoption, "yes" by default): an
    /// encrypted message forwarded as an attachment, or attached from
    /// the compose menu, goes with its encryption stripped, so the
    /// forward's own recipients can read it; "no" sends it as it is,
    /// readable only by those it was first encrypted to; "ask-yes" /
    /// "ask-no" ask at send time.
    #[serde(skip_serializing_if = "is_default")]
    pub forward_decrypt: Option<Quad>,
    /// mutt's $mime_forward_rest (on by default): forwarding a part
    /// that does not read as text from the attachment menu attaches
    /// it; off, such a part is not forwarded.
    #[serde(skip_serializing_if = "is_default")]
    pub mime_forward_rest: Option<bool>,
    /// Markdown compose (rmut's own, off by default): a draft goes out
    /// as multipart/alternative, the text/plain as typed and a
    /// text/html rendered from it as markdown. The compose menu's `M`
    /// turns it on or off for the one draft.
    #[serde(skip_serializing_if = "is_default")]
    pub markdown: bool,
}

/// How a forward carries the original: `[mail] forward`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forward {
    /// Quoted in the body (the default, and any value not known).
    Inline,
    /// As a message/rfc822 attachment: mutt's $mime_forward.
    Attach,
    /// Asked each time: mutt's $mime_forward = ask-yes/ask-no.
    Ask,
}

impl Mail {
    /// `forward` read: a value it does not know is the default rather
    /// than an error, as it always was.
    pub fn forward_mode(&self) -> Forward {
        match self.forward.as_deref() {
            Some("attach") => Forward::Attach,
            Some("ask") => Forward::Ask,
            _ => Forward::Inline,
        }
    }

    /// How often a front end looks for new mail: `poll_seconds`, 5 by
    /// default, and never under a second.
    pub fn poll_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.poll_seconds.unwrap_or(5).max(1))
    }

    /// The editor a draft opens in: `editor`, else $VISUAL, else
    /// $EDITOR, else vi, as mutt looks for one.
    pub fn editor_command(&self) -> String {
        self.editor.clone().unwrap_or_else(|| {
            std::env::var("VISUAL")
                .or_else(|_| std::env::var("EDITOR"))
                .unwrap_or_else(|_| "vi".into())
        })
    }

    /// The envelope a submission carries: the sender sendmail is told
    /// about, and the DSN requests.
    pub fn envelope(&self, from: &str) -> crate::smtp::Envelope {
        let sender = self.use_envelope_from.then(|| {
            self.envelope_from_address
                .clone()
                .filter(|a| !a.trim().is_empty())
                .map(|a| crate::compose::bare_address(&a).unwrap_or(a))
                .unwrap_or_else(|| from.to_string())
        });
        crate::smtp::Envelope {
            sender,
            notify: self.dsn_notify.clone().filter(|v| !v.trim().is_empty()),
            ret: self.dsn_return.clone().filter(|v| !v.trim().is_empty()),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Index {
    #[serde(skip_serializing_if = "is_default")]
    pub format: Option<String>,
    /// Initial sort: date/from/subject/size/threads, "reverse-" prefix
    /// allowed (the `o` menu can still change it at runtime).
    #[serde(skip_serializing_if = "is_default")]
    pub sort: Option<String>,
    /// "last-date-sent" orders threads by their newest message instead
    /// of the default oldest-first.
    #[serde(skip_serializing_if = "is_default")]
    pub sort_aux: Option<String>,
    /// chrono strftime string for the index date column (mutt's
    /// date_format), e.g. "%d.%m.%Y"; default "%b %e", like mutt's
    /// index date.
    #[serde(skip_serializing_if = "is_default")]
    pub date_format: Option<String>,
    /// mutt's $collapse_unread (default true, as in mutt): a thread
    /// holding unread mail folds like any other. False leaves those
    /// threads open when everything else folds.
    #[serde(skip_serializing_if = "is_default")]
    pub collapse_unread: Option<bool>,
    /// mutt's $uncollapse_jump: unfolding a thread puts the cursor on
    /// its first unread message.
    #[serde(skip_serializing_if = "is_default")]
    pub uncollapse_jump: bool,
    /// mutt's $hide_thread_subject: a thread reply whose subject
    /// matches its parent's shows a blank subject (just the tree
    /// arrow). Off by default here, where mutt has it on, so rmut's
    /// look is unchanged unless asked.
    #[serde(skip_serializing_if = "is_default")]
    pub hide_thread_subject: Option<bool>,
    /// mutt's $uncollapse_new: a collapsed thread that receives a new
    /// message unfolds. True unless set otherwise, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub uncollapse_new: Option<bool>,
    /// mutt's $strict_threads: thread by In-Reply-To and References
    /// only. False (the default, as in mutt) also groups a root whose
    /// subject repeats one already in the mailbox, which is what
    /// threads mail that arrives without those headers at all.
    #[serde(skip_serializing_if = "is_default")]
    pub strict_threads: Option<bool>,
    /// mutt's $sort_re: the subject grouping only takes a root whose
    /// subject carries the $reply_regexp prefix. True by default, as
    /// in mutt; false groups any equal subject, unrelated "hi" mail
    /// included.
    #[serde(skip_serializing_if = "is_default")]
    pub sort_re: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Pager {
    /// Lines of the message index kept visible above the pager.
    #[serde(skip_serializing_if = "is_default")]
    pub index_lines: u16,
    /// Lines of overlap when paging (mutt's pager_context).
    #[serde(skip_serializing_if = "is_default")]
    pub context: usize,
    /// mutt's $search_context: lines of context kept above a pager
    /// search hit scrolled toward the top. Default 0.
    #[serde(skip_serializing_if = "is_default")]
    pub search_context: usize,
    /// text/html with no auto_view filter renders through the
    /// built-in html-to-text (not mutt's; links keep their targets,
    /// blockquotes become `> `). `"raw"` restores mutt's literal
    /// source view.
    #[serde(skip_serializing_if = "is_default")]
    pub html: Option<String>,
    /// mutt's $quote_regexp: classifies quoted body lines (depth =
    /// quote characters in the match). Default `^([ \t]*[|>:}#])+`.
    #[serde(skip_serializing_if = "is_default")]
    pub quote_regexp: Option<String>,
    /// mutt's ignore list: header-name prefixes hidden from the brief
    /// view (`*` = all). Unset keeps the classic view (everything
    /// hidden except Date/From/To/Cc/Subject).
    #[serde(skip_serializing_if = "is_default")]
    pub ignore: Option<Vec<String>>,
    /// mutt's unignore list: prefixes shown even when ignored.
    #[serde(skip_serializing_if = "is_default")]
    pub unignore: Option<Vec<String>>,
    /// mutt's hdr_order: name prefixes sorting the brief view;
    /// unlisted headers follow in message order.
    #[serde(skip_serializing_if = "is_default")]
    pub hdr_order: Option<Vec<String>>,
    /// mutt's $pager_format for the pager's bottom line; the default
    /// reproduces the classic "---Message n/m: subject -- NN%".
    #[serde(skip_serializing_if = "is_default")]
    pub format: Option<String>,
    /// mutt's $wrap: wrap body text at N columns (negative = a right
    /// margin of |N|); unset wraps at the window width.
    #[serde(skip_serializing_if = "is_default")]
    pub wrap: Option<i64>,
    /// mutt's $tilde: pad the rows below end-of-message with ~.
    #[serde(skip_serializing_if = "is_default")]
    pub tilde: bool,
    /// mutt's $pager_stop: paging past the end of a message stays
    /// put instead of opening the next one.
    #[serde(skip_serializing_if = "is_default")]
    pub pager_stop: bool,
    /// mutt's $markers (default true, as in mutt): the `+` at the
    /// start of a wrapped continuation line.
    #[serde(skip_serializing_if = "is_default")]
    pub markers: Option<bool>,
    /// mutt's $smart_wrap (default true, as in mutt): wrapped lines
    /// break at a word boundary rather than at the column.
    #[serde(skip_serializing_if = "is_default")]
    pub smart_wrap: Option<bool>,
    /// mutt's $reflow_text (default true): a `format=flowed` part is
    /// put back into paragraphs and wrapped at the display width
    /// instead of keeping the sender's line breaks.
    #[serde(skip_serializing_if = "is_default")]
    pub reflow_text: Option<bool>,
    /// mutt's alternative_order: MIME types, most wanted first, that
    /// decide which part of a multipart/alternative shows. `text/*`
    /// wildcards allowed; consulted before the auto_view filters and
    /// the built-in text ranking.
    #[serde(skip_serializing_if = "is_default")]
    pub alternative_order: Vec<String>,
}

impl Pager {
    /// Whether text/html renders as text: anything but `html = "raw"`.
    pub fn html_as_text(&self) -> bool {
        self.html.as_deref() != Some("raw")
    }
}

/// How long to wait on the network before saying so. A mail client
/// that blocks has nothing to draw and no keys to read, so these are
/// short by default: an unreachable server should cost seconds, not
/// the OS default of about two minutes.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Net {
    /// Seconds to wait for a connection (mutt's $connect_timeout).
    /// 0 waits as long as the OS does.
    #[serde(skip_serializing_if = "is_default_connect_timeout")]
    pub connect_timeout: u64,
    /// Seconds to wait for data on a live connection. Never off:
    /// IMAP IDLE uses it as its heartbeat, and anything under five
    /// seconds is treated as five.
    #[serde(skip_serializing_if = "is_default_timeout")]
    pub timeout: u64,
    /// mutt's $ssl_usesystemcerts: trust the OS certificate store on
    /// top of the built-in Mozilla roots. On by default, as in mutt.
    #[serde(skip_serializing_if = "is_true")]
    pub system_cas: bool,
    /// mutt's $certificate_file: a PEM file of extra roots to trust
    /// (a private CA, a self-signed server's own cert). Added to the
    /// Mozilla roots, never replacing them.
    #[serde(skip_serializing_if = "is_default")]
    pub certificate_file: Option<String>,
}

impl Default for Net {
    fn default() -> Self {
        Net {
            connect_timeout: crate::net::DEFAULT_CONNECT_SECS,
            timeout: crate::net::DEFAULT_IO_SECS,
            system_cas: crate::net::DEFAULT_SYSTEM_CAS,
            certificate_file: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Ui {
    #[serde(skip_serializing_if = "is_default")]
    pub theme: Option<String>,
    /// mutt's status_format for the bottom line (see
    /// format::DEFAULT_STATUS_FORMAT for the specifiers).
    #[serde(skip_serializing_if = "is_default")]
    pub status_format: Option<String>,
    /// Ring the terminal bell on error statuses (mutt's $beep).
    #[serde(skip_serializing_if = "is_true")]
    pub beep: bool,
    /// mutt's $beep_new: ring it when mail arrives, too. Off by
    /// default, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub beep_new: bool,
    /// mutt's $wait_key: a shell escape ends with "Press Enter to
    /// continue", so whatever it printed can be read before the
    /// index paints over it. True unless set otherwise, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub wait_key: Option<bool>,
    /// mutt's $ts_enabled: set the terminal title (and icon) while
    /// running. Off by default, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub set_title: Option<bool>,
    /// mutt's $ts_status_format: the title's format, the same
    /// specifiers as status_format. Defaults to "rmut: %f".
    #[serde(skip_serializing_if = "is_default")]
    pub title_format: Option<String>,
    /// mutt's $history_file: where prompt history persists across
    /// sessions. Unset means in-memory only, as rmut was before.
    #[serde(skip_serializing_if = "is_default")]
    pub history_file: Option<String>,
    /// mutt's $status_on_top: the status bar (and message line) sit at
    /// the top, under the help bar, rather than the bottom. Off by
    /// default, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub status_on_top: Option<bool>,
    /// mutt's $arrow_cursor: mark the selected row with an arrow
    /// instead of reverse video. Off by default, as in mutt.
    #[serde(skip_serializing_if = "is_default")]
    pub arrow_cursor: Option<bool>,
    /// mutt's $menu_scroll: the index scrolls a line at a time when
    /// the cursor leaves the screen; false shows the next page
    /// instead. On by default here (rmut always scrolled), where mutt
    /// pages.
    #[serde(skip_serializing_if = "is_default")]
    pub menu_scroll: Option<bool>,
    /// mutt's $menu_context: lines kept in view beyond the cursor
    /// when the index scrolls or pages. 0 by default.
    #[serde(skip_serializing_if = "is_default")]
    pub menu_context: usize,
    /// mutt's $menu_move_off: the last message may scroll up past
    /// the bottom of the screen; false keeps the index bottom-stuck
    /// once it fills the screen. True unless set otherwise.
    #[serde(skip_serializing_if = "is_default")]
    pub menu_move_off: Option<bool>,
    /// mutt's $help: the key-help bar on the top line. True unless
    /// set otherwise.
    #[serde(skip_serializing_if = "is_default")]
    pub help: Option<bool>,
    /// mutt's $sort_browser: the folder browser's order: "alpha" (the
    /// default), "count" / "unread" (by new-mail count), "date" (by
    /// the maildir's change time), "unsorted" (as configured, then as
    /// found). A "reverse-" prefix flips it. "size" reads as alpha.
    #[serde(skip_serializing_if = "is_default")]
    pub sort_browser: Option<String>,
    /// mutt's $error_history: how many past errors error-history
    /// shows. 0 disables it. 30 by default, as in mutt.
    #[serde(skip_serializing_if = "is_default_error_history")]
    pub error_history: usize,
    /// mutt's $status_chars: the characters `%r` shows for the
    /// mailbox state: `[0]` unchanged, `[1]` changed (needs sync), `[2]`
    /// read-only. Unset keeps rmut's own (nothing / `*` / `%`).
    #[serde(skip_serializing_if = "is_default")]
    pub status_chars: Option<String>,
    /// mutt's $save_history: entries kept per history bucket in the
    /// file. Defaults to 100 (rmut's in-memory cap).
    #[serde(skip_serializing_if = "is_default")]
    pub save_history: Option<usize>,
    /// The terminal pager's URLs as OSC 8 hyperlinks, which a terminal
    /// that knows them opens on a click (rmut's own; on by default).
    /// false for a terminal that shows the sequence instead.
    #[serde(skip_serializing_if = "is_default")]
    pub hyperlinks: Option<bool>,
    /// What opens a URL from the URL list, the URL as its argument:
    /// "xdg-open" by default ("open" on macOS).
    #[serde(skip_serializing_if = "is_default")]
    pub url_command: Option<String>,
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            theme: None,
            status_format: None,
            beep: true,
            beep_new: false,
            wait_key: None,
            set_title: None,
            title_format: None,
            history_file: None,
            save_history: None,
            status_on_top: None,
            arrow_cursor: None,
            menu_scroll: None,
            menu_context: 0,
            menu_move_off: None,
            help: None,
            sort_browser: None,
            error_history: 30,
            status_chars: None,
            hyperlinks: None,
            url_command: None,
        }
    }
}

/// One `[[color_index]]` rule (mutt's `color index FG BG PATTERN`):
/// index lines whose message matches `pattern` take these colors.
/// First matching rule wins; rules are checked in config order.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ColorRule {
    pub pattern: String,
    #[serde(skip_serializing_if = "is_default")]
    pub fg: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub bg: Option<String>,
}

/// The window front end (rmut-egui). The terminal front end never
/// reads these.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Gui {
    /// Text size in points (14 when unset). Ctrl+= / Ctrl+- / Ctrl+0
    /// zoom the whole window at runtime on top of this.
    #[serde(skip_serializing_if = "is_default")]
    pub size: Option<f32>,
    /// Path to a .ttf/.otf file used as the window's monospace face
    /// (egui's built-in face when unset).
    #[serde(skip_serializing_if = "is_default")]
    pub font: Option<String>,
    /// The terminal emulator that hosts $EDITOR and `!` commands
    /// ($TERMINAL, then foot/alacritty/kitty/xterm, when unset).
    #[serde(skip_serializing_if = "is_default")]
    pub terminal: Option<String>,
    /// "modern" (the default): the window's own look, with bundled
    /// fonts and icons; "classic": the terminal drawn in a window.
    #[serde(skip_serializing_if = "is_default")]
    pub look: Option<String>,
    /// "split" (the default): sidebar, index and message side by
    /// side; "classic": the message replaces the index, mutt's way.
    #[serde(skip_serializing_if = "is_default")]
    pub layout: Option<String>,
    /// The modern look's palette: "system" (the default, following
    /// the desktop's light or dark), "dark" or "light". `background`
    /// and `foreground` still win where set.
    #[serde(skip_serializing_if = "is_default")]
    pub appearance: Option<String>,
    /// The window canvas: what the text sits on and its default ink
    /// (named colors or `#rrggbb`; a dark gray on off-white unset).
    #[serde(skip_serializing_if = "is_default")]
    pub background: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub foreground: Option<String>,
    /// "builtin" opens drafts in the window's own text editor, "nvim"
    /// embeds Neovim in the window; anything else ("external", the
    /// default) hosts $EDITOR in the terminal.
    #[serde(skip_serializing_if = "is_default")]
    pub editor: Option<String>,
    /// The message body in a proportional face; the index, headers
    /// and indented (preformatted) lines stay monospace.
    #[serde(skip_serializing_if = "is_default")]
    pub proportional: Option<bool>,
    /// image/* parts drawn in the message body under their
    /// `[-- Type: image/... --]` markers (on unless turned off).
    #[serde(skip_serializing_if = "is_default")]
    pub inline_images: Option<bool>,
    /// The window's own say over `[pager] html` (the Preferences
    /// checkbox writes it here), so the terminal can keep raw while
    /// the window renders, or the other way around.
    #[serde(skip_serializing_if = "is_default")]
    pub html: Option<String>,
    /// Window-only overrides of `[colors]`, same keys and values
    /// (plus `#rrggbb`): the window can wear its own palette while
    /// the terminal keeps the shared one.
    #[serde(skip_serializing_if = "is_default")]
    pub colors: HashMap<String, String>,
    /// R140: the card a start offers, a welcome the first time and what
    /// is new after an update (on unless false).
    #[serde(skip_serializing_if = "is_default")]
    pub welcome: Option<bool>,
}

/// Which editor hosts a draft in the window: `[gui] editor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiEditor {
    /// $EDITOR in a terminal (the default, and any value not known).
    External,
    /// The window's own text box.
    Builtin,
    /// Neovim embedded in the window.
    Nvim,
}

/// How the window looks: `[gui] look`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiLook {
    /// The window's own look (the default, and any value not known).
    Modern,
    /// The terminal drawn in a window.
    Classic,
}

/// How the window lays out a mailbox: `[gui] layout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiLayout {
    /// Sidebar, index and message side by side (the default).
    Split,
    /// The message replaces the index.
    Classic,
}

/// The modern look's palette: `[gui] appearance`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    /// The desktop's light or dark (the default).
    System,
    Dark,
    Light,
}

impl Gui {
    pub fn look(&self) -> GuiLook {
        match self.look.as_deref() {
            Some("classic") => GuiLook::Classic,
            _ => GuiLook::Modern,
        }
    }

    pub fn layout(&self) -> GuiLayout {
        match self.layout.as_deref() {
            Some("classic") => GuiLayout::Classic,
            _ => GuiLayout::Split,
        }
    }

    pub fn appearance(&self) -> Appearance {
        match self.appearance.as_deref() {
            Some("dark") => Appearance::Dark,
            Some("light") => Appearance::Light,
            _ => Appearance::System,
        }
    }

    pub fn editor_mode(&self) -> GuiEditor {
        match self.editor.as_deref() {
            Some("builtin") => GuiEditor::Builtin,
            Some("nvim") => GuiEditor::Nvim,
            _ => GuiEditor::External,
        }
    }
}

/// The optional left pane listing `mail.mailboxes` with new-mail
/// counts (toggle with B at runtime).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Sidebar {
    #[serde(skip_serializing_if = "is_default")]
    pub visible: bool,
    #[serde(skip_serializing_if = "is_default_sidebar_width")]
    pub width: u16,
}

impl Default for Sidebar {
    fn default() -> Self {
        Sidebar {
            visible: false,
            width: 24,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Keys {
    #[serde(skip_serializing_if = "is_default")]
    pub index: HashMap<String, String>,
    #[serde(skip_serializing_if = "is_default")]
    pub pager: HashMap<String, String>,
}

/// One remote account: IMAP for reading, SMTP for sending. The
/// password comes from `password_command` (preferred) or, when you
/// accept a secret sitting in the config file, a literal `password`.
/// Its `Debug` hides the password (see the impl below).
#[derive(Clone, PartialEq, Deserialize, Serialize)]
pub struct Account {
    pub name: String,
    pub user: String,
    /// Shell command whose first stdout line is the password
    /// (pass(1)-style). Wins over `password` when both are set.
    #[serde(skip_serializing_if = "is_default")]
    pub password_command: Option<String>,
    /// Plaintext password. Convenient, but anyone who can read the
    /// config can read your mail, so keep it at mode 600.
    #[serde(skip_serializing_if = "is_default")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "is_default")]
    pub imap_host: Option<String>,
    #[serde(default = "default_imap_port")]
    #[serde(skip_serializing_if = "is_default_imap_port")]
    pub imap_port: u16,
    /// Encrypt IMAP (default): TLS from the first byte on port 993,
    /// STARTTLS on any other port. Disabling is for tests only.
    #[serde(default = "default_true")]
    #[serde(skip_serializing_if = "is_true")]
    pub imap_tls: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub smtp_host: Option<String>,
    #[serde(default = "default_smtp_port")]
    #[serde(skip_serializing_if = "is_default_smtp_port")]
    pub smtp_port: u16,
    /// Encrypt SMTP (default): implicit TLS on port 465, STARTTLS
    /// otherwise. Disabling is for tests only.
    #[serde(default = "default_true")]
    #[serde(skip_serializing_if = "is_true")]
    pub smtp_tls: bool,
    /// "password" (default), "xoauth2", or "oauthbearer". The OAuth
    /// mechanisms authenticate with an access token from
    /// `token_command` instead of a password.
    #[serde(skip_serializing_if = "is_default")]
    pub auth: Option<AuthKind>,
    /// Shell command whose first stdout line is a *fresh* OAuth access
    /// token (refresh is its business: oauth2ms, mutt_oauth2.py, ...).
    /// Run for every connection; tokens expire, so it is never cached.
    #[serde(skip_serializing_if = "is_default")]
    pub token_command: Option<String>,
    /// IMAP folder that receives the Fcc copy of sent mail.
    #[serde(default = "default_sent_folder")]
    #[serde(skip_serializing_if = "is_default_sent_folder")]
    pub sent_folder: String,
    /// From identity when composing from this account's mailboxes,
    /// e.g. identity = { name = "Jane Work", email = "jane@work.example.com" }.
    #[serde(skip_serializing_if = "is_default")]
    pub identity: Option<Identity>,
}

/// Written out so a log line, a panic or a test's assert never prints
/// the plaintext password: it shows as `Some("<redacted>")`. Every
/// field is named, so a new one cannot be added without a decision.
impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Account {
            name,
            user,
            password_command,
            password,
            imap_host,
            imap_port,
            imap_tls,
            smtp_host,
            smtp_port,
            smtp_tls,
            auth,
            token_command,
            sent_folder,
            identity,
        } = self;
        f.debug_struct("Account")
            .field("name", name)
            .field("user", user)
            .field("password_command", password_command)
            .field("password", &password.as_ref().map(|_| "<redacted>"))
            .field("imap_host", imap_host)
            .field("imap_port", imap_port)
            .field("imap_tls", imap_tls)
            .field("smtp_host", smtp_host)
            .field("smtp_port", smtp_port)
            .field("smtp_tls", smtp_tls)
            .field("auth", auth)
            .field("token_command", token_command)
            .field("sent_folder", sent_folder)
            .field("identity", identity)
            .finish()
    }
}

/// PGP via gpg(1). Decrypt/verify happens automatically when a viewed
/// message is PGP; signing and encrypting are chosen at the send
/// prompt. Passphrases are gpg-agent's business; rmut never sees them.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Pgp {
    /// The gpg executable (a name looked up in $PATH or a full path).
    #[serde(skip_serializing_if = "is_default_gpg")]
    pub command: String,
    /// Signing key for --local-user; gpg's default key when unset.
    #[serde(skip_serializing_if = "is_default")]
    pub sign_key: Option<String>,
    /// Preselect signing / encrypting for new drafts (the compose menu's
    /// security menu can still change it per message).
    #[serde(skip_serializing_if = "is_default")]
    pub sign_by_default: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub encrypt_by_default: bool,
    /// mutt's $crypt_replysign: a reply to a signed message defaults
    /// to signed. $crypt_replyencrypt: a reply to an encrypted one
    /// defaults to encrypted (on in mutt, off here until asked).
    /// $crypt_replysignencrypted: a reply to signed-and-encrypted
    /// mail defaults to signed too. All off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub reply_sign: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub reply_encrypt: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub reply_sign_encrypted: bool,
    /// mutt's $crypt_opportunistic_encrypt: a draft is encrypted
    /// whenever gpg has a key for every recipient, and stops being so
    /// when one without a key is added. Choosing in the security menu
    /// takes over for that draft. Off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub opportunistic_encrypt: bool,
    /// mutt's $crypt_protected_headers_write: encrypted mail carries
    /// its subject (and the other address fields) inside the
    /// encryption, the subject outside replaced by
    /// `subject_placeholder`. On by default, as in Thunderbird.
    #[serde(skip_serializing_if = "is_true")]
    pub protect_subject: bool,
    /// mutt's $crypt_protected_headers_subject, "..." when unset.
    #[serde(skip_serializing_if = "is_default")]
    pub subject_placeholder: Option<String>,
    /// mutt's $postpone_encrypt: a draft postponed with encryption on
    /// is stored encrypted to your own key. Off by default.
    #[serde(skip_serializing_if = "is_default")]
    pub postpone_encrypt: bool,
    /// mutt's $crypt_protected_headers_save: a subject revealed by
    /// decryption is kept in the header cache, so the index shows it
    /// after a restart. It then sits on disk in clear, so off by
    /// default.
    #[serde(skip_serializing_if = "is_default")]
    pub save_protected_subject: bool,
}

impl Default for Pgp {
    fn default() -> Self {
        Pgp {
            command: "gpg".into(),
            sign_key: None,
            sign_by_default: false,
            encrypt_by_default: false,
            reply_sign: false,
            reply_encrypt: false,
            reply_sign_encrypted: false,
            opportunistic_encrypt: false,
            protect_subject: true,
            subject_placeholder: None,
            postpone_encrypt: false,
            save_protected_subject: false,
        }
    }
}

/// Whether a field holds its type's default, which for the structs
/// deriving `Default` is the field's default too.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

// The defaults that are not the type's own, from the `Default`
// impls and the `default = ...` functions, so they cannot drift.

/// Whether a flag that is on by default still holds its default.
fn is_true(value: &bool) -> bool {
    *value
}

fn is_default_connect_timeout(secs: &u64) -> bool {
    *secs == Net::default().connect_timeout
}

fn is_default_timeout(secs: &u64) -> bool {
    *secs == Net::default().timeout
}

fn is_default_error_history(count: &usize) -> bool {
    *count == Ui::default().error_history
}

fn is_default_sidebar_width(width: &u16) -> bool {
    *width == Sidebar::default().width
}

fn is_default_gpg(command: &str) -> bool {
    *command == Pgp::default().command
}

fn is_default_imap_port(port: &u16) -> bool {
    *port == default_imap_port()
}

fn is_default_smtp_port(port: &u16) -> bool {
    *port == default_smtp_port()
}

fn is_default_sent_folder(folder: &str) -> bool {
    *folder == default_sent_folder()
}

/// $abort_noattach in neomutt's own spelling, where the asking kind is
/// "ask" (which reads back as ask-yes).
fn neomutt_quad<S: Serializer>(quad: &Option<Quad>, out: S) -> Result<S::Ok, S::Error> {
    match quad {
        Some(Quad::AskYes) => out.serialize_str("ask"),
        Some(quad) => out.serialize_str(quad.as_str()),
        None => out.serialize_none(),
    }
}

fn default_imap_port() -> u16 {
    993
}

fn default_smtp_port() -> u16 {
    587
}

fn default_true() -> bool {
    true
}

fn default_sent_folder() -> String {
    "Sent".into()
}

/// How an account authenticates, from its `auth` key: "password",
/// "xoauth2" or "oauthbearer". Anything else is refused when the
/// config loads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthKind {
    Password,
    XOAuth2,
    OAuthBearer,
}

impl AuthKind {
    pub fn sasl_name(self) -> &'static str {
        match self {
            AuthKind::Password => "PLAIN",
            AuthKind::XOAuth2 => "XOAUTH2",
            AuthKind::OAuthBearer => "OAUTHBEARER",
        }
    }

    /// The SASL initial response (before base64): RFC 7628 for
    /// OAUTHBEARER, the Google shape for XOAUTH2.
    pub fn initial_response(self, user: &str, token: &str, host: &str, port: u16) -> String {
        match self {
            AuthKind::XOAuth2 => format!("user={user}\x01auth=Bearer {token}\x01\x01"),
            AuthKind::OAuthBearer => {
                // RFC 5801's saslname: `=` and `,` escaped, `=` first.
                let user = user.replace('=', "=3D").replace(',', "=2C");
                format!("n,a={user},\x01host={host}\x01port={port}\x01auth=Bearer {token}\x01\x01")
            }
            AuthKind::Password => String::new(),
        }
    }
}

/// Whether a credential command may use the terminal: set by a front
/// end while the terminal is its own to lend (before a full-screen UI
/// takes it), so `pass` and a terminal pinentry can ask there.
static COMMANDS_MAY_PROMPT: AtomicBool = AtomicBool::new(false);

/// Lend the terminal to `password_command` / `token_command` (stdin
/// and stderr passed through), or take it back.
pub fn let_commands_prompt(may: bool) {
    COMMANDS_MAY_PROMPT.store(may, Ordering::Relaxed);
}

/// First stdout line of a credential command.
fn first_line_of(command: &str, what: &str, name: &str) -> Result<String> {
    use std::process::Stdio;
    let prompts = COMMANDS_MAY_PROMPT.load(Ordering::Relaxed);
    let mut cmd = std::process::Command::new("sh");
    cmd.arg("-c").arg(command).stdout(Stdio::piped());
    if prompts {
        cmd.stdin(Stdio::inherit()).stderr(Stdio::inherit());
    } else {
        // No terminal to ask on: the command's complaints are kept
        // for the error instead.
        cmd.stdin(Stdio::null()).stderr(Stdio::piped());
    }
    let out = cmd
        .output()
        .with_context(|| format!("running {what} for account {name}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        match said.lines().rev().find(|l| !l.trim().is_empty()) {
            Some(line) => anyhow::bail!(
                "{what} for account {name} exited with {}: {}",
                out.status,
                line.trim()
            ),
            None => anyhow::bail!("{what} for account {name} exited with {}", out.status),
        }
    }
    let secret = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    ensure!(
        !secret.is_empty(),
        "{what} for account {name} printed nothing"
    );
    Ok(secret)
}

impl Account {
    /// An account with every setting but its name and user at its
    /// default, as a config file naming only those two loads.
    pub fn new(name: &str, user: &str) -> Account {
        Account {
            name: name.to_string(),
            user: user.to_string(),
            password_command: None,
            password: None,
            imap_host: None,
            imap_port: default_imap_port(),
            imap_tls: true,
            smtp_host: None,
            smtp_port: default_smtp_port(),
            smtp_tls: true,
            auth: None,
            token_command: None,
            sent_folder: default_sent_folder(),
            identity: None,
        }
    }

    /// First stdout line of `password_command`, or the stored
    /// `password` when no command is configured.
    pub fn password(&self) -> Result<String> {
        let Some(command) = &self.password_command else {
            return self
                .password
                .clone()
                .filter(|p| !p.is_empty())
                .with_context(|| {
                    format!(
                        "account {} has neither password_command nor password",
                        self.name
                    )
                });
        };
        first_line_of(command, "password command", &self.name)
    }

    /// How this account logs in: a password unless `auth` says
    /// otherwise.
    pub fn auth_kind(&self) -> AuthKind {
        self.auth.unwrap_or(AuthKind::Password)
    }

    /// The credential matching `auth_kind`: the password, or a fresh
    /// access token from `token_command`.
    pub fn secret(&self) -> Result<String> {
        let kind = self.auth_kind();
        match kind {
            AuthKind::Password => self.password(),
            AuthKind::XOAuth2 | AuthKind::OAuthBearer => {
                let command = self.token_command.as_deref().with_context(|| {
                    format!(
                        "account {} has auth = {} but no token_command",
                        self.name,
                        kind.sasl_name().to_ascii_lowercase()
                    )
                })?;
                first_line_of(command, "token command", &self.name)
            }
        }
    }
}

impl Config {
    /// The cache base: [`Config::cache_dir`], else `~/.cache/rmut`.
    pub fn cache_base(&self) -> std::path::PathBuf {
        self.cache_dir
            .clone()
            .unwrap_or_else(crate::remote::cache_base)
    }

    /// The data base: [`Config::data_dir`], else `~/.local/share/rmut`.
    pub fn data_base(&self) -> std::path::PathBuf {
        self.data_dir
            .clone()
            .unwrap_or_else(crate::remote::data_base)
    }

    /// The address history's file, or None when `address_history` is
    /// off.
    pub fn address_history_path(&self) -> Option<std::path::PathBuf> {
        match self.mail.address_history.unwrap_or(true) {
            true => Some(crate::addresses::path_in(&self.data_base())),
            false => None,
        }
    }

    /// The folder holding the mail sent, which the address history
    /// learns from (R130, R135): `[mail] sent`, else the first IMAP
    /// account's Sent folder. None when neither is set.
    pub fn sent_spec(&self) -> Option<String> {
        if let Some(sent) = self.mail.sent.as_deref().filter(|s| !s.trim().is_empty()) {
            return Some(sent.to_string());
        }
        self.accounts
            .iter()
            .find(|a| a.imap_host.is_some())
            .map(|account| format!("imap:{}/{}", account.name, account.sent_folder))
    }

    pub fn account(&self, name: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.name == name)
    }

    /// Every known mailing-list pattern (`lists` plus `subscribed`),
    /// compiled for matching against addresses.
    pub fn list_matchers(&self) -> Vec<crate::pattern::Matcher> {
        self.mail
            .lists
            .iter()
            .chain(&self.mail.subscribed)
            .map(|spec| crate::pattern::Matcher::new(spec))
            .collect()
    }

    /// The `subscribed` half on its own, for the Mail-Followup-To rule.
    pub fn subscribed_matchers(&self) -> Vec<crate::pattern::Matcher> {
        self.mail
            .subscribed
            .iter()
            .map(|spec| crate::pattern::Matcher::new(spec))
            .collect()
    }

    /// mutt's `alternates`, compiled for matching against a bare
    /// address.
    pub fn alternate_matchers(&self) -> Vec<crate::pattern::Matcher> {
        self.mail
            .alternates
            .iter()
            .map(|spec| crate::pattern::Matcher::new(spec))
            .collect()
    }

    /// The identity for a draft, layered like mutt hooks: `[identity]`,
    /// then the account's, then every matching `[[identities]]` rule in
    /// order (a later rule overrides an earlier one; unset fields keep
    /// the value below). `rcpts` are the draft's bare recipient
    /// addresses, empty when they are not known yet, which makes
    /// recipient rules not match.
    pub fn identity_for(
        &self,
        folder: &str,
        rcpts: &[String],
        account: Option<&Account>,
    ) -> Identity {
        let mut id = self.identity.clone();
        let mut overlay = |name: &Option<String>, email: &Option<String>| {
            if name.is_some() {
                id.name = name.clone();
            }
            if email.is_some() {
                id.email = email.clone();
            }
        };
        if let Some(acct) = account.and_then(|a| a.identity.as_ref()) {
            overlay(&acct.name, &acct.email);
        }
        for rule in &self.identities {
            let folder_ok = rule.folder.as_deref().is_none_or(|g| glob_match(g, folder));
            let recipient_ok = rule
                .recipient
                .as_deref()
                .is_none_or(|g| rcpts.iter().any(|r| glob_match(g, r)));
            if folder_ok && recipient_ok {
                overlay(&rule.name, &rule.email);
            }
        }
        id
    }
}

/// Glob match: `*` spans anything, everything else is literal;
/// case-insensitive, anchored at both ends.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some((sp, st)) = star {
            // Backtrack: let the last * swallow one more character.
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// mutt's `+x` / `=x`: a mailbox named under $folder. `=` or `+`
/// alone is $folder itself; anything else, and any name at all when
/// no folder is configured, comes back untouched. This runs on every
/// mailbox rmut is handed, typed or configured, before anything
/// tries to read it as a path or an imap: spec.
pub fn expand_folder(spec: &str, folder: Option<&str>) -> String {
    let Some(rest) = spec.strip_prefix(['=', '+']) else {
        return spec.to_string();
    };
    let Some(folder) = folder
        .map(|f| f.trim_end_matches('/'))
        .filter(|f| !f.is_empty())
    else {
        return spec.to_string();
    };
    match rest.is_empty() {
        true => folder.to_string(),
        false => format!("{folder}/{rest}"),
    }
}

impl Config {
    /// Expand `=x` / `+x` in every mailbox the config names, so the
    /// rest of the program only ever sees real paths and imap: specs.
    /// Idempotent: an expanded name no longer starts with = or +.
    pub fn expand_folders(&mut self) {
        let folder = self.mail.folder.clone();
        let folder = folder.as_deref();
        let one = |slot: &mut Option<String>| {
            if let Some(v) = slot {
                *v = expand_folder(v, folder);
            }
        };
        one(&mut self.mail.sent);
        one(&mut self.mail.postponed);
        one(&mut self.mail.trash);
        one(&mut self.mail.save);
        for m in &mut self.mail.mailboxes {
            *m = expand_folder(m, folder);
        }
        for hook in &mut self.fcc_hooks {
            hook.mailbox = expand_folder(&hook.mailbox, folder);
        }
    }
}

pub fn path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RMUT_CONFIG") {
        return Some(PathBuf::from(p));
    }
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join(".config/rmut/config.toml"))
}

/// Load the config; a missing file is fine (defaults), a broken file
/// returns defaults plus a warning to show the user.
pub fn load_default() -> (Config, Option<String>) {
    match path() {
        Some(p) => load_from(&p),
        None => (Config::default(), None),
    }
}

/// The config at `p`. Only a missing file is quietly the defaults: one
/// that is there and cannot be read (its permissions, a directory, not
/// UTF-8) is ignored with a warning saying so, rather than leaving the
/// user to wonder where their settings went.
pub fn load_from(p: &Path) -> (Config, Option<String>) {
    let text = match std::fs::read_to_string(p) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return (Config::default(), None);
        }
        Err(err) => {
            return (
                Config::default(),
                Some(format!("config ignored ({}): {err}", p.display())),
            );
        }
    };
    match toml::from_str::<Config>(&text) {
        Ok(cfg) => {
            let warning = secret_exposed(&cfg, p);
            (cfg, warning)
        }
        Err(err) => {
            let first = err
                .to_string()
                .lines()
                .next()
                .unwrap_or("parse error")
                .to_string();
            (
                Config::default(),
                Some(format!("config ignored ({}): {first}", p.display())),
            )
        }
    }
}

/// A plaintext `password` in a config anyone can read is the one
/// mistake worth interrupting for: the file holds the keys to the
/// mail. Says so once at startup, and only when the bits are
/// actually open, so a 600 config stays quiet.
fn secret_exposed(cfg: &Config, path: &std::path::Path) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let holds_password = cfg
        .accounts
        .iter()
        .any(|a| a.password.as_ref().is_some_and(|p| !p.is_empty()));
    if !holds_password {
        return None;
    }
    let mode = std::fs::metadata(path).ok()?.permissions().mode();
    if mode & 0o077 == 0 {
        return None;
    }
    // The imperative first: the message line clips at the window
    // edge, and the path is usually the long part.
    Some(format!(
        "chmod 600 {} (it holds a password and others can read it)",
        path.display()
    ))
}

impl Identity {
    /// `Name <email>` / "email" for the From header, if configured.
    pub fn from_line(&self) -> Option<String> {
        match (&self.name, &self.email) {
            (Some(n), Some(e)) => Some(format!("{n} <{e}>")),
            (None, Some(e)) => Some(e.clone()),
            _ => None,
        }
    }
}

/// A sort setting as mutt spells it, `[reverse-][last-]key`: every
/// sort (the index's, $sort_aux, the browser's, the aliases') is read
/// through this one, each then taking the keys it knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortSpec<'a> {
    /// `reverse-`: the order turned round.
    pub reverse: bool,
    /// `last-` ($sort_aux): a thread by its newest message.
    pub last: bool,
    pub key: &'a str,
}

impl<'a> SortSpec<'a> {
    pub fn parse(spec: &'a str) -> SortSpec<'a> {
        let (reverse, rest) = match spec.strip_prefix("reverse-") {
            Some(rest) => (true, rest),
            None => (false, spec),
        };
        let (last, key) = match rest.strip_prefix("last-") {
            Some(key) => (true, key),
            None => (false, rest),
        };
        SortSpec { reverse, last, key }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A config's debug form (a log line, a panic, a test's assert)
    /// never carries the plaintext password; the rest of the account
    /// stays readable, and whether one is set still shows.
    #[test]
    fn an_accounts_debug_form_hides_the_password() {
        let cfg: Config = toml::from_str(
            "[[accounts]]\nname = \"work\"\nuser = \"jane@example.com\"\n\
             password = \"hunter2-secret\"\nimap_host = \"imap.example.com\"\n",
        )
        .unwrap();
        for text in [format!("{cfg:?}"), format!("{:#?}", cfg.accounts[0])] {
            assert!(!text.contains("hunter2-secret"), "{text}");
            assert!(text.contains("<redacted>"), "{text}");
            assert!(text.contains("imap.example.com"), "{text}");
            assert!(text.contains("jane@example.com"), "{text}");
        }
        let mut bare = cfg.accounts[0].clone();
        bare.password = None;
        let text = format!("{bare:?}");
        assert!(text.contains("password: None"), "{text}");
    }

    /// A config file that is missing gives the defaults quietly; one
    /// that is there and cannot be read says so.
    #[test]
    fn an_unreadable_config_is_said_not_swallowed() {
        let dir = tempfile::tempdir().unwrap();
        let (_, warning) = load_from(&dir.path().join("absent.toml"));
        assert_eq!(warning, None);
        // A directory where the file should be cannot be read.
        let (cfg, warning) = load_from(dir.path());
        assert_eq!(cfg, Config::default());
        let warning = warning.expect("a warning");
        assert!(warning.starts_with("config ignored"), "{warning}");
        let bad = dir.path().join("latin1.toml");
        std::fs::write(&bad, b"[identity]\nname = \"J\xe1ra\"\n").unwrap();
        assert!(load_from(&bad).1.is_some(), "not UTF-8");
    }

    #[test]
    fn a_readable_config_holding_a_password_warns() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        std::fs::write(&path, "").unwrap();
        let with_password: Config = toml::from_str(
            r#"
            [[accounts]]
            name = "work"
            user = "jane"
            password = "hunter2"
            "#,
        )
        .unwrap();
        let with_command: Config = toml::from_str(
            r#"
            [[accounts]]
            name = "work"
            user = "jane"
            password_command = "gpg -q -d ~/.config/rmut/imap.gpg"
            "#,
        )
        .unwrap();

        let mode =
            |m: u32| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o644);
        let warning = secret_exposed(&with_password, &path).expect("a warning");
        assert!(warning.starts_with("chmod 600 "), "{warning}");
        // Shut when the bits are shut, and when there is no secret to
        // expose in the first place.
        mode(0o600);
        assert!(secret_exposed(&with_password, &path).is_none());
        mode(0o644);
        assert!(secret_exposed(&with_command, &path).is_none());
        assert!(secret_exposed(&Config::default(), &path).is_none());
    }

    #[test]
    fn a_default_config_serializes_to_nothing() {
        // Every field knows its default, so nothing is written for it:
        // a predicate naming the wrong default shows up here.
        assert_eq!(toml::to_string(&Config::default()).unwrap(), "");
    }

    #[test]
    fn a_serialized_config_loads_back_the_same() {
        let text = r#"
            [identity]
            name = "Jane Doe"
            [mail]
            mailboxes = ["~/Mail/inbox"]
            quit = "ask-no"
            abort_noattach = "ask"
            fast_reply = true
            [pager]
            ignore = ["*"]
            [ui]
            beep = false
            [net]
            connect_timeout = 3
            system_cas = false
            [sidebar]
            width = 30
            [pgp]
            protect_subject = false
            [colors]
            status_fg = "white"
            [keys.index]
            delete = "ctrl+d"
            [filters]
            "text/html" = ""
            [[accounts]]
            name = "work"
            user = "jane"
            imap_port = 143
            auth = "xoauth2"
            [[color_index]]
            pattern = "~N"
            fg = "red"
        "#;
        let cfg: Config = toml::from_str(text).unwrap();
        let written = toml::to_string(&cfg).unwrap();
        let back: Config = toml::from_str(&written).unwrap();
        assert_eq!(back, cfg, "{written}");
        // The quadoptions in mutt's spelling, $abort_noattach in
        // neomutt's, the account's defaults left out.
        assert!(written.contains("quit = \"ask-no\""), "{written}");
        assert!(written.contains("abort_noattach = \"ask\""), "{written}");
        assert!(written.contains("auth = \"xoauth2\""), "{written}");
        assert!(!written.contains("smtp_port"), "{written}");
        assert!(!written.contains("[gui]"), "{written}");
    }

    #[test]
    fn folder_shorthand_expands_everywhere_a_mailbox_is_named() {
        assert_eq!(expand_folder("=archive", Some("~/Mail")), "~/Mail/archive");
        assert_eq!(expand_folder("+archive", Some("~/Mail/")), "~/Mail/archive");
        // = or + alone is $folder itself.
        assert_eq!(expand_folder("=", Some("~/Mail")), "~/Mail");
        // An IMAP account works as $folder, so =x is one of its folders.
        assert_eq!(
            expand_folder("=Archive", Some("imap:work")),
            "imap:work/Archive"
        );
        // Nothing to expand, or nowhere to expand to: untouched.
        assert_eq!(expand_folder("~/other", Some("~/Mail")), "~/other");
        assert_eq!(expand_folder("=archive", None), "=archive");
        assert_eq!(expand_folder("=archive", Some("")), "=archive");

        let mut cfg: Config = toml::from_str(
            r#"
            [mail]
            folder = "~/Mail"
            mailboxes = ["=inbox", "~/elsewhere"]
            sent = "+sent"
            trash = "=Trash"
            [[fcc_hooks]]
            pattern = "~A"
            mailbox = "=work"
            "#,
        )
        .unwrap();
        cfg.expand_folders();
        assert_eq!(cfg.mail.mailboxes, ["~/Mail/inbox", "~/elsewhere"]);
        assert_eq!(cfg.mail.sent.as_deref(), Some("~/Mail/sent"));
        assert_eq!(cfg.mail.trash.as_deref(), Some("~/Mail/Trash"));
        assert_eq!(cfg.fcc_hooks[0].mailbox, "~/Mail/work");
        // Idempotent: an expanded name no longer starts with = or +.
        cfg.expand_folders();
        assert_eq!(cfg.mail.trash.as_deref(), Some("~/Mail/Trash"));
    }

    #[test]
    fn parses_partial_config() {
        let cfg: Config = toml::from_str(
            r#"
            [identity]
            name = "Jane"
            email = "jane@x"
            [mail]
            mailboxes = ["~/Maildir"]
            sendmail = "/bin/true"
            [keys.index]
            sync = "w"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.identity.from_line().as_deref(), Some("Jane <jane@x>"));
        assert_eq!(cfg.mail.mailboxes, vec!["~/Maildir"]);
        assert_eq!(cfg.mail.sendmail.as_deref(), Some("/bin/true"));
        assert_eq!(cfg.keys.index.get("sync").map(String::as_str), Some("w"));
        assert!(cfg.ui.theme.is_none());
    }

    #[test]
    fn empty_and_unknown_keys_are_fine() {
        let cfg: Config = toml::from_str("").unwrap();
        assert!(cfg.identity.from_line().is_none());
        let cfg: Config = toml::from_str("[future]\nx = 1\n").unwrap();
        assert!(cfg.mail.mailboxes.is_empty());
        assert!(cfg.accounts.is_empty());
    }

    #[test]
    fn parses_accounts_with_defaults() {
        let cfg: Config = toml::from_str(
            r#"
            [[accounts]]
            name = "work"
            user = "jane@example.com"
            password_command = "pass show mail/work"
            imap_host = "imap.example.com"
            smtp_host = "smtp.example.com"

            [[accounts]]
            name = "test"
            user = "u"
            password_command = "true"
            imap_host = "localhost"
            imap_port = 10143
            imap_tls = false
            smtp_port = 465
            sent_folder = "INBOX/Sent"
            "#,
        )
        .unwrap();
        let work = cfg.account("work").unwrap();
        assert_eq!(work.imap_port, 993);
        assert_eq!(work.smtp_port, 587);
        assert!(work.imap_tls && work.smtp_tls);
        assert_eq!(work.sent_folder, "Sent");
        let test = cfg.account("test").unwrap();
        assert_eq!(test.imap_port, 10143);
        assert!(!test.imap_tls);
        assert!(test.smtp_host.is_none());
        assert_eq!(test.sent_folder, "INBOX/Sent");
        assert!(cfg.account("nope").is_none());
    }

    #[test]
    fn pgp_section_defaults_and_overrides() {
        let cfg: Config = toml::from_str("").unwrap();
        assert_eq!(cfg.pgp.command, "gpg");
        assert!(cfg.pgp.sign_key.is_none());
        assert!(!cfg.pgp.sign_by_default && !cfg.pgp.encrypt_by_default);
        let cfg: Config = toml::from_str(
            "[pgp]\ncommand = \"gpg2\"\nsign_key = \"jane@x\"\nsign_by_default = true\n",
        )
        .unwrap();
        assert_eq!(cfg.pgp.command, "gpg2");
        assert_eq!(cfg.pgp.sign_key.as_deref(), Some("jane@x"));
        assert!(cfg.pgp.sign_by_default && !cfg.pgp.encrypt_by_default);
    }

    #[test]
    fn account_missing_required_field_fails_parse() {
        assert!(toml::from_str::<Config>("[[accounts]]\nname = \"x\"\n").is_err());
    }

    fn test_account() -> Account {
        Account {
            name: "t".into(),
            user: "u".into(),
            password_command: None,
            password: None,
            imap_host: None,
            imap_port: 993,
            imap_tls: true,
            smtp_host: None,
            smtp_port: 587,
            smtp_tls: true,
            auth: None,
            token_command: None,
            sent_folder: "Sent".into(),
            identity: None,
        }
    }

    #[test]
    fn glob_match_star_and_case() {
        assert!(glob_match("*", "anything"));
        assert!(glob_match("*work*", "/home/jane/Maildir/work-stuff"));
        assert!(glob_match("*@work.example.com", "Jane@Work.Example.Com"));
        assert!(glob_match("imap:work/*", "imap:work/INBOX"));
        assert!(!glob_match("*@work.example.com", "jane@example.com"));
        assert!(!glob_match("work", "workplace")); // anchored
        assert!(glob_match("a*b*c", "aXbYc"));
        assert!(!glob_match("a*b*c", "aXcYb"));
    }

    #[test]
    fn identity_layers_like_hooks() {
        let cfg: Config = toml::from_str(
            r#"
            [identity]
            name = "Jane"
            email = "jane@example.com"
            reverse_name = true

            [[identities]]
            folder = "*work*"
            email = "jane@work.example.com"

            [[identities]]
            recipient = "*@club.example.com"
            name = "Jenny"

            [[accounts]]
            name = "acct"
            user = "u"
            imap_host = "h"
            identity = { name = "Jane Acct", email = "acct@example.com" }
            "#,
        )
        .unwrap();
        assert!(cfg.identity.reverse_name);
        // No match: the global identity as-is.
        let id = cfg.identity_for("~/Maildir", &[], None);
        assert_eq!(id.from_line().as_deref(), Some("Jane <jane@example.com>"));
        // Folder rule overrides the email, keeps the name.
        let id = cfg.identity_for("~/Maildir/work", &[], None);
        assert_eq!(
            id.from_line().as_deref(),
            Some("Jane <jane@work.example.com>")
        );
        // Recipient rule overlays the name; needs a matching recipient.
        let rcpts = vec!["bob@club.example.com".to_string()];
        let id = cfg.identity_for("~/Maildir", &rcpts, None);
        assert_eq!(id.from_line().as_deref(), Some("Jenny <jane@example.com>"));
        let id = cfg.identity_for("~/Maildir", &[], None);
        assert_eq!(id.name.as_deref(), Some("Jane"));
        // The account identity sits between global and the rules.
        let account = cfg.account("acct").unwrap();
        let id = cfg.identity_for("imap:acct/INBOX", &[], Some(account));
        assert_eq!(
            id.from_line().as_deref(),
            Some("Jane Acct <acct@example.com>")
        );
        let id = cfg.identity_for("imap:acct/work", &[], Some(account));
        assert_eq!(
            id.from_line().as_deref(),
            Some("Jane Acct <jane@work.example.com>")
        );
    }

    #[test]
    fn password_command_takes_first_line() {
        let account = |cmd: &str| Account {
            password_command: Some(cmd.into()),
            ..test_account()
        };
        assert_eq!(
            account("printf 'secret\\nrest\\n'").password().unwrap(),
            "secret"
        );
        assert!(account("false").password().is_err());
        assert!(account("true").password().is_err()); // empty output
    }

    #[test]
    fn a_failing_password_command_says_why() {
        // What gpg or pass printed on the way down is in the error,
        // not dropped with the captured stderr.
        let account = Account {
            password_command: Some(
                "echo 'gpg: decryption failed: No secret key' >&2; exit 2".into(),
            ),
            ..test_account()
        };
        let err = account.password().unwrap_err().to_string();
        assert!(err.contains("No secret key"), "{err}");
    }

    #[test]
    fn auth_kinds_and_token_command() {
        let acct = test_account();
        assert_eq!(acct.auth_kind(), AuthKind::Password);
        let oauth = Account {
            auth: Some(AuthKind::OAuthBearer),
            token_command: Some("printf 'tok123\\nrest\\n'".into()),
            ..test_account()
        };
        assert_eq!(oauth.auth_kind(), AuthKind::OAuthBearer);
        assert_eq!(oauth.secret().unwrap(), "tok123");
        let no_command = Account {
            auth: Some(AuthKind::XOAuth2),
            ..test_account()
        };
        assert!(
            no_command
                .secret()
                .unwrap_err()
                .to_string()
                .contains("no token_command")
        );
        // The names as the config file spells them; anything else is
        // refused when it loads, not at the first connection.
        let account = |auth: &str| {
            toml::from_str::<Config>(&format!(
                "[[accounts]]\nname = \"t\"\nuser = \"jane\"\nauth = \"{auth}\"\n"
            ))
        };
        assert_eq!(
            account("xoauth2").unwrap().accounts[0].auth,
            Some(AuthKind::XOAuth2)
        );
        assert_eq!(
            account("password").unwrap().accounts[0].auth,
            Some(AuthKind::Password)
        );
        assert!(
            account("kerberos")
                .unwrap_err()
                .to_string()
                .contains("oauthbearer")
        );
        // "password" is an explicit spelling of the default.
        let explicit = Account {
            auth: Some(AuthKind::Password),
            password: Some("pw".into()),
            ..test_account()
        };
        assert_eq!(explicit.secret().unwrap(), "pw");
    }

    #[test]
    fn oauth_initial_responses() {
        assert_eq!(
            AuthKind::XOAuth2.initial_response("jane", "tok", "imap.example.com", 993),
            "user=jane\x01auth=Bearer tok\x01\x01"
        );
        assert_eq!(
            AuthKind::OAuthBearer.initial_response("jane", "tok", "imap.example.com", 993),
            "n,a=jane,\x01host=imap.example.com\x01port=993\x01auth=Bearer tok\x01\x01"
        ); // RFC 5801's saslname: `,` and `=` in the user are escaped, or
        // the GS2 header would end early.
        assert_eq!(
            AuthKind::OAuthBearer.initial_response("a=b,c@example.com", "tok", "h", 1),
            "n,a=a=3Db=2Cc@example.com,\x01host=h\x01port=1\x01auth=Bearer tok\x01\x01"
        );
    }

    #[test]
    fn stored_password_and_precedence() {
        let stored = Account {
            password: Some("hunter2".into()),
            ..test_account()
        };
        assert_eq!(stored.password().unwrap(), "hunter2");
        // A configured command wins over the stored password.
        let both = Account {
            password_command: Some("echo from-command".into()),
            password: Some("hunter2".into()),
            ..test_account()
        };
        assert_eq!(both.password().unwrap(), "from-command");
        let neither = test_account();
        assert!(neither.password().is_err());
        let cfg: Config = toml::from_str(
            "[[accounts]]\nname = \"x\"\nuser = \"u\"\npassword = \"pw\"\nimap_host = \"h\"\n",
        )
        .unwrap();
        assert_eq!(cfg.account("x").unwrap().password().unwrap(), "pw");
    }
}

/// The optional flags' defaults, once (R144): for each, a const with
/// its value when unset, which `set NAME?` and `toggle` start from,
/// and a method of the field's name giving the value in force, which
/// every reader calls.
macro_rules! flag_defaults {
    ($ty:ty { $($field:ident: $konst:ident = $default:expr),* $(,)? }) => {
        impl $ty {
            $(
                #[doc = concat!("`", stringify!($field), "` when unset.")]
                pub const $konst: bool = $default;
                #[doc = concat!("`", stringify!($field), "` in force: as set, else its default.")]
                pub fn $field(&self) -> bool {
                    self.$field.unwrap_or(Self::$konst)
                }
            )*
        }
    };
}

flag_defaults!(Mail {
    sig_on_top: SIG_ON_TOP = false,
    user_agent: USER_AGENT = false,
    pipe_decode: PIPE_DECODE = false,
    print_decode: PRINT_DECODE = true,
    pipe_split: PIPE_SPLIT = false,
    print_split: PRINT_SPLIT = false,
    wrap_search: WRAP_SEARCH = true,
    sig_dashes: SIG_DASHES = true,
    abort_unmodified: ABORT_UNMODIFIED = true,
    mark_old: MARK_OLD = true,
    delete_untag: DELETE_UNTAG = true,
    mail_check_recent: MAIL_CHECK_RECENT = true,
    check_new: CHECK_NEW = true,
    edit_headers: EDIT_HEADERS = false,
    copy: COPY = true,
    notmuch: NOTMUCH = true,
    mime_forward_rest: MIME_FORWARD_REST = true,
});

flag_defaults!(Ui {
    set_title: SET_TITLE = false,
    status_on_top: STATUS_ON_TOP = false,
    arrow_cursor: ARROW_CURSOR = false,
    wait_key: WAIT_KEY = true,
    menu_scroll: MENU_SCROLL = true,
    menu_move_off: MENU_MOVE_OFF = true,
    help: HELP = true,
    hyperlinks: HYPERLINKS = true,
});

flag_defaults!(Index {
    uncollapse_new: UNCOLLAPSE_NEW = true,
    collapse_unread: COLLAPSE_UNREAD = true,
    hide_thread_subject: HIDE_THREAD_SUBJECT = false,
    strict_threads: STRICT_THREADS = false,
    sort_re: SORT_RE = true,
});

flag_defaults!(Pager {
    markers: MARKERS = true,
    smart_wrap: SMART_WRAP = true,
    reflow_text: REFLOW_TEXT = true,
});

flag_defaults!(Identity {
    reverse_realname: REVERSE_REALNAME = true,
});
