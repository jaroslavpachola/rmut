//! The window's half of rmut: a [`Session`] driven by the shared
//! keymap, with the modes a reader needs. Writing and sending are
//! in; a window minimizes rather than suspends, and says so.

mod attach;
mod composing;
mod external;
mod folders;
mod pager;
mod prefs;
mod prompt;
mod query;

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use eframe::egui;
use rmut_core::notice::{Notice, NoticeSink};
use rmut_core::pattern::Pattern;
use rmut_front::editor::{Complete, Edit, History, LineEdit, byte_at};
use rmut_front::files;
use rmut_front::pager::PagerStyle;
use rmut_front::status;
use rmut_front::style::{Style, rule_style};
use rmut_front::theme::Theme;
use rmut_front::{
    KeyCode, KeyEvent, Keymap, PagerAction, parse_key, parse_sequence, resolve_function,
};
use rmut_session::{
    Answer, Ask, AskKind, Compose, ComposeKind, FrontOp, Function, Key, Outcome, PageSpot, Request,
    Session, SidebarOp, Wants, default_from, draft_full, header_value, write_draft,
};

pub struct Pager {
    pub view: rmut_core::message::MessageView,
    pub scroll: usize,
    pub full_headers: bool,
    pub hide_quoted: bool,
    /// Set when this pager shows a single attachment part: the
    /// attachment menu to restore on q (mutt returns to the menu).
    pub back: Option<Box<Mode>>,
    /// The view's rows, built once per layout rather than per frame.
    pub rows: rmut_front::pager::RowCache,
    /// Select page (the right-click menu): the scroll the visible
    /// rows were selected at. Scrolling, a key or a click drops it.
    pub page_selected: Option<usize>,
    /// Where the right-click menu is open, if it is.
    pub menu: Option<eframe::egui::Pos2>,
}

pub enum Mode {
    Index,
    Pager(Pager),
    Help {
        lines: Vec<String>,
        scroll: usize,
    },
    Folders {
        dirs: Vec<(String, usize)>,
        sel: usize,
    },
    /// mutt's attachment menu (v).
    Attach {
        msg_path: std::path::PathBuf,
        parts: Vec<rmut_core::message::Part>,
        sel: usize,
        /// Pager to return to when the menu was opened from there.
        back: Option<Pager>,
    },
    /// An image part, decoded by egui's loaders.
    Image {
        uri: String,
        bytes: std::sync::Arc<[u8]>,
        back: Box<Mode>,
    },
    /// mutt's compose menu: the draft's headers and attachment list,
    /// reviewed between the editor and y (send).
    Compose {
        sel: usize,
    },
    /// Picking one of several postponed drafts to recall.
    Postponed {
        drafts: Vec<(std::path::PathBuf, String)>,
        sel: usize,
    },
    /// query_command results (Q); Enter composes to the pick.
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
    /// The built-in editor (`[gui] editor = "builtin"`): the same file
    /// contract as $EDITOR, in an egui text box.
    Edit {
        text: String,
        target: EditTarget,
    },
    /// Embedded Neovim (`[gui] editor = "nvim"`): the grid lives in
    /// [`Gui::nvim`], every key goes to it, :wq brings the flow back.
    NvimEdit,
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

/// One inline-drawable image: its loader URI and decoded bytes.
pub type PagerImage = (String, std::sync::Arc<[u8]>);

/// Which editor hosts a draft, from `[gui] editor`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    External,
    Builtin,
    Nvim,
}

/// What the built-in editor was editing, so Done knows where the
/// text goes - the mirror of [`PendingEdit`] minus the shell.
pub enum EditTarget {
    /// The draft: written back, then the compose menu.
    Draft(Compose),
    /// A plain file (new-mime); the compose menu returns.
    File(std::path::PathBuf),
    /// The message's own bytes; a change replaces the original.
    Raw {
        orig: std::path::PathBuf,
        original: String,
    },
}

/// What the terminal child that just closed was doing, so its end
/// picks the flow back up.
pub enum PendingEdit {
    /// $EDITOR on the draft: the compose menu comes back after.
    Draft(Compose),
    /// $EDITOR on a plain file (mutt's new-mime); the menu returns.
    File,
    /// mutt's `e`: the message's own bytes; a change replaces it.
    Raw {
        orig: std::path::PathBuf,
        temp: std::path::PathBuf,
        original: Vec<u8>,
    },
    /// A shell command; nothing to do but say it ended.
    Shell(String),
}

#[derive(Clone)]
pub enum LineKind {
    Ask {
        what: AskKind,
        wants: Wants,
    },
    /// Save the selected attachment part to this file.
    SavePart,
    /// The file browser's `c`: the directory to browse.
    FileChdir,
    /// Pipe the selected attachment part to this command.
    PipePart,
    ChangeDir {
        read_only: bool,
    },
    /// The pager's text search (`/` inside a message).
    PagerSearch,
    /// The `Q` query menu's search term.
    Query,
    /// The notmuch query (`X`).
    Notmuch,
    EnterCommand,
}

impl LineKind {
    /// The prompts whose answer is a path: Some(it takes several
    /// files) for these, where Tab completes against the disk and
    /// opens the file browser (mutt's MUTT_FILE).
    pub fn file_prompt(&self) -> Option<bool> {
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
            LineKind::Ask { wants, .. } => match wants {
                Wants::Mailbox => "mailbox",
                Wants::Pattern => "pattern",
                Wants::Address => "address",
                Wants::Command => "command",
                Wants::File => "file",
                Wants::Other => "other",
            },
            LineKind::ChangeDir { .. } => "mailbox",
            LineKind::PagerSearch => "pattern",
            LineKind::Query => "other",
            LineKind::Notmuch => "notmuch",
            LineKind::SavePart | LineKind::FileChdir => "file",
            LineKind::PipePart => "command",
            LineKind::EnterCommand => "command",
        }
    }
}

