//! The dialog a saved rule is made in, the same in both looks: what
//! to match by, the pattern with how many messages it takes, the
//! action with its mailbox (the mailboxes known listed under it, to
//! click or pick with Up and Down) or its word, and the name.
//! Enter in a field saves, Esc or Cancel leaves; Tab goes from one
//! control to the next.

use eframe::egui::{self, Key, Modifiers, RichText};
use rmut_front::rule_form::{ActionKind, by_label, matches_text};

use crate::app::{Gui, RuleDialog, RuleField as Field};
use crate::look::Look;

/// The names' column.
const NAMES: f32 = 84.0;

/// A row: its name, then its controls, handed the name's id so a
/// field can say it is labelled by it.
fn row(ui: &mut egui::Ui, look: &Look, name: &str, controls: impl FnOnce(&mut egui::Ui, egui::Id)) {
    ui.horizontal(|ui| {
        let label = ui.allocate_ui_with_layout(
            egui::vec2(NAMES, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(NAMES);
                ui.label(RichText::new(name).color(look.weak)).id
            },
        );
        controls(ui, label.inner);
    });
}

/// A line of small print under a field, in line with it.
fn under(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.horizontal(|ui| {
        ui.add_space(NAMES + ui.spacing().item_spacing.x);
        ui.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).wrap());
    });
}

/// A field's id, the same whichever rows are shown above it.
fn field_id(name: &str) -> egui::Id {
    egui::Id::unique("rule-form").with(name)
}

/// A text field, named by `label` for a screen reader.
fn field(
    ui: &mut egui::Ui,
    label: egui::Id,
    name: &str,
    text: &mut String,
    hint: &str,
) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(text)
            .id(field_id(name))
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label)
}

