//! A loaded document: evaluate to a scene, route intents back to the model.

use std::cell::RefCell;

use fairlightui_core::build::Builder;
use fairlightui_core::display;
use fairlightui_core::geom::Size;
use fairlightui_core::layout;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::{Dim, Id, Layout, Node};
use fairlightui_core::material::{Grain, Material, MaterialTable};
use fairlightui_core::text::{Str, TextMeasure};
use fairlightui_core::ui::Action;
use fairlightui_widgets::theme;

use crate::ast;
use crate::build::{self, Bound};
use crate::diag::{Diag, Span, Warnings};
use crate::env::{Env, Model, eval};
use crate::unit::Unit;
use crate::schema::{self, Prop};
use crate::props::{Entry, Props};
use crate::value::Value;

/// What a control's id was bound to, so an intent can be applied.
#[derive(Clone, Debug)]
pub struct Binding {
    pub slot: String,
    /// What an `Activate` writes. `None` for a continuous control, whose
    /// `SetValue` carries its own.
    pub payload: Option<Value>,
    /// What an `AltActivate` writes, for a control a right click means
    /// something to.
    pub alt_payload: Option<Value>,
}

/// A parsed document, ready to evaluate.
pub struct Document {
    ast: ast::Document,
    src: String,
    path: String,
    /// The standard table plus the document's own. Static, unlike the rig:
    /// a material id is baked into the display list, so the table is identity
    /// rather than value and there is nothing sensible for a frame to vary.
    materials: MaterialTable,
    /// The rig at `t = 0` against the model's initial values.
    ///
    /// The rig a frame is drawn with is evaluated per frame like everything
    /// else, so this is a seed rather than the answer: it is what `lighting()`
    /// reports, what a scene that never evaluated is lit by, and the pass that
    /// catches a typo in the block at load rather than on frame five thousand.
    lighting: Lighting,
    /// The document's own state, when it declares a `model` block. An
    /// application that owns its state binds against that instead.
    pub model: Model,
    /// Filled in during evaluation, read by `apply`. `RefCell` because
    /// `scene` takes `&self`, which is the same shape `SceneFile` uses.
    bindings: RefCell<Vec<(Id, Binding)>>,
    /// The value a gesture started from, so `Cancel` can restore it.
    pending: Option<(Id, Value)>,
    /// What the stroke in progress began from and wrote, so each control it
    /// crosses that held the first value gets the second.
    stroke: Option<(Value, Value)>,
    /// Whether to refuse what would otherwise have been repaired.
    strict: bool,
    /// Mistakes that were repaired rather than raised, each kept until the
    /// host asks for it and never offered twice.
    warnings: RefCell<Warnings>,
}


impl Document {
    /// Load a document, drawing as much of it as was understood.
    ///
    /// What a viewer wants: a property that will not read is dropped to its
    /// default and reported, and only a file that will not parse or has no
    /// `scene` costs the picture. See `botdocs/proposal-static-check.md` §5.
    pub fn parse(path: impl Into<String>, src: impl Into<String>) -> Result<Document, String> {
        Self::load(path, src, false)
    }

    /// The same, refusing anything it would otherwise have repaired.
    ///
    /// What a test wants, and the reason recovery does not cost the suite its
    /// teeth: every complaint of every scope is collected and the load fails
    /// with all of them, rather than with the first.
    pub fn parse_strict(
        path: impl Into<String>,
        src: impl Into<String>,
    ) -> Result<Document, String> {
        Self::load(path, src, true)
    }

    fn load(
        path: impl Into<String>,
        src: impl Into<String>,
        strict: bool,
    ) -> Result<Document, String> {
        let path = path.into();
        let src = src.into();
        let ast = crate::parse::parse(&src).map_err(|d| d.render(&path, &src))?;

        let mut doc = Document {
            ast,
            src,
            path,
            materials: theme::standard_materials(),
            lighting: Lighting::STUDIO,
            model: Model::new(),
            bindings: RefCell::new(Vec::new()),
            pending: None,
            stroke: None,
            strict,
            warnings: RefCell::new(Warnings::default()),
        };
        doc.prepare().map_err(|d| d.render(&doc.path, &doc.src))?;
        doc.refuse_repairs()?;
        Ok(doc)
    }

    /// In strict mode, everything repaired so far is a failure instead.
    fn refuse_repairs(&self) -> Result<(), String> {
        if !self.strict {
            return Ok(());
        }
        match self.take_warnings() {
            ws if ws.is_empty() => Ok(()),
            ws => Err(ws.concat()),
        }
    }

    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Document, String> {
        let p = path.as_ref();
        let src = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        Document::parse(p.display().to_string(), src)
    }

    /// The same, refusing anything it would otherwise have repaired.
    pub fn open_strict(path: impl AsRef<std::path::Path>) -> Result<Document, String> {
        let p = path.as_ref();
        let src = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        Document::parse_strict(p.display().to_string(), src)
    }

