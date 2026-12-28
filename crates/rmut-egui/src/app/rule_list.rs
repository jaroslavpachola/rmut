//! The list of the saved rules (`rules`): the shared model's keys and
//! clicks, and the way back to it from the rule's dialog.

use rmut_core::rules::Rule;
use rmut_front::rule_list::{RuleList, Step};

use super::*;

impl Gui {
    pub(crate) fn open_rule_list(&mut self) {
        // The built-in editor's text lives in its mode.
        if matches!(self.mode, Mode::Edit { .. } | Mode::NvimEdit) {
            self.note(FINISH_EDITING);
            return;
        }
        self.mode = Mode::RuleList {
            list: Box::new(RuleList::open(&self.session)),
        };
    }

    pub(super) fn handle_rule_list_key(&mut self, key: KeyEvent) {
        let page = self.view_size.rows;
        let Mode::RuleList { list } = &mut self.mode else {
            return;
        };
        match list.key(&mut self.session, &key, page) {
            Step::Stay => {}
            Step::Close => self.close_rule_list(),
            Step::Run => {
                self.close_rule_list();
                self.run_index_action(Function::RunRules, false);
            }
            Step::Form(form) => self.open_rule_form(*form),
            Step::Ask(prompt) => self.prompt = Some(prompt),
        }
    }

    /// Back to the index, or to the compose menu when a draft waits
    /// there: the palette opens the list from it too.
    fn close_rule_list(&mut self) {
        self.mode = Mode::Index;
        if self.session.draft().is_some() {
            self.open_compose_menu();
        }
    }

    /// A rule saved: over the list, it is read again, the cursor on
    /// that rule.
    pub(super) fn rule_saved(&mut self) {
        let page = self.view_size.rows;
        if let Mode::RuleList { list } = &mut self.mode {
            list.reload_saved(&self.session, page);
        }
    }

    /// `d`'s question answered with a yes.
    pub(super) fn delete_rule(&mut self, at: usize, rule: &Rule) {
        let page = self.view_size.rows;
        if let Mode::RuleList { list } = &mut self.mode {
            list.delete(&mut self.session, at, rule, page);
        }
    }

    /// A click on a rule's row selects it, and a double click edits
    /// it, as Enter does.
    pub(crate) fn click_rule(&mut self, index: usize, double: bool) {
        if self.prompt_first() {
            return;
        }
        if let Mode::RuleList { list } = &mut self.mode {
            list.select(index);
        }
        if double {
            self.click("<enter>");
        }
    }
}
