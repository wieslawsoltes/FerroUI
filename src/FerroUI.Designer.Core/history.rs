use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Metadata describing a single entry in [`SourceHistory`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntryInfo {
    /// Monotonic transaction sequence assigned when this entry was committed.
    pub sequence: u64,
    /// Human-readable operation label.
    pub label: String,
}

#[derive(Clone)]
struct Entry<T> {
    sequence: u64,
    label: String,
    before: T,
    after: T,
}

/// Bounded undo and redo for immutable authored source snapshots.
#[derive(Clone)]
pub struct SourceHistory<T> {
    undo: VecDeque<Entry<T>>,
    redo: VecDeque<Entry<T>>,
    limit: usize,
    next_sequence: u64,
}

impl<T> Default for SourceHistory<T> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            limit: 256,
            next_sequence: 1,
        }
    }
}

impl<T: Clone> SourceHistory<T> {
    pub fn without_entries(&self) -> Self {
        Self {
            limit: self.limit,
            next_sequence: self.next_sequence,
            ..Self::default()
        }
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        trim(&mut self.undo, limit);
        trim(&mut self.redo, limit);
    }

    pub fn undo_count(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_count(&self) -> usize {
        self.redo.len()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|entry| entry.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.back().map(|entry| entry.label.as_str())
    }

    /// Undo stack ordered most-recent-first (index `0` is the next entry `undo()` will revert).
    pub fn undo_entries(&self) -> Vec<HistoryEntryInfo> {
        self.undo
            .iter()
            .rev()
            .map(|entry| HistoryEntryInfo {
                sequence: entry.sequence,
                label: entry.label.clone(),
            })
            .collect()
    }

    /// Redo stack ordered next-to-redo-first (index `0` is the next entry `redo()` will reapply).
    pub fn redo_entries(&self) -> Vec<HistoryEntryInfo> {
        self.redo
            .iter()
            .rev()
            .map(|entry| HistoryEntryInfo {
                sequence: entry.sequence,
                label: entry.label.clone(),
            })
            .collect()
    }

    /// Iterate undo entries most-recent-first with their before/after snapshots.
    pub fn undo_items(&self) -> impl Iterator<Item = (u64, &str, &T, &T)> {
        self.undo
            .iter()
            .rev()
            .map(|entry| (entry.sequence, entry.label.as_str(), &entry.before, &entry.after))
    }

    /// Iterate redo entries next-to-redo-first with their before/after snapshots.
    pub fn redo_items(&self) -> impl Iterator<Item = (u64, &str, &T, &T)> {
        self.redo
            .iter()
            .rev()
            .map(|entry| (entry.sequence, entry.label.as_str(), &entry.before, &entry.after))
    }

    pub fn commit(&mut self, label: String, before: T, after: T) {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.saturating_add(1);
        if self.limit > 0 {
            self.undo.push_back(Entry {
                sequence,
                label,
                before,
                after,
            });
            trim(&mut self.undo, self.limit);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> Option<(String, T)> {
        let entry = self.undo.pop_back()?;
        let result = (format!("Undo {}", entry.label), entry.before.clone());
        self.redo.push_back(entry);
        trim(&mut self.redo, self.limit);
        Some(result)
    }

    pub fn redo(&mut self) -> Option<(String, T)> {
        let entry = self.redo.pop_back()?;
        let result = (format!("Redo {}", entry.label), entry.after.clone());
        self.undo.push_back(entry);
        trim(&mut self.undo, self.limit);
        Some(result)
    }
}

fn trim<T>(history: &mut VecDeque<T>, limit: usize) {
    if history.len() > limit {
        history.drain(..history.len() - limit);
    }
}
