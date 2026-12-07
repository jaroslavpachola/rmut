//! The help drawn (R137): the search line and the history buttons on
//! top, the pages in a tree on the left, the page on the right. What
//! a page is and what its keys do is `rmut_front::guide`; this draws
//! its blocks and hands clicks back to the view.

use eframe::egui::{self, FontId, RichText};
use rmut_front::guide::view::Scroll;
use rmut_front::guide::{Block, Inline, Section};

use crate::app::{Gui, Mode};
use crate::look::Look;

/// What the screen behind the help can run, for the Try buttons
/// (R140): set at the start of each frame the help is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Behind {
    Index,
    Pager,
    Compose,
    Other,
}

thread_local! {
    /// The screen behind the help, and whether a question waits there.
    static BEHIND: std::cell::Cell<(Behind, bool)> =
        const { std::cell::Cell::new((Behind::Other, false)) };
}

/// Whether a Try button can run `name` on the screen behind the help,
/// and why not.
fn can_try(name: &str) -> Result<(), &'static str> {
    let (behind, waiting) = BEHIND.with(|b| b.get());
    if waiting {
        return Err("a question is waiting: leave the help and answer it first");
    }
    match name {
        "window/choose-files" if behind != Behind::Compose => Err("on the compose menu"),
        "window/quick-filter" if behind != Behind::Index => Err("from the message list"),
        n if n.starts_with("window/") => Ok(()),
        n if n.starts_with("pager/") && behind != Behind::Pager => Err("open a message first"),
        n if n.starts_with("pager/") => Ok(()),
        _ if matches!(behind, Behind::Index | Behind::Pager) => Ok(()),
        _ => Err("from the message list or a message"),
    }
}

/// What a click in the help asks for, carried out after the drawing.
enum Click {
    Try(String),
    Page(usize),
    Follow(String),
    Hit(usize),
    Back,
    Forward,
    Search,
}

