//! The window's half of rmut: a [`Session`] driven by the shared
//! keymap, with the modes a reader needs. Writing and sending are
//! in; a window minimizes rather than suspends, and says so.

mod attach;
mod composing;
mod external;
mod folders;
pub(crate) mod guide;
mod pager;
mod prefs;
#[cfg(test)]
pub(crate) use prefs::prefs_toml;
mod prompt;
mod query;
mod quick;
pub(crate) use quick::{QuickBar, Toggle};
mod rule_form;
pub(crate) use rule_form::{Field as RuleField, RuleDialog};
mod rule_list;

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use eframe::egui;
use rmut_core::notice::{MessageLine, Notice, NoticeSink};
use rmut_core::pattern::Pattern;
use rmut_front::compose::{Shown, View, run_file_filter};
use rmut_front::editor::{Complete, Edit, History, LineEdit};
use rmut_front::files;
use rmut_front::pager::PagerStyle;
use rmut_front::status;
use rmut_front::style::Style;
use rmut_front::theme::Theme;
use rmut_front::{KeyCode, KeyEvent, Keymap, PagerAction, parse_sequence, resolve_function};
use rmut_session::{
    Answer, Ask, Compose, ComposeKind, FrontOp, Function, Key, KeyAsk, LineAsk, Outcome, PageSpot,
    Request, Session, SidebarOp, write_draft,
};

use crate::input::Input;

/// A program the window waits on while a draft or a command is in
/// its hands.
pub(crate) enum Editor {
    /// $EDITOR or a `!` command, in the terminal emulator.
    Terminal(std::process::Child),
    /// Neovim embedded in the window.
    Nvim(crate::nvim::Embedded),
}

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
    /// What the mouse selected in the text, for the menus' Copy.
    pub picked: crate::copying::Picked,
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
    /// mutt's folder browser.
    Folders(rmut_front::folders::Browser),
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
        /// The drafts marked with `d`, by index (R132).
        deleted: Vec<bool>,
    },
    /// The address book (Q, R136); Enter composes to the pick.
    Query {
        book: rmut_front::book::Book,
    },
    /// The help (F1, R137) over the screen it was opened on, which
    /// comes back on leaving it, with the question that was open.
    Guide {
        view: rmut_front::guide::view::View,
        back: Box<Mode>,
        prompt: Option<Box<Prompt>>,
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
    /// the window's embedded editor, every key goes to it, :wq brings the flow back.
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
    /// What a run of the saved rules would do, each rule to tick or
    /// not before any of it is applied.
    Rules {
        review: Box<rmut_front::rules::Review>,
    },
    /// The saved rules (`rules`), to turn on and off, order, change
    /// and delete.
    RuleList {
        list: Box<rmut_front::rule_list::RuleList>,
    },
}

/// One inline-drawable image: its loader URI and decoded bytes.
pub type PagerImage = (String, std::sync::Arc<[u8]>);

/// Which editor hosts a draft, from `[gui] editor`.
pub use rmut_core::config::GuiEditor as EditorMode;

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

pub use rmut_front::prompt::{KeyKind, LineKind, Prompt};

/// What a menu item runs: an index function, on the tagged messages
/// for the Tagged menu, then keys that answer the prompt it asks (the
/// sort's `d`), which are the prompt's own and never rebound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Act {
    pub run: Function,
    pub tagged: bool,
    pub then: &'static str,
}

impl Act {
    pub const fn run(run: Function) -> Act {
        Act {
            run,
            tagged: false,
            then: "",
        }
    }

    pub const fn tagged(run: Function) -> Act {
        Act {
            run,
            tagged: true,
            then: "",
        }
    }

    pub const fn then(run: Function, then: &'static str) -> Act {
        Act {
            run,
            tagged: false,
            then,
        }
    }
}

