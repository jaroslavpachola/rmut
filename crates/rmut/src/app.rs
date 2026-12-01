mod attach;
mod commands;
mod composing;
mod external;
mod folders;
mod pager;
mod prompt;
mod query;

use std::io::Write as _;
use std::mem;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use rmut_core::config::Config;
use rmut_core::notice::{Notice, NoticeSink};
use rmut_core::pattern::{self, Pattern};
use rmut_core::{alias, command, compose, maildir, message};
use rmut_front::{EscPrefix, KeyCode, KeyEvent, KeyModifiers};
use rmut_session::{
    Answer, Ask, AskKind, Compose, ComposeKind, FrontOp, Function, Key, Outcome, PageSpot, Request,
    Session, SidebarOp, Wants, default_from, draft_full, expand_tilde, pipe_to, write_draft,
};

use rmut_front::editor::{Complete, Edit, History, LineEdit, byte_at};
use rmut_front::files;
use rmut_front::style::rule_style;
use rmut_front::theme::Theme;
use rmut_front::{KeyPattern, Keymap, PagerAction, parse_key, parse_sequence, resolve_function};

/// neomutt's $abort_noattach_regex default: the words that make a
/// draft look like it should have carried a file.
pub struct Pager {
    pub view: message::MessageView,
    pub scroll: usize,
    pub full_headers: bool,
    /// mutt's toggle-quoted (`T`): quoted lines are dropped from the
    /// display while set.
    pub hide_quoted: bool,
    /// Set when this pager shows a single attachment part: the
    /// attachment menu to restore on q or paging past the end (mutt
    /// returns to the menu there, never to the next message).
    pub back: Option<Box<Mode>>,
    /// The view's rows, built once per layout rather than per frame.
    pub rows: rmut_front::pager::RowCache,
}

pub enum Mode {
    Index,
    Pager(Pager),
    /// Mutt's compose menu: the draft's headers and attachment list,
    /// reviewed between the editor and y (send).
    Compose {
        sel: usize,
    },
    Attach {
        msg_path: PathBuf,
        parts: Vec<message::Part>,
        sel: usize,
        /// Pager to return to when the menu was opened from there.
        back: Option<Pager>,
    },
    Folders {
        /// Paths or `imap:` specs (ready for `open_mailbox_spec`) with
        /// their new/unseen counts. A trailing `/` marks a plain
        /// directory (Enter descends); `..` goes up.
        dirs: Vec<(String, usize)>,
        sel: usize,
        /// Directory being browsed; None for the mailbox candidate
        /// list the browser opens with.
        root: Option<PathBuf>,
    },
    /// Picking one of several postponed drafts to recall.
    Postponed {
        drafts: Vec<(PathBuf, String)>,
        sel: usize,
    },
    /// query_command results (`Q`); Enter composes to the pick.
    Query {
        results: Vec<String>,
        sel: usize,
    },
    /// The message's links (`urls`): Enter opens one, y copies it.
    Urls {
        urls: Vec<String>,
        sel: usize,
        /// Pager to return to when the list was opened from there.
        back: Option<Pager>,
    },
    Help {
        lines: Vec<String>,
        scroll: usize,
    },
    /// mutt's file browser, opened from a file prompt: the prompt
    /// waits in here and comes back unless a pick answers it, and
    /// the menu it was opened over comes back after.
    Files {
        browser: files::Browser,
        prompt: Box<Prompt>,
        back: Box<Mode>,
    },
    /// What `$triage_command` made of the mailbox: its digest, and
    /// the marks it proposes, ticked off before they are applied.
    Triage {
        review: Box<rmut_front::triage::Review>,
    },
}

#[derive(Clone)]
pub enum LineKind {
    /// A question the session asked, carried back untouched when it
    /// is answered. `wants` is its hint about what the answer is, for
    /// the history bucket and Tab completion.
    Ask {
        what: AskKind,
        wants: Wants,
    },
    /// The pager's text search (`/` inside a message).
    PagerSearch,
    /// Folder browser: directory to list, and maildir to create.
    BrowseDir,
    CreateDir,
    /// Pipe the selected attachment part to a command.
    PipePart,
    /// The `Q` query menu's search term.
    Query,
    /// The notmuch query (`X`).
    Notmuch,
    /// The `:` prompt: one config command (mutt's enter-command).
    EnterCommand,
    ChangeDir,
    /// The same, opened read-only (mutt's Esc c).
    ChangeDirReadOnly,
    SavePart,
    /// The file browser's `c`: the directory to browse.
    FileChdir,
    /// Folder browser: the new name for the selected mailbox.
    RenameMailbox {
        from: String,
    },
}

impl LineKind {
    /// History bucket, mutt-style: one shared list per input class.
    /// The kinds whose answer names a mailbox, so `=x` / `+x` expand
    /// before anything reads it. Same list as the "mailbox" history
    /// bucket below.
    fn takes_mailbox(&self) -> bool {
        matches!(
            self,
            LineKind::ChangeDir
                | LineKind::ChangeDirReadOnly
                | LineKind::BrowseDir
                | LineKind::CreateDir
        )
    }

    /// The prompts whose answer is a path: Some(it takes several
    /// files) for these, where Tab completes against the disk and
    /// opens the file browser (mutt's MUTT_FILE).
    fn file_prompt(&self) -> Option<bool> {
        match self {
            LineKind::Ask {
                wants: Wants::File,
                what,
            } => Some(matches!(what, AskKind::AttachFile)),
            LineKind::SavePart | LineKind::FileChdir => Some(false),
            _ => None,
        }
    }

