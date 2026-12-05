//! The Preferences dialog's effect: a change takes effect in the
//! running window the frame it is made, and closing the dialog keeps
//! what changed in gui.toml. No Apply, no Save: the window itself is
//! the preview.

use super::*;

impl Prefs {
    /// Whether `other` sets the window up the same: where the dialog
    /// is (its section, the keys filter) and boxes still being typed
    /// in do not count.
    fn same_settings(&self, other: &Prefs) -> bool {
        let mut other = other.clone();
        other.section = self.section;
        other.keys_filter.clone_from(&self.keys_filter);
        other.font_edit.clone_from(&self.font_edit);
        other.terminal_edit.clone_from(&self.terminal_edit);
        other.window_size = self.window_size;
        other.window_size_sent = self.window_size_sent;
        other.window_size_edit = self.window_size_edit;
        *self == other
    }

    /// The typed boxes, taken as they stand.
    pub(crate) fn commit_text(&mut self) {
        self.font.clone_from(&self.font_edit);
        self.terminal.clone_from(&self.terminal_edit);
    }

    /// The built-in settings, the dialog staying where it is.
    pub(crate) fn reset(&mut self) {
        let mut fresh = Prefs::from_config(&rmut_core::config::Config::default());
        fresh.section = self.section;
        fresh.keys_filter = std::mem::take(&mut self.keys_filter);
        // The window's size is no setting to reset.
        fresh.window_size = self.window_size;
        fresh.window_size_sent = self.window_size_sent;
        fresh.window_size_edit = self.window_size_edit;
        *self = fresh;
    }
}

