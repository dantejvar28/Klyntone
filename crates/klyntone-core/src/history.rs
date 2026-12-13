use crate::model::{Project, ProjectResult};

/// Snapshot-based undo/redo history with optional grouped transactions.
///
/// Snapshotting the whole project is not the most memory efficient approach,
/// but it is simple, predictable and fast enough for projects with thousands
/// of clips.  It also makes every edit atomic from the point of view of the
/// audio engine: a new immutable snapshot is published after the edit.
#[derive(Debug)]
pub struct ProjectHistory {
    current: Project,
    undo: Vec<(String, Project)>,
    redo: Vec<(String, Project)>,
    transactions: Vec<Transaction>,
    limit: usize,
    dirty: bool,
    saved_revision: u64,
    revision: u64,
}

#[derive(Debug)]
struct Transaction {
    label: String,
    snapshot: Project,
    revision: u64,
    saved_redo: Vec<(String, Project)>,
    had_edits: bool,
}

impl ProjectHistory {
    pub fn new(project: Project) -> Self {
        Self {
            current: project,
            undo: Vec::new(),
            redo: Vec::new(),
            transactions: Vec::new(),
            limit: 200,
            dirty: false,
            saved_revision: 0,
            revision: 0,
        }
    }

    pub fn project(&self) -> &Project {
        &self.current
    }