/// The help, filling `ui`.
pub fn draw(gui: &mut Gui, ui: &mut egui::Ui, look: &Look, size: f32) {
    let Mode::Guide { view, back, prompt } = &gui.mode else {
        return;
    };
    let behind = match back.as_ref() {
        Mode::Index => Behind::Index,
        Mode::Pager(_) => Behind::Pager,
        Mode::Compose { .. } => Behind::Compose,
        _ => Behind::Other,
    };
    BEHIND.with(|b| b.set((behind, prompt.is_some())));
    let mut click: Option<Click> = None;
    // The mouse's side buttons are Back and Forward, as in a browser.
    let (back_button, forward_button) = ui.input(|i| {
        (
            i.pointer.button_pressed(egui::PointerButton::Extra1),
            i.pointer.button_pressed(egui::PointerButton::Extra2),
        )
    });
    if back_button {
        click = Some(Click::Back);
    } else if forward_button {
        click = Some(Click::Forward);
    }
    let pages = &gui.guide.pages;
    // The top: history, the search line, where you are.
    ui.horizontal(|ui| {
        ui.add_space(look.space[1]);
        if ui
            .add_enabled(view.can_go_back(), egui::Button::new("Back"))
            .on_hover_text("Back (Alt+Left)")
            .clicked()
        {
            click = Some(Click::Back);
        }
        if ui
            .add_enabled(view.can_go_forward(), egui::Button::new("Forward"))
            .on_hover_text("Forward (Alt+Right)")
            .clicked()
        {
            click = Some(Click::Forward);
        }
        ui.add_space(look.space[1]);
        let line = match &view.search {
            Some(search) => RichText::new(format!("Search: {}|", search.query))
                .color(look.text)
                .size(size),
            None => RichText::new("Search the help (/)")
                .color(look.weak)
                .size(size),
        };
        let field = egui::Frame::new()
            .fill(look.sunken)
            .stroke(egui::Stroke::new(1.0, look.border))
            .corner_radius(look.radius)
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.set_min_width(320.0);
                ui.label(line);
            });
        if field.response.interact(egui::Sense::click()).clicked() {
            click = Some(Click::Search);
        }
        if let Some(page) = pages.pages.get(view.page) {
            ui.add_space(look.space[2]);
            ui.label(
                RichText::new(format!("{} \u{203a} {}", page.section.title(), page.title))
                    .color(look.weak)
                    .size(size * 0.9),
            );
        }
    });
    ui.add_space(look.space[1]);
    ui.separator();
    if let Some(search) = &view.search {
        egui::ScrollArea::vertical()
            .id_salt("guide-hits")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.add_space(look.space[1]);
                ui.spacing_mut().indent = look.space[3];
                ui.indent("guide-hits-margin", |ui| {
                    if search.query.is_empty() {
                        ui.label(RichText::new("Type to search every page.").color(look.weak));
                    } else if search.hits.is_empty() {
                        ui.label(
                            RichText::new(format!("Nothing found for \"{}\".", search.query))
                                .color(look.weak),
                        );
                    }
                    for (i, hit) in search.hits.iter().enumerate() {
                        let response = ui
                            .vertical(|ui| {
                                let place = RichText::new(&hit.place).size(size).color(
                                    match i == search.sel {
                                        true => look.accent,
                                        false => look.text,
                                    },
                                );
                                ui.label(place);
                                ui.label(
                                    RichText::new(&hit.snippet)
                                        .size(size * 0.9)
                                        .color(look.weak),
                                );
                            })
                            .response
                            .interact(egui::Sense::click());
                        if response.clicked() {
                            click = Some(Click::Hit(i));
                        }
                        ui.add_space(look.space[1]);
                    }
                });
            });
    } else {
        let page_at = view.page;
        let anchor = view.anchor.clone();
        let tree_width = 230.0;
        let tree_follows = gui.guide.drawn != Some(page_at);
        ui.horizontal_top(|ui| {
            // The tree.
            egui::ScrollArea::vertical()
                .id_salt("guide-tree")
                .max_width(tree_width)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(tree_width);
                    ui.vertical(|ui| {
                        for section in Section::ALL {
                            let mut first = true;
                            for (i, page) in pages.pages.iter().enumerate() {
                                if page.section != section {
                                    continue;
                                }
                                if first {
                                    ui.add_space(look.space[1]);
                                    ui.horizontal(|ui| {
                                        ui.add_space(look.space[1]);
                                        ui.label(
                                            RichText::new(section.title().to_uppercase())
                                                .size(size * 0.8)
                                                .color(look.weak),
                                        );
                                    });
                                    first = false;
                                }
                                let item = ui
                                    .push_id(("guide-tree-page", i), |ui| {
                                        ui.selectable_label(
                                            i == page_at,
                                            RichText::new(&page.title).size(size),
                                        )
                                    })
                                    .inner;
                                // A page opened elsewhere (F1, a link)
                                // is brought into view in the tree.
                                if i == page_at && tree_follows {
                                    item.scroll_to_me(Some(egui::Align::Center));
                                }
                                if item.clicked() {
                                    click = Some(Click::Page(i));
                                }
                            }
                        }
                    });
                });
            ui.separator();
            // The page.
            let Some(page) = pages.pages.get(page_at) else {
                return;
            };
            let mut area = egui::ScrollArea::vertical()
                .id_salt(("guide-page", page_at))
                .auto_shrink([false, false]);
            let fresh = gui.guide.drawn != Some(page_at);
            let line = size * 1.5;
            let viewport = ui.available_height();
            let wanted = match (fresh, gui.guide.scroll.take()) {
                (true, _) => Some(0.0),
                (false, Some(Scroll::Lines(n))) => Some(gui.guide.offset + n as f32 * line * 3.0),
                (false, Some(Scroll::Pages(n))) => {
                    Some(gui.guide.offset + n as f32 * (viewport - line).max(line))
                }
                (false, Some(Scroll::Top)) => Some(0.0),
                (false, Some(Scroll::Bottom)) => Some(f32::MAX),
                (false, None) => None,
            };
            if let Some(offset) = wanted {
                area = area.vertical_scroll_offset(offset.max(0.0));
            }
            let mut reached = false;
            let out = area.show(ui, |ui| {
                ui.vertical(|ui| {
                    let width = ui.available_width().min(760.0);
                    ui.set_width(width);
                    ui.add_space(look.space[1]);
                    for block in &page.blocks {
                        let rect = draw_block(ui, look, size, block, &mut click);
                        if let (Some(a), Some(wanted)) = (block.anchor(), &anchor)
                            && a == wanted
                        {
                            ui.scroll_to_rect(rect, Some(egui::Align::TOP));
                            reached = true;
                        }
                    }
                    ui.add_space(look.space[3] * 2.0);
                });
            });
            let max = (out.content_size.y - out.inner_rect.height()).max(0.0);
            gui.guide.offset = out.state.clamped_offset().y.min(max);
            gui.guide.drawn = Some(page_at);
            if reached && let Mode::Guide { view, .. } = &mut gui.mode {
                view.anchor = None;
            }
        });
    }
    let Some(click) = click else {
        return;
    };
    if let Click::Try(name) = click {
        gui.close_guide();
        gui.run_named(&name);
        return;
    }
    let Mode::Guide { view, .. } = &mut gui.mode else {
        return;
    };
    let pages = &gui.guide.pages;
    match click {
        Click::Page(at) => view.open(at, None),
        Click::Follow(target) => {
            if !view.follow(pages, &target) {
                gui.session.error(format!("the help has no page {target}"));
            }
        }
        Click::Hit(at) => view.open_hit(at),
        Click::Try(_) => {}
        Click::Back => view.go_back(),
        Click::Forward => view.go_forward(),
        Click::Search => view.start_search(),
    }
}