    fn history_bucket(&self) -> &'static str {
        match self {
            // A session question says what its answer is; the buckets
            // are the same ones the front end's own prompts use.
            LineKind::Ask { wants, .. } => match wants {
                Wants::Mailbox => "mailbox",
                Wants::Pattern => "pattern",
                Wants::Address => "address",
                Wants::Command => "command",
                Wants::File => "file",
                Wants::Other => "other",
            },
            LineKind::PagerSearch => "pattern",
            LineKind::ChangeDir
            | LineKind::ChangeDirReadOnly
            | LineKind::BrowseDir
            | LineKind::CreateDir => "mailbox",
            LineKind::SavePart | LineKind::FileChdir => "file",
            LineKind::RenameMailbox { .. } => "mailbox",
            LineKind::PipePart => "command",
            LineKind::Notmuch => "notmuch",
            LineKind::EnterCommand => "command",
            LineKind::Query => "other",
        }
    }
}

#[derive(Clone)]
pub enum KeyKind {
    /// A one-key question the session asked.
    Ask(AskKind),
    Recall,
    /// Confirm printing the selected attachment part.
    PrintPart,
    /// Confirm deleting the selected mailbox.
    DeleteMailbox {
        spec: String,
    },
}

pub enum Prompt {
    Line {
        label: String,
        /// The text and the cursor, edited by the shared line editor.
        edit: LineEdit,
        kind: LineKind,
    },
    Key {
        label: String,
        kind: KeyKind,
    },
}

impl Prompt {
    /// A line prompt with the cursor at the end of the prefill.
    fn line(label: impl Into<String>, buf: String, kind: LineKind) -> Prompt {
        Prompt::Line {
            label: label.into(),
            edit: LineEdit::new(buf),
            kind,
        }
    }
}

/// The sink the TUI installs in its session: mutt's message line says
/// one thing at a time, so the last notice is the only one worth
/// keeping. It is dropped on the next key, once the user has had
/// their chance to read it.
///
/// The app keeps it behind an `Arc<Mutex>` ([`MessageLine`]) and
/// hands the session a second handle, so both write to one line.
#[derive(Default)]
struct Line {
    latest: Option<Notice>,
}

/// A handle on it, so the app and the session it drives write to the
/// same line.
#[derive(Clone, Default)]
struct MessageLine(std::sync::Arc<std::sync::Mutex<Line>>);

impl NoticeSink for MessageLine {
    fn notice(&mut self, notice: Notice) {
        self.0.lock().unwrap().latest = Some(notice);
    }

    /// The terminal's bell, rung when the session says ($beep,
    /// $beep_new, read as they stand now).
    fn bell(&mut self) {
        use std::io::Write as _;
        let mut out = std::io::stdout();
        let _ = out.write_all(b"\x07");
        let _ = out.flush();
    }

    fn latest(&self) -> Option<&Notice> {
        // A lock cannot hand out a plain reference; the app reads
        // its own handle through `App::notice` instead, and the
        // session only ever writes through this one.
        None
    }

    fn clear(&mut self) {
        self.0.lock().unwrap().latest = None;
    }
}

pub struct App {
    /// The open mailbox and everything that can be done to it. The
    /// front end owns one and drives it; it owns nothing here.
    pub session: Session,
    pub index_offset: usize,
    pub mode: Mode,
    pub prompt: Option<Prompt>,
    /// The message line, written to from both sides.
    notices: MessageLine,
    /// The pager's text search, kept across messages so n/N carry
    /// over; the pager highlights its hits.
    pub(crate) pager_search: Option<pattern::Matcher>,
    /// mutt's search-toggle (`\`): hide the search highlighting
    /// without forgetting the pattern.
    pub(crate) pager_search_off: bool,
    /// Its raw text, prefilling the next Search for: prompt (mutt
    /// prefills from its searchbuf the same way).
    pub(crate) pager_search_text: String,
    /// Compiled `[[color_body]]` rules: regex + style, in config order.
    pub(crate) body_rules: Vec<(regex_lite::Regex, rmut_front::style::Style)>,
    /// Trouble from the send at exit, printed once the terminal is
    /// back (nobody would see a status line by then).
    pub exit_notes: Vec<String>,
    /// Width and content rows from the last key dispatch, for actions
    /// (prompt submissions) that arrive without a size at hand.
    view_size: (usize, usize),
    pub theme: Theme,
    pub keymap: Keymap,
    pending_editor: Option<Compose>,
    /// The URLs the last frame put on screen, for the OSC 8 overlay.
    pub screen_links: Vec<crate::ui::ScreenLink>,
    /// Message whose raw bytes go through $EDITOR next loop tick
    /// (mutt's edit function).
    pending_raw_edit: Option<PathBuf>,
    /// A plain file for the editor (mutt's new-mime made it); the
    /// compose menu comes back after.
    pending_file_edit: Option<PathBuf>,
    /// Address completion state at the To prompt (Tab cycles).
    complete: Option<Complete>,
    /// The file prompt's line as the last Tab left it: a Tab on it
    /// unchanged opens the file browser (mutt's enter.c tempbuf).
    file_tab: Option<String>,
    /// Where the file browser was left, where it opens next (mutt's
    /// LastFileDir).
    last_file_dir: Option<PathBuf>,
    /// Keys queued by a macro, consumed before real terminal input.
    pending_keys: std::collections::VecDeque<KeyEvent>,
    /// Prompt history per input class (newest first), for the session.
    history: History,
    /// Compiled `[[color_index]]` rules: (patterns, style patch); the
    /// first matching rule colors the line.
    pub index_rules: Vec<(Vec<Pattern>, rmut_front::style::Style)>,
    /// The left mailbox pane: (spec, new/unseen count) entries.
    pub sidebar: Vec<(String, usize)>,
    pub sidebar_sel: usize,
    /// Which entry is the open mailbox (for its > marker).
    pub sidebar_open: Option<usize>,
    pub sidebar_visible: bool,
    /// Ctrl+L: clear and repaint before the next draw.
    redraw: bool,
    /// mutt's what-key: every key is described instead of run, until
    /// Ctrl+G.
    what_key: bool,
    /// `!`: a shell command to run with the TUI stood down.
    pending_shell: Option<String>,
    /// Ctrl+Z: stop, and pick the terminal back up on SIGCONT.
    pending_suspend: bool,
    /// A triage answer that came in while a menu or prompt was up:
    /// shown once the index or the pager is back.
    triage_waiting: Option<Box<rmut_session::Triage>>,
    /// `;` was pressed: the next flag operation applies to tagged messages.
    tag_next: bool,
    /// mutt's number entry: digits typed in the index accumulate here
    /// until Enter jumps to that message.
    jump_buffer: String,
    /// An Esc typed in the index, pager or compose menu, waiting for
    /// the key that makes it mutt's `Esc x`.
    esc: EscPrefix,
    /// mutt's $ts_enabled: the last terminal title written, so it is
    /// only re-sent when it changes.
    last_title: String,
    quit: bool,
}