/// Draw the dialog and do what its controls asked.
pub fn draw(gui: &mut Gui, root: &mut egui::Ui, look: &Look) {
    let limited = gui.session.limit.is_some();
    let Some(dialog) = gui.rule_form.as_mut() else {
        return;
    };
    let waiting = dialog.pause_left();
    let check = dialog.form.check(&gui.session, waiting.is_none()).clone();
    if let Some(left) = waiting {
        root.ctx().request_repaint_after(left);
    }
    let before = dialog.form.rule();
    let fresh = std::mem::take(&mut dialog.fresh);
    // Enter saves from a text field, or with the keyboard nowhere; on
    // a button or a choice it presses that, as Space does.
    let enter = !fresh && root.ctx().input(|i| i.key_pressed(Key::Enter));
    let mut save = enter && root.ctx().memory(|m| m.focused().is_none());
    let mut cancel = false;
    egui::Modal::new(egui::Id::unique("rule-form")).show(root.ctx(), |ui| {
        ui.set_width(520.0);
        let title = match dialog.form.is_edit() {
            true => "Edit rule",
            false => "Create rule",
        };
        ui.label(RichText::new(title).size(17.0).color(look.text));
        ui.add_space(look.space[1]);
        match_rows(ui, look, dialog, &check, limited, enter, &mut save);
        action_rows(ui, look, dialog, enter, &mut save);
        row(ui, look, "Name", |ui, label| {
            let mut name = dialog.form.name().to_string();
            let response = field(ui, label, "Name", &mut name, "");
            if response.changed() {
                dialog.form.set_name(&name);
            }
            save |= enter && response.lost_focus();
            if dialog.focus.take_if(|f| *f == Field::Name).is_some() {
                response.request_focus();
            }
        });
        ui.add_space(look.space[1]);
        if let Some(why) = &dialog.failed {
            ui.add(egui::Label::new(RichText::new(why).color(look.error)).wrap());
        }
        if let Some(why) = &check.warning {
            let text = format!("Cannot run in this mailbox: {why}. It can still be saved.");
            ui.add(egui::Label::new(RichText::new(text).color(look.flagged)).wrap());
        }
        ui.separator();
        ui.horizontal(|ui| {
            // What is still missing; the pattern's fault is said
            // under the pattern.
            if check.pattern.is_none()
                && let Some(why) = &check.error
            {
                ui.label(RichText::new(why).size(12.0).color(look.weak));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = egui::Button::new(RichText::new("Save").color(look.on_accent))
                    .fill(look.accent)
                    .min_size(egui::vec2(80.0, 0.0));
                save |= ui.add_enabled(check.error.is_none(), button).clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
    });
    if dialog.form.rule() != before {
        dialog.failed = None;
        // The count and the warnings are of the next frame.
        root.ctx().request_repaint();
    }
    if cancel {
        gui.rule_form = None;
    } else if save {
        // What was typed this frame counts; a rule that will not do
        // stays, with the keyboard back where something is missing.
        let settled = dialog.form.check(&gui.session, false).clone();
        match (settled.pattern, settled.error) {
            (_, None) => gui.save_rule_form(),
            (Some(_), _) => dialog.focus = Some(Field::Pattern),
            (None, Some(_)) => {
                dialog.focus = Some(match dialog.form.name().trim().is_empty() {
                    true => Field::Name,
                    false => Field::Target,
                });
            }
        }
        root.ctx().request_repaint();
    }
}

/// What the rule matches: the ways the message offers, the pattern,
/// and how many messages that is, or what is wrong with it.
fn match_rows(
    ui: &mut egui::Ui,
    look: &Look,
    dialog: &mut RuleDialog,
    check: &rmut_front::rule_form::Check,
    limited: bool,
    enter: bool,
    save: &mut bool,
) {
    let ways = dialog.form.ways();
    // Nothing to choose between without a message.
    if ways.len() > 1 {
        row(ui, look, "Match by", |ui, _| {
            for by in ways {
                let mut choice = ui.radio(dialog.form.by() == by, by_label(by));
                if let Some(words) = dialog.form.words_for(by) {
                    choice = choice.on_hover_text(words);
                }
                if choice.clicked() {
                    dialog.form.set_by(by);
                    if by.is_none() {
                        dialog.focus = Some(Field::Pattern);
                    }
                }
            }
        });
    }
    row(ui, look, "Pattern", |ui, label| {
        let response = field(
            ui,
            label,
            "Pattern",
            &mut dialog.form.pattern,
            "~f jane@example.com",
        );
        if response.changed() {
            dialog.form.changed();
            dialog.typed = Some(std::time::Instant::now());
        }
        *save |= enter && response.lost_focus();
        if dialog.focus.take_if(|f| *f == Field::Pattern).is_some() {
            response.request_focus();
        }
    });
    match (&check.pattern, check.count) {
        (Some(why), _) => under(ui, why, look.error),
        (None, Some(count)) => under(ui, &matches_text(count, limited), look.weak),
        (None, None) => under(ui, "counting once the typing pauses…", look.weak),
    }
}

/// What the rule does, and the mailbox or the word that takes.
fn action_rows(
    ui: &mut egui::Ui,
    look: &Look,
    dialog: &mut RuleDialog,
    enter: bool,
    save: &mut bool,
) {
    row(ui, look, "Action", |ui, _| {
        for kind in ActionKind::ALL {
            if ui.radio(dialog.form.action == kind, kind.label()).clicked() {
                dialog.form.action = kind;
                dialog.form.changed();
                dialog.focus = Some(Field::Target);
            }
        }
    });
    let wants_focus = dialog.focus.take_if(|f| *f == Field::Target).is_some();
    match dialog.form.action {
        ActionKind::Move => mailbox_rows(ui, look, dialog, wants_focus, enter, save),
        ActionKind::Label => row(ui, look, "Label with", |ui, label| {
            let response = field(ui, label, "Label with", &mut dialog.form.word, "one word");
            if response.changed() {
                dialog.form.changed();
            }
            *save |= enter && response.lost_focus();
            if wants_focus {
                response.request_focus();
            }
        }),
        ActionKind::Delete | ActionKind::Flag | ActionKind::Read | ActionKind::Tag => {}
    }
}

/// The move's mailbox, and under it the ones known with what is typed
/// in them: a click takes one, or Up and Down go over them and Enter
/// takes the one they are on. Tab passes the list by, so the name is
/// one Tab away however many mailboxes there are.
fn mailbox_rows(
    ui: &mut egui::Ui,
    look: &Look,
    dialog: &mut RuleDialog,
    wants_focus: bool,
    enter: bool,
    save: &mut bool,
) {
    let mut taken: Option<String> = None;
    let mut moved = false;
    row(ui, look, "To mailbox", |ui, label| {
        let shown = dialog.form.suggestions().len();
        if shown > 0 && ui.memory(|m| m.has_focus(field_id("To mailbox"))) {
            let (down, up) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::ArrowDown),
                    i.consume_key(Modifiers::NONE, Key::ArrowUp),
                )
            });
            moved = down || up;
            dialog.pick = match (down, up, dialog.pick) {
                (true, _, None) => Some(0),
                (true, _, Some(at)) => Some((at + 1).min(shown - 1)),
                (_, true, Some(at)) => at.checked_sub(1),
                (_, _, pick) => pick,
            };
        }
        let response = field(
            ui,
            label,
            "To mailbox",
            &mut dialog.form.mailbox,
            "=name, a path, or imap:account/folder",
        );
        if response.changed() {
            dialog.form.changed();
            dialog.pick = None;
        }
        if enter && response.lost_focus() {
            let suggestions = dialog.form.suggestions();
            match dialog.pick.and_then(|at| suggestions.get(at)) {
                Some(folder) => taken = Some(folder.to_string()),
                None => *save = true,
            }
        }
        if wants_focus {
            response.request_focus();
        }
    });
    let suggestions = dialog.form.suggestions();
    // Under the field, one below the other: a height of its own, so
    // the dialog stays put as the list narrows.
    let indent = NAMES + ui.spacing().item_spacing.x;
    egui::Frame::new()
        .fill(look.sunken)
        .corner_radius(egui::CornerRadius::same(look.radius as u8))
        .inner_margin(egui::Margin::same(4))
        .outer_margin(egui::Margin {
            left: indent as i8,
            ..egui::Margin::ZERO
        })
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("rule-mailboxes")
                .max_height(120.0)
                .min_scrolled_height(120.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if suggestions.is_empty() {
                        let none = RichText::new("no mailbox known by that name");
                        ui.label(none.size(12.0).color(look.weak));
                    }
                    let width = ui.available_width();
                    for (at, folder) in suggestions.iter().enumerate() {
                        let picked = dialog.pick == Some(at);
                        let response = ui.add(
                            egui::Button::selectable(picked, (*folder, egui::Atom::grow()))
                                .truncate()
                                .min_size(egui::vec2(width, 0.0))
                                .sense(egui::Sense::CLICK),
                        );
                        if picked && moved {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            taken = Some(folder.to_string());
                        }
                    }
                });
        });
    if let Some(folder) = taken {
        dialog.form.mailbox = folder;
        dialog.form.changed();
        dialog.pick = None;
        // Enter now saves.
        dialog.focus = Some(Field::Target);
    }
}