    /// The seed rig: the document's `lighting` block at `t = 0`, against the
    /// model's initial values.
    ///
    /// A rig field may read the model, so the rig a *frame* is lit by is on
    /// that frame's scene and nowhere else. This is what the document opens
    /// on, and what a scene that has never evaluated falls back to.
    pub fn lighting(&self) -> &Lighting {
        &self.lighting
    }

    pub fn materials(&self) -> &MaterialTable {
        &self.materials
    }

    fn warn(&self, d: Diag) {
        self.warnings.borrow_mut().push(&d, &self.path, &self.src);
    }

    /// Rendered warnings raised since the last call.
    ///
    /// A warning is something the evaluator repaired — an impossible colour
    /// pulled back to a possible one — so the scene it belongs to was drawn.
    /// Each distinct one is offered once, however many frames it survives, so
    /// a host can print them straight out.
    pub fn take_warnings(&self) -> Vec<String> {
        self.warnings.borrow_mut().take()
    }

    /// The slot a control writes, for an application routing its own intents.
    pub fn binding_of(&self, id: Id) -> Option<Binding> {
        self.bindings.borrow().iter().find(|(k, _)| *k == id).map(|(_, b)| b.clone())
    }

    /// The material table, the model's initial values, and the seed rig.
    ///
    /// Only the first is fixed for the document's lifetime. The model block
    /// binds before the palette and the rig, because both may read it, and
    /// evaluating them once here is what keeps a typo in either a load error
    /// rather than a frame that fails much later.
    fn prepare(&mut self) -> Result<(), Diag> {
        let empty = Model::new();
        let env = Env::new(&empty, 0.0);

        for (name, props, span) in &self.ast.materials.clone() {
            let mut m = Material {
                name: Str::from(name.clone()),
                roughness: 0.5,
                metallic: 0.0,
                specular: 0.5,
                ..Default::default()
            };
            for p in props {
                // The vocabulary is `schema::MATERIAL`'s, and a name it does
                // not have costs the field rather than the document: a table
                // is edited a line at a time like everything else.
                let field = Prop::from_name(&p.name)
                    .filter(|f| schema::MATERIAL.iter().any(|s| s.name == *f));
                let Some(field) = field else {
                    self.damaged(unknown_material_field(p), "leaving the field at its default");
                    continue;
                };
                let v = match eval(&p.value, &env) {
                    Ok(v) => v,
                    Err(d) => {
                        self.damaged(d, "leaving the field at its default");
                        continue;
                    }
                };
                if field == Prop::Grain {
                    match grain_of(&v, p.value.span) {
                        Ok(g) => m.grain = g,
                        Err(d) => self.damaged(d, "leaving the grain as it was"),
                    }
                    continue;
                }
                let x = match rig_number(schema::Want::Ratio, &v, field, p.value.span) {
                    Ok(x) => x,
                    Err(d) => {
                        self.damaged(d, "leaving the field at its default");
                        continue;
                    }
                };
                match field {
                    Prop::Roughness => m.roughness = x,
                    Prop::Metallic => m.metallic = x,
                    Prop::Specular => m.specular = x,
                    Prop::Anisotropy => m.anisotropy = x,
                    other => unreachable!("`{other}` is in `schema::MATERIAL` and read nowhere"),
                }
            }
            let _ = span;
            self.materials.push(m);
        }

        for (name, init, _) in &self.ast.model.clone() {
            let v = eval(init, &env)?;
            self.model.set(name, v);
        }

        // What can be decided without running the document, decided once.
        // Reporting only: these are warnings whatever they are about, because
        // nothing recovers from them yet and a document that loaded yesterday
        // has to load today. See `botdocs/proposal-static-check.md` §5.
        for d in crate::check::document(&self.ast) {
            self.warn(d.lowered());
        }

        // The same three steps a frame takes, in the same order, so that what
        // is checked here is what will run later.
        let seed = {
            let mut env = Env::new(&self.model, 0.0);
            self.bind_document(&mut env)?;
            self.rig(&env)
        };
        self.lighting = seed;
        Ok(())
    }

    /// Push the palette and the document's `let`s into a frame's scope.
    ///
    /// The palette binds first, so a `let` may build on a named colour, and
    /// the `let`s bind in order, so a later one may use an earlier.
    fn bind_document(&self, env: &mut Env<'_>) -> Result<(), Diag> {
        for (name, e) in &self.ast.palette {
            // A palette entry is a finish, because a palette is a table of
            // surfaces: the panel colour and the plastic it is made of are one
            // decision, and an accent is a dark window with a lamp behind it.
            // Resolved here rather than at each use so that a colour outside
            // the physical range is reported once, where it is written.
            let v = eval(e, env)?;
            let props = self.props("palette", e.span, &[], env)?;
            let f = props.finish_value(&v, e.span, name)?;
            self.drain(&props);
            env.push(name, Value::Finish(f));
        }
        for (name, e) in &self.ast.lets {
            let v = eval(e, env)?;
            env.push(name, v);
        }
        Ok(())
    }