pub enum KeyKind {
    /// A one-key question the session asked.
    Ask(AskKind),
    /// Confirm printing the selected attachment part.
    PrintPart,
    /// mutt's $recall = ask: (n)ew message or (r)ecall postponed?
    Recall,
}

pub enum Prompt {
    Line {
        label: String,
        edit: LineEdit,
        kind: LineKind,
    },
    Key {
        label: String,
        kind: KeyKind,
    },
}

/// The message line, exactly the TUI's: one notice at a time, shared
/// between the app and its session.
#[derive(Default)]
struct LineState {
    latest: Option<Notice>,
}

#[derive(Clone, Default)]
struct MessageLine(std::sync::Arc<std::sync::Mutex<LineState>>);

impl NoticeSink for MessageLine {
    fn notice(&mut self, notice: Notice) {
        self.0.lock().unwrap().latest = Some(notice);
    }

    fn latest(&self) -> Option<&Notice> {
        None
    }

    fn clear(&mut self) {
        self.0.lock().unwrap().latest = None;
    }
}

pub struct Gui {
    pub session: Session,
    pub mode: Mode,
    pub prompt: Option<Prompt>,
    notices: MessageLine,
    pub theme: Theme,
    pub keymap: Keymap,
    pub index_rules: Vec<(Vec<Pattern>, Style)>,
    pub body_rules: Vec<(regex_lite::Regex, Style)>,
    pub index_offset: usize,
    pub sidebar: Vec<(String, usize)>,
    pub sidebar_sel: usize,
    pub sidebar_open: Option<usize>,
    pub sidebar_visible: bool,
    /// Rows and columns of the last content draw, for page motion.
    pub view_size: (usize, usize),
    history: History,
    pending_keys: VecDeque<KeyEvent>,
    tag_next: bool,
    what_key: bool,
    /// An Esc typed in the index, pager or compose menu, waiting for
    /// the key that makes it mutt's `Esc x`.
    esc: rmut_front::EscPrefix,
    /// The "not in the GUI yet" notices already said once.
    said: std::collections::HashSet<&'static str>,
    /// Keys were handled this frame, so the index recenters on the
    /// cursor; wheel scrolling moves the view without it.
    pub keys_this_frame: bool,
    /// Wheel remainder, in points, until a whole row is crossed.
    pub scroll_px: f32,
    /// The pager's text search, kept across messages so n/N carry
    /// over; the pager highlights its hits.
    pub pager_search: Option<rmut_core::pattern::Matcher>,
    /// mutt's search-toggle (`\`): hide the highlighting without
    /// forgetting the pattern.
    pub pager_search_off: bool,
    /// Its raw text, prefilling the next Search for: prompt.
    pager_search_text: String,
    /// Address completion state at a prompt (Tab cycles).
    complete: Option<Complete>,
    /// The file prompt's line as the last Tab left it: a Tab on it
    /// unchanged opens the file browser (mutt's enter.c tempbuf).
    file_tab: Option<String>,
    /// Where the file browser was left, where it opens next (mutt's
    /// LastFileDir).
    last_file_dir: Option<std::path::PathBuf>,
    /// The desktop's file chooser while it is up: its answer arrives
    /// here from the thread waiting on it.
    chooser: Option<std::sync::mpsc::Receiver<Result<crate::chooser::Chosen, String>>>,
    /// A triage answer that came in while a menu or prompt was up:
    /// shown once the index or the pager is back.
    triage_waiting: Option<Box<rmut_session::Triage>>,
    /// The zoom factor as last saved, so a change is written once.
    last_zoom: f32,
    /// The last new-mail text sent as a desktop notification.
    last_notified: String,
    /// How long the visible list was at the last draw, so an arrival
    /// below a view already showing the tail scrolls into sight.
    pub index_len: usize,
    /// A terminal child ($EDITOR, `!`) and what it was doing; keys
    /// wait until it closes.
    editing: Option<(std::process::Child, PendingEdit)>,
    /// Mailcap viewers on their way: a windowed one runs bare, a
    /// `needsterminal` one in the terminal, and neither holds the
    /// window's keys - mutt blocks on the viewer only because it
    /// has one terminal to share. The temp file, when the viewer
    /// got one, goes when it exits, as mutt unlinks after
    /// mutt_system.
    viewers: Vec<(std::process::Child, Option<std::path::PathBuf>)>,
    /// The About overlay is up.
    pub about: bool,
    /// The Preferences dialog and its half-edited values.
    pub prefs: Option<Prefs>,
    /// The open message's image parts, decoded once per message:
    /// the bytes of each image/* leaf, in leaf order (None where the
    /// decode failed). The path says which message they belong to.
    pager_images: Option<(std::path::PathBuf, Vec<Option<PagerImage>>)>,
    /// The last pager frame drew inline images, so the wheel may
    /// scroll past the text-row arithmetic to reach them.
    pub pager_drew_images: bool,
    /// This frame brought Ctrl+C (egui's Copy event, not a key): the
    /// pager's selected page goes to the clipboard.
    pub copy_event: bool,
    /// The embedded nvim and the flow its exit resumes.
    pub nvim: Option<(crate::nvim::Embedded, PendingEdit)>,
    /// The egui context, for waking the frame loop from threads.
    pub ctx: Option<eframe::egui::Context>,
    last_poll: Instant,
    pub quit: bool,
    /// rmut is a part of someone else's window, not a window of its
    /// own: see [`Gui::frame_hosted`].
    pub hosted: bool,
}