pub struct Gui {
    pub session: Session,
    pub mode: Mode,
    pub prompt: Option<Prompt>,
    pub(crate) notices: MessageLine,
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
    pub view_size: rmut_front::ViewSize,
    history: History,
    pending_keys: VecDeque<KeyEvent>,
    tag_next: bool,
    what_key: bool,
    /// An Esc typed in the index, pager or compose menu, waiting for
    /// the key that makes it mutt's `Esc x`.
    esc: rmut_front::EscPrefix,
    /// mutt's number entry: digits typed in the index, waiting for
    /// Enter.
    number_jump: rmut_front::index::NumberJump,
    /// mutt's suspend (Ctrl+Z) was asked for: the window minimizes.
    minimize: bool,
    /// The command palette (Ctrl+Shift+P), while it is open.
    pub(crate) palette: Option<PaletteState>,
    /// The quick filter bar over the index (the modern look).
    pub(crate) quick: QuickBar,
    /// The help's pages and scroll (R137).
    pub(crate) guide: guide::GuidePane,
    /// The card this start offers (R140): a welcome, or what is new.
    pub(crate) intro: Option<rmut_front::guide::news::Intro>,
    /// A zoom the palette asked for, made at the next frame (the
    /// context is the frame's).
    zoom_step: Option<ZoomStep>,
    /// The look the window's visuals were last set from, so they
    /// are set again only when it changes.
    pub(crate) look_applied: Option<crate::look::Look>,
    /// The look the window's fonts were installed for.
    pub(crate) fonts_for: Option<rmut_core::config::GuiLook>,
    /// The notice a toast shows, by its count, and when it was first
    /// seen: the fade counts from there.
    pub(crate) toast_seen: Option<(u64, std::time::Instant)>,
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
    pub(crate) complete: Option<Complete>,
    /// R130: what the address prompt suggests as it is typed, for the
    /// line and cursor it was worked out for.
    pub(crate) suggest: Option<(String, usize, Vec<String>)>,
    /// The file prompt's line as the last Tab left it: a Tab on it
    /// unchanged opens the file browser (mutt's enter.c tempbuf).
    file_tab: Option<String>,
    /// Where the file browser was left, where it opens next (mutt's
    /// LastFileDir).
    last_file_dir: Option<std::path::PathBuf>,
    /// The desktop's file chooser while it is up.
    pub(crate) chooser: Option<crate::chooser::Asking>,
    /// A triage answer that came in while a menu or prompt was up:
    /// shown once the index or the pager is back.
    triage_waiting: Option<Box<rmut_session::Triage>>,
    /// A run of the rules that came in the same way.
    rules_waiting: Option<Box<rmut_session::RuleRun>>,
    /// The zoom factor as last saved, so a change is written once.
    last_zoom: f32,
    /// Which notice the last desktop notification was for (its count).
    last_notified: u64,
    /// The line to the desktop's notification daemon, started with
    /// the first notice (None until then, or where there is no bus).
    pub(crate) notifier: Option<crate::notify::Notifier>,
    /// Whether starting it was tried: once is enough.
    notifier_tried: bool,
    /// The notice last put on the desktop: its id once the daemon
    /// gave one, the mailbox and the arrivals it was about.
    shown_notice: Option<ShownNotice>,
    /// How long the visible list was at the last draw, so an arrival
    /// below a view already showing the tail scrolls into sight.
    pub index_len: usize,
    /// The editor or terminal program the window waits on, and the
    /// flow its exit resumes. One at a time.
    pub(crate) editor: Option<(Editor, PendingEdit)>,
    /// Mailcap viewers on their way: a windowed one runs bare, a
    /// `needsterminal` one in the terminal, and neither holds the
    /// window's keys - mutt blocks on the viewer only because it
    /// has one terminal to share. The temp file, when the viewer
    /// got one, goes when it exits, as mutt unlinks after
    /// mutt_system.
    viewers: Vec<(std::process::Child, Option<std::path::PathBuf>)>,
    /// The About overlay is up.
    pub about: bool,
    /// The Preferences dialog and its values.
    pub prefs: Option<Prefs>,
    /// The dialog's values as last put into the window: a frame whose
    /// values differ applies them.
    pub(crate) prefs_applied: Option<Prefs>,
    /// Something changed since the dialog opened: closing saves.
    pub(crate) prefs_changed: bool,
    /// Esc asked the dialog to close; the frame does it, since saving
    /// a typed font path wants the context.
    pub(crate) prefs_close: bool,
    /// Where the dialog's values are kept: gui.toml beside the config.
    pub prefs_file: Option<std::path::PathBuf>,
    /// The dialog a saved rule is made in, while it is up.
    pub(crate) rule_form: Option<RuleDialog>,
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
        let (
            rmut_front::derived::Derived {
                theme,
                keymap,
                index_rules,
                body_rules,
            },
            mut all,
        ) = rmut_front::derived::Derived::from_config(&gui_colored(config));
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
            view_size: rmut_front::ViewSize { rows: 24, cols: 80 },
            history: History::default(),
            pending_keys: VecDeque::new(),
            tag_next: false,
            what_key: false,
            esc: rmut_front::EscPrefix::default(),
            number_jump: Default::default(),
            minimize: false,
            palette: None,
            quick: QuickBar::default(),
            guide: guide::GuidePane::default(),
            intro: None,
            zoom_step: None,
            look_applied: None,
            fonts_for: None,
            toast_seen: None,
            keys_this_frame: false,
            scroll_px: 0.0,
            pager_search: None,
            pager_search_off: false,
            pager_search_text: String::new(),
            complete: None,
            suggest: None,
            file_tab: None,
            last_file_dir: None,
            chooser: None,
            triage_waiting: None,
            rules_waiting: None,
            last_zoom: saved_zoom().unwrap_or(1.0),
            editor: None,
            viewers: Vec::new(),
            last_notified: 0,
            notifier: None,
            notifier_tried: false,
            shown_notice: None,
            index_len: 0,
            about: false,
            prefs: None,
            prefs_applied: None,
            prefs_changed: false,
            prefs_close: false,
            // A test never writes the user's own gui.toml.
            prefs_file: match cfg!(test) {
                true => None,
                false => gui_overlay_path(),
            },
            rule_form: None,
            pager_images: None,
            pager_drew_images: false,
            copy_event: false,
            ctx: None,
            last_poll: Instant::now(),
            quit: false,
            hosted: false,
        };
        // -R: the whole session stays read-only, exactly the TUI's.
        gui.session.set_read_only_session(read_only);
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
        self.notices.latest()
    }

    /// The new-mail notice to put on the desktop, once each: while
    /// the window is unfocused, and only when no $new_mail_command
    /// runs instead. Each notice counts, not its words: two arrivals
    /// of one message each read "+1" alike.
    /// The notice names up to three arrivals (sender and subject) and
    /// offers Open, and Mark read where there are arrivals here to
    /// mark; it replaces the last one rather than stacking under it.
    /// An arrival seen while focused is done with: it is not announced
    /// later, once focus moves away.
    pub(crate) fn new_mail_to_notify(&mut self, focused: bool) -> Option<crate::notify::Show> {
        let (notice, given) = self.notices.latest_given();
        let notice = notice?;
        if !notice.is_new_mail() || given == self.last_notified {
            return None;
        }
        self.last_notified = given;
        let arrivals = self.session.take_arrivals();
        if focused || self.session.config.mail.new_mail_command.is_some() {
            return None;
        }
        let mut body = String::new();
        let found: Vec<&rmut_session::Msg> = arrivals
            .iter()
            .filter_map(|a| self.session.msgs.iter().find(|m| m.env.file.path == a.path))
            .collect();
        for m in found.iter().take(3) {
            if !body.is_empty() {
                body.push('\n');
            }
            let _ = write!(body, "{}: {}", m.env.from, m.env.subject);
        }
        if found.len() > 3 {
            let _ = write!(body, "\nand {} more", found.len() - 3);
        }
        let mut actions = vec![("default", "Open")];
        if !arrivals.is_empty() && !self.session.read_only {
            actions.push(("mark-read", "Mark read"));
        }
        let replaces = self.shown_notice.as_ref().and_then(|s| s.id).unwrap_or(0);
        self.shown_notice = Some(ShownNotice {
            id: None,
            dir: self.session.dir.clone(),
            arrivals,
        });
        Some(crate::notify::Show {
            summary: notice.text(),
            body,
            replaces,
            actions,
        })
    }

    /// What the notification daemon has said since the last frame;
    /// true when the window should come forward.
    pub(crate) fn drain_notifier(&mut self) -> bool {
        let events: Vec<crate::notify::Event> = match &self.notifier {
            Some(n) => n.events.try_iter().collect(),
            None => return false,
        };
        let mut focus = false;
        for event in events {
            focus |= self.notice_event(event);
        }
        focus
    }

    /// One answer from the daemon: the id of the notice just shown,
    /// or a press on one of its buttons. Only the latest notice's
    /// buttons count, and only while its mailbox is the one open.
    /// True when the window should come forward (Open).
    pub(crate) fn notice_event(&mut self, event: crate::notify::Event) -> bool {
        use crate::notify::Event;
        let Some(shown) = &mut self.shown_notice else {
            return false;
        };
        let key = match event {
            Event::Shown(id) => {
                if shown.id.is_none() {
                    shown.id = Some(id);
                }
                return false;
            }
            Event::Action { id, key } if shown.id == Some(id) => key,
            Event::Action { .. } => return false,
        };
        let here = shown.dir == self.session.dir;
        match key.as_str() {
            "mark-read" if here => {
                let arrivals = shown.arrivals.clone();
                self.session.mark_arrivals_read(&arrivals);
                false
            }
            "default" => {
                let first = here
                    .then(|| shown.arrivals.first())
                    .flatten()
                    .and_then(|a| {
                        self.session
                            .visible
                            .iter()
                            .position(|&mi| self.session.msgs[mi].env.file.path == a.path)
                    });
                if let Some(vi) = first {
                    self.session.select(vi);
                }
                true
            }
            _ => false,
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
        let mut entries: Vec<(String, usize)> = self
            .session
            .config
            .mail
            .mailboxes
            .iter()
            .map(|spec| (spec.clone(), self.session.unseen_count(spec)))
            .collect();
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
        if self.prompt.is_some()
            || self.rule_form.is_some()
            || !matches!(self.mode, Mode::Index | Mode::Pager(_))
        {
            return;
        }
        if let Some(triage) = self.triage_waiting.take() {
            self.mode = Mode::Triage {
                review: Box::new(rmut_front::triage::Review::new(*triage)),
            };
        } else if let Some(run) = self.rules_waiting.take() {
            self.mode = Mode::Rules {
                review: Box::new(rmut_front::rules::Review::new(*run)),
            };
        }
    }

    fn handle_rules_key(&mut self, key: KeyEvent) {
        let page = self.view_size.rows;
        let Mode::Rules { review } = &mut self.mode else {
            return;
        };
        match review.key(&key, page) {
            rmut_front::rules::Step::Stay => {}
            rmut_front::rules::Step::Close => {
                self.mode = Mode::Index;
                self.note("rules discarded");
            }
            rmut_front::rules::Step::Apply => {
                let Mode::Rules { review } = std::mem::replace(&mut self.mode, Mode::Index) else {
                    return;
                };
                self.session.apply_rules(&review.run);
            }
        }
    }

    fn handle_triage_key(&mut self, key: KeyEvent) {
        let page = self.view_size.rows;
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
                        picked: Default::default(),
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
                        _ => rmut_front::keymap::bind(&mut self.session.config, &cmd),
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
                Request::Ask(ask) => self.open_ask(Some(ask)),
                Request::Front(op) => self.run_front_op(op),
                // A folder command's answer, worded; the browser lists
                // again when it went through.
                Request::Managed(op, done) => match done {
                    Ok(shown) => {
                        self.note(rmut_front::files::managed_note(op, &shown));
                        self.refresh_folders();
                    }
                    Err(err) => self.error(format!("{err:#}")),
                },
                Request::EditFile(path) => self.start_file_edit(&path),
                Request::Shell(command) => self.start_shell(&command),
                // mutt's suspend: a window has no shell to drop to, so
                // it gets out of the way instead.
                Request::Suspend => self.minimize = true,
                Request::Triage(triage) => self.triage_waiting = Some(triage),
                Request::Rules(run) => self.rules_waiting = Some(run),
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
        let (derived, more) =
            rmut_front::derived::Derived::from_config(&gui_colored(&self.session.config));
        self.theme = derived.theme;
        self.keymap = derived.keymap;
        self.index_rules = derived.index_rules;
        self.body_rules = derived.body_rules;
        warnings.extend(more);
        warnings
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
    fn answer_ask(&mut self, answer: Answer) {
        let before = self.session.selected_path();
        let next = self.session.answer(answer);
        self.open_ask(next);
        self.leave_compose_without_draft();
        self.refresh_book();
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
            Some(Ask::Key {
                label,
                question,
                what,
            }) => {
                self.prompt = Some(Prompt::Key {
                    label,
                    question,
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
        if self.session.abortable()
            && let Some(at) = self.pending_keys.iter().position(is_abort)
        {
            self.pending_keys.remove(at);
            self.session.abort();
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

    /// A frame's input in order: keys queue as typed, and the
    /// clipboard's events, which come with no key, wait for the keys
    /// before them (unless a mailbox is on its way in: the keys wait
    /// for it, and a paste does not). While a widget screen (the
    /// built-in editor, a dialog) owns the keys, the clipboard is its
    /// own business.
    fn take_inputs(&mut self, inputs: Vec<Input>, widgets_own_keys: bool) {
        let mut keys = Vec::new();
        for input in inputs {
            match input {
                Input::Key(key) => keys.push(key),
                // Shift+Insert asks for the clipboard there too: the
                // focused text field takes the paste it brings.
                Input::PasteKey(_) if widgets_own_keys => {
                    if let Some(ctx) = &self.ctx {
                        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    }
                }
                Input::Copy | Input::Cut | Input::Paste(_) if widgets_own_keys => {
                    self.copy_event |= input == Input::Copy;
                }
                clip => {
                    self.handle_keys(std::mem::take(&mut keys));
                    self.clipboard(clip);
                }
            }
        }
        self.handle_keys(keys);
    }

    /// Paste, copy and cut go to whatever line has the keyboard, in
    /// the order [`Self::handle_key`] hands out keys: the palette,
    /// the quick filter bar, a line prompt, then the embedded nvim.
    /// With none of them, a paste is dropped (pasted text never runs
    /// as keys) and a copy is the pager's selected page.
    fn clipboard(&mut self, input: Input) {
        let line_open = self.palette_has_keys()
            || self.bar_has_keys()
            || matches!(self.prompt, Some(Prompt::Line { .. }));
        let nvim = match (&self.mode, &mut self.editor) {
            (Mode::NvimEdit, Some((Editor::Nvim(nvim), _))) if self.prompt.is_none() => Some(nvim),
            _ => None,
        };
        match input {
            Input::Key(key) => self.handle_keys(vec![key]),
            Input::PasteKey(key) => match line_open || nvim.is_some() {
                true => {
                    if let Some(ctx) = &self.ctx {
                        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    }
                }
                false => self.handle_keys(vec![key]),
            },
            Input::Paste(raw) if !line_open => {
                if let Some(nvim) = nvim {
                    nvim.paste(&raw);
                }
            }
            Input::Paste(raw) => {
                self.session.clear_notice();
                if self.paste_into_line(&raw) {
                    self.note(rmut_front::editor::paste_cut_note());
                }
            }
            Input::Copy | Input::Cut if !line_open => match nvim {
                Some(nvim) => nvim.input(match input == Input::Copy {
                    true => "<C-c>",
                    false => "<C-x>",
                }),
                None => self.copy_event |= input == Input::Copy,
            },
            Input::Copy | Input::Cut => {
                let text = self.line_text(input == Input::Cut);
                if !text.is_empty() {
                    self.copy_text(text);
                }
            }
        }
    }

    /// Whether the command palette has the keyboard: open, and no
    /// question asked over it.
    pub(crate) fn palette_has_keys(&self) -> bool {
        self.palette.is_some() && self.prompt.is_none()
    }

    /// Whether the quick filter bar has the keyboard: focused, and no
    /// question asked over it.
    pub(crate) fn bar_has_keys(&self) -> bool {
        self.quick.focused && self.prompt.is_none()
    }

    /// R144: what the Edit menu can do now: cut from a line with the
    /// keyboard (or the embedded nvim), copy from one (or what is
    /// selected in the pager), paste into one.
    pub(crate) fn edit_targets(&self) -> (bool, bool, bool) {
        let nvim = matches!(
            (&self.mode, &self.editor),
            (Mode::NvimEdit, Some((Editor::Nvim(_), _)))
        ) && self.prompt.is_none();
        let line = self.palette_has_keys()
            || self.bar_has_keys()
            || matches!(self.prompt, Some(Prompt::Line { .. }));
        let pager = match &self.mode {
            Mode::Pager(pager) => pager.page_selected.is_some() || pager.picked.text.is_some(),
            _ => false,
        };
        (line || nvim, line || nvim || pager, line || nvim)
    }

    /// The Edit menu's Cut, Copy (as the keys' clipboard events) and
    /// Paste (the clipboard asked for, its text then coming as
    /// Ctrl+V's does).
    pub(crate) fn edit_item(&mut self, item: crate::input::Input) {
        match item {
            crate::input::Input::Paste(_) => {
                if let Some(ctx) = &self.ctx {
                    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
            }
            // The keys' Ctrl+C is egui's own copy of a mouse selection;
            // the menu item has to make it (R161).
            crate::input::Input::Copy if self.line_edit().is_none() => match &self.mode {
                Mode::Pager(Pager {
                    page_selected: None,
                    picked:
                        crate::copying::Picked {
                            text: Some(text), ..
                        },
                    ..
                }) => self.copy_text(text.clone()),
                _ => self.clipboard(item),
            },
            other => self.clipboard(other),
        }
    }

    /// A paste into the line with the keyboard; whether it was cut
    /// short.
    fn paste_into_line(&mut self, raw: &str) -> bool {
        let (palette_keys, bar_keys) = (self.palette_has_keys(), self.bar_has_keys());
        if let Some(palette) = self.palette.as_mut().filter(|_| palette_keys) {
            let (line, cut_short) = rmut_front::editor::paste_line(raw, false);
            palette.query.insert_str(&line);
            palette.sel = 0;
            return cut_short;
        }
        if bar_keys {
            let cut_short = self.quick.filter.paste(raw);
            self.quick_apply();
            return cut_short;
        }
        match &mut self.prompt {
            Some(prompt) => prompt.paste(raw).unwrap_or(false),
            None => false,
        }
    }

    /// What Copy takes from the line with the keyboard (its
    /// selection, or with none the whole of it), taken out with `cut`.
    fn line_text(&mut self, cut: bool) -> String {
        let bar = self.bar_has_keys();
        let Some(edit) = self.line_edit() else {
            return String::new();
        };
        let text = match cut {
            true => edit.cut_text(),
            false => edit.copy_text().to_string(),
        };
        if cut {
            self.line_edited(bar);
        }
        text
    }

    /// The line with the keyboard: the palette's query, the filter
    /// bar's words, or a prompt's line (R147).
    pub(crate) fn line_edit(&mut self) -> Option<&mut rmut_front::editor::LineEdit> {
        if self.palette_has_keys() {
            return self.palette.as_mut().map(|p| &mut p.query);
        }
        if self.bar_has_keys() {
            return Some(&mut self.quick.filter.edit);
        }
        self.prompt.as_mut().and_then(Prompt::edit_mut)
    }

    /// The mouse on the line with the keyboard: the cursor placed, a
    /// selection dragged, a word picked (R147).
    pub(crate) fn line_mouse(&mut self, mouse: crate::chrome::LineMouse) {
        use crate::chrome::LineMouse;
        let Some(edit) = self.line_edit() else {
            return;
        };
        match mouse {
            LineMouse::Press(at) => edit.select(at, at),
            LineMouse::Drag(at) => edit.drag_to(at),
            LineMouse::Word(at) => edit.select_word(at),
        }
    }

    /// After the line with the keyboard changed other than by a key:
    /// the palette looks again from the top, the bar filters again.
    pub(crate) fn line_edited(&mut self, bar: bool) {
        if let Some(palette) = &mut self.palette {
            palette.sel = 0;
        }
        if bar {
            self.quick_apply();
        }
    }

    /// A click, spelled as the keys it stands for (`"r"`,
    /// `"<alt+v>"`): queued for the top of the next frame, so a menu
    /// item can never do anything the keyboard cannot.
    /// While a program runs for the window, a click is refused as a
    /// typed key is: a Reply started under the editor would start a
    /// second one and lose the first one's draft.
    pub fn click(&mut self, keys: &str) {
        if self.ready_for_click() {
            self.answer(keys);
        }
    }

    /// Whether a click may act now, saying why not; a click that may
    /// closes the palette and leaves the filter bar.
    fn ready_for_click(&mut self) -> bool {
        if let Some((_, what)) = &self.editor {
            self.note(match what {
                PendingEdit::Shell(_) => "running in the terminal; close it to continue",
                _ => "editing; close the editor to continue",
            });
            return false;
        }
        // The keys go where the keyboard is, and under an open
        // prompt that is the prompt: a menu's Reply would type an `r`
        // into To, a double click would answer it. The menus grey
        // their key items out meanwhile; anything else is refused.
        if self.prompt_first() {
            return false;
        }
        // A click elsewhere closes the palette, as it closes any
        // popup, and a menu item is its keys for the index: never
        // typed into the palette's query or the filter bar.
        self.palette = None;
        self.quick.focused = false;
        true
    }

    /// A menu item's function, through the keys bound to it now (so a
    /// `bind` that moves it moves the item along, and the item does
    /// what those keys do on this screen), or by name, as the palette
    /// runs it, when no key is bound to it.
    pub fn act(&mut self, act: Act) {
        if let Some(keys) = self.act_keys(act) {
            self.click(&keys);
            return;
        }
        if !self.ready_for_click() {
            return;
        }
        match (&self.mode, PagerAction::from_name(act.run.name())) {
            (Mode::Pager(_), Some(action)) if !act.tagged => self.run_pager_action(action),
            _ => self.run_index_action(act.run, act.tagged),
        }
        if !act.then.is_empty() {
            self.answer(act.then);
        }
    }

    /// The keys a menu item queues now, as a macro writes them: the
    /// pager's own key on the pager when it has the function, else
    /// the index's; tag-prefix first for the Tagged menu. None when
    /// one of them has no key.
    pub fn act_keys(&self, act: Act) -> Option<String> {
        let bound = |function: Function| -> Option<String> {
            let pager = match (&self.mode, PagerAction::from_name(function.name())) {
                (Mode::Pager(_), Some(action)) => {
                    self.keymap.pager.iter().find(|&&(_, a)| a == action)
                }
                _ => None,
            };
            let key = match pager {
                Some((key, _)) => key,
                None => &self.keymap.index.iter().find(|&&(_, f)| f == function)?.0,
            };
            Some(key.sequence())
        };
        let prefix = match act.tagged {
            true => bound(Function::TagPrefix)?,
            false => String::new(),
        };
        Some(format!("{prefix}{}{}", bound(act.run)?, act.then))
    }

    /// The modern look's question dialog: a button is its answer's
    /// key, for the prompt it stands for.
    pub fn answer(&mut self, keys: &str) {
        if let Some(seq) = parse_sequence(keys) {
            self.pending_keys.extend(seq);
        }
    }

    /// Whether a prompt is open, which a pointer action must leave
    /// alone; the note says why nothing happened.
    fn prompt_first(&mut self) -> bool {
        if self.prompt.is_none() {
            return false;
        }
        self.note(PROMPT_FIRST);
        true
    }

    /// Select by index-row position (a click on the row): the keys go
    /// back to the list, as in any mail window. Not under an open
    /// prompt, which may be about the selected message.
    pub fn click_row(&mut self, vi: usize) {
        if self.prompt_first() {
            return;
        }
        self.palette = None;
        self.quick.focused = false;
        self.session.select(vi);
    }

    fn handle_key(&mut self, key: KeyEvent) {
        // The rule's dialog has the keyboard while it is up: its
        // fields read the keys themselves.
        if self.rule_form_has_keys() {
            if key.code == KeyCode::Esc {
                self.rule_form = None;
            }
            return;
        }
        // F1 opens the help from anywhere (R137), a question kept for
        // when it closes; not over Preferences, nor to an embedded
        // Neovim, which has its own F1.
        if key.code == KeyCode::F(1)
            && self.prefs.is_none()
            && !self.about
            && !matches!(self.mode, Mode::NvimEdit)
        {
            let here = self.guide_page_here();
            self.open_guide(&here);
            return;
        }
        // The command palette has the keyboard while it is open; it
        // opens on Ctrl+Shift+P, over the index or a message.
        // Ctrl+A selects the whole line, as in any text field (R147);
        // mutt's start of line stays Home's, and Ctrl+A's in the
        // terminal.
        if key.code == KeyCode::Char('a')
            && key.modifiers == rmut_front::KeyModifiers::CONTROL
            && let Some(edit) = self.line_edit()
        {
            edit.select_all();
            return;
        }
        // A question asked over either (the close button's "Quit
        // rmut?") has the keys until it is answered.
        if self.palette_has_keys() {
            self.palette_key(key);
            return;
        }
        // The quick filter bar has the keyboard while it is focused;
        // Ctrl+Shift+K (Thunderbird's key for it) gives it the
        // keyboard, over the index or beside an open message.
        if self.bar_has_keys() {
            self.quick_key(key);
            return;
        }
        if key.code == KeyCode::Char('K')
            && key.modifiers.contains(rmut_front::KeyModifiers::CONTROL)
            && self.prompt.is_none()
            && self.quick_shown()
        {
            self.quick_focus();
            return;
        }
        if key.code == KeyCode::Char('P')
            && key.modifiers.contains(rmut_front::KeyModifiers::CONTROL)
            && matches!(
                self.mode,
                Mode::Index | Mode::Pager(_) | Mode::Compose { .. }
            )
            && self.prompt.is_none()
        {
            self.palette = Some(PaletteState::default());
            self.build_guide();
            return;
        }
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
        if self.intro.is_some() {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter) {
                self.dismiss_intro();
            }
            return;
        }
        if self.prefs.is_some() {
            if key.code == KeyCode::Esc {
                self.prefs_close = true;
            }
            return;
        }
        if self.what_key {
            if key.code == KeyCode::Char('g')
                && key.modifiers.contains(rmut_front::KeyModifiers::CONTROL)
            {
                self.what_key = false;
                self.session.clear_notice();
            } else {
                self.note(rmut_front::keymap::describe_key(&key));
            }
            return;
        }
        // mutt's Esc prefix, in the menus whose keymaps hold Alt keys;
        // a run of digits in the index still ends on a plain Esc.
        let key = if self.prompt.is_none()
            && matches!(
                self.mode,
                Mode::Index | Mode::Pager(_) | Mode::Compose { .. }
            )
            && (!self.number_jump.is_typing() || self.esc.is_pending())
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
            return;
        }
        match &self.mode {
            Mode::NvimEdit => {
                if let Some((Editor::Nvim(nvim), _)) = &mut self.editor
                    && let Some(keys) = crate::nvim::notation(&key)
                {
                    nvim.input(&keys);
                }
            }
            Mode::Edit { .. } => {}
            Mode::Index => self.handle_index_key(key),
            Mode::Pager(_) => self.handle_pager_key(key),
            Mode::Help { .. } => self.handle_help_key(key),
            Mode::Folders(_) => self.handle_folders_key(key),
            Mode::Attach { .. } => self.handle_attach_key(key),
            Mode::Compose { .. } => self.handle_compose_key(key),
            Mode::Postponed { .. } => self.handle_postponed_key(key),
            Mode::Query { .. } => self.handle_query_key(key),
            Mode::Guide { .. } => self.handle_guide_key(key),
            Mode::Urls { .. } => self.handle_urls_key(key),
            Mode::Files { .. } => self.handle_files_key(key),
            Mode::Triage { .. } => self.handle_triage_key(key),
            Mode::Rules { .. } => self.handle_rules_key(key),
            Mode::RuleList { .. } => self.handle_rule_list_key(key),
            Mode::Image { .. } => {
                if matches!(
                    key.code,
                    KeyCode::Char('q') | KeyCode::Char('i') | KeyCode::Esc
                ) && let Mode::Image { back, uri, .. } =
                    std::mem::replace(&mut self.mode, Mode::Index)
                {
                    self.forget_image(&uri);
                    self.mode = *back;
                }
            }
        }
    }

    /// Let egui drop the decoded texture of an image no longer shown:
    /// it keeps every one it was handed until told, and a maildir path
    /// changes with the flags, so the same image comes back under a
    /// new name.
    pub(crate) fn forget_image(&self, uri: &str) {
        if let Some(ctx) = &self.ctx {
            ctx.forget_image(uri);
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
        if self.number_jump.key(&key, &mut self.session) {
            return;
        }
        let Some(action) = self.keymap.lookup_index(&key) else {
            self.tag_next = false;
            return;
        };
        let tagged = std::mem::take(&mut self.tag_next);
        self.run_index_action(action, tagged);
    }

    pub(crate) fn run_index_action(&mut self, action: Function, tagged: bool) {
        if tagged && !action.takes_tagged() {
            self.error(format!("{} does not take the tagged set", action.name()));
            return;
        }
        let page = self.view_size.rows;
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
            FrontOp::CreateRule => self.create_rule(),
            FrontOp::Rules => self.open_rule_list(),
            FrontOp::OpenMailbox(spec) => self.open_mailbox_spec(&spec),
            FrontOp::ErrorHistory(lines) => {
                self.mode = Mode::Help { lines, scroll: 0 };
            }
            FrontOp::WhatKey => {
                self.what_key = true;
                self.note(rmut_front::keymap::WHAT_KEY_PROMPT);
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
                let rows = self.view_size.rows;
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
            FrontOp::Recall => self.recall_postponed(),
            FrontOp::Resend => self.resend_current(),
            FrontOp::RawEdit => {
                // The editor replaces the file a pager is showing, so
                // the pager stands down first.
                if matches!(self.mode, Mode::Pager(_)) {
                    self.mode = Mode::Index;
                }
                self.start_raw_edit();
            }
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
                kind: KeyKind::Ask(KeyAsk::QuitConfirm { .. } | KeyAsk::Purge { quit: true }),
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
        let inputs = ui.ctx().input(|i| crate::input::inputs(&i.events));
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
        self.frame_with(ui, inputs);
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
        self.frame_with(ui, crate::input::inputs(events));
    }

    fn frame_with(&mut self, ui: &mut egui::Ui, inputs: Vec<Input>) {
        let ctx = ui.ctx().clone();
        // Set again below when this frame's Ctrl+C is the pager's.
        self.copy_event = false;
        // Embedded nvim: apply whatever it drew, and when it quits
        // (:wq, :q!) the flow continues as an editor exit does.
        self.ctx = Some(ctx.clone());
        crate::copying::install(&ctx);
        // The terminal child ($EDITOR, `!`): when it closes, its flow
        // continues; while it runs, this window only waits.
        let exited = match &mut self.editor {
            Some((Editor::Nvim(nvim), _)) => {
                nvim.pump();
                nvim.finished.then(|| Ok(nvim.exited_cleanly()))
            }
            Some((Editor::Terminal(child), _)) => match child.try_wait() {
                Ok(Some(status)) => Some(Ok(status.success())),
                Ok(None) => None,
                Err(err) => Some(Err(err)),
            },
            None => None,
        };
        if let Some(exit) = exited
            && let Some((editor, what)) = self.editor.take()
        {
            if matches!(editor, Editor::Nvim(_)) {
                self.mode = Mode::Index;
            }
            // Dropping an embedded nvim reaps its process.
            drop(editor);
            match exit {
                Ok(success) => self.editor_done(what, success),
                Err(err) => self.error(format!("lost the editor: {err}")),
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
        if let Some(step) = self.zoom_step.take()
            && !self.hosted
        {
            ctx.set_zoom_factor(match step {
                ZoomStep::In => (ctx.zoom_factor() * 1.1).min(4.0),
                ZoomStep::Out => (ctx.zoom_factor() / 1.1).max(0.5),
                ZoomStep::Reset => 1.0,
            });
        }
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
                let _ = std::fs::create_dir_all(
                    path.parent().expect("zoom_path ends in rmut/gui-zoom"),
                );
                let _ = std::fs::write(&path, format!("{now}\n"));
            }
        }
        // The plan's G5 notification: new mail while the window is
        // unfocused becomes a desktop notice - only as the fallback,
        // when no $new_mail_command is configured (the session runs
        // that one itself, whatever the front end).
        if let Some(show) = self.new_mail_to_notify(ctx.input(|i| i.focused)) {
            if !self.notifier_tried {
                self.notifier_tried = true;
                let wake = ctx.clone();
                self.notifier = crate::notify::Notifier::start(move || wake.request_repaint());
            }
            match &self.notifier {
                Some(notifier) => notifier.show(show),
                // No bus to the daemon: notify-send, without buttons.
                // Waited for on a thread of its own: a dropped `Child`
                // is neither waited for nor killed, and would stay a
                // zombie until the window closed.
                None => {
                    if let Ok(mut child) = std::process::Command::new("notify-send")
                        .arg(&show.summary)
                        .arg(&show.body)
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                    {
                        std::thread::spawn(move || child.wait());
                    }
                }
            }
        }
        if self.drain_notifier() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // While the keymap owns the keyboard, egui must not run its
        // own focus traversal: Tab is completion here, not
        // focus-next, or the first menu button quietly takes focus
        // and the next Enter "clicks" it. The events were read
        // above; consuming them now hides them from the widgets
        // only. Any focus already granted is surrendered the same
        // way - except when a widget screen (the built-in editor,
        // a dialog) really owns the keys.
        let widgets_own_keys = matches!(self.mode, Mode::Edit { .. })
            || self.prefs.is_some()
            || self.about
            || self.rule_form_has_keys();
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
        self.quick_sync();
        if let Some(wait) = self.quick_tick(std::time::Instant::now()) {
            ctx.request_repaint_after(wait);
        }
        if !inputs.is_empty() {
            if let Some((Editor::Terminal(_), what)) = &self.editor {
                self.note(match what {
                    PendingEdit::Shell(_) => "running in the terminal; close it to continue",
                    _ => "editing in the terminal; close it to continue",
                });
            } else {
                self.keys_this_frame = true;
                self.take_inputs(inputs, widgets_own_keys);
            }
        }
        if matches!(self.editor, Some((Editor::Terminal(_), _))) {
            // Wake soon to notice the editor closing.
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if !self.viewers.is_empty() {
            // A viewer's exit only frees its temp file: no hurry.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        self.refresh_suggestions();
        crate::paint::draw(self, ui);
        // mutt's suspend, asked for this frame: sent at its end, and
        // again until a pass egui keeps carries it (a discarded pass's
        // viewport commands are dropped with it).
        if self.minimize {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            self.minimize = ctx.will_discard();
        }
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

/// The new-mail notice on the desktop, as far as its buttons need.
struct ShownNotice {
    /// The daemon's id for it, once it said.
    id: Option<u32>,
    /// The mailbox open when it went up: its buttons act there only.
    dir: std::path::PathBuf,
    /// The messages it announced.
    arrivals: Vec<rmut_session::Arrival>,
}

/// The command palette's state: what is typed, and the entry the
/// cursor is on.
#[derive(Default)]
pub(crate) struct PaletteState {
    pub(crate) query: rmut_front::editor::LineEdit,
    pub(crate) sel: usize,
}

/// A zoom step the palette asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZoomStep {
    In,
    Out,
    Reset,
}

/// What a pointer action under an open prompt says, and what the
/// menus' key items say on hover meanwhile.
pub(crate) const PROMPT_FIRST: &str = "answer the prompt first (Esc cancels it)";

/// What a screen that would take the built-in editor's place says,
/// and its menu item on hover.
pub(crate) const FINISH_EDITING: &str = "finish the draft in the editor first";

/// The window's own palette entries: what its menus do that no mail
/// function does.
pub(crate) const WINDOW_ENTRIES: [rmut_front::palette::Extra; 9] = [
    rmut_front::palette::Extra {
        name: "preferences",
        describe: "the window's preferences: look, layout, text size, font",
        keys: "",
    },
    rmut_front::palette::Extra {
        name: "zoom-in",
        describe: "make everything in the window larger",
        keys: "Ctrl+=",
    },
    rmut_front::palette::Extra {
        name: "zoom-out",
        describe: "make everything in the window smaller",
        keys: "Ctrl+-",
    },
    rmut_front::palette::Extra {
        name: "zoom-reset",
        describe: "the window back at its usual size",
        keys: "Ctrl+0",
    },
    rmut_front::palette::Extra {
        name: "quick-filter",
        describe: "narrow the index as you type, with unread, flagged and to-me toggles",
        keys: "Ctrl+Shift+K",
    },
    rmut_front::palette::Extra {
        name: "save-filter-as-rule",
        describe: "make a saved rule from what the quick filter holds",
        keys: "",
    },
    rmut_front::palette::Extra {
        name: "choose-files",
        describe: "attach files with the desktop's file chooser",
        keys: "",
    },
    rmut_front::palette::Extra {
        name: "about",
        describe: "about rmut-egui: its version and license",
        keys: "",
    },
    rmut_front::palette::Extra {
        name: "guide",
        describe: "the help: how rmut works, its keys and its settings",
        keys: "F1",
    },
];

impl Gui {
    /// What the palette lists here, and the window's entries that make
    /// sense: the file chooser only on the compose menu, the zoom only
    /// in a window of rmut's own.
    pub(crate) fn palette_entries(&self, query: &str) -> Vec<rmut_front::palette::Entry> {
        use rmut_front::palette::Scope;
        let scope = match self.mode {
            Mode::Index => Scope::Index,
            Mode::Pager(_) => Scope::Pager,
            _ => Scope::Other,
        };
        let composing = matches!(self.mode, Mode::Compose { .. });
        let extra: Vec<_> = WINDOW_ENTRIES
            .into_iter()
            .filter(|e| match e.name {
                "choose-files" => composing,
                "quick-filter" => self.quick_shown(),
                "save-filter-as-rule" => self.quick_shown() && !self.quick.filter.is_empty(),
                n if n.starts_with("zoom-") => !self.hosted,
                _ => true,
            })
            .collect();
        let mut entries = rmut_front::palette::matches(&self.keymap, query, scope, &extra);
        // The help's pages that match, after the functions (R140).
        entries.extend(rmut_front::palette::help_entries(&self.guide.pages, query));
        entries
    }

    /// Run what the palette picked, as its key or menu item would.
    pub(crate) fn run_pick(&mut self, pick: rmut_front::palette::Pick) {
        use rmut_front::palette::Pick;
        match pick {
            Pick::Index(function) => self.run_index_action(function, false),
            Pick::Pager(action) => self.run_pager_action(action),
            Pick::Window("preferences") => {
                self.prefs = Some(crate::app::Prefs::from_config(&self.session.config))
            }
            Pick::Window("zoom-in") => self.zoom_step = Some(ZoomStep::In),
            Pick::Window("zoom-out") => self.zoom_step = Some(ZoomStep::Out),
            Pick::Window("zoom-reset") => self.zoom_step = Some(ZoomStep::Reset),
            Pick::Window("choose-files") => self.choose_files(),
            Pick::Window("about") => self.about = true,
            Pick::Window("guide") => self.open_guide("start-welcome"),
            Pick::Help(target) => self.open_guide(&target),
            Pick::Window("quick-filter") => self.quick_focus(),
            Pick::Window("save-filter-as-rule") => self.create_rule_from_filter(),
            Pick::Window(other) => self.error(format!("{other}: no such palette entry")),
        }
    }

    /// A key in the open palette: letters search, Up and Down move,
    /// Enter runs, Esc closes.
    fn palette_key(&mut self, key: KeyEvent) {
        let Some(palette) = &self.palette else {
            return;
        };
        let found = self.palette_entries(&palette.query.buf);
        let Some(palette) = &mut self.palette else {
            return;
        };
        match key.code {
            KeyCode::Esc => self.palette = None,
            KeyCode::Char('g') if key.modifiers.contains(rmut_front::KeyModifiers::CONTROL) => {
                self.palette = None
            }
            KeyCode::Enter => {
                let pick = found.get(palette.sel).map(|e| e.pick.clone());
                self.palette = None;
                if let Some(pick) = pick {
                    self.run_pick(pick);
                }
            }
            KeyCode::Down => palette.sel = (palette.sel + 1).min(found.len().saturating_sub(1)),
            KeyCode::Up => palette.sel = palette.sel.saturating_sub(1),
            KeyCode::Tab => {}
            // The line editor's keys type, move and select (R147).
            _ => {
                let before = palette.query.buf.clone();
                palette.query.key(key);
                if palette.query.buf != before {
                    palette.sel = 0;
                }
            }
        }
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

/// The config as the window colors it: `[gui.colors]` laid over
/// `[colors]`, so the window can wear its own palette while the
/// terminal keeps the shared one.
fn gui_colored(config: &rmut_core::config::Config) -> rmut_core::config::Config {
    let mut config = config.clone();
    for (key, value) in &config.gui.colors {
        config.colors.insert(key.clone(), value.clone());
    }
    config
}

/// The Preferences dialog's working copy: each change takes effect in
/// the running window as it is made, and closing the dialog keeps what
/// changed in the overlay file.
#[derive(Clone, PartialEq)]
pub struct Prefs {
    pub size: f32,
    pub font: String,
    pub terminal: String,
    /// The canvas colors are the dialog's to set: off, the look's
    /// palette holds and the two below are left unwritten.
    pub custom_colors: bool,
    pub background: eframe::egui::Color32,
    pub foreground: eframe::egui::Color32,
    pub proportional: bool,
    pub inline_images: bool,
    /// text/html rendered as text (off: mutt's raw source view).
    pub html_text: bool,
    pub editor: EditorMode,
    pub look: rmut_core::config::GuiLook,
    pub layout: rmut_core::config::GuiLayout,
    pub appearance: rmut_core::config::Appearance,
    /// The section the dialog shows: 0 appearance, 1 reading, 2
    /// compose, 3 keys.
    pub section: usize,
    /// What the Keys section is narrowed to.
    pub keys_filter: String,
    /// The font and terminal boxes as typed: they reach `font` and
    /// `terminal` on Enter or when the box is left, not per letter (a
    /// half-typed font path would be loaded at every key).
    pub font_edit: String,
    pub terminal_edit: String,
    /// The window's size, in the desktop's points, as the dialog has
    /// it: read from the window when it first draws, asked of the
    /// window when changed. Not a setting: the window remembers its
    /// size itself ([`crate::geometry`]).
    pub window_size: Option<eframe::egui::Vec2>,
    /// The size last asked of the window (or read from it).
    pub window_size_sent: Option<eframe::egui::Vec2>,
    /// The sliders' size while one is held: it reaches `window_size`
    /// when let go, so the window (and the dialog centred in it) does
    /// not move under the pointer.
    pub window_size_edit: Option<eframe::egui::Vec2>,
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
            custom_colors: config.gui.background.is_some() || config.gui.foreground.is_some(),
            background,
            foreground,
            proportional: config.gui.proportional.unwrap_or(false),
            inline_images: config.gui.inline_images.unwrap_or(true),
            html_text: config.pager.html_as_text(),
            editor: config.gui.editor_mode(),
            look: config.gui.look(),
            layout: config.gui.layout(),
            appearance: config.gui.appearance(),
            section: 0,
            keys_filter: String::new(),
            font_edit: config.gui.font.clone().unwrap_or_default(),
            terminal_edit: config.gui.terminal.clone().unwrap_or_default(),
            window_size: None,
            window_size_sent: None,
            window_size_edit: None,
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
        (&mut gui.look, saved.look),
        (&mut gui.layout, saved.layout),
        (&mut gui.appearance, saved.appearance),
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

/// The window's fonts for its look: the bundled faces and icons, and
/// `[gui] font` in front of them as the face for everything. A file
/// that cannot be read is said and skipped, never fatal.
pub fn install_fonts(ctx: &eframe::egui::Context, gui: &rmut_core::config::Gui) {
    let user = gui
        .font
        .as_deref()
        .filter(|p| !p.trim().is_empty())
        .and_then(|path| {
            let expanded = rmut_session::expand_tilde(path);
            match std::fs::read(&expanded) {
                Ok(bytes) => Some(bytes),
                Err(err) => {
                    eprintln!(
                        "rmut-egui: cannot read [gui] font {}: {err}",
                        expanded.display()
                    );
                    None
                }
            }
        });
    ctx.set_fonts(crate::look::fonts(gui.look(), user.as_deref()));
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
