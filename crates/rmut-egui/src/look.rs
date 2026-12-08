//! How the window looks, in one place: the modern look's palette and
//! measures (surfaces, spacing, radius, an accent, the semantic
//! colors), the egui visuals made from them, and the bundled fonts.
//! The classic look keeps the terminal's colors and egui's stock
//! widgets; [`Look::of`] says which applies.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Stroke, Vec2,
};
use rmut_core::config::{Appearance, Config, GuiLook};

/// The window's look for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub modern: bool,
    /// The bundled faces are loaded: bold and the icons can be used.
    /// False under a host, which keeps its own fonts, and on the frame
    /// before egui takes them in.
    pub faces: bool,
    pub dark: bool,
    /// The window's ground.
    pub canvas: Color32,
    /// Cards, panels and popups that stand on the canvas.
    pub raised: Color32,
    /// Inputs and wells set into it.
    pub sunken: Color32,
    /// Hairlines between regions.
    pub border: Color32,
    pub text: Color32,
    /// Secondary text: dates, counts, hints.
    pub weak: Color32,
    pub accent: Color32,
    /// Text on an accent fill.
    pub on_accent: Color32,
    pub unread: Color32,
    pub flagged: Color32,
    pub tagged: Color32,
    pub error: Color32,
    /// Quote depths 1 to 4, then round again.
    pub quotes: [Color32; 4],
    pub radius: f32,
    /// The spacing scale: 4, 8, 12, 16 points.
    pub space: [f32; 4],
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The modern dark palette.
pub const DARK: Look = Look {
    modern: true,
    faces: false,
    dark: true,
    canvas: rgb(0x16181d),
    raised: rgb(0x1f2229),
    sunken: rgb(0x111318),
    border: rgb(0x2c3039),
    text: rgb(0xe6e8ec),
    weak: rgb(0x9aa1ad),
    accent: rgb(0x7b93ff),
    on_accent: rgb(0x0d1020),
    unread: rgb(0x8fa6ff),
    flagged: rgb(0xf5b041),
    tagged: rgb(0xc4a7ff),
    error: rgb(0xff8080),
    quotes: [rgb(0x7aa2f7), rgb(0x9ece6a), rgb(0xe0af68), rgb(0xbb9af7)],
    radius: 6.0,
    space: [4.0, 8.0, 12.0, 16.0],
};

/// The modern light palette.
pub const LIGHT: Look = Look {
    modern: true,
    faces: false,
    dark: false,
    canvas: rgb(0xf6f7f9),
    raised: rgb(0xffffff),
    sunken: rgb(0xeceff3),
    border: rgb(0xdadee5),
    text: rgb(0x1f2328),
    weak: rgb(0x5c6570),
    accent: rgb(0x3451c7),
    on_accent: rgb(0xffffff),
    unread: rgb(0x2f4bb8),
    flagged: rgb(0x9a5b00),
    tagged: rgb(0x6d3fd1),
    error: rgb(0xb3261e),
    quotes: [rgb(0x3451c7), rgb(0x2b7a4b), rgb(0x8a5a00), rgb(0x7a3fb8)],
    radius: 6.0,
    space: [4.0, 8.0, 12.0, 16.0],
};

impl Look {
    /// The look the config asks for. `system_dark` is the desktop's
    /// say, when egui knows it; `canvas` is the window's
    /// `[gui] background` / `foreground` pair, which wins where set.
    pub fn of(
        config: &Config,
        system_dark: Option<bool>,
        canvas: Option<(Color32, Color32)>,
    ) -> Look {
        Look::of_gui(&config.gui, system_dark, canvas)
    }

    /// [`Look::of`] from the `[gui]` section alone, which is all it
    /// reads: the boot screen has nothing more before the session.
    pub fn of_gui(
        gui: &rmut_core::config::Gui,
        system_dark: Option<bool>,
        canvas: Option<(Color32, Color32)>,
    ) -> Look {
        if gui.look() == GuiLook::Classic {
            let (bg, fg) = canvas.unwrap_or((crate::paint::BG, crate::paint::FG));
            return Look {
                modern: false,
                dark: luma(bg) <= 140.0,
                canvas: bg,
                text: fg,
                ..DARK
            };
        }
        let dark = match gui.appearance() {
            Appearance::Dark => true,
            Appearance::Light => false,
            Appearance::System => system_dark.unwrap_or(true),
        };
        let mut look = if dark { DARK } else { LIGHT };
        // A canvas set by hand still holds: the surfaces follow it.
        if let Some((bg, fg)) = canvas {
            look.dark = luma(bg) <= 140.0;
            look.canvas = bg;
            look.text = fg;
            look.raised = bg.lerp_to_gamma(fg, 0.05);
            look.sunken = bg.lerp_to_gamma(Color32::BLACK, if look.dark { 0.25 } else { 0.04 });
            look.border = bg.lerp_to_gamma(fg, 0.14);
            look.weak = fg.lerp_to_gamma(bg, 0.38);
        }
        look
    }