    /// A scene's own size, which is a length in pixels: a fraction of the
    /// parent is meaningless when there is no parent.
    fn viewport_px(d: Dim, span: Span) -> Result<f32, Diag> {
        match d {
            Dim::Px(v) => Ok(v),
            _ => Err(Diag::new(span, "a `scene`'s size is in pixels")),
        }
    }

    /// The rig this frame is lit by.
    ///
    /// Evaluated per frame against the same scope the tree gets, so a field
    /// may read the model: `key_intensity = if model.key { 1.05 } else { 0 }`
    /// is a switch on the shading chain, written in the document rather than
    /// built into the host. That is a *read*, so the model still has exactly
    /// one writer.
    ///
    /// It costs nine expressions a frame against a hundred and sixty
    /// microseconds of layout, and every consumer already treats the rig as
    /// per-frame data: it travels on the `Scene`, and the host rescales its
    /// lengths for the fit on every frame it draws.
    /// The rig a frame is lit by.
    ///
    /// The vocabulary and the types are `schema::LIGHTING`'s; what is here is
    /// only which field each name lands in. A rig is not an element and has no
    /// `Props`, so the reading is its own -- but the *answers* are the
    /// schema's, so a rig field and an element property are wrong in the same
    /// words and are counted as one complaint when the check pass has already
    /// said it.
    fn rig(&self, env: &Env<'_>) -> Lighting {
        let mut rig = Lighting::STUDIO;
        let mut normalize = false;
        for p in &self.ast.lighting {
            let field = Prop::from_name(&p.name);
            let Some(spec) = field.and_then(|f| schema::LIGHTING.iter().find(|s| s.name == f))
            else {
                self.damaged(unknown_rig_field(p), "lighting the frame as if it were not there");
                continue;
            };
            let v = match eval(&p.value, env) {
                Ok(v) => v,
                Err(d) => {
                    self.damaged(d, "leaving this field at its default");
                    continue;
                }
            };
            if spec.name == Prop::Normalize {
                // Rebalance the key and the ambient so a flat surface returns
                // its albedo unchanged, which is what lets a palette be picked
                // by eye. `Lighting::STUDIO` already is, so on a rig written in
                // absolute numbers this only confirms it -- but a rig that
                // reads the model is not fixed, and then it is the difference
                // between switching the key off and going dark, and switching
                // it off while the ambient takes over the exposure. A document
                // that wants to *show* what a layer contributes leaves it out.
                normalize = v.as_bool().unwrap_or(true);
                continue;
            }
            let x = match rig_number(spec.want, &v, spec.name, p.value.span) {
                Ok(x) => x,
                Err(d) => {
                    self.damaged(d, "leaving this field at its default");
                    continue;
                }
            };
            match spec.name {
                Prop::KeyAzimuth => rig.key_azimuth_deg = x,
                Prop::KeyElevation => rig.key_elevation_deg = x,
                Prop::KeyIntensity => rig.key_intensity = x,
                Prop::Ambient => rig.ambient = x,
                Prop::Exposure => rig.exposure = x,
                Prop::Specular => rig.specular = x,
                Prop::Relief => rig.relief = x,
                Prop::AoStrength => rig.ao_strength = x,
                Prop::AoRadius => rig.ao_radius = x,
                Prop::BloomStrength => rig.bloom_strength = x,
                Prop::BloomThreshold => rig.bloom_threshold = x,
                Prop::BloomRadius => rig.bloom_radius = x,
                other => unreachable!("`{other}` is in `schema::LIGHTING` and read nowhere"),
            }
        }
        match normalize {
            true => rig.normalized(),
            false => rig,
        }
    }

    /// Build one frame.
    pub fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> Result<fairlightui_io::Scene, String> {
        let scene = self.try_scene(t, metrics).map_err(|d| d.render(&self.path, &self.src))?;
        // A frame that repaired something did not draw what was written, so
        // under `--strict` it did not draw.
        self.refuse_repairs()?;
        Ok(scene)
    }

    fn try_scene(
        &self,
        t: f32,
        metrics: &mut dyn TextMeasure,
    ) -> Result<fairlightui_io::Scene, Diag> {
        self.bindings.borrow_mut().clear();

        let scene = self
            .ast
            .scene
            .as_ref()
            .ok_or_else(|| Diag::new(Span::default(), "the document has no `scene`"))?;

        let mut env = Env::new(&self.model, t);
        self.bind_document(&mut env)?;
        // The rig is evaluated in this scope like everything else, so a
        // lighting field may read the model and the shading chain becomes
        // something a document can drive.
        let lighting = self.rig(&env);

        let mut builder = Builder::new();
        let root_props = self.props("scene", scene.span, &scene.props, &env)?;
        // The scene is an element like any other, so the size it declares is a
        // property rather than a header. `scene 840 x 340` was a special form
        // in the grammar and is `size = (840px, 340px)` now.
        let (w, h) = match root_props.opt_pair(Prop::Size) {
            Some((w, h)) => {
                (Self::viewport_px(w, scene.span)?, Self::viewport_px(h, scene.span)?)
            }
            None => {
                return Err(Diag::new(scene.span, "a `scene` declares its `size`")
                    .note("`scene { size = (840px, 340px) }`"));
            }
        };
        let root_style = build::style_of(&root_props, Layout::Stack)?.fill();
        let mut root = Node::new(root_style);
        if let Some(f) = root_props.opt_finish(Prop::Finish) {
            root = Node::fill(build::style_of(&root_props, Layout::Stack)?.fill(), f);
        }
        root.relief = build::relief_of(&root_props)?;
        // A scene's bag was never checked, so `albeedo = theme.bg` loaded
        // clean and the backdrop was quietly not what was asked for.
        self.drain(&root_props);

        builder.build(root, |b| self.items(&scene.body, b, &mut env));
        self.strip_unbound(builder.tree_mut());

        let tree = builder.tree();
        let solved = layout::solve(tree, Size::new(w, h), metrics);
        let list = display::flatten(tree, &solved);
        Ok(fairlightui_io::Scene::new(list, self.materials.clone(), lighting))
    }