/// One block, its rect handed back (a heading's, to scroll to).
fn draw_block(
    ui: &mut egui::Ui,
    look: &Look,
    size: f32,
    block: &Block,
    click: &mut Option<Click>,
) -> egui::Rect {
    match block {
        Block::Heading { level, text, .. } => {
            let (scale, gap) = match level {
                1 => (1.7, look.space[2]),
                2 => (1.3, look.space[3]),
                _ => (1.1, look.space[2]),
            };
            ui.add_space(gap);
            let family = match look.faces {
                true => egui::FontFamily::Name(crate::look::BOLD.into()),
                false => egui::FontFamily::Proportional,
            };
            let response = ui.label(
                RichText::new(text)
                    .font(FontId::new(size * scale, family))
                    .color(match level {
                        1 => look.text,
                        _ => look.accent,
                    }),
            );
            ui.add_space(look.space[0]);
            response.rect
        }
        Block::Para(inlines) => {
            let rect = wrapped(ui, look, size, inlines, click);
            ui.add_space(look.space[1]);
            rect
        }
        Block::List { ordered, items } => {
            let top = ui.cursor().min;
            for (n, item) in items.iter().enumerate() {
                ui.horizontal_top(|ui| {
                    let mark = match ordered {
                        true => format!("{}.", n + 1),
                        false => "\u{2022}".to_string(),
                    };
                    ui.add_sized(
                        egui::vec2(size * 1.5, size * 1.3),
                        egui::Label::new(RichText::new(mark).color(look.weak).size(size)),
                    );
                    ui.vertical(|ui| {
                        wrapped(ui, look, size, item, click);
                    });
                });
                ui.add_space(look.space[0] / 2.0);
            }
            ui.add_space(look.space[1]);
            egui::Rect::from_min_max(top, ui.cursor().min)
        }
        Block::Code(code) => {
            let response = egui::Frame::new()
                .fill(look.sunken)
                .corner_radius(look.radius)
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(code)
                            .monospace()
                            .size(size * 0.9)
                            .color(look.text),
                    );
                })
                .response;
            ui.add_space(look.space[1]);
            response.rect
        }
        Block::Note(inlines) => {
            let response = egui::Frame::new()
                .fill(look.raised)
                .stroke(egui::Stroke::new(1.0, look.accent))
                .corner_radius(look.radius)
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    wrapped(ui, look, size, inlines, click);
                })
                .response;
            ui.add_space(look.space[1]);
            response.rect
        }
        Block::Term { term, body, .. } => {
            let top = ui.cursor().min;
            ui.add_space(look.space[0]);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for inline in term {
                    match inline {
                        Inline::Strong(t) | Inline::Text(t) | Inline::Em(t) => {
                            ui.label(
                                RichText::new(t)
                                    .monospace()
                                    .size(size * 0.95)
                                    .color(look.accent),
                            );
                        }
                        other => inlines_in(ui, look, size, std::slice::from_ref(other), click),
                    }
                }
            });
            ui.horizontal_top(|ui| {
                ui.add_space(look.space[3]);
                ui.vertical(|ui| {
                    for para in body {
                        wrapped(ui, look, size, para, click);
                        ui.add_space(look.space[0]);
                    }
                });
            });
            ui.add_space(look.space[0]);
            egui::Rect::from_min_max(top, ui.cursor().min)
        }
        Block::Table { head, rows } => {
            let columns = head.len().max(rows.first().map_or(0, Vec::len)).max(1);
            let id = ui.next_auto_id();
            let response = egui::Grid::new(id)
                .striped(true)
                .num_columns(columns)
                .spacing(egui::vec2(look.space[2], look.space[1]))
                .min_col_width(80.0)
                .show(ui, |ui| {
                    if !head.is_empty() {
                        for cell in head {
                            ui.label(
                                RichText::new(rmut_front::guide::plain(cell))
                                    .size(size * 0.9)
                                    .color(look.weak),
                            );
                        }
                        ui.end_row();
                    }
                    for row in rows {
                        for cell in row {
                            ui.horizontal_wrapped(|ui| {
                                ui.set_max_width(420.0);
                                inlines_in(ui, look, size, cell, click);
                            });
                        }
                        ui.end_row();
                    }
                })
                .response;
            ui.add_space(look.space[2]);
            response.rect
        }
    }
}

