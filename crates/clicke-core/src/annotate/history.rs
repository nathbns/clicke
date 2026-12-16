//! Undo and redo for the annotations (`AnnotationHistory.swift`): snapshots of the object list.
//!
//! A change is a transaction: `begin` remembers the objects before it, `commit` records it as one
//! step if anything changed. A drag, a typed text or a burst of `[` presses is one step.

use super::object::AnnotationObject;

#[derive(Clone, Debug)]
pub struct AnnotationHistory {
    undo_stack: Vec<Vec<AnnotationObject>>,
    redo_stack: Vec<Vec<AnnotationObject>>,
    /// The objects before the transaction in progress.
    pending: Option<Vec<AnnotationObject>>,
    limit: usize,
}

impl Default for AnnotationHistory {
    fn default() -> Self { AnnotationHistory::new(200) }
}

impl AnnotationHistory {
    pub fn new(limit: usize) -> AnnotationHistory { AnnotationHistory { undo_stack: Vec::new(), redo_stack: Vec::new(), pending: None, limit: limit.max(1) } }

    pub fn can_undo(&self) -> bool { !self.undo_stack.is_empty() || self.pending.is_some() }
    pub fn can_redo(&self) -> bool { !self.redo_stack.is_empty() }
    pub fn is_in_transaction(&self) -> bool { self.pending.is_some() }
    pub fn undo_count(&self) -> usize { self.undo_stack.len() }

    /// Starts a transaction (only the first call counts until `commit`).
    pub fn begin(&mut self, current: &[AnnotationObject]) {
        if self.pending.is_none() {
            self.pending = Some(current.to_vec());
        }
    }

    /// Ends the transaction. `true` if a step was recorded.
    pub fn commit(&mut self, current: &[AnnotationObject]) -> bool {
        let Some(start) = self.pending.take() else { return false };
        if start == current {
            return false;
        }
        self.undo_stack.push(start);
        if self.undo_stack.len() > self.limit {
            let excess = self.undo_stack.len() - self.limit;
            self.undo_stack.drain(..excess);
        }
        self.redo_stack.clear();
        true
    }

    /// Drops the transaction in progress without recording it, and returns the objects from
    /// before it (to restore them).
    pub fn cancel(&mut self) -> Option<Vec<AnnotationObject>> { self.pending.take() }

    /// Records a finished change in one go.
    pub fn record(&mut self, before: &[AnnotationObject], after: &[AnnotationObject]) {
        self.begin(before);
        self.commit(after);
    }

    /// The objects to show after undoing, or `None` when there's nothing to undo.
    pub fn undo(&mut self, current: &[AnnotationObject]) -> Option<Vec<AnnotationObject>> {
        self.commit(current);
        let previous = self.undo_stack.pop()?;
        self.redo_stack.push(current.to_vec());
        Some(previous)
    }

    /// The objects to show after redoing, or `None` when there's nothing to redo.
    pub fn redo(&mut self, current: &[AnnotationObject]) -> Option<Vec<AnnotationObject>> {
        self.commit(current);
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.to_vec());
        Some(next)
    }
}
