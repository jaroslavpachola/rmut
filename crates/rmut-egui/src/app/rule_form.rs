//! The dialog a saved rule is made in: what the window keeps around
//! the form both front ends share (`rmut_front::rule_form`), how it
//! opens, and what saving does. Drawn by `crate::rule_form_view`.

use std::time::{Duration, Instant};

use rmut_front::rule_form::{ActionKind, RuleForm};

use super::*;

/// How long typing must pause before a pattern that reads the
/// messages' files is counted.
const COUNT_PAUSE: Duration = Duration::from_millis(400);

/// A field of the dialog, to give the keyboard to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
    Pattern,
    /// The move's mailbox, or the label's word.
    Target,
    Name,
}

/// The dialog's state between frames.
pub(crate) struct RuleDialog {
    pub(crate) form: RuleForm,
    /// The field to give the keyboard to on the next draw.
    pub(crate) focus: Option<Field>,
    /// The suggested mailbox the arrows are on.
    pub(crate) pick: Option<usize>,
    /// Why the rules file would not take the rule.
    pub(crate) failed: Option<String>,
    /// When the pattern was last typed in.
    pub(crate) typed: Option<Instant>,
    /// Not drawn yet: the Enter that opened it is not its own.
    pub(crate) fresh: bool,
}

impl RuleDialog {
    pub(crate) fn new(form: RuleForm) -> RuleDialog {
        // What a rule still needs: where the mail goes. An action
        // that takes no mailbox or word has no such field.
        let focus = match form.action {
            ActionKind::Move | ActionKind::Label => Field::Target,
            ActionKind::Delete | ActionKind::Flag | ActionKind::Read | ActionKind::Tag => {
                Field::Pattern
            }
        };
        RuleDialog {
            form,
            focus: Some(focus),
            pick: None,
            failed: None,
            typed: None,
            fresh: true,
        }
    }

    /// How long until the typing counts as paused; None when it has.
    pub(crate) fn pause_left(&self) -> Option<Duration> {
        COUNT_PAUSE
            .checked_sub(self.typed?.elapsed())
            .filter(|left| !left.is_zero())
    }
}

impl Gui {
    /// Whether the rule's dialog is up and has the keyboard: a
    /// question asked over it is answered first.
    pub(crate) fn rule_form_has_keys(&self) -> bool {
        self.rule_form.is_some() && self.prompt.is_none()
    }

    /// create-rule: the dialog, on the selected message.
    pub(crate) fn create_rule(&mut self) {
        if let Some(form) = RuleForm::from_message(&mut self.session) {
            self.open_rule_form(form);
        }
    }

    /// The quick filter's "Save as rule…": the dialog on the bar's
    /// own pattern (a limit under the bar is not part of it).
    pub(crate) fn create_rule_from_filter(&mut self) {
        if self.prompt_first() {
            return;
        }
        match self.quick.filter.pattern() {
            Some(pattern) => {
                let form = RuleForm::from_pattern(&mut self.session, &pattern);
                self.open_rule_form(form);
            }
            None => self.error("the quick filter is empty"),
        }
    }

    pub(crate) fn open_rule_form(&mut self, form: RuleForm) {
        self.palette = None;
        self.quick.focused = false;
        self.rule_form = Some(RuleDialog::new(form));
        // The folder list may have been asked of the server.
        self.run_requests();
    }

    /// The dialog's Save: the rule written and the dialog gone, or
    /// kept with the reason.
    pub(crate) fn save_rule_form(&mut self) {
        let Some(dialog) = &mut self.rule_form else {
            return;
        };
        match dialog.form.save(&self.session) {
            Ok(said) => {
                self.rule_form = None;
                self.rule_saved();
                self.note(said);
            }
            Err(why) => dialog.failed = Some(why),
        }
    }
}