/// A run of inlines, wrapped to the width.
fn wrapped(
    ui: &mut egui::Ui,
    look: &Look,
    size: f32,
    inlines: &[Inline],
    click: &mut Option<Click>,
) -> egui::Rect {
    ui.horizontal_wrapped(|ui| inlines_in(ui, look, size, inlines, click))
        .response
        .rect
}

fn inlines_in(
    ui: &mut egui::Ui,
    look: &Look,
    size: f32,
    inlines: &[Inline],
    click: &mut Option<Click>,
) {
    ui.spacing_mut().item_spacing.x = 0.0;
    for inline in inlines {
        match inline {
            Inline::Text(text) => {
                ui.label(RichText::new(text).size(size).color(look.text));
            }
            Inline::Strong(text) => {
                ui.label(RichText::new(text).size(size).color(look.text).strong());
            }
            Inline::Em(text) => {
                ui.label(RichText::new(text).size(size).color(look.text).italics());
            }
            Inline::Code(text) => {
                ui.label(
                    RichText::new(text)
                        .monospace()
                        .size(size * 0.9)
                        .color(look.text)
                        .background_color(look.sunken),
                );
            }
            Inline::Link { text, target } => {
                if ui
                    .link(RichText::new(text).size(size).color(look.accent))
                    .clicked()
                {
                    *click = Some(Click::Follow(target.clone()));
                }
            }
            Inline::Keys { name, keys } => match keys.is_empty() {
                true => {
                    ui.label(
                        RichText::new(format!("{name} (no key: the palette runs it)"))
                            .monospace()
                            .size(size * 0.9)
                            .color(look.weak),
                    );
                }
                false => {
                    for (i, key) in keys.iter().enumerate() {
                        if i > 0 {
                            ui.label(RichText::new(" or ").size(size).color(look.weak));
                        }
                        keycap(ui, look, size, key);
                    }
                }
            },
            Inline::Kbd(key) => keycap(ui, look, size, key),
            Inline::TryIt(name) => {
                let state = can_try(name);
                let button = egui::Button::new(RichText::new("Try it").size(size * 0.9).color(
                    match state {
                        Ok(()) => look.accent,
                        Err(_) => look.weak,
                    },
                ));
                ui.add_space(4.0);
                let response = ui.add_enabled(state.is_ok(), button);
                let response = match state {
                    Ok(()) => response.on_hover_text(format!("leave the help and run {name}")),
                    Err(why) => response.on_disabled_hover_text(why),
                };
                if response.clicked() {
                    *click = Some(Click::Try(name.clone()));
                }
                ui.add_space(4.0);
            }
            Inline::Try(name) => {
                ui.label(
                    RichText::new(name)
                        .monospace()
                        .size(size * 0.9)
                        .color(look.error),
                );
            }
            Inline::Key(name) => {
                ui.label(
                    RichText::new(name)
                        .monospace()
                        .size(size * 0.9)
                        .color(look.error),
                );
            }
            Inline::Set(name) => {
                ui.label(
                    RichText::new(name)
                        .monospace()
                        .size(size * 0.9)
                        .color(look.error),
                );
            }
            Inline::Setting {
                name,
                target,
                value,
            } => {
                let text = RichText::new(name)
                    .monospace()
                    .size(size * 0.9)
                    .color(look.accent);
                match target {
                    Some(target) => {
                        if ui
                            .link(text)
                            .on_hover_text("the setting in the reference")
                            .clicked()
                        {
                            *click = Some(Click::Follow(target.clone()));
                        }
                    }
                    None => {
                        ui.label(text);
                    }
                }
                if let Some(value) = value {
                    ui.label(
                        RichText::new(format!(" (yours: {value})"))
                            .size(size * 0.9)
                            .color(look.weak),
                    );
                }
            }
        }
    }
}