impl App {
    /// mutt's $wrap: the effective text width inside `width` columns
    /// (positive = wrap there, negative = a right margin).
    pub(crate) fn pager_wrap(&self, width: usize) -> usize {
        rmut_front::status::pager_wrap(&self.session.config, width)
    }
}

/// Everything the running app derives from [`Config`]: compiled rules,
/// the theme, and the key tables. Kept in one place so `:` commands can
/// rebuild it after changing the config, exactly as startup built it.
struct Derived {
    theme: Theme,
    keymap: Keymap,
    index_rules: Vec<(Vec<Pattern>, rmut_front::style::Style)>,
    body_rules: Vec<(regex_lite::Regex, rmut_front::style::Style)>,
}

impl Derived {
    /// Compile the config, collecting warnings for anything unusable
    /// (a bad pattern, an unknown color) rather than failing.
    fn from_config(config: &Config) -> (Derived, Vec<String>) {
        let (theme, mut warnings) = Theme::from_config(config);
        let (keymap, key_warnings) = Keymap::with_config(
            &config.keys.index,
            &config.keys.pager,
            &config.macros.index,
            &config.macros.pager,
        );
        warnings.extend(key_warnings);
        // Compile [[color_index]] rules; broken ones warn and drop.
        let mut index_rules = Vec::new();
        for rule in &config.color_index {
            let patterns = match pattern::parse(&rule.pattern) {
                Ok(p) => p,
                Err(err) => {
                    warnings.push(format!("bad color_index pattern {:?}: {err}", rule.pattern));
                    continue;
                }
            };
            let style = rule_style(rule, "color_index", &mut warnings);
            index_rules.push((patterns, style));
        }
        // Compile [[color_body]] rules (plain regexes) the same way.
        let mut body_rules = Vec::new();
        for rule in &config.color_body {
            let re = match regex_lite::Regex::new(&rule.pattern) {
                Ok(re) => re,
                Err(err) => {
                    warnings.push(format!("bad color_body regex {:?}: {err}", rule.pattern));
                    continue;
                }
            };
            let style = rule_style(rule, "color_body", &mut warnings);
            body_rules.push((re, style));
        }
        (
            Derived {
                theme,
                keymap,
                index_rules,
                body_rules,
            },
            warnings,
        )
    }
}

impl App {
    /// Wrap an open session in a front end: the menus, the key
    /// tables, the theme and everything else that only matters
    /// because there is a screen.
    pub fn new(session: Session, mut warnings: Vec<String>) -> Self {
        let (derived, config_warnings) = Derived::from_config(&session.config);
        let Derived {
            theme,
            keymap,
            index_rules,
            body_rules,
        } = derived;
        // The config's own complaints come first: they are about the
        // setup, and the session's are about this mailbox.
        let mut all = config_warnings;
        all.append(&mut warnings);
        let sidebar_visible = session.config.sidebar.visible;
        let notices = MessageLine::default();
        let mut app = App {
            session,
            index_offset: 0,
            mode: Mode::Index,
            prompt: None,
            notices: notices.clone(),
            pager_search: None,
            pager_search_off: false,
            pager_search_text: String::new(),
            body_rules,
            exit_notes: Vec::new(),
            view_size: (80, 24),
            theme,
            keymap,
            pending_editor: None,
            screen_links: Vec::new(),
            pending_raw_edit: None,
            complete: None,
            file_tab: None,
            last_file_dir: None,
            pending_keys: std::collections::VecDeque::new(),
            history: History::default(),
            index_rules,
            sidebar: Vec::new(),
            sidebar_sel: 0,
            sidebar_open: None,
            sidebar_visible,
            redraw: false,
            what_key: false,
            pending_shell: None,
            pending_file_edit: None,
            pending_suspend: false,
            triage_waiting: None,
            tag_next: false,
            jump_buffer: String::new(),
            esc: EscPrefix::default(),
            last_title: String::new(),
            quit: false,
        };
        app.session.install_notices(Box::new(notices));
        app.load_history();
        if !all.is_empty() {
            app.note(all.join("; "));
        }
        app
    }

