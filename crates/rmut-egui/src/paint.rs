//! The window, painted: mutt's four regions in a monospace grid.
//! Everything shown comes from `rmut-front`; this file only turns
//! its rows and styles into egui text.

use eframe::egui::{self, Color32, FontId, RichText, TextFormat, text::LayoutJob};
use rmut_front::pager::{Menu, PagerStyle, RowKind, recenter};
use rmut_front::status;
use rmut_front::style::{Color, Style};
use rmut_session::{Function as F, SortKey};

use crate::app::{Act, Gui, Mode, Prompt};
use crate::copying::{beside_links, marked};

/// A named color as the window paints it: in the modern look, a
/// palette tuned to its surfaces; in the classic one, xterm's shades.
fn color32(c: Color, fallback: Color32) -> Color32 {
    let look = LOOK.with(|l| l.get());
    if look.modern {
        return modern_color(c, fallback, &look);
    }
    match c {
        Color::Reset => fallback,
        Color::Black => Color32::from_rgb(0x00, 0x00, 0x00),
        Color::Red => Color32::from_rgb(0xcd, 0x00, 0x00),
        Color::Green => Color32::from_rgb(0x00, 0xcd, 0x00),
        Color::Yellow => Color32::from_rgb(0xcd, 0xcd, 0x00),
        Color::Blue => Color32::from_rgb(0x4c, 0x6c, 0xff),
        Color::Magenta => Color32::from_rgb(0xcd, 0x00, 0xcd),
        Color::Cyan => Color32::from_rgb(0x00, 0xcd, 0xcd),
        Color::White => Color32::from_rgb(0xe5, 0xe5, 0xe5),
        Color::DarkGray => Color32::from_rgb(0x7f, 0x7f, 0x7f),
        Color::LightRed => Color32::from_rgb(0xff, 0x5c, 0x5c),
        Color::LightGreen => Color32::from_rgb(0x5c, 0xff, 0x5c),
        Color::LightYellow => Color32::from_rgb(0xff, 0xff, 0x5c),
        Color::LightBlue => Color32::from_rgb(0x8c, 0xa8, 0xff),
        Color::LightMagenta => Color32::from_rgb(0xff, 0x5c, 0xff),
        Color::LightCyan => Color32::from_rgb(0x5c, 0xff, 0xff),
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// The modern look's reading of the sixteen terminal colors: the
/// semantic ones where a role fits, softer shades for the rest, the
/// bright variants the same hue a step toward the text.
fn modern_color(c: Color, fallback: Color32, look: &crate::look::Look) -> Color32 {
    let toward = |c: Color32| c.lerp_to_gamma(look.text, 0.25);
    match c {
        Color::Reset => fallback,
        Color::Black => look.canvas,
        Color::White => look.text,
        Color::DarkGray => look.weak,
        Color::Red => look.error,
        Color::LightRed => toward(look.error),
        Color::Green => look.quotes[1],
        Color::LightGreen => toward(look.quotes[1]),
        Color::Yellow => look.flagged,
        Color::LightYellow => toward(look.flagged),
        Color::Blue => look.accent,
        Color::LightBlue => look.unread,
        Color::Magenta => look.tagged,
        Color::LightMagenta => toward(look.tagged),
        Color::Cyan => look.quotes[0],
        Color::LightCyan => toward(look.quotes[0]),
        Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// Bold, faked by color (the monospace font has no bold face): the
/// text moves toward whichever of white and black stands further from
/// its ground, so a light canvas darkens it instead of washing it out.
fn embolden(fg: Color32, ground: Color32) -> Color32 {
    // Past the midpoint, black is the further pole.
    let pole = if luma(ground) > 255.0 / 2.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    pole.lerp_to_gamma(fg, 0.4)
}

/// Perceived brightness, 0 to 255 (Rec. 601 weights).
fn luma(c: Color32) -> f32 {
    0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b())
}

/// A canvas at least this bright takes egui's light theme and a dark
/// zebra. Above the midpoint, so a mid grey stays with the dark ones.
const LIGHT_CANVAS: f32 = 140.0;

/// The classic look on the built-in canvas, before the first frame
/// sets the configured one.
const CLASSIC: crate::look::Look = crate::look::Look {
    modern: false,
    dark: true,
    canvas: BG,
    text: FG,
    ..crate::look::DARK
};

/// The built-in canvas pair, where `[gui]` names none: the boot
/// screen, the preferences dialog and the embedded Neovim start
/// from it too.
pub(crate) const FG: Color32 = Color32::from_rgb(0xd8, 0xd8, 0xd8);
pub(crate) const BG: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);

thread_local! {
    /// The frame's look, set at the top of every draw so the style
    /// mapping reads the configured colors and faces, not the consts.
    static LOOK: std::cell::Cell<crate::look::Look> = const { std::cell::Cell::new(CLASSIC) };
}

/// The window canvas `[gui] background` / `foreground` name, when
/// they name one; None leaves it to the look.
fn configured_canvas(gui: &Gui) -> Option<(Color32, Color32)> {
    let gui_cfg = &gui.session.config.gui;
    if gui_cfg.background.is_none() && gui_cfg.foreground.is_none() {
        return None;
    }
    let pick = |name: &Option<String>, fallback| {
        name.as_deref()
            .and_then(rmut_front::style::parse_color)
            .map(|c| match c {
                Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
                other => xterm(other, fallback),
            })
            .unwrap_or(fallback)
    };
    Some((pick(&gui_cfg.background, BG), pick(&gui_cfg.foreground, FG)))
}

/// xterm's shade of a named color, whatever the look.
fn xterm(c: Color, fallback: Color32) -> Color32 {
    LOOK.with(|l| {
        let saved = l.get();
        l.set(CLASSIC);
        let out = color32(c, fallback);
        l.set(saved);
        out
    })
}

/// A front-end style as egui text: bold is left to the color (egui
/// has no monospace bold face by default), reverse swaps the pair.
fn format(style: Style, size: f32) -> TextFormat {
    format_in(style, size, true)
}

/// The same, choosing the face: the index and headers are always
/// monospace; the body may go proportional ([gui] proportional).
fn format_in(style: Style, size: f32, mono: bool) -> TextFormat {
    let look = LOOK.with(|l| l.get());
    let (canvas_bg, canvas_fg) = (look.canvas, look.text);
    let mut fg = color32(style.fg.unwrap_or(Color::Reset), canvas_fg);
    let mut bg = style
        .bg
        .map(|c| color32(c, canvas_bg))
        .unwrap_or(Color32::TRANSPARENT);
    if style.reversed {
        let solid_bg = if bg == Color32::TRANSPARENT {
            canvas_bg
        } else {
            bg
        };
        (fg, bg) = (solid_bg, fg);
    }
    // The modern look has bold faces; the classic one fakes bold by
    // color.
    let faces = look.modern && look.faces;
    let family = match (style.bold && faces, mono) {
        (true, true) => egui::FontFamily::Name(crate::look::MONO_BOLD.into()),
        (true, false) => egui::FontFamily::Name(crate::look::BOLD.into()),
        (false, true) => egui::FontFamily::Monospace,
        (false, false) => egui::FontFamily::Proportional,
    };
    if style.bold && !faces {
        let ground = if bg == Color32::TRANSPARENT {
            canvas_bg
        } else {
            bg
        };
        fg = embolden(fg, ground);
    }
    TextFormat {
        font_id: FontId::new(size, family),
        color: fg,
        background: bg,
        underline: if style.underline {
            egui::Stroke::new(1.0, fg)
        } else {
            egui::Stroke::NONE
        },
        ..Default::default()
    }
}

fn mono_line(job: &mut LayoutJob, text: &str, style: Style, size: f32) {
    job.append(text, 0.0, format(style, size));
    job.append("\n", 0.0, format(Style::new(), size));
}

/// A panel's id. egui names a panel by its id alone, window-wide, so
/// two rmuts in one host's window would share their menu bars and
/// sidebars; hosted, the id is salted with rmut's own `Ui`.
/// A resizable side panel's contents, stopped short of its divider's
/// grab zone. Rows that sense clicks and drags (the index's are drag
/// sources, a drop on the sidebar saving) took the drag from the
/// divider wherever they reached into the zone, which runs the grab
/// radius either side of the hairline, plus egui's interact radius;
/// so the divider moved only from outside the panel. The panel itself
/// keeps its whole width.
fn inset_for_divider(ui: &mut egui::Ui) -> egui::Ui {
    let whole = ui.max_rect();
    let interaction = &ui.style().interaction;
    let grab = interaction.resize_grab_radius_side + interaction.interact_radius;
    let mut rect = whole;
    rect.max.x -= 2.0 * grab;
    // The panel is as wide as what it holds: all of it.
    ui.advance_cursor_after_rect(whole);
    ui.new_child(egui::UiBuilder::new().max_rect(rect))
}

fn panel_id(gui: &Gui, root: &egui::Ui, name: &str) -> egui::Id {
    if gui.hosted {
        root.scope_id().with(name)
    } else {
        egui::Id::unique(name)
    }
}

pub fn draw(gui: &mut Gui, root: &mut egui::Ui) {
    let system_dark = root.ctx().system_theme().map(|t| t == egui::Theme::Dark);
    // The window's own fonts, for its look; a host keeps its own.
    let wanted = gui.session.config.gui.look();
    if !gui.hosted && gui.fonts_for != Some(wanted) {
        crate::app::install_fonts(root.ctx(), &gui.session.config.gui);
        gui.fonts_for = Some(wanted);
    }
    let mut look = crate::look::Look::of(&gui.session.config, system_dark, configured_canvas(gui));
    // egui takes new fonts in at the next pass: until then, no faces.
    look.faces = root.ctx().fonts(|f| {
        f.definitions()
            .families
            .contains_key(&egui::FontFamily::Name(crate::look::BOLD.into()))
    });
    LOOK.with(|l| l.set(look));
    // The canvas is the whole window's ground: every panel (menu
    // bar, help, status, sidebar) and every modal sits on it, not on
    // egui's stock gray. The widget theme follows the look, so menus
    // and dialogs stay readable on a light canvas too.
    if gui.look_applied != Some(look) || root.style().visuals.panel_fill != look.canvas {
        let visuals = look.visuals();
        // A host's window is the host's to style: rmut's visuals stay
        // on its own part of it
        if gui.hosted {
            *root.visuals_mut() = visuals;
            look.spacing(root.style_mut());
        } else {
            root.ctx().set_visuals(visuals);
            root.ctx().global_style_mut(|style| look.spacing(style));
        }
        gui.look_applied = Some(look);
    }
    if gui.prefs.is_some() {
        draw_prefs(gui, root);
    }
    // A question asked meanwhile (the close button's) comes first; the
    // dialog is back once it is answered.
    if gui.rule_form_has_keys() {
        crate::rule_form_view::draw(gui, root, &look);
    }
    if gui.about {
        draw_about(gui, root);
    }
    let size = gui.session.config.gui.size.unwrap_or(14.0).clamp(6.0, 40.0);
    if gui.intro.is_some() {
        let look = LOOK.with(|l| l.get());
        crate::guide_view::draw_intro(gui, root, &look, size);
    }
    let ctx = root.ctx().clone();
    let char_w = ctx.fonts_mut(|f| f.glyph_width(&FontId::monospace(size), ' '));
    let row_h = ctx.fonts_mut(|f| f.row_height(&FontId::monospace(size))) + 2.0;
    let bar_style = gui.theme.bar_style();

    egui::Panel::top(panel_id(gui, root, "menubar")).show(root, |ui| {
        menu_bar(gui, ui);
    });

    // The help bar (mutt's $help) across the top.
    if gui.session.config.ui.help() {
        egui::Panel::top(panel_id(gui, root, "help")).show(root, |ui| {
            let help = match gui.mode {
                Mode::Index => crate::paint::INDEX_HELP,
                Mode::Pager(_) => PAGER_HELP,
                Mode::Help { .. } => HELP_HELP,
                Mode::Folders(_) => FOLDERS_HELP,
                Mode::Attach { .. } => ATTACH_HELP,
                Mode::Image { .. } => IMAGE_HELP,
                Mode::Compose { .. } => COMPOSE_HELP,
                Mode::Edit { .. } => EDIT_HELP,
                Mode::NvimEdit => NVIM_HELP,
                Mode::Postponed { .. } => POSTPONED_HELP,
                Mode::Query { .. } => rmut_front::book::HELP,
                Mode::Guide { .. } => rmut_front::guide::view::HELP,
                Mode::Urls { .. } => URLS_HELP,
                Mode::Files { .. } => FILES_HELP,
                Mode::Triage { .. } => rmut_front::triage::HELP,
                Mode::Rules { .. } => rmut_front::rules::HELP,
                Mode::RuleList { .. } => rmut_front::rule_list::HELP,
            };
            if look.modern {
                if let Some(keys) = crate::chrome::hint_strip(ui, &look, help, size) {
                    gui.click(&keys);
                }
                return;
            }
            let mut job = LayoutJob::default();
            job.append(help, 0.0, format(bar_style, size));
            ui.add(egui::Label::new(job).truncate());
        });
    }

    // The message line at the very bottom, the status bar above it;
    // the modern look floats both (toasts, the command bar).
    if !look.modern {
        egui::Panel::bottom(panel_id(gui, root, "message")).show(root, |ui| {
            let text = match &gui.prompt {
                // The marker sits at the cursor, which stays in view;
                // a selection is in reverse video, as on the terminal
                // (R147).
                Some(Prompt::Line { label, edit, .. }) => {
                    let mut job = LayoutJob::default();
                    let parts =
                        rmut_front::editor::prompt_line_parts(label, edit, gui.view_size.cols);
                    for (text, selected) in parts {
                        let style = match selected {
                            true => Style::new().reversed(),
                            false => Style::new(),
                        };
                        job.append(&text, 0.0, format(style, size));
                    }
                    ui.add(egui::Label::new(job).truncate());
                    return;
                }
                Some(Prompt::Key { label, .. }) => label.clone(),
                None => gui
                    .notice()
                    .map(|n| n.text().to_string())
                    .unwrap_or_default(),
            };
            let style = match gui.notice() {
                Some(n) if n.is_error() && gui.prompt.is_none() => gui.theme.error,
                _ => Style::new(),
            };
            let mut job = LayoutJob::default();
            job.append(
                if text.is_empty() { " " } else { &text },
                0.0,
                format(style, size),
            );
            ui.add(egui::Label::new(job).truncate());
        });
    }
    // The footer: the modern look's chips where the status line is
    // the default one, mutt's line otherwise.
    let chips = look.modern
        && gui.session.config.ui.status_format.is_none()
        && matches!(gui.mode, Mode::Index | Mode::Pager(_));
    let footer = egui::Panel::bottom(panel_id(gui, root, "status")).show(root, |ui| {
        if chips {
            crate::chrome::footer(ui, gui, &look, size);
            return;
        }
        let width = (ui.available_width() / char_w) as usize;
        let rows = gui.view_size.rows;
        let text = match &gui.mode {
            Mode::Pager(pager) => status::pager_status(
                &gui.session,
                &status::PagerView {
                    view: &pager.view,
                    rows: &pager.rows,
                    scroll: pager.scroll,
                    full_headers: pager.full_headers,
                    hide_quoted: pager.hide_quoted,
                },
                rows,
                width,
            ),
            Mode::Triage { review } => review.status(),
            Mode::Rules { review } => review.status(),
            Mode::RuleList { list } => list.status(),
            Mode::Files { browser, .. } => match browser.tagged_count() {
                0 => format!(
                    "---rmut: {} [Files:{}]",
                    browser.title(),
                    browser.entries.len()
                ),
                n => format!(
                    "---rmut: {} [Files:{} Tagged:{n}]",
                    browser.title(),
                    browser.entries.len()
                ),
            },
            _ => status::index_status(&gui.session, gui.index_offset, width, rows),
        };
        if look.modern {
            ui.label(RichText::new(text).color(look.weak).size(size * 0.9));
            return;
        }
        let mut job = LayoutJob::default();
        job.append(&text, 0.0, format(bar_style, size));
        ui.add(egui::Label::new(job).truncate());
    });

    // The split layout: a message open shows beside the index rather
    // than in its place (a part view keeps the whole window).
    let split = gui.session.config.gui.layout() == rmut_core::config::GuiLayout::Split
        && matches!(&gui.mode, Mode::Pager(p) if p.back.is_none());
    // The sidebar, a left slice of the index view.
    if (matches!(gui.mode, Mode::Index) || split) && gui.sidebar_visible {
        // `[sidebar] width` is where it starts; a drag on its edge
        // moves it, and egui remembers where to.
        let sidebar_w = char_w * gui.session.config.sidebar.width.clamp(10, 40) as f32;
        egui::Panel::left(panel_id(gui, root, "sidebar"))
            .resizable(true)
            .default_size(sidebar_w)
            .size_range((char_w * 8.0)..=(char_w * 60.0))
            .show(root, |ui| {
                let mut sidebar_ui = inset_for_divider(ui);
                let ui = &mut sidebar_ui;
                ui.spacing_mut().item_spacing.y = 0.0;
                if look.modern {
                    let action = crate::chrome::sidebar(
                        ui,
                        &gui.sidebar,
                        gui.sidebar_sel,
                        gui.sidebar_open,
                        &look,
                        size,
                    );
                    match action {
                        Some(crate::chrome::SidebarAction::Open(i, spec)) => {
                            gui.sidebar_sel = i;
                            gui.open_mailbox_spec(&spec);
                        }
                        Some(crate::chrome::SidebarAction::Drop { spec, vi }) => {
                            gui.drop_on_mailbox(vi, &spec);
                        }
                        None => {}
                    }
                    return;
                }
                let mut open = None;
                for (i, (spec, count)) in gui.sidebar.iter().enumerate() {
                    let marker = if Some(i) == gui.sidebar_open {
                        ">"
                    } else {
                        " "
                    };
                    let label = status_label(spec);
                    let text = if *count > 0 {
                        format!("{marker}{label} ({count})")
                    } else {
                        format!("{marker}{label}")
                    };
                    let style = if i == gui.sidebar_sel {
                        Style::new().reversed()
                    } else {
                        Style::new()
                    };
                    let mut job = LayoutJob::default();
                    job.append(&text, 0.0, format(style, size));
                    let response = ui.add(
                        egui::Label::new(job)
                            .truncate()
                            .selectable(false)
                            .sense(egui::Sense::click()),
                    );
                    hover(ui, &response);
                    if response.clicked() {
                        open = Some((i, spec.clone()));
                    }
                }
                // The stripe opens what it names, the way every mail
                // window's folder list does.
                if let Some((i, spec)) = open {
                    gui.sidebar_sel = i;
                    gui.open_mailbox_spec(&spec);
                }
            });
    }

    let footer_height = footer.response.rect.height();
    if split {
        let index_row = match crate::rows::structured(gui, &look) {
            true => crate::rows::row_height(size),
            false => row_h,
        };
        let full = root.available_rect_before_wrap().width();
        egui::Panel::left(panel_id(gui, root, "split-index"))
            .resizable(true)
            .default_size((full * 0.42).max(320.0))
            .size_range(240.0..=(full * 0.7).max(260.0))
            .frame(
                egui::Frame::NONE
                    .fill(look.canvas)
                    .stroke(egui::Stroke::new(1.0, look.border)),
            )
            .show(root, |ui| {
                let mut rows_ui = inset_for_divider(ui);
                let ui = &mut rows_ui;
                if gui.quick_shown() {
                    quick_bar(gui, ui, &look, size);
                }
                let rows = (ui.available_height() / index_row).max(1.0) as usize;
                let width = ((ui.available_width() / char_w) as usize).max(20);
                draw_index(gui, ui, rows, width, size);
            });
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(look.canvas))
        .show(root, |ui| {
            if look.modern && gui.session.busy().is_some() {
                crate::chrome::busy_bar(ui, &look, ui.max_rect());
            }
            if matches!(gui.mode, Mode::Index) && gui.quick_shown() {
                quick_bar(gui, ui, &look, size);
            }
            // The index's rows are taller in the modern look: the page
            // is counted in them.
            // So are the other lists', and they have a heading row.
            let list_screen = look.modern
                && matches!(
                    gui.mode,
                    Mode::Postponed { .. }
                        | Mode::Query { .. }
                        | Mode::Urls { .. }
                        | Mode::Attach { .. }
                        | Mode::Files { .. }
                        | Mode::Folders(_)
                        | Mode::Triage { .. }
                        | Mode::Rules { .. }
                        | Mode::RuleList { .. }
                );
            let page_row = match (
                matches!(gui.mode, Mode::Index) && crate::rows::structured(gui, &look),
                list_screen,
            ) {
                (true, _) => crate::rows::row_height(size),
                (_, true) => crate::lists::row_height(size),
                _ => row_h,
            };
            let rows = (ui.available_height() / page_row).max(1.0) as usize;
            let rows = match list_screen {
                true => rows.saturating_sub(1).max(1),
                false => rows,
            };
            let mut width = ((ui.available_width() / char_w) as usize).max(20);
            // The modern look reads a message in a column: lines no
            // longer than a book's, centered in the window.
            if look.modern && matches!(gui.mode, Mode::Pager(_)) {
                width = width.min(READING_COLUMNS);
            }
            gui.view_size = rmut_front::ViewSize { rows, cols: width };
            match &gui.mode {
                Mode::Index => draw_index(gui, ui, rows, width, size),
                Mode::Pager(_) => {
                    // mutt's $pager_index_lines: a slice of the index
                    // stays above the message.
                    let il = match split {
                        // The index is beside it already.
                        true => 0,
                        false => (gui.session.config.pager.index_lines as usize)
                            .min(rows.saturating_sub(1)),
                    };
                    if il > 0 {
                        draw_index(gui, ui, il, width, size);
                    }
                    draw_pager(gui, ui, rows - il, width, size);
                }
                Mode::Help { .. } => draw_help(gui, ui, rows, size),
                Mode::Guide { .. } => crate::guide_view::draw(gui, ui, &look, size),
                Mode::NvimEdit => draw_nvim(gui, ui, rows, width, size),
                Mode::Edit { .. } => draw_builtin_editor(gui, ui, rows, size),
                Mode::Compose { .. } => draw_compose(gui, ui, size),
                Mode::Postponed { .. } | Mode::Query { .. } | Mode::Urls { .. } => {
                    draw_list(gui, ui, rows, size)
                }
                Mode::Attach { .. } => draw_attach(gui, ui, rows, size),
                Mode::Image { uri, bytes, .. } => {
                    let image = egui::Image::from_bytes(
                        uri.clone(),
                        egui::load::Bytes::Shared(bytes.clone()),
                    )
                    .max_size(ui.available_size())
                    .shrink_to_fit();
                    ui.centered_and_justified(|ui| {
                        ui.add(image);
                    });
                }
                Mode::Triage { .. } => draw_triage(gui, ui, rows, width, size),
                Mode::Rules { .. } => draw_rules(gui, ui, rows, width, size),
                Mode::RuleList { .. } => draw_rule_list(gui, ui, rows, width, size),
                Mode::Files { .. } => draw_files(gui, ui, rows, size),
                Mode::Folders(_) => draw_folders(gui, ui, rows, size),
            }
        });
    if look.modern {
        let ctx = root.ctx().clone();
        crate::chrome::toast(&ctx, gui, &look, size, footer_height, chips);
        if let Some(mouse) = crate::chrome::command_bar(&ctx, gui, &look, size, footer_height) {
            gui.line_mouse(mouse);
        }
        if let Some(keys) = crate::chrome::question_dialog(&ctx, gui, &look, size) {
            gui.answer(&keys);
        }
    }
    if gui.palette.is_some() {
        let ctx = root.ctx().clone();
        let (pick, mouse) = crate::chrome::palette(&ctx, gui, &look, size);
        if let Some(mouse) = mouse {
            gui.line_mouse(mouse);
        }
        if let Some(pick) = pick {
            gui.palette = None;
            gui.run_pick(pick);
        }
    }
}

/// The Preferences dialog, over everything, while it is open.
fn draw_prefs(gui: &mut Gui, root: &mut egui::Ui) {
    let look = LOOK.with(|l| l.get());
    gui.prefs_window_seen(root.ctx());
    let hosted = gui.hosted;
    let info = root.ctx().input(|i| i.viewport().clone());
    let zoom = root.ctx().zoom_factor();
    if look.modern {
        let (asked, should_close) = crate::prefs_view::draw(gui, root, &look);
        if asked.reset
            && let Some(prefs) = gui.prefs.as_mut()
        {
            prefs.reset();
        }
        // A setting's name clicked: the dialog closes (its changes
        // kept, as closing keeps them) and the help opens on it.
        gui.prefs_frame(
            root.ctx(),
            asked.close || should_close || asked.help.is_some(),
        );
        if let Some(target) = asked.help {
            gui.open_guide(target);
        }
        return;
    }
    let mut reset = false;
    let mut close = false;
    let mut help = false;
    let response = egui::Modal::new(egui::Id::unique("prefs")).show(root.ctx(), |ui| {
        ui.set_width(380.0);
        ui.heading("Preferences");
        ui.add_space(6.0);
        let Some(prefs) = gui.prefs.as_mut() else {
            return;
        };
        egui::Grid::new("prefs-grid")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                ui.label("Text size");
                ui.add(egui::Slider::new(&mut prefs.size, 8.0..=32.0).suffix(" pt"));
                ui.end_row();
                if !hosted {
                    ui.label("Window");
                    ui.horizontal(|ui| {
                        crate::prefs_view::window_row(ui, prefs, &info, zoom);
                    });
                    ui.end_row();
                }
                ui.label("Font file");
                // Taken on Enter or on leaving the box, not per letter.
                let typed = ui.add(
                    egui::TextEdit::singleline(&mut prefs.font_edit)
                        .hint_text("~/.fonts/mono.ttf (empty: built-in)"),
                );
                if typed.lost_focus() {
                    prefs.font.clone_from(&prefs.font_edit);
                }
                ui.end_row();
                ui.label("Terminal");
                let typed = ui.add(
                    egui::TextEdit::singleline(&mut prefs.terminal_edit)
                        .hint_text("$TERMINAL, else foot/alacritty/kitty/xterm"),
                );
                if typed.lost_focus() {
                    prefs.terminal.clone_from(&prefs.terminal_edit);
                }
                ui.end_row();
                ui.label("Colors");
                ui.checkbox(&mut prefs.custom_colors, "my own background and text");
                ui.end_row();
                ui.label("Background");
                ui.add_enabled_ui(prefs.custom_colors, |ui| {
                    ui.color_edit_button_srgba(&mut prefs.background)
                });
                ui.end_row();
                ui.label("Foreground");
                ui.add_enabled_ui(prefs.custom_colors, |ui| {
                    ui.color_edit_button_srgba(&mut prefs.foreground)
                });
                ui.end_row();
                ui.label("Body");
                ui.checkbox(&mut prefs.proportional, "proportional face for prose");
                ui.end_row();
                ui.label("Images");
                ui.checkbox(&mut prefs.inline_images, "image parts inline in the body");
                ui.end_row();
                ui.label("HTML");
                ui.checkbox(&mut prefs.html_text, "render text/html as text");
                ui.end_row();
                ui.label("Editor");
                egui::ComboBox::from_id_salt("prefs-editor")
                    .selected_text(match prefs.editor {
                        crate::app::EditorMode::External => "$EDITOR in a terminal",
                        crate::app::EditorMode::Builtin => "built-in text box",
                        crate::app::EditorMode::Nvim => "embedded Neovim",
                    })
                    .show_ui(ui, |ui| {
                        for (mode, label) in [
                            (crate::app::EditorMode::External, "$EDITOR in a terminal"),
                            (crate::app::EditorMode::Builtin, "built-in text box"),
                            (crate::app::EditorMode::Nvim, "embedded Neovim"),
                        ] {
                            ui.selectable_value(&mut prefs.editor, mode, label);
                        }
                    });
                ui.end_row();
            });
        ui.add_space(8.0);
        ui.label("Changes take effect at once and are kept when this closes.");
        ui.horizontal(|ui| {
            if ui.button("Reset to defaults").clicked() {
                reset = true;
            }
            if ui.button("Close").clicked() {
                close = true;
            }
            if ui
                .button("Help")
                .on_hover_text("the window's settings in the help")
                .clicked()
            {
                help = true;
            }
        });
    });
    if reset && let Some(prefs) = gui.prefs.as_mut() {
        prefs.reset();
    }
    gui.prefs_frame(root.ctx(), close || help || response.should_close());
    if help {
        gui.open_guide("ref-window-configuration");
    }
}

