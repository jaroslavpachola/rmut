//! The help (R137): the guide's pages over whatever screen it was
//! opened on, which comes back as it was, an open question with it.
//! The pages and their keys are `rmut_front::guide`; the drawing is
//! `crate::guide_view`.

use rmut_front::guide::view::{Scroll, View, ViewKey};
use rmut_front::guide::{Context, Guide};

use super::*;

/// The help's state between frames, beside the mode that holds the
/// view: the pages as built when it opened, and the scroll the page
/// is drawn at.
#[derive(Default)]
pub(crate) struct GuidePane {
    pub(crate) pages: Guide,
    /// A scroll a key asked for, made on the next frame.
    pub(crate) scroll: Option<Scroll>,
    /// The page's scroll offset as last drawn.
    pub(crate) offset: f32,
    /// The page last drawn, so a new one starts at the top.
    pub(crate) drawn: Option<usize>,
}

/// Where the version the card was last offered at is kept (R140):
/// beside the window's size, in the cache. A test never writes it.
pub(crate) fn seen_path() -> Option<std::path::PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(crate::app::zoom_path()?.with_file_name("gui-seen"))
}

/// What this start offers, from what the cache remembers.
pub(crate) fn intro_now(
    config: &rmut_core::config::Config,
) -> Option<rmut_front::guide::news::Intro> {
    if config.gui.welcome == Some(false) {
        return None;
    }
    let path = seen_path()?;
    let seen = std::fs::read_to_string(&path).ok();
    let used_before = crate::geometry::path().is_some_and(|p| p.exists())
        || crate::app::zoom_path().is_some_and(|p| p.exists());
    rmut_front::guide::news::intro(
        seen.as_deref().map(str::trim),
        used_before,
        env!("CARGO_PKG_VERSION"),
        &rmut_front::guide::news::releases(),
    )
}

/// The window's entries whose keys a page can name (`window/NAME`):
/// the palette's own, and the palette itself.
pub(crate) fn window_keys() -> Vec<rmut_front::palette::Extra> {
    let mut out = WINDOW_ENTRIES.to_vec();
    out.push(rmut_front::palette::Extra {
        name: "palette",
        describe: "the command palette",
        keys: "Ctrl+Shift+P",
    });
    out
}

impl Gui {
    /// The help's pages, made now: the keys bound now, the settings'
    /// values now. For the help and for the palette, which finds them.
    pub(crate) fn build_guide(&mut self) {
        let window = window_keys();
        let screens = crate::paint::guide_screens();
        self.guide.pages = Guide::build(&Context {
            keymap: &self.keymap,
            screens: &screens,
            window: &window,
            config: Some(&self.session.config),
        });
    }

    /// The help's page for what is on screen (R138): the open
    /// question's, else the screen's.
    pub(crate) fn guide_page_here(&self) -> String {
        if let Some(prompt) = &self.prompt {
            return rmut_front::guide::prompt_page(prompt).to_string();
        }
        match &self.mode {
            // The list, where everyone starts: the welcome, not a
            // table of keys (R149). `?`'s list is of keys, so its
            // page is.
            Mode::Index => "start-welcome",
            Mode::Help { .. } => "keys-index",
            Mode::Pager(_) => "keys-pager",
            Mode::Folders(_) => "keys-folders",
            Mode::Attach { .. } | Mode::Image { .. } => "keys-attach",
            Mode::Compose { .. } => "keys-compose",
            Mode::Postponed { .. } => "keys-postponed",
            Mode::Query { .. } => "keys-book",
            Mode::Urls { .. } => "keys-urls",
            Mode::Edit { .. } | Mode::NvimEdit => "keys-editor",
            Mode::Files { .. } => "keys-files",
            Mode::Triage { .. } => "keys-triage",
            Mode::Rules { .. } => "keys-rules",
            Mode::RuleList { .. } => "keys-rule-list",
            Mode::Guide { .. } => "about-help",
        }
        .to_string()
    }

    /// The help on `target` (`page` or `page#anchor`), over whatever
    /// is open; open already, it goes there. A target that is not
    /// there opens the first page.
    pub(crate) fn open_guide(&mut self, target: &str) {
        self.build_guide();
        let (page, anchor) = self
            .guide
            .pages
            .target(0, target)
            .unwrap_or((self.guide.pages.find("start-welcome").unwrap_or(0), None));
        if let Mode::Guide { view, .. } = &mut self.mode {
            view.open(page, anchor);
            return;
        }
        self.palette = None;
        self.quick.focused = false;
        let back = std::mem::replace(&mut self.mode, Mode::Index);
        let prompt = self.prompt.take().map(Box::new);
        self.guide.drawn = None;
        self.mode = Mode::Guide {
            view: View::at(page, anchor),
            back: Box::new(back),
            prompt,
        };
    }

    /// Back to where the help was opened, its question too.
    pub(crate) fn close_guide(&mut self) {
        if let Mode::Guide { back, prompt, .. } = std::mem::replace(&mut self.mode, Mode::Index) {
            self.mode = *back;
            self.prompt = prompt.map(|p| *p);
        }
    }

    /// A Try button's function (R140), run on the screen the help
    /// gave back, as its key or palette entry would.
    pub(crate) fn run_named(&mut self, name: &str) {
        if let Some(action) = name.strip_prefix("pager/") {
            match rmut_front::PagerAction::from_name(action) {
                Some(action) => self.run_pager_action(action),
                None => self.error(format!("no pager action {action}")),
            }
            return;
        }
        if let Some(entry) = name.strip_prefix("window/") {
            match entry {
                "palette" => {
                    self.palette = Some(PaletteState::default());
                    self.build_guide();
                }
                "guide" => self.open_guide("start-welcome"),
                _ => match WINDOW_ENTRIES.iter().find(|e| e.name == entry) {
                    Some(e) => self.run_pick(rmut_front::palette::Pick::Window(e.name)),
                    None => self.error(format!("no window entry {entry}")),
                },
            }
            return;
        }
        match rmut_session::Function::from_name(name) {
            Some(function) => self.run_index_action(function, false),
            None => self.error(format!("no function {name}")),
        }
    }

    /// The card put away: this version is the one seen, and the card
    /// is not offered again until the next.
    pub(crate) fn dismiss_intro(&mut self) {
        self.intro = None;
        if let Some(path) = seen_path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&path, env!("CARGO_PKG_VERSION"));
        }
    }

    pub(super) fn handle_guide_key(&mut self, key: KeyEvent) {
        let Mode::Guide { view, .. } = &mut self.mode else {
            return;
        };
        match view.key(&self.guide.pages, key) {
            ViewKey::Stay => {}
            ViewKey::Close => self.close_guide(),
            ViewKey::Scroll(scroll) => self.guide.scroll = Some(scroll),
        }
    }
}
