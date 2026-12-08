//! Default keybindings plus config remaps ([keys.index] / [keys.pager],
//! `action = "key"`). Key syntax: a single character, or `ctrl+x` /
//! `alt+x`, or a name: enter, esc, space, tab, backspace, up, down,
//! left, right, pgup, pgdn, home, end.

use std::collections::HashMap;

use crate::key::{KeyCode, KeyEvent, KeyModifiers};
use rmut_session::Function;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyPattern {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

impl KeyPattern {
    fn plain(code: KeyCode) -> Self {
        KeyPattern {
            code,
            mods: KeyModifiers::NONE,
        }
    }

    fn ch(c: char) -> Self {
        Self::plain(KeyCode::Char(c))
    }

    fn ctrl(c: char) -> Self {
        KeyPattern {
            code: KeyCode::Char(c),
            mods: KeyModifiers::CONTROL,
        }
    }

    fn alt(c: char) -> Self {
        KeyPattern {
            code: KeyCode::Char(c),
            mods: KeyModifiers::ALT,
        }
    }

    /// Shift is the letter's own (a terminal reports 'F' with it), so
    /// it is not asked for, except that Shift+Tab is mutt's `<BackTab>`,
    /// a key of its own: it runs nothing bound to Tab (R142).
    pub fn matches(&self, key: &KeyEvent) -> bool {
        self.code == key.code
            && key.modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT) == self.mods
            && !(key.code == KeyCode::Tab && key.modifiers.contains(KeyModifiers::SHIFT))
    }

    pub fn display(&self) -> String {
        let base = match self.code {
            KeyCode::Char(' ') => "Space".to_string(),
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Enter => "Enter".into(),
            KeyCode::Esc => "Esc".into(),
            KeyCode::Tab => "Tab".into(),
            KeyCode::Backspace => "Backspace".into(),
            KeyCode::Up => "Up".into(),
            KeyCode::Down => "Down".into(),
            KeyCode::Left => "Left".into(),
            KeyCode::Right => "Right".into(),
            KeyCode::Delete => "Delete".into(),
            KeyCode::PageUp => "PgUp".into(),
            KeyCode::PageDown => "PgDn".into(),
            KeyCode::Home => "Home".into(),
            KeyCode::End => "End".into(),
            KeyCode::F(n) => format!("F{n}"),
            other => format!("{other:?}"),
        };
        if self.mods.contains(KeyModifiers::CONTROL) {
            // A capital under Control is the letter with Shift held:
            // the window tells the two apart.
            match self.code {
                KeyCode::Char(c) if c.is_ascii_uppercase() => format!("Ctrl+Shift+{base}"),
                _ => format!("Ctrl+{base}"),
            }
        } else if self.mods.contains(KeyModifiers::ALT) {
            format!("Alt+{base}")
        } else {
            base
        }
    }
}

impl KeyPattern {
    /// The key as a macro writes it (`d`, `<alt+v>`, `<enter>`), so
    /// that [`parse_sequence`] reads it back as this key.
    pub fn sequence(&self) -> String {
        if self.mods == KeyModifiers::NONE
            && let KeyCode::Char(c) = self.code
            && c != '<'
            && c != ' '
        {
            return c.to_string();
        }
        let mut out = String::from("<");
        if self.mods.contains(KeyModifiers::CONTROL) {
            out.push_str("ctrl+");
        }
        if self.mods.contains(KeyModifiers::ALT) {
            out.push_str("alt+");
        }
        match self.code {
            KeyCode::Char(' ') => out.push_str("space"),
            KeyCode::Char(c) => out.push(c),
            code => out.push_str(&KeyPattern::plain(code).display().to_lowercase()),
        }
        out.push('>');
        out
    }
}

fn strip_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    (s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix))
        .then(|| &s[prefix.len()..])
}

pub fn parse_key(input: &str) -> Option<KeyPattern> {
    let mut mods = KeyModifiers::NONE;
    let mut rest = input.trim();
    loop {
        if let Some(r) = strip_ci(rest, "ctrl+") {
            mods |= KeyModifiers::CONTROL;
            rest = r;
        } else if let Some(r) = strip_ci(rest, "alt+") {
            mods |= KeyModifiers::ALT;
            rest = r;
        } else {
            break;
        }
    }
    let code = match rest.to_lowercase().as_str() {
        "enter" | "return" => KeyCode::Enter,
        "esc" | "escape" => KeyCode::Esc,
        "space" => KeyCode::Char(' '),
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "pgup" | "pageup" => KeyCode::PageUp,
        "pgdn" | "pagedown" => KeyCode::PageDown,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        f if f.len() > 1
            && f.starts_with('f')
            && f[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) =>
        {
            KeyCode::F(f[1..].parse().ok()?)
        }
        _ => {
            let mut chars = rest.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            KeyCode::Char(c)
        }
    };
    Some(KeyPattern { code, mods })
}

