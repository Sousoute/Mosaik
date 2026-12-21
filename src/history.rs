//! Toute modification du projet passe par `edit` : annulation et sauvegarde en découlent.
use crate::model::Project;

#[derive(Default)]
pub struct History {
    now: Project,
    past: Vec<Project>,
    future: Vec<Project>,
    /// Augmente à chaque changement ; sert à savoir ce qui reste à enregistrer.
    pub revision: u64,
}

impl History {
    pub fn new(p: Project) -> Self {
        Self { now: p, ..Default::default() }
    }
    pub fn get(&self) -> &Project {
        &self.now
    }
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Project) -> R) -> R {
        // Copie peu coûteuse : les photos sont partagées (Arc).
        let before = self.now.clone();
        let r = f(&mut self.now);
        if self.now != before {
            self.past.push(before);
            if self.past.len() > 200 {
                self.past.remove(0);
            }
            self.future.clear();
            self.revision += 1;
        }
        r
    }
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(p) = self.past.pop() {
            self.future.push(std::mem::replace(&mut self.now, p));
            self.revision += 1;
        }
    }
    pub fn redo(&mut self) {
        if let Some(p) = self.future.pop() {
            self.past.push(std::mem::replace(&mut self.now, p));
            self.revision += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn annuler_retablir() {
        let mut h = History::default();
        h.edit(|p| p.add_level("3e", 1, 28));
        h.edit(|_| ());
        assert_eq!(h.revision, 1);
        h.undo();
        assert!(h.get().levels.is_empty() && !h.can_undo());
        h.redo();
        assert_eq!(h.get().levels.len(), 1);
        h.undo();
        h.edit(|p| p.add_level("4e", 1, 28));
        assert!(!h.can_redo());
    }
}
