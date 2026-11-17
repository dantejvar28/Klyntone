use crate::model::{Project, ProjectResult};

/// Snapshot-based undo/redo history.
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
    limit: usize,
    dirty: bool,
    saved_revision: u64,
    revision: u64,
}

impl ProjectHistory {
    pub fn new(project: Project) -> Self {
        Self {
            current: project,
            undo: Vec::new(),
            redo: Vec::new(),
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

    /// Applies an edit and records the previous state. If the closure returns
    /// an error, the project is left untouched.
    pub fn edit<F>(&mut self, label: impl Into<String>, f: F) -> ProjectResult<()>
    where
        F: FnOnce(&mut Project) -> ProjectResult<()>,
    {
        let previous = self.current.clone();
        let result = f(&mut self.current);
        match result {
            Ok(()) => {
                self.undo.push((label.into(), previous));
                if self.undo.len() > self.limit {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.revision += 1;
                self.dirty = true;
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
        self.revision = self.revision.wrapping_add(1);
        self.saved_revision = self.revision;
        self.dirty = false;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|(label, _)| label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|(label, _)| label.as_str())
    }

    pub fn undo(&mut self) -> bool {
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
}
