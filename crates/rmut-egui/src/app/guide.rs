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
    /// The help's page for what is on screen (R138): the open
    /// question's, else the screen's.
    pub(crate) fn guide_page_here(&self) -> String {
        if let Some(prompt) = &self.prompt {
            return rmut_front::guide::prompt_page(prompt).to_string();
        }
        match &self.mode {
            Mode::Index | Mode::Help { .. } => "keys-index",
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
            Mode::Guide { .. } => "about-help",
        }
        .to_string()
    }

    /// The help on `target` (`page` or `page#anchor`), over whatever
    /// is open; open already, it goes there. A target that is not
    /// there opens the first page.
    pub(crate) fn open_guide(&mut self, target: &str) {
        let window = window_keys();
        let screens = crate::paint::guide_screens();
        self.guide.pages = Guide::build(&Context {
            keymap: &self.keymap,
            screens: &screens,
            window: &window,
            config: Some(&self.session.config),
        });
        let (page, anchor) = self
            .guide
            .pages
            .target(0, target)
            .unwrap_or((self.guide.pages.find("about-help").unwrap_or(0), None));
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
