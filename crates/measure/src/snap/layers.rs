//! Which of what is drawn is on a layer that is switched off.
use pdfcraft_content::Op;
use pdfcraft_cos::{Dict, Document, ObjRef, Object};
use pdfcraft_model::layers::hides;
use std::collections::{HashMap, HashSet};

/// The most marked blocks inside one another that are kept apart.
const MOST_OPEN: usize = 4096;

/// The marked-content blocks and forms open at a point of a page's content.
pub(super) struct Layers<'a> {
    doc: &'a Document,
    off: HashSet<ObjRef>,
    /// Per open block: whether it, or one round it, is hidden.
    open: Vec<bool>,
    /// Blocks opened past the most kept.
    more: usize,
    known: HashMap<ObjRef, bool>,
}
impl<'a> Layers<'a> {
    pub fn new(doc: &'a Document, off: HashSet<ObjRef>) -> Self {
        Self { doc, off, open: Vec::new(), more: 0, known: HashMap::new() }
    }
    pub fn hidden(&self) -> bool {
        self.open.last().copied().unwrap_or(false)
    }
    /// Follow an operator that opens or closes a block; any other does nothing.
    pub fn follow(&mut self, op: &str, given: &Op, resources: &Dict) {
        match op {
            // Nothing is hidden while every layer is on.
            _ if self.off.is_empty() => {}
            "BDC" | "BMC" => {
                let of = (op == "BDC" && given.name_back(1) == Some(b"OC")).then(|| given.back(0)).flatten();
                let hides = match of {
                    Some(Object::Name(n)) => {
                        let all = resources.get(b"Properties").map(|o| self.doc.resolve(o));
                        let layer = all.as_ref().and_then(|o| o.as_dict()).and_then(|d| d.get(n)).cloned();
                        layer.is_some_and(|o| self.hides(&o))
                    }
                    Some(o) => self.hides(o),
                    None => false,
                };
                self.push(hides);
            }
            "EMC" => self.pop(),
            _ => {}
        }
    }
    /// Go into the form `dict`. What to give [`Self::leave`].
    pub fn enter(&mut self, dict: &Dict) -> (usize, usize) {
        let before = (self.open.len(), self.more);
        if !self.off.is_empty() {
            let hides = dict.get(b"OC").is_some_and(|o| self.hides(o));
            self.push(hides);
        }
        before
    }
    /// Come out of a form, whatever it left open.
    pub fn leave(&mut self, (open, more): (usize, usize)) {
        self.open.truncate(open);
        self.more = more;
    }
    fn push(&mut self, hides: bool) {
        if self.open.len() < MOST_OPEN {
            self.open.push(self.hidden() || hides);
        } else {
            self.more = self.more.saturating_add(1);
        }
    }
    fn pop(&mut self) {
        match self.more.checked_sub(1) {
            Some(less) => self.more = less,
            None => {
                self.open.pop();
            }
        }
    }
    fn hides(&mut self, o: &Object) -> bool {
        let Some(r) = o.as_ref() else { return hides(self.doc, &self.off, o) };
        if let Some(known) = self.known.get(&r) {
            return *known;
        }
        let hidden = hides(self.doc, &self.off, o);
        self.known.insert(r, hidden);
        hidden
    }
}