    /// A question's answer, with mutt's pager-resolve on top: when
    /// the finished answer moved the selection while a message pager
    /// is open (a save's advance), the pager follows it, as mutt's
    /// pager turns a save into next-undeleted (pager.c OP_SAVE:
    /// `rc = OP_MAIN_NEXT_UNDELETED`).
    fn answer_ask(&mut self, what: AskKind, answer: Answer) {
        let before = self.session.selected_path();
        let next = self.session.answer(what, answer);
        self.open_ask(next);
        self.leave_compose_without_draft();
        if self.prompt.is_none() && matches!(&self.mode, Mode::Pager(p) if p.back.is_none()) {
            if self.session.selected_path() != before {
                self.open_selected();
            } else if self
                .session
                .visible
                .get(self.session.sel)
                .is_some_and(|&i| self.session.msgs[i].env.file.flags.deleted)
            {
                // The save's advance had nowhere to go: mutt's pager
                // fires next-undeleted, which on the last message
                // falls out to the index (curs_main.c in_pager break),
                // exactly as the pager's own delete already does.
                self.mode = Mode::Index;
            }
        }
    }

    /// The compose menu with its draft gone (postponed, discarded)
    /// gives way to the index.
    fn leave_compose_without_draft(&mut self) {
        if matches!(self.mode, Mode::Compose { .. }) && self.session.draft().is_none() {
            self.mode = Mode::Index;
        }
    }

    /// Put a session's question on the message line, and carry out
    /// anything it asked the front end to do.
    fn open_ask(&mut self, ask: Option<Ask>) {
        match ask {
            Some(Ask::Line {
                label,
                prefill,
                wants,
                what,
            }) => {
                self.prompt = Some(Prompt::line(label, prefill, LineKind::Ask { what, wants }));
            }
            Some(Ask::Key { label, what }) => {
                self.prompt = Some(Prompt::Key {
                    label,
                    kind: KeyKind::Ask(what),
                });
            }
            None => {}
        }
        self.run_requests_quietly();
    }

    /// What the session cannot do for itself. Hands back anything
    /// worth saying, for the caller to fold into its own report.
    fn run_requests(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        while let Some(request) = self.session.take_request() {
            match request {
                Request::Quit => self.quit = true,
                Request::ConfigChanged => warnings.extend(self.recompile_ui()),
                Request::Editor(compose) => self.pending_editor = Some(compose),
                Request::Shell(command) => self.pending_shell = Some(command),
                Request::Suspend => self.pending_suspend = true,
                Request::MailboxesChanged => self.refresh_sidebar(),
                Request::FoldersChanged => self.folders_changed(),
                Request::Opened(opened) => self.opened(opened),
                Request::ShowMessage(view) => {
                    self.mode = Mode::Pager(Pager {
                        view: *view,
                        scroll: 0,
                        full_headers: false,
                        hide_quoted: false,
                        back: None,
                        rows: Default::default(),
                    });
                }
                Request::ShowDraft => self.open_compose_menu(),
                Request::Mailto(mailto) => self.start_mailto(&mailto),
                Request::EditFile(path) => self.pending_file_edit = Some(path),
                Request::Triage(triage) => {
                    self.triage_waiting = Some(triage);
                    self.show_triage_when_free();
                }
                Request::Command(cmd) => {
                    // The keymap is a snapshot of the key tables, so
                    // whatever moves them has to rebuild it. A typed
                    // `:bind` is followed by a ConfigChanged that
                    // would, but mark-message (~) arrives as a macro
                    // on its own.
                    let rebind = matches!(
                        &cmd,
                        command::Command::Bind { .. } | command::Command::Macro { .. }
                    );
                    let outcome = match &cmd {
                        command::Command::Push(seq) => self.push_command(seq),
                        command::Command::Exec(function) => self.exec_command(function),
                        _ => self.bind_command(&cmd),
                    };
                    match outcome {
                        Ok(text) => {
                            warnings.extend(text);
                            if rebind {
                                warnings.extend(self.recompile_ui());
                            }
                        }
                        Err(err) => self.error(err),
                    }
                }
            }
        }
        warnings
    }

    /// Honour whatever the session asked for, saying nothing: for
    /// the callers that have no report to fold warnings into.
    fn run_requests_quietly(&mut self) {
        let warnings = self.run_requests();
        if !warnings.is_empty() {
            self.error(warnings.join("; "));
        }
    }

    /// One of the draft's headers, edited from the compose menu.
    fn ask_header(&mut self, name: &str) {
        let ask = self.session.ask_header(name);
        self.open_ask(ask);
    }

