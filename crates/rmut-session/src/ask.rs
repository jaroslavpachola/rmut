//! What a session needs from whoever is driving it.
//!
//! An operation that cannot finish without an answer stops and says
//! what it needs: a mailbox name, a command, yes or no. The front end
//! collects the answer however it likes (mutt's message line, a
//! dialog, a test calling [`Session::answer`] straight away) and hands
//! it back with the [`LineAsk`] or [`KeyAsk`] it came with. Answering can lead to
//! another question, which is how a two-step operation like bounce
//! (to whom, then really?) works without the session knowing anything
//! about prompts.
//!
//! The same goes the other way for [`Request`]: things only the front
//! end can do, because it owns the terminal, or the window, or in the
//! case of a library caller nothing at all.

use rmut_core::config::Quad;
use std::path::PathBuf;

use crate::{CopyForm, CopyOp, Msg, Security, Session, SortKey, mailbox_exists};

/// A question waiting on an answer.
pub enum Ask {
    /// A line of text.
    Line {
        /// What goes in front of the cursor.
        label: String,
        /// What the line starts out holding.
        prefill: String,
        /// What sort of answer it is, for a front end that offers
        /// history or completion.
        wants: Wants,
        what: LineAsk,
    },
    /// One keystroke: a yes/no, or a small menu. `label` is mutt's
    /// line, the question with its keys; `question` the same in
    /// plain words, for a front end that offers the answers as buttons
    /// ([`KeyAsk::choices`]).
    Key {
        label: String,
        question: String,
        what: KeyAsk,
    },
}

/// What a line answer is, so a front end can help the user give one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wants {
    Mailbox,
    Pattern,
    Address,
    Command,
    /// A path on disk: Tab completes it and opens the file browser
    /// (mutt's MUTT_FILE).
    File,
    Other,
}

impl Ask {
    /// A one-key question: `question` in plain words, and the line
    /// mutt prints, the question and then `hint`, its keys ("(y/n): ").
    pub(crate) fn key(question: impl Into<String>, hint: &str, what: KeyAsk) -> Ask {
        let question = question.into();
        Ask::Key {
            label: format!("{question} {hint}"),
            question,
            what,
        }
    }
}

/// One answer a one-key question offers: the key that gives it, what
/// it does in a word or two, and whether Enter takes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// `Key::Other` is Esc: the question called off.
    pub key: Key,
    pub label: String,
    pub default: bool,
}

impl Choice {
    fn new(key: char, label: impl Into<String>, default: bool) -> Choice {
        Choice {
            key: Key::Char(key),
            label: label.into(),
            default,
        }
    }

    /// Esc, where calling the question off is an answer of its own.
    fn cancel(label: &str) -> Choice {
        Choice {
            key: Key::Other,
            label: label.into(),
            default: false,
        }
    }
}

impl KeyAsk {
    /// The answers this question takes, as `answer_key` reads them,
    /// in the order a front end shows them. Esc is listed only where
    /// it does something a no does not.
    pub fn choices(&self) -> Vec<Choice> {
        let yes_no = |yes: &str, no: &str, default_yes: bool| {
            vec![
                Choice::new('y', yes, default_yes),
                Choice::new('n', no, !default_yes),
            ]
        };
        match self {
            KeyAsk::Recall => vec![
                Choice::new('n', "New message", false),
                Choice::new('r', "Recall postponed", false),
            ],
            KeyAsk::ListAction { actions } => actions
                .iter()
                .filter(|(_, url)| url.is_some())
                .filter_map(|(name, _)| {
                    let key = name.chars().next()?.to_ascii_lowercase();
                    Some(Choice::new(key, *name, false))
                })
                .collect(),
            KeyAsk::DeleteParts { .. } => yes_no("Delete", "Keep", false),
            KeyAsk::PrintConfirm { default_yes, .. } => yes_no("Print", "Cancel", *default_yes),
            KeyAsk::BounceConfirm { .. } => yes_no("Bounce", "Cancel", false),
            KeyAsk::Purge { .. } => vec![
                Choice::new('y', "Purge", true),
                Choice::new('n', "Keep them", false),
                Choice::cancel("Cancel"),
            ],
            KeyAsk::Sort => [
                ('d', "Date"),
                ('f', "From"),
                ('s', "Subject"),
                ('z', "Size"),
                ('t', "Threads"),
                ('o', "To"),
                ('y', "Label"),
                ('u', "Unsorted"),
            ]
            .into_iter()
            .map(|(key, label)| Choice::new(key, label, false))
            .collect(),
            KeyAsk::ReplyTo => vec![
                Choice::new('y', "Reply-To", true),
                Choice::new('n', "The sender", false),
                Choice::cancel("Cancel"),
            ],
            // Yes aborts here, and ask-yes makes it Enter's.
            KeyAsk::NoSubject { default_yes } => yes_no("Abort", "Go on", *default_yes),
            KeyAsk::IncludeReply { default_yes } => vec![
                Choice::new('y', "Quote it", *default_yes),
                Choice::new('n', "Leave it out", !default_yes),
                Choice::cancel("Cancel"),
            ],
            KeyAsk::ForwardAttach => vec![
                Choice::new('y', "As attachment", true),
                Choice::new('n', "Inline", false),
                Choice::cancel("Cancel"),
            ],
            KeyAsk::ForwardEdit { default_yes } => yes_no("Edit", "Don't edit", *default_yes),
            KeyAsk::FccAttach { default_yes } => vec![
                Choice::new('y', "Keep them", *default_yes),
                Choice::new('n', "Leave them out", !default_yes),
                Choice::cancel("Don't send"),
            ],
            KeyAsk::ForwardDecrypt { default_yes } => vec![
                Choice::new('y', "Decrypt it", *default_yes),
                Choice::new('n', "Send it encrypted", !default_yes),
                Choice::cancel("Don't send"),
            ],
            KeyAsk::NoAttach => yes_no("Send anyway", "Back to the draft", false),
            KeyAsk::Unreadable => yes_no("Send anyway", "Back to the draft", false),
            KeyAsk::Security { opportunistic } => {
                let mut out = vec![
                    Choice::new('e', "Encrypt", false),
                    Choice::new('s', "Sign", false),
                    Choice::new('b', "Both", false),
                    Choice::new('c', "Neither", false),
                ];
                if *opportunistic {
                    out.push(Choice::new('o', "Opportunistic", false));
                }
                out
            }
            KeyAsk::PostponeAsk { default_yes } => vec![
                Choice::new('y', "Postpone", *default_yes),
                Choice::new('n', "Discard", !default_yes),
                Choice::cancel("Back to the draft"),
            ],
            KeyAsk::QuitConfirm { default_yes } => yes_no("Quit", "Stay", *default_yes),
            KeyAsk::AppendConfirm { .. } => yes_no("Append", "Cancel", true),
        }
    }
}

/// The keystroke answering a [`Ask::Key`]. `Other` is anything the
/// question does not recognise, which usually calls it off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Other,
}

