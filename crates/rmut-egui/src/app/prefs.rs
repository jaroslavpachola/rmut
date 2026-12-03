//! The Preferences dialog's effect: applying it to the running window,
//! and saving it to gui.toml.

use super::*;
use std::fmt::Write as _;

impl Gui {
    /// Apply the dialog to the running window: the config's `[gui]`
    /// half moves, and everything that reads it follows next frame.
    pub fn apply_prefs(&mut self, ctx: &eframe::egui::Context) {
        let Some(prefs) = &self.prefs else { return };
        let gui = &mut self.session.config.gui;
        gui.size = Some(prefs.size.clamp(6.0, 40.0));
        gui.background = Some(hex(prefs.background));
        gui.foreground = Some(hex(prefs.foreground));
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
            if font.is_empty() {
                ctx.set_fonts(eframe::egui::FontDefinitions::default());
            } else {
                install_font(ctx, &font);
            }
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
        let Some(path) = gui_overlay_path() else {
            self.error("no config directory to save into");
            return;
        };
        let gui = &self.session.config.gui;
        let mut out = String::from(
            "# written by rmut-egui's Preferences dialog; loaded over\n# the [gui] section of config.toml\n",
        );
        if let Some(size) = gui.size {
            let _ = writeln!(out, "size = {size}");
        }
        if let Some(proportional) = gui.proportional {
            let _ = writeln!(out, "proportional = {proportional}");
        }
        if let Some(inline_images) = gui.inline_images {
            let _ = writeln!(out, "inline_images = {inline_images}");
        }
        for (key, value) in [
            ("html", &gui.html),
            ("editor", &gui.editor),
            ("font", &gui.font),
            ("terminal", &gui.terminal),
            ("background", &gui.background),
            ("foreground", &gui.foreground),
        ] {
            if let Some(value) = value {
                let _ = writeln!(out, "{key} = {value:?}");
            }
        }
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