/// The About box.
fn draw_about(gui: &mut Gui, root: &mut egui::Ui) {
    let look = LOOK.with(|l| l.get());
    let response = egui::Modal::new(egui::Id::unique("about")).show(root.ctx(), |ui| {
        ui.set_width(360.0);
        ui.vertical_centered(|ui| {
            if look.modern {
                ui.add_space(look.space[1]);
                if look.faces {
                    ui.label(
                        RichText::new(crate::look::icon::ENVELOPE_OPEN)
                            .font(FontId::new(
                                36.0,
                                egui::FontFamily::Name(crate::look::ICONS.into()),
                            ))
                            .color(look.accent),
                    );
                }
                ui.label(
                    RichText::new("rmut")
                        .font(FontId::new(
                            24.0,
                            match look.faces {
                                true => egui::FontFamily::Name(crate::look::BOLD.into()),
                                false => egui::FontFamily::Proportional,
                            },
                        ))
                        .color(look.text),
                );
                ui.label(
                    RichText::new(format!("rmut-egui {}", env!("CARGO_PKG_VERSION")))
                        .color(look.weak),
                );
                ui.add_space(look.space[2]);
                ui.label(
                    RichText::new("mutt's engine in a window: the rmut-session").color(look.text),
                );
                ui.label(RichText::new("mail library under an egui front end.").color(look.text));
                ui.add_space(look.space[2]);
                ui.hyperlink("https://github.com/jaroslavpachola/rmut");
                ui.label(RichText::new("MIT license").color(look.weak).size(12.5));
                ui.add_space(look.space[2]);
                if ui
                    .add(
                        egui::Button::new(RichText::new("Close").color(look.on_accent))
                            .fill(look.accent)
                            .min_size(egui::vec2(96.0, 0.0)),
                    )
                    .clicked()
                {
                    gui.about = false;
                }
                ui.add_space(look.space[0]);
                return;
            }
            ui.heading("rmut");
            ui.label(format!("rmut-egui {}", env!("CARGO_PKG_VERSION")));
            ui.add_space(6.0);
            ui.label("mutt's engine in a window: the rmut-session");
            ui.label("mail library under an egui front end.");
            ui.add_space(6.0);
            ui.hyperlink("https://github.com/jaroslavpachola/rmut");
            ui.label("MIT license");
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                gui.about = false;
            }
        });
    });
    if response.should_close() {
        gui.about = false;
    }
}