/// An answer on its way back in, with the question it answers: a
/// line answers a line question and a key a key question, so the two
/// cannot be crossed.
pub enum Answer<'a> {
    Line(LineAsk, &'a str),
    Key(KeyAsk, Key),
}

/// Which line question is being answered, and everything the
/// operation was holding when it stopped to ask. The front end
/// carries it back untouched, so nothing about a half-done operation
/// lives in the front end.
#[derive(Clone)]
pub enum LineAsk {
    /// mutt's limit: show only the messages matching a pattern.
    Limit,
    /// mutt's mark-message: the stroke that will jump to this
    /// Message-ID.
    MarkMessage {
        msg_id: String,
    },
    /// An index search; `back` is mutt's search-reverse.
    Search {
        back: bool,
    },
    /// A mark applied to every message matching a pattern.
    Pattern {
        op: PatternOp,
    },
    /// mutt's mail-key: whose public key goes into a new draft.
    MailKey,
    /// Where to copy the messages, and whether the originals are
    /// marked deleted afterwards (mutt's save).
    CopyTo {
        op: CopyOp,
        tagged: bool,
        /// Raw bytes, or mutt's decode-save / decode-copy (the
        /// message as the pager shows it) or decrypt-save /
        /// decrypt-copy (the message with its encryption opened).
        form: CopyForm,
    },
    Pipe {
        tagged: bool,
    },
    BounceTo {
        tagged: bool,
    },
    /// create-alias's "Alias as: ". With `addr` the address is known
    /// (asked first, with no message under it) and the nick ends it;
    /// without, "Address: " comes next, offering `offer`.
    AliasNick {
        offer: Vec<String>,
        addr: Option<String>,
    },
    /// create-alias's "Address: ": with `nick` it ends there; without
    /// (no message under it), the nick is asked next. `offer` is the
    /// message's addresses, the one mutt would pick first, which Tab
    /// at an empty line lists.
    AliasAddress {
        nick: Option<String>,
        offer: Vec<String>,
    },
    /// mutt's edit-label: the X-Label for the message or the tagged
    /// set. Empty clears it.
    EditLabel {
        tagged: bool,
    },
    /// Who the draft goes to.
    ComposeTo,
    /// mutt's $askcc / $askbcc: who else gets a copy.
    ComposeCc,
    ComposeBcc,
    /// What it is about.
    ComposeSubject,
    /// A header of the draft in hand, edited from the compose menu.
    EditHeader {
        name: String,
    },
    /// Where the sent copy goes (empty keeps none).
    EditFcc,
    /// A file to attach.
    AttachFile,
    /// The description or the content-type of the k-th attachment.
    AttachField {
        k: usize,
        is_type: bool,
    },
    /// mutt's rename-attachment: the name the k-th file goes out as.
    RenameAttachment {
        k: usize,
    },
    /// mutt's new-mime, first half: the file to make.
    NewMimeFile,
    /// mutt's new-mime, second half: its Content-Type.
    NewMimeType {
        path: String,
    },
    /// mutt's write-fcc: the mailbox the message is written to, as
    /// it stands, without sending.
    WriteFcc,
    /// mutt's `!`: a shell command to run with the display stood down.
    Shell,
}

/// Which one-key question is being answered, carried back the same
/// way as a [`LineAsk`].
#[derive(Clone)]
pub enum KeyAsk {
    /// mutt's $recall at ask: a new message, or a postponed one?
    Recall,
    /// mutt's list-action: which RFC 2369 action, out of what the
    /// message offers (None where it offers nothing).
    ListAction {
        actions: Vec<(&'static str, Option<String>)>,
    },
    /// Leaving the attachment menu with parts marked: delete them?
    DeleteParts {
        path: PathBuf,
        indices: Vec<usize>,
    },
    /// mutt's $print: print this message? `default_yes` is what Enter
    /// takes, from ask-yes or ask-no (rmut's default, as in mutt).
    PrintConfirm {
        tagged: bool,
        default_yes: bool,
    },
    BounceConfirm {
        to: String,
        tagged: bool,
    },
    /// Purge the deleted messages? `quit` leaves afterwards.
    Purge {
        quit: bool,
    },
    /// mutt's sort menu: one key picks the order.
    Sort,
    /// mutt's $reply_to (ask-yes): reply to the Reply-To address?
    ReplyTo,
    /// mutt's $abort_nosubject: no subject, abort? `default_yes` is
    /// what Enter takes, from ask-yes (mutt's default) or ask-no.
    NoSubject {
        default_yes: bool,
    },
    /// mutt's $include: quote the original in the reply? `default_yes`
    /// is what Enter takes, from ask-yes or ask-no.
    IncludeReply {
        default_yes: bool,
    },
    /// mime_forward = "ask": forward the original as an attachment?
    ForwardAttach,
    /// mutt's $forward_edit ask-yes / ask-no: edit the forward before
    /// the compose menu? `default_yes` is what Enter takes.
    ForwardEdit {
        default_yes: bool,
    },
    /// mutt's $fcc_attach ask-yes / ask-no: keep the attachments in
    /// the sent copy? `default_yes` is what Enter takes.
    FccAttach {
        default_yes: bool,
    },
    /// mutt's $forward_decrypt ask-yes / ask-no: send an encrypted
    /// attached message decrypted? `default_yes` is what Enter takes.
    ForwardDecrypt {
        default_yes: bool,
    },
    /// $abort_noattach = ask: the body mentions an attachment and
    /// none is attached. Send it anyway?
    NoAttach,
    /// The sent copy would be encrypted to a key whose secret is not
    /// here. Send it anyway?
    Unreadable,
    /// mutt's compose menu `p`: sign, encrypt, both, or neither, and
    /// back to the opportunistic choice where that is on.
    Security {
        opportunistic: bool,
    },
    /// Leaving the compose menu: postpone the draft, or throw it away?
    PostponeAsk {
        default_yes: bool,
    },
    /// mutt's $quit: leave the mailbox and the program? `default_yes`
    /// is what Enter takes.
    QuitConfirm {
        default_yes: bool,
    },
    /// mutt's $confirmappend: the target mailbox exists; add to it?
    AppendConfirm {
        input: String,
        op: CopyOp,
        tagged: bool,
        form: CopyForm,
    },
}

/// The pattern operations, mutt's D/U/T/Ctrl+T.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PatternOp {
    Delete,
    Undelete,
    Tag,
    Untag,
}