    /// Interactivity follows from bindability.
    ///
    /// A registry widget declares its own `Actions` -- the Rust `knob` is
    /// always adjustable, because in Rust a caller who builds one means it.
    /// In a document the question is settled by whether a `bind` named a slot
    /// to write, and that cannot be known while the widget is being built:
    /// `bind` sits on the element, the actions sit on a node several levels
    /// inside it. So it is decided here, over the finished tree, in one place.
    ///
    /// The role, label and value survive. A read-only knob is not mute; it is
    /// a knob nobody bound, and it should still announce what it is showing.
    fn strip_unbound(&self, tree: &mut fairlightui_core::node::Tree) {
        let bound = self.bindings.borrow();
        for i in 0..tree.len() {
            let node = tree.node_mut(fairlightui_core::node::NodeId(i as u32));
            let Some(id) = node.id else { continue };
            if node.semantics.actions.is_empty() {
                continue;
            }
            if !bound.iter().any(|(k, _)| *k == id) {
                node.semantics.actions = fairlightui_core::semantics::Actions::NONE;
            }
        }
    }

    /// Walk a block, which is where `let`, `if` and `for` live.
    /// Build a block's items, recovering from each on its own.
    ///
    /// Nothing here returns an error, and that is what makes element scope
    /// work at all. An element that fails after its node is attached would
    /// have to be unlinked from a tree that has no way to unlink anything --
    /// so instead nothing fails after attaching: every item catches its own
    /// failure, so the `kids` closure a container is given always succeeds,
    /// so a container never fails once it has committed.
    fn items(&self, items: &[ast::Item], b: &mut Builder, env: &mut Env<'_>) {
        let mark = env.mark();
        for item in items {
            match item {
                ast::Item::Let(name, e) => match eval(e, env) {
                    Ok(v) => env.push(name, v),
                    // Unbound rather than bound to nothing: a later use is a
                    // bare name, which the property that receives it reports
                    // in its own terms.
                    Err(d) => self.damaged(d, "leaving the name unbound"),
                },
                ast::Item::If { cond, then, otherwise } => {
                    match eval(cond, env).and_then(|c| {
                        c.as_bool().ok_or_else(|| {
                            Diag::new(
                                cond.span,
                                format!("a condition is true or false, not {}", c.kind()),
                            )
                        })
                    }) {
                        Ok(taken) => self.items(if taken { then } else { otherwise }, b, env),
                        Err(d) => self.damaged(d, "drawing neither arm"),
                    }
                }
                ast::Item::For { index, binding, seq, body, span } => {
                    let each = eval(seq, env).and_then(|s| match &s {
                        Value::List(xs) => Ok(xs.to_vec()),
                        // A range is iterable, which is what `for i in 0 .. 8`
                        // relies on. Half-open, as the loop reads.
                        Value::Range(lo, hi) => {
                            Ok((*lo as i64..*hi as i64).map(|i| Value::num(i as f32)).collect())
                        }
                        other => Err(Diag::new(
                            *span,
                            format!("`for` needs a list or a range, found {}", other.kind()),
                        )),
                    });
                    match each {
                        Err(d) => self.damaged(d, "drawing no repetitions"),
                        Ok(items) => {
                            for (i, v) in items.into_iter().enumerate() {
                                let inner = env.mark();
                                if let Some(ix) = index {
                                    env.push(ix, Value::num(i as f32));
                                }
                                env.push(binding, v);
                                self.items(body, b, env);
                                env.truncate(inner);
                            }
                        }
                    }
                }
                ast::Item::Element(e) => self.element(e, b, env),
            }
        }
        env.truncate(mark);
    }

    /// Report damage that cost something, and say what was drawn instead.
    fn damaged(&self, d: Diag, instead: &str) {
        self.warn(d.lowered().note(instead));
    }

