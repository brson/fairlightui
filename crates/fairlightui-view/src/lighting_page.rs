//! The lighting page: the document's own rig, field by field, changed where
//! it is written.
//!
//! Each field of the rig is a line: what the document's `lighting` block
//! makes it, or, where the block does not write it, what the prelude does.
//! The field chosen shows what it was made of as a tree, as the finish page
//! shows a finish, each literal a switch, and the chosen literal's sliders
//! rewrite it where it is written ([`crate::literals`]): in the document,
//! or in the prelude, which every document that does not write the field
//! reads, as the finish page edits a theme role. A field the document does
//! not write has OVERRIDE HERE too, which writes the prelude's value for it
//! into the document's `lighting` block, so it is the document's alone.
//!
//! The rig the sidebar's RIG page moves is the viewer's, written nowhere
//! until PRINT RIG; this one is the document's, and its edits are drafts
//! that undo, redo, revert and commit as the finish page's do.

use std::sync::Arc;

use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Derived, Drafted, How, Insertion, Revision, Site, SourceEdit, UseOf};
use fairlightui_lang::literal::{Literal, placed, read_as_is, spans};
use fairlightui_lang::{replay, schema};

use crate::literals::{Chooser, Made, Slider, Tree, same, step};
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
    /// Whether the document writes the chosen field; one it does not can be
    /// overridden.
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

/// One field of the rig, and how it was made.
#[derive(Clone, Debug)]
struct Row {
    name: Arc<str>,
    derived: Arc<Derived>,
    tree: Tree,
    /// Whether the document writes it, rather than the prelude.
    written: bool,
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
        let (placed, spans) = (placed(o), spans(o));
        // In the order the schema has the fields, each as the last use of
        // its name made it, as a field a scheme's block writes over the
        // shared block's. `normalize`, which the prelude does not give, is
        // listed only where the document writes it.
        self.rows = schema::LIGHTING
            .iter()
            .filter_map(|p| {
                let name = p.name.name();
                let derived = o.uses.iter().rev().find_map(|u| match &u.of {
                    UseOf::Rig(n) if **n == *name => Some(u.derived.clone()),
                    _ => None,
                })?;
                let tree = Tree::of(&derived, true, o, &placed, &spans, None);
                let written = sources.rig.written.iter().any(|w| **w == *name);
                Some(Row { name: Arc::from(name), derived, tree, written })
            })
            .collect();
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
    /// makes, if it changes what is written, for the app to draft. The
    /// chosen literal's come first, and then the field's own, which moves
    /// the chosen literal to whatever makes the field what it asks.
    pub fn set(&mut self, i: usize, normalized: f32) -> Option<SourceEdit> {
        let row = &self.rows[self.chosen_row()?];
        let literal = self.chooser.sliders(&row.tree, None);
        let edit = match i < literal {
            true => self.chooser.set(&row.tree, None, i, normalized)?.1,
            false => {
                let (site, (lo, hi)) = solved(row, &self.chooser).expect("the field has a slider only when it is solved for");
                let target = lo + normalized.clamp(0.0, 1.0) * (hi - lo);
                let x = replay::solve(&row.derived, &site, target)?;
                let new = match Literal::read(&site.text) {
                    Literal::Int(_) => Literal::Int(x.round() as i64),
                    Literal::Num(_, unit) => Literal::Num(step(x, &site.text), unit),
                    other => unreachable!("a number is solved for, not {other:?}"),
                };
                let text = new.write(&site.text);
                if text == *site.text {
                    return None;
                }
                site.edit(text)
            }
        };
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
        assert!(!row.written, "only a field the document does not write is overridden");
        let edit = self.insert.take()?.edit(&row.name, &row.derived.written);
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
            r.tree.after(edit);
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
        // A literal as it is written, and anything else as what it came to.
        let fields = self
            .rows
            .iter()
            .map(|r| {
                let value = match r.derived.how {
                    How::Literal(_) => r.derived.written.to_string(),
                    _ => r.derived.value.to_string(),
                };
                Line { name: r.name.to_string(), value, written: r.written }
            })
            .collect();
        let title = match &self.insert {
            Some(i) => format!("LIGHTING  {}", i.at.file.rsplit(['/', '\\']).next().unwrap_or(&i.at.file)),
            None => "LIGHTING".into(),
        };
        let row = &self.rows[chosen];
        let from = match row.written {
            true => format!("{} = {}", row.name, row.derived.written),
            false => format!("{} = {}, the prelude's, for every document that does not write it", row.name, row.derived.written),
        };
        let shown = self.chooser.shown(&row.tree, None);
        let mut sliders = shown.sliders;
        if let Some((_, (lo, hi))) = solved(row, &self.chooser) {
            let (now, _) = replay::quantity(&row.derived).expect("a field solved for is a number");
            let spec = schema::LIGHTING.iter().find(|p| p.name.name() == &*row.name).expect("a rig field");
            let unit = match spec.want {
                schema::Want::Angle => "deg",
                schema::Want::Length => "px",
                _ => "",
            };
            sliders.push(Slider {
                label: row.name.to_uppercase(),
                unit: unit.into(),
                lo,
                hi,
                literal: false,
                at: ((now - lo) / (hi - lo)).clamp(0.0, 1.0),
            });
        }
        View {
            title,
            fields,
            field: Some(chosen),
            written: row.written,
            from,
            made: row.tree.made.clone(),
            chosen: shown.chosen,
            sliders,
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

/// The chosen field's tree.
fn tree<'a>(rows: &'a [Row], field: Option<&Arc<str>>) -> Option<&'a Tree> {
    Some(&rows[chosen_row(rows, field)?].tree)
}

/// The chosen literal of `row`, where the field is solved for it, and the
/// field's span: where the literal is a number that feeds the field through
/// an operator or a function, and the field is a number with a span, which
/// its own slider runs across.
fn solved(row: &Row, chooser: &Chooser) -> Option<(Site, (f32, f32))> {
    let site = &row.tree.leaves[chooser.chosen(&row.tree, None)?];
    if !matches!(Literal::read(&site.text), Literal::Int(_) | Literal::Num(..)) {
        return None;
    }
    let mut as_is = Vec::new();
    read_as_is(&row.derived, &mut as_is);
    if as_is.iter().any(|s| same(s, site)) {
        return None;
    }
    let spec = schema::LIGHTING.iter().find(|p| p.name.name() == &*row.name)?;
    replay::quantity(&row.derived)?;
    Some((site.clone(), spec.bounds?.span()))
}
