//! How much looking a search may do. Counting steps rather than time gives the same answer on every machine.
use std::cell::Cell;
use std::rc::Rc;

/// What is left of a search's steps, shared by all that take part in it.
#[derive(Clone, Default)]
pub(super) struct Steps(Rc<Cell<u64>>);
impl Steps {
    pub fn new(most: u64) -> Self {
        Self(Rc::new(Cell::new(most)))
    }
    /// Use up `n` steps. False once they have run out: whoever asks then stops looking.
    pub fn take(&self, n: usize) -> bool {
        let left = self.0.get().saturating_sub(n as u64);
        self.0.set(left);
        left > 0
    }
    pub fn spent(&self) -> bool {
        self.0.get() == 0
    }
}