    /// Build one element, or a placeholder where it could not be built.
    ///
    /// Element-scope damage: what is lost is this subtree and not the frame.
    /// The placeholder takes the element's own layout properties where there
    /// are any, so the hole is the size and in the place the element would
    /// have been -- see `build::placeholder`.
    fn element(&self, e: &ast::Element, b: &mut Builder, env: &mut Env<'_>) {
        let Some(ctor) = build::lookup(&e.name) else {
            self.damaged(
                Diag::new(e.span, format!("`{}` is not an element", e.name))
                    .about("not an element")
                    .did_you_mean(&e.name, build::ELEMENTS.iter().copied())
                    .note(format!("available: {}", build::ELEMENTS.join(" "))),
                "drawing a placeholder in its place",
            );
            b.leaf(build::placeholder(None));
            return;
        };

        // `bind` is resolved from the AST rather than the value, because what
        // is wanted is the slot's *name* and evaluating it would give its
        // contents. This is the whole data model: `bind` names the slot a
        // control reads for its display and writes when the user acts.
        let bound = match self.bind_of(e, env) {
            Ok(b) => b,
            Err(d) => {
                self.damaged(d, "drawing a placeholder in its place");
                b.leaf(build::placeholder(None));
                return;
            }
        };

        // Nothing to read the placeholder's own box off yet: a property whose
        // expression will not evaluate takes the whole bag with it.
        let props = match self.props(&e.name, e.span, &e.props, env) {
            Ok(p) => p,
            Err(d) => {
                self.damaged(d, "drawing a placeholder in its place");
                b.leaf(build::placeholder(None));
                return;
            }
        };

        let cell = RefCell::new(env);
        let mut kids = |b: &mut Builder| -> Result<(), Diag> {
            let mut env = cell.borrow_mut();
            self.items(&e.body, b, &mut env);
            Ok(())
        };
        let out = ctor(b, &props, &bound, &mut kids);

        match out {
            // Recorded after the build rather than before it. While a failed
            // element cost the whole frame there was nothing to leave behind;
            // now there is, and a binding for an id that never reached the
            // display list is a slot nothing can write.
            Ok(_) => {
                // `bind` is claimed on every element, since the document
                // resolves it rather than the element -- but only an element
                // that can be routed to has an `id` to record it against.
                // `meter`, `stereo_meter`, `panel` and `heading` have none.
                if let Some(slot) = &bound.slot
                    && props.declares(Prop::Id)
                    && let Some(id) = props.opt_id(Prop::Id)
                {
                    self.bindings.borrow_mut().push((
                        id,
                        Binding {
                            slot: slot.clone(),
                            payload: bound.payload.clone(),
                            alt_payload: bound.alt_payload.clone(),
                        },
                    ));
                }
            }
            Err(d) => {
                self.damaged(d, "drawing a placeholder in its place");
                // Before the drain, because the placeholder reads this same
                // bag to find the box the element would have had, and the
                // readers warn where a property will not read. Drained first,
                // those went into a bag nobody took: lost in lax, and
                // invisible to `--strict`.
                b.leaf(build::placeholder(Some(&props)));
            }
        }
        self.drain(&props);
    }

    /// Move whatever the property bag repaired into the document's own list,
    /// where it is deduplicated and rendered against the source.
    fn drain(&self, p: &Props) {
        for d in p.take_warnings() {
            self.warn(d);
        }
    }

    /// Resolve `bind` to a slot name and the value it holds.
    fn bind_of(&self, e: &ast::Element, env: &Env<'_>) -> Result<Bound, Diag> {
        let Some(prop) = e.props.iter().find(|p| p.name == "bind") else {
            return Ok(Bound::default());
        };
        let slot = match &prop.value.kind {
            ast::ExprKind::Field(base, name)
                if matches!(&base.kind, ast::ExprKind::Name(r) if r == "model") =>
            {
                name.clone()
            }
            ast::ExprKind::Index(base, ix)
                if matches!(&base.kind, ast::ExprKind::Name(r) if r == "model") =>
            {
                match eval(ix, env)? {
                    Value::Str(s) => s.as_str().to_string(),
                    Value::Name(n) => n.to_string(),
                    other => {
                        return Err(Diag::new(
                            ix.span,
                            format!("a model slot is named by a string, found {}", other.kind()),
                        ));
                    }
                }
            }
            _ => {
                return Err(Diag::new(prop.value.span, "`bind` names a model slot")
                    .note("it is written `bind = model.attack` or `bind = model[p.slot]`"));
            }
        };

        let held = self.model.get(&slot).cloned().ok_or_else(|| {
            Diag::new(prop.value.span, format!("no model slot named `{slot}`"))
                .did_you_mean(&slot, self.model.names())
        })?;

        // `value` on an activatable control is the payload an activation
        // writes, not what the control displays -- "activate" carries none. A
        // layout box with one is a button assembled by hand. `alt_value` is
        // the same for a right click.
        let payload_of = |name: &str| -> Result<Option<Value>, Diag> {
            match e.props.iter().find(|p| p.name == name) {
                Some(p) if matches!(e.name.as_str(), "button" | "row" | "column" | "stack") => {
                    Ok(Some(eval(&p.value, env)?))
                }
                _ => Ok(None),
            }
        };
        let payload = payload_of("value")?;
        let alt_payload = payload_of("alt_value")?;
        let active = payload.as_ref().map(|p| held.equals(p)).unwrap_or(false);
        Ok(Bound { slot: Some(slot), value: held.as_num().unwrap_or(0.0), payload, alt_payload, active })
    }

