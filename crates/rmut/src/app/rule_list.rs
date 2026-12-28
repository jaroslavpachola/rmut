//! The list of the saved rules (`rules`): the shared model's keys, and
//! the way back to it from the prompts a rule is made with.

use rmut_core::rules::Rule;
use rmut_front::rule_list::{RuleList, Step};

use super::*;

impl App {
    pub(super) fn open_rule_list(&mut self) {
        self.mode = Mode::RuleList {
            list: Box::new(RuleList::open(&self.session)),
        };
    }

    pub(super) fn handle_rule_list_key(&mut self, key: KeyEvent, page: usize) {
        let Mode::RuleList { list } = &mut self.mode else {
            return;
        };
        match list.key(&mut self.session, &key, page) {
            Step::Stay => {}
            Step::Close => self.mode = Mode::Index,
            Step::Run => {
                self.mode = Mode::Index;
                self.run_index_action(Function::RunRules, false, page);
            }
            // The list stays up behind the prompts.
            Step::Form(form) => {
                self.prompt = Some(form.start());
                self.run_requests_quietly();
            }
            Step::Ask(prompt) => self.prompt = Some(prompt),
        }
    }

    /// The last of a rule's prompts answered: over the list, it is
    /// read again, the cursor on the rule saved.
    pub(super) fn rule_prompts_done(&mut self) {
        let page = self.view_size.rows;
        if self.prompt.is_none()
            && let Mode::RuleList { list } = &mut self.mode
        {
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
}