rmut_core::named_enum! {
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum PagerAction {
        Back => "back", "back to the index";
        Down => "down", "scroll down one line";
        Up => "up", "scroll up one line";
        PageDown => "page-down", "page down";
        PageUp => "page-up", "page up";
        HalfDown => "half-down", "scroll down half a page";
        HalfUp => "half-up", "scroll up half a page";
        Top => "top", "jump to the top";
        Bottom => "bottom", "jump to the bottom";
        ToggleQuoted => "toggle-quoted", "show/hide quoted text";
        SkipQuoted => "skip-quoted", "skip past the quoted text below";
        NextMsg => "next", "open next message";
        PrevMsg => "previous", "open previous message";
        NextUndeleted => "next-undeleted", "open next undeleted message";
        PrevUndeleted => "previous-undeleted", "open previous undeleted message";
        Delete => "delete", "delete and advance";
        Undelete => "undelete", "unmark deletion";
        Flag => "flag", "toggle flagged mark";
        ToggleNew => "toggle-new", "toggle read/unread (unbound here: N is the backwards search)";
        Tag => "tag", "toggle the tag on this message";
        Undo => "undo", "cancel a held send, or undo the last mark change";
        Redraw => "refresh", "repaint the screen";
        Suspend => "suspend", "suspend rmut (fg brings it back)";
        Headers => "headers", "toggle full headers";
        Search => "search", "search the displayed text (unlike the index /, which matches messages)";
        SearchNext => "search-next", "next match of the pager search";
        SearchPrev => "search-prev", "previous match of the pager search";
        SearchToggle => "search-toggle", "toggle the search highlighting";
        Attachments => "attachments", "list message parts";
        Compose => "compose", "compose a new message";
        Reply => "reply", "reply to sender";
        GroupReply => "group-reply", "reply to all";
        ListReply => "list-reply", "reply to the mailing list only";
        Forward => "forward", "forward message";
        Print => "print", "pipe message to the print command";
        Save => "save", "save (copy + mark deleted) to a mailbox";
        Copy => "copy", "copy to a mailbox (original stays)";
        DecryptSave => "decrypt-save", "decrypt-save: the message decrypted, original deleted";
        DecryptCopy => "decrypt-copy", "decrypt-copy: the message decrypted";
        ExtractKeys => "extract-keys", "import the PGP keys in the message into gpg";
        MailKey => "mail-key", "mail a PGP public key";
        Pipe => "pipe", "pipe raw message to a shell command";
        Bounce => "bounce", "bounce (resend) message to new recipients";
        Resend => "resend", "edit the message as a new draft";
        Edit => "edit", "edit the raw message and replace it";
        CreateAlias => "create-alias", "add an address of the message to the alias file";
        EnterCommand => "enter-command", "run a config command (set/bind/macro/color/...)";
        Help => "help", "this help";
        ListAction => "list-action", "act on the message's List-* headers (subscribe, help, ...)";
        ErrorHistory => "error-history", "show the recent errors";
        WhatKey => "what-key", "say what a key is (Ctrl+G ends it)";
        Urls => "urls", "list the message's links, to open or copy one";
        /// The body, as shown, to the clipboard.
        CopyBody => "copy-body", "copy the message body to the clipboard";
    }
}

/// A pager action that acts on the message behind the pager: moves
/// to another one or changes its flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageAction {
    NextMsg,
    NextUndeleted,
    PrevMsg,
    PrevUndeleted,
    Delete,
    Undelete,
    Flag,
    ToggleNew,
    Tag,
}

impl PagerAction {
    /// Acts on the message behind the pager: moves to another one or
    /// changes its flags. A pager over one attachment part refuses
    /// these, as mutt's does ("Not available in this menu.").
    pub fn acts_on_message(self) -> bool {
        self.message_action().is_some()
    }

    /// The action as one on the message behind the pager, the ones
    /// [`crate::pager::apply`] makes; None for the rest. Every action
    /// is named, so a new one has to say which it is.
    pub fn message_action(self) -> Option<MessageAction> {
        use PagerAction::*;
        Some(match self {
            NextMsg => MessageAction::NextMsg,
            NextUndeleted => MessageAction::NextUndeleted,
            PrevMsg => MessageAction::PrevMsg,
            PrevUndeleted => MessageAction::PrevUndeleted,
            Delete => MessageAction::Delete,
            Undelete => MessageAction::Undelete,
            Flag => MessageAction::Flag,
            ToggleNew => MessageAction::ToggleNew,
            Tag => MessageAction::Tag,
            Back | Down | Up | PageDown | PageUp | HalfDown | HalfUp | Top | Bottom
            | ToggleQuoted | SkipQuoted | Headers | Search | SearchNext | SearchPrev
            | SearchToggle | CopyBody | Compose | Reply | GroupReply | ListReply | Forward
            | Print | Save | Copy | DecryptSave | DecryptCopy | ExtractKeys | MailKey | Pipe
            | Bounce | Resend | Edit | CreateAlias | EnterCommand | Help | ListAction
            | ErrorHistory | WhatKey | Urls | Attachments | Redraw | Suspend | Undo => {
                return None;
            }
        })
    }

