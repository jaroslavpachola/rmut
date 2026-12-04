//! The Preferences dialog's effect: applying it to the running window,
//! and saving it to gui.toml.

use super::*;

impl Gui {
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
        let Some(path) = gui_overlay_path() else {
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