impl Gui {
    pub fn new(session: Session, mut warnings: Vec<String>, read_only: bool) -> Gui {
        let config = &session.config;
        let (theme, mut all) = Theme::from_config(&gui_colored(config));
        let (keymap, key_warnings) = Keymap::with_config(
            &config.keys.index,
            &config.keys.pager,
            &config.macros.index,
            &config.macros.pager,
        );
        all.extend(key_warnings);
        let mut index_rules = Vec::new();
        for rule in &config.color_index {
            match rmut_core::pattern::parse(&rule.pattern) {
                Ok(p) => index_rules.push((p, rule_style(rule, "color_index", &mut all))),
                Err(err) => all.push(format!("bad color_index pattern {:?}: {err}", rule.pattern)),
            }
        }
        let mut body_rules = Vec::new();
        for rule in &config.color_body {
            match regex_lite::Regex::new(&rule.pattern) {
                Ok(re) => body_rules.push((re, rule_style(rule, "color_body", &mut all))),
                Err(err) => all.push(format!("bad color_body regex {:?}: {err}", rule.pattern)),
            }
        }
        all.append(&mut warnings);
        let sidebar_visible = config.sidebar.visible;
        let notices = MessageLine::default();
        let mut gui = Gui {
            session,
            mode: Mode::Index,
            prompt: None,
            notices: notices.clone(),
            theme,
            keymap,
            index_rules,
            body_rules,
            index_offset: 0,
            sidebar: Vec::new(),
            sidebar_sel: 0,
            sidebar_open: None,
            sidebar_visible,
            view_size: (24, 80),
            history: History::default(),
            pending_keys: VecDeque::new(),
            tag_next: false,
            what_key: false,
            esc: rmut_front::EscPrefix::default(),
            said: Default::default(),
            keys_this_frame: false,
            scroll_px: 0.0,
            pager_search: None,
            pager_search_off: false,
            pager_search_text: String::new(),
            complete: None,
            file_tab: None,
            last_file_dir: None,
            chooser: None,
            triage_waiting: None,
            last_zoom: saved_zoom().unwrap_or(1.0),
            editing: None,
            viewers: Vec::new(),
            last_notified: String::new(),
            index_len: 0,
            about: false,
            prefs: None,
            pager_images: None,
            pager_drew_images: false,
            copy_event: false,
            nvim: None,
            ctx: None,
            last_poll: Instant::now(),
            quit: false,
            hosted: false,
        };
        // -R: the whole session stays read-only, exactly the TUI's.
        gui.session.read_only = read_only;
        gui.session.read_only_session = read_only;
        gui.session.install_notices(Box::new(notices));
        if let Some(path) = gui.history_path() {
            gui.history.load(&path);
        }
        gui.refresh_sidebar();
        gui.session.maybe_backfill();
        gui.session.run_folder_hooks();
        if !all.is_empty() {
            gui.note(all.join("; "));
        }
        gui
    }

    pub fn note(&mut self, msg: impl Into<String>) {
        self.session.note(msg);
    }

    fn error(&mut self, msg: impl Into<String>) {
        self.session.error(msg);
    }

    /// Text onto the window's clipboard, the note saying how much.
    pub(crate) fn copy_text(&mut self, text: String) {
        match self.ctx.clone() {
            Some(ctx) => {
                self.note(rmut_front::copy::note(&text));
                ctx.copy_text(text);
            }
            None => self.error("no clipboard"),
        }
    }

    /// A copy action's text onto the clipboard, or what kept it from
    /// being one.
    pub(crate) fn copy_or_say(&mut self, copied: Result<String, String>) {
        match copied {
            Ok(text) => self.copy_text(text),
            Err(err) => self.error(err),
        }
    }

    pub fn notice(&self) -> Option<Notice> {
        self.notices.0.lock().unwrap().latest.clone()
    }

    /// A round-boundary: the function exists, this round does not do
    /// it. Said once per session, mutt's way of refusing quietly.
    fn not_yet(&mut self, what: &'static str) {
        if self.said.insert(what) {
            self.error(format!("{what}: not in the GUI yet (use rmut)"));
        }
    }

    fn history_path(&self) -> Option<std::path::PathBuf> {
        self.session
            .config
            .ui
            .history_file
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .map(rmut_session::expand_tilde)
    }

    /// New mail below a view already at the tail stays visible: the
    /// window follows the growth, the cursor staying put (mutt keeps
    /// the fold; a window can do better). The first draw only takes
    /// note, so the open still lands on first-new.
    pub fn follow_tail(&mut self, rows: usize) {
        let len = self.session.visible.len();
        if self.index_len > 0 && len > self.index_len && self.index_offset + rows >= self.index_len
        {
            self.index_offset = len.saturating_sub(rows);
        }
        self.index_len = len;
    }