impl PatternOp {
    /// The word the undo step and the note use.
    pub(crate) fn verb(self) -> &'static str {
        match self {
            PatternOp::Delete => "deleted",
            PatternOp::Undelete => "undeleted",
            PatternOp::Tag => "tagged",
            PatternOp::Untag => "untagged",
        }
    }

    /// The word the question uses.
    fn label(self) -> &'static str {
        match self {
            PatternOp::Delete => "Delete",
            PatternOp::Undelete => "Undelete",
            PatternOp::Tag => "Tag",
            PatternOp::Untag => "Untag",
        }
    }

    pub(crate) fn apply(self, m: &mut Msg, flag_safe: bool) {
        match self {
            PatternOp::Delete => {
                // mutt's delete-pattern sets the flag and nothing
                // else: $flag_safe applies, $delete_untag does not.
                let safe = flag_safe && m.env.file.flags.flagged;
                if !m.env.file.flags.deleted && !safe {
                    m.env.file.flags.deleted = true;
                    m.dirty = true;
                }
            }
            PatternOp::Undelete => {
                m.undelete();
            }
            PatternOp::Tag => m.env.tagged = true,
            PatternOp::Untag => m.env.tagged = false,
        }
    }
}

/// Something only the front end can do, handed back for it to honour
/// or refuse.
pub enum Request {
    /// Nothing is pending; the session is done being driven.
    Quit,
    /// The config moved: whatever the front end derives from it (the
    /// colours, the key tables) wants rebuilding.
    ConfigChanged,
    /// A command line the session does not handle, because it binds a
    /// key, queues one, or runs a function.
    Command(rmut_core::command::Command),
    /// The mailbox counts moved: a front end showing them (a
    /// sidebar) wants to redraw.
    MailboxesChanged,
    /// The server's folder list came in: a folder browser on screen
    /// wants to show it.
    FoldersChanged,
    /// Another mailbox is open now, the one asked for with
    /// [`Session::switch_to`]: back to the index, with these warnings
    /// to show, and the folder hooks to run.
    Opened(Vec<String>),
    /// A message is ready to read: show it however messages are
    /// shown (mutt puts it in the pager).
    ShowMessage(Box<rmut_core::message::MessageView>),
    /// The draft is back in the front end's hands: put it on screen
    /// again, however drafts are shown.
    ShowDraft,
    /// A mailto: to compose to, the way one on the command line is
    /// (mutt's list-action landed on a mailto: header).
    Mailto(rmut_core::mailto::Mailto),
    /// Hand this file to the editor, then come back to the compose
    /// menu (mutt's new-mime made it).
    EditFile(std::path::PathBuf),
    /// Run a shell command with the display stood down, mutt's `!`.
    Shell(String),
    /// Stop, and pick the display back up when the job resumes.
    Suspend,
    /// Open an editor on this draft, and put it back on screen
    /// afterwards. Only the front end knows how to stand its display
    /// down for one.
    Editor(crate::Compose),
    /// `$triage_command` answered: put its digest and proposals up
    /// for review, and hand back what was accepted with
    /// [`Session::apply_triage`].
    Triage(Box<crate::Triage>),
    /// A run of the saved rules found something to do: put what each
    /// rule would do up for review, and hand back what was ticked
    /// with [`Session::apply_rules`].
    Rules(Box<crate::RuleRun>),
    /// Put this question up, as though the key that started the
    /// operation had answered it: a reply whose original had to be
    /// fetched first asks its first question when the body lands.
    Ask(Ask),
    /// What an index function hands back, when it had to wait for
    /// the message's body first: do it as though the function had
    /// just returned it.
    Front(crate::FrontOp),
    /// A folder command finished: the folder as it should be named,
    /// or what went wrong. The front end words it ("created ...") and
    /// lists the folders again.
    Managed(crate::FolderOp, anyhow::Result<String>),
}

/// "Postpone this message?", the default in brackets as mutt shows it
/// ("([yes]/no): "), since Enter takes it.
fn postpone_question(default_yes: bool) -> Ask {
    Ask::key(
        "Postpone this message?",
        match default_yes {
            true => "([yes]/no): ",
            false => "(yes/[no]): ",
        },
        KeyAsk::PostponeAsk { default_yes },
    )
}

impl Session {
    /// mutt's limit prompt.
    pub fn ask_limit(&self) -> Ask {
        Ask::Line {
            label: "Limit (~f/~s/~b/~t/~c/~d/flags, ! | (), empty=all): ".into(),
            prefill: self
                .limit
                .as_ref()
                .map(|(raw, _)| raw.clone())
                .unwrap_or_default(),
            wants: Wants::Pattern,
            what: LineAsk::Limit,
        }
    }

    pub fn ask_search(&self, back: bool) -> Ask {
        Ask::Line {
            label: match back {
                true => "Reverse search: ".into(),
                false => "Search: ".into(),
            },
            prefill: String::new(),
            wants: Wants::Pattern,
            what: LineAsk::Search { back },
        }
    }

    /// A mark applied to everything matching a pattern. None when it
    /// would have to write a read-only mailbox.
    pub fn ask_pattern(&mut self, op: PatternOp) -> Option<Ask> {
        if matches!(op, PatternOp::Delete | PatternOp::Undelete) && self.deny_readonly() {
            return None;
        }
        Some(Ask::Line {
            label: format!("{} messages matching: ", op.label()),
            prefill: String::new(),
            wants: Wants::Pattern,
            what: LineAsk::Pattern { op },
        })
    }

    /// mutt's mark-message: a hotkey that jumps back to the message
    /// under the cursor. mutt prefixes it with $mark_macro_prefix
    /// (`'`); rmut's macros are one key, so the stroke is the key.
    pub fn ask_mark_message(&mut self) -> Option<Ask> {
        let Some(msg_id) = self
            .visible
            .get(self.sel)
            .and_then(|&i| self.msgs[i].env.msg_id.clone())
        else {
            self.error("No message ID to macro.");
            return None;
        };
        Some(Ask::Line {
            label: "Enter macro stroke: ".into(),
            prefill: String::new(),
            wants: Wants::Other,
            what: LineAsk::MarkMessage { msg_id },
        })
    }