    /// mutt asks before a new message when there are postponed
    /// drafts, since recalling one is a menu rather than an answer.
    fn start_compose(&mut self, kind: ComposeKind) {
        if kind == ComposeKind::New && self.session.has_postponed() {
            // mutt's $recall: no never offers, yes recalls the newest
            // outright, ask (the default) puts the choice up.
            match self
                .session
                .config
                .mail
                .recall
                .as_deref()
                .unwrap_or("ask-yes")
                .trim()
                .to_lowercase()
                .as_str()
            {
                "no" => {}
                "yes" => {
                    self.recall_postponed();
                    return;
                }
                _ => {
                    self.prompt = Some(Prompt::Key {
                        label: "(n)ew message or (r)ecall postponed? ".into(),
                        kind: KeyKind::Recall,
                    });
                    return;
                }
            }
        }
        let ask = self.session.start_compose(kind);
        self.open_ask(ask);
    }

    /// Something worth saying that is not a complaint.
    pub(crate) fn note(&mut self, msg: impl Into<String>) {
        self.session.note(msg);
    }

    /// mutt's $ts_enabled: set the terminal title from
    /// $ts_status_format when it changes.
    fn update_title(&mut self, rows: usize) {
        if !self.session.config.ui.set_title.unwrap_or(false) {
            return;
        }
        // Controls out: the title goes to the terminal inside an escape
        // sequence, and a folder name (a server's, on IMAP) could end
        // it early and start one of its own.
        let title: String = rmut_front::status::index_title(&self.session, self.index_offset, rows)
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if title == self.last_title {
            return;
        }
        self.last_title = title.clone();
        use ratatui::crossterm::{execute, terminal::SetTitle};
        let _ = execute!(std::io::stdout(), SetTitle(title));
    }

    /// mutt's number entry: jump to the message with this 1-based
    /// index (as `%C` shows it), if it is in the current limit.
    fn jump_to_number(&mut self, buf: &str) {
        match buf.parse::<usize>() {
            Ok(n) if n >= 1 && n <= self.session.visible.len() => {
                self.session.select(n - 1);
                self.note("");
            }
            _ => self.error(format!("no message {buf}")),
        }
    }

    /// mutt's display-address (@): the full From header of the
    /// selected message on the message line.
    fn error(&mut self, msg: impl Into<String>) {
        self.session.error(msg);
    }

    /// The last thing said, for the message line and for the callers
    /// that only speak up when nothing else has.
    pub(crate) fn notice(&self) -> Option<Notice> {
        self.notices.0.lock().unwrap().latest.clone()
    }

    fn clear_notice(&mut self) {
        self.session.clear_notice();
    }

    /// Open a mailbox by spec: an `imap:account[/folder]` string (the
    /// folder is mirrored into a cache maildir) or a local path.
    pub fn open_spec(spec: &str, config: Config) -> Result<Self> {
        let (session, warnings) = Session::open_spec(spec, config, Box::new(progress))?;
        let mut app = App::new(session, warnings);
        app.refresh_sidebar();
        // A huge IMAP folder mirrors its tail in the background.
        app.session.maybe_backfill();
        Ok(app)
    }

    pub fn run(&mut self, mut terminal: DefaultTerminal) -> Result<()> {
        if let Err(err) = rmut_front::signals::install() {
            self.error(format!("SIGTERM and SIGHUP not caught: {err}"));
        }
        // The way out runs however the loop ended: an error there (a
        // terminal that went away) must not cost the held mail.
        let result = self.run_loop(&mut terminal);
        // Whatever is still inside its $undo_send window goes out now:
        // quitting is not cancelling.
        self.exit_notes.extend(self.session.flush_on_exit());
        self.save_history();
        // A terminal that hung up is not dropped: its Drop shows the
        // cursor again and reports failing with eprintln, which panics
        // on the dead terminal, and the panic hook writes to it too.
        if rmut_front::signals::hung_up() {
            std::mem::forget(terminal);
        }
        result
    }

    fn run_loop(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        let poll_every = self.session.config.mail.poll_interval();
        let mut last_poll = Instant::now();
        while !self.quit {
            // SIGTERM or SIGHUP: leave the way q does.
            if rmut_front::signals::caught() {
                break;
            }
            if PROGRESS_DIRTY.swap(false, std::sync::atomic::Ordering::Relaxed)
                || mem::take(&mut self.redraw)
            {
                terminal.clear()?;
            }
            self.session.sync_message_hooks();
            // Whatever the connection has finished carries on here,
            // between frames, rather than in the middle of a key.
            self.session.poll_network();
            self.session.tick_outbox();
            // A send that failed hands its draft back, and the hooks
            // may have asked for something too.
            self.run_requests_quietly();
            self.show_triage_when_free();
            let done = terminal.draw(|frame| crate::ui::draw(frame, self))?;
            // [ui] hyperlinks: the URLs on screen, clickable.
            if self.session.config.ui.hyperlinks.unwrap_or(true) && !self.screen_links.is_empty() {
                let linked = crate::ui::link_cells(done.buffer, &self.screen_links);
                crate::ui::write_hyperlinks(terminal.backend_mut(), &linked)?;
            }
            self.update_title(terminal.size().map(|s| s.height as usize).unwrap_or(0));
            // Macro-queued keys run first, without waiting for input,
            // unless a mailbox is on its way in: they are for that one.
            let holding = self.session.holding();
            let queued = if holding {
                None
            } else {
                self.pending_keys.pop_front()
            };
            let key = match queued {
                Some(key) => Some(key),
                None if holding => {
                    // Typed ahead, kept for the mailbox that is
                    // coming; Ctrl+G alone goes through, to give up.
                    if poll_input(30)?
                        && let Event::Key(key) = event::read()?
                        && key.kind == KeyEventKind::Press
                    {
                        let key = front_key(key);
                        if is_ctrl(&key) && key.code == KeyCode::Char('g') {
                            self.session.abort_network();
                        } else {
                            self.pending_keys.push_back(key);
                        }
                    }
                    None
                }
                None => {
                    // A network answer lands in a channel nothing
                    // wakes this loop for; while one is due, look
                    // often rather than sleeping a whole second on it.
                    let wait = if self.session.busy().is_some() {
                        30
                    } else {
                        1000
                    };
                    if poll_input(wait)?
                        && let Event::Key(key) = event::read()?
                        && key.kind == KeyEventKind::Press
                    {
                        Some(front_key(key))
                    } else {
                        None
                    }
                }
            };
            if let Some(key) = key {
                let size = terminal.size()?;
                self.clear_notice();
                self.handle_key(key, size.width as usize, size.height as usize);
            }
            // The IDLE watcher makes server changes show up within a
            // loop tick instead of waiting out the poll interval.
            let idle_kick = self.session.idle_kick();
            if idle_kick || last_poll.elapsed() >= poll_every {
                last_poll = Instant::now();
                self.check_new_mail();
            }
            if let Some(compose) = self.pending_editor.take() {
                self.edit_draft(terminal, compose);
            }
            if let Some(path) = self.pending_raw_edit.take() {
                self.edit_raw(terminal, path);
            }
            if let Some(path) = self.pending_file_edit.take() {
                self.edit_file(terminal, &path);
            }
            if let Some(command) = self.pending_shell.take() {
                self.run_shell(terminal, &command);
            }
            if mem::take(&mut self.pending_suspend) {
                self.suspend(terminal);
            }
        }
        Ok(())
    }