    pub fn refresh_sidebar(&mut self) {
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
        let open = |e: &(String, usize)| e.0 == title || rmut_session::expand_tilde(&e.0) == dir;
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

    // ---- the session's requests and questions ----

    /// The triage review, once nothing else is in its way: over the
    /// index or a message, never over a menu or a prompt.
    pub fn show_triage_when_free(&mut self) {
        if self.prompt.is_some() || !matches!(self.mode, Mode::Index | Mode::Pager(_)) {
            return;
        }
        if let Some(triage) = self.triage_waiting.take() {
            self.mode = Mode::Triage {
                review: Box::new(rmut_front::triage::Review::new(*triage)),
            };
        }
    }

    fn handle_triage_key(&mut self, key: KeyEvent) {
        let page = self.view_size.0;
        let Mode::Triage { review } = &mut self.mode else {
            return;
        };
        match review.key(&key, page) {
            rmut_front::triage::Step::Stay => {}
            rmut_front::triage::Step::Close => {
                self.mode = Mode::Index;
                self.note("triage discarded");
            }
            rmut_front::triage::Step::Apply => {
                let Mode::Triage { review } = std::mem::replace(&mut self.mode, Mode::Index) else {
                    return;
                };
                self.session.apply_triage(&review.triage);
            }
        }
    }

    pub(crate) fn run_requests(&mut self) {
        let mut warnings = Vec::new();
        while let Some(request) = self.session.take_request() {
            match request {
                Request::Quit => self.quit = true,
                Request::ConfigChanged => warnings.extend(self.recompile_ui()),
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
                        page_selected: None,
                        menu: None,
                    });
                }
                Request::Command(cmd) => {
                    // A bind or a macro moves the key tables, and the
                    // keymap is a snapshot of them: mark-message (~)
                    // arrives as a macro with no `:set` behind it to
                    // rebuild anything, so the rebuild happens here.
                    let rebind = matches!(
                        &cmd,
                        rmut_core::command::Command::Bind { .. }
                            | rmut_core::command::Command::Macro { .. }
                    );
                    let outcome = match &cmd {
                        rmut_core::command::Command::Push(seq) => self.push_command(seq),
                        rmut_core::command::Command::Exec(function) => self.exec_command(function),
                        _ => self.bind_command(&cmd),
                    };
                    match outcome {
                        Ok(()) if rebind => warnings.extend(self.recompile_ui()),
                        Ok(()) => {}
                        Err(err) => self.error(err),
                    }
                }
                Request::Editor(compose) => self.start_editor(compose),
                Request::ShowDraft => self.open_compose_menu(),
                Request::Mailto(mailto) => self.start_mailto(&mailto),
                Request::EditFile(path) => self.start_file_edit(&path),
                Request::Shell(command) => self.start_shell(&command),
                Request::Suspend => self.not_yet("suspend (minimize the window)"),
                Request::Triage(triage) => self.triage_waiting = Some(triage),
            }
        }
        self.show_triage_when_free();
        if !warnings.is_empty() {
            self.error(warnings.join("; "));
        }
    }

    /// A `:set` moved the config: recompile what the window derives
    /// from it, warnings collected rather than fatal.
    fn recompile_ui(&mut self) -> Vec<String> {
        let mut warnings = self.session.recompile();
        let config = &self.session.config;
        let (theme, mut more) = Theme::from_config(&gui_colored(config));
        let (keymap, key_warnings) = Keymap::with_config(
            &config.keys.index,
            &config.keys.pager,
            &config.macros.index,
            &config.macros.pager,
        );
        more.extend(key_warnings);
        let mut index_rules = Vec::new();
        for rule in &config.color_index {
            match rmut_core::pattern::parse(&rule.pattern) {
                Ok(p) => index_rules.push((p, rule_style(rule, "color_index", &mut more))),
                Err(err) => more.push(format!("bad color_index pattern {:?}: {err}", rule.pattern)),
            }
        }
        let mut body_rules = Vec::new();
        for rule in &config.color_body {
            match regex_lite::Regex::new(&rule.pattern) {
                Ok(re) => body_rules.push((re, rule_style(rule, "color_body", &mut more))),
                Err(err) => more.push(format!("bad color_body regex {:?}: {err}", rule.pattern)),
            }
        }
        self.theme = theme;
        self.keymap = keymap;
        self.index_rules = index_rules;
        self.body_rules = body_rules;
        warnings.extend(more);
        warnings
    }

    /// `:bind` and `:macro`, which the session hands over because the
    /// key tables are the front end's. The config is what is written,
    /// and the caller rebuilds the keymap from it: mutt key spellings
    /// (`\Cd`, `<esc>`) and mutt function names both work.
    fn bind_command(&mut self, cmd: &rmut_core::command::Command) -> Result<(), String> {
        use rmut_core::command::{Command, Menu};
        let (menu, key) = match cmd {
            Command::Bind { menu, key, .. } | Command::Macro { menu, key, .. } => (*menu, key),
            _ => return Ok(()),
        };
        let key = rmut_core::muttrc::convert_key(key).unwrap_or_else(|| key.clone());
        if parse_key(&key).is_none() {
            return Err(format!("no such key {key:?}"));
        }
        let menus: &[Menu] = match menu {
            Menu::Generic => &[Menu::Index, Menu::Pager],
            Menu::Index => &[Menu::Index],
            Menu::Pager => &[Menu::Pager],
        };
        match cmd {
            Command::Bind { function, .. } => {
                let mut bound = false;
                for m in menus {
                    let Some(action) = resolve_function(*m, function) else {
                        continue;
                    };
                    let table = if *m == Menu::Index {
                        &mut self.session.config.keys.index
                    } else {
                        &mut self.session.config.keys.pager
                    };
                    table.insert(action, key.clone());
                    bound = true;
                }
                if !bound {
                    return Err(format!("no such function {function:?}"));
                }
            }
            Command::Macro { seq, .. } => {
                if parse_sequence(seq).is_none() {
                    return Err(format!("bad key sequence {seq:?}"));
                }
                for m in menus {
                    let table = if *m == Menu::Index {
                        &mut self.session.config.macros.index
                    } else {
                        &mut self.session.config.macros.pager
                    };
                    table.insert(key.clone(), seq.clone());
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// `push SEQUENCE`: keys into the input queue, the same path a
    /// macro takes.
    fn push_command(&mut self, seq: &str) -> Result<(), String> {
        let keys = parse_sequence(seq).ok_or_else(|| format!("bad key sequence {seq:?}"))?;
        self.replay(keys);
        Ok(())
    }

    /// `exec FUNCTION`: run one action straight away, in whichever
    /// menu is on screen.
    fn exec_command(&mut self, function: &str) -> Result<(), String> {
        use rmut_core::command::Menu;
        match self.mode {
            Mode::Pager(_) => {
                let name = resolve_function(Menu::Pager, function)
                    .ok_or_else(|| format!("no such pager function {function:?}"))?;
                let action = PagerAction::from_name(&name)
                    .ok_or_else(|| format!("no such pager function {function:?}"))?;
                self.run_pager_action(action);
            }
            _ => {
                let name = resolve_function(Menu::Index, function)
                    .ok_or_else(|| format!("no such index function {function:?}"))?;
                let action = Function::from_name(&name)
                    .ok_or_else(|| format!("no such index function {function:?}"))?;
                self.run_index_action(action, false);
            }
        }
        Ok(())
    }

    /// Keys back onto the front of the queue, in order: what a macro
    /// and `push` both do. mutt's guard against a macro that pushes
    /// itself is a depth limit; this one is a queue length.
    fn replay(&mut self, seq: Vec<KeyEvent>) {
        if !rmut_front::key::push_front(&mut self.pending_keys, seq) {
            self.error("macro expansion too deep, stopped");
        }
    }

    /// A question's answer, with mutt's pager-resolve on top: when
    /// the finished answer moved the selection while the pager is
    /// open (a save's advance), the pager follows it (mutt's
    /// pager.c OP_SAVE: `rc = OP_MAIN_NEXT_UNDELETED`).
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
                // mutt's pager on a last-message save: next-undeleted
                // finds nothing and falls out to the index.
                self.mode = Mode::Index;
            }
        }
    }

    fn open_ask(&mut self, ask: Option<Ask>) {
        match ask {
            Some(Ask::Line {
                label,
                prefill,
                wants,
                what,
            }) => {
                self.prompt = Some(Prompt::Line {
                    label,
                    edit: LineEdit::new(prefill),
                    kind: LineKind::Ask { what, wants },
                });
            }
            Some(Ask::Key { label, what }) => {
                self.prompt = Some(Prompt::Key {
                    label,
                    kind: KeyKind::Ask(what),
                });
            }
            None => {}
        }
        self.run_requests();
    }

    // ---- keys ----

    pub fn handle_keys(&mut self, keys: Vec<KeyEvent>) {
        for key in keys {
            self.pending_keys.push_back(key);
        }
        // mutt's Ctrl+G: whatever the connection is doing, stop,
        // ahead of anything typed before it.
        if self.session.busy().is_some()
            && let Some(at) = self.pending_keys.iter().position(is_abort)
        {
            self.pending_keys.remove(at);
            self.session.abort_network();
        }
        // While a mailbox is on its way in, the keys are for that one
        // and wait for it.
        while !self.session.holding()
            && let Some(key) = self.pending_keys.pop_front()
        {
            self.session.clear_notice();
            self.handle_key(key);
        }
    }

    /// A click, spelled as the keys it stands for (`"r"`,
    /// `"<alt+v>"`): queued for the top of the next frame, so a menu
    /// item can never do anything the keyboard cannot.
    pub fn click(&mut self, keys: &str) {
        if let Some(seq) = parse_sequence(keys) {
            self.pending_keys.extend(seq);
        }
    }

    /// Select by index-row position (a click on the row).
    pub fn click_row(&mut self, vi: usize) {
        self.session.select(vi);
    }

    fn handle_key(&mut self, key: KeyEvent) {
        // A key ends the pager's page selection and closes its menu,
        // as a key ends a selection in a terminal.
        if let Mode::Pager(pager) = &mut self.mode {
            pager.page_selected = None;
            pager.menu = None;
        }
        if self.about {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter) {
                self.about = false;
            }
            return;
        }
        if self.prefs.is_some() {
            if key.code == KeyCode::Esc {
                self.prefs = None;
            }
            return;
        }
        if self.what_key {
            if key.code == KeyCode::Char('g')
                && key.modifiers.contains(rmut_front::KeyModifiers::CONTROL)
            {
                self.what_key = false;
                self.note("what-key ended");
            } else {
                let pattern = rmut_front::KeyPattern {
                    code: key.code,
                    mods: key.modifiers,
                };
                self.note(format!("Char = {}", pattern.display()));
            }
            return;
        }
        // mutt's Esc prefix, in the menus whose keymaps hold Alt keys.
        let key = if self.prompt.is_none()
            && matches!(
                self.mode,
                Mode::Index | Mode::Pager(_) | Mode::Compose { .. }
            ) {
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
            return;
        }
        match &self.mode {
            Mode::NvimEdit => {
                if let Some((nvim, _)) = &mut self.nvim
                    && let Some(keys) = crate::nvim::notation(&key)
                {
                    nvim.input(&keys);
                }
            }
            Mode::Edit { .. } => {}
            Mode::Index => self.handle_index_key(key),
            Mode::Pager(_) => self.handle_pager_key(key),
            Mode::Help { .. } => self.handle_help_key(key),
            Mode::Folders { .. } => self.handle_folders_key(key),
            Mode::Attach { .. } => self.handle_attach_key(key),
            Mode::Compose { .. } => self.handle_compose_key(key),
            Mode::Postponed { .. } => self.handle_postponed_key(key),
            Mode::Query { .. } => self.handle_query_key(key),
            Mode::Urls { .. } => self.handle_urls_key(key),
            Mode::Files { .. } => self.handle_files_key(key),
            Mode::Triage { .. } => self.handle_triage_key(key),
            Mode::Image { .. } => {
                if matches!(
                    key.code,
                    KeyCode::Char('q') | KeyCode::Char('i') | KeyCode::Esc
                ) && let Mode::Image { back, .. } =
                    std::mem::replace(&mut self.mode, Mode::Index)
                {
                    self.mode = *back;
                }
            }
        }
    }

    fn outcome(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Done => self.run_requests(),
            Outcome::Ask(ask) => self.open_ask(Some(ask)),
            Outcome::Front(op) => self.run_front_op(op),
        }
    }

    fn handle_index_key(&mut self, key: KeyEvent) {
        if let Some(seq) = self.keymap.lookup_index_macro(&key) {
            let seq: Vec<KeyEvent> = seq.to_vec();
            self.replay(seq);
            return;
        }
        let Some(action) = self.keymap.lookup_index(&key) else {
            self.tag_next = false;
            return;
        };
        let tagged = std::mem::take(&mut self.tag_next);
        self.run_index_action(action, tagged);
    }

    fn run_index_action(&mut self, action: Function, tagged: bool) {
        if tagged && !action.takes_tagged() {
            self.error(format!("{} does not take the tagged set", action.name()));
            return;
        }
        let page = self.view_size.0;
        let outcome = self.session.run_function(action, tagged, page);
        self.outcome(outcome);
    }

    /// Every `FrontOp` has an arm here, and the lint keeps it so: a
    /// new one fails this build until the window says what it does
    /// with it. What the lint cannot say is whether the arm acts: a
    /// `not_yet` satisfies it as well as the real thing, which is how
    /// the pager's save sat refused for two rounds after the index
    /// had it.
    #[deny(clippy::wildcard_enum_match_arm)]
    fn run_front_op(&mut self, op: FrontOp) {
        match op {
            FrontOp::Exit => self.quit = true,
            FrontOp::Urls => self.open_urls(),
            FrontOp::CopyBody => {
                let copied = rmut_front::copy::selected_body(&mut self.session);
                self.copy_or_say(copied);
            }
            FrontOp::OpenSelected => self.open_selected(),
            FrontOp::Help => {
                self.mode = Mode::Help {
                    lines: self.keymap.help_lines(),
                    scroll: 0,
                }
            }
            FrontOp::Redraw => {}
            FrontOp::OpenMailbox(spec) => self.open_mailbox_spec(&spec),
            FrontOp::ErrorHistory(lines) => {
                self.mode = Mode::Help { lines, scroll: 0 };
            }
            FrontOp::WhatKey => {
                self.what_key = true;
                self.note("describing keys (Ctrl+G ends it)");
            }
            FrontOp::ChangeMailbox { read_only } => {
                self.prompt = Some(Prompt::Line {
                    label: "Open mailbox: ".into(),
                    edit: LineEdit::new(String::new()),
                    kind: LineKind::ChangeDir { read_only },
                });
            }
            FrontOp::CommandPrompt => {
                self.prompt = Some(Prompt::Line {
                    label: ": ".into(),
                    edit: LineEdit::new(String::new()),
                    kind: LineKind::EnterCommand,
                });
            }
            FrontOp::Folders => self.open_folder_browser(),
            FrontOp::TagPrefix => self.tag_next = true,
            FrontOp::PageMove(spot) => {
                let rows = self.view_size.0;
                let last = self
                    .session
                    .visible
                    .len()
                    .min(self.index_offset + rows)
                    .saturating_sub(1);
                let target = match spot {
                    PageSpot::Top => self.index_offset,
                    PageSpot::Middle => (self.index_offset + last) / 2,
                    PageSpot::Bottom => last,
                };
                self.session.select(target);
            }
            FrontOp::Sidebar(SidebarOp::Toggle) => {
                self.sidebar_visible = !self.sidebar_visible;
                self.refresh_sidebar();
            }
            FrontOp::Sidebar(_) if !self.sidebar_visible => {
                self.error("the sidebar is hidden (B shows it)");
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
                if let Some((spec, _)) = self.sidebar.get(self.sidebar_sel).cloned() {
                    self.open_mailbox_spec(&spec);
                }
            }
            FrontOp::Compose(kind) => self.start_compose(kind),
            FrontOp::Resend => self.resend_current(),
            FrontOp::RawEdit => self.start_raw_edit(),
            FrontOp::Attachments => self.open_attachments(),
            FrontOp::Query => {
                self.prompt = Some(Prompt::Line {
                    label: "Query for: ".into(),
                    edit: LineEdit::new(String::new()),
                    kind: LineKind::Query,
                });
            }
            FrontOp::Notmuch => {
                self.prompt = Some(Prompt::Line {
                    label: "Notmuch query: ".into(),
                    edit: LineEdit::new(String::new()),
                    kind: LineKind::Notmuch,
                });
            }
        }
    }

    pub(crate) fn open_selected(&mut self) {
        // A fresh pager session, search-wise, like mutt; the text
        // stays as the next prompt's prefill.
        self.pager_search = None;
        self.session.open_message();
        self.run_requests();
    }

    /// -e on the command line: one config command before the window.
    pub fn run_startup_command(&mut self, line: &str) {
        let run = self.session.run_command_line(line);
        let mut reports = run.reports;
        reports.extend(run.warnings);
        self.run_requests();
        if !reports.is_empty() {
            self.note(reports.join("; "));
        }
    }

    /// The window was asked to close (its close button, Alt+F4, the
    /// window manager): true lets it go, false keeps it open while
    /// the quit question q asks is up. $quit = yes, with nothing to
    /// purge, goes at once.
    pub fn close_requested(&mut self) -> bool {
        if self.quit {
            return true;
        }
        // Asked already: a second click waits for the answer.
        if matches!(
            &self.prompt,
            Some(Prompt::Key {
                kind: KeyKind::Ask(AskKind::QuitConfirm | AskKind::Purge { quit: true }),
                ..
            })
        ) {
            return false;
        }
        let ask = self.session.leave_window();
        self.open_ask(ask);
        self.run_requests();
        self.quit
    }
}

