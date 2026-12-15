//! The lighting page: the document's own rig, field by field, changed where
//! it is written.
//!
//! Each field of the rig is a line: what the document's `lighting` block
//! makes it, or, where the block does not write it, what the prelude does.
//! The field chosen shows what it was made of as a tree, as the finish page
//! shows a finish, each literal a switch, and the chosen literal's sliders
//! rewrite it ([`crate::literals`]). A field the document does not write has
//! OVERRIDE HERE instead, which writes the prelude's value for it into the
//! document's `lighting` block, where it can be changed after.
//!
//! The rig the sidebar's RIG page moves is the viewer's, written nowhere
//! until PRINT RIG; this one is the document's, and its edits are drafts
//! that undo, redo, revert and commit as the finish page's do.

use std::sync::Arc;

use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Derived, Drafted, How, Insertion, Revision, Site, SourceEdit, UseOf};
use fairlightui_lang::literal::placed;

use crate::literals::{Chooser, Made, Slider, Tree};
use crate::picker::drafted;

/// What the page shows, all of it, so two equal ones draw the same.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct View {
    /// Where the document's rig is written, or what to do.
    pub title: String,
    /// A line a field.
    pub fields: Vec<Line>,
    /// The field chosen, by its index in `fields`.
    pub field: Option<usize>,
    /// Whether the document writes the chosen field, so that it can be
    /// changed; one it does not can be overridden.
    pub written: bool,
    /// Where the chosen field is written.
    pub from: String,
    /// What the chosen field was made of, a line a part.
    pub made: Vec<Made>,
    /// The literal the sliders rewrite, by its index in the lines'
    /// [`Made::leaf`].
    pub chosen: Option<usize>,
    pub sliders: Vec<Slider>,
    /// The chosen literal, when it is a boolean: what it is.
    pub flag: Option<bool>,
    /// How many edits are drafted and not yet written.
    pub drafted: String,
}

/// One field of the rig, as the page lists it.
#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    /// As a `lighting` block names it.
    pub name: String,
    /// The literal it is written as, or what it came to where it is not
    /// one.
    pub value: String,
    /// Whether the document writes it, rather than the prelude.
    pub written: bool,
}

/// Where one field of the rig is written.
#[derive(Clone, Debug)]
enum From {
    /// In the document, made as the tree says.
    Document(Arc<Derived>, Tree),
    /// In the prelude, here, which the document does not write over.
    Prelude(Site),
}

#[derive(Clone, Debug)]
struct Row {
    name: Arc<str>,
    from: From,
}

#[derive(Default)]
pub struct LightingPage {
    rows: Vec<Row>,
    /// The field chosen, by name, which a scene that lists the fields
    /// otherwise keeps; the first until one is.
    field: Option<Arc<str>>,
    chooser: Chooser,
    /// Where a field the document does not write goes, until an override
    /// is sent, after which another waits for the scene that has the first.
    insert: Option<Insertion>,
    /// How many revisions have been sent, by this page or another.
    sent: u64,
    /// Where the app's drafts stood, as of the last scene built after
    /// everything sent.
    drafted: Drafted,
}

impl LightingPage {
    /// Read what the newest scene says of the rig, unless it was built
    /// before the last revision sent.
    pub fn observe(&mut self, scene: &Scene) {
        let Some(sources) = scene.sources.as_deref() else { return };
        if sources.edits != self.sent {
            return;
        }
        self.drafted = sources.drafted;
        let o = &sources.outline;
        let placed = placed(o);
        // The last use of a name is the one that counts, as a field a
        // scheme's block writes over the shared block's.
        let written = |name: &str| {
            o.uses.iter().rev().find_map(|u| match &u.of {
                UseOf::Rig(n) if **n == *name => Some(u.derived.clone()),
                _ => None,
            })
        };
        let row = |name: &Arc<str>, prelude: Option<&Site>| {
            let from = match (written(name), prelude) {
                (Some(d), _) => From::Document(d.clone(), Tree::of(&d, true, o, &placed, None)),
                (None, Some(site)) => From::Prelude(site.clone()),
                (None, None) => unreachable!("only a field the prelude gives, or one the document writes, is listed"),
            };
            Row { name: name.clone(), from }
        };
        let mut rows: Vec<Row> = sources.rig.prelude.iter().map(|(name, site)| row(name, Some(site))).collect();
        // `normalize`, which the prelude does not give, where the document
        // writes it.
        let normalize: Arc<str> = Arc::from("normalize");
        if written(&normalize).is_some() {
            rows.push(row(&normalize, None));
        }
        self.rows = rows;
        self.insert = Some(sources.rig.insert.clone());
        if let Some(tree) = tree(&self.rows, self.field.as_ref()) {
            self.chooser.follow(tree, None);
        }
    }

    /// The row chosen, by its index.
    fn chosen_row(&self) -> Option<usize> {
        chosen_row(&self.rows, self.field.as_ref())
    }

    /// Choose field `i` of [`View::fields`].
    pub fn choose_field(&mut self, i: usize) {
        self.field = Some(self.rows[i].name.clone());
        self.chooser.forget();
        if let Some(tree) = tree(&self.rows, self.field.as_ref()) {
            self.chooser.follow(tree, None);
        }
    }