impl Gui {
    /// Once a frame while the dialog is up, after it is drawn: what
    /// changed takes effect, and a close (`close`, or Esc) commits the
    /// typed boxes, saves if anything changed, and ends the dialog.
    pub(crate) fn prefs_frame(&mut self, ctx: &eframe::egui::Context, close: bool) {
        if self.prefs.is_none() {
            self.prefs_applied = None;
            return;
        }
        let close = close || std::mem::take(&mut self.prefs_close);
        // A size changed in the dialog goes to the window at once, in
        // egui's points, which the zoom scales.
        if !self.hosted
            && let Some(prefs) = self.prefs.as_mut()
            && prefs.window_size != prefs.window_size_sent
        {
            if let Some(size) = prefs.window_size {
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::InnerSize(
                    size / ctx.zoom_factor(),
                ));
            }
            prefs.window_size_sent = prefs.window_size;
        }
        if close && let Some(prefs) = self.prefs.as_mut() {
            prefs.commit_text();
        }
        let Some(prefs) = &self.prefs else { return };
        match &self.prefs_applied {
            // Just opened: what it shows is what the window has.
            None => self.prefs_applied = Some(prefs.clone()),
            Some(applied) if !applied.same_settings(prefs) => {
                self.apply_prefs(ctx);
                self.prefs_applied = self.prefs.clone();
                self.prefs_changed = true;
            }
            Some(_) => {}
        }
        if close {
            self.save_prefs_if_changed();
            self.prefs = None;
            self.prefs_applied = None;
        }
    }

    /// The window's size, read once as the dialog opens, in the
    /// desktop's points.
    pub(crate) fn prefs_window_seen(&mut self, ctx: &eframe::egui::Context) {
        if self.hosted {
            return;
        }
        let Some(prefs) = self.prefs.as_mut() else {
            return;
        };
        if prefs.window_size.is_none() {
            let inner = ctx.input(|i| i.viewport().inner_rect);
            let size = inner.map_or(ctx.content_rect().size(), |r| r.size()) * ctx.zoom_factor();
            let size = size.round();
            prefs.window_size = Some(size);
            prefs.window_size_sent = Some(size);
            prefs.window_size_edit = Some(size);
        }
    }

    /// Keep what the dialog changed, if it changed anything: on close,
    /// and when the window goes with the dialog still up.
    pub fn save_prefs_if_changed(&mut self) {
        if std::mem::take(&mut self.prefs_changed) {
            self.save_prefs();
        }
    }

    /// Apply the dialog to the running window: the config's `[gui]`
    /// half moves, and everything that reads it follows next frame.
    pub fn apply_prefs(&mut self, ctx: &eframe::egui::Context) {
        let Some(prefs) = &self.prefs else { return };
        let gui = &mut self.session.config.gui;
        gui.size = Some(prefs.size.clamp(6.0, 40.0));
        // The colors only when the dialog says they are its own: left
        // unset, the look's palette (light, dark, the desktop's) holds.
        (gui.background, gui.foreground) = match prefs.custom_colors {
            true => (Some(hex(prefs.background)), Some(hex(prefs.foreground))),
            false => (None, None),
        };
        use rmut_core::config::{Appearance, GuiLayout, GuiLook};
        gui.look = Some(
            match prefs.look {
                GuiLook::Modern => "modern",
                GuiLook::Classic => "classic",
            }
            .into(),
        );
        gui.layout = Some(
            match prefs.layout {
                GuiLayout::Split => "split",
                GuiLayout::Classic => "classic",
            }
            .into(),
        );
        gui.appearance = Some(
            match prefs.appearance {
                Appearance::System => "system",
                Appearance::Dark => "dark",
                Appearance::Light => "light",
            }
            .into(),
        );
        gui.terminal = (!prefs.terminal.trim().is_empty()).then(|| prefs.terminal.clone());
        gui.proportional = Some(prefs.proportional);
        gui.inline_images = Some(prefs.inline_images);
        let html = if prefs.html_text { "text" } else { "raw" };
        gui.html = Some(html.into());
        gui.editor = Some(
            match prefs.editor {
                EditorMode::External => "external",
                EditorMode::Builtin => "builtin",
                EditorMode::Nvim => "nvim",
            }
            .into(),
        );
        let font = prefs.font.trim().to_string();
        let font_changed = gui.font.as_deref().unwrap_or("") != font;
        gui.font = (!font.is_empty()).then(|| font.clone());
        if font_changed {
            install_fonts(ctx, gui);
        }
        // The html choice lives in the shared pager config; the
        // display rebuilds so the next message opens the new way.
        self.session.config.pager.html = Some(html.into());
        let warnings = self.session.recompile();
        if !warnings.is_empty() {
            self.error(warnings.join("; "));
        }
    }

    /// Save the `[gui]` section to the overlay file the window owns
    /// (never the hand-written config), and say where it went.
    pub fn save_prefs(&mut self) {
        let Some(path) = self.prefs_file.clone() else {
            self.error("no config directory to save into");
            return;
        };
        let out = prefs_toml(&self.session.config.gui);
        let result = path
            .parent()
            .map(std::fs::create_dir_all)
            .unwrap_or(Ok(()))
            .and_then(|()| std::fs::write(&path, out));
        match result {
            Ok(()) => self.note(format!("saved to {}", path.display())),
            Err(err) => self.error(format!("cannot save: {err}")),
        }
    }
}

/// The Preferences dialog's file: its own settings only, the rest of
/// `[gui]` staying config.toml's to say. Written through toml, so a
/// value with a quote or a control character in it still loads.
pub(crate) fn prefs_toml(gui: &rmut_core::config::Gui) -> String {
    let mut table = toml::Table::new();
    if let Some(size) = gui.size {
        // Through the f32's own digits: 13.3 stays 13.3, not
        // 13.300000190734863.
        let size = size.to_string().parse().unwrap_or(f64::from(size));
        table.insert("size".into(), toml::Value::Float(size));
    }
    for (key, value) in [
        ("proportional", gui.proportional),
        ("inline_images", gui.inline_images),
    ] {
        if let Some(value) = value {
            table.insert(key.into(), toml::Value::Boolean(value));
        }
    }
    for (key, value) in [
        ("html", &gui.html),
        ("editor", &gui.editor),
        ("look", &gui.look),
        ("layout", &gui.layout),
        ("appearance", &gui.appearance),
        ("font", &gui.font),
        ("terminal", &gui.terminal),
        ("background", &gui.background),
        ("foreground", &gui.foreground),
    ] {
        if let Some(value) = value {
            table.insert(key.into(), toml::Value::String(value.clone()));
        }
    }
    format!(
        "# written by rmut-egui's Preferences dialog; loaded over\n# the [gui] section of config.toml\n{}",
        toml::to_string(&table).unwrap_or_default()
    )
}