/// The help screen and the error history: lines, scrolled.
fn draw_help(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, size: f32) {
    let region = ui.available_rect_before_wrap().intersect(ui.clip_rect());
    let wheel = wheel_rows(gui, ui, size, region);
    let Mode::Help { lines, scroll } = &mut gui.mode else {
        return;
    };
    let max = lines.len().saturating_sub(rows);
    *scroll = (*scroll as i64 + wheel).clamp(0, max as i64) as usize;
    let look = LOOK.with(|l| l.get());
    if look.modern {
        draw_help_modern(ui, lines, *scroll, rows, &look, size);
        return;
    }
    let mut job = LayoutJob::default();
    for line in lines.iter().skip(*scroll).take(rows) {
        mono_line(&mut job, line, Style::new(), size);
    }
    ui.add(egui::Label::new(job).extend());
}

/// The help screen in the modern look: section headings, and under
/// the key tables each line as its keys on keycaps and what they do;
/// other sections (the patterns) as they are written.
fn draw_help_modern(
    ui: &mut egui::Ui,
    lines: &[String],
    scroll: usize,
    rows: usize,
    look: &crate::look::Look,
    size: f32,
) {
    // The section a line is in: its heading, the last unindented line
    // above it.
    let heading_above = |at: usize| {
        lines[..=at]
            .iter()
            .rev()
            .find(|l| !l.is_empty() && !l.starts_with(' '))
            .map(String::as_str)
            .unwrap_or("")
    };
    let margin = ((ui.available_width() - 760.0) / 2.0).max(look.space[3]);
    ui.spacing_mut().item_spacing.y = 2.0;
    for (at, line) in lines.iter().enumerate().skip(scroll).take(rows) {
        ui.horizontal(|ui| {
            ui.add_space(margin);
            if line.is_empty() {
                ui.add_space(size * 0.4);
                return;
            }
            if !line.starts_with(' ') {
                ui.label(
                    RichText::new(line)
                        .font(FontId::new(
                            size * 1.1,
                            match look.faces {
                                true => egui::FontFamily::Name(crate::look::BOLD.into()),
                                false => egui::FontFamily::Proportional,
                            },
                        ))
                        .color(look.accent),
                );
                return;
            }
            let keyed = heading_above(at).ends_with("keys");
            // A key line is its keys, then what they do: told apart by
            // the description it ends with, so a long key list does not
            // run into it.
            let split = keyed
                .then(|| {
                    rmut_session::Function::all()
                        .iter()
                        .map(|f| f.describe())
                        .chain(rmut_front::PagerAction::all().iter().map(|a| a.describe()))
                        .filter(|d| line.ends_with(d))
                        .max_by_key(|d| d.len())
                })
                .flatten();
            let Some(what) = split else {
                ui.label(
                    RichText::new(line.trim_start())
                        .monospace()
                        .color(look.weak),
                );
                return;
            };
            let keys = line[..line.len() - what.len()].trim();
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(180.0, size * 1.6), egui::Sense::hover());
            let mut x = rect.left();
            for key in keys.split_whitespace() {
                let g = ui.painter().layout_no_wrap(
                    key.to_string(),
                    FontId::monospace(size * 0.85),
                    look.text,
                );
                let cap = egui::Rect::from_min_size(
                    egui::pos2(x, rect.center().y - g.size().y / 2.0 - 2.0),
                    g.size() + egui::vec2(10.0, 4.0),
                );
                ui.painter().rect(
                    cap,
                    egui::CornerRadius::same(4),
                    look.sunken,
                    egui::Stroke::new(1.0, look.border),
                    egui::StrokeKind::Inside,
                );
                ui.painter()
                    .galley(cap.min + egui::vec2(5.0, 2.0), g, look.text);
                x = cap.right() + 4.0;
            }
            ui.label(RichText::new(what).color(look.text).size(size * 0.95));
        });
    }
}

/// Embedded Neovim's grid, cell by cell, with its cursor.
fn draw_nvim(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, width: usize, size: f32) {
    let Some((crate::app::Editor::Nvim(nvim), _)) = gui.editor.as_mut() else {
        return;
    };
    nvim.resize(width, rows);
    ui.spacing_mut().item_spacing.y = 0.0;
    let to32 = |c: u32| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
    let (cursor_row, cursor_col) = nvim.grid.cursor;
    for (y, row) in nvim.grid.cells.iter().enumerate().take(rows) {
        // A run of cells in one look is one section:
        // per cell, a screen was two thousand of them.
        let mut job = LayoutJob::default();
        let mut run = String::new();
        let mut look: Option<(Color32, Color32, bool)> = None;
        let flush = |job: &mut LayoutJob, run: &mut String, look| {
            if let Some((fg, bg, underline)) = look {
                job.append(
                    run,
                    0.0,
                    TextFormat {
                        font_id: FontId::monospace(size),
                        color: fg,
                        background: bg,
                        underline: if underline {
                            egui::Stroke::new(1.0, fg)
                        } else {
                            egui::Stroke::NONE
                        },
                        ..Default::default()
                    },
                );
            }
            run.clear();
        };
        for (x, cell) in row.iter().enumerate() {
            let attr = nvim.attrs.get(&cell.hl).copied().unwrap_or_default();
            let mut fg = to32(attr.fg.unwrap_or(nvim.default_fg));
            let mut bg = to32(attr.bg.unwrap_or(nvim.default_bg));
            if attr.reverse != (y == cursor_row && x == cursor_col) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if attr.bold {
                fg = embolden(fg, bg);
            }
            let this = Some((fg, bg, attr.underline));
            if this != look {
                flush(&mut job, &mut run, look);
                look = this;
            }
            run.push_str(&cell.text);
        }
        flush(&mut job, &mut run, look);
        ui.add(egui::Label::new(job).extend());
    }
}

/// The built-in editor: the draft in a text box.
fn draw_builtin_editor(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, size: f32) {
    // Ctrl+Enter finishes, Esc abandons; consumed
    // here so the text box never sees them.
    let done = ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
    let abandon = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let mut button_done = false;
    let mut button_abandon = false;
    // What names the text box for assistive tech.
    let mut title = None;
    let look = LOOK.with(|l| l.get());
    match look.modern {
        // A toolbar: what is being written, the keys, and the two ways
        // out, finishing the primary one.
        true => {
            ui.add_space(look.space[1]);
            ui.horizontal(|ui| {
                ui.add_space(look.space[2]);
                if look.faces {
                    ui.label(
                        RichText::new(crate::look::icon::PENCIL)
                            .font(FontId::new(
                                size * 1.1,
                                egui::FontFamily::Name(crate::look::ICONS.into()),
                            ))
                            .color(look.accent),
                    );
                }
                title = Some(
                    ui.label(
                        RichText::new("Writing the draft")
                            .size(size * 1.05)
                            .color(look.text),
                    )
                    .id,
                );
                ui.label(
                    RichText::new("Ctrl+Enter finishes, Esc abandons")
                        .size(size * 0.85)
                        .color(look.weak),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(look.space[2]);
                    button_done = ui
                        .add(
                            egui::Button::new(RichText::new("Done").color(look.on_accent))
                                .fill(look.accent),
                        )
                        .clicked();
                    button_abandon = ui.button("Abandon").clicked();
                });
            });
            ui.add_space(look.space[1]);
        }
        false => {
            ui.horizontal(|ui| {
                button_done = ui.button("Done (Ctrl+Enter)").clicked();
                button_abandon = ui.button("Abandon (Esc)").clicked();
            });
            ui.separator();
        }
    }
    let proportional = gui.session.config.gui.proportional.unwrap_or(false);
    let Mode::Edit { text, .. } = &mut gui.mode else {
        return;
    };
    let font = if proportional {
        FontId::proportional(size)
    } else {
        FontId::monospace(size)
    };
    let editor = |ui: &mut egui::Ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut edit = egui::TextEdit::multiline(text)
                .font(font)
                .desired_width(f32::INFINITY)
                .desired_rows(rows.saturating_sub(2));
            if look.modern {
                edit = edit.frame(egui::Frame::NONE);
            }
            let mut response = ui.add(edit);
            match title {
                Some(id) => response = response.labelled_by(id),
                // The classic look has no title on screen; the text
                // box still says what it is to assistive tech.
                None => {
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_label("Writing the draft");
                    });
                }
            }
            if ui.memory(|m| m.focused().is_none()) {
                response.request_focus();
            }
        });
    };
    match look.modern {
        // The text on a sheet of its own, set into the canvas.
        true => {
            egui::Frame::new()
                .fill(look.sunken)
                .stroke(egui::Stroke::new(1.0, look.border))
                .corner_radius(egui::CornerRadius::same(look.radius as u8))
                .inner_margin(egui::Margin::same(12))
                .outer_margin(egui::Margin::symmetric(12, 0))
                .show(ui, editor);
        }
        false => editor(ui),
    }
    if done || button_done {
        gui.finish_edit(true);
    } else if abandon || button_abandon {
        gui.finish_edit(false);
    }
}