    fn handle_key(&mut self, key: KeyEvent, width: usize, height: usize) {
        let page = crate::ui::content_rows(&self.session.config, height);
        self.view_size = (width, page);
        // mutt's Ctrl+G: whatever the connection is doing, stop. It
        // comes before every menu, since the point of it is to get
        // out of something that is taking too long.
        if is_ctrl(&key) && key.code == KeyCode::Char('g') && self.session.busy().is_some() {
            self.session.abort_network();
            return;
        }
        // mutt's what-key: keys are named, not run, until Ctrl+G.
        if self.what_key {
            if is_ctrl(&key) && key.code == KeyCode::Char('g') {
                self.what_key = false;
                self.clear_notice();
            } else {
                self.note(describe_key(&key));
            }
            return;
        }
        // Ctrl+L repaints from the menus that have no keymap of their
        // own; the index and pager route it through theirs, so it can
        // be rebound there.
        if is_ctrl(&key)
            && key.code == KeyCode::Char('l')
            && self.prompt.is_none()
            && !matches!(self.mode, Mode::Index | Mode::Pager(_))
        {
            self.redraw = true;
            return;
        }
        // mutt's Esc prefix, in the menus whose keymaps hold Alt keys;
        // a run of digits in the index still ends on a plain Esc.
        let key = if self.prompt.is_none()
            && matches!(
                self.mode,
                Mode::Index | Mode::Pager(_) | Mode::Compose { .. }
            )
            && (self.jump_buffer.is_empty() || self.esc.is_pending())
        {
            match self.esc.apply(key) {
                Some(key) => key,
                None => return,
            }
        } else {
            self.esc.clear();
            key
        };
        if self.prompt.is_some() {
            self.handle_prompt_key(key);
        } else if matches!(self.mode, Mode::Index) {
            self.handle_index_key(key, page);
        } else if matches!(self.mode, Mode::Pager(_)) {
            self.handle_pager_key(key, width, page);
        } else if matches!(self.mode, Mode::Compose { .. }) {
            self.handle_compose_key(key);
        } else if matches!(self.mode, Mode::Attach { .. }) {
            self.handle_attach_key(key);
        } else if matches!(self.mode, Mode::Help { .. }) {
            self.handle_help_key(key, page);
        } else if matches!(self.mode, Mode::Postponed { .. }) {
            self.handle_postponed_key(key);
        } else if matches!(self.mode, Mode::Query { .. }) {
            self.handle_query_key(key);
        } else if matches!(self.mode, Mode::Urls { .. }) {
            self.handle_urls_key(key);
        } else if matches!(self.mode, Mode::Files { .. }) {
            self.handle_files_key(key, page);
        } else if matches!(self.mode, Mode::Triage { .. }) {
            self.handle_triage_key(key, page);
        } else {
            self.handle_folders_key(key);
        }
    }

    // ---- new-mail detection ----

    /// The session's check. The server half runs on the connection's
    /// thread, so this returns at once and the sidebar is redrawn
    /// when the counts have really moved.
    fn check_new_mail(&mut self) {
        self.session.check_new_mail();
        self.run_requests_quietly();
    }

    /// Rebuild the sidebar entries: the configured mailboxes with
    /// their new/unseen counts (local: new/ scan; the open account's
    /// IMAP folders: STATUS), the open mailbox always included.
    fn refresh_sidebar(&mut self) {
        if !self.sidebar_visible {
            return;
        }
        let keep = self.sidebar.get(self.sidebar_sel).map(|e| e.0.clone());
        let mut entries: Vec<(String, usize)> = Vec::new();
        for spec in self.session.config.mail.mailboxes.clone() {
            let count = self.session.unseen_count(&spec);
            entries.push((spec, count));
        }
        let (title, dir) = (self.session.title.clone(), self.session.dir.clone());
        let open = |e: &(String, usize)| e.0 == title || expand_tilde(&e.0) == dir;
        if !entries.iter().any(&open) {
            entries.insert(0, (self.session.title.clone(), self.session.new_count()));
        }
        self.sidebar_open = entries.iter().position(&open);
        self.sidebar_sel = keep
            .and_then(|k| entries.iter().position(|e| e.0 == k))
            .or(self.sidebar_open)
            .unwrap_or(0);
        self.sidebar = entries;
    }