    /// Choose the literal the sliders rewrite, by its index in the lines'
    /// [`Made::leaf`].
    pub fn choose_literal(&mut self, leaf: usize) {
        let Some(tree) = tree(&self.rows, self.field.as_ref()) else { return };
        self.chooser.ask(tree, leaf);
        self.chooser.follow(tree, None);
    }

    /// Slider `i` of [`View::sliders`] moved to `normalized`: the edit it
    /// makes, if it changes what is written, for the app to draft.
    pub fn set(&mut self, i: usize, normalized: f32) -> Option<SourceEdit> {
        let tree = tree(&self.rows, self.field.as_ref())?;
        let (_, edit) = self.chooser.set(tree, None, i, normalized)?;
        self.sent(&edit);
        Some(edit)
    }

    /// The chosen literal, a boolean, set to `on`: the edit, if it changes
    /// what is written, for the app to draft.
    pub fn flag(&mut self, on: bool) -> Option<SourceEdit> {
        let tree = tree(&self.rows, self.field.as_ref())?;
        let edit = self.chooser.flag(tree, None, on)?;
        self.sent(&edit);
        Some(edit)
    }

    /// The chosen field, which the document does not write, written in its
    /// `lighting` block as the prelude writes it: the edit, for the app to
    /// draft, unless one is waiting for the scene that has it.
    pub fn override_here(&mut self) -> Option<SourceEdit> {
        let row = &self.rows[self.chosen_row()?];
        let From::Prelude(site) = &row.from else { panic!("only a field the document does not write is overridden") };
        let edit = self.insert.take()?.edit(&row.name, &site.text);
        self.sent(&edit);
        Some(edit)
    }

    /// A revision this page did not make was sent: an edit by another
    /// page, which moves what is held, or a step of a gesture, an undo, a
    /// redo, a revert or a commit, after which the rig is read again from
    /// the scene built after it.
    pub fn revised(&mut self, revision: &Revision) {
        if let Revision::Edit(edit) = revision {
            self.moved(edit);
        }
        self.sent += 1;
    }

    /// An edit the page made, sent.
    fn sent(&mut self, edit: &SourceEdit) {
        self.moved(edit);
        self.sent += 1;
    }

    /// Everything held, moved by `edit`.
    fn moved(&mut self, edit: &SourceEdit) {
        self.chooser.after(edit);
        for r in &mut self.rows {
            match &mut r.from {
                From::Document(_, tree) => tree.after(edit),
                From::Prelude(site) => *site = site.after(edit),
            }
        }
        // An insertion where the edit was is not one any more: it waits for
        // the scene, as one after an override does.
        if let Some(insert) = &self.insert {
            match edit.file == insert.at.file && edit.start <= insert.at.start && insert.at.start <= edit.end {
                true => self.insert = None,
                false => self.insert = Some(Insertion { at: insert.at.after(edit), ..insert.clone() }),
            }
        }
    }

    /// What the page shows.
    pub fn view(&self) -> View {
        let drafted = drafted(self.drafted);
        let Some(chosen) = self.chosen_row() else {
            return View { title: "waiting for a scene that says where its rig is written".into(), drafted, ..View::default() };
        };
        let fields = self
            .rows
            .iter()
            .map(|r| match &r.from {
                // A literal as it is written, as the prelude's is, and
                // anything else as what it came to.
                From::Document(d, _) => {
                    let value = match d.how {
                        How::Literal(_) => d.written.to_string(),
                        _ => d.value.to_string(),
                    };
                    Line { name: r.name.to_string(), value, written: true }
                }
                From::Prelude(site) => Line { name: r.name.to_string(), value: site.text.to_string(), written: false },
            })
            .collect();
        let title = match &self.insert {
            Some(i) => format!("LIGHTING  {}", i.at.file.rsplit(['/', '\\']).next().unwrap_or(&i.at.file)),
            None => "LIGHTING".into(),
        };
        let row = &self.rows[chosen];
        let (written, from, made, shown) = match &row.from {
            From::Document(d, tree) => {
                let from = match &d.how {
                    How::Literal(site) => format!("{} = {}  {}", row.name, d.written, site.place()),
                    _ => format!("{} = {}", row.name, d.written),
                };
                (true, from, tree.made.clone(), self.chooser.shown(tree, None))
            }
            From::Prelude(site) => {
                let from = format!("{} = {}  {}, which the document does not write over", row.name, site.text, site.place());
                (false, from, Vec::new(), Default::default())
            }
        };
        View {
            title,
            fields,
            field: Some(chosen),
            written,
            from,
            made,
            chosen: shown.chosen,
            sliders: shown.sliders,
            flag: shown.flag,
            drafted,
        }
    }
}

/// The row of `rows` chosen, by its index: the one named `field`, or else
/// the first.
fn chosen_row(rows: &[Row], field: Option<&Arc<str>>) -> Option<usize> {
    let named = field.and_then(|f| rows.iter().position(|r| r.name == *f));
    named.or((!rows.is_empty()).then_some(0))
}

/// The chosen field's tree, when the document writes it.
fn tree<'a>(rows: &'a [Row], field: Option<&Arc<str>>) -> Option<&'a Tree> {
    match &rows[chosen_row(rows, field)?].from {
        From::Document(_, tree) => Some(tree),
        From::Prelude(_) => None,
    }
}
