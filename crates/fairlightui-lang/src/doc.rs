//! A loaded document: evaluate to a scene, route intents back to the model.

use std::cell::RefCell;

use fairlightui_core::build::Builder;
use fairlightui_core::display;
use fairlightui_core::geom::Size;
use fairlightui_core::layout;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::{Id, Layout, Node};
use fairlightui_core::surface::{Grain, Material, MaterialTable};
use fairlightui_core::text::{Str, TextMeasure};
use fairlightui_core::ui::Action;
use fairlightui_widgets::theme;

use crate::ast;
use crate::build::{self, Bound};
use crate::diag::{Diag, Span};
use crate::env::{Env, Model, eval};
use crate::lex::Unit;
use crate::props::{Entry, Props};
use crate::value::Value;

/// What a control's id was bound to, so an intent can be applied.
#[derive(Clone, Debug)]
pub struct Binding {
    pub slot: String,
    /// What an `Activate` writes. `None` for a continuous control, whose
    /// `SetValue` carries its own.
    pub payload: Option<Value>,
}

/// A parsed document, ready to evaluate.
pub struct Document {
    ast: ast::Document,
    src: String,
    path: String,
    materials: MaterialTable,
    lighting: Lighting,
    /// The document's own state, when it declares a `model` block. An
    /// application that owns its state binds against that instead.
    pub model: Model,
    /// Filled in during evaluation, read by `apply`. `RefCell` because
    /// `scene` takes `&self`, which is the same shape `SceneFile` uses.
    bindings: RefCell<Vec<(Id, Binding)>>,
    /// The value a gesture started from, so `Cancel` can restore it.
    pending: Option<(Id, Value)>,
    /// Named colours, resolved once. Each declared its kind, which is the
    /// distinction the toolkit is built on, so they arrive already typed.
    palette: Vec<(String, Value)>,
}