    // ---- help ----

    fn handle_index_key(&mut self, key: KeyEvent, page: usize) {
        if let Some(seq) = self.keymap.lookup_index_macro(&key) {
            self.replay(seq.to_vec());
            return;
        }
        // mutt's number entry: a run of digits then Enter jumps to
        // that message; any other key ends the run and is handled as
        // usual (Esc just cancels it).
        if let KeyCode::Char(c) = key.code
            && c.is_ascii_digit()
            && key.modifiers.is_empty()
        {
            self.jump_buffer.push(c);
            self.note(format!("Jump to message: {}", self.jump_buffer));
            return;
        }
        if !self.jump_buffer.is_empty() {
            let buf = std::mem::take(&mut self.jump_buffer);
            match key.code {
                KeyCode::Enter => {
                    self.jump_to_number(&buf);
                    return;
                }
                KeyCode::Esc => {
                    self.note("");
                    return;
                }
                _ => {}
            }
        }
        let Some(action) = self.keymap.lookup_index(&key) else {
            self.tag_next = false;
            return;
        };
        let apply_tagged = mem::take(&mut self.tag_next);
        self.run_index_action(action, apply_tagged, page);
    }

    /// One index function, however it arrived: a key, a macro
    /// replay, a `:exec`. The session does the mail half and hands
    /// back what only a front end can do.
    fn run_index_action(&mut self, action: Function, apply_tagged: bool, page: usize) {
        if apply_tagged && !action.takes_tagged() {
            self.error(format!("{} does not take the tagged set", action.name()));
            return;
        }
        match self.session.run_function(action, apply_tagged, page) {
            Outcome::Done => self.run_requests_quietly(),
            Outcome::Ask(ask) => self.open_ask(Some(ask)),
            Outcome::Front(op) => self.run_front_op(op, page),
        }
    }

    /// The half of an index function that needs a screen.
    /// Every `FrontOp` has an arm here, and the lint keeps it so: a
    /// new one fails this build until the front end says what it
    /// does with it.
    #[deny(clippy::wildcard_enum_match_arm)]
    fn run_front_op(&mut self, op: FrontOp, page: usize) {
        match op {
            FrontOp::Exit => self.quit = true,
            FrontOp::OpenSelected => self.open_selected(),
            FrontOp::Compose(kind) => self.start_compose(kind),
            FrontOp::Resend => self.resend_current(),
            FrontOp::RawEdit => self.start_raw_edit(),
            FrontOp::Attachments => self.open_attachments(),
            FrontOp::Folders => self.open_folder_browser(),
            FrontOp::CommandPrompt => self.open_command_prompt(),
            FrontOp::Help => self.open_help(),
            FrontOp::OpenMailbox(spec) => self.open_mailbox_spec(&spec),
            FrontOp::ErrorHistory(lines) => self.open_error_history(lines),
            FrontOp::WhatKey => self.start_what_key(),
            FrontOp::Redraw => self.redraw = true,
            FrontOp::Urls => self.open_urls(),
            FrontOp::CopyBody => {
                let copied = rmut_front::copy::selected_body(&mut self.session);
                self.copy_or_say(copied);
            }
            FrontOp::TagPrefix => self.tag_next = true,
            FrontOp::Query => {
                self.prompt = Some(Prompt::line("Query: ", String::new(), LineKind::Query));
            }
            FrontOp::Notmuch => {
                self.prompt = Some(Prompt::line(
                    "Notmuch query: ",
                    String::new(),
                    LineKind::Notmuch,
                ));
            }
            FrontOp::ChangeMailbox { read_only } => {
                self.prompt = Some(match read_only {
                    true => Prompt::line(
                        "Open mailbox read-only: ",
                        String::new(),
                        LineKind::ChangeDirReadOnly,
                    ),
                    false => Prompt::line(
                        "Open mailbox (Tab completes): ",
                        String::new(),
                        LineKind::ChangeDir,
                    ),
                });
            }
            FrontOp::PageMove(spot) => {
                let row = match spot {
                    PageSpot::Top => 0,
                    PageSpot::Middle => page.saturating_sub(1) / 2,
                    PageSpot::Bottom => page.saturating_sub(1),
                };
                self.session.select(self.index_offset + row);
            }
            FrontOp::Sidebar(SidebarOp::Toggle) => {
                self.sidebar_visible = !self.sidebar_visible;
                self.refresh_sidebar();
            }
            FrontOp::Sidebar(_) if !self.sidebar_visible => {
                self.note("the sidebar is hidden; B shows it")
            }
            FrontOp::Sidebar(SidebarOp::Next) => {
                if !self.sidebar.is_empty() {
                    self.sidebar_sel = (self.sidebar_sel + 1).min(self.sidebar.len() - 1);
                }
            }
            FrontOp::Sidebar(SidebarOp::Prev) => {
                self.sidebar_sel = self.sidebar_sel.saturating_sub(1);
            }
            FrontOp::Sidebar(SidebarOp::Open) => {
                if self.session.ready_to_leave()
                    && let Some((spec, _)) = self.sidebar.get(self.sidebar_sel).cloned()
                {
                    self.open_mailbox_spec(&spec);
                }
            }
        }
        self.run_requests_quietly();
    }