    pub fn project_mut(&mut self) -> &mut Project {
        &mut self.current
    }

    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.max(1);
        if self.undo.len() > self.limit {
            let excess = self.undo.len() - self.limit;
            self.undo.drain(0..excess);
        }
    }

    /// Starts a grouped undo transaction.
    ///
    /// Multiple [`Self::edit`] calls performed before [`Self::commit_transaction`]
    /// are collapsed into a single undo entry under `label`. Nested transactions
    /// are supported: committing an inner transaction merges into its parent,
    /// while [`Self::rollback_transaction`] restores the state captured when
    /// that transaction began.
    pub fn begin_transaction(&mut self, label: impl Into<String>) {
        let saved_redo = if self.transactions.is_empty() {
            std::mem::take(&mut self.redo)
        } else {
            Vec::new()
        };
        self.transactions.push(Transaction {
            label: label.into(),
            snapshot: self.current.clone(),
            revision: self.revision,
            saved_redo,
            had_edits: false,
        });
    }

    /// Commits the innermost active transaction.
    ///
    /// Returns `false` if no transaction is active. Empty transactions (with no
    /// successful [`Self::edit`] calls) do not push an entry onto the undo stack.
    pub fn commit_transaction(&mut self) -> bool {
        let Some(tx) = self.transactions.pop() else {
            return false;
        };
        if tx.had_edits {
            if let Some(parent) = self.transactions.last_mut() {
                parent.had_edits = true;
            } else {
                self.push_undo(tx.label, tx.snapshot);
            }
        } else if self.transactions.is_empty() {
            self.redo = tx.saved_redo;
        }
        true
    }

    /// Aborts the innermost active transaction and restores the pre-transaction
    /// project state, revision, dirty flag, and redo stack.
    ///
    /// Returns `false` if no transaction is active.
    pub fn rollback_transaction(&mut self) -> bool {
        let Some(tx) = self.transactions.pop() else {
            return false;
        };
        self.current = tx.snapshot;
        self.revision = tx.revision;
        self.dirty = self.revision != self.saved_revision;
        if self.transactions.is_empty() {
            self.redo = tx.saved_redo;
        }
        true
    }

    /// Runs `f` inside a grouped transaction, committing on `Ok` and rolling back
    /// on `Err`.
    pub fn transaction<F, T>(&mut self, label: impl Into<String>, f: F) -> ProjectResult<T>
    where
        F: FnOnce(&mut Self) -> ProjectResult<T>,
    {
        self.begin_transaction(label);
        match f(self) {
            Ok(value) => {
                self.commit_transaction();
                Ok(value)
            }
            Err(error) => {
                self.rollback_transaction();
                Err(error)
            }
        }
    }

    pub fn in_transaction(&self) -> bool {
        !self.transactions.is_empty()
    }

    pub fn transaction_depth(&self) -> usize {
        self.transactions.len()
    }

    fn push_undo(&mut self, label: String, previous: Project) {
        self.undo.push((label, previous));
        if self.undo.len() > self.limit {
            let excess = self.undo.len() - self.limit;
            self.undo.drain(0..excess);
        }
    }

    /// Applies an edit and records the previous state. If the closure returns
    /// an error, the project is left untouched.
    ///
    /// When a transaction is active, successful edits are batched until the
    /// outermost transaction commits.
    pub fn edit<F>(&mut self, label: impl Into<String>, f: F) -> ProjectResult<()>
    where
        F: FnOnce(&mut Project) -> ProjectResult<()>,
    {
        let previous = self.current.clone();
        let result = f(&mut self.current);
        match result {
            Ok(()) => {
                self.revision = self.revision.wrapping_add(1);
                self.dirty = self.revision != self.saved_revision;
                if let Some(tx) = self.transactions.last_mut() {
                    tx.had_edits = true;
                } else {
                    self.push_undo(label.into(), previous);
                    self.redo.clear();
                }
                Ok(())
            }
            Err(error) => {
                self.current = previous;
                Err(error)
            }
        }
    }

    /// Replaces the whole project, e.g. after loading a file. Resets history.
    pub fn replace(&mut self, project: Project) {
        self.current = project;
        self.undo.clear();
        self.redo.clear();
        self.transactions.clear();
        self.revision = self.revision.wrapping_add(1);
        self.saved_revision = self.revision;
        self.dirty = false;
    }

    pub fn can_undo(&self) -> bool {
        self.transactions.is_empty() && !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        self.transactions.is_empty() && !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|(label, _)| label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|(label, _)| label.as_str())
    }

    pub fn undo(&mut self) -> bool {
        if !self.transactions.is_empty() {
            return false;
        }
        let Some((label, previous)) = self.undo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.current, previous);
        self.redo.push((label, current));
        self.revision = self.revision.wrapping_add(1);
        self.dirty = self.revision != self.saved_revision;
        true
    }

    pub fn redo(&mut self) -> bool {
        if !self.transactions.is_empty() {
            return false;
        }
        let Some((label, next)) = self.redo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.current, next);
        self.undo.push((label, current));
        self.revision = self.revision.wrapping_add(1);
        self.dirty = self.revision != self.saved_revision;
        true
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
        self.dirty = false;
    }

    /// Marks the current state as dirty, e.g. after recovering an autosave.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.saved_revision = self.revision.wrapping_sub(1);
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, TrackKind};

    #[test]
    fn edit_undo_redo() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        history
            .edit("Add track", |p| {
                p.add_track(TrackKind::Audio, "Audio 1");
                Ok(())
            })
            .unwrap();
        assert_eq!(history.project().tracks.len(), 1);
        assert!(history.can_undo());
        assert!(history.is_dirty());

        assert!(history.undo());
        assert_eq!(history.project().tracks.len(), 0);
        assert!(history.can_redo());

        assert!(history.redo());
        assert_eq!(history.project().tracks.len(), 1);
    }

    #[test]
    fn failed_edit_does_not_change_state() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        let result = history.edit("Broken", |p| {
            p.add_track(TrackKind::Audio, "Temporary");
            Err(crate::model::ProjectError::InvalidEdit("nope"))
        });
        assert!(result.is_err());
        assert_eq!(history.project().tracks.len(), 0);
        assert!(!history.can_undo());
        assert!(!history.is_dirty());
    }

    #[test]
    fn mark_saved_clears_dirty() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        history
            .edit("Add track", |p| {
                p.add_track(TrackKind::Audio, "Audio 1");
                Ok(())
            })
            .unwrap();
        assert!(history.is_dirty());
        history.mark_saved();
        assert!(!history.is_dirty());
        history.undo();
        assert!(history.is_dirty());
    }

    #[test]
    fn grouped_transaction_collapses_edits_into_single_undo_redo() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        history.begin_transaction("Agent turn");
        assert!(history.in_transaction());
        assert_eq!(history.transaction_depth(), 1);

        history
            .edit("Add track 1", |p| {
                p.add_track(TrackKind::Audio, "Audio 1");
                Ok(())
            })
            .unwrap();
        history
            .edit("Add track 2", |p| {
                p.add_track(TrackKind::Instrument, "Synth");
                Ok(())
            })
            .unwrap();
        history
            .edit("Set tempo", |p| {
                p.tempo.bpm = 140.0;
                Ok(())
            })
            .unwrap();

        // While transaction is active, undo/redo are blocked.
        assert!(!history.can_undo());
        assert!(!history.undo());
        assert!(!history.can_redo());
        assert!(!history.redo());

        assert!(history.commit_transaction());
        assert!(!history.in_transaction());
        assert_eq!(history.transaction_depth(), 0);
        assert_eq!(history.undo_depth(), 1);
        assert_eq!(history.undo_label(), Some("Agent turn"));
        assert_eq!(history.project().tracks.len(), 2);
        assert_eq!(history.project().tempo.bpm, 140.0);

        // Single undo reverts all 3 edits.
        assert!(history.undo());
        assert_eq!(history.project().tracks.len(), 0);
        assert_eq!(history.project().tempo.bpm, 120.0);
        assert!(!history.can_undo());
        assert_eq!(history.redo_label(), Some("Agent turn"));

        // Single redo reapplies all 3 edits.
        assert!(history.redo());
        assert_eq!(history.project().tracks.len(), 2);
        assert_eq!(history.project().tempo.bpm, 140.0);
    }

    #[test]
    fn empty_transaction_does_not_push_undo_or_clear_redo() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        history
            .edit("Initial", |p| {
                p.add_track(TrackKind::Audio, "Audio 1");
                Ok(())
            })
            .unwrap();
        history.mark_saved();
        assert!(history.undo());
        assert!(history.can_redo());
        history.mark_saved();
        let rev_before = history.revision();

        history.begin_transaction("Empty");
        let _ = history.edit("Failing edit", |p| {
            p.add_track(TrackKind::Audio, "Temp");
            Err(crate::model::ProjectError::InvalidEdit("nope"))
        });
        assert!(history.commit_transaction());

        assert_eq!(history.revision(), rev_before);
        assert!(!history.is_dirty());
        assert_eq!(history.undo_depth(), 0);
        assert!(history.can_redo());
        assert_eq!(history.redo_label(), Some("Initial"));
    }

    #[test]
    fn rollback_transaction_restores_state_dirty_and_redo() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        history
            .edit("Step 1", |p| {
                p.add_track(TrackKind::Audio, "A");
                Ok(())
            })
            .unwrap();
        history
            .edit("Step 2", |p| {
                p.add_track(TrackKind::Audio, "B");
                Ok(())
            })
            .unwrap();
        assert!(history.undo());
        history.mark_saved();
        let saved_rev = history.revision();

        history.begin_transaction("Bad turn");
        history
            .edit("Mutate", |p| {
                p.add_track(TrackKind::Audio, "C");
                p.tempo.bpm = 90.0;
                Ok(())
            })
            .unwrap();
        assert!(history.is_dirty());
        assert_eq!(history.project().tracks.len(), 2);

        assert!(history.rollback_transaction());
        assert!(!history.in_transaction());
        assert_eq!(history.project().tracks.len(), 1);
        assert_eq!(history.project().tempo.bpm, 120.0);
        assert_eq!(history.revision(), saved_rev);
        assert!(!history.is_dirty());
        assert_eq!(history.undo_depth(), 1);
        assert!(history.can_redo());
        assert_eq!(history.redo_label(), Some("Step 2"));
    }

    #[test]
    fn nested_transactions_commit_and_rollback_correctly() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));

        // Inner commit + outer commit -> single undo entry with outer label.
        history.begin_transaction("Outer");
        history
            .edit("Outer 1", |p| {
                p.add_track(TrackKind::Audio, "OuterTrack");
                Ok(())
            })
            .unwrap();
        history.begin_transaction("Inner");
        assert_eq!(history.transaction_depth(), 2);
        history
            .edit("Inner 1", |p| {
                p.add_track(TrackKind::Instrument, "InnerTrack");
                Ok(())
            })
            .unwrap();
        assert!(history.commit_transaction());
        assert_eq!(history.transaction_depth(), 1);
        assert_eq!(history.undo_depth(), 0);
        assert!(history.commit_transaction());
        assert_eq!(history.undo_depth(), 1);
        assert_eq!(history.undo_label(), Some("Outer"));
        assert_eq!(history.project().tracks.len(), 2);

        // Inner rollback keeps outer edits; outer commit records only outer edits.
        history.begin_transaction("Outer 2");
        history
            .edit("Keep", |p| {
                p.tempo.bpm = 150.0;
                Ok(())
            })
            .unwrap();
        history.begin_transaction("Inner fail");
        history
            .edit("Discard", |p| {
                p.tempo.bpm = 60.0;
                p.add_track(TrackKind::Bus, "DiscardedBus");
                Ok(())
            })
            .unwrap();
        assert!(history.rollback_transaction());
        assert_eq!(history.project().tempo.bpm, 150.0);
        assert_eq!(history.project().tracks.len(), 2);
        assert!(history.commit_transaction());
        assert_eq!(history.undo_depth(), 2);
        assert_eq!(history.undo_label(), Some("Outer 2"));

        // Inner commit followed by outer rollback discards everything in outer.
        history.begin_transaction("Outer abort");
        history.begin_transaction("Inner ok");
        history
            .edit("Mutate", |p| {
                p.add_track(TrackKind::Bus, "TempBus");
                Ok(())
            })
            .unwrap();
        assert!(history.commit_transaction());
        assert_eq!(history.project().tracks.len(), 3);
        assert!(history.rollback_transaction());
        assert_eq!(history.project().tracks.len(), 2);
        assert_eq!(history.undo_depth(), 2);
    }

    #[test]
    fn commit_or_rollback_without_active_transaction_returns_false() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        assert!(!history.in_transaction());
        assert!(!history.commit_transaction());
        assert!(!history.rollback_transaction());
    }

    #[test]
    fn closure_transaction_commits_on_ok_and_rolls_back_on_err() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        let ok_res = history.transaction("Batch", |h| {
            h.edit("A", |p| {
                p.add_track(TrackKind::Audio, "A");
                Ok(())
            })?;
            h.edit("B", |p| {
                p.add_track(TrackKind::Audio, "B");
                Ok(())
            })?;
            Ok(42)
        });
        assert_eq!(ok_res.unwrap(), 42);
        assert_eq!(history.project().tracks.len(), 2);
        assert_eq!(history.undo_depth(), 1);
        assert_eq!(history.undo_label(), Some("Batch"));

        let err_res: ProjectResult<()> = history.transaction("Failing batch", |h| {
            h.edit("C", |p| {
                p.add_track(TrackKind::Audio, "C");
                Ok(())
            })?;
            Err(crate::model::ProjectError::InvalidEdit("boom"))
        });
        assert!(err_res.is_err());
        assert!(!history.in_transaction());
        assert_eq!(history.project().tracks.len(), 2);
        assert_eq!(history.undo_depth(), 1);
    }

    #[test]
    fn transaction_respects_undo_limit() {
        let mut history = ProjectHistory::new(Project::new("test", 48_000));
        history.set_limit(2);
        for i in 0..3 {
            history
                .transaction(format!("Tx {i}"), |h| {
                    h.edit("Edit", |p| {
                        p.tempo.bpm = 100.0 + i as f64;
                        Ok(())
                    })
                })
                .unwrap();
        }
        assert_eq!(history.undo_depth(), 2);
        assert_eq!(history.undo_label(), Some("Tx 2"));
    }
}