/// A key drawn as a key.
/// Whole, never wrapped: one that does not fit what is left of the
/// line starts the next.
fn keycap(ui: &mut egui::Ui, look: &Look, size: f32, key: &str) {
    let text = RichText::new(key)
        .monospace()
        .size(size * 0.85)
        .color(look.text);
    let width = ui
        .painter()
        .layout_no_wrap(key.to_string(), FontId::monospace(size * 0.85), look.text)
        .size()
        .x
        + 12.0;
    if ui.available_width() < width {
        ui.end_row();
    }
    egui::Frame::new()
        .fill(look.sunken)
        .stroke(egui::Stroke::new(1.0, look.border))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
        });
}

/// The card a start offers (R140): a welcome the first time, what is
/// new after an update. Put away by its buttons, Esc, or a click
/// beside it; either way it is not offered again for this version.
pub fn draw_intro(gui: &mut Gui, root: &mut egui::Ui, look: &Look, size: f32) {
    use rmut_front::guide::news::Intro;
    let Some(intro) = gui.intro.clone() else {
        return;
    };
    let window = crate::app::guide::window_keys();
    let screens = crate::paint::guide_screens();
    let welcome = rmut_front::guide::welcome_card(&rmut_front::guide::Context {
        keymap: &gui.keymap,
        screens: &screens,
        window: &window,
        config: Some(&gui.session.config),
    });
    let mut open: Option<&'static str> = None;
    let mut close = false;
    let mut ignored = None;
    let response = egui::Modal::new(egui::Id::unique("guide-intro")).show(root.ctx(), |ui| {
        ui.set_width(520.0);
        let family = match look.faces {
            true => egui::FontFamily::Name(crate::look::BOLD.into()),
            false => egui::FontFamily::Proportional,
        };
        let title = match &intro {
            Intro::Welcome => "Welcome to rmut".to_string(),
            Intro::News(_) => format!("What's new in rmut {}", env!("CARGO_PKG_VERSION")),
        };
        ui.label(
            RichText::new(title)
                .font(FontId::new(size * 1.5, family))
                .color(look.text),
        );
        ui.add_space(look.space[1]);
        egui::ScrollArea::vertical()
            .max_height(380.0)
            .auto_shrink([false, true])
            .show(ui, |ui| match &intro {
                Intro::Welcome => {
                    for block in &welcome {
                        draw_block(ui, look, size, block, &mut ignored);
                    }
                }
                Intro::News(releases) => {
                    for release in releases {
                        draw_block(
                            ui,
                            look,
                            size,
                            &Block::Heading {
                                level: 3,
                                text: format!("rmut {} ({})", release.version, release.date),
                                anchor: release.anchor(),
                            },
                            &mut ignored,
                        );
                        for block in &release.blocks {
                            draw_block(ui, look, size, block, &mut ignored);
                        }
                    }
                }
            });
        ui.add_space(look.space[2]);
        ui.horizontal(|ui| {
            let (label, page) = match &intro {
                Intro::Welcome => ("Open the help", "start-welcome"),
                Intro::News(_) => ("All release notes", "whats-new"),
            };
            if ui.button(label).clicked() {
                open = Some(page);
            }
            if ui.button("Close").clicked() {
                close = true;
            }
        });
    });
    if let Some(page) = open {
        gui.dismiss_intro();
        gui.open_guide(page);
    } else if close || response.should_close() {
        gui.dismiss_intro();
    }
}