    // ---- pager ----

    fn open_selected(&mut self) {
        // Opening a message ends the pager search, like mutt (whose
        // compiled search is per pager session); the text stays as
        // the next prompt's prefill.
        self.pager_search = None;
        // The message may have to be fetched first, in which case the
        // pager opens when it lands.
        self.session.open_message();
        self.run_requests_quietly();
    }
}

/// How a compose-menu file is shown: through its `[filters]` command
/// (Enter), its mailcap viewer (V), or as text (Esc v).
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Filter,
    Mailcap,
    Text,
}

/// The terminal's key as the front-end vocabulary has it: the
/// codes rmut binds, the three modifiers it reads, nothing else.
/// Whether a key is waiting, within `ms`. A signal (SIGTERM, SIGHUP)
/// cuts the wait short; that is no key, and the loop looks why. (On
/// SIGHUP the handler also swaps stdin for an empty pipe: crossterm
/// 0.28 reads a hung-up terminal in a loop that never ends.)
fn poll_input(ms: u64) -> std::io::Result<bool> {
    let ready = match event::poll(Duration::from_millis(ms)) {
        Err(err) if err.kind() == std::io::ErrorKind::Interrupted => Ok(false),
        other => other,
    }?;
    Ok(ready && !rmut_front::signals::caught())
}

fn front_key(key: ratatui::crossterm::event::KeyEvent) -> KeyEvent {
    use ratatui::crossterm::event::{KeyCode as C, KeyModifiers as M};
    let code = match key.code {
        C::Char(c) => KeyCode::Char(c),
        C::Enter => KeyCode::Enter,
        C::Esc => KeyCode::Esc,
        C::Tab => KeyCode::Tab,
        C::Backspace => KeyCode::Backspace,
        C::Delete => KeyCode::Delete,
        C::Up => KeyCode::Up,
        C::Down => KeyCode::Down,
        C::Left => KeyCode::Left,
        C::Right => KeyCode::Right,
        C::PageUp => KeyCode::PageUp,
        C::PageDown => KeyCode::PageDown,
        C::Home => KeyCode::Home,
        C::End => KeyCode::End,
        _ => KeyCode::Other,
    };
    let mut mods = KeyModifiers::NONE;
    if key.modifiers.contains(M::SHIFT) {
        mods |= KeyModifiers::SHIFT;
    }
    if key.modifiers.contains(M::CONTROL) {
        mods |= KeyModifiers::CONTROL;
    }
    if key.modifiers.contains(M::ALT) {
        mods |= KeyModifiers::ALT;
    }
    KeyEvent::new(code, mods)
}

fn is_ctrl(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
}

/// mutt's what-key line: the key's name, and its byte value in octal
/// and decimal when it has one (mutt prints the curses code).
fn describe_key(key: &KeyEvent) -> String {
    let name = KeyPattern {
        code: key.code,
        mods: key.modifiers,
    }
    .display();
    let value = match key.code {
        KeyCode::Char(c) if is_ctrl(key) && c.is_ascii_alphabetic() => {
            Some(c.to_ascii_lowercase() as u32 - 96)
        }
        KeyCode::Char(c) if !is_ctrl(key) && !key.modifiers.contains(KeyModifiers::ALT) => {
            Some(c as u32)
        }
        KeyCode::Enter => Some(13),
        KeyCode::Esc => Some(27),
        KeyCode::Tab => Some(9),
        KeyCode::Backspace => Some(127),
        _ => None,
    };
    match value {
        Some(v) => format!("Char = {name}, Octal = {v:o}, Decimal = {v}"),
        None => format!("Char = {name}"),
    }
}

/// Set once the ratatui alternate screen is up: progress switches
/// from stderr lines (the initial open runs before ratatui::init) to
/// direct writes on the terminal's bottom row.
pub static TUI_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A progress line clobbered the bottom row behind ratatui's back;
/// the next draw must repaint everything.
static PROGRESS_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Transient "what am I doing" line for blocking IMAP work
/// (connecting, fetching flags/headers), so the UI never looks stuck.
pub fn progress(msg: &str) {
    use std::io::Write;
    use std::sync::atomic::Ordering;
    if TUI_ACTIVE.load(Ordering::Relaxed) {
        use ratatui::crossterm::{cursor, queue, style, terminal};
        let mut out = std::io::stdout();
        if let Ok((_, rows)) = terminal::size()
            && queue!(
                out,
                cursor::MoveTo(0, rows.saturating_sub(1)),
                terminal::Clear(terminal::ClearType::CurrentLine),
                style::Print(msg)
            )
            .is_ok()
        {
            let _ = out.flush();
            PROGRESS_DIRTY.store(true, Ordering::Relaxed);
        }
    } else {
        eprint!("\r\x1b[K{msg}");
    }
}

/// One `[filters]` command over a file on disk (compose menu view):
/// the file is its stdin, its stdout is the rendered text.
fn run_file_filter(command: &str, path: &Path) -> Result<String> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let out = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(std::process::Stdio::from(file))
        .output()
        .with_context(|| format!("running {command}"))?;
    anyhow::ensure!(out.status.success(), "{command} exited with {}", out.status);
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