/// The compose menu: the draft's headers and its attachments.
fn draw_compose(gui: &mut Gui, ui: &mut egui::Ui, size: f32) {
    let look = LOOK.with(|l| l.get());
    if look.modern {
        crate::compose_view::draw(gui, ui, &look, size);
        return;
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    let Mode::Compose { sel } = gui.mode else {
        return;
    };
    let header_style = Style::new().fg(gui.theme.header).bold();
    let mut job = LayoutJob::default();
    for (name, value) in gui.compose_header_lines() {
        job.append(&format!("{name:>9}: "), 0.0, format(header_style, size));
        job.append(&value, 0.0, format(Style::new(), size));
        job.append("\n", 0.0, format(Style::new(), size));
    }
    mono_line(&mut job, "", Style::new(), size);
    mono_line(&mut job, "-- Attachments", header_style, size);
    ui.add(egui::Label::new(job).extend());
    let entries = gui.compose_entries();
    let mut clicked = None;
    for (i, entry) in entries.iter().enumerate() {
        let style = if i == sel {
            Style::new().reversed()
        } else {
            Style::new()
        };
        let mut job = LayoutJob::default();
        job.append(&format!(" {:>2} {entry}", i + 1), 0.0, format(style, size));
        let response = ui.add(
            egui::Label::new(job)
                .extend()
                .selectable(false)
                .sense(egui::Sense::click()),
        );
        hover(ui, &response);
        if response.clicked() {
            clicked = Some((i, response.double_clicked()));
        }
    }
    if let Some((i, open)) = clicked {
        if let Mode::Compose { sel } = &mut gui.mode {
            *sel = i;
        }
        if open {
            gui.click("<enter>");
        }
    }
}

/// A classic row: mutt's text, reversed under the cursor, bold where
/// `bold`; its response says what the pointer did.
fn text_row(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    bold: bool,
    size: f32,
) -> egui::Response {
    let mut style = Style::new();
    if bold {
        style = style.bold();
    }
    styled_row(ui, text, style, selected, size)
}

/// [`text_row`] in a given style, reversed under the cursor.
fn styled_row(
    ui: &mut egui::Ui,
    text: &str,
    mut style: Style,
    selected: bool,
    size: f32,
) -> egui::Response {
    if selected {
        style = style.reversed();
    }
    let mut job = LayoutJob::default();
    job.append(
        if text.is_empty() { " " } else { text },
        0.0,
        format(style, size),
    );
    let response = ui.add(
        egui::Label::new(job)
            .extend()
            .selectable(false)
            .sense(egui::Sense::click()),
    );
    hover(ui, &response);
    response
}

/// The postponed, query and URL menus: one list with a cursor.
fn draw_list(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, size: f32) {
    use crate::look::icon;
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    // The drafts marked with d (R132): a trash mark in the modern
    // look, mutt's D in the classic one.
    let deleted: Vec<bool> = match &gui.mode {
        Mode::Postponed { deleted, .. } => deleted.clone(),
        _ => Vec::new(),
    };
    let (rows_text, sel) = match &gui.mode {
        Mode::Postponed { drafts, sel, .. } => {
            (drafts.iter().map(|d| d.1.clone()).collect::<Vec<_>>(), *sel)
        }
        Mode::Query { book } => (book.rows(), book.sel),
        Mode::Urls { urls, sel, .. } => (urls.clone(), *sel),
        _ => return,
    };
    let n = rows_text.len();
    let (glyph, title, note, row_icon) = match &gui.mode {
        Mode::Postponed { .. } => (icon::DRAFT, "Postponed", format!("{n} drafts"), icon::DRAFT),
        Mode::Query { .. } => (icon::USERS, "Addresses", format!("{n} found"), icon::USER),
        _ => (
            icon::LINK,
            "Links",
            format!("{n} in the message"),
            icon::LINK,
        ),
    };
    if look.modern {
        crate::lists::heading(ui, &look, size, glyph, title, &note);
    }
    let mut clicked = None;
    for (i, text) in rows_text
        .iter()
        .enumerate()
        .skip(crate::lists::first_shown(sel, rows))
        .take(rows)
    {
        let response = match look.modern {
            true => {
                // An address book entry: the name first, then the
                // address and what it is (R136).
                let (name, address) = match &gui.mode {
                    Mode::Query { book } => book.parts(i),
                    // Any other row reading "name <address>": the
                    // name first.
                    _ => match text.rsplit_once(" <") {
                        Some((name, rest)) if !name.trim().is_empty() => (
                            name.trim().to_string(),
                            rest.trim_end_matches('>').to_string(),
                        ),
                        _ => (text.clone(), String::new()),
                    },
                };
                crate::lists::item(
                    ui,
                    &look,
                    size,
                    &crate::lists::Item {
                        icon: Some((row_icon, look.weak)),
                        title: &name,
                        detail: &address,
                        selected: i == sel,
                        mark: deleted.get(i).copied().unwrap_or(false).then_some((
                            icon::TRASH,
                            look.error,
                            "deleted",
                        )),
                        deleted: deleted.get(i).copied().unwrap_or(false),
                        ..Default::default()
                    },
                )
            }
            // The classic look: mutt's row, a marked draft in the
            // theme's deleted color as the index's (R133).
            false if matches!(gui.mode, Mode::Postponed { .. }) => {
                let marked = deleted.get(i).copied().unwrap_or(false);
                let (row, style) =
                    rmut_front::compose::postponed_row(i + 1, text, marked, &gui.theme);
                styled_row(ui, &row, style, i == sel, size)
            }
            false => text_row(ui, text, i == sel, false, size),
        };
        if response.clicked() {
            clicked = Some((i, response.double_clicked()));
        }
    }
    if let Some((i, open)) = clicked {
        match &mut gui.mode {
            Mode::Postponed { sel, .. } => *sel = i,
            Mode::Query { book } => book.sel = i,
            Mode::Urls { sel, .. } => *sel = i,
            _ => {}
        }
        if open {
            gui.click("<enter>");
        }
    }
}

/// mutt's attachment menu: the parts, a cursor, and their marks.
fn draw_attach(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, size: f32) {
    use crate::look::icon;
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    let Mode::Attach {
        msg_path,
        parts,
        sel,
        ..
    } = &gui.mode
    else {
        return;
    };
    let sel = *sel;
    if look.modern {
        crate::lists::heading(
            ui,
            &look,
            size,
            icon::PAPERCLIP,
            "Attachments",
            &format!("{} parts", parts.len()),
        );
    }
    let mut clicked = None;
    for (i, part) in parts
        .iter()
        .enumerate()
        .skip(crate::lists::first_shown(sel, rows))
        .take(rows)
    {
        let marked = gui.session.part_marked(msg_path, i);
        let size_text = rmut_front::pager::humanize_size(part.size as u64);
        let response = match look.modern {
            true => crate::lists::item(
                ui,
                &look,
                size,
                &crate::lists::Item {
                    icon: Some((crate::lists::mime_icon(&part.mimetype), look.accent)),
                    title: rmut_front::attach::part_title(part),
                    detail: &part.mimetype,
                    indent: part.depth,
                    trailing: &size_text,
                    mark: marked.then_some((icon::TRASH, look.error, "to delete")),
                    selected: i == sel,
                    ..Default::default()
                },
            ),
            false => {
                let text = format!(
                    "{:>3} {} [{:<24}] {:>6}  {}{}",
                    i + 1,
                    if marked { 'D' } else { ' ' },
                    part.mimetype,
                    size_text,
                    rmut_front::attach::part_tree(part),
                    rmut_front::attach::part_title(part),
                );
                text_row(ui, &text, i == sel, false, size)
            }
        };
        if response.clicked() {
            clicked = Some((i, response.double_clicked()));
        }
    }
    if let Some((i, open)) = clicked {
        if let Mode::Attach { sel, .. } = &mut gui.mode {
            *sel = i;
        }
        if open {
            gui.click("<enter>");
        }
    }
}

/// The triage review: the digest, then the proposals to tick.
fn draw_triage(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, width: usize, size: f32) {
    use crate::look::icon;
    let Mode::Triage { review } = &gui.mode else {
        return;
    };
    use rmut_front::triage::Line as Row;
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    if look.modern {
        crate::lists::heading(
            ui,
            &look,
            size,
            icon::CHECK_SQUARE,
            "Triage",
            &format!("{} marks proposed", review.triage.proposals.len()),
        );
    }
    let shown: Vec<Row> = review
        .lines()
        .into_iter()
        .skip(review.top)
        .take(rows)
        .collect();
    // A click on a proposal ticks or unticks it.
    let mut clicked = None;
    for row in shown {
        if look.modern {
            match row {
                Row::Text(text) | Row::Heading(text) if text.is_empty() => {
                    ui.add_space(crate::lists::row_height(size));
                }
                Row::Text(text) => {
                    text_line(ui, size, RichText::new(text).color(look.text));
                }
                Row::Heading(text) => {
                    text_line(ui, size, RichText::new(text).color(look.accent).strong());
                }
                Row::Item {
                    index, selected, ..
                } => {
                    let Some(p) = review.triage.proposals.get(index) else {
                        continue;
                    };
                    let mut detail = format!("{}  {}: {}", p.reference, p.from, p.subject);
                    if !p.reason.is_empty() {
                        detail.push_str(" - ");
                        detail.push_str(&p.reason);
                    }
                    let action = p.action.name();
                    let tick = match p.accepted {
                        true => (icon::CHECK_SQUARE, look.accent),
                        false => (icon::SQUARE, look.weak),
                    };
                    let response = crate::lists::item(
                        ui,
                        &look,
                        size,
                        &crate::lists::Item {
                            icon: Some(tick),
                            title: &action,
                            strong: p.accepted,
                            detail: &detail,
                            trailing: if p.accepted { "ticked" } else { "" },
                            selected,
                            ..Default::default()
                        },
                    );
                    if response.clicked() {
                        clicked = Some(index);
                    }
                }
            }
            continue;
        }
        let (text, style, item) = match row {
            Row::Text(text) => (text, Style::new(), None),
            Row::Heading(text) => (text, Style::new().bold(), None),
            Row::Item {
                index,
                selected,
                text,
            } => {
                let style = match selected {
                    true => Style::new().reversed(),
                    false => Style::new(),
                };
                (format!("{text:<width$}"), style, Some(index))
            }
        };
        let mut job = LayoutJob::default();
        job.append(
            if text.is_empty() { " " } else { &text },
            0.0,
            format(style, size),
        );
        let label = egui::Label::new(job).extend().selectable(false);
        match item {
            Some(index) => {
                let response = ui.add(label.sense(egui::Sense::click()));
                hover(ui, &response);
                if response.clicked() {
                    clicked = Some(index);
                }
            }
            None => {
                ui.add(label);
            }
        }
    }
    if let Some(index) = clicked
        && let Mode::Triage { review } = &mut gui.mode
    {
        review.toggle(index);
    }
}

/// The review of a run of the rules: what could not run, then the
/// rules to tick and, under an opened one, its messages.
fn draw_rules(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, width: usize, size: f32) {
    use crate::look::icon;
    use rmut_front::rules::{Entry, Line as Row, Tick};
    let Mode::Rules { review } = &gui.mode else {
        return;
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    if look.modern {
        let (all, ticked) = review.counts();
        crate::lists::heading(
            ui,
            &look,
            size,
            icon::FILTER,
            "Rules",
            &format!("{ticked} of {all} messages ticked"),
        );
    }
    let shown: Vec<Row> = review
        .lines()
        .into_iter()
        .skip(review.top)
        .take(rows)
        .collect();
    // A click on a row ticks or unticks it; a double click on a rule
    // shows or hides its messages (the two clicks' ticks cancel).
    let mut clicked = None;
    let mut opened = None;
    for row in shown {
        if look.modern {
            match row {
                Row::Text(text) | Row::Heading(text) if text.is_empty() => {
                    ui.add_space(crate::lists::row_height(size));
                }
                Row::Text(text) => {
                    text_line(ui, size, RichText::new(text).color(look.text));
                }
                Row::Heading(text) => {
                    text_line(ui, size, RichText::new(text).color(look.accent).strong());
                }
                Row::Item {
                    index, selected, ..
                } => {
                    let Some(entry) = review.row(index) else {
                        continue;
                    };
                    let tick = match entry.tick {
                        Tick::All => (icon::CHECK_SQUARE, look.accent),
                        Tick::Some => (icon::CHECK_SQUARE, look.weak),
                        Tick::None => (icon::SQUARE, look.weak),
                    };
                    let is_rule = matches!(entry.entry, Entry::Rule(_));
                    let trailing = match (is_rule, entry.tick) {
                        (true, _) => entry.count.as_str(),
                        (false, Tick::None) => "",
                        (false, _) => "ticked",
                    };
                    let response = crate::lists::item(
                        ui,
                        &look,
                        size,
                        &crate::lists::Item {
                            icon: Some(tick),
                            title: &entry.title,
                            strong: is_rule,
                            detail: &entry.detail,
                            trailing,
                            selected,
                            indent: usize::from(!is_rule),
                            ..Default::default()
                        },
                    );
                    if response.double_clicked() && is_rule {
                        opened = Some(index);
                    } else if response.clicked() {
                        clicked = Some(index);
                    }
                }
            }
            continue;
        }
        if let Some((index, response)) = classic_line(ui, row, width, size) {
            if response.double_clicked() {
                opened = Some(index);
            } else if response.clicked() {
                clicked = Some(index);
            }
        }
    }
    if let Mode::Rules { review } = &mut gui.mode {
        if let Some(index) = opened {
            // The double click's first click ticked the row: back.
            review.toggle(index);
            review.open_or_close(index);
        } else if let Some(index) = clicked {
            review.toggle(index);
        }
    }
}

/// A row of the rules' screens in the classic look, as the terminal
/// has it; an entry's index and response come back.
fn classic_line(
    ui: &mut egui::Ui,
    row: rmut_front::rules::Line,
    width: usize,
    size: f32,
) -> Option<(usize, egui::Response)> {
    use rmut_front::rules::Line as Row;
    let (text, style) = match row {
        Row::Text(text) => (text, Style::new()),
        Row::Heading(text) => (text, Style::new().bold()),
        Row::Item {
            index,
            selected,
            text,
        } => {
            let text = format!("{text:<width$}");
            return Some((index, text_row(ui, &text, selected, false, size)));
        }
    };
    let mut job = LayoutJob::default();
    job.append(
        if text.is_empty() { " " } else { &text },
        0.0,
        format(style, size),
    );
    ui.add(egui::Label::new(job).extend().selectable(false));
    None
}

/// The saved rules: what is wrong with their file, then a row a rule.
/// A click selects one, a double click edits it; the hints above do
/// the rest.
fn draw_rule_list(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, width: usize, size: f32) {
    use crate::look::icon;
    use rmut_front::rules::Line as Row;
    let Mode::RuleList { list } = &gui.mode else {
        return;
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    if look.modern {
        crate::lists::heading(
            ui,
            &look,
            size,
            icon::FILTER,
            "Saved rules",
            &list.summary(),
        );
    }
    let mut clicked = None;
    for row in list.lines().into_iter().skip(list.top).take(rows) {
        let hit = match (look.modern, row) {
            (false, row) => classic_line(ui, row, width, size),
            (true, Row::Text(text)) if text.is_empty() => {
                ui.add_space(crate::lists::row_height(size));
                None
            }
            (true, Row::Text(text)) => {
                text_line(ui, size, RichText::new(text).color(look.text));
                None
            }
            (true, Row::Heading(text)) => {
                text_line(ui, size, RichText::new(text).color(look.accent).strong());
                None
            }
            (true, Row::Item { index, .. }) => list
                .row(index)
                .map(|row| (index, rule_row(ui, &look, size, &row, index == list.sel))),
        };
        if let Some((index, response)) = hit
            && response.clicked()
        {
            clicked = Some((index, response.double_clicked()));
        }
    }
    if let Some((index, double)) = clicked {
        gui.click_rule(index, double);
    }
}

/// A saved rule in the modern look: a tick for on, its name, what it
/// does, and how many messages it matches.
fn rule_row(
    ui: &mut egui::Ui,
    look: &crate::look::Look,
    size: f32,
    row: &rmut_front::rule_list::Row,
    selected: bool,
) -> egui::Response {
    use crate::look::icon;
    // The icon has no name of its own: a rule that is off says so.
    let trailing = match row.on {
        true => row.count.clone(),
        false => format!("off \u{b7} {}", row.count),
    };
    crate::lists::item(
        ui,
        look,
        size,
        &crate::lists::Item {
            icon: Some(match row.on {
                true => (icon::CHECK_SQUARE, look.accent),
                false => (icon::SQUARE, look.weak),
            }),
            title: &row.title,
            strong: row.on,
            detail: &row.detail,
            trailing: &trailing,
            mark: match (row.wrong, row.elsewhere) {
                (true, _) => Some((icon::WARNING, look.error, "cannot run")),
                (false, true) => Some((icon::WARNING, look.flagged, "not in this mailbox")),
                (false, false) => None,
            },
            selected,
            ..Default::default()
        },
    )
}

/// One line of the triage digest, a list row tall, from the left.
fn text_line(ui: &mut egui::Ui, size: f32, text: RichText) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), crate::lists::row_height(size)),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_height(crate::lists::row_height(size));
            ui.add_space(16.0);
            ui.add(egui::Label::new(text.size(size)).truncate());
        },
    );
}

