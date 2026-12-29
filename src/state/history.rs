//! Bounded undo/redo history with command coalescing for continuous slider
//! drags. The stack stores `(ScenePreset, base_iterations)` snapshots; camera
//! motion is excluded by `ScenePreset::content_view` before recording.

use std::ops::{Deref, DerefMut};

/// Maximum stored parameter snapshots. Matches the historical limit of 80.
pub const HISTORY_LIMIT: usize = 80;

/// Bounded snapshot stack. `Deref` to `Vec<T>` keeps the existing UI code
/// (`history.len()`, `history[idx]`) working while all mutations go through
/// the bounded helpers below.
#[derive(Clone, Debug, PartialEq)]
pub struct History<T> {
    entries: Vec<T>,
    limit: usize,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self::new(HISTORY_LIMIT)
    }
}

impl<T> History<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            entries: Vec::new(),
            limit: limit.max(1),
        }
    }

    pub fn from_vec(entries: Vec<T>) -> Self {
        let mut h = Self::new(HISTORY_LIMIT);
        h.entries = entries;
        h.trim();
        h
    }

    pub fn capacity_limit(&self) -> usize {
        self.limit
    }

    fn trim(&mut self) {
        while self.entries.len() > self.limit {
            self.entries.remove(0);
        }
    }
}

impl<T: PartialEq> History<T> {
    /// Record `value` at the current position, dropping any redo branch.
    /// Returns `true` when a new entry was pushed. `index` is the active
    /// position and is clamped to the new stack.
    pub fn record(&mut self, value: T, index: &mut usize) -> bool {
        if self.entries.is_empty() {
            self.entries.push(value);
            *index = 0;
            return true;
        }
        *index = (*index).min(self.entries.len() - 1);
        if self.entries[*index] == value {
            return false;
        }
        self.entries.truncate(*index + 1);
        self.entries.push(value);
        self.trim();
        *index = self.entries.len() - 1;
        true
    }

    /// Replace the whole stack with a single entry (world load, reset, AI
    /// undo baseline). `index` becomes 0.
    pub fn reset(&mut self, value: T, index: &mut usize) {
        self.entries.clear();
        self.entries.push(value);
        *index = 0;
    }

    /// Coalesce a continuous slider drag: update the top entry in place
    /// without adding a new undo step. Returns `false` when there is no entry
    /// to update.
    pub fn coalesce_top(&mut self, value: T) -> bool {
        if let Some(top) = self.entries.last_mut() {
            *top = value;
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self, index: usize) -> bool {
        index > 0 && index < self.entries.len()
    }

    pub fn can_redo(&self, index: usize) -> bool {
        !self.entries.is_empty() && index + 1 < self.entries.len()
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        self.entries.get(index)
    }
}

impl<T> Deref for History<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.entries
    }
}

impl<T> DerefMut for History<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_bounded_and_drops_redo_branch() {
        let mut h = History::new(3);
        let mut idx = 0usize;
        for v in 0..5 {
            h.record(v, &mut idx);
        }
        assert_eq!(h.len(), 3);
        assert_eq!(*h.get(idx).unwrap(), 4);
        idx = 1;
        h.record(99, &mut idx);
        assert_eq!(h.to_vec(), vec![2, 3, 99]);
        assert_eq!(idx, 2);
        assert!(!h.record(99, &mut idx));
    }

    #[test]
    fn coalescing_updates_top_without_growing() {
        let mut h = History::new(8);
        let mut idx = 0usize;
        h.record(1, &mut idx);
        h.record(2, &mut idx);
        assert!(h.coalesce_top(25));
        assert_eq!(h.len(), 2);
        assert_eq!(h[idx], 25);
    }
}
