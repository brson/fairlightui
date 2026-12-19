//! The steps of drafted edits a [`Hosted`](crate::doc::Hosted) has made,
//! for undoing, redoing and reverting them.
//!
//! A step is the edits of one gesture: a slider dragged is one step however
//! many values it passed through, and consecutive edits of one literal are
//! folded into one edit. The history only says which edits to make; the
//! host makes them in its drafts.

use fairlightui_core::source::{Drafted, SourceEdit};

#[derive(Debug)]
pub struct History {
    steps: Vec<Vec<SourceEdit>>,
    /// How many of `steps` are made.
    applied: usize,
    /// How many were made when last committed, or `None` when a step that
    /// was is gone, undone and then replaced by a new one.
    committed: Option<usize>,
    /// Whether the last step made is still being added to.
    open: bool,
}

/// What a revert asks for.
#[derive(Debug, PartialEq)]
pub enum Revert {
    /// These edits, in order.
    Make(Vec<SourceEdit>),
    /// What was committed is no longer in the history: drop every draft.
    Discard,
}

impl Default for History {
    fn default() -> Self {
        History { steps: Vec::new(), applied: 0, committed: Some(0), open: false }
    }
}

impl History {
    /// `edit`, made, as part of the open step, or a new one.
    pub fn edit(&mut self, edit: SourceEdit) {
        if !self.open {
            self.steps.truncate(self.applied);
            if self.committed.is_some_and(|c| c > self.applied) {
                self.committed = None;
            }
            self.steps.push(Vec::new());
            self.applied += 1;
            self.open = true;
        }
        let step = self.steps.last_mut().expect("an open step");
        match step.last().and_then(|last| last.then(&edit)) {
            Some(folded) => *step.last_mut().expect("folded into it") = folded,
            None => step.push(edit),
        }
    }

    /// End the open step.
    pub fn close(&mut self) {
        self.open = false;
    }

    /// Forget the open step: the edits that take it back.
    pub fn abandon(&mut self) -> Vec<SourceEdit> {
        if !self.open {
            return Vec::new();
        }
        self.open = false;
        self.applied -= 1;
        undo(&self.steps.pop().expect("an open step"))
    }

    /// The edits that undo the last step made.
    pub fn undo(&mut self) -> Vec<SourceEdit> {
        self.open = false;
        if self.applied == 0 {
            return Vec::new();
        }
        self.applied -= 1;
        undo(&self.steps[self.applied])
    }

    /// The edits that redo the last step undone.
    pub fn redo(&mut self) -> Vec<SourceEdit> {
        self.open = false;
        let Some(step) = self.steps.get(self.applied) else { return Vec::new() };
        self.applied += 1;
        step.clone()
    }

    /// The edits that undo or redo to what was last committed.
    pub fn revert(&mut self) -> Revert {
        self.open = false;
        let Some(to) = self.committed else { return Revert::Discard };
        let mut edits = Vec::new();
        while self.applied > to {
            edits.extend(self.undo());
        }
        while self.applied < to {
            edits.extend(self.redo());
        }
        Revert::Make(edits)
    }

    /// What is made now is what is committed.
    pub fn committed(&mut self) {
        self.open = false;
        self.committed = Some(self.applied);
    }

    /// Forget every step: the drafts they were made in are gone.
    pub fn clear(&mut self) {
        *self = History::default();
    }

    pub fn state(&self) -> Drafted {
        Drafted {
            undo: self.applied > 0,
            redo: self.applied < self.steps.len(),
            // With the commit lost, every step made is from a source no longer
            // reachable, and there is at least one.
            uncommitted: match self.committed {
                Some(c) => c.abs_diff(self.applied),
                None => self.applied.max(1),
            },
            disk: false,
        }
    }
}

