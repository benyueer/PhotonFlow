use super::document::{AdjustmentStack, Exposure, WhiteBalance, Curves, Hsl};

/// Command-based undo (like Lightroom), not snapshot-based.
/// Each action describes what changed, enabling memory-efficient undo.
#[derive(Debug, Clone)]
pub enum HistoryAction {
    SetExposure(Option<Exposure>),      // New value that was applied
    SetWhiteBalance(Option<WhiteBalance>),
    SetCurves(Option<Curves>),
    SetHsl(Option<Hsl>),
}

pub struct History {
    actions: Vec<HistoryAction>,
    previous: Vec<HistoryAction>,  // Previous values for undo
    descriptions: Vec<String>,
    cursor: usize,
}

impl History {
    pub fn new() -> Self {
        Self {
            actions: Vec::new(),
            previous: Vec::new(),
            descriptions: Vec::new(),
            cursor: 0,
        }
    }

    /// Record an action and apply it to the stack
    pub fn push(&mut self, action: HistoryAction, description: String, stack: &mut AdjustmentStack) {
        // Truncate any redo entries
        self.actions.truncate(self.cursor);
        self.previous.truncate(self.cursor);
        self.descriptions.truncate(self.cursor);

        // Capture previous value for undo
        let prev = match &action {
            HistoryAction::SetExposure(_) => HistoryAction::SetExposure(stack.exposure.clone()),
            HistoryAction::SetWhiteBalance(_) => HistoryAction::SetWhiteBalance(stack.white_balance.clone()),
            HistoryAction::SetCurves(_) => HistoryAction::SetCurves(stack.curves.clone()),
            HistoryAction::SetHsl(_) => HistoryAction::SetHsl(stack.hsl.clone()),
        };

        // Apply the action (forward)
        Self::apply_action(&action, stack);

        // Store for undo/redo
        self.actions.push(action);
        self.previous.push(prev);
        self.descriptions.push(description);
        self.cursor = self.actions.len();
    }

    /// Undo the last action
    pub fn undo(&mut self, stack: &mut AdjustmentStack) -> bool {
        if self.cursor > 0 {
            self.cursor -= 1;
            let prev = &self.previous[self.cursor];
            // Restore the previous value
            Self::apply_action(prev, stack);
            true
        } else {
            false
        }
    }

    /// Redo the next action
    pub fn redo(&mut self, stack: &mut AdjustmentStack) -> bool {
        if self.cursor < self.actions.len() {
            let action = &self.actions[self.cursor];
            Self::apply_action(action, stack);
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool { self.cursor > 0 }
    pub fn can_redo(&self) -> bool { self.cursor < self.actions.len() }

    fn apply_action(action: &HistoryAction, stack: &mut AdjustmentStack) {
        match action {
            HistoryAction::SetExposure(Some(exp)) => stack.set_exposure(exp.clone()),
            HistoryAction::SetExposure(None) => stack.exposure = None,
            HistoryAction::SetWhiteBalance(Some(wb)) => stack.set_white_balance(wb.clone()),
            HistoryAction::SetWhiteBalance(None) => stack.white_balance = None,
            HistoryAction::SetCurves(Some(c)) => stack.set_curves(c.clone()),
            HistoryAction::SetCurves(None) => stack.curves = None,
            HistoryAction::SetHsl(Some(h)) => stack.set_hsl(h.clone()),
            HistoryAction::SetHsl(None) => stack.hsl = None,
        }
    }
}