    fn props(
        &self,
        element: &str,
        span: Span,
        props: &[ast::Prop],
        env: &Env<'_>,
    ) -> Result<Props, Diag> {
        let mut entries = Vec::with_capacity(props.len());
        for p in props {
            entries.push(Entry {
                prop: Prop::from_name(&p.name),
                name: p.name.clone(),
                value: eval(&p.value, env)?,
                name_span: p.name_span,
                span: p.value.span,
            });
        }
        let out = Props::new(element, span, entries, self.materials.clone());
        // `bind` is the document's business rather than the element's, so it
        // is marked read before the element ever sees the bag.
        out.claim(Prop::Bind);
        Ok(out)
    }

    /// Apply one intent. This is the whole of `update` for a self-contained
    /// document.
    pub fn apply(&mut self, action: Action) {
        let binding = |id: Id| -> Option<Binding> {
            self.bindings.borrow().iter().find(|(k, _)| *k == id).map(|(_, b)| b.clone())
        };
        match action {
            Action::Begin { id } => {
                if let Some(b) = binding(id) {
                    self.pending = self.model.get(&b.slot).cloned().map(|v| (id, v));
                }
            }
            Action::SetValue { id, normalized } => {
                if let Some(b) = binding(id) {
                    self.model.set(&b.slot, Value::Num(normalized, Unit::None));
                }
            }
            Action::End { id } => {
                if self.pending.as_ref().map(|(k, _)| *k) == Some(id) {
                    self.pending = None;
                }
                self.stroke = None;
            }
            Action::Cancel { id } => {
                if let Some((k, v)) = self.pending.take()
                    && k == id
                    && let Some(b) = binding(id)
                {
                    self.model.set(&b.slot, v);
                }
            }
            Action::Activate { id } | Action::AltActivate { id } => {
                let alt = matches!(action, Action::AltActivate { .. });
                if let Some(b) = binding(id)
                    && let Some(v) = if alt { b.alt_payload } else { b.payload }
                {
                    // Kept for a stroke, which only a stroked control begins,
                    // and dropped at the `End` every gesture finishes with.
                    self.stroke = self.model.get(&b.slot).cloned().map(|from| (from, v.clone()));
                    self.model.set(&b.slot, v);
                }
            }
            Action::StrokeOver { id } => {
                if let Some((from, to)) = self.stroke.clone()
                    && let Some(b) = binding(id)
                    && self.model.get(&b.slot).is_some_and(|v| v.equals(&from))
                {
                    self.model.set(&b.slot, to);
                }
            }
        }
    }
}

/// A document as a `fairlightui_view::App`, so one line hosts it.
///
/// Lives here rather than in the view crate because the view depends on this
/// one; a broken document draws its last good scene rather than dying, which
/// is what an edit-look loop needs.
pub struct Hosted {
    pub doc: Document,
    last: RefCell<Option<fairlightui_io::Scene>>,
    error: RefCell<Option<String>>,
}

impl Hosted {
    pub fn new(doc: Document) -> Self {
        Hosted { doc, last: RefCell::new(None), error: RefCell::new(None) }
    }

    /// The diagnostic from the most recent failed frame, if any.
    pub fn error(&self) -> Option<String> {
        self.error.borrow().clone()
    }

    pub fn frame(&self, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        match self.doc.scene(t, metrics) {
            Ok(s) => {
                *self.error.borrow_mut() = None;
                *self.last.borrow_mut() = Some(s.clone());
                s
            }
            // In an edit-look loop a broken document is a normal state, not an
            // exception: keep the last good picture and report over it.
            Err(msg) => {
                *self.error.borrow_mut() = Some(msg);
                self.last.borrow().clone().unwrap_or_else(|| {
                    fairlightui_io::Scene::new(
                        Default::default(),
                        self.doc.materials().clone(),
                        *self.doc.lighting(),
                    )
                })
            }
        }
    }
}

/// A rig field's value, in the unit the rig stores it in.
///
/// Angles are kept in degrees and lengths in pixels, which is what `Lighting`
/// holds; the sentences are `props`'s and `check::satisfies`'s, so that the
/// same mistake written in a `lighting` block and in an element reads the same
/// and is counted once.
fn rig_number(want: schema::Want, v: &Value, name: Prop, span: Span) -> Result<f32, Diag> {
    let described = v.described();
    let no = |wanted: &str| {
        Err(Diag::new(span, format!("`{name}` is {wanted}, and this is {described}"))
            .about(described.clone()))
    };
    match (want, v) {
        (schema::Want::Ratio, Value::Num(x, Unit::None)) => Ok(*x),
        (schema::Want::Ratio, _) => no("a number with no unit"),
        (schema::Want::Angle, Value::Num(x, u)) if u.is_angle() => {
            Ok(u.to_radians(*x).to_degrees())
        }
        (schema::Want::Angle, _) => no("an angle"),
        (schema::Want::Length, Value::Num(x, Unit::Px)) => Ok(*x),
        (schema::Want::Length, _) => no("a length"),
        (other, _) => unreachable!("a rig field wants {other:?}"),
    }
}