    /// egui's visuals in this look: surfaces, hairlines, the accent
    /// for selection, rounded corners.
    pub fn visuals(&self) -> egui::Visuals {
        let mut v = if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = self.canvas;
        v.window_fill = self.canvas;
        if !self.modern {
            return v;
        }
        let r = CornerRadius::same(self.radius as u8);
        v.window_fill = self.raised;
        v.extreme_bg_color = self.sunken;
        v.faint_bg_color = self.raised;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.window_corner_radius = CornerRadius::same((self.radius * 1.5) as u8);
        v.menu_corner_radius = r;
        // Solid, the accent laid into the sunken field: a translucent
        // wash was too faint to see a selection by (R147).
        v.selection.bg_fill = self.sunken.lerp_to_gamma(self.accent, 0.5);
        v.selection.stroke = Stroke::new(1.0, self.accent);
        v.hyperlink_color = self.accent;
        v.error_fg_color = self.error;
        v.warn_fg_color = self.flagged;
        v.override_text_color = Some(self.text);
        for (w, fill) in [
            (&mut v.widgets.noninteractive, self.canvas),
            (&mut v.widgets.inactive, self.raised),
            (
                &mut v.widgets.hovered,
                self.raised.lerp_to_gamma(self.text, 0.06),
            ),
            (&mut v.widgets.active, self.accent.gamma_multiply(0.5)),
            (&mut v.widgets.open, self.raised),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.corner_radius = r;
            w.bg_stroke = Stroke::new(1.0, self.border);
            w.fg_stroke.color = self.text;
        }
        // A slider's track and a checkbox's box use the plain fill:
        // sunken, so they show on a raised dialog; buttons use the
        // weak fill and stay raised.
        v.widgets.inactive.bg_fill = self.sunken;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent.gamma_multiply(0.6));
        v
    }

    /// egui's spacing in this look: room around things.
    pub fn spacing(&self, style: &mut egui::Style) {
        if !self.modern {
            return;
        }
        let [s1, s2, s3, _] = self.space;
        style.spacing.item_spacing = Vec2::new(s2, s1);
        style.spacing.button_padding = Vec2::new(s3, s1);
        style.spacing.menu_margin = Margin::same(s2 as i8);
        style.spacing.window_margin = Margin::same(s3 as i8);
        style.spacing.interact_size.y = 24.0;
    }
}

/// Perceived brightness, 0 to 255 (Rec. 601 weights).
pub fn luma(c: Color32) -> f32 {
    0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b())
}

/// WCAG 2 contrast ratio of two colors, 1 to 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let ch = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The family that carries the bold faces of the modern look.
pub const BOLD: &str = "rmut-bold";
/// The monospace bold face.
pub const MONO_BOLD: &str = "rmut-mono-bold";
/// Phosphor's icons, also behind both text families so an icon can
/// sit inside any text.
pub const ICONS: &str = "rmut-icons";

/// The bundled faces, subset (fonts/README says how): Phosphor to the
/// icons below, the text faces to the scripts the window is read in.
const PHOSPHOR: &[u8] = include_bytes!("../fonts/Phosphor.ttf");
const INTER: &[u8] = include_bytes!("../fonts/Inter-Regular.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../fonts/JetBrainsMono-Regular.ttf");

