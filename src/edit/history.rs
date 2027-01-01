//! Rückgängig und Wiederholen, ganze Stände statt einzelner Befehle.

use super::Edits;

pub struct History {
    steps: Vec<Edits>,
    at: usize,
}

impl History {
    pub fn new(start: Edits) -> History {
        History {
            steps: vec![start],
            at: 0,
        }
    }

    pub fn current(&self) -> &Edits {
        &self.steps[self.at]
    }

    /// `false`, wenn der Stand gleich blieb; dann entsteht kein Schritt.
    pub fn push(&mut self, edits: Edits) -> bool {
        if edits == self.steps[self.at] {
            return false;
        }
        self.steps.truncate(self.at + 1);
        self.steps.push(edits);
        self.at += 1;
        true
    }

    /// Setzt den aktuellen Stand neu, ohne dass ein Schritt entsteht.
    pub fn replace(&mut self, edits: Edits) {
        self.steps[self.at] = edits;
    }

    pub fn undo(&mut self) -> bool {
        if self.at == 0 {
            return false;
        }
        self.at -= 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.at + 1 >= self.steps.len() {
            return false;
        }
        self.at += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::PixelRect;

    fn state(w: u32) -> Edits {
        Edits {
            crop: Some(PixelRect {
                x: 0,
                y: 0,
                w,
                h: 10,
            }),
            objects: vec![],
        }
    }

    #[test]
    fn undo_and_redo_walk_the_steps() {
        let mut h = History::new(Edits::default());
        assert!(h.push(state(1)));
        assert!(h.push(state(2)));
        assert!(h.undo());
        assert_eq!(h.current(), &state(1));
        assert!(h.undo());
        assert_eq!(h.current(), &Edits::default());
        assert!(!h.undo());
        assert!(h.redo());
        assert!(h.redo());
        assert_eq!(h.current(), &state(2));
        assert!(!h.redo());
    }

    #[test]
    fn new_step_drops_redo() {
        let mut h = History::new(Edits::default());
        h.push(state(1));
        h.push(state(2));
        h.undo();
        assert!(h.push(state(3)));
        assert!(!h.redo());
        assert_eq!(h.current(), &state(3));
        h.undo();
        assert_eq!(h.current(), &state(1));
    }

    #[test]
    fn replacing_is_no_step_and_keeps_redo() {
        let mut h = History::new(Edits::default());
        h.push(state(1));
        h.push(state(2));
        h.undo();
        h.replace(state(4));
        assert_eq!(h.current(), &state(4));
        assert!(h.redo());
        assert_eq!(h.current(), &state(2));
        h.undo();
        h.undo();
        assert_eq!(h.current(), &Edits::default());
    }

    #[test]
    fn same_state_is_no_step() {
        let mut h = History::new(state(1));
        assert!(!h.push(state(1)));
        assert!(!h.undo());
        h.push(state(2));
        h.undo();
        // Gleicher Stand wie der aktuelle lässt das Wiederholen bestehen.
        assert!(!h.push(state(1)));
        assert!(h.redo());
    }
}