    /// The index function a pager action is, run on the message the
    /// pager shows (never the tagged set): the session does it, as it
    /// does from the index, and hands back what is left for a screen.
    /// None for what only a pager has: its scrolling, its own search
    /// and layout, the moves and marks [`crate::pager::apply`] makes
    /// with mutt's pager rules, and copy-body, which copies the part
    /// on screen rather than the message.
    pub fn function(self) -> Option<Function> {
        use PagerAction::*;
        Some(match self {
            Compose => Function::Compose,
            Reply => Function::Reply,
            GroupReply => Function::GroupReply,
            ListReply => Function::ListReply,
            Forward => Function::Forward,
            Print => Function::Print,
            Save => Function::Save,
            Copy => Function::Copy,
            DecryptSave => Function::DecryptSave,
            DecryptCopy => Function::DecryptCopy,
            ExtractKeys => Function::ExtractKeys,
            MailKey => Function::MailKey,
            Pipe => Function::Pipe,
            Bounce => Function::Bounce,
            Resend => Function::Resend,
            Edit => Function::Edit,
            CreateAlias => Function::CreateAlias,
            EnterCommand => Function::EnterCommand,
            Help => Function::Help,
            ListAction => Function::ListAction,
            ErrorHistory => Function::ErrorHistory,
            WhatKey => Function::WhatKey,
            Urls => Function::Urls,
            Attachments => Function::Attachments,
            Redraw => Function::Redraw,
            Suspend => Function::Suspend,
            Undo => Function::Undo,
            Back | Down | Up | PageDown | PageUp | HalfDown | HalfUp | Top | Bottom
            | ToggleQuoted | SkipQuoted | NextMsg | PrevMsg | NextUndeleted | PrevUndeleted
            | Delete | Undelete | Flag | ToggleNew | Tag | Headers | Search | SearchNext
            | SearchPrev | SearchToggle | CopyBody => return None,
        })
    }

    pub fn from_name(name: &str) -> Option<PagerAction> {
        // mutt's pager calls toggle-new "mark-as-new".
        let name = match name {
            "mark-as-new" => "toggle-new",
            other => other,
        };
        PagerAction::all()
            .iter()
            .copied()
            .find(|a| a.name() == name)
    }
}

/// A key on a screen of text to read (help, the error history):
/// scrolls `scroll` over `lines` rows, `page` to a screen. True when
/// the key leaves the screen.
pub fn text_screen_key(code: KeyCode, scroll: &mut usize, lines: usize, page: usize) -> bool {
    let max = lines.saturating_sub(page);
    match code {
        KeyCode::Char('q' | 'i' | '?') | KeyCode::Esc => return true,
        KeyCode::Char('j') | KeyCode::Down => *scroll = (*scroll + 1).min(max),
        KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
        KeyCode::Char(' ') | KeyCode::PageDown => *scroll = (*scroll + page).min(max),
        KeyCode::Char('-') | KeyCode::PageUp => *scroll = scroll.saturating_sub(page),
        KeyCode::Home => *scroll = 0,
        KeyCode::End => *scroll = max,
        _ => {}
    }
    false
}

/// mutt's what-key prompt.
pub const WHAT_KEY_PROMPT: &str = "Enter keys (^G to abort): ";