/// The fonts for this look: the bundled Inter and JetBrains Mono in
/// front of egui's own (which stay as the fallback for whatever
/// they do not cover), Phosphor's icons, and `[gui] font` in front
/// of all, as before.
pub fn fonts(look: GuiLook, user_font: Option<&[u8]>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_string(), FontData::from_static(bytes).into());
    };
    add(ICONS, PHOSPHOR);
    if look == GuiLook::Modern {
        add("inter", INTER);
        add(
            "inter-semibold",
            include_bytes!("../fonts/Inter-SemiBold.ttf"),
        );
        add("jetbrains-mono", JETBRAINS_MONO);
        add(
            "jetbrains-mono-bold",
            include_bytes!("../fonts/JetBrainsMono-Bold.ttf"),
        );
    }
    let families = &mut fonts.families;
    let front = |families: &mut std::collections::BTreeMap<FontFamily, Vec<String>>,
                 family: FontFamily,
                 name: &str| {
        families
            .entry(family)
            .or_default()
            .insert(0, name.to_string());
    };
    if look == GuiLook::Modern {
        front(families, FontFamily::Proportional, "inter");
        front(families, FontFamily::Monospace, "jetbrains-mono");
    }
    let fallback: Vec<String> = families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let named = |first: &str| {
        let mut list = vec![first.to_string()];
        list.extend(fallback.iter().cloned());
        list
    };
    let (bold, mono_bold) = match look {
        GuiLook::Modern => (named("inter-semibold"), {
            let mut list = vec!["jetbrains-mono-bold".to_string()];
            list.extend(
                families
                    .get(&FontFamily::Monospace)
                    .cloned()
                    .unwrap_or_default(),
            );
            list
        }),
        GuiLook::Classic => (
            fallback.clone(),
            families
                .get(&FontFamily::Monospace)
                .cloned()
                .unwrap_or_default(),
        ),
    };
    families.insert(FontFamily::Name(BOLD.into()), bold);
    families.insert(FontFamily::Name(MONO_BOLD.into()), mono_bold);
    families.insert(FontFamily::Name(ICONS.into()), vec![ICONS.to_string()]);
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        families.entry(family).or_default().push(ICONS.to_string());
    }
    if let Some(bytes) = user_font {
        fonts.font_data.insert(
            "gui.font".to_string(),
            FontData::from_owned(bytes.to_vec()).into(),
        );
        for family in [FontFamily::Monospace, FontFamily::Proportional] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, "gui.font".to_string());
        }
    }
    fonts
}

/// Phosphor's code points for the icons the window uses.
pub mod icon {
    pub const ENVELOPE: &str = "\u{e218}";
    pub const ENVELOPE_OPEN: &str = "\u{e21a}";
    pub const SEND: &str = "\u{e398}";
    pub const INBOX: &str = "\u{e4aa}";
    pub const ARCHIVE: &str = "\u{e00c}";
    pub const TRASH: &str = "\u{e4a6}";
    pub const DRAFT: &str = "\u{e23a}";
    pub const FLAG: &str = "\u{e244}";
    pub const STAR: &str = "\u{e46a}";
    pub const PAPERCLIP: &str = "\u{e39a}";
    pub const LOCK: &str = "\u{e2fa}";
    pub const LOCK_OPEN: &str = "\u{e306}";
    pub const SEARCH: &str = "\u{e30c}";
    pub const FOLDER: &str = "\u{e24a}";
    pub const FOLDER_OPEN: &str = "\u{e256}";
    pub const CARET_DOWN: &str = "\u{e136}";
    pub const CARET_RIGHT: &str = "\u{e13a}";
    pub const REPLY: &str = "\u{e024}";
    pub const REPLY_ALL: &str = "\u{e03a}";
    pub const FORWARD: &str = "\u{e026}";
    pub const CLOSE: &str = "\u{e4f6}";
    pub const CHECK: &str = "\u{e182}";
    pub const WARNING: &str = "\u{e4e0}";
    pub const INFO: &str = "\u{e2ce}";
    pub const SPINNER: &str = "\u{eb44}";
    pub const GEAR: &str = "\u{e270}";
    pub const KEYBOARD: &str = "\u{e2d8}";
    pub const FILTER: &str = "\u{e266}";
    pub const SORT: &str = "\u{e444}";
    pub const READ_ONLY: &str = "\u{e224}";
    pub const TAG: &str = "\u{e478}";
    pub const AT: &str = "\u{e0ac}";
    pub const PENCIL: &str = "\u{e3b4}";
    pub const SIDEBAR: &str = "\u{eab6}";
    pub const COLUMNS: &str = "\u{e546}";
    pub const COMMAND: &str = "\u{e1c4}";
    pub const SIGNED: &str = "\u{e40c}";
    pub const VERIFIED: &str = "\u{e606}";
    pub const DOT: &str = "\u{ece0}";
    pub const HELP: &str = "\u{e3e8}";
    pub const USERS: &str = "\u{e4d6}";
    pub const FILE: &str = "\u{e230}";
    pub const IMAGE: &str = "\u{e2ca}";
    pub const LINK: &str = "\u{e2e2}";
    pub const USER: &str = "\u{e4c2}";
    pub const CHECK_SQUARE: &str = "\u{e186}";
    pub const SQUARE: &str = "\u{e45e}";
    pub const ARROW_UP: &str = "\u{e08e}";
    pub const REFRESH: &str = "\u{e094}";
    pub const LIST: &str = "\u{e2f0}";
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every modern preset keeps its text readable: body text and the
    /// semantic colors at WCAG AA (4.5:1) on the canvas and on raised
    /// surfaces, secondary text and the accent at 3:1 or better.
    #[test]
    fn the_presets_meet_wcag_aa() {
        for look in [DARK, LIGHT] {
            for ground in [look.canvas, look.raised] {
                for (what, fg, need) in [
                    ("text", look.text, 4.5),
                    ("weak", look.weak, 4.5),
                    ("unread", look.unread, 4.5),
                    ("flagged", look.flagged, 4.5),
                    ("tagged", look.tagged, 4.5),
                    ("error", look.error, 4.5),
                    ("accent", look.accent, 3.0),
                ] {
                    let ratio = contrast(fg, ground);
                    assert!(
                        ratio >= need,
                        "{what} on {ground:?}: {ratio:.2} (dark: {})",
                        look.dark
                    );
                }
                for (i, q) in look.quotes.iter().enumerate() {
                    let ratio = contrast(*q, ground);
                    assert!(ratio >= 4.5, "quote {i}: {ratio:.2} (dark: {})", look.dark);
                }
            }
            let ratio = contrast(look.on_accent, look.accent);
            assert!(ratio >= 4.5, "text on the accent: {ratio:.2}");
        }
    }