impl Document {
    pub fn parse(path: impl Into<String>, src: impl Into<String>) -> Result<Document, String> {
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
            palette: Vec::new(),
        };
        doc.prepare().map_err(|d| d.render(&doc.path, &doc.src))?;
        Ok(doc)
    }

    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Document, String> {
        let p = path.as_ref();
        let src = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        Document::parse(p.display().to_string(), src)
    }

    pub fn lighting(&self) -> &Lighting {
        &self.lighting
    }

    pub fn materials(&self) -> &MaterialTable {
        &self.materials
    }

    /// The slot a control writes, for an application routing its own intents.
    pub fn binding_of(&self, id: Id) -> Option<Binding> {
        self.bindings.borrow().iter().find(|(k, _)| *k == id).map(|(_, b)| b.clone())
    }

    /// The rig, the extra materials, the palette and the model's initial
    /// values -- everything that is fixed for the document's lifetime.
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
                let v = eval(&p.value, &env)?;
                let num = || {
                    v.as_num().ok_or_else(|| {
                        Diag::new(p.value.span, format!("`{}` is a number", p.name))
                    })
                };
                match p.name.as_str() {
                    "roughness" => m.roughness = num()?,
                    "metallic" => m.metallic = num()?,
                    "specular" => m.specular = num()?,
                    "anisotropy" => m.anisotropy = num()?,
                    "grain" => {
                        m.grain = match &v {
                            Value::Name(n) if &**n == "radial" => Grain::Radial,
                            Value::Name(n) if &**n == "linear" => Grain::Linear(0.0),
                            Value::Call(n, a) if &**n == "linear" => {
                                Grain::Linear(a.first().and_then(Value::as_num).unwrap_or(0.0))
                            }
                            _ => {
                                return Err(Diag::new(
                                    p.value.span,
                                    "`grain` is `radial` or `linear(angle)`",
                                ));
                            }
                        }
                    }
                    other => {
                        return Err(Diag::new(
                            p.name_span,
                            format!("a material has no `{other}`"),
                        )
                        .note("available: roughness metallic specular anisotropy grain"));
                    }
                }
            }
            let _ = span;
            self.materials.push(m);
        }

        for p in &self.ast.lighting.clone() {
            let v = eval(&p.value, &env)?;
            let num = || {
                v.as_num()
                    .ok_or_else(|| Diag::new(p.value.span, format!("`{}` is a number", p.name)))
            };
            match p.name.as_str() {
                "key_azimuth" => self.lighting.key_azimuth_deg = num()?,
                "key_elevation" => self.lighting.key_elevation_deg = num()?,
                "key_intensity" => self.lighting.key_intensity = num()?,
                "ambient" => self.lighting.ambient = num()?,
                "exposure" => self.lighting.exposure = num()?,
                "specular" => self.lighting.specular = num()?,
                "relief" => self.lighting.relief = num()?,
                "ao_strength" => self.lighting.ao_strength = num()?,
                // A flag: the rig is normalized so a flat surface returns its
                // albedo unchanged, which is what lets a palette be picked by
                // eye. It is the default, so this only ever confirms it.
                "normalize" => {}
                other => {
                    return Err(Diag::new(p.name_span, format!("the rig has no `{other}`")).note(
                        "available: key_azimuth key_elevation key_intensity ambient \
                         exposure specular relief ao_strength normalize",
                    ));
                }
            }
        }

        for (name, kind, e) in &self.ast.palette.clone() {
            let v = eval(e, &env)?;
            let hex = match &v {
                Value::Hex(h) => *h,
                // Already a typed colour, so the declaration is redundant but
                // harmless: a palette may alias a theme entry.
                _ => {
                    self.palette.push((name.clone(), v));
                    continue;
                }
            };
            let typed = match kind {
                ast::PaletteKind::Albedo => Value::Albedo(
                    fairlightui_core::paint_kind::Albedo::checked_hex(hex)
                        .map_err(|why| Diag::new(e.span, why).note(
                            "this entry is declared `albedo`; something this bright is \
                             an emitter, so declare it `emission`",
                        ))?,
                ),
                ast::PaletteKind::Emission => {
                    Value::Emission(fairlightui_core::paint_kind::Emission::hex(hex))
                }
            };
            self.palette.push((name.clone(), typed));
        }

        for (name, init, _) in &self.ast.model.clone() {
            let v = eval(init, &env)?;
            self.model.set(name, v);
        }
        Ok(())
    }

    /// Build one frame.
    pub fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> Result<fairlightui_io::Scene, String> {
        self.try_scene(t, metrics).map_err(|d| d.render(&self.path, &self.src))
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
        // The palette binds first, so a `let` may build on a named colour.
        for (name, v) in &self.palette {
            env.push(name, v.clone());
        }
        // Document `let`s are in scope everywhere, and a later one may use an
        // earlier, so they bind in order.
        for (name, e) in &self.ast.lets {
            let v = eval(e, &env)?;
            env.push(name, v);
        }

        let w = eval(&scene.width, &env)?.as_num().unwrap_or(0.0);
        let h = eval(&scene.height, &env)?.as_num().unwrap_or(0.0);

        let mut builder = Builder::new();
        let mut err = None;
        let root_props = self.props("scene", scene.span, &scene.props, &[], &env)?;
        let root_style = build::style_of(&root_props, Layout::Stack)?.fill();
        let mut root = Node::new(root_style);
        if let Some(a) = root_props.opt_albedo("albedo")? {
            root = Node::fill(
                build::style_of(&root_props, Layout::Stack)?.fill(),
                a.color(),
            );
        }
        root.surface = build::surface_of(&root_props, 0.0)?;

        builder.build(root, |b| {
            if let Err(e) = self.items(&scene.body, b, &mut env) {
                err = Some(e);
            }
        });
        if let Some(e) = err {
            return Err(e);
        }
        self.strip_unbound(builder.tree_mut());

        let tree = builder.tree();
        let solved = layout::solve(tree, Size::new(w, h), metrics);
        let list = display::flatten(tree, &solved);
        Ok(fairlightui_io::Scene::new(list, self.materials.clone(), self.lighting))
    }

    /// Interactivity follows from bindability.
    ///
    /// A registry widget declares its own `Actions` -- the Rust `knob` is
    /// always adjustable, because in Rust a caller who builds one means it.
    /// In a document the question is settled by whether a `bind:` named a slot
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
    fn items(&self, items: &[ast::Item], b: &mut Builder, env: &mut Env<'_>) -> Result<(), Diag> {
        let mark = env.mark();
        for item in items {
            match item {
                ast::Item::Let(name, e) => {
                    let v = eval(e, env)?;
                    env.push(name, v);
                }
                ast::Item::If { cond, then, otherwise } => {
                    let c = eval(cond, env)?;
                    let taken = c.as_bool().ok_or_else(|| {
                        Diag::new(cond.span, format!("a condition is true or false, not {}", c.kind()))
                    })?;
                    self.items(if taken { then } else { otherwise }, b, env)?;
                }
                ast::Item::For { index, binding, seq, body, span } => {
                    let s = eval(seq, env)?;
                    let items: Vec<Value> = match &s {
                        Value::List(xs) => xs.to_vec(),
                        // A range is iterable, which is what `for i in 0 .. 8`
                        // relies on. Half-open, as the loop reads.
                        Value::Range(lo, hi) => {
                            (*lo as i64..*hi as i64).map(|i| Value::num(i as f32)).collect()
                        }
                        other => {
                            return Err(Diag::new(
                                *span,
                                format!("`for` needs a list or a range, found {}", other.kind()),
                            ));
                        }
                    };
                    for (i, v) in items.into_iter().enumerate() {
                        let inner = env.mark();
                        if let Some(ix) = index {
                            env.push(ix, Value::num(i as f32));
                        }
                        env.push(binding, v);
                        self.items(body, b, env)?;
                        env.truncate(inner);
                    }
                }
                ast::Item::Element(e) => self.element(e, b, env)?,
            }
        }
        env.truncate(mark);
        Ok(())
    }

    fn element(&self, e: &ast::Element, b: &mut Builder, env: &mut Env<'_>) -> Result<(), Diag> {
        let Some(ctor) = build::lookup(&e.name) else {
            return Err(Diag::new(e.span, format!("`{}` is not an element", e.name))
                .did_you_mean(&e.name, build::ELEMENTS.iter().map(|s| s.to_string()))
                .note(format!("available: {}", build::ELEMENTS.join(" "))));
        };

        // `bind:` is resolved from the AST rather than the value, because what
        // is wanted is the slot's *name* and evaluating it would give its
        // contents. This is the whole data model: `bind:` names the slot a
        // control reads for its display and writes when the user acts.
        let bound = self.bind_of(e, env)?;

        let mut args = Vec::with_capacity(e.args.len());
        for a in &e.args {
            args.push((eval(a, env)?, a.span));
        }
        let props = self.props(&e.name, e.span, &e.props, &args, env)?;

        // Recording the binding before building means a widget that fails
        // still leaves nothing behind, since the whole frame is discarded.
        if let Some(slot) = &bound.slot
            && let Some(id) = props.opt_id("id")?
        {
            self.bindings
                .borrow_mut()
                .push((id, Binding { slot: slot.clone(), payload: bound.payload.clone() }));
        }

        let mut inner: Result<(), Diag> = Ok(());
        // The child closure borrows `env` mutably, so it is moved in and the
        // error comes back out rather than being returned through the FnMut.
        let cell = RefCell::new(env);
        let mut kids = |b: &mut Builder| -> Result<(), Diag> {
            let mut env = cell.borrow_mut();
            self.items(&e.body, b, &mut env)
        };
        let out = ctor(b, &props, &bound, &mut kids);
        if let Err(d) = out {
            inner = Err(d);
        }
        inner
    }

    /// Resolve `bind:` to a slot name and the value it holds.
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
                    .note("it is written `bind:model.attack` or `bind:model[p.slot]`"));
            }
        };

        let held = self.model.get(&slot).cloned().ok_or_else(|| {
            Diag::new(prop.value.span, format!("no model slot named `{slot}`"))
                .did_you_mean(&slot, self.model.names().map(str::to_string))
        })?;

        // `value:` on an activatable control is the payload an activation
        // writes, not what the control displays -- "activate" carries none.
        let payload = match e.props.iter().find(|p| p.name == "value") {
            Some(p) if e.name == "button" => Some(eval(&p.value, env)?),
            _ => None,
        };
        let active = payload.as_ref().map(|p| held.equals(p)).unwrap_or(false);
        Ok(Bound { slot: Some(slot), value: held.as_num().unwrap_or(0.0), payload, active })
    }

    fn props(
        &self,
        element: &str,
        span: Span,
        props: &[ast::Prop],
        args: &[(Value, Span)],
        env: &Env<'_>,
    ) -> Result<Props, Diag> {
        let mut entries = Vec::with_capacity(props.len());
        for p in props {
            entries.push(Entry {
                name: p.name.clone(),
                value: eval(&p.value, env)?,
                name_span: p.name_span,
                span: p.value.span,
            });
        }
        let out =
            Props::new(element, span, entries, args.to_vec(), self.materials.clone());
        // `bind` is the document's business rather than the element's, so it
        // is marked read before the element ever sees the bag.
        out.claim("bind");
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
            }
            Action::Cancel { id } => {
                if let Some((k, v)) = self.pending.take()
                    && k == id
                    && let Some(b) = binding(id)
                {
                    self.model.set(&b.slot, v);
                }
            }
            Action::Activate { id } => {
                if let Some(b) = binding(id)
                    && let Some(v) = b.payload
                {
                    self.model.set(&b.slot, v);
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