/// The complaint for a name the rig does not have, in one place because two
/// things make it: this, and the check pass at load.
fn unknown_rig_field(p: &ast::Prop) -> Diag {
    let names: Vec<&str> = schema::LIGHTING.iter().map(|s| s.name.name()).collect();
    Diag::new(p.name_span, format!("the rig has no `{}`", p.name))
        .about("not a field of the rig")
        .did_you_mean(&p.name, names.iter().copied())
        .note(format!("available: {}", names.join(" ")))
}

/// `radial`, or `linear(angle)`.
fn grain_of(v: &Value, span: Span) -> Result<Grain, Diag> {
    match v {
        Value::Name(n) if &**n == "radial" => Ok(Grain::Radial),
        Value::Name(n) if &**n == "linear" => Ok(Grain::Linear(0.0)),
        Value::Call(n, a) if &**n == "linear" => match a.first() {
            Some(Value::Num(x, u)) if u.is_angle() => Ok(Grain::Linear(u.to_radians(*x))),
            None => Ok(Grain::Linear(0.0)),
            _ => Err(Diag::new(span, "a grain's direction is an angle")
                .about("not an angle")
                .help("an angle is written `55deg` or `1.5rad`")),
        },
        _ => Err(Diag::new(span, "`grain` is `radial` or `linear(angle)`").about("not a grain")),
    }
}