    /// mutt's list-action: the RFC 2369 actions the message under the
    /// cursor offers, as a one-key menu.
    pub fn ask_list_action(&mut self) -> Option<Ask> {
        let &i = self.visible.get(self.sel)?;
        let raw = self.message_bytes(i)?;
        let actions = rmut_core::message::list_actions(&raw);
        if actions.iter().all(|(_, url)| url.is_none()) {
            self.error("No list actions available for this message.");
            return None;
        }
        let label = actions
            .iter()
            .map(|(name, url)| {
                let (head, tail) = name.split_at(1);
                match url {
                    Some(_) => format!("({}){tail}", head.to_lowercase()),
                    None => format!("-{}{tail}-", head.to_lowercase()),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        Some(Ask::Key {
            label: format!("List action: {label}: "),
            question: "Which list action?".into(),
            what: KeyAsk::ListAction { actions },
        })
    }

    /// Where to save or copy. None when there is nothing to copy, or
    /// when saving would have to write a read-only mailbox.
    pub fn ask_copy(&mut self, op: CopyOp, tagged: bool) -> Option<Ask> {
        self.ask_copy_decode(op, tagged, CopyForm::Raw)
    }

    /// mutt's decode-save / decode-copy and decrypt-save /
    /// decrypt-copy, which are save / copy of the message in `form`.
    pub fn ask_copy_decode(&mut self, op: CopyOp, tagged: bool, form: CopyForm) -> Option<Ask> {
        self.visible.get(self.sel)?;
        // Save marks the original deleted; a plain copy is fine.
        if op == CopyOp::Save && self.deny_readonly() {
            return None;
        }
        let verb = match (op, form) {
            (CopyOp::Save, CopyForm::Raw) => "Save",
            (CopyOp::Copy, CopyForm::Raw) => "Copy",
            (CopyOp::Save, CopyForm::Decoded) => "Decode-save",
            (CopyOp::Copy, CopyForm::Decoded) => "Decode-copy",
            (CopyOp::Save, CopyForm::Decrypted) => "Decrypt-save",
            (CopyOp::Copy, CopyForm::Decrypted) => "Decrypt-copy",
        };
        Some(Ask::Line {
            label: format!("{verb}{} to mailbox: ", self.how_many(tagged)),
            prefill: self
                .save_name_target()
                .or_else(|| self.config.mail.save.clone())
                .unwrap_or_default(),
            wants: Wants::Mailbox,
            what: LineAsk::CopyTo { op, tagged, form },
        })
    }

    /// mutt's $save_name and $force_name: the mailbox named after
    /// the sender's local part, under $folder. $save_name offers it
    /// when it is already there, $force_name whether or not.
    fn save_name_target(&self) -> Option<String> {
        if !self.config.mail.save_name && !self.config.mail.force_name {
            return None;
        }
        let &i = self.visible.get(self.sel)?;
        let from = rmut_core::message::first_header(&self.msgs[i].env.file.path, "From")?;
        let address = rmut_core::compose::bare_address(&from)?;
        let local = address.split('@').next()?.to_lowercase();
        if local.is_empty() {
            return None;
        }
        let spec = format!("={local}");
        let expanded = self.expand_folder(&spec);
        match self.config.mail.force_name || mailbox_exists(&expanded) {
            true => Some(spec),
            false => None,
        }
    }

    /// What a tag-prefixed prompt acts on, for its label: " 3 tagged
    /// messages" after the verb, nothing without the prefix. The
    /// count is the whole tagged set, hidden ones included, as that
    /// is what the function will take.
    fn how_many(&self, tagged: bool) -> String {
        match (tagged, self.op_targets(true).len()) {
            (false, _) => String::new(),
            (true, 1) => " 1 tagged message".into(),
            (true, n) => format!(" {n} tagged messages"),
        }
    }

    pub fn ask_pipe(&self, tagged: bool) -> Option<Ask> {
        self.visible.get(self.sel)?;
        Some(Ask::Line {
            label: format!("Pipe{} to command: ", self.how_many(tagged)),
            prefill: String::new(),
            wants: Wants::Command,
            what: LineAsk::Pipe { tagged },
        })
    }

    pub fn ask_bounce(&self, tagged: bool) -> Option<Ask> {
        self.visible.get(self.sel)?;
        Some(Ask::Line {
            label: match tagged {
                true => format!("Bounce{} to: ", self.how_many(true)),
                false => "Bounce message to: ".into(),
            },
            prefill: String::new(),
            wants: Wants::Address,
            what: LineAsk::BounceTo { tagged },
        })
    }

    /// mutt's $print: the question before `p` does anything. rmut has
    /// always asked with Enter declining, which is mutt's ask-no
    /// default; the other three answer it for you.
    pub fn ask_print(&mut self, tagged: bool) -> Option<Ask> {
        self.visible.get(self.sel)?;
        let quad = self.config.mail.print_confirm.unwrap_or(Quad::AskNo);
        match quad {
            Quad::No => {
                self.error("printing is off ([mail] print_confirm)");
                return None;
            }
            Quad::Yes => {
                self.print_current(tagged);
                return None;
            }
            Quad::AskYes | Quad::AskNo => {}
        }
        Some(Ask::key(
            match tagged {
                true => format!("Print{}?", self.how_many(true)),
                false => "Print message?".to_string(),
            },
            "(y/n): ",
            KeyAsk::PrintConfirm {
                tagged,
                default_yes: quad == Quad::AskYes,
            },
        ))
    }

    /// mutt's create-alias (alias.c, mutt_create_alias): "Alias as: "
    /// with the address's local part, then "Address: " with the
    /// address, which is mutt_get_address's: To (else Cc) when the
    /// message is from the user, else Reply-To, else From, a mailing
    /// list never. The message's other addresses ride along for Tab.
    /// With no message under it, the address is asked first. mutt's
    /// "Personal name: " is the name in the address line here, and
    /// its "Accept?" and "Save to file: " are left out: the alias
    /// file is the configured one.
    pub fn ask_alias(&mut self) -> Option<Ask> {
        let Some(&i) = self.visible.get(self.sel) else {
            return Some(Ask::Line {
                label: "Address: ".into(),
                prefill: String::new(),
                wants: Wants::Address,
                what: LineAsk::AliasAddress {
                    nick: None,
                    offer: Vec::new(),
                },
            });
        };
        let path = self.msgs[i].env.file.path.clone();
        let offer = self.alias_offer(&path);
        let Some(first) = offer.first() else {
            self.error("no address in the message to make an alias of");
            return None;
        };
        Some(Ask::Line {
            label: "Alias as: ".into(),
            prefill: rmut_core::alias::nick_for(first),
            wants: Wants::Other,
            what: LineAsk::AliasNick { offer, addr: None },
        })
    }

    /// The message's addresses for create-alias, mutt_get_address's
    /// pick first, then From, Reply-To, To and Cc; the user's own and
    /// the mailing lists left out, each address once.
    fn alias_offer(&self, path: &std::path::Path) -> Vec<String> {
        use rmut_core::addresses::{header_mailboxes, mailbox};
        let Ok(raw) = std::fs::read(path) else {
            return Vec::new();
        };
        let me = self.me();
        let lists = self.config.list_matchers();
        let is_list = |addr: &str| {
            let bare = addr.to_lowercase();
            lists.iter().any(|m| m.is_match(&bare))
        };
        let field = |name: &str| header_mailboxes(&raw, &[name]);
        let from = field("from");
        let reply_to = field("reply-to");
        let (to, cc) = (field("to"), field("cc"));
        let mine = from.first().is_some_and(|(_, a)| me.is_me(a));
        let usable =
            |list: &[(String, String)]| list.iter().any(|(_, a)| !me.is_me(a) && !is_list(a));
        let pick: &[(String, String)] = match mine {
            true if usable(&to) => &to,
            true => &cc,
            false if usable(&reply_to) => &reply_to,
            false => &from,
        };
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for (name, addr) in pick
            .iter()
            .chain(&from)
            .chain(&reply_to)
            .chain(&to)
            .chain(&cc)
        {
            if me.is_me(addr) || is_list(addr) || !seen.insert(addr.to_lowercase()) {
                continue;
            }
            out.push(mailbox(name, addr));
        }
        out
    }

    /// mutt's edit-label: prefilled with the current label when one
    /// message is under the cursor.
    pub fn ask_edit_label(&self, tagged: bool) -> Option<Ask> {
        let targets = self.op_targets(tagged);
        if targets.is_empty() {
            return None;
        }
        let prefill = if !tagged && targets.len() == 1 {
            self.msgs[targets[0]].env.label.clone().unwrap_or_default()
        } else {
            String::new()
        };
        Some(Ask::Line {
            label: match tagged {
                true => format!("Label{}: ", self.how_many(true)),
                false => "Label: ".into(),
            },
            prefill,
            wants: Wants::Other,
            what: LineAsk::EditLabel { tagged },
        })
    }

    pub fn ask_sort(&self) -> Ask {
        Ask::Key {
            label: "Sort: (d)ate (f)rom (s)ubject si(z)e (t)hreads (y) label, uppercase reverses: "
                .into(),
            question: "Sort by what? Shift reverses the order.".into(),
            what: KeyAsk::Sort,
        }
    }

    /// Leaving for good: $quit decides whether to ask, and what
    /// follows is the purge question, or nothing at all. Unset, rmut
    /// asks (ask-yes), where mutt's own default leaves at once: a
    /// stray q costs a whole session, and the window has a close
    /// button besides.
    pub fn leave(&mut self) -> Option<Ask> {
        match self.quit_setting() {
            Quad::No => {
                self.error("quitting is off ($quit = no)");
                None
            }
            Quad::Yes => self.leave_now(),
            quit @ (Quad::AskYes | Quad::AskNo) => Some(self.quit_question(quit == Quad::AskYes)),
        }
    }

    /// The window's close button (Alt+F4, the window manager): the
    /// question q asks, except that $quit = no cannot hold a window
    /// open against its own close button, so that asks too.
    pub fn leave_window(&mut self) -> Option<Ask> {
        // $quit = no asks too, with Enter leaving: a refusal here
        // would hold the window open against its own close button.
        match self.quit_setting() {
            Quad::Yes => self.leave_now(),
            quit @ (Quad::No | Quad::AskYes | Quad::AskNo) => {
                Some(self.quit_question(quit != Quad::AskNo))
            }
        }
    }

    fn quit_setting(&self) -> Quad {
        self.config.mail.quit.unwrap_or(Quad::AskYes)
    }

    /// "Quit rmut?", the default in brackets as mutt shows it, since
    /// Enter takes it.
    fn quit_question(&mut self, default_yes: bool) -> Ask {
        self.quit_default = default_yes;
        Ask::key(
            "Quit rmut?",
            match default_yes {
                true => "([yes]/no): ",
                false => "(yes/[no]): ",
            },
            KeyAsk::QuitConfirm { default_yes },
        )
    }

    /// The leaving itself: mark what was left unread as old, and let
    /// the purge question have the last word.
    fn leave_now(&mut self) -> Option<Ask> {
        self.mark_old_unread();
        // Like mutt: flag changes are written silently; only pending
        // deletions raise a question.
        if self.deleted_count() > 0 {
            return self.ask_purge(true);
        }
        if self.pending_count() > 0 {
            self.sync(true);
        }
        self.requests.push_back(Request::Quit);
        None
    }

    /// Purge the deleted messages before leaving this mailbox?
    ///
    /// mutt's $delete decides it without asking when it is set to yes
    /// or no; then there is nothing to ask and the work is already
    /// done, so this returns None.
    pub fn ask_purge(&mut self, quit: bool) -> Option<Ask> {
        match self.config.mail.delete {
            Some(decided @ (Quad::Yes | Quad::No)) => {
                self.sync(decided == Quad::Yes);
                if quit {
                    self.requests.push_back(Request::Quit);
                }
                None
            }
            None | Some(Quad::AskYes | Quad::AskNo) => Some(Ask::key(
                format!("Purge {} deleted message(s)?", self.deleted_count()),
                "(y/n): ",
                KeyAsk::Purge { quit },
            )),
        }
    }

    /// A header of the draft in hand (To, Cc, Bcc, Subject).
    pub fn ask_header(&self, name: &str) -> Option<Ask> {
        self.draft()?;
        Some(Ask::Line {
            label: format!("{name}: "),
            prefill: self.draft_header(name),
            wants: match name {
                "Subject" => Wants::Other,
                _ => Wants::Address,
            },
            what: LineAsk::EditHeader {
                name: name.to_string(),
            },
        })
    }

    /// Where the sent copy goes, prefilled with where it would go.
    pub fn ask_fcc(&self) -> Option<Ask> {
        let draft = self.draft()?;
        Some(Ask::Line {
            label: "Fcc: ".into(),
            prefill: match draft.fcc.clone() {
                Some(fcc) => fcc,
                None => self.default_fcc(Some(draft)),
            },
            wants: Wants::Mailbox,
            what: LineAsk::EditFcc,
        })
    }

    pub fn ask_attach_file(&self) -> Option<Ask> {
        self.draft()?;
        Some(Ask::Line {
            label: "Attach file: ".into(),
            prefill: String::new(),
            wants: Wants::File,
            what: LineAsk::AttachFile,
        })
    }

    /// The description (or content-type) of the attachment the menu's
    /// `sel`-th row stands for.
    pub fn ask_attach_field(&mut self, sel: usize, is_type: bool) -> Option<Ask> {
        let draft = self.draft()?;
        let fixed = 1 + usize::from(draft.attach.is_some());
        if sel < fixed {
            self.error("only Attach: files can be edited");
            return None;
        }
        let k = sel - fixed;
        let attachment = crate::draft_full(draft)
            .ok()
            .map(|full| rmut_core::compose::extract_attachments(&full).1)
            .and_then(|mut atts| (k < atts.len()).then(|| atts.swap_remove(k)))?;
        let prefill = match is_type {
            true => attachment
                .mime
                .clone()
                .unwrap_or_else(|| rmut_core::compose::content_type(&attachment.path).to_string()),
            false => attachment.description.clone().unwrap_or_default(),
        };
        Some(Ask::Line {
            label: match is_type {
                true => "Content-Type: ".into(),
                false => "Description: ".into(),
            },
            prefill,
            wants: Wants::Other,
            what: LineAsk::AttachField { k, is_type },
        })
    }

    /// mutt's rename-attachment (Ctrl+O): "Send attachment with name: ",
    /// the current name prefilled; empty takes the override off.
    pub fn ask_rename_attachment(&mut self, sel: usize) -> Option<Ask> {
        let k = self.attach_index(sel)?;
        let name = self
            .attachments()
            .get(k)
            .map(|a| a.send_name().to_string())
            .unwrap_or_default();
        Some(Ask::Line {
            label: "Send attachment with name: ".into(),
            prefill: name,
            wants: Wants::Other,
            what: LineAsk::RenameAttachment { k },
        })
    }

    /// mutt's new-mime (n): a file to make and attach, then its type.
    pub fn ask_new_mime(&self) -> Option<Ask> {
        self.draft()?;
        Some(Ask::Line {
            label: "New file: ".into(),
            prefill: String::new(),
            wants: Wants::File,
            what: LineAsk::NewMimeFile,
        })
    }

    /// mutt's write-fcc (w): the message as it stands, into a mailbox,
    /// without sending it. The open mailbox is the offer.
    pub fn ask_write_fcc(&self) -> Option<Ask> {
        self.draft()?;
        Some(Ask::Line {
            label: "Write message to mailbox: ".into(),
            prefill: self.title.clone(),
            wants: Wants::Mailbox,
            what: LineAsk::WriteFcc,
        })
    }

    pub fn ask_security(&self) -> Option<Ask> {
        self.draft()?;
        let opportunistic = self.config.pgp.opportunistic_encrypt;
        let label = match opportunistic {
            true => "Security: (e)ncrypt (s)ign (b)oth (c)lear (o)pportunistic: ",
            false => "Security: (e)ncrypt (s)ign (b)oth (c)lear: ",
        };
        Some(Ask::Key {
            label: label.into(),
            question: "Sign or encrypt this message?".into(),
            what: KeyAsk::Security { opportunistic },
        })
    }

    pub fn ask_postpone(&mut self) -> Option<Ask> {
        self.draft()?;
        // mutt's $postpone: yes/no decide without asking, ask-yes /
        // ask-no ask with the matching default.
        match self.config.mail.postpone.unwrap_or(Quad::AskYes) {
            Quad::Yes => {
                if let Some(draft) = self.take_draft() {
                    self.postpone_draft(draft);
                }
                None
            }
            Quad::No => {
                if let Some(draft) = self.take_draft() {
                    let _ = std::fs::remove_file(&draft.path);
                    self.note("message discarded");
                }
                None
            }
            ask @ (Quad::AskYes | Quad::AskNo) => Some(postpone_question(ask == Quad::AskYes)),
        }
    }

    /// mutt's `!`: run something with the display out of the way.
    pub fn ask_shell(&self) -> Ask {
        Ask::Line {
            label: "Shell command: ".into(),
            prefill: String::new(),
            wants: Wants::Command,
            what: LineAsk::Shell,
        }
    }

    /// Ctrl+Z: ask to be put in the background. A front end that
    /// cannot be suspended simply does not honour it.
    pub fn request_suspend(&mut self) {
        self.requests.push_back(Request::Suspend);
    }

    /// Hand back an answer. The next question, when there is one.
    pub fn answer(&mut self, answer: Answer<'_>) -> Option<Ask> {
        match answer {
            Answer::Line(what, input) => self.answer_line(what, input),
            Answer::Key(what, key) => self.answer_key(what, key),
        }
    }

    fn answer_line(&mut self, what: LineAsk, input: &str) -> Option<Ask> {
        match what {
            LineAsk::Limit => {
                self.set_limit(input);
                None
            }
            LineAsk::Search { back } => {
                self.search_rev = back;
                if !input.is_empty() {
                    match self.compile_search(input) {
                        Ok(patterns) => {
                            let redo = input.to_string();
                            if !self.body_terms_ready(
                                &patterns,
                                Box::new(move |session| {
                                    session.answer(Answer::Line(LineAsk::Search { back }, &redo));
                                }),
                            ) {
                                return None;
                            }
                            self.last_search = Some(patterns);
                        }
                        Err(err) => {
                            self.error(format!("bad pattern: {err}"));
                            return None;
                        }
                    }
                }
                self.search_next();
                None
            }
            LineAsk::Pattern { op } => {
                self.apply_pattern(input, op);
                None
            }
            LineAsk::CopyTo { op, tagged, form } => {
                let input = self.expand_folder(input);
                // mutt's $confirmappend: adding to a mailbox that is
                // already there is worth a question.
                if self.config.mail.confirmappend && mailbox_exists(&input) {
                    return Some(Ask::key(
                        format!("Append messages to {input}?"),
                        "(y/n): ",
                        KeyAsk::AppendConfirm {
                            input,
                            op,
                            tagged,
                            form,
                        },
                    ));
                }
                self.copy_message(&input, op, tagged, form);
                None
            }
            LineAsk::Pipe { tagged } => {
                self.pipe_message(input, tagged);
                None
            }
            LineAsk::AliasNick { offer, addr } => {
                let nick = input.trim();
                if nick.is_empty() {
                    return None;
                }
                if !self.alias_nick_free(nick) {
                    return None;
                }
                match addr {
                    Some(addr) => {
                        self.create_alias(nick, &addr);
                        None
                    }
                    None => Some(Ask::Line {
                        label: "Address: ".into(),
                        prefill: offer.first().cloned().unwrap_or_default(),
                        wants: Wants::Address,
                        what: LineAsk::AliasAddress {
                            nick: Some(nick.to_string()),
                            offer,
                        },
                    }),
                }
            }
            LineAsk::AliasAddress { nick, .. } => {
                let addr = input.trim();
                if addr.is_empty() {
                    return None;
                }
                if rmut_core::compose::addresses(addr).is_empty() {
                    self.error(format!("not an address: {addr}"));
                    return None;
                }
                match nick {
                    Some(nick) => {
                        self.create_alias(&nick, addr);
                        None
                    }
                    None => Some(Ask::Line {
                        label: "Alias as: ".into(),
                        prefill: rmut_core::alias::nick_for(addr),
                        wants: Wants::Other,
                        what: LineAsk::AliasNick {
                            offer: Vec::new(),
                            addr: Some(addr.to_string()),
                        },
                    }),
                }
            }
            LineAsk::EditLabel { tagged } => {
                self.edit_label(input, tagged);
                None
            }
            LineAsk::EditHeader { name } => {
                let value = match name.as_str() {
                    "Subject" => input.to_string(),
                    _ => rmut_core::alias::expand(
                        input,
                        &rmut_core::alias::load(self.config.mail.alias_file.as_deref()),
                    ),
                };
                self.set_draft_header(&name, &value);
                None
            }
            LineAsk::Shell => {
                // Empty is mutt's bare `!`: an interactive $shell.
                {
                    self.requests.push_back(Request::Shell(input.to_string()));
                }
                None
            }
            LineAsk::EditFcc => {
                if let Some(draft) = self.draft_mut() {
                    draft.fcc = Some(input.trim().to_string());
                }
                None
            }
            LineAsk::AttachFile => {
                self.attach_file(input);
                None
            }
            LineAsk::AttachField { k, is_type } => {
                self.set_attach_field(k, input, is_type);
                None
            }
            LineAsk::RenameAttachment { k } => {
                let name = input.trim().to_string();
                self.edit_attachment(k, |a| {
                    // The file's own name is no override.
                    let own = a.path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    a.name = (!name.is_empty() && name != own).then(|| name.clone());
                });
                self.requests.push_back(Request::ShowDraft);
                None
            }
            LineAsk::NewMimeFile => {
                let path = input.trim().to_string();
                if path.is_empty() {
                    self.requests.push_back(Request::ShowDraft);
                    return None;
                }
                Some(Ask::Line {
                    label: "Content-Type: ".into(),
                    prefill: String::new(),
                    wants: Wants::Other,
                    what: LineAsk::NewMimeType { path },
                })
            }
            LineAsk::NewMimeType { path } => {
                self.new_mime(&path, input.trim());
                None
            }
            LineAsk::WriteFcc => {
                let mailbox = input.trim().to_string();
                if !mailbox.is_empty() {
                    self.write_draft_to(&mailbox);
                }
                self.requests.push_back(Request::ShowDraft);
                None
            }
            LineAsk::ComposeTo => self.answer_to(input),
            LineAsk::MailKey => self.start_mail_key(input),
            LineAsk::ComposeCc => self.answer_cc(input),
            LineAsk::ComposeBcc => self.answer_bcc(input),
            LineAsk::ComposeSubject => self.answer_subject(input),
            LineAsk::BounceTo { tagged } => {
                let to = rmut_core::alias::expand(
                    input,
                    &rmut_core::alias::load(self.config.mail.alias_file.as_deref()),
                );
                if to.trim().is_empty() {
                    self.note("no recipients, bounce cancelled");
                    return None;
                }
                Some(Ask::key(
                    match tagged {
                        true => format!("Bounce{} to {to}?", self.how_many(true)),
                        false => format!("Bounce message to {to}?"),
                    },
                    "(y/n): ",
                    KeyAsk::BounceConfirm { to, tagged },
                ))
            }
            LineAsk::MarkMessage { msg_id } => {
                let stroke = input.trim();
                if stroke.is_empty() {
                    return None;
                }
                // The id without its brackets (a `<` would read as a
                // key name in the sequence), regex-quoted for ~i.
                let id: String = msg_id
                    .trim_matches(|c| c == '<' || c == '>')
                    .chars()
                    .flat_map(|c| match c {
                        '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^'
                        | '$' | '\\' => vec!['\\', c],
                        c => vec![c],
                    })
                    .collect();
                self.requests
                    .push_back(Request::Command(rmut_core::command::Command::Macro {
                        menu: rmut_core::command::Menu::Index,
                        key: stroke.to_string(),
                        seq: format!("/~i {id}<enter>"),
                    }));
                self.note(format!("Message bound to {stroke}."));
                None
            }
        }
    }

    fn answer_key(&mut self, what: KeyAsk, key: Key) -> Option<Ask> {
        // Y and N are y and n, as in mutt (its yes/no is the locale's
        // ^[yY]), and Caps Lock does not call a question off. The
        // sort question alone reads case: uppercase sorts reversed.
        let key = match key {
            Key::Char(c) if !matches!(what, KeyAsk::Sort) => Key::Char(c.to_ascii_lowercase()),
            other => other,
        };
        match what {
            KeyAsk::Recall => match key {
                Key::Char('r') => {
                    self.requests
                        .push_back(Request::Front(crate::FrontOp::Recall));
                    None
                }
                Key::Char('n') => self.continue_setup(crate::ComposeKind::New, None, None),
                _ => None,
            },
            KeyAsk::AppendConfirm {
                input,
                op,
                tagged,
                form,
            } => {
                // ask-yes, like mutt's: Enter takes the yes.
                if matches!(key, Key::Char('y') | Key::Enter) {
                    self.copy_message(&input, op, tagged, form);
                }
                None
            }
            KeyAsk::QuitConfirm { .. } => {
                // mutt_yesorno: y, n or Enter answer, Esc and Ctrl+G
                // (Key::Other) stay, and any other key leaves the
                // question standing.
                let yes = match key {
                    Key::Char('y' | 'Y') => true,
                    Key::Char('n' | 'N') => false,
                    Key::Enter => self.quit_default,
                    Key::Char(_) => return Some(self.quit_question(self.quit_default)),
                    Key::Other => false,
                };
                match yes {
                    true => self.leave_now(),
                    false => None,
                }
            }
            KeyAsk::ReplyTo => match key {
                Key::Char('y') | Key::Enter => self.answer_reply_to(true),
                Key::Char('n') => self.answer_reply_to(false),
                _ => {
                    self.cancel_setup();
                    self.note("reply cancelled");
                    None
                }
            },
            KeyAsk::Security { .. } => {
                let opportunistic = self.config.pgp.opportunistic_encrypt;
                if let Some(draft) = self.draft_mut() {
                    let chosen = match key {
                        Key::Char('e') => Some(Security::Encrypt),
                        Key::Char('s') => Some(Security::Sign),
                        Key::Char('b') => Some(Security::Both),
                        Key::Char('c') => Some(Security::None),
                        _ => None,
                    };
                    // A choice made by hand takes over from the
                    // opportunistic one; o hands it back.
                    if let Some(chosen) = chosen {
                        draft.security = chosen;
                        draft.opportunistic = false;
                    } else if key == Key::Char('o') && opportunistic {
                        draft.opportunistic = true;
                    }
                }
                self.opportunistic_encrypt();
                None
            }
            KeyAsk::PostponeAsk { default_yes } => {
                // mutt_yesorno: y, n or Enter answer, Esc and Ctrl+G
                // (Key::Other) go back to the menu, and any other
                // key leaves the question standing - a second q must
                // not quietly put the draft back.
                let postpone = match key {
                    Key::Char('y' | 'Y') => true,
                    Key::Char('n' | 'N') => false,
                    Key::Enter => default_yes,
                    Key::Char(_) => return Some(postpone_question(default_yes)),
                    Key::Other => {
                        self.requests.push_back(Request::ShowDraft);
                        return None;
                    }
                };
                if let Some(draft) = self.take_draft() {
                    if postpone {
                        self.postpone_draft(draft);
                    } else {
                        let _ = std::fs::remove_file(&draft.path);
                        self.note("message discarded");
                    }
                }
                None
            }
            KeyAsk::FccAttach { default_yes } => {
                let keep = match key {
                    Key::Char('y') => true,
                    Key::Char('n') => false,
                    Key::Enter => default_yes,
                    _ => {
                        self.note("not sent");
                        self.requests.push_back(Request::ShowDraft);
                        return None;
                    }
                };
                self.drafting.fcc_attach_answer = Some(keep);
                self.send_draft()
            }
            KeyAsk::ForwardDecrypt { default_yes } => {
                let decrypt = match key {
                    Key::Char('y') => true,
                    Key::Char('n') => false,
                    Key::Enter => default_yes,
                    _ => {
                        self.note("not sent");
                        self.requests.push_back(Request::ShowDraft);
                        return None;
                    }
                };
                self.drafting.forward_decrypt_answer = Some(decrypt);
                self.send_draft()
            }
            KeyAsk::NoAttach => match key {
                // ask-no: Enter goes back to the menu, where `a`
                // attaches the file that was forgotten.
                Key::Char('y') => {
                    self.confirm_attachment();
                    self.send_draft()
                }
                _ => {
                    self.note("not sent; a attaches a file");
                    self.requests.push_back(Request::ShowDraft);
                    None
                }
            },
            KeyAsk::Unreadable => match key {
                Key::Char('y') => {
                    self.confirm_unreadable();
                    self.send_draft()
                }
                _ => {
                    self.note("not sent; p changes the encryption");
                    self.requests.push_back(Request::ShowDraft);
                    None
                }
            },
            KeyAsk::DeleteParts { path, indices } => {
                if key == Key::Char('y') {
                    self.delete_parts(&path, &indices);
                }
                None
            }
            KeyAsk::NoSubject { default_yes } => match key {
                Key::Char('n') => self.answer_subject_kept(),
                Key::Char('y') => {
                    self.cancel_setup();
                    self.error("aborted (no subject)");
                    None
                }
                // ask-yes: Enter aborts, like mutt; ask-no keeps it.
                Key::Enter if !default_yes => self.answer_subject_kept(),
                _ => {
                    self.cancel_setup();
                    self.error("aborted (no subject)");
                    None
                }
            },
            KeyAsk::IncludeReply { default_yes } => match key {
                Key::Char('n') => self.answer_include(false),
                Key::Char('y') => self.answer_include(true),
                Key::Enter => self.answer_include(default_yes),
                _ => {
                    self.cancel_setup();
                    self.note("reply cancelled");
                    None
                }
            },
            KeyAsk::ForwardAttach => match key {
                // ask-yes: Enter takes the attachment.
                Key::Char('n') => self.answer_forward_attach(false),
                Key::Char('y') | Key::Enter => self.answer_forward_attach(true),
                _ => {
                    self.cancel_setup();
                    self.note("forward cancelled");
                    None
                }
            },
            KeyAsk::ForwardEdit { default_yes } => self.answer_forward_edit(match key {
                Key::Char('y') => Some(true),
                Key::Char('n') => Some(false),
                Key::Enter => Some(default_yes),
                _ => None,
            }),
            KeyAsk::BounceConfirm { to, tagged } => {
                if key == Key::Char('y') {
                    self.bounce_current(&to, tagged);
                }
                None
            }
            KeyAsk::PrintConfirm {
                tagged,
                default_yes,
            } => {
                if key == Key::Char('y') || (default_yes && key == Key::Enter) {
                    self.print_current(tagged);
                }
                None
            }
            KeyAsk::Purge { quit } => {
                // ask-yes, like mutt's $delete: Enter takes the yes.
                // n writes flag changes but keeps the messages marked
                // deleted; anything else calls the whole thing off,
                // including the quit that asked.
                if matches!(key, Key::Char('y') | Key::Char('n') | Key::Enter) {
                    self.sync(key != Key::Char('n'));
                    if quit {
                        self.requests.push_back(Request::Quit);
                    }
                }
                None
            }
            KeyAsk::ListAction { actions } => {
                let Key::Char(c) = key else {
                    return None;
                };
                let (name, url) = actions
                    .iter()
                    .find(|(name, _)| name.starts_with(c.to_ascii_uppercase()))?;
                match url {
                    None => self.error(format!("No list action available for {name}.")),
                    Some(url) if !url.to_ascii_lowercase().starts_with("mailto:") => {
                        self.error("List actions only support mailto: URIs. (Try a browser?)");
                    }
                    Some(url) => match rmut_core::mailto::parse(url) {
                        Some(mailto) => self.requests.push_back(Request::Mailto(mailto)),
                        None => self.error("Could not parse mailto: URI."),
                    },
                }
                None
            }
            KeyAsk::Sort => {
                let (sort, rev) = match key {
                    Key::Char('d') => (SortKey::Date, false),
                    Key::Char('D') => (SortKey::Date, true),
                    Key::Char('f') => (SortKey::From, false),
                    Key::Char('F') => (SortKey::From, true),
                    Key::Char('s') => (SortKey::Subject, false),
                    Key::Char('S') => (SortKey::Subject, true),
                    Key::Char('z') => (SortKey::Size, false),
                    Key::Char('Z') => (SortKey::Size, true),
                    Key::Char('t') | Key::Char('T') => (SortKey::Threads, false),
                    Key::Char('o') => (SortKey::To, false),
                    Key::Char('O') => (SortKey::To, true),
                    Key::Char('y') => (SortKey::Label, false),
                    Key::Char('Y') => (SortKey::Label, true),
                    Key::Char('u') => (SortKey::Unsorted, false),
                    Key::Char('U') => (SortKey::Unsorted, true),
                    _ => return None,
                };
                self.sort = sort;
                self.sort_rev = rev;
                self.apply_sort();
                self.note(format!(
                    "sorted by {}{}",
                    sort.name(),
                    if rev { " (reverse)" } else { "" }
                ));
                None
            }
        }
    }

    /// Anything the session wants the front end to do, oldest first.
    pub fn take_request(&mut self) -> Option<Request> {
        self.requests.pop_front()
    }

    /// mutt's `+x` / `=x`: a mailbox under $folder.
    pub(crate) fn expand_folder(&self, input: &str) -> String {
        rmut_core::config::expand_folder(input, self.config.mail.folder.as_deref())
    }

    /// The limit a front end sets as it is typed (the window's filter
    /// bar): no note when nothing matches, since the bar says so
    /// itself, and a bad pattern handed back with the limit left as it
    /// was. None lifts the limit.
    pub fn set_quick_limit(&mut self, input: Option<&str>) -> Result<(), String> {
        let keep = self.selected_path();
        self.quick_waiting = None;
        match input {
            None => self.limit = None,
            Some(input) => {
                let patterns = self.compile_search(input)?;
                let redo = input.to_string();
                if !self.body_terms_ready(
                    &patterns,
                    Box::new(move |session| {
                        // Only the limit still wanted: one asked for
                        // since, or an `l`, has taken its place.
                        if session.quick_waiting.as_ref() == Some(&redo) {
                            let _ = session.set_quick_limit(Some(&redo));
                        }
                    }),
                ) {
                    self.quick_waiting = Some(input.to_string());
                    return Ok(());
                }
                self.limit = Some((input.to_string(), patterns));
            }
        }
        self.rebuild_visible(keep);
        Ok(())
    }

    /// The limit pattern, or none of it when the answer is empty or
    /// mutt's "all".
    fn set_limit(&mut self, input: &str) {
        let keep = self.selected_path();
        self.quick_waiting = None;
        if input.is_empty() || input == "all" {
            self.limit = None;
        } else {
            match self.compile_search(input) {
                Ok(patterns) => {
                    let redo = input.to_string();
                    if !self.body_terms_ready(
                        &patterns,
                        Box::new(move |session| session.set_limit(&redo)),
                    ) {
                        return;
                    }
                    self.limit = Some((input.to_string(), patterns));
                }
                Err(err) => {
                    self.error(format!("bad pattern: {err}"));
                    return;
                }
            }
        }
        self.rebuild_visible(keep);
        if self.visible.is_empty() {
            self.note("no messages match the limit");
        }
    }
}