impl Gui {
    /// One frame: the session's background work, this frame's keys,
    /// the painting, and the next wake-up. Everything but the window
    /// itself, so a test harness can drive it without one.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let keys = ui.ctx().input(|i| crate::input::keys(&i.events));
        self.copy_event = ui.ctx().input(|i| crate::input::copied(&i.events));
        // Files dropped on the window (winit delivers them on X11,
        // macOS and Windows; not yet under Wayland).
        let dropped: Vec<std::path::PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            self.drop_files(dropped);
        }
        self.frame_with(ui, keys);
    }

    /// From now on rmut is a part of a host's window rather than a
    /// window of its own: [`Self::frame_hosted`] is how it is drawn.
    pub fn set_hosted(&mut self) {
        self.hosted = true;
    }

    /// One frame inside a host's window. The keys are the ones the
    /// host hands over - none while rmut does not have the host's
    /// focus - rather than every key the window saw. The window-wide
    /// things stay the host's: the zoom (Ctrl+wheel and its saved
    /// value), egui's widget focus and Tab, and the visuals, which are
    /// set on rmut's own `Ui` rather than on the whole context.
    pub fn frame_hosted(&mut self, ui: &mut egui::Ui, events: &[egui::Event]) {
        self.hosted = true;
        // image/* parts decode through egui's loaders; installing is a
        // no-op when the host (or an earlier frame) already has
        egui_extras::install_image_loaders(ui.ctx());
        self.copy_event = crate::input::copied(events);
        self.frame_with(ui, crate::input::keys(events));
    }

    fn frame_with(&mut self, ui: &mut egui::Ui, keys: Vec<KeyEvent>) {
        let ctx = ui.ctx().clone();
        // Embedded nvim: apply whatever it drew, and when it quits
        // (:wq, :q!) the flow continues as an editor exit does.
        self.ctx = Some(ctx.clone());
        if let Some((nvim, _)) = &mut self.nvim {
            nvim.pump();
            if nvim.finished {
                let (mut nvim, what) = self.nvim.take().unwrap();
                let success = nvim.exited_cleanly();
                drop(nvim);
                self.mode = Mode::Index;
                self.editor_done(what, success);
            }
        }
        // The terminal child ($EDITOR, `!`): when it closes, its
        // flow continues; while it runs, this window only waits.
        if let Some((child, _)) = &mut self.editing {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let (_, what) = self.editing.take().unwrap();
                    self.editor_done(what, status.success());
                }
                Ok(None) => {}
                Err(err) => {
                    self.editing = None;
                    self.error(format!("lost the editor: {err}"));
                }
            }
        }
        self.poll_viewers();
        self.poll_chooser();
        // Keys a menu or context item queued during the last paint,
        // or typed while a mailbox was on its way in.
        if !self.pending_keys.is_empty() && !self.session.holding() {
            self.handle_keys(Vec::new());
            self.keys_this_frame = true;
        }
        // The connection's finished work lands between frames, the
        // way the TUI does it between keys.
        self.session.sync_message_hooks();
        self.session.poll_network();
        self.session.tick_outbox();
        self.run_requests();
        let poll_every = self.session.config.mail.poll_interval();
        if self.session.idle_kick() || self.last_poll.elapsed() >= poll_every {
            self.last_poll = Instant::now();
            self.session.check_new_mail();
            self.refresh_sidebar();
        }
        // Ctrl+wheel (and a trackpad pinch) zoom the window, on top
        // of Ctrl+= / Ctrl+- / Ctrl+0. egui splits the wheel itself:
        // with the zoom modifier held the scroll delta stays zero, so
        // this never fights the row scrolling.
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 && !self.hosted {
            ctx.set_zoom_factor((ctx.zoom_factor() * zoom).clamp(0.5, 4.0));
        }
        // Whatever changed the zoom (wheel here, egui's own keys),
        // remember it for the next run, once per change.
        let now = ctx.zoom_factor();
        if !self.hosted && (now - self.last_zoom).abs() > f32::EPSILON {
            self.last_zoom = now;
            if let Some(path) = zoom_path() {
                let _ = std::fs::create_dir_all(path.parent().unwrap());
                let _ = std::fs::write(&path, format!("{now}\n"));
            }
        }
        // The plan's G5 notification: new mail while the window is
        // unfocused becomes a desktop notice - only as the fallback,
        // when no $new_mail_command is configured (the session runs
        // that one itself, whatever the front end).
        if let Some(n) = self.notice()
            && n.is_new_mail()
            && self.session.config.mail.new_mail_command.is_none()
            && !ctx.input(|i| i.focused)
        {
            let text = n.text();
            if self.last_notified != text {
                self.last_notified = text.clone();
                // Waited for on a thread of its own: a dropped `Child`
                // is neither waited for nor killed, and would stay a
                // zombie until the window closed.
                if let Ok(mut child) = std::process::Command::new("notify-send")
                    .arg("rmut")
                    .arg(&text)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    std::thread::spawn(move || child.wait());
                }
            }
        }
        // While the keymap owns the keyboard, egui must not run its
        // own focus traversal: Tab is completion here, not
        // focus-next, or the first menu button quietly takes focus
        // and the next Enter "clicks" it. The events were read
        // above; consuming them now hides them from the widgets
        // only. Any focus already granted is surrendered the same
        // way - except when a widget screen (the built-in editor,
        // a dialog) really owns the keys.
        let widgets_own_keys =
            matches!(self.mode, Mode::Edit { .. }) || self.prefs.is_some() || self.about;
        if !widgets_own_keys && !self.hosted {
            ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
                i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
            });
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        if !keys.is_empty() {
            if let Some((_, what)) = &self.editing {
                self.note(match what {
                    PendingEdit::Shell(_) => "running in the terminal; close it to continue",
                    _ => "editing in the terminal; close it to continue",
                });
            } else {
                self.keys_this_frame = true;
                self.handle_keys(keys);
            }
        }
        if self.editing.is_some() {
            // Wake soon to notice the editor closing.
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if !self.viewers.is_empty() {
            // A viewer's exit only frees its temp file: no hurry.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        crate::paint::draw(self, ui);
        self.keys_this_frame = false;
        // Idle by default: wake for the poll interval, or quickly
        // while the connection owes an answer.
        ctx.request_repaint_after(if self.session.busy().is_some() {
            Duration::from_millis(30)
        } else {
            poll_every
        });
    }
}

