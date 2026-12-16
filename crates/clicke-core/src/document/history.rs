//! Snapshot-based undo / redo (`EditorHistory.swift`).
//!
//! Changes are coalesced into *transactions*: the state before the first change is remembered,
//! and the transaction is committed when the editing burst ends (a slider or a drag is released,
//! or no change happened for a short moment). Dragging a slider therefore produces one undo step.
//!
//! The history is bounded by its number of steps and by the memory of the bitmaps only it keeps
//! alive (each pixel edit replaces a layer's bitmap, and the previous one stays undoable).

use std::collections::HashSet;

/// An undoable state.
pub trait Snapshot: Clone + PartialEq {
    /// The bitmaps it shows: `(image id, bytes)`. Images shared by several snapshots count once.
    fn images(&self) -> Vec<(u64, usize)>;
}

#[derive(Clone, Debug)]
pub struct EditorHistory<S> {
    undo_stack: Vec<S>,
    redo_stack: Vec<S>,
    /// State before the transaction in progress.
    pending_start: Option<S>,
    limit: usize,
    byte_limit: usize,
}

impl<S: Snapshot> Default for EditorHistory<S> {
    fn default() -> Self { EditorHistory::new() }
}

impl<S: Snapshot> EditorHistory<S> {
    pub const LIMIT: usize = 60;
    pub const BYTE_LIMIT: usize = 512 * 1024 * 1024;

    pub fn new() -> Self { Self::with_limits(Self::LIMIT, Self::BYTE_LIMIT) }

    pub fn with_limits(limit: usize, byte_limit: usize) -> Self {
        EditorHistory { undo_stack: Vec::new(), redo_stack: Vec::new(), pending_start: None, limit, byte_limit }
    }

    pub fn can_undo(&self) -> bool { self.pending_start.is_some() || !self.undo_stack.is_empty() }

    pub fn can_redo(&self) -> bool { !self.redo_stack.is_empty() }

    /// Number of undo steps (for tests and diagnostics).
    pub fn undo_count(&self) -> usize { self.undo_stack.len() }

    /// Whether a transaction is in progress.
    pub fn is_pending(&self) -> bool { self.pending_start.is_some() }

    /// Records the state before a change (only the first change of a transaction matters).
    pub fn will_change(&mut self, snapshot: &S) {
        if self.pending_start.is_none() {
            self.pending_start = Some(snapshot.clone());
        }
    }

    /// Ends the transaction in progress. Returns `true` if an undo step was added.
    pub fn commit(&mut self, current: &S) -> bool {
        let Some(start) = self.pending_start.take() else { return false };
        if start == *current {
            return false;
        }
        self.undo_stack.push(start);
        if self.undo_stack.len() > self.limit {
            let excess = self.undo_stack.len() - self.limit;
            self.undo_stack.drain(..excess);
        }
        self.redo_stack.clear();
        self.trim_to_byte_limit(current);
        true
    }

    /// Drops the oldest steps while the bitmaps that only the history references exceed the limit.
    fn trim_to_byte_limit(&mut self, current: &S) {
        while !self.undo_stack.is_empty() && self.retained_bytes(current) > self.byte_limit {
            self.undo_stack.remove(0);
        }
    }

    fn retained_bytes(&self, current: &S) -> usize {
        let mut seen: HashSet<u64> = current.images().into_iter().map(|(id, _)| id).collect();
        let mut bytes = 0;
        for snapshot in self.undo_stack.iter().chain(&self.redo_stack) {
            for (id, size) in snapshot.images() {
                if seen.insert(id) {
                    bytes += size;
                }
            }
        }
        bytes
    }

    /// Returns the state to restore, or `None` if there's nothing to undo.
    pub fn undo(&mut self, current: &S) -> Option<S> {
        self.commit(current);
        let previous = self.undo_stack.pop()?;
        self.redo_stack.push(current.clone());
        Some(previous)
    }

    /// Returns the state to restore, or `None` if there's nothing to redo.
    pub fn redo(&mut self, current: &S) -> Option<S> {
        self.commit(current);
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.clone());
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value, plus the images it holds.
    #[derive(Clone, Debug, PartialEq)]
    struct S(i32, Vec<(u64, usize)>);

    impl Snapshot for S {
        fn images(&self) -> Vec<(u64, usize)> { self.1.clone() }
    }

    fn s(v: i32) -> S { S(v, vec![]) }

    #[test]
    fn transactions_coalesce() {
        let mut h = EditorHistory::new();
        h.will_change(&s(0));
        h.will_change(&s(1));
        assert!(h.can_undo());
        assert!(h.commit(&s(2)));
        assert_eq!(h.undo_count(), 1);
        // A transaction that ends where it started adds nothing.
        h.will_change(&s(2));
        assert!(!h.commit(&s(2)));
        assert_eq!(h.undo(&s(2)), Some(s(0)));
        assert!(h.can_redo());
        assert_eq!(h.redo(&s(0)), Some(s(2)));
        assert_eq!(h.redo(&s(2)), None);
    }

    #[test]
    fn undo_commits_the_pending_change_first() {
        let mut h = EditorHistory::new();
        h.will_change(&s(0));
        assert_eq!(h.undo(&s(5)), Some(s(0)));
        assert_eq!(h.redo(&s(0)), Some(s(5)));
    }

    #[test]
    fn a_new_change_clears_redo() {
        let mut h = EditorHistory::new();
        h.will_change(&s(0));
        h.commit(&s(1));
        h.undo(&s(1));
        h.will_change(&s(0));
        h.commit(&s(3));
        assert!(!h.can_redo());
    }

    #[test]
    fn bounded_by_steps_and_bytes() {
        let mut h = EditorHistory::with_limits(3, 100);
        for v in 0..10 {
            h.will_change(&s(v));
            h.commit(&s(v + 1));
        }
        assert_eq!(h.undo_count(), 3);

        let mut h = EditorHistory::with_limits(60, 100);
        // Each step held a 60-byte image that the current state no longer shows.
        for v in 0..4u64 {
            h.will_change(&S(v as i32, vec![(v, 60)]));
            h.commit(&S(v as i32 + 1, vec![(99, 1000)]));
        }
        assert_eq!(h.undo_count(), 1);
    }
}
