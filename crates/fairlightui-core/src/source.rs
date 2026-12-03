//! Where a scene's finishes were written, for an editor that changes them
//! in the file.
//!
//! A producer that knows -- a document -- may attach [`Sources`] to a
//! [`Scene`](crate::scene::Scene): for each node that wears a finish it was
//! given, the literals that finish was made from. An editor hit-tests the
//! scene, finds the node's [`Key`], and rewrites a literal with a
//! [`SourceEdit`]. Nothing here reads or writes a file.

use std::sync::Arc;

use crate::material::MaterialId;
use crate::node::Key;

/// One literal, where it is written: its file, its byte range, and what is
/// there, so an edit can tell the file has not moved under it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Site {
    pub file: Arc<str>,
    pub start: u32,
    pub end: u32,
    /// The line it is on, from 1, for saying where it is.
    pub line: u32,
    pub text: Arc<str>,
}

impl Site {
    /// The edit that writes `now` where this literal is.
    pub fn edit(&self, now: impl Into<String>) -> SourceEdit {
        SourceEdit { file: self.file.clone(), start: self.start, end: self.end, was: self.text.clone(), now: now.into() }
    }

    /// This literal as it is once `edit` is made: moved if the edit was
    /// before it in the same file, and rewritten if it was this one.
    ///
    /// For an editor holding several sites while the file changes under
    /// them, which it does on every edit until a scene built from the new
    /// file arrives.
    pub fn after(&self, edit: &SourceEdit) -> Site {
        if edit.file != self.file {
            return self.clone();
        }
        let delta = edit.now.len() as i64 - (edit.end - edit.start) as i64;
        if edit.start == self.start && edit.end == self.end {
            return Site { end: (self.end as i64 + delta) as u32, text: Arc::from(edit.now.as_str()), ..self.clone() };
        }
        if edit.end <= self.start {
            let shift = |x: u32| (x as i64 + delta) as u32;
            let lines = edit.now.matches('\n').count() as i64 - edit.was.matches('\n').count() as i64;
            return Site {
                start: shift(self.start),
                end: shift(self.end),
                line: (self.line as i64 + lines) as u32,
                ..self.clone()
            };
        }
        self.clone()
    }

    /// `file:line`, with the file's directories dropped.
    pub fn place(&self) -> String {
        let name = self.file.rsplit(['/', '\\']).next().unwrap_or(&self.file);
        format!("{name}:{}", self.line)
    }
}

/// Replace `was`, at `start..end` in `file`, with `now`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SourceEdit {
    pub file: Arc<str>,
    pub start: u32,
    pub end: u32,
    pub was: Arc<str>,
    pub now: String,
}

impl SourceEdit {
    /// `src` with the edit made, or `None` if `was` is not where the edit
    /// says it is: the file changed since the site was read.
    pub fn apply(&self, src: &str) -> Option<String> {
        let (start, end) = (self.start as usize, self.end as usize);
        if src.get(start..end)? != &*self.was {
            return None;
        }
        let mut out = String::with_capacity(src.len() + self.now.len());
        out.push_str(&src[..start]);
        out.push_str(&self.now);
        out.push_str(&src[end..]);
        Some(out)
    }
}

/// A material's definition: its name where it is written, and each number
/// written as a literal in it.
#[derive(Clone, PartialEq, Debug)]
pub struct MaterialSource {
    pub name: Arc<str>,
    pub at: Site,
    /// The field as the `materials` block names it, its value, and the
    /// literal.
    pub fields: Vec<(Arc<str>, f32, Site)>,
}

/// What one node's `finish` was made from: the surface it fills, or a
/// text's glyphs, but not a border or a stroke.
#[derive(Clone, PartialEq, Debug)]
pub struct Picked {
    /// The element that drew it: `stack`, `text`.
    pub element: Arc<str>,
    /// Where its `finish` is written.
    pub at: Site,
    /// The literal its albedo is, when it is a solid colour read unchanged
    /// from one, through any number of names.
    pub albedo: Option<Site>,
    /// Likewise its emission.
    pub emission: Option<Site>,
}

/// What every node's finish in a scene was made from, by the node's key.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sources {
    /// How many edits the producer had made when it built the scene, so an
    /// editor can tell a scene built before its last edit from one after.
    pub edits: u64,
    pub picked: Vec<(Key, Picked)>,
    /// Every material defined in a file, by its id in the scene's table.
    pub materials: Vec<(MaterialId, MaterialSource)>,
}

impl Sources {
    pub fn get(&self, key: Key) -> Option<&Picked> {
        self.picked.iter().find(|(k, _)| *k == key).map(|(_, p)| p)
    }

    pub fn material(&self, id: MaterialId) -> Option<&MaterialSource> {
        self.materials.iter().find(|(m, _)| *m == id).map(|(_, s)| s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(start: u32, text: &str, line: u32) -> Site {
        Site { file: Arc::from("a.fui"), start, end: start + text.len() as u32, line, text: Arc::from(text) }
    }

    #[test]
    fn an_edit_replaces_what_it_read_and_refuses_what_moved() {
        let src = "let a = #102030\nlet b = 0.5\n";
        let e = site(8, "#102030", 1).edit("#405060");
        assert_eq!(e.apply(src).as_deref(), Some("let a = #405060\nlet b = 0.5\n"));
        assert_eq!(e.apply("let a = #999999\n"), None);
        assert_eq!(e.apply("let"), None);
    }

    #[test]
    fn a_site_after_an_edit_moves_with_it() {
        let b = site(24, "0.5", 2);
        let e = site(8, "#102030", 1).edit("#405060aa");
        let moved = b.after(&e);
        assert_eq!((moved.start, moved.end, moved.line), (26, 29, 2));
        let same = b.after(&b.edit("0.75"));
        assert_eq!((same.start, same.end, &*same.text), (24, 28, "0.75"));
        // An edit after it leaves it be.
        assert_eq!(site(8, "#102030", 1).after(&b.edit("0.75")), site(8, "#102030", 1));
    }
}