/// The file browser a prompt opens.
fn draw_files(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, size: f32) {
    use crate::look::icon;
    let Mode::Files { browser, .. } = &gui.mode else {
        return;
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    if look.modern {
        let note = match browser.tagged_count() {
            0 => browser.title(),
            n => format!("{}  ({n} tagged)", browser.title()),
        };
        crate::lists::heading(ui, &look, size, icon::FOLDER_OPEN, "Files", &note);
    }
    let top = crate::lists::first_shown(browser.sel, rows);
    let sel = browser.sel;
    let mut clicked = None;
    for (i, e) in browser.entries.iter().enumerate().skip(top).take(rows) {
        let response = match look.modern {
            true => {
                let (glyph, color) = match (e.name.as_str(), e.is_dir) {
                    ("..", _) => (icon::ARROW_UP, look.weak),
                    (_, true) => (icon::FOLDER, look.accent),
                    (_, false) => (icon::FILE, look.weak),
                };
                let size_text = match e.is_dir {
                    true => String::new(),
                    false => rmut_front::pager::humanize_size(e.size),
                };
                crate::lists::item(
                    ui,
                    &look,
                    size,
                    &crate::lists::Item {
                        icon: Some((glyph, color)),
                        title: &e.name,
                        strong: e.tagged,
                        trailing: &size_text,
                        mark: e.tagged.then_some((icon::TAG, look.tagged, "tagged")),
                        selected: i == sel,
                        tagged: e.tagged,
                        ..Default::default()
                    },
                )
            }
            false => text_row(
                ui,
                &format!("{:>3} {}", i + 1, e.row()),
                i == sel,
                e.tagged,
                size,
            ),
        };
        if response.clicked() {
            clicked = Some((i, response.double_clicked()));
        }
    }
    // A click selects, a double click enters or picks.
    if let Some((i, open)) = clicked {
        if let Mode::Files { browser, .. } = &mut gui.mode {
            browser.sel = i;
        }
        if open {
            gui.click("<enter>");
        }
    }
}

/// The folder browser: mailboxes with their counts.
fn draw_folders(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, size: f32) {
    use crate::look::icon;
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    let Mode::Folders(browser) = &gui.mode else {
        return;
    };
    let (dirs, sel) = (browser.dirs.clone(), browser.sel);
    let where_ = browser
        .root
        .as_deref()
        .map(rmut_front::files::tilde)
        .unwrap_or_default();
    let several = gui.session.config.accounts.len() > 1;
    if look.modern {
        crate::lists::heading(ui, &look, size, icon::FOLDER, "Mailboxes", &where_);
    }
    let mut open = None;
    for (i, (spec, count)) in dirs
        .iter()
        .enumerate()
        .skip(crate::lists::first_shown(sel, rows))
        .take(rows)
    {
        let shown = rmut_core::remote::display_spec(spec, several);
        let response = match look.modern {
            true => {
                let (glyph, color) = match spec.as_str() {
                    ".." => (icon::ARROW_UP, look.weak),
                    s if s.ends_with('/') => (icon::FOLDER, look.weak),
                    s => (crate::chrome::folder_icon(s), look.accent),
                };
                let new = match count {
                    0 => String::new(),
                    n => format!("{n} new"),
                };
                crate::lists::item(
                    ui,
                    &look,
                    size,
                    &crate::lists::Item {
                        icon: Some((glyph, color)),
                        title: shown,
                        strong: *count > 0,
                        trailing: &new,
                        selected: i == sel,
                        ..Default::default()
                    },
                )
            }
            false => text_row(
                ui,
                &format!("{shown:<40} {count:>5} new"),
                i == sel,
                false,
                size,
            ),
        };
        if response.clicked() {
            open = Some(i);
        }
    }
    if let Some(row) = open {
        gui.folder_clicked(row);
    }
}

fn status_label(spec: &str) -> &str {
    spec.rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(spec)
}

fn draw_index(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, width: usize, size: f32) {
    if gui.session.visible.is_empty() {
        let text = if gui.session.limit.is_some() {
            "No messages match the limit (l clears it)."
        } else {
            "No mail in mailbox."
        };
        ui.label(
            RichText::new(text)
                .monospace()
                .color(LOOK.with(|l| l.get().text)),
        );
        return;
    }
    let cfg = &gui.session.config.ui;
    // Key motion keeps mutt's recentering; the wheel moves the view
    // without dragging the cursor.
    if gui.keys_this_frame {
        gui.index_offset = recenter(
            gui.index_offset,
            gui.session.sel,
            rows,
            gui.session.visible.len(),
            Menu {
                scroll: cfg.menu_scroll(),
                context: cfg.menu_context,
                move_off: cfg.menu_move_off(),
            },
        );
    }
    gui.follow_tail(rows);
    let look = LOOK.with(|l| l.get());
    let structured = crate::rows::structured(gui, &look);
    // The wheel turns this list only with the pointer over its own
    // rows (the mini-index above a message is a slice, not a column).
    let row_h = match structured {
        true => crate::rows::row_height(size),
        false => {
            ui.ctx()
                .fonts_mut(|f| f.row_height(&FontId::monospace(size)))
                + 2.0
        }
    };
    let mut region = ui.available_rect_before_wrap().intersect(ui.clip_rect());
    region.set_height(region.height().min(rows as f32 * row_h));
    let max_offset = gui.session.visible.len().saturating_sub(rows);
    gui.index_offset = (gui.index_offset as i64 + wheel_rows(gui, ui, size, region))
        .clamp(0, max_offset as i64) as usize;
    let id_counts = rmut_front::index::id_counts(&gui.session, &gui.index_rules);
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut clicked: Option<(usize, bool)> = None;
    let mut ctx_fire: Option<(usize, Act)> = None;
    let mut ctx_copy: Option<usize> = None;
    for (vi, &mi) in gui
        .session
        .visible
        .iter()
        .enumerate()
        .skip(gui.index_offset)
        .take(rows)
        .collect::<Vec<_>>()
    {
        let (text, mut style) = rmut_front::index::row(
            &gui.session,
            &gui.theme,
            &gui.index_rules,
            &id_counts,
            vi,
            mi,
        );
        let response = if structured {
            // Only a `[[color_index]]` rule colors a structured row:
            // the theme's own slots (flagged, deleted, tagged) have
            // marks of their own there.
            let (_, plain) =
                rmut_front::index::row(&gui.session, &gui.theme, &[], &id_counts, vi, mi);
            let tint = (style.fg != plain.fg)
                .then_some(style.fg)
                .flatten()
                .map(|c| color32(c, look.text));
            crate::rows::draw_row(ui, gui, &look, vi, mi, vi == gui.session.sel, tint, size)
        } else {
            if vi == gui.session.sel {
                style = style.reversed();
            }
            let mut fmt = format(style, size);
            // A faint zebra under the unselected rows, so the list reads
            // as rows even where the columns run together: the canvas
            // itself, nudged a few percent toward the other pole, so it
            // shades whatever ground the config picked.
            if vi % 2 == 1 && fmt.background == Color32::TRANSPARENT {
                let bg = LOOK.with(|l| l.get().canvas);
                let bright = luma(bg) > LIGHT_CANVAS;
                let pole = if bright {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                };
                fmt.background = pole.lerp_to_gamma(bg, 0.94);
            }
            let mut job = LayoutJob::default();
            job.append(&format!("{text:<width$}"), 0.0, fmt);
            ui.add(
                egui::Label::new(job)
                    .extend()
                    .selectable(false)
                    .sense(egui::Sense::click()),
            )
        };
        hover(ui, &response);
        if response.clicked() || response.secondary_clicked() {
            clicked = Some((vi, response.double_clicked()));
        }
        // Under an open prompt every item is off, saying why, as the
        // menu bar's are (R144): the click would be refused.
        let off = gui.prompt.as_ref().map(|_| crate::app::PROMPT_FIRST);
        let items: Vec<_> = row_items(&gui.session, vi)
            .into_iter()
            .map(|(label, act, state)| {
                let state = ItemState {
                    off: off.or(state.off),
                    ..state
                };
                (label, act, state, gui.act_keys(act).unwrap_or_default())
            })
            .collect();
        response.context_menu(|ui| {
            for (label, act, state, keys) in &items {
                if menu_item_in(ui, label, keys, *state) {
                    ctx_fire = Some((vi, *act));
                }
            }
            // copy-body has no index key to fire (y is the mailbox
            // list there), so this item runs it directly.
            let copy = ItemState {
                off,
                ..ItemState::ON
            };
            if menu_item_in(ui, "Copy body", "", copy) {
                ctx_copy = Some(vi);
            }
        });
    }
    if let Some((vi, open)) = clicked {
        let mods = ui.input(|i| i.modifiers);
        match &gui.mode {
            Mode::Pager(p) => {
                // The mini-index above a message is a list of
                // messages: clicking one shows it, the way j/k move
                // the pager. The row already showing stays put (no
                // scroll reset), and under a part view the slice is
                // only context - clicks keep out.
                if p.back.is_none() && vi != gui.session.sel {
                    gui.click_row(vi);
                    gui.open_selected();
                }
            }
            // Ctrl+click: toggle the tag there, the keyboard's t
            // (it advances afterwards, as t does).
            _ if mods.ctrl => {
                gui.click_row(vi);
                gui.act(Act::run(F::Tag));
            }
            // Shift+click: tag the run from the cursor to the
            // click, one undo step; the cursor lands on the click.
            _ if mods.shift => {
                let from = gui.session.sel;
                gui.session.tag_span(from, vi);
                gui.click_row(vi);
            }
            _ => {
                gui.click_row(vi);
                if open {
                    gui.act(Act::run(F::View));
                }
            }
        }
    }
    if let Some((vi, act)) = ctx_fire {
        gui.click_row(vi);
        gui.act(act);
    }
    if let Some(vi) = ctx_copy {
        gui.click_row(vi);
        // As copy-body from the index: a body not cached yet is
        // fetched first, without stopping the window.
        gui.run_index_action(rmut_session::Function::CopyBody, false);
    }
}

/// How a menu item stands: greyed out when it cannot apply, the
/// reason on hover; one of a set of choices (the sorts) says whether
/// it is the one in force, which is a toggle to assistive tech too.
#[derive(Clone, Copy, Default)]
struct ItemState {
    off: Option<&'static str>,
    ticked: Option<bool>,
}

impl ItemState {
    const ON: ItemState = ItemState {
        off: None,
        ticked: None,
    };

    fn unless(cannot: bool, why: &'static str) -> ItemState {
        ItemState {
            off: cannot.then_some(why),
            ticked: None,
        }
    }

    fn ticked(ticked: bool) -> ItemState {
        ItemState {
            off: None,
            ticked: Some(ticked),
        }
    }
}

/// What the thread functions say outside thread sort, where every
/// one of them refuses.
const NEEDS_THREADS: &str = "needs thread sort (Sort → Threads)";

/// The marks of the message at visible row `pos`: (tagged, flagged,
/// deleted), all clear past the end.
fn marks(session: &rmut_session::Session, pos: usize) -> (bool, bool, bool) {
    session
        .visible
        .get(pos)
        .map(|&mi| {
            let env = &session.msgs[mi].env;
            (env.tagged, env.file.flags.flagged, env.file.flags.deleted)
        })
        .unwrap_or_default()
}

/// The message's own operations, for row `pos`: t and F toggle, so
/// their items say which way they go, and of Delete and Undelete only
/// the one that would change something is on.
fn message_items(
    session: &rmut_session::Session,
    pos: usize,
) -> Vec<(&'static str, Act, ItemState)> {
    let (tagged, flagged, deleted) = marks(session, pos);
    vec![
        (
            if tagged { "Untag" } else { "Tag" },
            Act::run(F::Tag),
            ItemState::ON,
        ),
        (
            if flagged { "Unflag" } else { "Flag" },
            Act::run(F::Flag),
            ItemState::ON,
        ),
        (
            "Delete",
            Act::run(F::Delete),
            ItemState::unless(deleted, "already deleted"),
        ),
        (
            "Undelete",
            Act::run(F::Undelete),
            ItemState::unless(!deleted, "not deleted"),
        ),
    ]
}

/// The row's operations, each item running the function it names.
fn row_items(session: &rmut_session::Session, pos: usize) -> Vec<(&'static str, Act, ItemState)> {
    let threaded = session.sort == SortKey::Threads;
    let mut items = vec![
        ("Open", Act::run(F::View), ItemState::ON),
        ("Reply", Act::run(F::Reply), ItemState::ON),
        ("Reply to all", Act::run(F::GroupReply), ItemState::ON),
        ("Forward", Act::run(F::Forward), ItemState::ON),
    ];
    items.extend(message_items(session, pos));
    items.push(("Save…", Act::run(F::Save), ItemState::ON));
    items.push((
        "Create rule from message…",
        Act::run(F::CreateRule),
        ItemState::ON,
    ));
    items.push((
        fold_label(session.thread_folded(pos)),
        Act::run(F::FoldThread),
        ItemState::unless(!threaded, NEEDS_THREADS),
    ));
    items
}

/// collapse-thread toggles, so its item says which way it will go
/// (the row's own thread in the context menu, the selection's in the
/// Thread menu).
fn fold_label(folded: bool) -> &'static str {
    if folded {
        "Expand thread"
    } else {
        "Collapse thread"
    }
}