/// mutt's what-key line: the key's name, and its byte value in octal
/// and decimal when it has one (mutt prints the curses code).
pub fn describe_key(key: &KeyEvent) -> String {
    let name = KeyPattern {
        code: key.code,
        mods: key.modifiers,
    }
    .display();
    let value = match key.code {
        KeyCode::Char(c)
            if key.modifiers.contains(KeyModifiers::CONTROL) && c.is_ascii_alphabetic() =>
        {
            Some(c.to_ascii_lowercase() as u32 - 96)
        }
        KeyCode::Char(c)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT) =>
        {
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

/// A key sequence for macros: literal characters plus key names in
/// angle brackets (`<enter>`, `<esc>`, `<ctrl+x>`, everything
/// `parse_key` accepts). None on an unknown name or an unclosed `<`.
pub fn parse_sequence(input: &str) -> Option<Vec<KeyEvent>> {
    let mut out = Vec::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut name = String::new();
            loop {
                match chars.next() {
                    Some('>') => break,
                    Some(c) => name.push(c),
                    None => return None,
                }
            }
            let p = parse_key(&name)?;
            out.push(KeyEvent::new(p.code, p.mods));
        } else {
            out.push(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
    }
    Some(out)
}

pub struct Keymap {
    pub index: Vec<(KeyPattern, Function)>,
    pub pager: Vec<(KeyPattern, PagerAction)>,
    /// Macros: trigger → (replayed events, the sequence as written,
    /// kept for the help screen). Checked before the action bindings,
    /// so a macro shadows a binding on the same key (like mutt).
    pub macros_index: Vec<(KeyPattern, Vec<KeyEvent>, String)>,
    pub macros_pager: Vec<(KeyPattern, Vec<KeyEvent>, String)>,
}

/// A config table in name order. A HashMap's own order changes from
/// run to run, and where two entries meet on one key the order is
/// what decides.
fn sorted(table: &HashMap<String, String>) -> Vec<(&String, &String)> {
    let mut entries: Vec<_> = table.iter().collect();
    entries.sort();
    entries
}

/// One menu's defaults with the config's `[keys.<menu>]` laid over
/// them: an action keeps one key, a key one action. Two actions named
/// onto one key: the later name wins, and the clash is a warning.
fn overrides<A: Copy + PartialEq>(
    mut map: Vec<(KeyPattern, A)>,
    over: &HashMap<String, String>,
    menu: &str,
    from_name: impl Fn(&str) -> Option<A>,
    warnings: &mut Vec<String>,
) -> Vec<(KeyPattern, A)> {
    let mut named: Vec<(KeyPattern, &str)> = Vec::new();
    for (action_name, key_str) in sorted(over) {
        let (Some(action), Some(key)) = (from_name(action_name), parse_key(key_str)) else {
            warnings.push(format!("bad {menu} binding {action_name} = {key_str:?}"));
            continue;
        };
        if let Some((_, earlier)) = named.iter().find(|(k, _)| *k == key) {
            warnings.push(format!(
                "{menu}: {earlier} and {action_name} are both bound to {key_str:?}; \
                 {action_name} wins"
            ));
        }
        named.retain(|(k, _)| *k != key);
        named.push((key, action_name));
        map.retain(|(k, a)| *a != action && *k != key);
        map.push((key, action));
    }
    map
}

fn index_defaults() -> Vec<(KeyPattern, Function)> {
    use Function::*;
    use KeyCode as K;
    vec![
        (KeyPattern::ch('q'), Quit),
        (KeyPattern::ch('x'), Abort),
        (KeyPattern::ch('j'), Down),
        (KeyPattern::plain(K::Down), Down),
        (KeyPattern::ch('k'), Up),
        (KeyPattern::plain(K::Up), Up),
        (KeyPattern::plain(K::PageDown), PageDown),
        (KeyPattern::ctrl('f'), PageDown),
        (KeyPattern::plain(K::PageUp), PageUp),
        (KeyPattern::ctrl('b'), PageUp),
        (KeyPattern::ch(' '), PageDown),
        (KeyPattern::ch('='), First),
        (KeyPattern::plain(K::Home), First),
        (KeyPattern::ch('*'), Last),
        (KeyPattern::plain(K::End), Last),
        (KeyPattern::plain(K::Enter), View),
        (KeyPattern::ch('d'), Delete),
        (KeyPattern::ch('u'), Undelete),
        (KeyPattern::ch('F'), Flag),
        (KeyPattern::ch('N'), ToggleNew),
        (KeyPattern::alt('a'), MarkAllRead),
        (KeyPattern::ch('$'), Sync),
        (KeyPattern::ch('m'), Compose),
        (KeyPattern::ch('r'), Reply),
        (KeyPattern::ch('g'), GroupReply),
        (KeyPattern::ch('L'), ListReply),
        (KeyPattern::ch('f'), Forward),
        (KeyPattern::ch('o'), Sort),
        (KeyPattern::ch('l'), Limit),
        (KeyPattern::ch('/'), Search),
        (KeyPattern::alt('/'), SearchReverse),
        (KeyPattern::ch('n'), SearchNext),
        (KeyPattern::plain(K::Tab), NextNew),
        (
            KeyPattern {
                code: K::Tab,
                mods: KeyModifiers::ALT,
            },
            PrevNew,
        ),
        (KeyPattern::ch('c'), ChangeMailbox),
        (KeyPattern::alt('c'), ChangeMailboxReadOnly),
        (KeyPattern::ch('y'), Folders),
        (KeyPattern::ch('v'), Attachments),
        (KeyPattern::alt('v'), FoldThread),
        (KeyPattern::alt('V'), FoldAll),
        (KeyPattern::ch('p'), Print),
        (KeyPattern::ch('t'), Tag),
        (KeyPattern::ch(';'), TagPrefix),
        (KeyPattern::alt('d'), DeleteThread),
        (KeyPattern::alt('u'), UndeleteThread),
        (KeyPattern::alt('t'), TagThread),
        (KeyPattern::ctrl('d'), DeleteSubthread),
        (KeyPattern::ctrl('u'), UndeleteSubthread),
        (KeyPattern::alt('n'), NextThread),
        (KeyPattern::alt('p'), PrevThread),
        (KeyPattern::ch('#'), BreakThread),
        (KeyPattern::ch('&'), LinkThreads),
        (KeyPattern::ctrl('r'), ReadThread),
        (KeyPattern::alt('r'), ReadSubthread),
        (KeyPattern::ch('P'), ParentMessage),
        (KeyPattern::ch('Y'), EditLabel),
        (KeyPattern::ch('V'), ShowVersion),
        (KeyPattern::alt('l'), ShowLimit),
        (KeyPattern::ch('@'), DisplayAddress),
        (KeyPattern::ch('%'), ToggleWrite),
        (KeyPattern::ch('H'), PageTop),
        (KeyPattern::ch('M'), PageMiddle),
        (KeyPattern::ch('z'), Undo),
        (KeyPattern::ch('D'), DeletePattern),
        (KeyPattern::ch('U'), UndeletePattern),
        (KeyPattern::ch('T'), TagPattern),
        (KeyPattern::ctrl('t'), UntagPattern),
        (KeyPattern::ch('G'), FetchMail),
        (KeyPattern::ch('s'), Save),
        (KeyPattern::ch('C'), Copy),
        (KeyPattern::alt('s'), DecodeSave),
        (KeyPattern::alt('C'), DecodeCopy),
        (KeyPattern::ctrl('k'), ExtractKeys),
        (KeyPattern::alt('k'), MailKey),
        (KeyPattern::ch('|'), Pipe),
        (KeyPattern::ch('b'), Bounce),
        (KeyPattern::ch('e'), Edit),
        (KeyPattern::alt('e'), Resend),
        (KeyPattern::ch('B'), SidebarToggle),
        (KeyPattern::ctrl('n'), SidebarNext),
        (KeyPattern::ctrl('p'), SidebarPrev),
        (KeyPattern::ctrl('o'), SidebarOpen),
        (KeyPattern::ch('a'), CreateAlias),
        (KeyPattern::ch('Q'), Query),
        (KeyPattern::ch('X'), Notmuch),
        (KeyPattern::ch(':'), EnterCommand),
        (KeyPattern::ch('!'), Shell),
        (KeyPattern::ctrl('l'), Redraw),
        (KeyPattern::ctrl('z'), Suspend),
        (KeyPattern::ch('?'), Help),
        (KeyPattern::ch('~'), MarkMessage),
        (KeyPattern::alt('L'), ListAction),
        // rmut's own; mutt binds nothing to Esc i.
        (KeyPattern::alt('i'), Triage),
        (KeyPattern::ctrl('k'), ExtractKeys),
        (KeyPattern::alt('k'), MailKey),
    ]
}

/// An rmut action name or a mutt function name, resolved to the rmut
/// name the key tables use. None when the menu has no such function.
/// Both front ends bind keys through this, so `:bind` and `:macro`
/// accept the same names in the terminal and in the window.
pub fn resolve_function(menu: rmut_core::command::Menu, name: &str) -> Option<String> {
    if menu == rmut_core::command::Menu::Index {
        if Function::from_name(name).is_some() {
            return Some(name.to_string());
        }
        let mapped = rmut_core::muttrc::index_function(name)?;
        Function::from_name(mapped).map(|_| mapped.to_string())
    } else {
        if PagerAction::from_name(name).is_some() {
            return Some(name.to_string());
        }
        let mapped = rmut_core::muttrc::pager_function(name)?;
        PagerAction::from_name(mapped).map(|_| mapped.to_string())
    }
}

fn pager_defaults() -> Vec<(KeyPattern, PagerAction)> {
    use KeyCode as K;
    use PagerAction::*;
    vec![
        (KeyPattern::ch('q'), Back),
        (KeyPattern::ch('i'), Back),
        (KeyPattern::plain(K::Esc), Back),
        // mutt's pager: Enter/Backspace scroll one line; j/k and the
        // arrows move between messages (next-/previous-undeleted).
        (KeyPattern::plain(K::Enter), Down),
        (KeyPattern::plain(K::Backspace), Up),
        (KeyPattern::ch('j'), NextUndeleted),
        (KeyPattern::plain(K::Down), NextUndeleted),
        (KeyPattern::plain(K::Right), NextUndeleted),
        (KeyPattern::ch('k'), PrevUndeleted),
        (KeyPattern::plain(K::Up), PrevUndeleted),
        (KeyPattern::plain(K::Left), PrevUndeleted),
        (KeyPattern::ch(' '), PageDown),
        (KeyPattern::plain(K::PageDown), PageDown),
        (KeyPattern::ch('-'), PageUp),
        (KeyPattern::plain(K::PageUp), PageUp),
        (KeyPattern::ctrl('d'), HalfDown),
        (KeyPattern::ctrl('u'), HalfUp),
        (KeyPattern::plain(K::Home), Top),
        (KeyPattern::plain(K::End), Bottom),
        (KeyPattern::ch('T'), ToggleQuoted),
        (KeyPattern::ch('S'), SkipQuoted),
        (KeyPattern::ch('J'), NextMsg),
        (KeyPattern::ch('K'), PrevMsg),
        (KeyPattern::ch('d'), Delete),
        (KeyPattern::ch('u'), Undelete),
        (KeyPattern::ch('F'), Flag),
        (KeyPattern::ch('t'), Tag),
        // toggle-new has no default key here: mutt's N is rmut's
        // backwards pager search. `:bind pager <key> toggle-new`.
        (KeyPattern::ch('z'), Undo),
        (KeyPattern::ctrl('l'), Redraw),
        (KeyPattern::ctrl('z'), Suspend),
        (KeyPattern::ch('h'), Headers),
        (KeyPattern::ch('/'), Search),
        (KeyPattern::ch('n'), SearchNext),
        (KeyPattern::ch('N'), SearchPrev),
        (KeyPattern::ch('\\'), SearchToggle),
        (KeyPattern::ch('v'), Attachments),
        (KeyPattern::ch('m'), Compose),
        (KeyPattern::ch('r'), Reply),
        (KeyPattern::ch('g'), GroupReply),
        (KeyPattern::ch('L'), ListReply),
        (KeyPattern::ch('f'), Forward),
        (KeyPattern::ch('p'), Print),
        (KeyPattern::ch('s'), Save),
        (KeyPattern::ch('C'), Copy),
        (KeyPattern::ch('|'), Pipe),
        (KeyPattern::ch('b'), Bounce),
        (KeyPattern::ch('e'), Edit),
        (KeyPattern::alt('e'), Resend),
        (KeyPattern::ch('a'), CreateAlias),
        (KeyPattern::ch(':'), EnterCommand),
        (KeyPattern::ch('?'), Help),
        (KeyPattern::alt('L'), ListAction),
        // urlview's customary key in a mutt setup; the index has
        // Ctrl+B for page-up, so `urls` has no key there.
        (KeyPattern::ctrl('b'), Urls),
        // Free in mutt's pager; the URL list's copy key too.
        (KeyPattern::ch('y'), CopyBody),
    ]
}

impl Keymap {
    /// Defaults with config remaps applied: a remap unbinds the action's
    /// default keys and whatever the new key was bound to. Macros come
    /// from [macros.index]/[macros.pager], `key = "sequence"`.
    pub fn with_config(
        index_over: &HashMap<String, String>,
        pager_over: &HashMap<String, String>,
        macros_index: &HashMap<String, String>,
        macros_pager: &HashMap<String, String>,
    ) -> (Keymap, Vec<String>) {
        let mut warnings = Vec::new();
        let index = overrides(
            index_defaults(),
            index_over,
            "index",
            Function::from_name,
            &mut warnings,
        );
        let pager = overrides(
            pager_defaults(),
            pager_over,
            "pager",
            PagerAction::from_name,
            &mut warnings,
        );
        let mut macros = |table: &HashMap<String, String>, menu: &str| {
            let mut out = Vec::new();
            for (key_str, seq_str) in sorted(table) {
                let (Some(key), Some(seq)) = (parse_key(key_str), parse_sequence(seq_str)) else {
                    warnings.push(format!("bad {menu} macro {key_str} = {seq_str:?}"));
                    continue;
                };
                out.push((key, seq, seq_str.clone()));
            }
            out
        };
        let macros_index = macros(macros_index, "index");
        let macros_pager = macros(macros_pager, "pager");
        (
            Keymap {
                index,
                pager,
                macros_index,
                macros_pager,
            },
            warnings,
        )
    }

    /// The macro sequence bound to this key, if any.
    pub fn lookup_index_macro(&self, key: &KeyEvent) -> Option<&[KeyEvent]> {
        self.macros_index
            .iter()
            .find(|(p, _, _)| p.matches(key))
            .map(|(_, seq, _)| seq.as_slice())
    }

    pub fn lookup_pager_macro(&self, key: &KeyEvent) -> Option<&[KeyEvent]> {
        self.macros_pager
            .iter()
            .find(|(p, _, _)| p.matches(key))
            .map(|(_, seq, _)| seq.as_slice())
    }

    pub fn lookup_index(&self, key: &KeyEvent) -> Option<Function> {
        self.index
            .iter()
            .find(|(p, _)| p.matches(key))
            .map(|&(_, a)| a)
    }

    pub fn lookup_pager(&self, key: &KeyEvent) -> Option<PagerAction> {
        self.pager
            .iter()
            .find(|(p, _)| p.matches(key))
            .map(|&(_, a)| a)
    }

    /// The index keys bound to `function`, as they read.
    pub fn index_keys(&self, function: Function) -> Vec<String> {
        self.index
            .iter()
            .filter(|&&(_, a)| a == function)
            .map(|(k, _)| k.display())
            .collect()
    }

    /// The pager keys bound to `action`, as they read.
    pub fn pager_keys(&self, action: PagerAction) -> Vec<String> {
        self.pager
            .iter()
            .filter(|&&(_, a)| a == action)
            .map(|(k, _)| k.display())
            .collect()
    }

    /// Lines for the help screen, grouped and ordered by action.
    pub fn help_lines(&self) -> Vec<String> {
        // What the three %Z characters in an index row mean, first:
        // the letters are mutt's, and nothing else on screen says.
        let mut lines: Vec<String> = [
            "Index marks (%Z: status, flag, recipient)",
            "",
            "  status     N new   O old (unread)   r replied   D deleted",
            "  flag       ! flagged",
            "  recipient  + only to you   T to you and others   C cc to you",
            "             F from you   L to a subscribed list   * tagged",
            "",
            "Index keys",
            "",
        ]
        .map(String::from)
        .to_vec();
        for &action in Function::all() {
            let keys: Vec<String> = self
                .index
                .iter()
                .filter(|&&(_, a)| a == action)
                .map(|(k, _)| k.display())
                .collect();
            if !keys.is_empty() {
                lines.push(format!("  {:<16} {}", keys.join(" "), action.describe()));
            }
        }
        lines.extend([String::new(), "Pager keys".to_string(), String::new()]);
        for &action in PagerAction::all() {
            let keys: Vec<String> = self
                .pager
                .iter()
                .filter(|&&(_, a)| a == action)
                .map(|(k, _)| k.display())
                .collect();
            if !keys.is_empty() {
                lines.push(format!("  {:<16} {}", keys.join(" "), action.describe()));
            }
        }
        for (title, table) in [
            ("Index macros", &self.macros_index),
            ("Pager macros", &self.macros_pager),
        ] {
            if !table.is_empty() {
                lines.extend([String::new(), title.to_string(), String::new()]);
                for (key, _, raw) in table {
                    lines.push(format!("  {:<16} {raw}", key.display()));
                }
            }
        }
        lines.extend(
            [
                "",
                "Patterns (limit/search)",
                "",
                "  ~f x  from       ~s x  subject     ~b x  body",
                "  ~t x  to         ~c x  cc          ~C x  to or cc",
                "  ~e x  sender     ~d spec  date     word  subject or from",
                "  ~N new   ~U unread   ~F flagged   ~D deleted   ~T tagged",
                "  ~p addressed to me",
                "",
                "  x is a case-insensitive regex; \"quotes\" keep spaces.",
                "  ~d: 24/12/2026, 1/6/2026-30/6/2026, 24/12-, <1w, >2d, =3d",
                "  Terms AND; ! negates, | ORs, () groups:",
                "    !~D (~f jane | ~t jane) ~d <1m",
            ]
            .map(String::from),
        );
        lines
    }
}

/// `:bind` and `:macro`, which the session hands over because the
/// key tables are the front end's: checked against the live tables,
/// then written into `config`, from which the caller rebuilds its
/// keymap. mutt key spellings (`\Cd`, `<esc>`) and mutt function
/// names both work. Any other command is not this function's and
/// leaves the config alone.
pub fn bind(
    config: &mut rmut_core::config::Config,
    cmd: &rmut_core::command::Command,
) -> Result<(), String> {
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
                    &mut config.keys.index
                } else {
                    &mut config.keys.pager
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
                    &mut config.macros.index
                } else {
                    &mut config.macros.pager
                };
                table.insert(key.clone(), seq.clone());
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R137: the function keys bind and read as F1 to F12.
    #[test]
    fn function_keys_parse_and_read() {
        let f5 = parse_key("F5").unwrap();
        assert_eq!(f5.code, KeyCode::F(5));
        assert_eq!(f5.display(), "F5");
        assert_eq!(parse_key("ctrl+f12").unwrap().display(), "Ctrl+F12");
        assert_eq!(parse_sequence("<f1>").unwrap()[0].code, KeyCode::F(1));
        assert!(parse_key("F13").is_none());
        assert_eq!(parse_key("f"), Some(KeyPattern::ch('f')));
    }

    #[test]
    fn parse_key_forms() {
        assert_eq!(parse_key("x"), Some(KeyPattern::ch('x')));
        assert_eq!(parse_key("X"), Some(KeyPattern::ch('X')));
        assert_eq!(parse_key("ctrl+f"), Some(KeyPattern::ctrl('f')));
        let del = parse_key("delete").unwrap();
        assert_eq!(del.code, KeyCode::Delete);
        assert_eq!(parse_key("Del"), Some(del));
        assert_eq!(del.display(), "Delete");
        assert_eq!(
            parse_sequence("x<delete>").unwrap()[1].code,
            KeyCode::Delete
        );
        assert_eq!(parse_key("Alt+v"), Some(KeyPattern::alt('v')));
        assert_eq!(parse_key("space"), Some(KeyPattern::ch(' ')));
        assert_eq!(
            parse_key("pgdn"),
            Some(KeyPattern::plain(KeyCode::PageDown))
        );
        assert_eq!(parse_key("enter"), Some(KeyPattern::plain(KeyCode::Enter)));
        assert!(parse_key("bogus-key").is_none());
    }

    #[test]
    fn remap_replaces_defaults_and_conflicts() {
        let mut over = HashMap::new();
        over.insert("sync".to_string(), "w".to_string());
        over.insert("delete".to_string(), "ctrl+d".to_string());
        let (map, warnings) =
            Keymap::with_config(&over, &HashMap::new(), &HashMap::new(), &HashMap::new());
        assert!(warnings.is_empty());
        let ev = |p: KeyPattern| KeyEvent::new(p.code, p.mods);
        assert_eq!(
            map.lookup_index(&ev(KeyPattern::ch('w'))),
            Some(Function::Sync)
        );
        assert_eq!(map.lookup_index(&ev(KeyPattern::ch('$'))), None);
        assert_eq!(
            map.lookup_index(&ev(KeyPattern::ctrl('d'))),
            Some(Function::Delete)
        );
        assert_eq!(map.lookup_index(&ev(KeyPattern::ch('d'))), None);
    }

    #[test]
    fn bad_bindings_warn_and_keep_defaults() {
        let mut over = HashMap::new();
        over.insert("frobnicate".to_string(), "z".to_string());
        let (map, warnings) =
            Keymap::with_config(&over, &HashMap::new(), &HashMap::new(), &HashMap::new());
        assert_eq!(warnings.len(), 1);
        let ev = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        assert_eq!(map.lookup_index(&ev), Some(Function::Quit));
    }

    /// Two actions bound to one key: the same one wins on every run
    /// (the later name), and the clash is said rather than settled by
    /// a HashMap's per-process order.
    #[test]
    fn two_actions_on_one_key_settle_the_same_way_every_time() {
        let x = KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE);
        for _ in 0..20 {
            // A fresh map each time: a new random seed, a new order.
            let over: HashMap<String, String> = [("quit", "x"), ("delete", "x"), ("flag", "x")]
                .into_iter()
                .map(|(a, k)| (a.to_string(), k.to_string()))
                .collect();
            let (map, warnings) =
                Keymap::with_config(&over, &HashMap::new(), &HashMap::new(), &HashMap::new());
            assert_eq!(map.lookup_index(&x), Some(Function::Quit));
            assert_eq!(
                warnings,
                [
                    "index: delete and flag are both bound to \"x\"; flag wins",
                    "index: flag and quit are both bound to \"x\"; quit wins",
                ]
            );
        }
    }

    /// `:bind` and `:macro` land in the config's key tables, a
    /// generic one in both menus, mutt's own key and function
    /// spellings converted; a name or key that does not exist is
    /// refused, and other commands are left alone.
    #[test]
    fn bind_and_macro_write_the_key_tables() {
        let one = |line: &str| rmut_core::command::parse(line).unwrap().remove(0);
        let mut config = rmut_core::config::Config::default();
        assert_eq!(
            bind(&mut config, &one("bind index \\Cd delete-thread")),
            Ok(())
        );
        assert_eq!(
            config.keys.index.get("delete-thread").map(String::as_str),
            Some("ctrl+d")
        );
        assert_eq!(bind(&mut config, &one("bind generic x help")), Ok(()));
        assert!(config.keys.index.contains_key("help") && config.keys.pager.contains_key("help"));
        assert_eq!(
            bind(&mut config, &one("macro pager , /hello<enter>")),
            Ok(())
        );
        assert_eq!(
            config.macros.pager.get(",").map(String::as_str),
            Some("/hello<enter>")
        );
        assert!(
            bind(&mut config, &one("bind index x frobnicate"))
                .unwrap_err()
                .contains("no such function")
        );
        assert!(
            bind(&mut config, &one("macro index , <bogus>"))
                .unwrap_err()
                .contains("bad key sequence")
        );
        let before = config.keys.index.len();
        assert_eq!(bind(&mut config, &one("set beep=no")), Ok(()));
        assert_eq!(config.keys.index.len(), before, "not a bind: untouched");
    }

    #[test]
    fn parse_sequence_forms() {
        let seq = parse_sequence("l~f jane<enter>").unwrap();
        assert_eq!(seq.len(), 9);
        assert_eq!(seq[0].code, KeyCode::Char('l'));
        assert_eq!(seq[2].code, KeyCode::Char('f'));
        assert_eq!(seq[3].code, KeyCode::Char(' '));
        assert_eq!(seq[8].code, KeyCode::Enter);
        let seq = parse_sequence("<ctrl+x><Esc>").unwrap();
        assert_eq!(seq[0].code, KeyCode::Char('x'));
        assert!(seq[0].modifiers.contains(KeyModifiers::CONTROL));
        assert_eq!(seq[1].code, KeyCode::Esc);
        assert!(parse_sequence("<bogus>").is_none());
        assert!(parse_sequence("<unclosed").is_none());
        assert!(parse_sequence("").unwrap().is_empty());
    }

    #[test]
    fn macros_parse_shadow_and_warn() {
        let mut macros_index = HashMap::new();
        macros_index.insert("d".to_string(), "l~f jane<enter>".to_string());
        macros_index.insert("Z".to_string(), "<bogus>".to_string());
        let (map, warnings) = Keymap::with_config(
            &HashMap::new(),
            &HashMap::new(),
            &macros_index,
            &HashMap::new(),
        );
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("bad index macro Z"), "{warnings:?}");
        let ev = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE);
        // The macro exists on d; the app checks it before the delete
        // binding, so it shadows.
        assert_eq!(map.lookup_index_macro(&ev).unwrap().len(), 9);
        assert!(
            map.lookup_pager_macro(&ev).is_none(),
            "index macro must not leak into the pager"
        );
        // Help lists the macro with its raw sequence.
        let help = map.help_lines().join("\n");
        assert!(help.contains("Index macros"), "{help}");
        assert!(help.contains("l~f jane<enter>"), "{help}");
    }

    #[test]
    fn help_opens_with_the_index_marks() {
        let (map, _) = Keymap::with_config(
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
        );
        let help = map.help_lines();
        assert!(help[0].starts_with("Index marks"), "{help:?}");
        let marks = help[..help.iter().position(|l| l == "Index keys").unwrap()].join("\n");
        for mark in [
            "N new",
            "r replied",
            "D deleted",
            "! flagged",
            "+ only to you",
            "C cc to you",
            "L to a subscribed list",
            "* tagged",
        ] {
            assert!(marks.contains(mark), "{mark}: {marks}");
        }
    }

    /// R142: Shift+Tab, which steps the candidates back at a prompt,
    /// is not Tab in the index.
    #[test]
    fn shift_tab_is_not_tab() {
        let (map, _) = Keymap::with_config(
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
        );
        assert!(
            map.lookup_index(&KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE))
                .is_some()
        );
        assert_eq!(
            map.lookup_index(&KeyEvent::new(KeyCode::Tab, KeyModifiers::SHIFT)),
            None
        );
    }

    #[test]
    fn shift_in_event_does_not_block_match() {
        // Terminals report 'F' as Char('F') + SHIFT.
        let ev = KeyEvent::new(KeyCode::Char('F'), KeyModifiers::SHIFT);
        let (map, _) = Keymap::with_config(
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
        );
        assert_eq!(map.lookup_index(&ev), Some(Function::Flag));
    }

    #[test]
    fn a_key_reads_back_from_its_sequence() {
        let all = index_defaults()
            .into_iter()
            .map(|(k, _)| k)
            .chain(pager_defaults().into_iter().map(|(k, _)| k))
            .chain([KeyPattern::ch('<'), KeyPattern::plain(KeyCode::F(5))]);
        for key in all {
            let seq = key.sequence();
            let back = parse_sequence(&seq).unwrap_or_else(|| panic!("{seq} does not parse"));
            assert_eq!(back.len(), 1, "{seq}");
            assert!(key.matches(&back[0]), "{seq} reads back as {:?}", back[0]);
        }
    }
}