/// The edits that undo `step`: each one's inverse, last first.
fn undo(step: &[SourceEdit]) -> Vec<SourceEdit> {
    step.iter().rev().map(SourceEdit::inverse).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A text and the edits made on it, for checking what a history asks
    /// for by making it.
    struct Text(String);

    impl Text {
        fn make(&mut self, edits: Vec<SourceEdit>) {
            for e in edits {
                self.0 = e.apply(&self.0).unwrap_or_else(|| panic!("{e:?} on {:?}", self.0));
            }
        }

        /// The edit that writes `now` over `was`, the first one in the text.
        fn edit(&self, was: &str, now: &str) -> SourceEdit {
            let start = self.0.find(was).expect("it is there") as u32;
            SourceEdit { file: Arc::from("f"), start, end: start + was.len() as u32, was: Arc::from(was), now: now.into() }
        }
    }

    /// Make `now` where `was` is, in `text` and in `history`.
    fn edit(history: &mut History, text: &mut Text, was: &str, now: &str) {
        let e = text.edit(was, now);
        text.make(vec![e.clone()]);
        history.edit(e);
    }

    #[test]
    fn a_gesture_is_one_step_and_one_edit_per_literal() {
        let (mut h, mut t) = (History::default(), Text("a = 0.5 b = 1".into()));
        edit(&mut h, &mut t, "0.5", "0.55");
        edit(&mut h, &mut t, "0.55", "0.6");
        edit(&mut h, &mut t, "1", "12");
        h.close();
        assert_eq!(h.steps.len(), 1);
        assert_eq!(h.steps[0].len(), 2, "the two edits of 0.5 are one");
        assert_eq!(h.state(), Drafted { undo: true, redo: false, uncommitted: 1, disk: false });

        t.make(h.undo());
        assert_eq!(t.0, "a = 0.5 b = 1");
        assert_eq!(h.state(), Drafted { undo: false, redo: true, uncommitted: 0, disk: false });
        t.make(h.redo());
        assert_eq!(t.0, "a = 0.6 b = 12");
    }

    #[test]
    fn a_revert_goes_back_to_the_commit_and_can_be_redone() {
        let (mut h, mut t) = (History::default(), Text("x = 1".into()));
        edit(&mut h, &mut t, "1", "2");
        h.close();
        h.committed();
        edit(&mut h, &mut t, "2", "3");
        h.close();
        edit(&mut h, &mut t, "3", "4");
        h.close();
        assert_eq!(h.state().uncommitted, 2);

        let Revert::Make(edits) = h.revert() else { panic!("the commit is in the history") };
        t.make(edits);
        assert_eq!(t.0, "x = 2");
        assert_eq!(h.state(), Drafted { undo: true, redo: true, uncommitted: 0, disk: false });
        t.make(h.redo());
        assert_eq!(t.0, "x = 3");

        // Undone past the commit, and a revert redoes to it.
        t.make(h.undo());
        t.make(h.undo());
        assert_eq!(t.0, "x = 1");
        let Revert::Make(edits) = h.revert() else { panic!("the commit is in the history") };
        t.make(edits);
        assert_eq!(t.0, "x = 2");
    }

    #[test]
    fn a_new_step_after_undoing_a_commit_loses_it() {
        let (mut h, mut t) = (History::default(), Text("x = 1".into()));
        edit(&mut h, &mut t, "1", "2");
        h.close();
        h.committed();
        t.make(h.undo());
        edit(&mut h, &mut t, "1", "5");
        h.close();
        assert_eq!(h.state(), Drafted { undo: true, redo: false, uncommitted: 1, disk: false });
        assert_eq!(h.revert(), Revert::Discard);
    }

    #[test]
    fn an_abandoned_gesture_is_taken_back_and_forgotten() {
        let (mut h, mut t) = (History::default(), Text("x = 1".into()));
        edit(&mut h, &mut t, "1", "2");
        h.close();
        edit(&mut h, &mut t, "2", "3");
        t.make(h.abandon());
        assert_eq!(t.0, "x = 2");
        assert_eq!(h.state(), Drafted { undo: true, redo: false, uncommitted: 1, disk: false });
        assert!(h.abandon().is_empty(), "nothing open");
    }
}