/// Wheel motion as whole rows, the remainder kept for next frame.
/// Only the region under the pointer scrolls, so with the mini-index
/// above the message the wheel moves the part it is over, not both.
fn wheel_rows(gui: &mut Gui, ui: &egui::Ui, size: f32, region: egui::Rect) -> i64 {
    // The pointer is global and the region is in the layer's own
    // coordinates, which differ once a host draws rmut through a
    // transform (a zoomed or panned canvas); in a window of rmut's own
    // there is no transform and this is the identity.
    let to_local = ui.ctx().layer_transform_from_global(ui.layer_id());
    let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) else {
        return 0;
    };
    let over = region.contains(to_local.map_or(pointer, |t| t * pointer));
    // Only where nothing stands over the region: a dialog's backdrop
    // (Preferences, About) or the palette is the topmost layer there,
    // and the wheel is its.
    let on_top = ui.ctx().layer_id_at(pointer) == Some(ui.layer_id());
    if !over || !on_top {
        return 0;
    }
    let row_h = ui
        .ctx()
        .fonts_mut(|f| f.row_height(&FontId::monospace(size)))
        + 2.0;
    let delta = ui.input(|i| i.smooth_scroll_delta.y);
    gui.scroll_px += delta;
    let rows = (gui.scroll_px / row_h) as i64;
    gui.scroll_px -= rows as f32 * row_h;
    // Scrolling up (positive delta) moves the view up the list.
    -rows
}

/// Keys as a macro writes them (`;d`, `<alt+v>`), as a menu shows
/// them: `;d`, `Alt+v`, and a key with a name apart from its
/// neighbours (`; Alt+d`).
fn shortcut(keys: &str) -> String {
    let Some(events) = rmut_front::parse_sequence(keys) else {
        return keys.to_string();
    };
    let named: Vec<String> = events
        .iter()
        .map(|e| {
            rmut_front::KeyPattern {
                code: e.code,
                mods: e.modifiers,
            }
            .display()
        })
        .collect();
    match named.iter().all(|n| n.chars().count() == 1) {
        true => named.concat(),
        false => named.join(" "),
    }
}

/// A button labelled with the key it queues, so the pointer and the
/// keyboard can never disagree.
fn menu_item(ui: &mut egui::Ui, label: &str, keys: &str) -> bool {
    menu_item_in(ui, label, keys, ItemState::ON)
}

/// [`menu_item`] in a given state: a greyed-out item tells why on
/// hover and cannot be clicked; a ticked one is drawn selected.
fn menu_item_in(ui: &mut egui::Ui, label: &str, keys: &str, state: ItemState) -> bool {
    menu_item_hint(ui, label, keys, state, None)
}

/// [`menu_item_in`] with a line on hover saying what the item does.
fn menu_item_hint(
    ui: &mut egui::Ui,
    label: &str,
    keys: &str,
    state: ItemState,
    hint: Option<&str>,
) -> bool {
    let shortcut = shortcut(keys);
    let mut button = egui::Button::new(label);
    if !shortcut.is_empty() {
        button = button.shortcut_text(shortcut);
    }
    if let Some(ticked) = state.ticked {
        button = button.selected(ticked);
    }
    let response = ui.add_enabled(state.off.is_none(), button);
    match (state.off, hint) {
        (Some(why), _) => response.on_disabled_hover_text(why).clicked(),
        (None, Some(hint)) => response.on_hover_text(hint).clicked(),
        (None, None) => response.clicked(),
    }
}

/// The menu bar: every item fires by queueing its bound keys, so the
/// menus are the keymap made clickable, never a second list of what
/// rmut can do.
fn menu_bar(gui: &mut Gui, ui: &mut egui::Ui) {
    let mut fire: Option<Act> = None;
    let mut fire_keys: Option<&'static str> = None;
    let mut about = false;
    let mut prefs = false;
    let mut choose = false;
    let mut learn = false;
    let mut run_rules = false;
    let mut guide = false;
    let mut edit: Option<crate::input::Input> = None;
    let (can_cut, can_copy, can_paste) = gui.edit_targets();
    let undo_what = gui.session.undo_what();
    let search_hint = match gui.mode {
        Mode::Pager(_) => "find words in this message's text",
        _ => "find the next message matching a pattern, such as a word or ~f jane",
    };
    let composing = matches!(gui.mode, Mode::Compose { .. });
    let quick = gui.quick_shown();
    let view: &Gui = gui;
    let session = &view.session;
    let thread_fold = fold_label(session.thread_folded(session.sel));
    let all_fold = if session.any_folded() {
        "Expand all threads"
    } else {
        "Collapse all threads"
    };
    let message = message_items(session, session.sel);
    let triage = ItemState::unless(
        session.config.mail.triage_command.is_none(),
        "set triage_command in [mail] first",
    );
    let threads = ItemState::unless(session.sort != SortKey::Threads, NEEDS_THREADS);
    // R135: learn-addresses has no key to fire; the item runs it.
    let learn_state = ItemState {
        off: match () {
            _ if session.config.address_history_path().is_none() => {
                Some("address_history is off in [mail]")
            }
            _ if session.learning() => Some("learning already"),
            _ if view.prompt.is_some() => Some(crate::app::PROMPT_FIRST),
            _ => None,
        },
        ticked: None,
    };
    // run-rules has no key of its own either: the item runs it, and
    // shows the key should one be bound.
    let rules_keys = view.act_keys(Act::run(F::RunRules)).unwrap_or_default();
    let rules_state = ItemState {
        off: match () {
            _ if session.writable().is_err() => Some("the mailbox is open read-only"),
            _ if !session.rules_path().is_some_and(|path| path.is_file()) => {
                Some("no rules yet: Message > Create rule from message… makes one")
            }
            _ if view.prompt.is_some() => Some(crate::app::PROMPT_FIRST),
            _ => None,
        },
        ticked: None,
    };
    // The list of them is there with no rules yet, and read-only.
    let rule_list_state = ItemState::unless(
        matches!(gui.mode, Mode::Edit { .. } | Mode::NvimEdit),
        crate::app::FINISH_EDITING,
    );
    let sorted = |key: SortKey, rev: bool| {
        ItemState::ticked(
            session.sort == key && (key == SortKey::Threads || session.sort_rev == rev),
        )
    };
    // Under an open prompt an item's keys would be typed into it:
    // every key item is off, saying why (the window's chrome is not).
    let prompt_open = view.prompt.is_some();
    let under_prompt = |state: ItemState| match prompt_open {
        true => ItemState {
            off: Some(crate::app::PROMPT_FIRST),
            ..state
        },
        false => state,
    };
    // An item shows the keys bound to its function now, and runs
    // the function, never a key it was written with.
    let item_in =
        |target: &mut Option<Act>, ui: &mut egui::Ui, label, act: Act, state: ItemState| {
            let keys = view.act_keys(act).unwrap_or_default();
            if menu_item_in(ui, label, &keys, under_prompt(state)) {
                *target = Some(act);
            }
        };
    let item = |target: &mut Option<Act>, ui: &mut egui::Ui, label, act: Act| {
        item_in(target, ui, label, act, ItemState::ON);
    };
    // The window's own keys and the compose menu's, which no `bind`
    // moves.
    let item_keys =
        |target: &mut Option<&'static str>, ui: &mut egui::Ui, label, keys: &'static str| {
            if menu_item_in(ui, label, keys, under_prompt(ItemState::ON)) {
                *target = Some(keys);
            }
        };
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("Mailbox", |ui| {
            item(&mut fire, ui, "Open…", Act::run(F::ChangeMailbox));
            item(&mut fire, ui, "Browse folders", Act::run(F::Folders));
            item(&mut fire, ui, "Limit…", Act::run(F::Limit));
            if quick {
                item_keys(&mut fire_keys, ui, "Quick filter", "<ctrl+K>");
            }
            item(&mut fire, ui, "Mark all read", Act::run(F::MarkAllRead));
            item_in(&mut fire, ui, "Triage…", Act::run(F::Triage), triage);
            if menu_item_in(ui, "Run rules…", &rules_keys, rules_state) {
                run_rules = true;
            }
            item_in(&mut fire, ui, "Rules…", Act::run(F::Rules), rule_list_state);
            if menu_item_in(ui, "Learn addresses from sent mail", "", learn_state) {
                learn = true;
            }
            ui.separator();
            // Window chrome, like About: no key to queue.
            if ui.button("Preferences…").clicked() {
                prefs = true;
            }
            ui.separator();
            item(&mut fire, ui, "Quit", Act::run(F::Quit));
        });
        // R144: for finding things only; every item has its key. Cut,
        // Copy and Paste are window chrome working on the line with
        // the keyboard, so they stay on under a prompt.
        ui.menu_button("Edit", |ui| {
            // Undo names what it takes back (R148): mutt's undo is
            // of the marks on messages, not of typing.
            let undo_keys = view.act_keys(Act::run(F::Undo)).unwrap_or_default();
            let (undo_label, undo_state) = match &undo_what {
                Some(what) => (format!("Undo {what}"), ItemState::ON),
                None => (
                    "Undo".to_string(),
                    ItemState::unless(
                        true,
                        "nothing to undo: undo takes back a delete, flag, tag, read mark or save",
                    ),
                ),
            };
            if menu_item_hint(
                ui,
                &undo_label,
                &undo_keys,
                under_prompt(undo_state),
                Some("take back the last change to the messages"),
            ) {
                fire = Some(Act::run(F::Undo));
            }
            ui.separator();
            let no_line = "nothing to edit: open a prompt or the quick filter first";
            for (label, keys, on, input) in [
                ("Cut", "<ctrl+x>", can_cut, crate::input::Input::Cut),
                ("Copy", "<ctrl+c>", can_copy, crate::input::Input::Copy),
                (
                    "Paste",
                    "<ctrl+v>",
                    can_paste,
                    crate::input::Input::Paste(String::new()),
                ),
            ] {
                let why = match (label, &gui.mode) {
                    ("Copy", Mode::Pager(_)) => "nothing selected: drag over the text first",
                    _ => no_line,
                };
                if menu_item_in(ui, label, keys, ItemState::unless(!on, why)) {
                    edit = Some(input);
                }
            }
            ui.separator();
            let search_keys = view.act_keys(Act::run(F::Search)).unwrap_or_default();
            if menu_item_hint(
                ui,
                "Search…",
                &search_keys,
                under_prompt(ItemState::ON),
                Some(search_hint),
            ) {
                fire = Some(Act::run(F::Search));
            }
        });
        ui.menu_button("Message", |ui| {
            item(&mut fire, ui, "Open", Act::run(F::View));
            item(&mut fire, ui, "Reply", Act::run(F::Reply));
            item(&mut fire, ui, "Reply to all", Act::run(F::GroupReply));
            item(&mut fire, ui, "Forward", Act::run(F::Forward));
            ui.separator();
            for &(label, act, state) in &message {
                item_in(&mut fire, ui, label, act, state);
            }
            item(&mut fire, ui, "Save…", Act::run(F::Save));
            ui.separator();
            item_in(
                &mut fire,
                ui,
                "Create rule from message…",
                Act::run(F::CreateRule),
                ItemState::unless(session.visible.is_empty(), "no message selected"),
            );
        });
        // The `;` sweeps: every item is tag-prefix plus the key, so
        // the menu can never do what the keyboard cannot.
        ui.menu_button("Tagged", |ui| {
            item(&mut fire, ui, "Delete", Act::tagged(F::Delete));
            item(&mut fire, ui, "Undelete", Act::tagged(F::Undelete));
            item(&mut fire, ui, "Flag", Act::tagged(F::Flag));
            item(&mut fire, ui, "Save…", Act::tagged(F::Save));
            item(&mut fire, ui, "Untag", Act::tagged(F::Tag));
            ui.separator();
            item(&mut fire, ui, "Tag matching…", Act::run(F::TagPattern));
            item(&mut fire, ui, "Untag matching…", Act::run(F::UntagPattern));
        });
        ui.menu_button("Thread", |ui| {
            item_in(&mut fire, ui, thread_fold, Act::run(F::FoldThread), threads);
            item_in(&mut fire, ui, all_fold, Act::run(F::FoldAll), threads);
            item_in(&mut fire, ui, "Next", Act::run(F::NextThread), threads);
            item_in(&mut fire, ui, "Previous", Act::run(F::PrevThread), threads);
            item_in(
                &mut fire,
                ui,
                "Parent message",
                Act::run(F::ParentMessage),
                threads,
            );
        });
        ui.menu_button("Sort", |ui| {
            // The sort in force is ticked.
            item_in(
                &mut fire,
                ui,
                "Date",
                Act::then(F::Sort, "d"),
                sorted(SortKey::Date, false),
            );
            item_in(
                &mut fire,
                ui,
                "From",
                Act::then(F::Sort, "f"),
                sorted(SortKey::From, false),
            );
            item_in(
                &mut fire,
                ui,
                "Subject",
                Act::then(F::Sort, "s"),
                sorted(SortKey::Subject, false),
            );
            item_in(
                &mut fire,
                ui,
                "Size",
                Act::then(F::Sort, "z"),
                sorted(SortKey::Size, false),
            );
            item_in(
                &mut fire,
                ui,
                "Threads",
                Act::then(F::Sort, "t"),
                sorted(SortKey::Threads, false),
            );
            item_in(
                &mut fire,
                ui,
                "Label",
                Act::then(F::Sort, "y"),
                sorted(SortKey::Label, false),
            );
            ui.separator();
            item_in(
                &mut fire,
                ui,
                "Reverse date",
                Act::then(F::Sort, "D"),
                sorted(SortKey::Date, true),
            );
        });
        // The compose menu's own, while it is on screen.
        if composing {
            ui.menu_button("Draft", |ui| {
                item_keys(&mut fire_keys, ui, "Attach file…", "a");
                // Window chrome: the desktop's dialog, no key.
                if ui.button("Choose files to attach…").clicked() {
                    choose = true;
                }
                ui.separator();
                item_keys(&mut fire_keys, ui, "Send", "y");
                item_keys(&mut fire_keys, ui, "Postpone", "P");
            });
        }
        ui.menu_button("Help", |ui| {
            // Window chrome: opens over anything, a prompt kept.
            if menu_item(ui, "Rmut Help", "F1") {
                guide = true;
            }
            item(&mut fire, ui, "Keys", Act::run(F::Help));
            item_keys(&mut fire_keys, ui, "Command palette", "<ctrl+P>");
            item(&mut fire, ui, "Version", Act::run(F::ShowVersion));
            ui.separator();
            // Window chrome, not a mail function: no key to queue.
            if ui.button("About rmut-egui").clicked() {
                about = true;
            }
        });
    });
    if let Some(act) = fire {
        gui.act(act);
    }
    if let Some(keys) = fire_keys {
        gui.click(keys);
    }
    if learn {
        gui.run_index_action(rmut_session::Function::LearnAddresses, false);
    }
    if run_rules {
        gui.run_index_action(rmut_session::Function::RunRules, false);
    }
    if let Some(input) = edit {
        gui.edit_item(input);
    }
    if guide {
        gui.open_guide("start-welcome");
    }
    if about {
        gui.about = true;
    }
    if choose {
        gui.choose_files();
    }
    if prefs {
        gui.prefs = Some(crate::app::Prefs::from_config(&gui.session.config));
    }
}