/// Whether a key is Ctrl+G, which gives up on the network.
fn is_abort(key: &KeyEvent) -> bool {
    key.code == KeyCode::Char('g') && key.modifiers.contains(rmut_front::KeyModifiers::CONTROL)
}

/// Where the window remembers its zoom: the cache, next to the
/// header caches, never the user's config.
pub fn zoom_path() -> Option<std::path::PathBuf> {
    let base = match std::env::var_os("XDG_CACHE_HOME") {
        Some(dir) if !dir.is_empty() => std::path::PathBuf::from(dir),
        _ => rmut_session::expand_tilde("~/.cache"),
    };
    Some(base.join("rmut").join("gui-zoom"))
}

/// The saved zoom factor, if any run saved one.
pub fn saved_zoom() -> Option<f32> {
    let text = std::fs::read_to_string(zoom_path()?).ok()?;
    let zoom: f32 = text.trim().parse().ok()?;
    (0.5..=4.0).contains(&zoom).then_some(zoom)
}

/// How a compose-menu file is shown: through its [filters] command
/// (Enter), its mailcap viewer (V), or as text (Esc v).
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Filter,
    Mailcap,
    Text,
}

/// A shell command over a file's bytes, its stdout as text.
fn run_file_filter(command: &str, path: &std::path::Path) -> anyhow::Result<String> {
    use anyhow::Context as _;
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(std::process::Stdio::from(file))
        .output()
        .with_context(|| format!("running {command}"))?;
    anyhow::ensure!(out.status.success(), "{command} exited with {}", out.status);
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The config as the window colors it: `[gui.colors]` laid over
/// `[colors]`, so the window can wear its own palette while the
/// terminal keeps the shared one.
fn gui_colored(config: &rmut_core::config::Config) -> rmut_core::config::Config {
    let mut config = config.clone();
    for (key, value) in config.gui.colors.clone() {
        config.colors.insert(key, value);
    }
    config
}

/// The Preferences dialog's working copy: edited in the modal,
/// applied to the live config, saved to the overlay file.
pub struct Prefs {
    pub size: f32,
    pub font: String,
    pub terminal: String,
    pub background: eframe::egui::Color32,
    pub foreground: eframe::egui::Color32,
    pub proportional: bool,
    pub inline_images: bool,
    /// text/html rendered as text (off: mutt's raw source view).
    pub html_text: bool,
    pub editor: EditorMode,
}

impl Prefs {
    /// The dialog opens on what the window currently runs with.
    pub fn from_config(config: &rmut_core::config::Config) -> Prefs {
        // The `[gui]` pair where it is #rrggbb, the built-in one
        // otherwise: what the boot screen shows too.
        let (background, foreground) = crate::boot::boot_canvas(config);
        Prefs {
            size: config.gui.size.unwrap_or(14.0),
            font: config.gui.font.clone().unwrap_or_default(),
            terminal: config.gui.terminal.clone().unwrap_or_default(),
            background,
            foreground,
            proportional: config.gui.proportional.unwrap_or(false),
            inline_images: config.gui.inline_images.unwrap_or(true),
            html_text: config.pager.html.as_deref() != Some("raw"),
            editor: match config.gui.editor.as_deref() {
                Some("builtin") => EditorMode::Builtin,
                Some("nvim") => EditorMode::Nvim,
                _ => EditorMode::External,
            },
        }
    }
}

fn hex(c: eframe::egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// The dialog's file: gui.toml next to the config.
pub fn gui_overlay_path() -> Option<std::path::PathBuf> {
    Some(rmut_core::config::path()?.parent()?.join("gui.toml"))
}

/// Lay the saved dialog values over the loaded config's `[gui]`: the
/// hand-written section is the default, the dialog's file wins.
pub fn load_gui_overlay(config: &mut rmut_core::config::Config) {
    let Some(path) = gui_overlay_path() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(saved) = toml::from_str::<rmut_core::config::Gui>(&text) else {
        eprintln!("rmut-egui: {} is not readable, ignored", path.display());
        return;
    };
    let gui = &mut config.gui;
    for (mine, theirs) in [
        (&mut gui.html, saved.html),
        (&mut gui.editor, saved.editor),
        (&mut gui.font, saved.font),
        (&mut gui.terminal, saved.terminal),
        (&mut gui.background, saved.background),
        (&mut gui.foreground, saved.foreground),
    ] {
        if theirs.is_some() {
            *mine = theirs;
        }
    }
    if saved.size.is_some() {
        gui.size = saved.size;
    }
    if saved.proportional.is_some() {
        gui.proportional = saved.proportional;
    }
    if saved.inline_images.is_some() {
        gui.inline_images = saved.inline_images;
    }
}

/// `[gui] font`: the file's face becomes the monospace family (and
/// the fallback for everything), egui's built-ins behind it. A file
/// that cannot be read is said and skipped, never fatal.
pub fn install_font(ctx: &eframe::egui::Context, path: &str) {
    use eframe::egui::{FontData, FontDefinitions, FontFamily};
    let expanded = rmut_session::expand_tilde(path);
    let bytes = match std::fs::read(&expanded) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!(
                "rmut-egui: cannot read [gui] font {}: {err}",
                expanded.display()
            );
            return;
        }
    };
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert("gui.font".to_string(), FontData::from_owned(bytes).into());
    for family in [FontFamily::Monospace, FontFamily::Proportional] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "gui.font".to_string());
    }
    ctx.set_fonts(fonts);
}

/// How this terminal takes a command line. gnome-terminal without
/// --wait forks to its server and "finishes" at once, which would
/// resume the compose flow mid-edit; terminator and xfce4-terminal
/// run the rest of the line only behind -x; kitty takes it bare;
/// everything else honours -e.
pub fn terminal_invocation(term: &str) -> &'static [&'static str] {
    let base = term.rsplit('/').next().unwrap_or(term);
    match base {
        "kitty" => &[],
        "gnome-terminal" => &["--wait", "--"],
        "xfce4-terminal" => &["--disable-server", "-x"],
        "terminator" => &["-x"],
        _ => &["-e"],
    }
}