    /// The bundled faces load, and the icons are reachable from both
    /// text families.
    /// Which of `chars` the font `bytes` alone has no glyph for.
    fn missing(bytes: &'static [u8], chars: &[char]) -> Vec<char> {
        let ctx = egui::Context::default();
        let mut defs = FontDefinitions::empty();
        defs.font_data
            .insert("only".into(), FontData::from_static(bytes).into());
        defs.families
            .insert(FontFamily::Name("only".into()), vec!["only".into()]);
        ctx.set_fonts(defs);
        ctx.begin_pass(Default::default());
        let font = egui::FontId::new(14.0, FontFamily::Name("only".into()));
        let out = ctx.fonts_mut(|f| {
            chars
                .iter()
                .copied()
                .filter(|&c| !f.has_glyph(&font, c))
                .collect()
        });
        ctx.end_pass().textures_delta.clear();
        out
    }

    /// The bundled faces are subset: every icon this file names is in
    /// Phosphor's, and the text faces keep what the window writes
    /// itself and the scripts it reads.
    #[test]
    fn the_subset_fonts_keep_what_is_used() {
        let icons: Vec<char> = include_str!("look.rs")
            .lines()
            .filter(|l| l.trim_start().starts_with("pub const") && l.contains("\\u{"))
            .filter_map(|l| {
                let hex = l.split("\\u{").nth(1)?.split('}').next()?;
                char::from_u32(u32::from_str_radix(hex, 16).ok()?)
            })
            .collect();
        assert!(icons.len() > 40, "{icons:?}");
        assert_eq!(missing(PHOSPHOR, &icons), Vec::<char>::new());
        let text: Vec<char> = "Aaz09 ÁčŘßøœ ΑΩαω АЯая …–—·•→ “”‘’ €".chars().collect();
        assert_eq!(missing(INTER, &text), Vec::<char>::new());
        let mono: Vec<char> = "Aaz09 čř ΑΩ АЯ …→ └─│├ ▏".chars().collect();
        assert_eq!(missing(JETBRAINS_MONO, &mono), Vec::<char>::new());
    }

    #[test]
    fn the_fonts_are_in_place() {
        let defs = fonts(GuiLook::Modern, None);
        for name in [
            "inter",
            "inter-semibold",
            "jetbrains-mono",
            "jetbrains-mono-bold",
            ICONS,
        ] {
            assert!(defs.font_data.contains_key(name), "{name}");
        }
        assert_eq!(defs.families[&FontFamily::Proportional][0], "inter");
        assert_eq!(defs.families[&FontFamily::Monospace][0], "jetbrains-mono");
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            assert!(defs.families[&family].iter().any(|f| f == ICONS));
        }
        let classic = fonts(GuiLook::Classic, None);
        assert!(!classic.font_data.contains_key("inter"));
    }
}