/// A translucent wash over a hovered row: the pointer's own
/// highlight, under the selection's full-strength reverse. The
/// cursor stays the arrow - these are rows to click, not text to
/// select, and the text I-beam would promise the wrong thing.
fn hover(ui: &egui::Ui, response: &egui::Response) {
    if response.hovered() {
        ui.painter()
            .rect_filled(response.rect, 0.0, Color32::from_white_alpha(10));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
    }
}

fn draw_pager(gui: &mut Gui, ui: &mut egui::Ui, rows: usize, width: usize, size: f32) {
    // Clipped to what is actually on screen: an over-wide row (a
    // long subject in the mini-index above) expands the region's
    // max_rect past the window, and a bar hung on that edge would
    // paint into the void.
    let area = ui.available_rect_before_wrap().intersect(ui.clip_rect());
    let wheel = wheel_rows(gui, ui, size, area);
    let total = gui.pager_line_total(width);
    if let Mode::Pager(pager) = &mut gui.mode {
        // Inline images take room the row arithmetic cannot see, so
        // the wheel may then run until the last text row tops out.
        let max = if gui.pager_drew_images {
            total.saturating_sub(1)
        } else {
            total.saturating_sub(rows)
        };
        pager.scroll = (pager.scroll as i64 + wheel).clamp(0, max as i64) as usize;
    }
    let Mode::Pager(pager) = &gui.mode else {
        return;
    };
    let wrap = status::pager_wrap(&gui.session.config, width);
    let all = pager.rows.rows(
        &pager.view,
        wrap,
        pager.full_headers,
        &PagerStyle::of(&gui.session.config, &gui.session.quote_re),
        pager.hide_quoted,
    );
    let (scroll, is_part) = (pager.scroll, pager.back.is_some());
    let full_headers = pager.full_headers;
    let (selected, menu) = (pager.page_selected == Some(scroll), pager.menu);
    if let Mode::Pager(pager) = &mut gui.mode {
        pager.picked.begin(ui, area, (scroll, wrap, all.len()));
    }
    // The k-th image Type marker pairs with the k-th image/* leaf;
    // only the message pager carries markers (a part pager's body is
    // the part itself), and only visible rows decode.
    let mut images: std::collections::HashMap<usize, (String, std::sync::Arc<[u8]>)> =
        std::collections::HashMap::new();
    if !is_part && gui.session.config.gui.inline_images.unwrap_or(true) {
        let mut k = 0;
        for (i, row) in all.iter().enumerate() {
            if matches!(row.kind, RowKind::Marker) && row.text.starts_with("[-- Type: image/") {
                if i >= scroll
                    && i < scroll + rows
                    && let Some(image) = gui.pager_image(k)
                {
                    images.insert(i, image);
                }
                k += 1;
            }
        }
    }
    gui.pager_drew_images = !images.is_empty();
    let header_style = Style::new().fg(gui.theme.header).bold();
    let proportional = gui.session.config.gui.proportional.unwrap_or(false);
    let row_h = ui
        .ctx()
        .fonts_mut(|f| f.row_height(&FontId::monospace(size)))
        + 2.0;
    ui.spacing_mut().item_spacing.y = 0.0;
    let look = LOOK.with(|l| l.get());
    // The modern look's column: the text centered in the window, as
    // wide as the wrap.
    let char_w = ui
        .ctx()
        .fonts_mut(|f| f.glyph_width(&FontId::monospace(size), ' '));
    let column = wrap as f32 * char_w;
    let margin = match look.modern {
        true => ((area.width() - column) / 2.0).max(look.space[3]),
        false => 0.0,
    };
    let mut column_ui = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(
        egui::pos2(area.left() + margin, area.top()),
        egui::pos2(
            (area.left() + margin + column + 2.0 * look.space[3]).min(area.right()),
            area.bottom(),
        ),
    )));
    let ui_outer = ui;
    let ui = &mut column_ui;
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut job = LayoutJob::default();
    let modern = look.modern;
    // A group drawn on its own (the modern look draws several) ends
    // without its last newline, which would read as a blank row.
    let flush = move |ui: &mut egui::Ui, job: &mut LayoutJob| {
        if modern {
            trim_newline(job);
        }
        if !job.text.is_empty() {
            ui.add(egui::Label::new(std::mem::take(job)).extend());
        }
    };
    // The modern look sets the header block on a card, and a quoted
    // run beside a bar of its depth's color: each is a label of its
    // own, so its rows can be framed.
    let header_card = look.modern && !full_headers;
    let mut in_headers = false;
    let mut header_job = LayoutJob::default();
    let mut quote_run: Option<usize> = None;
    let close_quote = |ui: &mut egui::Ui, job: &mut LayoutJob, depth: usize| {
        trim_newline(job);
        if job.text.is_empty() {
            return;
        }
        let response = ui.add(egui::Label::new(std::mem::take(job)).extend());
        let r = response.rect;
        for d in 0..depth.min(4) {
            let x = r.left() - look.space[2] + d as f32 * 0.0 - (depth.min(4) - 1 - d) as f32 * 6.0;
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(x, r.top() + 1.0),
                    egui::pos2(x + 3.0, r.bottom() - 1.0),
                ),
                egui::CornerRadius::same(2),
                look.quotes[d % 4].gamma_multiply(0.8),
            );
        }
    };
    for (i, row) in all.iter().enumerate().skip(scroll).take(rows) {
        if look.modern {
            // A quoted run ends where its depth changes.
            let depth = match row.kind {
                RowKind::Quoted(d) => Some(d),
                _ => None,
            };
            if quote_run.is_some() && quote_run != depth {
                close_quote(ui, &mut job, quote_run.unwrap_or(1));
                quote_run = None;
            }
            if depth.is_some() && quote_run.is_none() {
                flush(ui, &mut job);
                quote_run = depth;
            }
        }
        if header_card {
            let header = matches!(row.kind, RowKind::Header);
            if header && !in_headers {
                flush(ui, &mut job);
                in_headers = true;
            }
            if !header && in_headers {
                in_headers = false;
                draw_header_card(ui, &look, std::mem::take(&mut header_job));
            }
            if header {
                match row.text.split_once(": ") {
                    Some((name, value)) if !row.text.starts_with(' ') => {
                        let weak = Style::new().fg(Color::DarkGray);
                        let value_style = match name {
                            "Subject" | "From" => Style::new().bold(),
                            _ => Style::new(),
                        };
                        header_job.append(
                            &format!("{name:>8}  "),
                            0.0,
                            format_in(weak, size, true),
                        );
                        header_job.append(
                            &marked(value, None),
                            0.0,
                            format_in(value_style, size, false),
                        );
                        header_job.append("\n", 0.0, format(Style::new(), size));
                    }
                    _ => {
                        let text = format!("{:>8}  {}", "", row.text.trim_start());
                        let wrap = row.wrap.map(|w| rmut_front::pager::Wrap { skip: 10, ..w });
                        header_job.append(
                            &marked(&text, wrap),
                            0.0,
                            format_in(Style::new(), size, false),
                        );
                        header_job.append("\n", 0.0, format(Style::new(), size));
                    }
                }
                continue;
            }
        }
        // The face: prose may go proportional; indented lines read
        // as preformatted and keep the grid.
        let mono = !proportional || row.text.starts_with([' ', '\t']);
        match row.kind {
            // A wrapped header's continuation row is all value.
            RowKind::Header if row.text.starts_with(' ') => {
                mono_line(&mut job, &marked(&row.text, row.wrap), Style::new(), size)
            }
            RowKind::Header => match row.text.split_once(": ") {
                Some((name, value)) => {
                    job.append(&format!("{name}: "), 0.0, format(header_style, size));
                    job.append(&marked(value, None), 0.0, format(Style::new(), size));
                    job.append("\n", 0.0, format(Style::new(), size));
                }
                None => mono_line(&mut job, &marked(&row.text, None), header_style, size),
            },
            // A marker's continuation the chip above already holds.
            RowKind::Marker if look.modern && row.wrap.is_some() && i > scroll => {}
            RowKind::Marker if look.modern => {
                // The part's announcement as a chip: a paperclip and
                // what mutt's marker says, its brackets off. A marker
                // the pane wrapped is one chip, its rows joined back
                // and the text wrapping inside it.
                flush(ui, &mut job);
                let joined = join_wrapped(&all[i..(scroll + rows).min(all.len())]);
                let said = joined
                    .trim()
                    .trim_start_matches("[--")
                    .trim_end_matches("--]")
                    .trim();
                egui::Frame::new()
                    .fill(look.sunken)
                    .stroke(egui::Stroke::new(1.0, look.border))
                    .corner_radius(egui::CornerRadius::same(look.radius as u8))
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if look.faces {
                                ui.label(
                                    RichText::new(crate::look::icon::PAPERCLIP)
                                        .font(FontId::new(
                                            size,
                                            egui::FontFamily::Name(crate::look::ICONS.into()),
                                        ))
                                        .color(look.accent),
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(said).size(size * 0.9).color(look.weak),
                                )
                                .wrap(),
                            );
                        });
                    });
                if let Some((uri, bytes)) = images.get(&i) {
                    let cap = egui::Vec2::new(area.width(), (rows as f32 * row_h) * 0.5);
                    ui.add(
                        egui::Image::from_bytes(
                            uri.clone(),
                            egui::load::Bytes::Shared(bytes.clone()),
                        )
                        .max_size(cap)
                        .shrink_to_fit()
                        .corner_radius(egui::CornerRadius::same((look.radius * 1.5) as u8)),
                    );
                }
            }
            RowKind::Marker => {
                mono_line(&mut job, &marked(&row.text, row.wrap), header_style, size);
                // The image itself, under its announcement, capped
                // at half the pager so text stays in reach.
                if let Some((uri, bytes)) = images.get(&i) {
                    flush(ui, &mut job);
                    let cap = egui::Vec2::new(area.width(), (rows as f32 * row_h) * 0.5);
                    ui.add(
                        egui::Image::from_bytes(
                            uri.clone(),
                            egui::load::Bytes::Shared(bytes.clone()),
                        )
                        .max_size(cap)
                        .shrink_to_fit(),
                    );
                }
            }
            RowKind::Quoted(depth) => {
                let style = match (look.modern, gui.theme.quoted.len()) {
                    (true, _) => {
                        let c = look.quotes[(depth - 1) % 4];
                        Style::new().fg(Color::Rgb(c.r(), c.g(), c.b()))
                    }
                    (false, 0) => Style::new(),
                    (false, n) => Style::new().fg(gui.theme.quoted[(depth - 1) % n]),
                };
                body_row(
                    gui,
                    ui,
                    &mut job,
                    flush,
                    row,
                    style,
                    TextLook { size, mono },
                );
            }
            RowKind::Text => body_row(
                gui,
                ui,
                &mut job,
                flush,
                row,
                Style::new(),
                TextLook { size, mono },
            ),
        }
    }
    if in_headers {
        draw_header_card(ui, &look, std::mem::take(&mut header_job));
    }
    match quote_run {
        Some(depth) => close_quote(ui, &mut job, depth),
        None => flush(ui, &mut job),
    }
    let text_bottom = ui.min_rect().bottom().min(area.bottom());
    let ui = ui_outer;
    let page = &all[scroll.min(all.len())..(scroll + rows).min(all.len())];
    let geom = PageGeom {
        area,
        text_bottom,
        rows: page,
        scroll,
    };
    pager_selection(gui, ui, geom, selected, menu);
    // The scrollbar, an overlay on the right edge: the thumb is the
    // visible share of the message, a click or drag puts the view
    // there. Keyboard paging stays mutt's; this is the pointer's way.
    if total > rows {
        let bar = egui::Rect::from_min_max(egui::pos2(area.right() - 8.0, area.top()), {
            egui::pos2(area.right(), area.bottom())
        });
        let response = ui.interact(
            bar,
            ui.scope_id().with("pager-scrollbar"),
            egui::Sense::click_and_drag(),
        );
        let max = if gui.pager_drew_images {
            total.saturating_sub(1)
        } else {
            total.saturating_sub(rows)
        };
        if (response.clicked() || response.dragged())
            && let Some(pos) = response.interact_pointer_pos()
        {
            // The thumb centers on the pointer, the usual feel.
            let frac = ((pos.y - area.top()) / area.height()).clamp(0.0, 1.0);
            let target = (frac * total as f32 - rows as f32 / 2.0).round().max(0.0) as usize;
            if let Mode::Pager(pager) = &mut gui.mode {
                pager.scroll = target.min(max);
            }
        }
        let scroll = match &gui.mode {
            Mode::Pager(p) => p.scroll,
            _ => 0,
        };
        let canvas_fg = LOOK.with(|l| l.get().text);
        let painter = ui.painter();
        painter.rect_filled(bar, 2.0, canvas_fg.gamma_multiply(0.08));
        let top = bar.top() + bar.height() * (scroll as f32 / total as f32);
        let len = (bar.height() * (rows as f32 / total as f32)).max(16.0);
        let thumb = egui::Rect::from_min_max(
            egui::pos2(bar.left() + 2.0, top),
            egui::pos2(bar.right() - 2.0, (top + len).min(bar.bottom())),
        );
        let strength = if response.hovered() || response.dragged() {
            0.55
        } else {
            0.35
        };
        painter.rect_filled(thumb, 2.0, canvas_fg.gamma_multiply(strength));
    }
}