/// The complaint for a name a material does not have.
fn unknown_material_field(p: &ast::Prop) -> Diag {
    let names: Vec<&str> = schema::MATERIAL.iter().map(|s| s.name.name()).collect();
    Diag::new(p.name_span, format!("a material has no `{}`", p.name))
        .about("not a field of a material")
        .did_you_mean(&p.name, names.iter().copied())
        .note(format!("available: {}", names.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::FixedMetrics;

    fn doc(src: &str) -> Document {
        Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{src}\n{e}"))
    }

    fn drawn(d: &Document) -> fairlightui_io::Scene {
        let mut m = FixedMetrics::default();
        d.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Whatever a document refuses to load for.
    fn refused(src: &str) -> String {
        Document::parse("t.fui", src).err().unwrap_or_else(|| panic!("it loaded:\n{src}"))
    }

    // -- how the blocks compose --------------------------------------------

    #[test]
    fn a_document_has_one_scene() {
        assert!(refused("scene { size = (10px,10px) }\nscene { size = (20px,20px) }")
            .contains("one `scene`"));
    }

    /// A repeated block merges, and a name written twice takes the last.
    ///
    /// Three of the four did this and `lighting` replaced instead, throwing
    /// away every field of the block above it without a word. The primer said
    /// all four replaced, which was backwards for the three.
    #[test]
    fn a_repeated_block_merges_into_the_first() {
        let d = doc("model { a = 1 }\nmodel { a = 2, b = 3 }\nscene { size = (10px,10px) }");
        assert_eq!(d.model.get("a").and_then(|v| v.as_num()), Some(2.0), "the last wins");
        assert_eq!(d.model.get("b").and_then(|v| v.as_num()), Some(3.0), "the first survives");

        let d = doc("lighting { ambient = 0.9 }\nlighting { exposure = 2 }\n\
                     scene { size = (10px,10px) }");
        assert_eq!(d.lighting().ambient, 0.9, "the first block was thrown away");
        assert_eq!(d.lighting().exposure, 2.0);

        let d = doc("materials { a = { roughness = 0.1 } }\n\
                     materials { b = { roughness = 0.2 } }\nscene { size = (10px,10px) }");
        assert!(d.materials().find("a").is_some() && d.materials().find("b").is_some());
    }

    // -- what may read what ------------------------------------------------

    /// `materials`, then the model's initial values, then the palette, then
    /// the `let`s in order, then the rig, then the tree.
    ///
    /// The order is what decides which of these compile, and it is the sort of
    /// thing that is obvious until someone reorders two lines.
    #[test]
    fn a_palette_entry_may_read_the_model_and_a_let_may_read_the_palette() {
        // A palette entry reads the model, because the model binds first.
        doc("model { c = 0.1 }\npalette { p = { emission = #4fc3f7 * model.c } }\n\
             scene { size = (10px,10px) }");
        // A `let` reads the palette, because the palette binds before the lets.
        doc("palette { p = indicator(#4fc3f7) }\nlet q = p * 0.5\n\
             scene { size = (10px,10px) }");
        // And an earlier `let`, because they bind in the order written.
        let d = doc("let a = 12px\nlet b = a\nscene { size = (b, 10px) }");
        assert_eq!(drawn(&d).display.viewport.w, 12.0);
    }

    #[test]
    fn a_let_cannot_read_one_written_below_it() {
        // Not an error where it is written -- a bare name is how `dome` and
        // `own` reach the property that reads them -- so it surfaces where the
        // name fails to mean anything.
        let d = doc("let a = b\nlet b = 12px\nscene { size = (a, 10px) }");
        let mut m = FixedMetrics::default();
        assert!(d.scene(0.0, &mut m).is_err());
    }

    // -- the seed rig ------------------------------------------------------

    /// `lighting()` is the rig the document opened on, not the rig a frame was
    /// drawn by: a field may read the model, and the model moves.
    #[test]
    fn the_seed_rig_is_what_the_document_opened_on() {
        let d = doc("model { k = 1 }\nlighting { exposure = model.k }\n\
                     scene { size = (10px,10px) }");
        assert_eq!(d.lighting().exposure, 1.0);
        assert_eq!(drawn(&d).lighting.exposure, 1.0);

        let mut d = d;
        d.model.set("k", crate::value::Value::num(2.0));
        assert_eq!(drawn(&d).lighting.exposure, 2.0, "the frame's rig follows the model");
        assert_eq!(d.lighting().exposure, 1.0, "the seed does not");
    }

    // -- bindings ----------------------------------------------------------

    /// The slot a control writes, which is how an application routes its own
    /// intents rather than letting the document own the state.
    #[test]
    fn a_binding_names_the_slot_a_control_writes() {
        let d = doc("model { gain = 0.5 }\nscene { size = (100px,100px)\n  \
                     knob { id = g; bind = model.gain } }");
        drawn(&d);
        let b = d.binding_of(Id::new("g")).expect("the knob's binding");
        assert_eq!(b.slot, "gain");
        assert!(b.payload.is_none(), "a knob is adjusted, not activated");

        // A button carries what activating it writes.
        let d = doc("model { tab = 0 }\nscene { size = (100px,100px)\n  \
                     button { id = tab; bind = model.tab; value = 2; label = \"X\" } }");
        drawn(&d);
        let b = d.binding_of(Id::new("tab")).expect("the button's binding");
        assert_eq!(b.payload.and_then(|v| v.as_num()), Some(2.0));

        assert!(d.binding_of(Id::new("nobody")).is_none());
    }

    /// `t` is the clock and is in scope everywhere, so it is not a name.
    ///
    /// `id = t` reads as the time in seconds rather than as an identifier,
    /// which is the sort of thing that would be a mystery at a gesture and is
    /// a sentence at load.
    #[test]
    fn the_clock_is_not_available_as_an_id() {
        let d = doc("model { x = 0.5 }\nscene { size = (100px,100px)\n  \
                     knob { id = t; bind = model.x } }");
        drawn(&d);
        let ws = d.take_warnings().concat();
        assert!(ws.contains("`id` is a name, and this is a bare number"), "{ws}");
    }

    /// An element that could not be built records no binding.
    ///
    /// It used to record one before building, on the reasoning that a failed
    /// widget left nothing behind because the whole frame was discarded. The
    /// frame is not discarded any more.
    #[test]
    fn a_control_that_became_a_placeholder_binds_nothing() {
        // No `label` is fine; no `id` is not, and a knob without one cannot be
        // built at all.
        let d = doc("model { gain = 0.5 }\nscene { size = (100px,100px)\n  \
                     knob { bind = model.gain } }");
        drawn(&d);
        assert!(d.binding_of(Id::new("gain")).is_none());
        assert!(!d.take_warnings().is_empty(), "it should have said so");
    }

    // -- recovery, item by item --------------------------------------------

    /// Each kind of item repairs itself, which is what keeps a container from
    /// failing after its node is attached.
    #[test]
    fn a_broken_item_costs_that_item_and_not_its_siblings() {
        for (what, body) in [
            ("a let", "let x = nope.field\n    stack { w = 8px; h = 8px; finish = theme.bg_panel }"),
            ("an if", "if 4px { stack { w = 1px } }\n    \
                       stack { w = 8px; h = 8px; finish = theme.bg_panel }"),
            ("a for", "for x in 4px { stack { w = 1px } }\n    \
                       stack { w = 8px; h = 8px; finish = theme.bg_panel }"),
        ] {
            let d = doc(&format!("scene {{ size = (40px,40px)\n    {body} }}"));
            let s = drawn(&d);
            let painted = s.display.cmds.iter().filter(|c| c.physical().is_some()).count();
            assert!(painted >= 1, "{what} took its sibling with it");
            assert!(!d.take_warnings().is_empty(), "{what} said nothing");
        }
    }

    // -- writes ------------------------------------------------------------

    #[test]
    fn a_document_without_a_model_block_is_a_picture() {
        let d = doc("scene { size = (10px,10px)\n  stack { w = 4px } }");
        assert!(d.model.is_empty());
        drawn(&d);
    }
}