/// A layout's last newline taken off, its sections kept in range.
/// The text of `rows[0]` with the continuation rows after it joined
/// back on: each without the decoration its wrap put in front ($markers'
/// `+`), and with the space the break swallowed.
fn join_wrapped(rows: &[rmut_front::pager::Row]) -> String {
    let Some((first, rest)) = rows.split_first() else {
        return String::new();
    };
    // A page can start on a continuation: its decoration goes too.
    let mut text: String = first
        .text
        .chars()
        .skip(first.wrap.map_or(0, |w| w.skip))
        .collect();
    for row in rest {
        let (Some(wrap), RowKind::Marker) = (row.wrap, &row.kind) else {
            break;
        };
        if wrap.space {
            text.push(' ');
        }
        text.extend(row.text.chars().skip(wrap.skip));
    }
    text
}

fn trim_newline(job: &mut LayoutJob) {
    if job.text.ends_with('\n') {
        job.text.pop();
        let len = egui::text::ByteIndex(job.text.len());
        for section in &mut job.sections {
            section.byte_range.end = section.byte_range.end.min(len);
            section.byte_range.start = section.byte_range.start.min(len);
        }
    }
}

/// The header block on a card of the raised surface.
fn draw_header_card(ui: &mut egui::Ui, look: &crate::look::Look, mut job: LayoutJob) {
    trim_newline(&mut job);
    if job.text.is_empty() {
        return;
    }
    egui::Frame::new()
        .fill(look.raised)
        .stroke(egui::Stroke::new(1.0, look.border))
        .corner_radius(egui::CornerRadius::same((look.radius * 1.5) as u8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(job));
        });
    ui.add_space(look.space[2]);
}

/// The modern look's reading column, in characters.
const READING_COLUMNS: usize = 84;

/// The page on screen, for what is done to it as a whole: where it
/// is drawn (`area`, the text ending at `text_bottom`), its rows, and
/// the scroll they start at.
struct PageGeom<'a> {
    area: egui::Rect,
    text_bottom: f32,
    rows: &'a [rmut_front::pager::Row],
    scroll: usize,
}

/// The pager's own selection, a page at a time, and the right-click
/// menu that makes it. A mouse selection is egui's (drag, Ctrl+C),
/// its text kept in `Pager::picked` for the menu's Copy.
fn pager_selection(
    gui: &mut Gui,
    ui: &egui::Ui,
    geom: PageGeom<'_>,
    selected: bool,
    menu: Option<egui::Pos2>,
) {
    let PageGeom {
        area,
        text_bottom,
        rows: page,
        scroll,
    } = geom;
    if selected {
        let rect = egui::Rect::from_min_max(area.min, egui::pos2(area.right(), text_bottom));
        let wash = ui.visuals().selection.bg_fill.gamma_multiply(0.35);
        ui.painter().rect_filled(rect, 0.0, wash);
        if gui.copy_event {
            gui.copy_text(rmut_front::pager::rows_text(page));
        }
    }
    let asked = crate::copying::menu_asked(ui.ctx(), area);
    let picked = match &gui.mode {
        Mode::Pager(pager) => pager.picked.text.clone(),
        _ => None,
    };
    let (primary, secondary, pointer) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.secondary_pressed() || asked.is_some(),
            i.pointer.interact_pos(),
        )
    });
    let (mut copy, mut body, mut select, mut close) = (false, false, false, false);
    if let Some(at) = menu {
        let shown = egui::Area::new(ui.scope_id().with("pager-menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style())
                    .show(ui, |ui| {
                        let copy_item = egui::Button::new("Copy").shortcut_text("Ctrl+C");
                        (
                            ui.add_enabled(selected || picked.is_some(), copy_item)
                                .clicked(),
                            ui.button("Copy body").clicked(),
                            ui.button("Select page").clicked(),
                        )
                    })
                    .inner
            });
        (copy, body, select) = shown.inner;
        let on_menu = pointer.is_some_and(|p| shown.response.rect.contains(p));
        close = copy || body || select || ((primary || secondary) && !on_menu);
    }
    // A press on the page (not in a menu) ends the selection, as a
    // click does in any text; a right-click there opens the menu.
    let pressed = primary && crate::copying::pressed_on(ui, area);
    let Mode::Pager(pager) = &mut gui.mode else {
        return;
    };
    if pager.page_selected.is_some_and(|at| at != scroll) || pressed {
        pager.page_selected = None;
    }
    if close {
        pager.menu = None;
    }
    if asked.is_some() && gui.prompt.is_none() {
        pager.menu = asked;
    }
    if select {
        pager.page_selected = Some(scroll);
        pager.picked.clear(ui.ctx());
    }
    if copy {
        gui.copy_text(match picked {
            Some(text) if !selected => text,
            _ => rmut_front::pager::rows_text(page),
        });
    } else if body {
        let copied = rmut_front::copy::body(&pager.view);
        gui.copy_or_say(copied);
    }
}

/// How the body's text is set: its point size, and whether in the
/// monospace face ($gui proportional off, or a preformatted line).
#[derive(Clone, Copy)]
struct TextLook {
    size: f32,
    mono: bool,
}

/// One body row: straight into the running job, unless it carries a
/// URL - then the job flushes and the row lays out as segments with
/// real hyperlinks, opened by [ui] url_command. A URL the pager
/// wrapped opens whole from any of its rows.
fn body_row(
    gui: &Gui,
    ui: &mut egui::Ui,
    job: &mut LayoutJob,
    flush: impl Fn(&mut egui::Ui, &mut LayoutJob),
    row: &rmut_front::pager::Row,
    base: Style,
    look: TextLook,
) {
    let TextLook { size, mono } = look;
    let text = row.text.as_str();
    if row.links.is_empty() {
        body_line(gui, job, row, base, look);
        return;
    }
    let chars: Vec<char> = text.chars().collect();
    let piece = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let mut spans = Vec::new();
    let mut at = 0;
    for link in &row.links {
        // The label before a link; a wrapped row that starts with one
        // has an empty label, for its marks.
        let wrap = row.wrap.filter(|_| at == 0);
        if link.start > at || wrap.is_some() {
            let text = beside_links(&piece(at, link.start), wrap, at > 0, true);
            spans.push((text, None));
        }
        spans.push((piece(link.start, link.end), Some(link.url.clone())));
        at = link.end;
    }
    if at < chars.len() {
        let text = beside_links(&piece(at, chars.len()), None, true, false);
        spans.push((text, None));
    }
    flush(ui, job);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (piece, url) in spans {
            match url {
                Some(url) => {
                    let font = if mono {
                        FontId::monospace(size)
                    } else {
                        FontId::proportional(size)
                    };
                    // Spawned by hand: eframe's own opener needs a
                    // webbrowser release crates.io no longer resolves.
                    if ui.link(RichText::new(piece).font(font)).clicked() {
                        let command = gui.session.config.ui.url_command.as_deref();
                        let _ = rmut_session::spawn_url_opener(command, &url);
                    }
                }
                None => {
                    let mut seg = LayoutJob::default();
                    // Link rows keep the base coloring; the body
                    // rules and search highlight stay on plain rows.
                    seg.append(&piece, 0.0, format_in(base, size, mono));
                    ui.add(egui::Label::new(seg).extend());
                }
            }
        }
    });
}

/// [[color_body]] spans laid over the line, the TUI's `body_line`.
fn body_line(
    gui: &Gui,
    job: &mut LayoutJob,
    row: &rmut_front::pager::Row,
    base: Style,
    look: TextLook,
) {
    let TextLook { size, mono } = look;
    let text = row.text.as_str();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.is_empty() {
        job.append("\n", 0.0, format_in(base, size, mono));
        return;
    }
    let mut styles = vec![base; chars.len()];
    let paint = |styles: &mut Vec<Style>, start: usize, end: usize, patch: Style| {
        for (i, (off, _)) in chars.iter().enumerate() {
            if *off >= start && *off < end {
                styles[i] = styles[i].patch(patch);
            }
        }
    };
    for (re, style) in &gui.body_rules {
        for m in re.find_iter(text) {
            paint(&mut styles, m.start(), m.end(), *style);
        }
    }
    if !gui.pager_search_off
        && let Some(matcher) = &gui.pager_search
    {
        for (start, end) in matcher.find_ranges(text) {
            paint(&mut styles, start, end, gui.theme.search);
        }
    }
    let mut cur = String::new();
    let mut cur_style = styles[0];
    for (i, (_, c)) in chars.iter().enumerate() {
        if styles[i] != cur_style {
            job.append(&cur, 0.0, format_in(cur_style, size, mono));
            cur.clear();
            cur_style = styles[i];
        }
        // The patterns above saw the row without its marks.
        crate::copying::push_marked(&mut cur, i, *c, row.wrap);
    }
    cur.push('\n');
    job.append(&cur, 0.0, format_in(cur_style, size, mono));
}

pub const INDEX_HELP: &str = "q:Quit Enter:View m:New r:Reply f:Fwd t:Tag s:Save o:Sort l:Limit /:Find c:Mbox y:Fldrs ?:Help";
const PAGER_HELP: &str = "q:Back Enter/Bksp:Scroll Space:Page j/k:Next/Prev r:Reply f:Fwd d:Del s:Save h:Headers v:Parts";
const HELP_HELP: &str = "q:Back j/k:Scroll Space/-:Page";
const FOLDERS_HELP: &str =
    "q:Back j/k:Move Enter:Open c:Browse C:Create d:Del r:Rename s/u:Sub T:Subscribed";
const ATTACH_HELP: &str = "q:Back j/k:Move Enter:View m:Mailcap T:Text R:Render s:Save y:Copy |:Pipe p:Print f:Fwd d/u:Del/Undel";
const COMPOSE_HELP: &str = "y:Send e:Edit Enter:View t:To c:Cc b:Bcc s:Subj a:Attach n:New D:Detach d:Desc f:Fcc p:PGP M:Markdown P:Postpone q:Quit";
const POSTPONED_HELP: &str = "q:Back j/k:Move Enter:Recall d:Del u:Undel";

/// The screens whose keys the help lists from their help lines (R137);
/// the index's and the pager's come from the keymap.
pub(crate) fn guide_screens() -> Vec<rmut_front::guide::Screen> {
    use rmut_front::guide::Screen;
    vec![
        Screen {
            id: "compose",
            title: "The compose menu",
            about: "A draft between the editor and sending it: its headers, its attachments, and what to do with it. {key:compose} starts one; the draft is in your editor first, and here when you leave the editor.",
            help: COMPOSE_HELP,
        },
        Screen {
            id: "attach",
            title: "Attachments",
            about: "The parts of a message, {key:attachments} from the index or the pager: view one, save it, pipe it, or forward it.",
            help: ATTACH_HELP,
        },
        Screen {
            id: "postponed",
            title: "Postponed drafts",
            about: "The drafts put aside with P on the compose menu, when there is more than one: pick one to go on with it, or mark old ones to delete.",
            help: POSTPONED_HELP,
        },
        Screen {
            id: "book",
            title: "The address book",
            about: "{key:query} lists your aliases and the people you have written to that a query matches, and your query_command's answers. Each row says whether it is an alias and how often you wrote to it.",
            help: rmut_front::book::HELP,
        },
        Screen {
            id: "urls",
            title: "Links in a message",
            about: "Every link in the message, in a list: open one in your browser, or copy it.",
            help: URLS_HELP,
        },
        Screen {
            id: "folders",
            title: "The folder browser",
            about: "{key:folders} lists the mailboxes near the open one, with their counts of new mail: open one, create, delete or rename a folder, and subscribe on IMAP.",
            help: FOLDERS_HELP,
        },
        Screen {
            id: "files",
            title: "The file browser",
            about: "Opened from a prompt for a file (? on an empty line): walk the directories and pick one file, or tag several to attach.",
            help: FILES_HELP,
        },
        Screen {
            id: "triage",
            title: "Triage",
            about: "{key:triage} hands the visible messages to your triage_command and shows its digest and the marks it proposes; tick the ones you want and apply them.",
            help: rmut_front::triage::HELP,
        },
        Screen {
            id: "rules",
            title: "Rules: the review",
            about: "{key:run-rules} runs your saved rules over the mailbox and shows what each would do; tick the rules, or the messages under one, and apply them.",
            help: rmut_front::rules::HELP,
        },
        Screen {
            id: "rule-list",
            title: "Rules: the list",
            about: "{key:rules} lists your saved rules in the order they run, with how many messages here each matches: turn one on or off, move it, change it, delete it, or make a new one. Every change is saved at once.",
            help: rmut_front::rule_list::HELP,
        },
        Screen {
            id: "editor",
            title: "The built-in editor",
            about: "With [gui] editor = \"builtin\", a draft is written in a text box in the window.",
            help: EDIT_HELP,
        },
    ]
}
const EDIT_HELP: &str = "Ctrl+Enter:Done Esc:Abandon (the draft is kept)";
const NVIM_HELP: &str = "nvim owns the keyboard - :wq finishes, :q! abandons";
const URLS_HELP: &str = "q:Back j/k:Move Enter:Open y:Copy";
const FILES_HELP: &str = "q:Back j/k:Move Enter:Select t:Tag c:Chdir";
const IMAGE_HELP: &str = "q:Back";

/// The quick filter bar over the index, and what a click on it asked.
fn quick_bar(gui: &mut Gui, ui: &mut egui::Ui, look: &crate::look::Look, size: f32) {
    use crate::chrome::QuickClick;
    let Some(click) = crate::chrome::quick_bar(ui, gui, look, size) else {
        return;
    };
    match click {
        QuickClick::Focus => gui.quick_focus(),
        QuickClick::Mouse(mouse) => {
            if !gui.quick.focused {
                gui.quick_focus();
            }
            gui.line_mouse(mouse);
        }
        QuickClick::Toggle(which) => gui.quick_toggle(which),
        QuickClick::Clear => gui.quick_clear(),
        QuickClick::SaveRule => gui.create_rule_from_filter(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_stands_out_on_light_and_dark_canvases() {
        let luma = |c: Color32| c.r() as u32 + c.g() as u32 + c.b() as u32;
        // Dark text on a light canvas: bold is darker, not a pale grey.
        let dark = Color32::from_rgb(0x30, 0x30, 0x30);
        assert!(luma(embolden(dark, Color32::WHITE)) < luma(dark));
        // Light text on a dark canvas: bold is lighter, as before.
        let light = Color32::from_rgb(0xb0, 0xb0, 0xb0);
        assert!(luma(embolden(light, Color32::from_rgb(0x10, 0x10, 0x10))) > luma(light));
    }
}
