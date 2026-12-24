//! A loaded document: evaluate to a scene, route intents back to the model.

use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fairlightui_core::build::Builder;
use fairlightui_core::color::Color;
use fairlightui_core::display::{self, Cmd, DisplayList};
use fairlightui_core::edit::{self, TextEdit};
use fairlightui_core::finish::Finish;
use fairlightui_core::geom::{Corners, Rect, Size};
use fairlightui_core::layout;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::{Dim, Edges, Id, Node, NodeId, Paint, Tree};
use fairlightui_core::semantics::Stop;
use fairlightui_core::material::{Grain, Material, MaterialId, MaterialTable};
use fairlightui_core::source::{
    Derived, Drafted, Field, How, Insertion, Outline, Picked, Revision, Rig, Site, SourceEdit, SourceText, Sources, Use, UseOf,
};
use fairlightui_core::source::Written as WrittenDown;
use fairlightui_core::texture::{Pattern, SEED_MASK};
use fairlightui_core::text::{Available, Str, TextMeasure, TextSpec};
use fairlightui_core::ui::Action;

use crate::ast::{self, Scheme};
use crate::build::{self, Bound};
use crate::diag::{Diag, Span, Warnings};
use crate::files;
use fairlightui_vio::{DraftFs, DynFs, Fs};
use crate::history::{History, Revert};

mod explain;
pub use explain::described;
use crate::env::{Closed, Env, Inputs, Instance, MOST, Model, Read, Repairs, Slot, Trace, element_number, eval};
use crate::unit::Unit;
use crate::schema::{self, Prop};
use crate::props::{Entry, Props, This};
use crate::value::{FinishLits, Lit, Value};

/// What a control's id was bound to, so an intent can be applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    /// The slot it writes; `None` for a control that only says an event.
    pub slot: Option<String>,
    /// What a press says to the controller, for a control with `says`,
    /// which writes no slot.
    pub says: Option<Value>,
    /// Whether a press flips the slot, for a `checkbox`: what it writes is
    /// the slot's opposite when pressed, not when the frame was built.
    pub toggles: bool,
    /// What an `Activate` writes. `None` for a continuous control, whose
    /// `SetValue` carries its own.
    pub payload: Option<Value>,
    /// What an `AltActivate` writes, for a control a right click means
    /// something to.
    pub alt_payload: Option<Value>,
    /// The path of the component instance the control is in: `""` at the
    /// top, `board/` inside the instance whose id is `board`.
    pub instance: String,
    /// The element of the slot's list the control is bound to, for
    /// `bind = model.cells[i]`.
    pub index: Option<usize>,
    /// How many positions a gesture may leave it at, for `steps`.
    pub steps: Option<u32>,
    /// Whether it is turned off, so takes nothing an action would write.
    pub disabled: bool,
}

/// An instance a frame drew, as its controller needs to know it.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    /// Ending in `/`: `board/`.
    path: String,
    module: usize,
    slots: Vec<Slot>,
}

/// One file of a document: the document itself, or a component it uses.
struct Module {
    path: String,
    src: String,
    /// Where each line of `src` after the first starts, for the line a
    /// byte is on: asked for every literal a frame explains.
    breaks: Vec<usize>,
    ast: ast::Document,
    /// What `path` canonicalizes to in the document's files, which is how two
    /// `use`s of one file are told to be the same module.
    key: PathBuf,
    /// The module of the document this is written inside, for a component
    /// or definitions that are not a file of their own.
    outer: Option<usize>,
    /// Whether it is definitions, read by name, rather than a document or a
    /// component.
    defs: bool,
    /// Every element name it can use, as the alias and the module it names:
    /// its `use`s and its components, and for a component written inside a
    /// document, what that document can use above it.
    uses: Vec<(String, usize)>,
    /// Each model slot's initial value, which is an instance's own slot's
    /// value until something writes it, and which way it flows.
    /// Each slot's name, initial value, flow, and the type the check pass
    /// took it to hold, once it has.
    defaults: Vec<(String, Value, ast::Flow, Option<crate::check::Ty>)>,
    /// The type the check pass took each of its props to have. One typed a
    /// finish is made one where it is bound, as a theme role and a palette
    /// entry are, so that a record given for it answers as any finish does.
    prop_types: Vec<crate::check::Ty>,
    /// The materials it can name, each bound to its entry in the table: a
    /// component written inside a document's, then its own, a later one of
    /// a name shadowing an earlier. The prelude's are beneath every module,
    /// with its palette.
    materials: Vec<(String, MaterialId)>,
    /// The `lighting`, `palette` and `theme` blocks as each scheme sees them,
    /// by `Scheme::index`.
    views: [ast::Blocks; 2],
}

impl Module {
    /// The line byte `at` is on, from 1.
    fn line_of(&self, at: usize) -> u32 {
        self.breaks.partition_point(|&b| b <= at) as u32 + 1
    }
}

/// What a document is once it is loaded: everything a frame is drawn from
/// that no frame changes.
///
/// Split from [`Document`] so that what evaluates a frame, [`Pass`], can
/// reach this and its [`Env`] and nothing else. Whatever else a frame's
/// picture depends on -- the model, the clock, the pointer, the window, the
/// scheme -- is an [`Inputs`] the `Env` was given, so it is something an
/// `Env` was asked for.
struct Program {
    /// The document first, then every component it uses, each once, then the
    /// prelude.
    modules: Vec<Module>,
    /// Which of `modules` is the prelude.
    prelude: usize,
    /// The prelude's theme: every role there is, as the prelude says it looks
    /// in each scheme. Evaluated once per scheme, at load, since the prelude
    /// reads neither the model nor the clock.
    prelude_theme: [Rc<Vec<(String, Value)>>; 2],
    /// The prelude's palette, beneath every module's own names.
    prelude_palette: [Rc<Vec<(String, Value)>>; 2],
    /// How each entry of the prelude's theme and palette was made, for an
    /// editor to follow a role or a named colour into the prelude. Made the
    /// first time a pass explains, so a document nothing inspects never pays
    /// for it; see [`Program::prelude_explained`].
    prelude_explained: [OnceCell<PreludeExplained>; 2],
    /// Each expression asked to be explained, by where it is in the
    /// program and which module's it is: see [`Program::expression`].
    expressions: RefCell<rmx::rustc_hash::FxHashMap<(*const ast::Expr, usize), Rc<Expression>>>,
    /// Each list, tuple and record explained this pass, by what it holds,
    /// and what it is as an explanation says: see [`Program::described`].
    described: RefCell<rmx::rustc_hash::FxHashMap<Held, (Value, Arc<str>)>>,
    /// The prelude's rig, which the document's `lighting` block overrides.
    prelude_rig: [Lighting; 2],
    /// The prelude's table plus the document's own. Static, unlike the rig:
    /// a material id is baked into the display list, so the table is identity
    /// rather than value and there is nothing sensible for a frame to vary.
    /// Shared with every element's property bag, which reads names from it.
    materials: Rc<MaterialTable>,
    /// Where each material in the table is defined: its module, and its
    /// place in that module's `materials` block.
    material_defs: Vec<(MaterialId, usize, usize)>,
}

/// How each entry of the prelude's theme and palette, and each field of its
/// rig, was made, under one scheme, beside the values [`Program`] keeps.
#[derive(Clone)]
struct PreludeExplained {
    theme: Rc<Vec<Option<Arc<Derived>>>>,
    palette: Rc<Vec<Option<Arc<Derived>>>>,
    /// By the name a `lighting` block gives the field.
    lighting: Vec<(Arc<str>, Arc<Derived>)>,
}

/// A list, tuple or record, by its kind and where what it holds is.
type Held = (u8, *const u8);

/// What every frame that explains an expression says of it alike.
struct Expression {
    /// The expression as written.
    written: Arc<str>,
    /// Where it is made of nothing but what is written in it, how it was
    /// made and what it came to as a field shows it: see
    /// [`explain::constant`].
    constant: Option<Constant>,
}

struct Constant {
    derived: Arc<Derived>,
    /// What it came to, or nothing where that is what is written.
    shown: Arc<str>,
}

impl Program {
    /// What `v` is as an explanation says, remembered for a list, tuple or
    /// record until the pass is over: each read of a name bound to one says
    /// all of it.
    ///
    /// Each is held as long as it is remembered, so what it holds is not
    /// another's.
    fn described(&self, v: &Value) -> Arc<str> {
        let key = match v {
            Value::List(xs) => (0, xs.as_ptr() as *const u8),
            Value::Tuple(xs) => (1, xs.as_ptr() as *const u8),
            Value::Record(fs) => (2, fs.as_ptr() as *const u8),
            _ => return Arc::from(explain::described(v)),
        };
        if let Some((_, d)) = self.described.borrow().get(&key) {
            return d.clone();
        }
        let d: Arc<str> = Arc::from(explain::described(v));
        self.described.borrow_mut().insert(key, (v.clone(), d.clone()));
        d
    }

    /// What explaining `e`, written in the module `env` is in, says alike
    /// every time, worked out the first time anything asks.
    fn expression(&self, e: &ast::Expr, env: &Env<'_>) -> Rc<Expression> {
        let key = (e as *const ast::Expr, env.instance.module);
        if let Some(x) = self.expressions.borrow().get(&key) {
            return x.clone();
        }
        let src = &self.modules[env.instance.module].src;
        let written: Arc<str> = Arc::from(src.get(e.span.start..e.span.end).unwrap_or_default());
        let constant = explain::constant(e).then(|| {
            let value = eval(e, env).map(|v| shown(&v)).unwrap_or_else(|d| format!("will not read: {}", d.message));
            Constant { derived: explain::made(self, e, written.clone(), env), shown: Arc::from(same_or(&written, value)) }
        });
        let x = Rc::new(Expression { written, constant });
        self.expressions.borrow_mut().insert(key, x.clone());
        x
    }

    /// How the prelude's theme, palette and rig were made under `scheme`,
    /// explained the first time anything asks.
    ///
    /// Each entry is explained in the scope it was evaluated in at load: the
    /// prelude's materials, and the theme or palette above it, bound to the
    /// values load made of them.
    fn prelude_explained(&self, scheme: Scheme) -> &PreludeExplained {
        self.prelude_explained[scheme.index()].get_or_init(|| {
            let pm = self.prelude;
            let at = scheme.index();
            let empty = Model::new();
            let mut env = Env::new(Inputs { scheme, ..Inputs::at(&empty, 0.0) });
            env.instance = Rc::new(Instance { module: pm, ..Instance::default() });
            env.set_materials(self.materials.clone());
            let view = self.view(pm, scheme);
            let palette = &self.prelude_palette[at];
            let materials = palette.len() - view.palette.len();
            for (name, v) in &palette[..materials] {
                env.push(name, v.clone());
            }
            let theme = &self.prelude_theme[at];
            let mut theme_explained = Vec::new();
            for (i, p) in view.theme.iter().enumerate() {
                env.set_theme(Rc::new(theme[..i].to_vec()));
                theme_explained.push(Some(explain::explain(self, &p.value, &env)));
                env.set_theme_explained(Rc::new(theme_explained.clone()));
            }
            env.set_theme(theme.clone());
            let mut palette_explained = vec![None; materials];
            for ((name, e), (bound, v)) in view.palette.iter().zip(&palette[materials..]) {
                assert_eq!(name, bound, "the palette is kept in the order it is written");
                let how = explain::explain(self, e, &env);
                palette_explained.push(Some(how.clone()));
                env.push_explained(name, v.clone(), Some(how));
            }
            let lighting =
                view.lighting.iter().map(|p| (Arc::from(p.name.as_str()), explain::explain(self, &p.value, &env))).collect();
            PreludeExplained { theme: Rc::new(theme_explained), palette: Rc::new(palette_explained), lighting }
        })
    }

    /// The `lighting`, `palette` and `theme` of `module` in `scheme`.
    fn view(&self, module: usize, scheme: Scheme) -> &ast::Blocks {
        &self.modules[module].views[scheme.index()]
    }

    /// Every role the theme has, as the prelude declares them, which is the
    /// same in every scheme.
    fn theme_names(&self) -> Vec<String> {
        self.modules[self.prelude].views[0].theme.iter().map(|p| p.name.clone()).collect()
    }
}

/// A definitions module's names as a record, how it was made where the pass
/// explains, and what evaluating it read.
type Defined = (Value, Option<Arc<Derived>>, Option<Closed>);

/// A node an element with a `finish` built, the element's name, where its
/// `finish` is written and in which module, and the literals it was made
/// from.
type Finished = (NodeId, &'static str, Lit, Option<Arc<FinishLits>>);

/// What one evaluation of a document said, besides what it built.
///
/// Everything a [`Pass`] produces goes here, so what a pass did is this and
/// its tree; the document takes what it keeps once the pass is over.
struct Said {
    /// The module whose code is running, which is the one a warning is in.
    current: Cell<usize>,
    /// What was repaired rather than raised, and in which module.
    warnings: RefCell<Vec<(usize, Diag)>>,
    /// Every control's binding, by id.
    bindings: RefCell<Vec<(Id, Binding)>>,
    /// Every node built with a `carve`, where it was written and in which
    /// module, for saying which ids named no node once the scene is built.
    carving: RefCell<Vec<(fairlightui_core::node::NodeId, Span, usize)>>,
    /// Every node built with an `id`, where the id is written and in which
    /// module, for saying which ids name two nodes once the scene is built.
    named: RefCell<Vec<(fairlightui_core::node::NodeId, Span, usize)>>,
    /// The instances that have ids.
    instances: RefCell<Vec<Seen>>,
    /// Every instance's own slots and their defaults, which an intent stores
    /// where they are not stored yet.
    unwritten: RefCell<Vec<(String, Value)>>,
    /// Each definitions module's names as a record, by module, once the
    /// pass has evaluated it, and what evaluating it read. They may read the
    /// clock and the window, so a document's scope made again starts them
    /// over.
    defined: RefCell<Vec<Option<Defined>>>,
    /// What each element read, while the pass is tracing.
    trace: Trace,
    /// What each element was built from, and built, by its key.
    memo: RefCell<Memo>,
    /// How much of this frame the last could have given.
    stats: Cell<ReuseStats>,
    /// How many elements open on the build would have been kept.
    keeping: Cell<usize>,
    /// What an element has read before it is built, shared.
    nothing_read: Rc<[Rc<Read>]>,
    /// How long each list was when the tree was built, before what is
    /// decided over the whole of it.
    built: Cell<Option<Marks>>,
    /// Whether to note where everything was written and how each value was
    /// made, into `picked`, `outline` and `uses`.
    sources: Cell<bool>,
    /// Each node an element with a `finish` built, the element's name,
    /// where its `finish` is written and in which module, and the literals
    /// it was made from.
    picked: RefCell<Vec<Finished>>,
    /// Every element as written, while `sources` is on, and the one being
    /// built, which is what the next is inside.
    outline: RefCell<Vec<WrittenDown>>,
    /// What the scene read outside its properties, while `sources` is on.
    uses: RefCell<Vec<Use>>,
    writing: Cell<Option<u32>>,
    /// Where each line of a module starts, by module, once something asked.
    lines: RefCell<Vec<Option<Vec<usize>>>>,
}

/// Whether a document builds again what it built the frame before, and
/// how it makes sure.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Reuse {
    /// Every frame is built whole, and nothing is traced.
    Off,
    /// Every frame is built whole, and each element's reads are traced and
    /// asked again of the next, which counts what it need not have built:
    /// see [`Document::reuse`].
    Count,
    /// An element whose every read has the answer it had last frame, where
    /// it begins in the same place, is not built: what it built and said
    /// then is copied. What a document does unless told otherwise.
    #[default]
    On,
    /// As `On`, and each frame is built again whole, without reuse, and must
    /// come out the same: panics otherwise, naming the element.
    Verify,
}

impl Reuse {
    fn keeps(self) -> bool {
        matches!(self, Reuse::On | Reuse::Verify)
    }
}

/// How much of a frame the last frame gave it, or could have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReuseStats {
    /// Elements in the frame.
    pub elements: usize,
    /// Those inside the outermost elements whose reads all had the answers
    /// they had last frame, where they began in the same place: copied
    /// rather than built, or, under [`Reuse::Count`], that need not have
    /// been built.
    pub kept: usize,
    /// Those built that read what cannot be asked again, and so cannot be
    /// kept. A leaf, an element with nothing inside it, is kept only with
    /// the element around it, and is not counted.
    pub opaque: usize,
    /// Nodes in the frame's tree.
    pub nodes: usize,
    /// Nodes under the outermost elements kept.
    pub kept_nodes: usize,
}

/// What a frame's elements were built from, and what each built and said,
/// in the order they were built, for the next frame to ask after.
#[derive(Default)]
struct Memo {
    built: Vec<Built>,
    /// Where each element is in `built`, by its key.
    at: rmx::rustc_hash::FxHashMap<fairlightui_core::node::Key, usize>,
    /// What the frame's pass said, which each element's `said` is a slice
    /// of.
    bindings: Vec<(Id, Binding)>,
    carving: Vec<(NodeId, Span, usize)>,
    named: Vec<(NodeId, Span, usize)>,
    instances: Vec<Seen>,
    unwritten: Vec<(String, Value)>,
    warnings: Vec<(usize, Diag)>,
    picked: Vec<Finished>,
    /// The frame's outline and uses, where it said them.
    outline: Arc<Outline>,
}

/// One element of a frame, as the next frame asks after it.
#[derive(Clone)]
struct Built {
    key: fairlightui_core::node::Key,
    context: Rc<Context>,
    reads: Rc<[Rc<Read>]>,
    opaque: bool,
    /// Its nodes in the frame's tree.
    nodes: std::ops::Range<usize>,
    /// What it said: the pass's lists from the first marks to the second.
    said: (Marks, Marks),
    /// What would key a node built after it with no key of its own.
    scope_after: Option<(fairlightui_core::node::Key, u64)>,
    /// How many of the elements after it in `Memo::built` are inside it.
    inside: usize,
    /// How many elements it is, itself, those inside it, and the leaves
    /// among them, which have no record of their own.
    elements: usize,
    /// Where it is written, for saying which element differed.
    span: Span,
}

/// Where an element began: what it is a function of besides what it read.
#[derive(PartialEq, Debug)]
struct Context {
    path: crate::env::Path,
    prefix: Rc<str>,
    this: This,
    module: usize,
    slots: Option<Vec<Slot>>,
    /// The module a warning is in.
    running: usize,
    /// What a node built with no key or seed of its own takes.
    key_scope: Option<(fairlightui_core::node::Key, u64)>,
    seed: Option<u32>,
}

/// How long each of a pass's lists was, at some point of it.
#[derive(Clone, Copy, Debug)]
struct Marks {
    bindings: usize,
    carving: usize,
    named: usize,
    instances: usize,
    unwritten: usize,
    warnings: usize,
    picked: usize,
    outline: usize,
    uses: usize,
}

impl Marks {
    /// These marks, made at `from` in one pass, as they are in another
    /// where what followed `from` follows `to`.
    fn moved(self, from: Marks, to: Marks) -> Marks {
        Marks {
            bindings: self.bindings - from.bindings + to.bindings,
            carving: self.carving - from.carving + to.carving,
            named: self.named - from.named + to.named,
            instances: self.instances - from.instances + to.instances,
            unwritten: self.unwritten - from.unwritten + to.unwritten,
            warnings: self.warnings - from.warnings + to.warnings,
            picked: self.picked - from.picked + to.picked,
            outline: self.outline - from.outline + to.outline,
            uses: self.uses - from.uses + to.uses,
        }
    }
}

impl Said {
    /// Where a scope evaluated in this pass says what it repaired.
    fn repairs(&self) -> Repairs<'_> {
        Repairs { current: &self.current, warnings: &self.warnings }
    }

    fn new(modules: usize) -> Said {
        Said {
            current: Cell::new(0),
            warnings: RefCell::default(),
            bindings: RefCell::default(),
            carving: RefCell::default(),
            named: RefCell::default(),
            instances: RefCell::default(),
            unwritten: RefCell::default(),
            defined: RefCell::new((0..modules).map(|_| None).collect()),
            trace: Trace::default(),
            memo: RefCell::default(),
            stats: Cell::default(),
            keeping: Cell::new(0),
            nothing_read: Rc::from([]),
            built: Cell::new(None),
            sources: Cell::new(false),
            picked: RefCell::default(),
            outline: RefCell::default(),
            uses: RefCell::default(),
            writing: Cell::new(None),
            lines: RefCell::new((0..modules).map(|_| None).collect()),
        }
    }

    fn marks(&self) -> Marks {
        Marks {
            bindings: self.bindings.borrow().len(),
            carving: self.carving.borrow().len(),
            named: self.named.borrow().len(),
            instances: self.instances.borrow().len(),
            unwritten: self.unwritten.borrow().len(),
            warnings: self.warnings.borrow().len(),
            picked: self.picked.borrow().len(),
            outline: self.outline.borrow().len(),
            uses: self.uses.borrow().len(),
        }
    }

    /// Say again what element `at` of `last` said, its nodes now from
    /// node `base`.
    fn replay(&self, last: &Memo, at: &Built, base: usize) {
        let (from, to) = at.said;
        self.bindings.borrow_mut().extend_from_slice(&last.bindings[from.bindings..to.bindings]);
        let shift = |n: NodeId| NodeId((n.0 as usize - at.nodes.start + base) as u32);
        self.carving
            .borrow_mut()
            .extend(last.carving[from.carving..to.carving].iter().map(|&(n, span, m)| (shift(n), span, m)));
        self.named.borrow_mut().extend(last.named[from.named..to.named].iter().map(|&(n, span, m)| (shift(n), span, m)));
        self.instances.borrow_mut().extend_from_slice(&last.instances[from.instances..to.instances]);
        self.unwritten.borrow_mut().extend_from_slice(&last.unwritten[from.unwritten..to.unwritten]);
        self.warnings.borrow_mut().extend_from_slice(&last.warnings[from.warnings..to.warnings]);
        self.picked.borrow_mut().extend(
            last.picked[from.picked..to.picked].iter().map(|(n, name, at, lits)| (shift(*n), *name, *at, lits.clone())),
        );
        // Inside what is being written now, as the element was when it was
        // built, and what is inside it inside it as it was.
        let mut outline = self.outline.borrow_mut();
        let (start, around) = (outline.len() as u32, self.writing.get());
        let shift = |n: u32| (n as usize - at.nodes.start + base) as u32;
        outline.extend(last.outline.written[from.outline..to.outline].iter().map(|w| WrittenDown {
            parent: match w.parent {
                Some(p) if p as usize >= from.outline => Some(p - from.outline as u32 + start),
                _ => around,
            },
            nodes: shift(w.nodes.start)..shift(w.nodes.end),
            ..w.clone()
        }));
        self.uses.borrow_mut().extend_from_slice(&last.outline.uses[from.uses..to.uses]);
    }
}

/// One evaluation of a program: what reads the document and builds a frame.
///
/// It holds the program and where to say things, and is given everything
/// else in an [`Env`].
struct Pass<'p> {
    prog: &'p Program,
    said: &'p Said,
    /// How this pass checks what the last frame could have given it.
    reuse: Reuse,
    /// The last frame's elements, when this is a frame and checking.
    last: Option<&'p Memo>,
}

/// What the prelude says under one scheme.
struct PreludeScheme {
    theme: Vec<(String, Value)>,
    palette: Vec<(String, Value)>,
    fields: Vec<(Prop, RigValue)>,
    normalize: bool,
}

/// A parsed document, ready to evaluate.
pub struct Document {
    prog: Program,
    /// Which reading of its files this is, of every document's: see
    /// [`Sources::reading`].
    reading: u64,
    /// The reading this one was made from by drafted edits alone: see
    /// [`Sources::origin`].
    origin: u64,
    /// Where `modules` were read from, and where a reload reads them again.
    source: DynFs,
    /// Which of each file's schemed blocks are in force.
    scheme: Scheme,
    /// What `text_scale` reads.
    text_scale: f32,
    /// The last frame's instances' own slots and their defaults, those
    /// not stored yet stored before the next intent is applied so it finds
    /// them.
    unwritten: RefCell<Vec<(String, Value)>>,
    /// The last frame's instances that have ids.
    instances: RefCell<Vec<Seen>>,
    /// The control under the pointer and the one held down, as the host's
    /// router last said, for `hovered` and `pressed`.
    pointer: RefCell<(Option<Id>, Vec<Id>)>,
    /// The field that has the keyboard and the edit it is in, as the host's
    /// router last said, which it is drawn holding.
    focus: RefCell<Option<(Id, TextEdit)>>,
    /// Whether the last frame read `t`.
    clock_read: Cell<bool>,
    /// Whether the last frame read the host's window or its insets, or
    /// failed, which says nothing of what it would have read.
    host_read: Cell<bool>,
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
    /// How frames check what the last could have given them.
    reuse: Reuse,
    /// Whether each frame says where its finishes were written; see
    /// [`Document::set_sources`].
    sources: bool,
    /// The last frame's elements, as the next asks after them.
    memo: RefCell<Memo>,
    /// How much of the last frame the one before could have given.
    reuse_stats: Cell<ReuseStats>,
    /// The last frame's bindings, read by `apply`. `RefCell` because
    /// `scene` takes `&self`, which is the same shape `SceneFile` uses.
    bindings: RefCell<Vec<(Id, Binding)>>,
    /// What builds each frame's tree, kept so the next frame reuses what the
    /// last allocated: a tree of thousands of nodes otherwise regrows, and
    /// copies itself, a dozen times a frame.
    builder: RefCell<Builder>,
    /// What lays each frame's tree out, kept so a node that did not change
    /// is not laid out again.
    layout: RefCell<layout::Retained>,
    /// The value a gesture started from, so `Cancel` can restore it.
    pending: Option<(Id, Value)>,
    /// What the stroke in progress began from and wrote, so each control it
    /// crosses that held the first value gets the second.
    stroke: Option<(Value, Value)>,
    /// Whether to refuse what would otherwise have been repaired, and how
    /// much the check pass asks.
    mode: Mode,
    /// The host's window, in the scene's pixels, if it has one; what a scene
    /// that says `fill` is laid out in.
    window: Option<Size>,
    /// How far in from each edge of the window the system draws over it,
    /// in the same pixels.
    inset: Edges,
    /// Mistakes that were repaired rather than raised, each kept until the
    /// host asks for it and never offered twice.
    warnings: RefCell<Warnings>,
}


/// How much a load forgives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Repair what can be repaired, say so, and draw: what a viewer wants.
    Lax,
    /// Refuse anything that would have been repaired, at load and in every
    /// frame: what a test wants.
    Strict,
    /// Strict, and the check pass holds every expression to a type it can
    /// work out, where otherwise it is silent about one it cannot.
    ///
    /// Strict loading refuses what was seen to be wrong, and the check pass
    /// sees a type only where it can work one out; an expression it cannot
    /// type is checked only on the branches a frame takes. Complete loading
    /// closes that: what loads completely and draws a frame is wrong, if at
    /// all, only in ways no type says -- an index past the end, a duplicate
    /// key.
    Complete,
}

/// A number no document read before has had.
fn next_reading() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static READINGS: AtomicU64 = AtomicU64::new(1);
    READINGS.fetch_add(1, Ordering::Relaxed)
}

impl Document {
    /// Load a document, drawing as much of it as was understood.
    ///
    /// What a viewer wants: a property that will not read is dropped to its
    /// default and reported, and only a file that will not parse or has no
    /// `scene` costs the picture.
    ///
    /// What it uses, and the prelude, are read from [`files::standard`].
    pub fn parse(path: impl Into<String>, src: impl Into<String>) -> Result<Document, String> {
        Self::load(standard()?, path, src, Mode::Lax)
    }

    /// The same, reading what it uses and the prelude from `files`, against
    /// which `path` is where the document is.
    pub fn parse_in(
        files: DynFs,
        path: impl Into<String>,
        src: impl Into<String>,
    ) -> Result<Document, String> {
        Self::load(files, path, src, Mode::Lax)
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
        Self::load(standard()?, path, src, Mode::Strict)
    }

    /// The same, and holding every expression to a type known at load.
    ///
    /// What validating a document wants, a generated one most of all: see
    /// [`Mode::Complete`].
    pub fn parse_complete(
        path: impl Into<String>,
        src: impl Into<String>,
    ) -> Result<Document, String> {
        Self::load(standard()?, path, src, Mode::Complete)
    }

    fn load(
        files: DynFs,
        path: impl Into<String>,
        src: impl Into<String>,
        mode: Mode,
    ) -> Result<Document, String> {
        let path = path.into();
        let src = src.into();
        let mut modules = Vec::new();
        load_module(&*files, &mut modules, &mut Vec::new(), path, src)?;
        let prelude = load_prelude(&*files, &mut modules)?;

        let reading = next_reading();
        let mut doc = Document {
            reading,
            origin: reading,
            prog: Program {
                modules,
                prelude,
                prelude_theme: Default::default(),
                prelude_palette: Default::default(),
                prelude_explained: Default::default(),
                expressions: RefCell::default(),
                described: RefCell::default(),
                // Both rigs are set by `prepare` before anything reads them,
                // from a prelude that must give every field.
                prelude_rig: Default::default(),
                materials: Rc::new(MaterialTable::new()),
                material_defs: Vec::new(),
            },
            unwritten: RefCell::new(Vec::new()),
            instances: RefCell::new(Vec::new()),
            pointer: RefCell::new((None, Vec::new())),
            focus: RefCell::new(None),
            clock_read: Cell::new(false),
            host_read: Cell::new(true),
            source: files,
            scheme: Scheme::default(),
            text_scale: 1.0,
            lighting: Lighting::default(),
            model: Model::new(),
            bindings: RefCell::new(Vec::new()),
            reuse: Reuse::default(),
            sources: false,
            memo: RefCell::default(),
            reuse_stats: Cell::default(),
            builder: RefCell::new(Builder::new()),
            layout: RefCell::new(layout::Retained::new()),
            pending: None,
            stroke: None,
            mode,
            window: None,
            inset: Edges::ZERO,
            warnings: RefCell::new(Warnings::default()),
        };
        // What the check pass said goes with a failure, since it is often
        // the cause, said where it is written rather than where it failed.
        doc.model.set_strict(mode != Mode::Lax);
        doc.prepare().map_err(|e| doc.take_warnings().concat() + &e)?;
        doc.refuse_repairs()?;
        Ok(doc)
    }

    /// Whether a file this document was read from can change, which is
    /// whether a host has any reason to watch [`files`](Self::files).
    pub fn can_change(&self) -> bool {
        self.stamp().iter().any(Option::is_some)
    }

    /// Every file this document was read from, itself first, which is what a
    /// host watching for edits watches.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.prog.modules.iter().filter(|m| m.outer.is_none()).map(|m| m.path.as_str())
    }

    /// When each of `files` was last modified, for a host to compare against
    /// a later stamp. A file that cannot be read stamps as `None`, which still
    /// differs from a stamp from when it could.
    pub fn stamp(&self) -> Vec<Option<std::time::SystemTime>> {
        self.files().map(|f| self.source.modified(Path::new(f)).ok().flatten()).collect()
    }

    /// Render `d` against the module it is in.
    fn render(&self, module: usize, d: &Diag) -> String {
        let m = &self.prog.modules[module];
        d.render(&m.path, &m.src)
    }

    /// In strict mode, everything repaired so far is a failure instead.
    fn refuse_repairs(&self) -> Result<(), String> {
        if self.mode == Mode::Lax {
            return Ok(());
        }
        match self.take_warnings() {
            ws if ws.is_empty() => Ok(()),
            ws => Err(ws.concat()),
        }
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Document, String> {
        Self::open_with(standard()?, path.as_ref(), Mode::Lax)
    }

    /// The same, refusing anything it would otherwise have repaired.
    pub fn open_strict(path: impl AsRef<Path>) -> Result<Document, String> {
        Self::open_with(standard()?, path.as_ref(), Mode::Strict)
    }

    /// The same, and holding every expression to a type known at load.
    pub fn open_complete(path: impl AsRef<Path>) -> Result<Document, String> {
        Self::open_with(standard()?, path.as_ref(), Mode::Complete)
    }

    /// Open the document at `path` in `files`.
    pub fn open_in(files: DynFs, path: impl AsRef<Path>) -> Result<Document, String> {
        Self::open_with(files, path.as_ref(), Mode::Lax)
    }

    /// Open the document at `path` in `files`, in `mode`.
    pub fn open_with(files: DynFs, path: &Path, mode: Mode) -> Result<Document, String> {
        let src = files.read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::load(files, path.display().to_string(), src, mode)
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
        &self.prog.materials
    }

    /// The host's window, in the scene's pixels, from the next frame on:
    /// logical pixels on a desktop, dp on Android. `None` is no window, as
    /// for a PNG, and a scene is then its `size`.
    ///
    /// Only a scene that says `fill` is laid out in it; any other is its
    /// `size`, which the host scales to the window as it always has.
    pub fn set_window(&mut self, window: Option<Size>) {
        self.window = window;
    }

    /// The host's window, as last set.
    pub fn window(&self) -> Option<Size> {
        self.window
    }

    /// How far in from each edge of the window the system draws over it,
    /// from the next frame on, in the window's pixels: on a phone, the
    /// status and navigation bars and a camera's cutout.
    ///
    /// A scene that says `fill` reads it as `window.inset`; any other is
    /// scaled into the window whole, and reads nothing there.
    pub fn set_inset(&mut self, inset: Edges) {
        self.inset = inset;
    }

    /// The window's insets, as last set.
    pub fn inset(&self) -> Edges {
        self.inset
    }

    /// Which scheme the document is drawn in.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Draw in `scheme` from the next frame on.
    ///
    /// The host's to say, as the time is: what the window system was asked
    /// for, or what its user picked. The seed rig is the new scheme's, or,
    /// where the document's scope will not evaluate in it, the prelude's,
    /// the frames saying why; strictly, that is refused.
    pub fn set_scheme(&mut self, scheme: Scheme) -> Result<(), String> {
        if scheme == self.scheme {
            return Ok(());
        }
        self.scheme = scheme;
        self.reading = next_reading();
        self.origin = self.reading;
        self.lighting = match self.seed() {
            Ok(rig) => rig,
            Err((m, d)) if self.mode != Mode::Lax => return Err(self.render(m, &d)),
            Err(_) => self.prog.prelude_rig[scheme.index()],
        };
        Ok(())
    }

    /// What `text_scale` reads.
    pub fn text_scale(&self) -> f32 {
        self.text_scale
    }

    /// Have `text_scale` read `scale` from the next frame on.
    ///
    /// The host's to say, as the scheme is: the system's text size, or what
    /// its user picked. Only what the document multiplies by it changes;
    /// see [`Env::text_scale`](crate::env::Env::text_scale).
    ///
    /// Panics unless `scale` is a positive number: a host that measured no
    /// text size has the default, one, to say.
    pub fn set_text_scale(&mut self, scale: f32) {
        assert!(scale.is_finite() && scale > 0.0, "a text scale of {scale}");
        self.text_scale = scale;
    }

    /// Keep what module `module` said was repaired, to be offered once.
    fn warn_in(&self, module: usize, d: Diag) {
        let m = &self.prog.modules[module];
        self.warnings.borrow_mut().push(&d, &m.path, &m.src);
    }

    /// Something in module `module` was repaired, and how.
    fn damaged_in(&self, module: usize, d: Diag, instead: &str) {
        self.warn_in(module, d.lowered().note(instead));
    }

    /// Run `f` as one pass over the program, keeping what it warned of.
    fn pass<R>(&self, f: impl FnOnce(&Pass<'_>) -> R) -> (R, Said) {
        self.pass_after(Reuse::Off, None, f)
    }

    /// The same, for a frame checking what `last` could have given it.
    fn pass_after<R>(&self, reuse: Reuse, last: Option<&Memo>, f: impl FnOnce(&Pass<'_>) -> R) -> (R, Said) {
        let said = Said::new(self.prog.modules.len());
        self.prog.described.borrow_mut().clear();
        if let Some(last) = last {
            // About as many elements as the last frame had.
            let mut memo = said.memo.borrow_mut();
            memo.built.reserve(last.built.len());
            memo.at.reserve(last.built.len());
        }
        let r = f(&Pass { prog: &self.prog, said: &said, reuse, last });
        for (m, d) in said.warnings.borrow().iter() {
            self.warn_in(*m, d.clone());
        }
        (r, said)
    }

    /// What this document reads, for a pass that is not a frame: the model
    /// as it stands at `t`, in the scheme in force, with no window or
    /// pointer.
    fn inputs_at(&self, t: f64) -> Inputs<'_> {
        Inputs { scheme: self.scheme, text_scale: self.text_scale, ..Inputs::at(&self.model, t) }
    }

    /// Rendered warnings raised since the last call.
    ///
    /// A warning is something the evaluator repaired — an impossible colour
    /// pulled back to a possible one — so the scene it belongs to was drawn.
    /// Each distinct one is offered once, however many frames it survives, so
    /// a host can print them straight out.
    pub fn take_warnings(&self) -> Vec<String> {
        let mut said = self.warnings.borrow_mut().take();
        said.extend(self.model.take_mistakes());
        said
    }

    /// The document's own model slots, as its controller's scope has them:
    /// each stored under its own name, and typed as the check pass worked
    /// out.
    fn root_slots(&self) -> Vec<Slot> {
        self.prog.modules[0]
            .defaults
            .iter()
            .map(|(name, _, flow, ty)| Slot {
                name: name.clone(),
                stored: name.clone(),
                index: None,
                default: None,
                flow: *flow,
                ty: ty.clone(),
                held: ty.clone(),
            })
            .collect()
    }

    /// The event the control `action` came from says, for a host that
    /// answers its own intents rather than a [`Controller`] doing so: see
    /// [`Scope::says`].
    pub fn says(&self, action: &Action) -> Option<Event> {
        let Action::Activate { id } = action else { return None };
        self.binding_of(*id)?.says.map(Event::of)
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
    fn prepare(&mut self) -> Result<(), String> {
        let empty = Model::new();
        // What is repaired here is said once this is done with, in the
        // module it was evaluated for.
        let (current, repaired) = (Cell::new(0), RefCell::new(Vec::new()));
        let env = Env::new(Inputs::at(&empty, 0.0)).repairing(Repairs { current: &current, warnings: &repaired });

        // One table for the scene, an entry for each definition in any
        // module, the prelude's first. A name is resolved in the scope it is
        // written in, so two files may each define `plastic` and get two
        // entries, and a file's own shadows the prelude's in that file only.
        // The prelude's `default` is the table's own entry 0, which a finish
        // that names no material is made of.
        let prelude = self.prog.prelude;
        let order = std::iter::once(prelude).chain((0..self.prog.modules.len()).filter(|m| *m != prelude));
        let all: Vec<_> = order
            .flat_map(|mi| self.prog.modules[mi].ast.materials.iter().enumerate().map(move |(i, x)| (mi, i, x.clone())))
            .collect();
        let mut own: Vec<Vec<(String, MaterialId)>> = vec![Vec::new(); self.prog.modules.len()];
        for (mi, entry, (name, props, ..)) in &all {
            let mi = *mi;
            current.set(mi);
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
                    self.damaged_in(mi, unknown_material_field(p), "leaving the field at its default");
                    continue;
                };
                let v = match eval(&p.value, &env) {
                    Ok(v) => v,
                    Err(d) => {
                        self.damaged_in(mi, d, "leaving the field at its default");
                        continue;
                    }
                };
                if field == Prop::Grain {
                    match grain_of(&v, p.value.span) {
                        Ok(g) => m.grain = g,
                        Err(d) => self.damaged_in(mi, d, "leaving the grain as it was"),
                    }
                    continue;
                }
                if field == Prop::Texture {
                    match pattern_of(&v, p.value.span) {
                        Ok(t) => m.texture.pattern = t,
                        Err(d) => self.damaged_in(mi, d, "leaving the material untextured"),
                    }
                    continue;
                }
                let want = schema::MATERIAL.iter().find(|s| s.name == field).expect("filtered to `schema::MATERIAL` above").want;
                let x = match rig_number(want, &v, field, p.value.span) {
                    Ok(x) => x,
                    Err(d) => {
                        self.damaged_in(mi, d, "leaving the field at its default");
                        continue;
                    }
                };
                match field {
                    Prop::Roughness => m.roughness = x,
                    Prop::Metallic => m.metallic = x,
                    Prop::Specular => m.specular = x,
                    Prop::Anisotropy => m.anisotropy = x,
                    Prop::Clearcoat => m.clearcoat = x,
                    Prop::ClearcoatRoughness => m.clearcoat_roughness = x,
                    Prop::Sheen => m.sheen = x,
                    Prop::SheenRoughness => m.sheen_roughness = x,
                    Prop::TextureScale => m.texture.scale = x,
                    Prop::TextureRelief => m.texture.relief = x,
                    Prop::TextureTone => m.texture.tone = x,
                    Prop::TextureGloss => m.texture.gloss = x,
                    Prop::TextureStretch => m.texture.stretch = x,
                    Prop::TextureDetail => m.texture.detail = x,
                    Prop::TextureSeed => m.texture.seed = x as u32 & SEED_MASK,
                    other => unreachable!("`{other}` is in `schema::MATERIAL` and read nowhere"),
                }
            }
            let materials = Rc::make_mut(&mut self.prog.materials);
            let id = match mi == prelude && name == "default" {
                true => {
                    materials.set(MaterialId::DEFAULT, m);
                    MaterialId::DEFAULT
                }
                false => materials.push(m),
            };
            self.prog.material_defs.push((id, mi, *entry));
            own[mi].push((name.clone(), id));
        }
        // A component written inside a document is written after it, so the
        // document's are worked out first.
        for (mi, mut own) in own.into_iter().enumerate() {
            let mut scope = match self.prog.modules[mi].outer {
                Some(outer) => self.prog.modules[outer].materials.clone(),
                None => Vec::new(),
            };
            scope.append(&mut own);
            self.prog.modules[mi].materials = scope;
        }
        self.prelude_values()?;

        // Every module's slots have their initial values, which for the
        // document is its state and for a component is what an instance's own
        // slot holds until it is written.
        for mi in 0..self.prog.modules.len() {
            current.set(mi);
            let mut defaults = Vec::new();
            for (name, init, _, flow, _) in &self.prog.modules[mi].ast.model {
                let v = eval(init, &env).map_err(|d| self.render(mi, &d))?;
                // Typed once the check pass has worked out what each holds.
                defaults.push((name.clone(), v, *flow, None));
            }
            self.prog.modules[mi].defaults = defaults;
        }
        for (mi, d) in repaired.take() {
            self.warn_in(mi, d);
        }
        for (name, v, ..) in self.prog.modules[0].defaults.clone() {
            self.model.store(&name, v);
        }

        // The roles are the same in every scheme, which `prelude_values`
        // made sure of, and a palette name either scheme gives is one a file
        // may read.
        let theme_names = self.prog.theme_names();
        let mut palette_names: Vec<String> = Vec::new();
        for v in &self.prog.modules[prelude].views {
            for (n, _) in &v.palette {
                if !palette_names.contains(n) {
                    palette_names.push(n.clone());
                }
            }
        }
        // The materials each module can name: the prelude's, beneath its own.
        let material_names: Vec<Vec<String>> = (0..self.prog.modules.len())
            .map(|mi| {
                let below = if mi == prelude { &[][..] } else { &self.prog.modules[prelude].materials[..] };
                below.iter().chain(&self.prog.modules[mi].materials).map(|(n, _)| n.clone()).collect()
            })
            .collect();
        let shared: Vec<crate::check::Shared<'_>> = material_names
            .iter()
            .map(|materials| crate::check::Shared { theme: &theme_names, palette: &palette_names, materials })
            .collect();

        // What can be decided without running the document, decided once.
        // Reporting only: these are warnings whatever they are about, so a
        // document that loaded yesterday loads today. Recovery is the
        // readers' business: a property that will not read is dropped there.
        let mut exported = vec![None; self.prog.modules.len()];
        let defs: Vec<Vec<(String, crate::check::Ty)>> =
            (0..self.prog.modules.len()).map(|mi| defs_types(&self.prog.modules, mi, &shared, &mut exported)).collect();
        let defs: Vec<Vec<(&str, crate::check::Ty)>> =
            defs.iter().map(|ds| ds.iter().map(|(a, t)| (a.as_str(), t.clone())).collect()).collect();
        // Each after those it uses, whose interfaces say what a parameter
        // passed on to theirs is held to. A file cannot use itself, so there
        // is an order.
        let modules = &self.prog.modules;
        let mut order: Vec<usize> = Vec::new();
        fn after_uses(modules: &[Module], m: usize, order: &mut Vec<usize>) {
            if order.contains(&m) {
                return;
            }
            for &(_, j) in &modules[m].uses {
                after_uses(modules, j, order);
            }
            order.push(m);
        }
        for m in 0..modules.len() {
            after_uses(modules, m, &mut order);
        }
        let mut made: Vec<Option<crate::check::Component<'_>>> = (0..modules.len()).map(|_| None).collect();
        for &mi in &order {
            let m = &modules[mi];
            let uses: Vec<(&str, &crate::check::Component<'_>)> = m
                .uses
                .iter()
                .filter(|(_, j)| !modules[*j].defs)
                .map(|(alias, j)| (alias.as_str(), made[*j].as_ref().expect("used before")))
                .collect();
            let c = crate::check::interface(&m.ast, &uses, &defs[mi], &shared[mi]);
            made[mi] = Some(c);
        }
        let components: Vec<crate::check::Component<'_>> = made.into_iter().map(|c| c.expect("every module")).collect();
        for (mi, defs) in defs.iter().enumerate() {
            let m = &self.prog.modules[mi];
            let uses: Vec<(&str, &crate::check::Component<'_>)> = m
                .uses
                .iter()
                .filter(|(_, j)| !self.prog.modules[*j].defs)
                .map(|(alias, j)| (alias.as_str(), &components[*j]))
                .collect();
            let checked = crate::check::document(&m.ast, &uses, defs, &shared[mi], self.mode == Mode::Complete);
            for d in checked.said {
                self.warn_in(mi, d.lowered());
            }
        }

        // Every slot holds the type written on it, so what a host or a
        // controller writes is held to that.
        let slot_types: Vec<Vec<crate::check::Ty>> =
            components.iter().map(|c| c.slots.iter().map(|(_, t)| t.clone()).collect()).collect();
        let prop_types: Vec<Vec<crate::check::Ty>> =
            components.iter().map(|c| c.props.iter().map(|(_, t)| t.clone()).collect()).collect();
        drop(components);
        for (m, prop_types) in self.prog.modules.iter_mut().zip(prop_types) {
            m.prop_types = prop_types;
        }
        for (m, types) in self.prog.modules.iter_mut().zip(slot_types) {
            for (d, t) in m.defaults.iter_mut().zip(types) {
                d.3 = Some(t);
            }
        }
        for (name, _, _, ty) in &self.prog.modules[0].defaults {
            self.model.hold(name, ty.clone().expect("set above"));
        }

        // Every scheme's, so that a mistake in a block for the one not in
        // force is said now and not a surprise when the host switches.
        //
        // The document's scope -- its theme, palette and `let`s -- not
        // evaluating costs the frame, not the load, as it would had the
        // mistake been made after the document opened. The scheme in force
        // has its frames say it, and is lit as the prelude lights it until
        // one draws. Strictly, it is refused.
        let current = self.scheme;
        let mut lighting = None;
        for scheme in Scheme::ALL {
            self.scheme = scheme;
            match self.seed() {
                Ok(rig) => lighting = lighting.or((scheme == current).then_some(rig)),
                Err((m, d)) if self.mode != Mode::Lax => return Err(self.render(m, &d)),
                Err((m, d)) if scheme != current => {
                    self.damaged_in(m, d, &format!("drawing the last good picture under {scheme} until it is fixed"))
                }
                Err(_) => {}
            }
        }
        self.scheme = current;
        self.lighting = lighting.unwrap_or(self.prog.prelude_rig[current.index()]);
        Ok(())
    }

    /// The rig at `t = 0` against the model as it stands, or why the
    /// document's scope will not evaluate, and in which module.
    ///
    /// The same three steps a frame takes, in the same order, so that what is
    /// checked at load is what will run later.
    fn seed(&self) -> Result<Lighting, (usize, Diag)> {
        let (rig, _) = self.pass(|pass| {
            let mut env = Env::new(self.inputs_at(0.0)).repairing(pass.said.repairs());
            pass.bind_document(&mut env, 0, &[]).map_err(|d| (pass.said.current.get(), d))?;
            Ok(pass.rig(&env))
        });
        rig
    }

    /// The prelude's theme, palette and rig, evaluated once for each scheme.
    ///
    /// Against an empty model at `t = 0`, since the prelude is every
    /// document's and can read none of their state. A mistake in it is
    /// rendered against the prelude's own file.
    fn prelude_values(&mut self) -> Result<(), String> {
        let pm = self.prog.prelude;
        let path = self.prog.modules[pm].path.clone();

        // A role only one scheme gives would be a role a component could ask
        // for and, in the other, not get.
        let [dark, light] = &self.prog.modules[pm].views;
        let names = |b: &ast::Blocks| b.theme.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let (d, l) = (names(dark), names(light));
        let odd: Vec<String> = d
            .iter()
            .filter(|n| !l.contains(n))
            .map(|n| format!("`{n}` is given for dark and not light"))
            .chain(l.iter().filter(|n| !d.contains(n)).map(|n| format!("`{n}` is given for light and not dark")))
            .collect();
        if !odd.is_empty() {
            return Err(format!("{path}: the prelude's theme has the same roles in every scheme, and {}", odd.join(", ")));
        }

        for scheme in Scheme::ALL {
            let (found, _) = self.pass(|pass| self.prelude_scheme(pass, scheme));
            let PreludeScheme { theme, palette, fields, normalize } = found?;
            let missing: Vec<&str> = schema::LIGHTING
                .iter()
                .filter(|s| s.name != Prop::Normalize && !fields.iter().any(|(p, _)| *p == s.name))
                .map(|s| s.name.name())
                .collect();
            if !missing.is_empty() {
                return Err(format!(
                    "{path}: the prelude's `lighting` must give every field of the rig, and under {scheme} is missing {}",
                    missing.join(" ")
                ));
            }
            let mut rig = Lighting::default();
            for (prop, x) in fields {
                set_rig_field(&mut rig, prop, x);
            }
            let at = scheme.index();
            self.prog.prelude_rig[at] = if normalize { rig.normalized() } else { rig };
            self.prog.prelude_theme[at] = Rc::new(theme);
            self.prog.prelude_palette[at] = Rc::new(palette);
            self.prog.prelude_explained[at] = OnceCell::new();
        }
        Ok(())
    }

    /// The prelude's theme, palette and rig fields under `scheme`.
    fn prelude_scheme(&self, pass: &Pass<'_>, scheme: Scheme) -> Result<PreludeScheme, String> {
        let pm = self.prog.prelude;
        pass.said.current.set(pm);
        let empty = Model::new();
        let mut env = Env::new(Inputs { scheme, ..Inputs::at(&empty, 0.0) }).repairing(pass.said.repairs());
        // The prelude's code, so a literal in it is said to be written there.
        env.instance = Rc::new(Instance { module: pm, ..Instance::default() });
        env.set_materials(self.prog.materials.clone());
        let view = self.prog.view(pm, scheme);

        // Its materials are beneath every module, with its palette.
        let mut palette = Vec::new();
        for (name, id) in &self.prog.modules[pm].materials {
            palette.push((name.clone(), Value::Material(*id)));
            env.push(name, Value::Material(*id));
        }

        let mut theme = Vec::new();
        for p in &view.theme {
            let f = (|| {
                let v = eval(&p.value, &env)?;
                let props = Props::bare("theme", p.value.span, self.prog.materials.clone());
                let f = props.finish_value(&v, p.value.span, &p.name)?;
                pass.drain(&props);
                Ok(Value::Finish(f, FinishLits::of(&v)))
            })()
            .map_err(|d: Diag| self.render(pm, &d))?;
            theme.push((p.name.clone(), f));
            env.set_theme(Rc::new(theme.clone()));
        }

        for (name, e) in &view.palette {
            let f = (|| {
                let v = eval(e, &env)?;
                let props = Props::bare("palette", e.span, self.prog.materials.clone());
                let f = props.finish_value(&v, e.span, name)?;
                pass.drain(&props);
                Ok(Value::Finish(f, FinishLits::of(&v)))
            })()
            .map_err(|d: Diag| self.render(pm, &d))?;
            palette.push((name.clone(), f.clone()));
            env.push(name, f);
        }

        // Every field, so that no rig value comes from anywhere but a file.
        let (fields, normalize) = pass.rig_fields(pm, &env);
        Ok(PreludeScheme { theme, palette, fields, normalize })
    }

    /// Check, from the next frame on, what each frame could have kept of the
    /// last rather than built again.
    pub fn set_reuse(&mut self, reuse: Reuse) {
        self.reuse = reuse;
        *self.memo.get_mut() = Memo::default();
        self.reuse_stats.set(ReuseStats::default());
    }

    /// How much of the last frame the one before it could have given, while
    /// [`Document::set_reuse`] says to check.
    pub fn reuse(&self) -> ReuseStats {
        self.reuse_stats.get()
    }

    /// Whether the last frame read the clock, `t`, and so whether the next
    /// one at a later time could look different with nothing else changed.
    pub fn reads_clock(&self) -> bool {
        self.clock_read.get()
    }

    /// Whether the last frame read the host's window or its insets, and so
    /// whether one in a window of another size could look different with
    /// nothing else changed: a scene that says `fill` does, and one of a
    /// size of its own, which the host scales into its window, does not. A
    /// frame that failed is said to, since it says nothing of what it would
    /// have read.
    pub fn reads_host(&self) -> bool {
        self.host_read.get()
    }

    /// Build one frame.
    pub fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Result<fairlightui_core::scene::Scene, String> {
        let pointer = self.pointer.borrow();
        let inputs = Inputs {
            model: &self.model,
            t,
            scheme: self.scheme,
            text_scale: self.text_scale,
            host: self.window.map(|w| (w, self.inset)),
            hover: pointer.0,
            pressed: &pointer.1,
        };
        let reuse = self.reuse;
        let kept = self.memo.borrow();
        let last = (reuse != Reuse::Off).then_some(&*kept);
        let (scene, said) = self.pass_after(reuse, last, |pass| {
            pass.said.sources.set(self.sources);
            self.try_scene(pass, inputs, metrics)
        });
        drop(kept);
        if reuse == Reuse::Verify && scene.is_ok() {
            self.verify_reuse(inputs, &said);
        }
        let sources = self.sources.then(|| Arc::new(self.sources_of(&said)));
        if reuse != Reuse::Off {
            let mut stats = said.stats.get();
            stats.nodes = self.builder.borrow().tree().len();
            self.reuse_stats.set(stats);
            // A frame that failed may have built nothing, or not all of it.
            let memo = match scene {
                Ok(_) => Memo {
                    bindings: said.bindings.borrow().clone(),
                    carving: said.carving.borrow().clone(),
                    named: said.named.borrow().clone(),
                    instances: said.instances.borrow().clone(),
                    unwritten: said.unwritten.borrow().clone(),
                    warnings: said.warnings.borrow().clone(),
                    picked: said.picked.take(),
                    outline: sources.as_ref().map(|s| s.outline.clone()).unwrap_or_default(),
                    ..said.memo.take()
                },
                Err(_) => Memo::default(),
            };
            *self.memo.borrow_mut() = memo;
        }
        *self.bindings.borrow_mut() = said.bindings.into_inner();
        *self.instances.borrow_mut() = said.instances.into_inner();
        self.unwritten.borrow_mut().extend(said.unwritten.into_inner());
        if scene.is_err() {
            self.host_read.set(true);
        }
        let mut scene = scene.map_err(|d| self.render(0, &d))?;
        scene.sources = sources;
        // A frame that repaired something did not draw what was written, so
        // under `--strict` it did not draw.
        self.refuse_repairs()?;
        Ok(scene)
    }

    /// Say from the next frame on where each finish was written, on the
    /// scene, or stop: see [`fairlightui_core::source`].
    ///
    /// An element kept from the last frame says what it said then, so it
    /// is kept only where how everything it read was made, not only what
    /// it came to, is as it was.
    pub fn set_sources(&mut self, on: bool) {
        self.sources = on;
        *self.memo.get_mut() = Memo::default();
    }

    /// What the pass `said` noted of each finish, by the key of the node
    /// wearing it.
    fn sources_of(&self, said: &Said) -> Sources {
        let builder = self.builder.borrow();
        let tree = builder.tree();
        let picked = said
            .picked
            .borrow()
            .iter()
            .filter(|(n, ..)| (n.0 as usize) < tree.len())
            .filter_map(|(n, element, at, lits)| {
                let key = tree.node(*n).key?;
                let lit = |l: Option<Lit>| l.and_then(|l| self.site(l));
                Some((
                    key,
                    Picked {
                        element: Arc::from(*element),
                        at: self.site(*at)?,
                        albedo: lit(lits.as_ref().and_then(|l| l.albedo)),
                        emission: lit(lits.as_ref().and_then(|l| l.emission)),
                    },
                ))
            })
            .collect();
        let outline = Arc::new(Outline {
            written: said.outline.take(),
            keys: (0..tree.len()).map(|i| tree.node(NodeId(i as u32)).key.unwrap_or(fairlightui_core::node::Key::ROOT)).collect(),
            uses: said.uses.take(),
        });
        Sources {
            edits: 0,
            reading: self.reading,
            origin: self.origin,
            explained: true,
            drafted: Drafted::default(),
            picked,
            outline,
            rig: self.rig_sources(),
            text: None,
        }
    }

    /// Where the rig a frame is lit by is written: which fields the
    /// document writes in the scheme in force, and where its `lighting`
    /// block takes one it does not.
    ///
    /// That is a line of its own below the last field of the block written
    /// for every scheme, after anything said at the end of its line, or
    /// after a `;` where the field shares its line with what follows; and
    /// where the document writes no such block, a block of its own, above
    /// the scene.
    fn rig_sources(&self) -> Rig {
        let site = |module: usize, start: usize, end: usize| {
            self.site(Lit::at(module, Span { start, end })).expect("a span of the module's own source")
        };
        let written = self.prog.view(0, self.scheme).lighting.iter().map(|p| Arc::from(p.name.as_str())).collect();
        let doc = &self.prog.modules[0];
        let src = doc.src.as_str();
        let line_start = |at: usize| src[..at].rfind('\n').map_or(0, |i| i + 1);
        let insert = match doc.ast.shared.lighting.last() {
            Some(p) => {
                let indent = &src[line_start(p.name_span.start)..p.name_span.start];
                let end = p.value.span.end;
                let line_end = src[end..].find('\n').map_or(src.len(), |i| end + i);
                let rest = src[end..line_end].trim();
                match (indent.trim().is_empty(), rest.is_empty() || rest.starts_with("//")) {
                    (true, true) => Insertion { at: site(0, line_end, line_end), before: format!("\n{indent}").into(), after: "".into() },
                    _ => Insertion { at: site(0, end, end), before: "; ".into(), after: "".into() },
                }
            }
            None => {
                let scene = doc.ast.scene.as_ref().expect("a document a frame was built of has a scene");
                let at = line_start(scene.span.start);
                Insertion { at: site(0, at, at), before: "lighting {\n  ".into(), after: "\n}\n\n".into() }
            }
        };
        Rig { written, insert }
    }

    /// Where `lit` is, in its module's file.
    fn site(&self, lit: Lit) -> Option<Site> {
        let m = self.prog.modules.get(lit.module as usize)?;
        let text = m.src.get(lit.start as usize..lit.end as usize)?;
        let line = m.line_of(lit.start as usize);
        Some(Site { file: Arc::from(m.path.as_str()), start: lit.start, end: lit.end, line, text: Arc::from(text) })
    }

    fn try_scene(
        &self,
        pass: &Pass<'_>,
        inputs: Inputs<'_>,
        metrics: &mut dyn TextMeasure,
    ) -> Result<fairlightui_core::scene::Scene, Diag> {
        let mut builder = self.builder.borrow_mut();
        let (env, lighting, Size { w, h }) = self.build_scene(pass, inputs, &mut builder)?;
        // Decided over the whole tree, and undone once it is drawn: the next
        // frame copies what this one's elements built, which is not this.
        let unnamed = pass.unname_duplicates(builder.tree_mut());
        let unbound = pass.strip_unbound(builder.tree_mut());
        let uncut = pass.drop_unnamed_carves(builder.tree_mut());

        let tree = builder.tree();
        let solved = self.layout.borrow_mut().solve(tree, Size::new(w, h), metrics);
        for w in pass.said.outline.borrow_mut().iter_mut() {
            w.rect = (!w.nodes.is_empty()).then(|| solved.rect(NodeId(w.nodes.start)));
        }
        let mut list = display::flatten(tree, &solved);
        self.fields(tree, &solved, &mut list, metrics, &env);
        self.clock_read.set(env.reads_clock());
        self.host_read.set(env.reads_host());

        let tree = builder.tree_mut();
        for (n, actions) in unbound {
            tree.node_mut(n).semantics.actions = actions;
        }
        for (n, id, actions) in unnamed {
            let node = tree.node_mut(n);
            node.id = Some(id);
            node.semantics.actions = actions;
        }
        for (n, carve) in uncut {
            tree.node_mut(n).carve = carve;
        }
        Ok(fairlightui_core::scene::Scene::new(list, (*self.prog.materials).clone(), lighting))
    }

    /// Build the frame's tree with `builder`: the scene's scope, its rig and
    /// its root, and everything in it, before anything is decided over the
    /// whole.
    fn build_scene<'a>(
        &'a self,
        pass: &'a Pass<'_>,
        inputs: Inputs<'a>,
        builder: &mut Builder,
    ) -> Result<(Env<'a>, Lighting, Size), Diag> {
        let scene = self.prog.modules[0]
            .ast
            .scene
            .as_ref()
            .ok_or_else(|| Diag::new(Span::default(), "the document has no `scene`"))?;

        // `window` is the viewport, which is not known until the scene's
        // `size` and `fill` are, and those may read the document's lets,
        // which may read `window`. So the scope is made with a guess, the
        // host's window, which is right whenever the scene fills it; and
        // made again with the viewport only if something read the guess and
        // it was wrong. With no host window the guess is nothing, which a
        // count or a range takes without complaint. A `size` made from
        // `window` comes out as nothing from that guess, or different the
        // second time; both are refused. The insets are guessed with it.
        let guess = inputs.host.unwrap_or((Size::new(0.0, 0.0), Edges::ZERO));
        let (mut env, mut root_props, (viewport, inset)) = pass.scene_scope(scene, inputs, guess)?;
        if env.reads_window() && (viewport, inset) != guess {
            let again = pass.scene_scope(scene, inputs, (viewport, inset))?;
            if again.2.0 != viewport {
                return Err(Diag::new(scene.span, "a `scene`'s size reads `window`, which is its size")
                    .note("`window` is the viewport, so the size it defaults to cannot be made from it"));
            }
            (env, root_props, _) = again;
        }
        // The body is built after, so whatever it reads is the viewport.
        env.set_viewport(viewport, inset);
        // The rig is evaluated in this scope like everything else, so a
        // lighting field may read the model and the shading chain becomes
        // something a document can drive.
        let lighting = pass.rig(&env);

        let mut root = Node::new(build::scene_style(&root_props));
        if let Some(f) = root_props.opt_finish(Prop::Finish) {
            root = Node::fill(build::scene_style(&root_props), f);
        }
        root.relief = build::relief_of(&root_props)?;
        // On the scene, every element inherits it: one line animates a
        // change of scheme.
        root.motion = root_props.opt_motion(Prop::Transition);
        root.appear = root_props.opt_appear(Prop::Appear);
        // A scene's bag was never checked, so `albeedo = theme.bg_panel` loaded
        // clean and the backdrop was quietly not what was asked for.
        pass.drain(&root_props);

        let written = pass.said.sources.get().then(|| {
            let fields = scene.props.iter().map(|p| pass.field(0, &p.name, &p.value, &env)).collect();
            pass.write_down(0, scene.span, "scene", None, None, fields, 0)
        });
        let written = written.flatten();
        if let Some(i) = written {
            let fields = pass.scope_fields(0, &env);
            let mut outline = pass.said.outline.borrow_mut();
            (outline[i as usize].slots, outline[i as usize].lets) = fields;
        }
        builder.build(root, |b| pass.items(&scene.body, b, &mut env));
        pass.wrote(written, builder.tree().len());
        if pass.said.sources.get()
            && let Some(entry) = root_props.find(Prop::Finish)
        {
            let at = Lit::at(0, entry.span);
            let n = builder.tree().root().expect("just built");
            pass.said.picked.borrow_mut().push((n, "scene", at, FinishLits::of(&entry.value)));
        }
        pass.said.built.set(Some(pass.said.marks()));
        Ok((env, lighting, viewport))
    }

    /// Build the frame `said` was the pass for again, whole and without
    /// reuse, and panic unless it is what that pass built and said, naming
    /// the element where they part.
    fn verify_reuse(&self, inputs: Inputs<'_>, said: &Said) {
        let (whole, again) = self.pass(|pass| {
            pass.said.sources.set(self.sources);
            let mut b = Builder::new();
            self.build_scene(pass, inputs, &mut b).expect("the frame built once builds again");
            b
        });
        let kept = self.builder.borrow();
        let (kept_run, whole_run) = (kept.tree().run(0), whole.tree().run(0));
        let memo = said.memo.borrow();
        let element = |n: usize| {
            memo.built.iter().rev().find(|b| b.nodes.contains(&n)).map_or_else(
                || "the scene itself".to_string(),
                |b| self.render(b.context.running, &Diag::new(b.span, "this element was kept, and built whole is otherwise")),
            )
        };
        if let Some(n) = kept_run.first_difference(&whole_run) {
            panic!(
                "a frame built with what the last kept is not the frame built whole, from node {n}:\n{}\nkept:  {:?}\nwhole: {:?}",
                element(n),
                kept.tree().node(NodeId(n as u32)),
                (n < whole.tree().len()).then(|| whole.tree().node(NodeId(n as u32))),
            );
        }
        let end = said.built.get().expect("a frame that drew was built");
        let same = |what: &str, a: bool| assert!(a, "a frame built with what the last kept said other {what} than the frame built whole");
        same("bindings", said.bindings.borrow()[..end.bindings] == again.bindings.borrow()[..]);
        same("carves", said.carving.borrow()[..end.carving] == again.carving.borrow()[..]);
        same("ids", said.named.borrow()[..end.named] == again.named.borrow()[..]);
        same("instances", said.instances.borrow()[..end.instances] == again.instances.borrow()[..]);
        same("unwritten slots", said.unwritten.borrow()[..end.unwritten] == again.unwritten.borrow()[..]);
        same("warnings", said.warnings.borrow()[..end.warnings] == again.warnings.borrow()[..]);
        same("finishes", said.picked.borrow()[..end.picked] == again.picked.borrow()[..]);
        // Laid out only once the frame is built.
        let unplaced = |w: &WrittenDown| WrittenDown { rect: None, ..w.clone() };
        let outline: Vec<WrittenDown> = said.outline.borrow()[..end.outline].iter().map(unplaced).collect();
        same("outline", outline == *again.outline.borrow());
        same("uses", said.uses.borrow()[..end.uses] == again.uses.borrow()[..]);
    }

    /// Every `field`'s text measured, which is not possible until it is laid
    /// out: where a caret can go, said in its semantics, which is how the
    /// router puts one where a click lands; and for the field that has the
    /// keyboard, what it holds, its selection and its caret, drawn.
    ///
    /// The text slides left to keep the caret in the box. It is worked out
    /// afresh each frame, as far as keeps the caret just inside the right
    /// edge and no further, so typing at the end scrolls and moving back
    /// does not until the caret passes the left edge.
    fn fields(&self, tree: &Tree, layout: &layout::Layout, list: &mut DisplayList, metrics: &mut dyn TextMeasure, env: &Env<'_>) {
        let focus = self.focus.borrow();
        let theme = |name: &str| match env.theme().iter().find(|(k, _)| k == name) {
            Some((_, Value::Finish(f, _))) => *f,
            _ => panic!("the prelude's theme has `{name}`"),
        };
        for n in (0..tree.len() as u32).map(NodeId) {
            let node = tree.node(n);
            let Some(field) = &node.semantics.field else { continue };
            // A field whose id an earlier node has is not typed into this
            // frame; see `Pass::unname_duplicates`.
            let Some(id) = node.id else { continue };
            let child = tree.children(n).next().expect("a field holds its text");
            let Paint::Text { spec, .. } = &tree.node(child).paint else { unreachable!("a field's child is its text") };
            let edit = focus.as_ref().filter(|(f, _)| *f == id).map(|(_, e)| e);
            let text = edit.map_or(field.text.as_str(), |e| e.text());

            let xs: Vec<(usize, f32)> = edit::boundaries(text)
                .map(|b| {
                    let prefix = TextSpec { text: Str::from(text[..b].to_string()), ..spec.clone() };
                    (b, if b == 0 { 0.0 } else { metrics.measure(&prefix, Available::MaxContent).w })
                })
                .collect();
            let x_of = |at: usize| xs.iter().find(|(b, _)| *b == at).map_or(0.0, |(_, x)| *x);

            let area = layout.rect(child);
            let slide = edit.map_or(0.0, |e| (x_of(e.caret()) - (area.w - 1.0)).max(0.0));
            let left = area.x - slide;
            let origin = layout.rect(n).x;
            let stops: Arc<[Stop]> = xs.iter().map(|&(at, x)| Stop { at: at as u32, x: left - origin + x }).collect();
            if let Some(e) = list.semantics.iter_mut().find(|e| e.id == Some(id)) {
                e.semantics.field.as_mut().expect("a field's entry is a field's").stops = stops;
            }

            let Some(e) = edit else { continue };
            let key = tree.node(child).key.expect("a built node is keyed");
            let at = list
                .cmds
                .iter()
                .position(|c| matches!(c, Cmd::Text { .. }) && c.key() == Some(key))
                .expect("a field's text is drawn, as a space when there is none");
            let label = theme("text_label");
            let Cmd::Text { rect, spec: drawn, finish, physical, motion, entry, .. } = &mut list.cmds[at] else {
                unreachable!("found as text")
            };
            drawn.text = Str::from(text.to_string());
            *finish = label;
            let full = xs.last().map_or(0.0, |(_, x)| *x);
            *rect = Rect::new(left, rect.y, rect.w.max(full).max(area.w + slide), rect.h);
            let (physical, motion, entry) = (*physical, *motion, *entry);
            let bar = |x: f32, w: f32, finish: Finish, k: u64| Cmd::Rect {
                rect: Rect::new(x, area.y, w, area.h),
                radius: Corners::ZERO,
                finish,
                border: None,
                physical,
                cuts: Arc::from([]),
                id: None,
                key: key.then(k),
                motion,
                entry,
            };
            let caret = bar(left + x_of(e.caret()) - 0.75, 1.5, label, 1);
            list.cmds.insert(at + 1, caret);
            let sel = e.selection();
            if !sel.is_empty() {
                let accent = theme("accent");
                let (a, b) = (x_of(sel.start), x_of(sel.end));
                list.cmds.insert(at, bar(left + a, b - a, accent.with_emission(accent.emission.scale(0.03)), 2));
            }
        }
    }

    /// What a control's binding holds now.
    fn read(&self, b: &Binding) -> Option<Value> {
        let v = self.model.get(b.slot.as_ref()?)?;
        match b.index {
            Some(i) => v.index(i),
            None => Some(v.clone()),
        }
    }

    /// Write through a control's binding: the slot, or one element of it.
    ///
    /// An element is checked against the list when the control is built, and
    /// the list only changes length when the controller deals a new board, so
    /// an element past the end is a binding that outlived its frame. A
    /// control that only says an event has nothing to write, and declares
    /// nothing that would.
    fn write(&mut self, b: &Binding, v: Value) {
        let slot = b.slot.as_ref().expect("a control that writes is bound");
        match b.index {
            None => self.model.store(slot, v),
            Some(i) => self.model.set_element(slot, i, v),
        }
    }

    /// Say which control is under the pointer and which are held down, for
    /// the frames that follow to draw them so.
    pub fn pointer(&self, hover: Option<Id>, pressed: &[Id]) {
        *self.pointer.borrow_mut() = (hover, pressed.to_vec());
    }

    /// Say which field has the keyboard and the edit it is in, for the
    /// frames that follow to draw it holding that, with its selection and
    /// its caret.
    pub fn focus(&self, focused: Option<(Id, &TextEdit)>) {
        *self.focus.borrow_mut() = focused.map(|(id, e)| (id, e.clone()));
    }

    /// Apply one intent. This is the whole of `update` for a self-contained
    /// document.
    /// Whether `action` is one the control it is for takes: anything but a
    /// control turned off, which takes nothing but the end of a gesture, or
    /// a drag cancelled, which puts back what was there before it.
    ///
    /// The router hands a control turned off nothing, but what it already
    /// held, or anything else that acts, is held to the document too.
    pub fn takes(&self, action: &Action) -> bool {
        match action {
            Action::End { .. } | Action::Cancel { .. } => true,
            a => !self.bindings.borrow().iter().any(|(k, b)| *k == action_id(a) && b.disabled),
        }
    }

    pub fn apply(&mut self, action: Action) {
        if !self.takes(&action) {
            return;
        }
        // An instance's own slot reads as its default until it is stored, and
        // an intent needs to find what it is changing.
        for (k, v) in std::mem::take(self.unwritten.get_mut()) {
            if self.model.get(&k).is_none() {
                self.model.store(&k, v);
            }
        }
        let binding = |id: Id| -> Option<Binding> {
            self.bindings.borrow().iter().find(|(k, _)| *k == id).map(|(_, b)| b.clone())
        };
        match action {
            Action::Begin { id } => {
                if let Some(b) = binding(id) {
                    self.pending = self.read(&b).map(|v| (id, v));
                }
            }
            Action::SetValue { id, normalized } => {
                if let Some(b) = binding(id) {
                    // A stepped control stops on its steps, so what a drag
                    // writes is the nearest of them and the thumb snaps.
                    let v = match b.steps {
                        Some(n) => {
                            let last = (n - 1) as f32;
                            (normalized.clamp(0.0, 1.0) * last).round() / last
                        }
                        None => normalized,
                    };
                    self.write(&b, Value::Num(v, Unit::None));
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
                    self.write(&b, v);
                }
            }
            Action::Activate { id } | Action::AltActivate { id } => {
                let alt = matches!(action, Action::AltActivate { .. });
                let flipped = |b: &Binding| match self.read(b) {
                    Some(Value::Bool(on)) => Value::Bool(!on),
                    other => panic!("a checkbox is bound to a true-or-false slot, not {other:?}"),
                };
                if let Some(b) = binding(id)
                    && let Some(v) = match (alt, b.toggles) {
                        (false, true) => Some(flipped(&b)),
                        (false, false) => b.payload.clone(),
                        (true, _) => b.alt_payload.clone(),
                    }
                {
                    // Kept for a stroke, which only a stroked control begins,
                    // and dropped at the `End` every gesture finishes with.
                    self.stroke = self.read(&b).map(|from| (from, v.clone()));
                    self.write(&b, v);
                }
            }
            Action::StrokeOver { id } => {
                if let Some((from, to)) = self.stroke.clone()
                    && let Some(b) = binding(id)
                    && self.read(&b).is_some_and(|v| v.equals(&from))
                {
                    self.write(&b, to);
                }
            }
            Action::SetText { id, text } => {
                if let Some(b) = binding(id) {
                    self.write(&b, Value::Str(text));
                }
            }
            Action::Key { .. } | Action::Type { .. } | Action::Caret { .. } | Action::Sideways { .. } => {
                unreachable!("no element of the language takes the keys itself")
            }
        }
    }
}

impl<'p> Pass<'p> {
    /// How `e`, evaluated in `env`, was made, where this pass says where
    /// things were written; see [`explain`].
    fn explain(&self, e: &ast::Expr, env: &Env<'_>) -> Option<Arc<Derived>> {
        self.said.sources.get().then(|| explain::explain(self.prog, e, env))
    }

    /// Note that `e` was read outside a property, by `of`, where this pass
    /// says where things were written.
    fn used(&self, of: UseOf, e: &ast::Expr, env: &Env<'_>) {
        if let Some(derived) = self.explain(e, env) {
            self.said.uses.borrow_mut().push(Use { of, derived });
        }
    }

    /// Note every name and theme entry `items` read, which this frame did
    /// not build, where this pass says where things were written.
    ///
    /// The names are looked up in `env`, where the block would have been
    /// built, so one the block binds for itself is taken for the one it
    /// hides, which only holds more than it need. A component an element
    /// here would instance is looked into as [`Pass::unbuilt_scene`] says.
    fn unbuilt(&self, items: &[ast::Item], env: &Env<'_>) {
        if !self.said.sources.get() {
            return;
        }
        for item in items {
            match item {
                ast::Item::Element(e) => self.unbuilt_element(e, env),
                ast::Item::Let(_, e) => self.unbuilt_reads(e, env),
                ast::Item::If { cond, then, otherwise } => {
                    self.unbuilt_reads(cond, env);
                    self.unbuilt(then, env);
                    self.unbuilt(otherwise, env);
                }
                ast::Item::For { seq, key, body, .. } => {
                    match seq {
                        ast::Over::Each(e) => self.unbuilt_reads(e, env),
                        ast::Over::Count(a, b) => {
                            self.unbuilt_reads(a, env);
                            self.unbuilt_reads(b, env);
                        }
                    }
                    if let Some(k) = key {
                        self.unbuilt_reads(k, env);
                    }
                    self.unbuilt(body, env);
                }
                ast::Item::Children(_) => {
                    if let Some((body, caller)) = &env.instance.children {
                        self.unbuilt(body, caller);
                    }
                }
            }
        }
    }

    /// Note every name and theme entry the element `e` reads, which this
    /// frame did not build, or drew a placeholder for before it read its
    /// properties: another frame, or an edit, may build it.
    fn unbuilt_element(&self, e: &ast::Element, env: &Env<'_>) {
        if !self.said.sources.get() {
            return;
        }
        for p in &e.props {
            self.unbuilt_reads(&p.value, env);
        }
        self.unbuilt(&e.body, env);
        let uses = &self.prog.modules[env.instance.module].uses;
        if let Some(&(_, m)) = uses.iter().find(|(alias, _)| *alias == e.name)
            && !self.prog.modules[m].defs
        {
            self.unbuilt_scene(m, env);
        }
    }

    /// Note every name the scene of component `m` reads from its own
    /// module, for an instance of it in `env` this frame did not build.
    ///
    /// Its scope is made as an instance's is, from its defaults, since the
    /// caller's arguments were not evaluated: a name made from a prop holds
    /// the default's literals besides the caller's, which are noted where the
    /// caller wrote them, and that only holds more than it need. Its model
    /// slots hold their defaults. What making the scope warns of is not
    /// said, since nothing was built, and a definitions module first
    /// evaluated here is evaluated again by the first instance built that
    /// reads it, which then says what it warns of.
    fn unbuilt_scene(&self, m: usize, env: &Env<'_>) {
        let slots = self.prog.modules[m]
            .defaults
            .iter()
            .map(|(name, default, flow, ty)| Slot {
                name: name.clone(),
                // Under no id, since `?` is in none, so it is stored nowhere.
                stored: format!("{}?/{name}", env.instance.prefix),
                index: None,
                default: Some(default.clone()),
                flow: *flow,
                ty: ty.clone(),
                held: ty.clone(),
            })
            .collect();
        let mut inner = env.instance(Instance { module: m, slots: Some(slots), ..Instance::default() });
        let warned = self.said.warnings.borrow().len();
        let unmade: Vec<usize> =
            self.said.defined.borrow().iter().enumerate().filter(|(_, d)| d.is_none()).map(|(i, _)| i).collect();
        let was = self.said.current.replace(m);
        // A scope that fails part way holds the names bound before, and the
        // scene's reads of the rest explain nothing.
        let _ = self.bind_document(&mut inner, m, &[]);
        self.said.current.set(was);
        self.said.warnings.borrow_mut().truncate(warned);
        let mut defined = self.said.defined.borrow_mut();
        for i in unmade {
            defined[i] = None;
        }
        drop(defined);
        let scene = self.prog.modules[m].ast.scene.as_ref().expect("a component without a scene is refused at load");
        self.unbuilt(&scene.body, &inner);
    }

    /// Note every name and theme entry `e` reads, as [`Pass::unbuilt`].
    fn unbuilt_reads(&self, e: &ast::Expr, env: &Env<'_>) {
        use ast::ExprKind as K;
        let note = |d: Option<Arc<Derived>>| {
            if let Some(derived) = d {
                self.said.uses.borrow_mut().push(Use { of: UseOf::Unbuilt, derived });
            }
        };
        match &e.kind {
            K::Num(..) | K::Int(_) | K::Bool(_) | K::Hex(_) => {}
            // Read, though nothing is made of it, so an element kept from
            // the last frame holds what this held only while it is so.
            K::Name(n) => {
                let _ = env.get(n);
                note(env.explained(n))
            }
            K::Field(base, k) if matches!(&base.kind, K::Name(r) if r == "theme") && env.get("theme").is_none() => {
                let _ = env.theme();
                note(env.explained_theme(k))
            }
            K::Field(base, _) => self.unbuilt_reads(base, env),
            K::Str { holes: xs, .. } | K::Call(_, xs) | K::List(xs) | K::Tuple(xs) => {
                xs.iter().for_each(|x| self.unbuilt_reads(x, env))
            }
            K::Record(fs) => fs.iter().for_each(|(_, x)| self.unbuilt_reads(x, env)),
            K::Index(a, b) | K::Binary(_, a, b) => {
                self.unbuilt_reads(a, env);
                self.unbuilt_reads(b, env);
            }
            K::Unary(_, a) => self.unbuilt_reads(a, env),
            K::Cond(c, a, b) => {
                self.unbuilt_reads(c, env);
                self.unbuilt_reads(a, env);
                self.unbuilt_reads(b, env);
            }
        }
    }

    /// Say that something was repaired rather than raised, in the module
    /// whose code is running.
    fn warn(&self, d: Diag) {
        self.said.warnings.borrow_mut().push((self.said.current.get(), d));
    }

    /// Push the palette and the document's `let`s into a frame's scope.
    ///
    /// The palette binds first, so a `let` may build on a named colour, and
    /// the `let`s bind in order, so a later one may use an earlier.
    fn bind_document(
        &self,
        env: &mut Env<'_>,
        module: usize,
        given: &[(String, Value, Option<Arc<Derived>>)],
    ) -> Result<(), Diag> {
        let ast = &self.prog.modules[module].ast;
        let view = self.prog.view(module, env.scheme());
        // Its materials first, which its theme and palette are made of.
        for (name, id) in &self.prog.modules[module].materials {
            env.push(name, Value::Material(*id));
        }
        if module == 0 {
            *self.said.defined.borrow_mut() = (0..self.prog.modules.len()).map(|_| None).collect();
        }
        // The document's theme, before its palette so a palette entry may
        // build on it, and in order so an entry may build on one above it.
        // A component's is for opening it alone: one picture has one theme,
        // and it is the document's, as its rig is.
        //
        // It starts from the prelude's, and replaces entries without adding
        // any. The prelude's palette is bound here too, beneath every name a
        // file binds, and reaches instances with the theme.
        if module == 0 {
            let at = env.scheme().index();
            env.set_theme(self.prog.prelude_theme[at].clone());
            env.set_shared(self.prog.prelude_palette[at].clone());
            let explaining = self.said.sources.get();
            if explaining {
                let prelude = self.prog.prelude_explained(env.scheme());
                env.set_theme_explained(prelude.theme.clone());
                env.set_shared_explained(prelude.palette.clone());
            }
            env.set_materials(self.prog.materials.clone());
            let mut theme = (*self.prog.prelude_theme[at]).clone();
            let mut theme_explained = match explaining {
                true => (*self.prog.prelude_explained(env.scheme()).theme).clone(),
                false => Vec::new(),
            };
            for p in &view.theme {
                let Some(at) = theme.iter().position(|(k, _)| *k == p.name) else {
                    self.damaged(unknown_theme_entry(p, &self.prog.theme_names()), "leaving the theme as it was");
                    continue;
                };
                let v = eval(&p.value, env)?;
                let props = Props::bare("theme", p.value.span, self.prog.materials.clone());
                let f = props.finish_value(&v, p.value.span, &p.name)?;
                self.drain(&props);
                theme[at].1 = Value::Finish(f, FinishLits::of(&v));
                if let Some(how) = self.explain(&p.value, env) {
                    self.said.uses.borrow_mut().push(Use { of: UseOf::Finish, derived: how.clone() });
                    theme_explained.resize(theme.len(), None);
                    theme_explained[at] = Some(how);
                    env.set_theme_explained(Rc::new(theme_explained.clone()));
                }
                env.set_theme(Rc::new(theme.clone()));
            }
        }
        // Definitions before anything of the file's own, which may read them
        // by name: `sizes.label`.
        for (alias, j) in &self.prog.modules[module].uses {
            if self.prog.modules[*j].defs {
                let (v, how) = self.defined(*j, env);
                env.push_explained(alias, v, how);
            }
        }
        // A definitions module's names are each made apart: one that will
        // not evaluate is left out, and the rest are not, so that reading one
        // depends on nothing it does not read.
        let apart = self.prog.modules[module].defs;
        let left_out = |d: Diag| match apart {
            true => {
                self.damaged(d, "leaving it out");
                Ok(())
            }
            false => Err(d),
        };
        for (name, e) in &view.palette {
            // A palette entry is a finish, because a palette is a table of
            // surfaces: the panel colour and the plastic it is made of are one
            // decision, and an accent is a dark window with a lamp behind it.
            // Resolved here rather than at each use so that a colour outside
            // the physical range is reported once, where it is written.
            let made = eval(e, env).and_then(|v| {
                let props = Props::bare("palette", e.span, self.prog.materials.clone());
                let f = props.finish_value(&v, e.span, name)?;
                self.drain(&props);
                Ok(Value::Finish(f, FinishLits::of(&v)))
            });
            match made {
                Ok(v) => {
                    let how = self.explain(e, env);
                    if let Some(derived) = &how
                        && !apart
                    {
                        self.said.uses.borrow_mut().push(Use { of: UseOf::Finish, derived: derived.clone() });
                    }
                    env.push_explained(name, v, how);
                }
                Err(d) => left_out(d)?,
            }
        }
        // Props after the palette, so a default may name a finish, and before
        // the `let`s, which may build on them. What the caller gave is used
        // as given, and its default is not evaluated.
        for (i, (name, e, ..)) in ast.props.iter().enumerate() {
            let made = match given.iter().find(|(k, ..)| k == name) {
                Some((_, v, how)) => Ok((v.clone(), how.clone())),
                None => eval(e, env).map(|v| {
                    let how = self.explain(e, env);
                    if let Some(derived) = &how
                        && !apart
                    {
                        let t = self.declared(module, &ast.props, name).expect("a prop has a type");
                        self.said.uses.borrow_mut().push(Use { of: UseOf::Default(t), derived: derived.clone() });
                    }
                    (v, how)
                }),
            };
            let made = made.and_then(|(v, how)| match &self.prog.modules[module].prop_types[i] {
                crate::check::Ty::Finish => {
                    let props = Props::bare("prop", e.span, self.prog.materials.clone());
                    let f = props.finish_value(&v, e.span, name)?;
                    self.drain(&props);
                    Ok((Value::Finish(f, FinishLits::of(&v)), how))
                }
                _ => Ok((v, how)),
            });
            let (v, how) = match made {
                Ok(made) => made,
                Err(d) => {
                    left_out(d)?;
                    continue;
                }
            };
            #[cfg(feature = "formal")]
            crate::formal::held(e, name, &v);
            env.push_explained(name, v, how);
        }
        for (name, e) in &ast.lets {
            let v = match eval(e, env) {
                Ok(v) => v,
                Err(d) => {
                    left_out(d)?;
                    continue;
                }
            };
            #[cfg(feature = "formal")]
            crate::formal::held(e, name, &v);
            let how = self.explain(e, env);
            if let Some(derived) = &how
                && !apart
            {
                self.said.uses.borrow_mut().push(Use { of: UseOf::Bound, derived: derived.clone() });
            }
            env.push_explained(name, v, how);
        }
        env.freeze();
        Ok(())
    }

    /// The definitions module `m`'s names, as a record, evaluated once a pass.
    ///
    /// In a scope of their own, as an instance's is: the theme, the clock and
    /// the window, and no model, since definitions belong to no instance.
    /// Ones that will not evaluate are reported against their file and leave
    /// the record without them, so it is each use that says what is missing;
    /// the others are made all the same, so the record's derivation is
    /// [`How::Defs`], a read of one field of which holds none of the others.
    fn defined(&self, m: usize, env: &Env<'_>) -> (Value, Option<Arc<Derived>>) {
        if let Some((v, how, read)) = &self.said.defined.borrow()[m] {
            if let Some(read) = read {
                env.replay(read);
            }
            return (v.clone(), how.clone());
        }
        let mut inner = env.instance(Instance { module: m, slots: Some(Vec::new()), ..Instance::default() });
        // Kept for the pass, so an element that uses it after the first
        // reads what the first did in making it.
        inner.open();
        let was = self.said.current.replace(m);
        if let Err(d) = self.bind_document(&mut inner, m, &[]) {
            unreachable!("a definitions module leaves out each name that fails, and fails on none: {d:?}");
        }
        self.said.current.set(was);
        let ast = &self.prog.modules[m].ast;
        let names = self.prog.view(m, env.scheme()).palette.iter().map(|(n, _)| n).chain(ast.lets.iter().map(|(n, _)| n));
        let fields: Vec<(String, Value)> =
            names.filter_map(|n| inner.get(n).map(|v| (n.clone(), v))).collect();
        // A record of the module's names, each made as its scope explained.
        let how = self.said.sources.get().then(|| {
            let parts: Vec<Arc<Derived>> = fields
                .iter()
                .map(|(n, v)| {
                    inner.explained(n).unwrap_or_else(|| {
                        Arc::new(Derived {
                            written: Arc::from(n.as_str()),
                            value: Arc::from(shown(v)),
                            bare: v.is_bare(),
                            how: How::Name,
                            parts: Vec::new(),
                            untaken: Vec::new(),
                        })
                    })
                })
                .collect();
            Arc::new(Derived {
                written: Arc::from(self.prog.modules[m].path.as_str()),
                value: Arc::from(""),
                bare: false,
                how: How::Defs(fields.iter().map(|(n, _)| Arc::from(n.as_str())).collect()),
                parts,
                untaken: Vec::new(),
            })
        });
        let v = Value::Record(fields.into());
        let read = inner.close();
        self.said.defined.borrow_mut()[m] = Some((v.clone(), how.clone(), read));
        (v, how)
    }

    /// A scene's own size, which is a length in pixels: a fraction of the
    /// parent is meaningless when there is no parent.
    fn viewport_px(d: Dim, span: Span) -> Result<f32, Diag> {
        match d {
            Dim::Px(v) if v.is_nan() || v <= 0.0 => Err(Diag::new(span, "a `scene`'s size is more than nothing")
                .note("one made from `window` is nothing until the scene has a size: `window` is the viewport")),
            Dim::Px(v) => Ok(v),
            _ => Err(Diag::new(span, "a `scene`'s size is in pixels")),
        }
    }

    /// The document's scope for a frame with `window` reading as `guess`,
    /// the scene's own properties evaluated in it, and the viewport and
    /// insets they and the host's window make.
    fn scene_scope<'a>(
        &'a self,
        scene: &'a ast::Scene,
        inputs: Inputs<'a>,
        guess: (Size, Edges),
    ) -> Result<(Env<'a>, Props, (Size, Edges)), Diag> {
        let said: &'p Said = self.said;
        let mut env = Env::new(inputs).repairing(said.repairs());
        if self.reuse != Reuse::Off {
            env = env.traced(&said.trace);
        }
        env.set_viewport(guess.0, guess.1);
        self.bind_document(&mut env, 0, &[])?;
        let props = self.props("scene", scene.span, &scene.props, &env)?;
        // The scene is an element like any other, so the size it declares is a
        // property rather than a header. `scene 840 x 340` was a special form
        // in the grammar and is `size = (840px, 340px)` now.
        let size = match props.opt_pair(Prop::Size) {
            Some((w, h)) => Size::new(Self::viewport_px(w, scene.span)?, Self::viewport_px(h, scene.span)?),
            None => {
                return Err(Diag::new(scene.span, "a `scene` declares its `size`")
                    .note("`scene { size = (840px, 340px) }`"));
            }
        };
        // The host's window is asked only of a scene that fills it: any other
        // is the same in a window of any size.
        let window = match props.flag(Prop::Fill).then(|| env.host()).flatten() {
            Some(host) => host,
            None => (size, Edges::ZERO),
        };
        Ok((env, props, window))
    }

    /// The rig a frame is lit by.
    ///
    /// Evaluated per frame against the same scope the tree gets, so a field
    /// may read the model: `key_intensity = if model.key { 1.05 } else { 0 }`
    /// is a switch on the shading chain, written in the document rather than
    /// built into the host. That is a *read*, so the model still has exactly
    /// one writer.
    ///
    /// It costs one expression per field written, a frame, against a hundred
    /// and sixty microseconds of layout, and every consumer already treats the
    /// rig as per-frame data: it travels on the `Scene`, and the host rescales
    /// its lengths for the fit on every frame it draws.
    ///
    /// The vocabulary and the types are `schema::LIGHTING`'s; what is here is
    /// only which field each name lands in. A rig is not an element and has no
    /// `Props`, so the reading is its own -- but the *answers* are the
    /// schema's, so a rig field and an element property are wrong in the same
    /// words and are counted as one complaint when the check pass has already
    /// said it.
    fn rig(&self, env: &Env<'_>) -> Lighting {
        let mut rig = self.prog.prelude_rig[env.scheme().index()];
        // What the prelude makes of a field the document does not write is
        // read too, as a theme role is, so it is edited where it is written.
        if self.said.sources.get() {
            let written = self.prog.view(0, env.scheme()).lighting.iter().map(|p| p.name.as_str()).collect::<Vec<_>>();
            for (name, derived) in &self.prog.prelude_explained(env.scheme()).lighting {
                if !written.contains(&&**name) {
                    self.said.uses.borrow_mut().push(Use { of: UseOf::Rig(name.clone()), derived: derived.clone() });
                }
            }
        }
        let (fields, normalize) = self.rig_fields(0, env);
        for (prop, x) in fields {
            set_rig_field(&mut rig, prop, x);
        }
        match normalize {
            true => rig.normalized(),
            false => rig,
        }
    }

    /// The fields module `module`'s `lighting` block sets, and whether it
    /// asks to normalize.
    fn rig_fields(&self, module: usize, env: &Env<'_>) -> (Vec<(Prop, RigValue)>, bool) {
        let mut fields = Vec::new();
        let mut normalize = false;
        for p in &self.prog.view(module, env.scheme()).lighting {
            let field = Prop::from_name(&p.name);
            let Some(spec) = field.and_then(|f| schema::LIGHTING.iter().find(|s| s.name == f))
            else {
                self.damaged(unknown_rig_field(p), "lighting the frame as if it were not there");
                continue;
            };
            self.used(UseOf::Rig(Arc::from(p.name.as_str())), &p.value, env);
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
                // by eye. The prelude's rig already is, so on a rig written in
                // absolute numbers this only confirms it -- but a rig that
                // reads the model is not fixed, and then it is the difference
                // between switching the key off and going dark, and switching
                // it off while the ambient takes over the exposure. A document
                // that wants to *show* what a layer contributes leaves it out.
                match v.as_bool() {
                    Some(on) => normalize = on,
                    None => self.damaged(
                        Diag::new(p.value.span, format!("`normalize` is true or false, and this is {}", v.described())),
                        "leaving the rig as written",
                    ),
                }
                continue;
            }
            match rig_value(spec.want, &v, spec.name, p.value.span) {
                Ok(x) => fields.push((spec.name, x)),
                Err(d) => self.damaged(d, "leaving this field at its default"),
            }
        }
        (fields, normalize)
    }

    /// What a `for`'s `key` names one repetition as, refused if an earlier
    /// repetition of the same `for` (whose keys are `seen`) took it.
    fn repetition_key(&self, k: &ast::Expr, env: &Env<'_>, seen: &[u64]) -> Result<u64, Diag> {
        let v = eval(k, env)?;
        let h = v.identity().ok_or_else(|| {
            Diag::new(k.span, format!("a `for` key is a number, a string or a name, and this is {}", v.described()))
                .about("not a key")
        })?;
        if seen.contains(&h) {
            return Err(Diag::new(k.span, format!("two repetitions have the key `{}`", v.display()))
                .about("a key taken twice")
                .note("a key says which repetition is which, so each needs its own"));
        }
        Ok(h)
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
    ///
    /// Says what each node it changed had, for undoing.
    fn strip_unbound(&self, tree: &mut Tree) -> Vec<(NodeId, fairlightui_core::semantics::Actions)> {
        // A set, since a scene of thousands of controls asks it of each.
        let bound: rmx::rustc_hash::FxHashSet<Id> = self.said.bindings.borrow().iter().map(|(k, _)| *k).collect();
        let mut undo = Vec::new();
        for i in 0..tree.len() {
            let n = NodeId(i as u32);
            let node = tree.node_mut(n);
            let Some(id) = node.id else { continue };
            if node.semantics.actions.is_empty() {
                continue;
            }
            if !bound.contains(&id) {
                undo.push((n, std::mem::replace(&mut node.semantics.actions, fairlightui_core::semantics::Actions::NONE)));
            }
        }
        undo
    }

    /// A node whose `id` an earlier node in the scene has is reported, and
    /// loses its id and what it can be done to, so that what is routed by
    /// the id, and a carve by it, find the first.
    ///
    /// Decided here, over the finished tree, because two repetitions of a
    /// `for` or two branches' elements may be the two.
    ///
    /// Says what each node it changed had, for undoing.
    fn unname_duplicates(&self, tree: &mut Tree) -> Vec<(NodeId, Id, fairlightui_core::semantics::Actions)> {
        let named = self.said.named.borrow();
        let mut seen: rmx::rustc_hash::FxHashSet<Id> = rmx::rustc_hash::FxHashSet::default();
        let mut undo = Vec::new();
        let running = self.said.current.get();
        for &(n, span, module) in named.iter() {
            let node = tree.node_mut(n);
            // An `icon` takes no id, and `self` outside an instance is none.
            let Some(id) = node.id else { continue };
            if seen.insert(id) {
                continue;
            }
            node.id = None;
            undo.push((n, id, std::mem::replace(&mut node.semantics.actions, fairlightui_core::semantics::Actions::NONE)));
            self.said.current.set(module);
            self.damaged(
                Diag::new(span, "another node in the scene has this `id`")
                    .about("an earlier node has it too")
                    .note("an id names one node: what is done to a control, and a carve, find it by its id")
                    .help("in a `for`, index the id by the repetition, `id = (cell, i)`"),
                "leaving this one without it",
            );
        }
        self.said.current.set(running);
        undo
    }

    /// A carve whose `by` names no node in the scene is reported and dropped.
    ///
    /// Decided here, over the finished tree, because the node named may be
    /// built after the one it cuts, or inside a branch not taken this frame.
    ///
    /// Says what each node it changed had, for undoing.
    fn drop_unnamed_carves(&self, tree: &mut Tree) -> Vec<(NodeId, Arc<[fairlightui_core::relief::Carve]>)> {
        let carving = self.said.carving.borrow();
        let mut undo = Vec::new();
        if carving.is_empty() {
            return undo;
        }
        let ids: rmx::rustc_hash::FxHashSet<Id> =
            (0..tree.len()).filter_map(|i| tree.node(fairlightui_core::node::NodeId(i as u32)).id).collect();
        let running = self.said.current.get();
        for &(n, span, module) in carving.iter() {
            let node = tree.node_mut(n);
            if node.carve.iter().all(|c| ids.contains(&c.by)) {
                continue;
            }
            let kept = node.carve.iter().filter(|c| ids.contains(&c.by)).copied().collect();
            undo.push((n, std::mem::replace(&mut node.carve, kept)));
            self.said.current.set(module);
            self.damaged(
                Diag::new(span, "a carve's `by` names no node in the scene")
                    .about("nothing has this id")
                    .note("`by` is the `id` of the node whose outline is cut out"),
                "leaving that one uncut",
            );
        }
        self.said.current.set(running);
        undo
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
    fn items<'a>(&'a self, items: &'a [ast::Item], b: &mut Builder, env: &mut Env<'a>) {
        let mark = env.mark();
        let base = env.path;
        for (k, item) in items.iter().enumerate() {
            // Each item is a step along the path by its place in the block,
            // so an element is identified by where it is written rather than
            // by what was built before it, which a model change can alter.
            let here = base.then(k as u64);
            env.path = here;
            match item {
                ast::Item::Let(name, e) => match eval(e, env) {
                    Ok(v) => {
                        #[cfg(feature = "formal")]
                        crate::formal::held(e, name, &v);
                        let how = self.explain(e, env);
                        env.push_explained(name, v, how)
                    }
                    // Unbound rather than bound to nothing: a later use is a
                    // bare name, which the property that receives it reports
                    // in its own terms.
                    Err(d) => self.damaged(d, "leaving the name unbound"),
                },
                ast::Item::If { cond, then, otherwise } => {
                    self.used(UseOf::Condition, cond, env);
                    match eval(cond, env).and_then(|c| {
                        c.as_bool().ok_or_else(|| {
                            Diag::new(
                                cond.span,
                                format!("a condition is true or false, not {}", c.kind()),
                            )
                        })
                    }) {
                        Ok(taken) => {
                            self.unbuilt(if taken { otherwise } else { then }, env);
                            env.path = here.then(taken as u64);
                            self.items(if taken { then } else { otherwise }, b, env)
                        }
                        Err(d) => {
                            self.unbuilt(then, env);
                            self.unbuilt(otherwise, env);
                            self.damaged(d, "drawing neither arm")
                        }
                    }
                }
                ast::Item::For { index, binding, seq, key, body, span } => {
                    let each = match seq {
                        ast::Over::Each(e) => eval(e, env).and_then(|s| match &s {
                            Value::List(xs) => Ok(xs.to_vec()),
                            other => Err(Diag::new(*span, format!("`for` needs a list, found {}", other.kind()))
                                .note("`for i in a .. b` counts from `a` up to `b`")),
                        }),
                        // Half-open, as the loop reads.
                        ast::Over::Count(a, b) => end(a, env)
                            .and_then(|lo| Ok((lo, end(b, env)?)))
                            .and_then(|(lo, hi)| steps(lo, hi).map_err(|m| Diag::new(seq.span(), m))),
                    };
                    // The list, explained once, and each element as it.
                    let list = match seq {
                        ast::Over::Each(e) => self.explain(e, env),
                        ast::Over::Count(..) => None,
                    };
                    // A count's start, explained once, which each element
                    // is made from.
                    let start = match seq {
                        ast::Over::Count(a, _) => self.explain(a, env),
                        ast::Over::Each(_) => None,
                    };
                    match seq {
                        ast::Over::Each(_) => {
                            if let Some(derived) = &list {
                                self.said.uses.borrow_mut().push(Use { of: UseOf::Each, derived: derived.clone() });
                            }
                        }
                        ast::Over::Count(_, b) => {
                            if let Some(start) = &start {
                                self.said.uses.borrow_mut().push(Use { of: UseOf::Count, derived: start.clone() });
                            }
                            self.used(UseOf::Count, b, env);
                        }
                    }
                    let nothing = |pass: &Self, env: &Env<'_>| {
                        if let Some(k) = key {
                            pass.unbuilt_reads(k, env);
                        }
                        pass.unbuilt(body, env);
                    };
                    match each {
                        Err(d) => {
                            nothing(self, env);
                            self.damaged(d, "drawing no repetitions")
                        }
                        Ok(items) if items.is_empty() => nothing(self, env),
                        Ok(items) => {
                            let mut seen = Vec::new();
                            for (i, v) in items.into_iter().enumerate() {
                                let inner = env.mark();
                                if let Some(ix) = index {
                                    #[cfg(feature = "formal")]
                                    crate::formal::held(seq.site(), ix, &Value::int(i as i64));
                                    let how = self.said.sources.get().then(|| explain::place(ix, i));
                                    env.push_explained(ix, Value::int(i as i64), how);
                                }
                                #[cfg(feature = "formal")]
                                crate::formal::held(seq.site(), binding, &v);
                                let how = match (&list, &start) {
                                    (Some(list), _) => Some(explain::element(list, i, &v)),
                                    // A count's element is its start and its
                                    // place.
                                    (None, Some(start)) => Some(explain::counted(binding, start, i, &v)),
                                    (None, None) => None,
                                };
                                env.push_explained(binding, v, how);
                                // A repetition is where it is in the list,
                                // unless it says what it is.
                                if let Some(k) = key {
                                    self.used(UseOf::Key, k, env);
                                }
                                let step = match key {
                                    None => i as u64,
                                    Some(k) => match self.repetition_key(k, env, &seen) {
                                        Ok(h) => {
                                            seen.push(h);
                                            h
                                        }
                                        Err(d) => {
                                            self.damaged(d, "keying it by its place instead");
                                            i as u64
                                        }
                                    },
                                };
                                env.path = here.then(step);
                                self.items(body, b, env);
                                env.truncate(inner);
                            }
                        }
                    }
                }
                ast::Item::Element(e) => self.element(e, b, env),
                // The caller's body, in the caller's scope and the caller's
                // file. Outside an instance there is no caller, and nothing.
                ast::Item::Children(_) => {
                    let instance = env.instance.clone();
                    if let Some((body, caller)) = &instance.children {
                        let mut caller = caller.clone();
                        let was = self.said.current.replace(caller.instance.module);
                        self.items(body, b, &mut caller);
                        self.said.current.set(was);
                    }
                }
            }
        }
        env.path = base;
        env.truncate(mark);
    }

    /// Report damage that cost something, and say what was drawn instead.
    fn damaged(&self, d: Diag, instead: &str) {
        self.warn(d.lowered().note(instead));
    }

    /// Build one element, and, while tracing, say whether the last frame
    /// could have given it.
    ///
    /// It could have where it begins in the same place as it did and every
    /// read it made from outside itself has the answer it had. Under
    /// [`Reuse::Verify`] it must then build what it built.
    fn element<'a>(&'a self, e: &'a ast::Element, b: &mut Builder, env: &mut Env<'a>) {
        if !env.tracing() {
            return self.build_element(e, b, env);
        }
        // A leaf is kept with the element around it, which reads what it
        // reads, and not on its own: it costs less to build again than to
        // keep a record of, and most elements are leaves. One at the top of
        // the scene has nothing around it, and is its own.
        let component = self.prog.modules[env.instance.module].uses.iter().any(|(alias, _)| *alias == e.name);
        if e.body.is_empty() && !component && env.inside_element() {
            let mut stats = self.said.stats.get();
            stats.elements += 1;
            self.said.stats.set(stats);
            return self.build_element(e, b, env);
        }
        let context = Context {
            path: env.path,
            prefix: env.instance.prefix.clone(),
            this: env.instance.this,
            module: env.instance.module,
            slots: env.instance.slots.clone(),
            running: self.said.current.get(),
            key_scope: b.key_scope(),
            seed: b.seed(),
        };
        let key = env.path.key;
        let last = self.last.and_then(|m| Some((m, *m.at.get(&key)?)));
        let kept = last.is_some_and(|(m, i)| {
            let was = &m.built[i];
            !was.opaque && *was.context == context && env.still(&was.reads)
        });
        if kept && self.reuse.keeps() {
            let (m, i) = last.expect("kept from somewhere");
            return self.keep(m, i, b, env);
        }
        let outermost = kept && self.said.keeping.get() == 0;
        self.said.keeping.set(self.said.keeping.get() + kept as usize);

        let (from, marks, before) = (b.tree().len(), self.said.marks(), self.said.stats.get().elements);
        // In the order built, so what is inside it follows it.
        let at = {
            let mut memo = self.said.memo.borrow_mut();
            memo.built.push(Built {
                key,
                context: Rc::new(context),
                // Read once it is built.
                reads: self.said.nothing_read.clone(),
                opaque: false,
                nodes: from..from,
                said: (marks, marks),
                scope_after: None,
                inside: 0,
                elements: 0,
                span: e.span,
            });
            memo.built.len() - 1
        };
        env.open();
        self.build_element(e, b, env);
        let frame = env.close().expect("a traced scope opens and closes a frame");
        self.said.keeping.set(self.said.keeping.get() - kept as usize);

        let mut stats = self.said.stats.get();
        stats.elements += 1;
        let elements = stats.elements - before;
        stats.opaque += frame.opaque as usize;
        if outermost {
            stats.kept += elements;
            stats.kept_nodes += b.tree().len() - from;
        }
        self.said.stats.set(stats);
        let mut memo = self.said.memo.borrow_mut();
        let inside = memo.built.len() - at - 1;
        let built = &mut memo.built[at];
        built.reads = frame.reads;
        built.opaque = frame.opaque;
        built.nodes = from..b.tree().len();
        built.said.1 = self.said.marks();
        built.scope_after = b.key_scope();
        built.inside = inside;
        built.elements = elements;
        memo.at.insert(key, at);
    }

    /// Put element `at` of the last frame in this one as it was: its nodes,
    /// what it said, what is known of everything inside it, and what it read
    /// from outside itself, which the elements around it read too.
    fn keep(&self, last: &Memo, at: usize, b: &mut Builder, env: &Env<'_>) {
        let was = &last.built[at];
        let base = b.tree().len();
        b.splice(was.nodes.clone());
        b.set_key_scope(was.scope_after);
        let marks = self.said.marks();
        self.said.replay(last, was, base);

        let mut memo = self.said.memo.borrow_mut();
        for inner in &last.built[at..=at + was.inside] {
            let start = inner.nodes.start - was.nodes.start + base;
            let moved = Built {
                nodes: start..start + inner.nodes.len(),
                said: (inner.said.0.moved(was.said.0, marks), inner.said.1.moved(was.said.0, marks)),
                ..inner.clone()
            };
            let n = memo.built.len();
            memo.at.insert(moved.key, n);
            memo.built.push(moved);
        }
        drop(memo);
        env.reask(&was.reads);

        let mut stats = self.said.stats.get();
        stats.elements += was.elements;
        stats.kept += was.elements;
        stats.kept_nodes += was.nodes.len();
        self.said.stats.set(stats);
    }

    /// Build one element, or a placeholder where it could not be built.
    ///
    /// Element-scope damage: what is lost is this subtree and not the frame.
    /// The placeholder takes the element's own layout properties where there
    /// are any, so the hole is the size and in the place the element would
    /// have been -- see `build::placeholder`.
    fn build_element<'a>(&'a self, e: &'a ast::Element, b: &mut Builder, env: &mut Env<'a>) {
        let uses = &self.prog.modules[env.instance.module].uses;
        if let Some(&(_, m)) = uses.iter().find(|(alias, _)| *alias == e.name) {
            if self.prog.modules[m].defs {
                self.damaged(
                    Diag::new(e.span, format!("`{}` is definitions, which draw nothing", e.name))
                        .about("not an element")
                        .note(format!("what they define is read by name: `{}.name`", e.name)),
                    "drawing a placeholder in its place",
                );
                self.unbuilt_element(e, env);
                b.leaf(build::placeholder(None));
                return;
            }
            return self.instance(m, e, b, env);
        }
        let Some(ctor) = build::lookup(&e.name) else {
            self.damaged(
                Diag::new(e.span, format!("`{}` is not an element", e.name))
                    .about("not an element")
                    .did_you_mean(&e.name, build::ELEMENTS.iter().copied())
                    .note(format!("available: {}", build::ELEMENTS.join(" "))),
                "drawing a placeholder in its place",
            );
            self.unbuilt_element(e, env);
            b.leaf(build::placeholder(None));
            return;
        };

        // `bind` is resolved from the AST rather than the value, because what
        // is wanted is the slot's *name* and evaluating it would give its
        // contents. This is the whole data model: `bind` names the slot a
        // control reads for its display and writes when the user acts.
        let mut bound = match self.bind_of(e, env) {
            Ok(b) => b,
            Err(d) => {
                self.damaged(d, "drawing a placeholder in its place");
                self.unbuilt_element(e, env);
                b.leaf(build::placeholder(None));
                return;
            }
        };

        // Whether it is turned off, by its own `enabled` or by what it is in,
        // read before the rest of its properties, which may ask, as may
        // everything inside it. It is read on its own, and left out of the
        // bag below.
        let scope = env.mark();
        let given = e.props.iter().position(|p| p.name == "enabled");
        let (own, own_how) = match given {
            None => (true, None),
            Some(i) => match self.props(&e.name, e.span, std::slice::from_ref(&e.props[i]), env) {
                Ok(p) => {
                    let on = p.flag(Prop::Enabled);
                    self.drain(&p);
                    (on, self.explain(&e.props[i].value, env))
                }
                Err(d) => {
                    self.damaged(d, "drawing a placeholder in its place");
                    self.unbuilt_element(e, env);
                    b.leaf(build::placeholder(None));
                    return;
                }
            },
        };
        // Only an element that says or is a control asks what it is in,
        // so that no other is rebuilt when that changes; `enabled` is
        // whether this one is turned off only for those, and every other
        // reads it from what it is in where it asks.
        let control = bound.slot.is_some() || bound.says.is_some();
        let enabled = if given.is_some() || control { own && env.enabled() } else { true };
        if given.is_some() {
            let how = own_how.map(|own| explain::turned_on(own, env.enabled_explained()));
            env.set_enabled(enabled, how);
        }
        bound.disabled = !enabled;

        // A control's own properties, and everything inside it, may ask
        // whether it is held down or under the pointer, which one turned off
        // never is. An `id` that will not read is said below, where the bag
        // reads it.
        if let Some(p) = e.props.iter().find(|p| p.name == "id")
            && let Ok(v) = eval(&p.value, env)
            && let Some(id) = crate::props::scoped_id(&v, &env.instance.prefix, env.instance.this)
        {
            let (hovered, pressed) = if enabled { env.pointer(id) } else { (false, false) };
            bound.pressed = pressed;
            env.push("pressed", Value::Bool(pressed));
            env.push("hovered", Value::Bool(hovered));
        }

        // Nothing to read the placeholder's own box off yet: a property whose
        // expression will not evaluate takes the whole bag with it.
        let rest: Vec<ast::Prop>;
        let written_props = match given {
            None => &e.props[..],
            Some(i) => {
                rest = e.props.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, p)| p.clone()).collect();
                &rest[..]
            }
        };
        let props = match self.props(&e.name, e.span, written_props, env) {
            Ok(p) => p,
            Err(d) => {
                self.damaged(d, "drawing a placeholder in its place");
                self.unbuilt_element(e, env);
                b.leaf(build::placeholder(None));
                env.truncate(scope);
                return;
            }
        };

        // Its texture seed: the one written, or where it is in the document.
        // What is inside it steps on from the same place, so a `seed` gives a
        // whole subtree its variants and two elements given one seed match.
        let written = props.opt_int(Prop::Seed).and_then(|n| {
            build::seed_of(n, props.span_of(Prop::Seed).unwrap_or(props.span))
                .inspect_err(|d| self.damaged(d.clone(), "seeding it by where it is"))
                .ok()
        });
        let (seed, base) = match written {
            Some(s) => (s as u32 & SEED_MASK, env.path.reseeded(s)),
            None => (env.path.texture_seed(), env.path),
        };
        env.path = base;
        let outer = b.set_seed(Some(seed));
        // And which element it is: every node it builds is keyed from where
        // it is written, so one an `if` before it adds or removes does not
        // move it.
        let key = base.key;

        let instance = env.instance.prefix.clone();
        let env_module = env.instance.module;
        let ctor_name = props.element;
        let written = self.said.sources.get().then(|| {
            let id = e.props.iter().find(|p| p.name == "id").and_then(|p| eval(&p.value, env).ok());
            let id = id.and_then(|v| crate::props::id_text(&v, "an `id`").ok()).map(|n| format!("{}{n}", env.instance.prefix));
            let fields = e.props.iter().map(|p| self.field(env_module, &p.name, &p.value, env)).collect();
            self.write_down(env_module, e.span, &e.name, None, id, fields, b.tree().len())
        });
        let written = written.flatten();
        let cell = RefCell::new(env);
        let mut kids = |b: &mut Builder| -> Result<(), Diag> {
            let mut env = cell.borrow_mut();
            self.items(&e.body, b, &mut env);
            Ok(())
        };
        let out = b.keyed(key, |b| ctor(b, &props, &bound, &mut kids));
        self.wrote(written, b.tree().len());
        b.set_seed(outer);
        let env = cell.into_inner();
        env.truncate(scope);

        match out {
            // Recorded after the build rather than before it. While a failed
            // element cost the whole frame there was nothing to leave behind;
            // now there is, and a binding for an id that never reached the
            // display list is a slot nothing can write.
            Ok(n) => {
                if self.said.sources.get()
                    && let Some(entry) = props.find(Prop::Finish)
                {
                    let at = Lit::at(env_module, entry.span);
                    self.said.picked.borrow_mut().push((n, ctor_name, at, FinishLits::of(&entry.value)));
                }
                if let Some(span) = props.span_of(Prop::Carve) {
                    self.said.carving.borrow_mut().push((n, span, self.said.current.get()));
                }
                if let Some(span) = props.span_of(Prop::Id) {
                    self.said.named.borrow_mut().push((n, span, self.said.current.get()));
                }
                // `bind` is claimed on every element, since the document
                // resolves it rather than the element -- but only an element
                // that can be routed to has an `id` to record it against.
                // `icon` has none.
                if control
                    && props.declares(Prop::Id)
                    && let Some(id) = props.opt_id(Prop::Id)
                {
                    self.said.bindings.borrow_mut().push((
                        id,
                        Binding {
                            slot: bound.slot.clone(),
                            says: bound.says.clone(),
                            toggles: bound.toggles,
                            payload: bound.payload.clone(),
                            alt_payload: bound.alt_payload.clone(),
                            instance: instance.to_string(),
                            index: bound.index,
                            // A widget declares no `steps`; its own build
                            // reads the rest of what it has.
                            steps: if props.declares(Prop::Steps) { build::steps_of(&props).ok().flatten() } else { None },
                            disabled: bound.disabled,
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
                self.unbuilt(&e.body, env);
                b.leaf(build::placeholder(Some(&props)));
            }
        }
        self.drain(&props);
    }

    /// Build one instance of the component in module `m`.
    ///
    /// The instance's arguments are read in the caller's scope; the
    /// component's body is built in a scope of its own, holding its palette,
    /// its props and its `let`s, with its model slots resolved to where this
    /// instance keeps them.
    fn instance<'a>(&'a self, m: usize, e: &'a ast::Element, b: &mut Builder, env: &mut Env<'a>) {
        let comp = &self.prog.modules[m];
        let ast = &comp.ast;
        let mut segment = None;
        let mut this = This::Unnamed;
        let mut given = Vec::new();
        let mut passed: Vec<(String, String, Option<usize>)> = Vec::new();
        let mut placed: Vec<ast::Prop> = Vec::new();
        let mut seed = None;
        let mut own_enabled = true;
        let mut enabled_given = false;
        let mut enabled_how = None;
        for p in &e.props {
            if p.name == "id" {
                let read = eval(&p.value, env).and_then(|v| Ok((id_segment(&v, p.value.span)?, v)));
                match read {
                    Ok((s, v)) => {
                        segment = Some(s);
                        let id = crate::props::scoped_id(&v, &env.instance.prefix, env.instance.this);
                        this = This::Id(id.expect("a segment is a name"));
                    }
                    Err(d) => self.damaged(d, "scoping nothing under it"),
                }
            } else if ast.props.iter().any(|(n, ..)| *n == p.name) {
                match eval(&p.value, env) {
                    Ok(v) => given.push((p.name.clone(), v, self.explain(&p.value, env))),
                    Err(d) => self.damaged(d, "leaving it at its default"),
                }
            } else if ast.model.iter().any(|(n, ..)| *n == p.name) {
                match self.place(&p.value, env) {
                    Ok((_, stored, index)) => passed.push((p.name.clone(), stored, index)),
                    Err(d) => self.damaged(
                        d.note(format!("`{}` is a model slot of `{}`, so it is passed a place: `model.x` or `model.xs[i]`", p.name, e.name)),
                        "keeping it the instance's own",
                    ),
                }
            } else if schema::places(&p.name) {
                placed.push(p.clone());
            } else if p.name == "seed" {
                // In `check::instance`'s words for a seed of the wrong kind,
                // so the two count as one complaint.
                match eval(&p.value, env).and_then(|v| match v {
                    Value::Int(n) => build::seed_of(n, p.value.span),
                    other => Err(Diag::new(p.value.span, crate::env::not_whole("`seed`", &other.described()))),
                }) {
                    Ok(x) => seed = Some(x),
                    Err(d) => self.damaged(d, "seeding it by where it is"),
                }
            } else if p.name == "enabled" {
                // Read as a `stack` reads it, and turning off everything in
                // the instance, as it does everything in a `stack`.
                // One that will not read is turned off, as an element whose
                // `enabled` will not read draws a placeholder and nothing in
                // it can be used.
                enabled_given = true;
                match self.props("stack", e.span, std::slice::from_ref(p), env) {
                    Ok(read) => {
                        own_enabled = read.flag(Prop::Enabled);
                        enabled_how = self.explain(&p.value, env);
                        self.drain(&read);
                    }
                    Err(d) => {
                        own_enabled = false;
                        self.damaged(d, "turning it off");
                    }
                }
            } else {
                self.damaged(not_an_argument(e, ast, p), "ignoring it");
            }
        }
        // Read in the caller's scope, as every argument is, and as a `stack`
        // would read them, since that is the vocabulary they come from.
        let placement = match self.props("stack", e.span, &placed, env) {
            Ok(p) => (!placed.is_empty()).then_some(p),
            Err(d) => {
                self.damaged(d, "placing it where the component puts it");
                None
            }
        };

        let own: Vec<&str> = ast
            .model
            .iter()
            .map(|(n, ..)| n.as_str())
            .filter(|n| !passed.iter().any(|(k, ..)| k == n))
            .collect();
        let prefix = match &segment {
            Some(s) => Rc::from(format!("{}{s}/", env.instance.prefix)),
            None => env.instance.prefix.clone(),
        };
        let needs = if !own.is_empty() {
            Some(format!("its `{}` is its own state, and the id is where that is kept", own.join("`, `")))
        } else if ast.scene.as_ref().is_some_and(|sc| selves(&sc.body).is_ok_and(|v| !v.is_empty())) {
            Some("a control inside it is `id = self`, which is the instance's id".to_string())
        } else {
            None
        };
        if segment.is_none()
            && let Some(why) = needs
        {
            self.damaged(
                Diag::new(e.span, format!("`{}` needs an `id`", e.name)).about("no `id`").note(why),
                "drawing a placeholder in its place",
            );
            self.unbuilt_element(e, env);
            b.leaf(build::placeholder(None));
            return;
        }

        let slots: Vec<Slot> = comp
            .defaults
            .iter()
            .map(|(name, default, flow, ty)| {
                let (stored, index, held, default) = match passed.iter().find(|(k, ..)| k == name) {
                    Some((_, s, i)) => {
                        let (held, default) = match &env.instance.slots {
                            Some(slots) => {
                                let c = slots.iter().find(|c| c.stored == *s).expect("a place passed is a caller's slot's");
                                (c.held.clone(), c.default.clone())
                            }
                            None => (env.held(s), None),
                        };
                        (s.clone(), *i, held, default)
                    }
                    None => {
                        // Said whether it is stored yet or not, which an
                        // intent finds out, and which storing it would
                        // otherwise make every reader of it ask again.
                        let stored = format!("{prefix}{name}");
                        self.said.unwritten.borrow_mut().push((stored.clone(), default.clone()));
                        (stored, None, ty.clone(), Some(default.clone()))
                    }
                };
                Slot { name: name.clone(), stored, index, default, flow: *flow, ty: ty.clone(), held }
            })
            .collect();
        if segment.is_some() {
            self.said.instances.borrow_mut().push(Seen { path: prefix.to_string(), module: m, slots: slots.clone() });
        }
        // The component's own elements and the caller's body inside it each
        // step on from the instance's place, or from its `seed`, apart.
        let base = seed.map_or(env.path, |s| env.path.reseeded(s));
        // A component's body is a scope of its own, so whether it is turned
        // on is carried in, to it and to the caller's body it is given.
        let enabled = own_enabled && env.enabled();
        let how = match enabled_how {
            Some(own) => Some(explain::turned_on(own, env.enabled_explained())),
            None => env.enabled_explained(),
        };
        let carried = enabled_given || env.enabled_said();
        let mut caller = env.clone();
        caller.path = base.then(2);
        if enabled_given {
            caller.set_enabled(enabled, how.clone());
        }
        let mut inner = env.instance(Instance {
            prefix,
            this,
            slots: Some(slots),
            module: m,
            children: Some((&e.body, caller)),
        });
        inner.path = base.then(1);

        let was = self.said.current.replace(m);
        let first = b.tree().len();
        let written = if self.said.sources.get() {
            let id = segment.as_ref().map(|s| format!("{}{s}", env.instance.prefix));
            let caller = env.instance.module;
            // Its model slots are said as slots, from inside it.
            let fields = e
                .props
                .iter()
                .filter(|p| p.name != "id" && !ast.model.iter().any(|(n, ..)| *n == p.name))
                .map(|p| Field { declared: self.declared(m, &ast.props, &p.name), ..self.field(caller, &p.name, &p.value, env) })
                .collect();
            self.write_down(caller, e.span, &e.name, Some(m), id, fields, first)
        } else {
            None
        };
        // Before its file binds, so its props and `let`s may ask too.
        if carried {
            inner.set_enabled(enabled, how);
        }
        match self.bind_document(&mut inner, m, &given) {
            Ok(()) => {
                if let Some(i) = written {
                    let (slots, lets) = self.scope_fields(m, &inner);
                    let mut outline = self.said.outline.borrow_mut();
                    let w = &mut outline[i as usize];
                    // The props it was not given, at their defaults.
                    for (name, default, ..) in &ast.props {
                        if !w.props.iter().any(|f| *f.name == **name) {
                            let v = inner.get(name).map(|v| shown(&v)).unwrap_or_default();
                            let written = self.written(m, default.span);
                            w.props.push(Field {
                                name: Arc::from(name.as_str()),
                                value: Arc::from(same_or(&written, v)),
                                written: Arc::from(written),
                                derived: inner.explained(name),
                                declared: self.declared(m, &ast.props, name),
                            });
                        }
                    }
                    (w.slots, w.lets) = (slots, lets);
                }
                let scene = ast.scene.as_ref().expect("a component without a scene is refused at load");
                self.items(&scene.body, b, &mut inner);
            }
            Err(d) => {
                self.damaged(d, "drawing a placeholder in its place");
                self.unbuilt(&e.body, env);
                let scene = ast.scene.as_ref().expect("a component without a scene is refused at load");
                self.unbuilt(&scene.body, &inner);
                b.leaf(build::placeholder(None));
            }
        }
        self.said.current.set(was);
        self.wrote(written, b.tree().len());

        // The first node the instance made is its root, since nothing made
        // before it is in it; the root's siblings made since are the others
        // at its top.
        //
        // Where an instance sits is its caller's to say. A `pin`, `at` or
        // `place_x` at the top of a component placed it in the component's
        // own scene, which is only there when the file is opened on its own:
        // here they would reach into a parent the component cannot see, and
        // a caller who gave it only a size would find it out of the flow.
        if b.tree().len() > first {
            let tops: Vec<NodeId> =
                std::iter::successors(Some(NodeId(first as u32)), |&n| b.tree().next_sibling(n)).collect();
            for n in tops {
                let style = &mut b.tree_mut().node_mut(n).style;
                style.position = fairlightui_core::node::Position::InFlow;
                style.place = Default::default();
            }
        }
        if let Some(placement) = placement
            && b.tree().len() > first
        {
            let root = NodeId(first as u32);
            let top = std::iter::successors(Some(root), |&n| b.tree().next_sibling(n)).count();
            if top == 1 {
                build::place(&placement, b.tree_mut().node_mut(root));
            } else {
                self.damaged(
                    Diag::new(e.span, format!("`{}` built {top} boxes at its top, so there is no one box to place", e.name))
                        .about("placed here")
                        .note("a component a caller places is one element at its top, with everything else inside it"),
                    "placing none of them",
                );
            }
            self.drain(&placement);
        }
    }

    /// The model slot `e` names, as the name it is known by here and the name
    /// it is stored under, and the element of it if `e` names one:
    /// `model.cells[i]` is element `i` of the slot `cells`, and so is
    /// `model.slot` inside an instance whose `slot` was passed that.
    ///
    /// Resolved from the AST rather than the value, because what is wanted is
    /// the slot's *name* and evaluating it would give its contents.
    fn place(&self, e: &ast::Expr, env: &Env<'_>) -> Result<(String, String, Option<usize>), Diag> {
        if let ast::ExprKind::Index(base, ix) = &e.kind
            && is_slot(base)
        {
            let (name, stored, already) = self.place(base, env)?;
            if let Some(j) = already {
                return Err(Diag::new(e.span, format!("`{name}` is element {j} of `{stored}`, and has no elements of its own to name"))
                    .note("a slot passed one element of a list is that element; index the list where it is whole"));
            }
            let i = element_number(&eval(ix, env)?).map_err(|m| Diag::new(ix.span, m))?;
            // Its length alone, where it is a stored list, so the element
            // bound does not read every other.
            let len = match env.slot_len(&name) {
                Some(n) => n,
                None => match env.slot(&name) {
                    Some(Value::List(xs)) => xs.len(),
                    Some(other) => {
                        return Err(Diag::new(base.span, format!("`{name}` holds {}, which has no elements", other.described())));
                    }
                    None => unreachable!("`place` found `{name}`"),
                },
            };
            if i >= len {
                return Err(Diag::new(ix.span, format!("element {i} is past the end of `{name}`, which holds {len}")));
            }
            return Ok((name, stored, Some(i)));
        }
        let name = match &e.kind {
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
                return Err(Diag::new(e.span, "this names no model slot")
                    .note("a slot is written `model.attack` or `model[p.slot]`"));
            }
        };
        let (stored, index) = env.stored(&name).ok_or_else(|| {
            Diag::new(e.span, format!("no model slot named `{name}`")).did_you_mean(&name, env.slot_names())
        })?;
        Ok((name, stored, index))
    }

    /// Move whatever the property bag repaired into the document's own list,
    /// where it is deduplicated and rendered against the source.
    /// Note an element as written, inside the one being built, and make it
    /// the one being built; its nodes start at `first`. Nothing unless the
    /// pass is saying where things were written.
    #[allow(clippy::too_many_arguments)]
    fn write_down(
        &self,
        module: usize,
        span: Span,
        name: &str,
        component: Option<usize>,
        id: Option<String>,
        props: Vec<Field>,
        first: usize,
    ) -> Option<u32> {
        if !self.said.sources.get() {
            return None;
        }
        let mut outline = self.said.outline.borrow_mut();
        let i = outline.len() as u32;
        outline.push(WrittenDown {
            parent: self.said.writing.get(),
            name: Arc::from(name),
            component: component.map(|m| Arc::from(self.prog.modules[m].path.as_str())),
            file: Arc::from(self.prog.modules[module].path.as_str()),
            line: self.line(module, span.start),
            id: id.map(Arc::from),
            nodes: first as u32..first as u32,
            rect: None,
            props,
            slots: Vec::new(),
            lets: Vec::new(),
        });
        self.said.writing.set(Some(i));
        Some(i)
    }

    /// The element `written` down is built, up to node `end`: the next is
    /// beside it rather than inside.
    fn wrote(&self, written: Option<u32>, end: usize) {
        let Some(i) = written else { return };
        let mut outline = self.said.outline.borrow_mut();
        let w = &mut outline[i as usize];
        w.nodes.end = end as u32;
        self.said.writing.set(w.parent);
    }

    /// The line `at` is on in module `m`'s file, from 1.
    fn line(&self, m: usize, at: usize) -> u32 {
        let mut lines = self.said.lines.borrow_mut();
        let starts = lines[m].get_or_insert_with(|| {
            std::iter::once(0).chain(self.prog.modules[m].src.match_indices('\n').map(|(i, _)| i + 1)).collect()
        });
        starts.partition_point(|&s| s <= at) as u32
    }

    /// The text of `span` in module `m`'s file.
    fn written(&self, m: usize, span: Span) -> String {
        self.prog.modules[m].src.get(span.start..span.end).unwrap_or_default().to_string()
    }

    /// The type component `m` declares its prop `name`, as written there.
    fn declared(&self, m: usize, props: &[(String, ast::Expr, Span, ast::TypeExpr)], name: &str) -> Option<Arc<str>> {
        let (.., t) = props.iter().find(|(n, ..)| n == name)?;
        Some(Arc::from(self.written(m, t.span)))
    }

    /// A property as written in module `m`, and what it came to in `env`.
    fn field(&self, m: usize, name: &str, e: &ast::Expr, env: &Env<'_>) -> Field {
        if !self.said.sources.get() {
            let written = self.written(m, e.span);
            let value = eval(e, env).map(|v| shown(&v)).unwrap_or_else(|d| format!("will not read: {}", d.message));
            return Field {
                name: Arc::from(name),
                value: Arc::from(same_or(&written, value)),
                written: Arc::from(written),
                derived: None,
                declared: None,
            };
        }
        let x = self.prog.expression(e, env);
        let (value, derived) = match &x.constant {
            Some(c) => (c.shown.clone(), c.derived.clone()),
            None => env.remembering(|| {
                let value = eval(e, env).map(|v| shown(&v)).unwrap_or_else(|d| format!("will not read: {}", d.message));
                (Arc::from(same_or(&x.written, value)), explain::explain(self.prog, e, env))
            }),
        };
        Field { name: Arc::from(name), value, written: x.written.clone(), derived: Some(derived), declared: None }
    }

    /// Module `m`'s model slots and `let`s, as `env`, its scope, holds them.
    fn scope_fields(&self, m: usize, env: &Env<'_>) -> (Vec<Field>, Vec<Field>) {
        let module = &self.prog.modules[m];
        let slots = module
            .defaults
            .iter()
            .map(|(name, ..)| {
                let stored = env.stored(name).map(|(s, i)| match i {
                    Some(i) => format!("{s}[{i}]"),
                    None => s,
                });
                Field {
                    name: Arc::from(name.as_str()),
                    written: Arc::from(stored.unwrap_or_default()),
                    value: Arc::from(env.slot(name).map(|v| shown(&v)).unwrap_or_default()),
                    derived: None,
                    declared: None,
                }
            })
            .collect();
        let lets = module
            .ast
            .lets
            .iter()
            .map(|(name, e)| {
                let written = self.written(m, e.span);
                let value = env.get(name).map(|v| shown(&v)).unwrap_or_default();
                Field {
                    name: Arc::from(name.as_str()),
                    value: Arc::from(same_or(&written, value)),
                    written: Arc::from(written),
                    derived: env.explained(name),
                    declared: None,
                }
            })
            .collect();
        (slots, lets)
    }

    fn drain(&self, p: &Props) {
        for d in p.take_warnings() {
            self.warn(d);
        }
    }

    /// Resolve `bind` to a slot name and the value it holds, or `says` to
    /// the word a press says instead.
    fn bind_of(&self, e: &ast::Element, env: &Env<'_>) -> Result<Bound, Diag> {
        let find = |name: &str| e.props.iter().find(|p| p.name == name);
        let boxed = matches!(e.name.as_str(), "row" | "column" | "stack");
        // The empty string is no word, so a component can pass along a
        // `says` it was not given and be the button its `bind` makes it.
        let says = match find("says") {
            Some(p) if boxed => match eval(&p.value, env)? {
                Value::Str(s) if s.is_empty() => None,
                says @ Value::Call(..) => Some(says),
                other => {
                    return Err(Diag::new(p.value.span, "a control says an event its file declares, not a string")
                        .about(other.described())
                        .help("`says = undo()`, with `events { undo() }` at the top of the file"));
                }
            },
            _ => None,
        };
        let bind = find("bind");
        if says.is_none() && bind.is_none() {
            return Ok(Bound::default());
        }
        // What kind of control a box is is its role's to say, and what else
        // it is written with is held to that. A `field` is what it is.
        let kind = match boxed {
            false => None,
            true => {
                let role = match find("role") {
                    Some(p) => match eval(&p.value, env)? {
                        Value::Name(n) => Some(n),
                        // Not a role at all, which the property bag says.
                        _ => return Ok(Bound::default()),
                    },
                    None => None,
                };
                let writes = build::Writes { value: find("value").is_some() || find("alt_value").is_some(), says: says.is_some() };
                let kind = build::kind_for(&e.name, role.as_deref(), writes).map_err(|(said, help, at)| {
                    let span = match at {
                        build::At::Element => None,
                        build::At::Role => find("role").map(|p| p.value.span),
                        build::At::Value => find("value").or_else(|| find("alt_value")).map(|p| p.value.span),
                        build::At::Says => find("says").map(|p| p.value.span),
                    };
                    Diag::new(span.unwrap_or(e.span), said).help(help)
                })?;
                Some(kind)
            }
        };
        // A control that says an event writes nothing, whatever it is bound to.
        if let Some(says) = says {
            return Ok(Bound { says: Some(says), ..Bound::default() });
        }
        let prop = bind.expect("a control that says nothing is bound");
        let (name, slot, index) = self.place(&prop.value, env).map_err(|d| {
            d.note("`bind` is written `bind = model.attack`, `bind = model[p.slot]` or `bind = model.cells[i]`")
        })?;
        // An input is its caller's to write, which the check pass says at
        // load of a slot it can name; this is the slot a name held in a
        // value turned out to be.
        let flow = self.prog.modules[env.instance.module].ast.model.iter().find(|(n, ..)| *n == name).map(|(.., f, _)| *f);
        if flow == Some(ast::Flow::In) {
            return Err(Diag::new(prop.value.span, format!("`{name}` is an input, and a control bound to it writes it"))
                .about("an input")
                .note("an `in` slot is the caller's to write; mark it neither `in` nor `out` if both write it"));
        }
        // A slot that is already an element reads as that element; one named
        // with an index here reads as the list, and is indexed.
        let held = match (&prop.value.kind, index) {
            (ast::ExprKind::Index(base, _), Some(i)) if is_slot(base) => match env.slot_element(&name, i) {
                Some(v) => v,
                None => env.slot(&name).and_then(|l| l.index(i)).expect("an element `place` found"),
            },
            _ => env.slot(&name).expect("a slot `place` found"),
        };

        // `value` on an activatable control is the payload an activation
        // writes, not what the control displays -- "activate" carries none. A
        // layout box with one is a button assembled by hand. `alt_value` is
        // the same for a right click.
        let payload_of = |name: &str| -> Result<Option<Value>, Diag> {
            match e.props.iter().find(|p| p.name == name) {
                Some(p) if matches!(e.name.as_str(), "row" | "column" | "stack") => {
                    Ok(Some(eval(&p.value, env)?))
                }
                _ => Ok(None),
            }
        };
        let payload = payload_of("value")?;
        let alt_payload = payload_of("alt_value")?;
        let toggles = kind == Some(build::Kind::Toggled);
        if toggles && !matches!(held, Value::Bool(_)) {
            return Err(Diag::new(prop.value.span, toggled_holds(&held.described())).about(held.described()));
        }
        let active = match toggles {
            true => matches!(held, Value::Bool(true)),
            false => payload.as_ref().map(|p| held.equals(p)).unwrap_or(false),
        };
        let position = match held {
            Value::Num(v, Unit::None) => Some(v),
            Value::Int(n) => Some(n as f32),
            _ => None,
        };
        // A control that writes no payload of its own is adjusted, and what
        // adjusting it writes is a bare number from 0 to 1, which a slot
        // typed `int` cannot hold; one typed `number` may hold a whole number
        // now and a fraction later. A slot of whole numbers is said as one
        // here, as `check::bound` says it.
        let ty = match (env.slot_ty(&name), index) {
            (Some(crate::check::Ty::List(each)), Some(_)) => Some(&**each),
            (t, None) => t,
            _ => None,
        };
        let whole = matches!(ty, Some(crate::check::Ty::Int));
        if kind == Some(build::Kind::Dragged) && (position.is_none() || whole) {
            let what = match whole {
                true => "a whole number".to_string(),
                false => held.described(),
            };
            return Err(Diag::new(prop.value.span, adjusted_holds(&what)).about(what).help(ADJUSTED_HELP));
        }
        Ok(Bound {
            slot: Some(slot),
            index,
            value: position,
            payload,
            alt_payload,
            says: None,
            toggles,
            active,
            pressed: false,
            disabled: false,
            text: match &held {
                Value::Str(s) => Some(s.clone()),
                _ => None,
            },
        })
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
            // A name the language does not have is still evaluated, since
            // one that will not evaluate takes the element with it as any
            // other does; that it names nothing is the check pass's to say.
            let value = eval(&p.value, env)?;
            if let Some(prop) = Prop::from_name(&p.name) {
                entries.push(Entry { prop, value, span: p.value.span });
            }
        }
        Ok(Props::new(element, span, entries, self.prog.materials.clone())
            .scoped(env.instance.prefix.clone(), env.instance.this)
            .themed(env.theme().clone()))
    }
}

/// What a control with no payload of its own says of a slot that holds
/// something other than a bare number, in `check::bound`'s words too.
pub(crate) fn adjusted_holds(held: &str) -> String {
    format!("`bind` makes this a control adjusted from 0 to 1, so its slot holds a bare number, and this holds {held}")
}

pub(crate) const ADJUSTED_HELP: &str =
    "a control that writes a value of its own is pressed: `role = button` and a `value`, or `role = checkbox` to flip a true-or-false slot";

/// A checkbox bound to a slot that does not hold true or false. `check.rs`
/// says the same sentence, so the two count as one complaint.
pub(crate) fn toggled_holds(held: &str) -> String {
    format!("a `checkbox` flips a true-or-false slot, and this holds {held}")
}

/// A `theme` block entry for a name the theme does not have.
///
/// `check.rs` says the same sentence, so the two count as one complaint.
pub(crate) fn unknown_theme_entry(p: &ast::Prop, names: &[String]) -> Diag {
    Diag::new(p.name_span, format!("the theme has no `{}`", p.name))
        .about("not a theme entry")
        .did_you_mean(&p.name, names.iter().map(String::as_str))
        .note(format!("a theme block replaces the prelude's entries; available: {}", names.join(" ")))
}

/// A rig field's value, read.
#[derive(Clone, Copy)]
enum RigValue {
    Num(f32),
    Colour(Color),
}

/// Write one field of the rig, by the name a `lighting` block gives it.
fn set_rig_field(rig: &mut Lighting, prop: Prop, v: RigValue) {
    let x = match (prop, v) {
        (Prop::KeyColor, RigValue::Colour(c)) => {
            rig.key_color = c;
            return;
        }
        (_, RigValue::Num(x)) => x,
        (prop, RigValue::Colour(_)) => unreachable!("`{prop}` was read as a colour"),
    };
    match prop {
        Prop::KeyAzimuth => rig.key_azimuth_deg = x,
        Prop::KeyElevation => rig.key_elevation_deg = x,
        Prop::KeyIntensity => rig.key_intensity = x,
        Prop::KeySoftness => rig.key_softness_deg = x,
        Prop::ShadowStrength => rig.shadow_strength = x,
        Prop::Ambient => rig.ambient = x,
        Prop::Exposure => rig.exposure = x,
        Prop::Specular => rig.specular = x,
        Prop::Relief => rig.relief = x,
        Prop::AoStrength => rig.ao_strength = x,
        Prop::AoRadius => rig.ao_radius = x,
        Prop::BloomStrength => rig.bloom_strength = x,
        Prop::BloomThreshold => rig.bloom_threshold = x,
        Prop::BloomRadius => rig.bloom_radius = x,
        Prop::StudioSweep => rig.studio_sweep = x,
        Prop::StudioFloor => rig.studio_floor = x,
        Prop::StudioCard => rig.studio_card = x,
        Prop::StudioHorizon => rig.studio_horizon_deg = x,
        other => unreachable!("`{other}` is in `schema::LIGHTING` and read nowhere"),
    }
}

/// Read the prelude and add it to `modules`, returning its index.
///
/// It may hold the four blocks that are values every document starts from,
/// and nothing that is a document of its own.
fn load_prelude(files: &dyn Fs, modules: &mut Vec<Module>) -> Result<usize, String> {
    let path = files::prelude_path();
    let src = files.read_to_string(&path).map_err(|e| format!("{}: cannot read the prelude: {e}", path.display()))?;
    let at = load_module(files, modules, &mut Vec::new(), path.display().to_string(), src)?;
    let m = &modules[at];
    let ast = &m.ast;
    let mut extra = Vec::new();
    if !ast.uses.is_empty() {
        extra.push("`use`");
    }
    if !ast.locals.is_empty() {
        extra.push("`component` or `defs`");
    }
    if !ast.model.is_empty() {
        extra.push("`model`");
    }
    if !ast.props.is_empty() {
        extra.push("`props`");
    }
    if !ast.lets.is_empty() {
        extra.push("`let`");
    }
    if ast.scene.is_some() {
        extra.push("`scene`");
    }
    if !extra.is_empty() {
        return Err(format!(
            "{}: the prelude holds `materials`, `theme`, `palette` and `lighting` and nothing else, and this one has {}",
            m.path,
            extra.join(", ")
        ));
    }
    Ok(at)
}

/// Whether `e` is written as a whole model slot: `model.x` or `model[name]`.
/// A value as a browser shows it beside what was written, or nothing where
/// it would say no more than that: a finish, a material, a record.
fn shown(v: &Value) -> String {
    match v {
        Value::Str(s) => format!("{:?}", s.as_str()),
        Value::Num(x, u) => format!("{}{}", crate::value::format_num(*x), u.as_str()),
        Value::Finish(..) | Value::Material(_) | Value::Record(_) | Value::Nil => String::new(),
        other => other.display(),
    }
}

/// `value`, unless it is what is `written`, in which case nothing.
fn same_or(written: &str, value: String) -> String {
    if value == written { String::new() } else { value }
}

fn is_slot(e: &ast::Expr) -> bool {
    matches!(
        &e.kind,
        ast::ExprKind::Field(base, _) | ast::ExprKind::Index(base, _)
            if matches!(&base.kind, ast::ExprKind::Name(r) if r == "model")
    )
}

/// An instance's `id` as the piece of path it adds: `board`, or `cells[3]`.
fn id_segment(v: &Value, span: Span) -> Result<String, Diag> {
    match v {
        Value::Name(n) if &**n == "self" => Err(Diag::new(span, "an instance's `id` is a name of its own")
            .note("`self` is for a control inside a component, which then has the instance's id")),
        other => crate::props::id_text(other, "an `id`").map_err(|m| Diag::new(span, m)),
    }
}

/// What an instance of the component `ast` may be passed, besides `id`.
fn interface_names(ast: &ast::Document) -> Vec<String> {
    ast.props.iter().map(|(n, ..)| n).chain(ast.model.iter().map(|(n, ..)| n)).cloned().collect()
}

/// An argument `p` that the instance `e` of the component `comp` does not take.
///
/// A box property that is not placement is how the component lays out or
/// draws its own root, which is the component's to say; anything else is a
/// name nobody declared. `check.rs` says the same, so the two count as one.
pub(crate) fn not_an_argument(e: &ast::Element, comp: &ast::Document, p: &ast::Prop) -> Diag {
    let names = interface_names(comp);
    let common = schema::Prop::from_name(&p.name).is_some_and(|n| schema::COMMON.iter().any(|s| s.name == n));
    let d = Diag::new(p.name_span, format!("`{}` has no `{}`", e.name, p.name));
    if common {
        return d.about("the component's own").note(format!(
            "`{}` is how `{}` lays out or draws its own box; a caller places it, with `w`, `grow`, `margin`, `at` and the like, and \
             if callers should vary this, the component declares a prop for it",
            p.name, e.name
        ));
    }
    d.about("not a prop or a model slot")
        .did_you_mean(&p.name, names.iter().map(String::as_str).chain(["seed", "enabled"]))
        .note(format!("available: id seed enabled {} and placement", names.join(" ")))
}

/// Parse `src` and every component it uses, depth first, each file once.
///
/// `stack` is the chain of files being loaded, which is what a cycle is
/// detected against. Returns the module's index.
fn load_module(
    files: &dyn Fs,
    modules: &mut Vec<Module>,
    stack: &mut Vec<PathBuf>,
    path: String,
    src: String,
) -> Result<usize, String> {
    let ast = crate::parse::parse(&src).map_err(|d| d.render(&path, &src))?;
    // A document parsed from a string may name a file that is not there, and
    // is its own module whatever it is called.
    let key = files.canonicalize(Path::new(&path)).unwrap_or_else(|_| PathBuf::from(&path));
    // A file another uses with no scene is definitions; the document opened
    // and the prelude are neither, whatever they hold.
    let defs = !stack.is_empty() && ast.scene.is_none();
    stack.push(key.clone());
    let here = add_module(files, modules, stack, Written { path, src, key, outer: None, defs }, ast, &[])?;
    stack.pop();
    Ok(here)
}

/// Where a module is written: its file, and for one written inside another
/// document, that document's module; and whether it is definitions.
struct Written {
    path: String,
    src: String,
    key: PathBuf,
    outer: Option<usize>,
    defs: bool,
}

/// Add the module `ast`, then what it uses and the components and
/// definitions written in it.
///
/// `seen` is what the document it is written in can use, when it is written
/// in one: its `use`s, the components and definitions written above it, and
/// what that document could use in turn. Those names are all one written in
/// a file shares with it, so `use` lines are all that moving it out adds.
fn add_module(
    files: &dyn Fs,
    modules: &mut Vec<Module>,
    stack: &mut Vec<PathBuf>,
    at: Written,
    ast: ast::Document,
    seen: &[(String, usize)],
) -> Result<usize, String> {
    let Written { path, src, key, outer, defs } = at;
    let here = modules.len();
    let uses_ast = ast.uses.clone();
    let locals = ast.locals.clone();
    let views = Scheme::ALL.map(|s| ast.shared.resolved(&ast.schemes[s.index()]));
    modules.push(Module {
        path: path.clone(),
        breaks: src.match_indices('\n').map(|(i, _)| i + 1).collect(),
        src: src.clone(),
        ast,
        key: key.clone(),
        outer,
        defs,
        uses: Vec::new(),
        defaults: Vec::new(),
        prop_types: Vec::new(),
        materials: Vec::new(),
        views,
    });

    let fail = |d: Diag| d.render(&path, &src);
    if defs && let Some((what, span)) = not_definitions(&modules[here].ast) {
        return Err(fail(Diag::new(span, format!("definitions hold no {what}"))
            .note("they are `let`, `palette`, `materials`, `use` and `defs`, read by name and drawing nothing")
            .note("a file with a `scene` is a component")));
    }
    // A prop with a placement name would be read two ways at every instance:
    // as the argument the component asked for, and as where its caller put
    // it. Placement is the caller's, and needs no declaring.
    if let Some((name, _, span, _)) = modules[here].ast.props.iter().find(|(n, ..)| schema::places(n)) {
        return Err(fail(Diag::new(*span, format!("`{name}` is placement, which a caller gives any instance"))
            .note("the component's root says its own size and the caller's replaces it; read nothing back, and declare no prop for it")));
    }
    if let Some(d) = modules[here].ast.scene.as_ref().and_then(|sc| selves(&sc.body).err()) {
        return Err(fail(d));
    }
    let mut visible: Vec<(String, usize)> = seen.to_vec();
    let fresh = |visible: &[(String, usize)], name: &str, span: Span| -> Result<(), String> {
        if build::lookup(name).is_some() {
            return Err(fail(
                Diag::new(span, format!("`{name}` is already an element"))
                    .note("a component takes a name of its own, so replacing a built-in is a change someone made"),
            ));
        }
        if visible.iter().any(|(a, _)| a == name) {
            return Err(fail(Diag::new(span, format!("`{name}` is used twice"))));
        }
        Ok(())
    };
    let dir = Path::new(&path).parent().map(Path::to_path_buf).unwrap_or_default();
    for u in uses_ast {
        fresh(&visible, &u.alias, u.span)?;
        let file = match &u.target {
            ast::UseTarget::File(p) => dir.join(p),
            ast::UseTarget::Library { library, library_span, module, module_span } => {
                library_file(files, library, *library_span, module, *module_span).map_err(fail)?
            }
        };
        let key = files
            .canonicalize(&file)
            .map_err(|e| fail(Diag::new(u.span, format!("cannot read `{}`: {e}", file.display()))))?;
        if let Some(at) = stack.iter().position(|k| *k == key) {
            let chain: Vec<String> = stack[at..].iter().chain([&key]).map(|k| k.display().to_string()).collect();
            return Err(fail(
                Diag::new(u.span, "a file cannot use itself").note(format!("the cycle is {}", chain.join(" -> "))),
            ));
        }
        let j = match modules.iter().position(|m| m.key == key) {
            Some(j) => j,
            None => {
                let text = files
                    .read_to_string(&file)
                    .map_err(|e| fail(Diag::new(u.span, format!("cannot read `{}`: {e}", file.display()))))?;
                load_module(files, modules, stack, file.display().to_string(), text)?
            }
        };
        visible.push((u.alias, j));
    }
    // Each sees the ones above it and not itself or those below, so two can
    // never use each other, as a `let` cannot read a later one.
    for c in locals {
        fresh(&visible, &c.name, c.span)?;
        let defs = c.kind == ast::LocalKind::Defs;
        if !defs && c.doc.scene.is_none() {
            return Err(fail(Diag::new(c.span, format!("`{}` has no `scene`, which is what a component draws", c.name))
                .note("values read by name and drawing nothing are `defs`")));
        }
        let key = PathBuf::from(format!("{}#{}", key.display(), c.name));
        let written = Written { path: path.clone(), src: src.clone(), key, outer: Some(here), defs };
        let j = add_module(files, modules, stack, written, c.doc, &visible)?;
        visible.push((c.name, j));
    }
    modules[here].uses = visible;
    Ok(here)
}

/// The definitions module `m` can read, by the name it reads each through,
/// with the type of what each defines, worked out once each.
fn defs_types(
    modules: &[Module],
    m: usize,
    shared: &[crate::check::Shared<'_>],
    exported: &mut Vec<Option<crate::check::Ty>>,
) -> Vec<(String, crate::check::Ty)> {
    let mut out = Vec::new();
    for (alias, j) in &modules[m].uses {
        if !modules[*j].defs {
            continue;
        }
        if exported[*j].is_none() {
            let inner = defs_types(modules, *j, shared, exported);
            let inner: Vec<(&str, crate::check::Ty)> = inner.iter().map(|(a, t)| (a.as_str(), t.clone())).collect();
            exported[*j] = Some(crate::check::exports(&modules[*j].ast, &inner, &shared[*j]));
        }
        out.push((alias.clone(), exported[*j].clone().expect("worked out above")));
    }
    out
}

/// The first thing `ast` holds that definitions do not, and where.
fn not_definitions(ast: &ast::Document) -> Option<(&'static str, Span)> {
    let schemed = std::iter::once(&ast.shared).chain(&ast.schemes);
    if let Some(s) = &ast.scene {
        return Some(("`scene`", s.span));
    }
    if let Some((_, _, span, ..)) = ast.model.first() {
        return Some(("`model`", *span));
    }
    if let Some((_, _, span, _)) = ast.props.first() {
        return Some(("`props`", *span));
    }
    if let Some(c) = ast.locals.iter().find(|c| c.kind == ast::LocalKind::Component) {
        return Some(("`component`", c.span));
    }
    for b in schemed {
        if let Some(p) = b.lighting.first() {
            return Some(("`lighting`", p.name_span));
        }
        if let Some(p) = b.theme.first() {
            return Some(("`theme`", p.name_span));
        }
    }
    None
}

/// Where the controls `items` build that take the instance's own id, `id =
/// self`, are written, as many as can be built at once: an `if`'s arms are
/// one or the other. It is one id, so two, or one in a `for`, is refused.
fn selves(items: &[ast::Item]) -> Result<Vec<Span>, Diag> {
    let mut found = Vec::new();
    for item in items {
        match item {
            ast::Item::Element(e) => {
                found.extend(e.props.iter().filter(|p| p.name == "id" && is_self(&p.value)).map(|p| p.value.span));
                found.extend(selves(&e.body)?);
            }
            ast::Item::If { then, otherwise, .. } => {
                let (a, b) = (selves(then)?, selves(otherwise)?);
                found.extend(if a.len() >= b.len() { a } else { b });
            }
            ast::Item::For { body, .. } => {
                if let Some(span) = selves(body)?.first() {
                    return Err(Diag::new(*span, "`id = self` inside a `for`")
                        .note("`self` is the instance's id, which only one control can have"));
                }
            }
            ast::Item::Let(..) | ast::Item::Children(_) => {}
        }
        if let Some(span) = found.get(1) {
            return Err(Diag::new(*span, "a second control with `id = self`")
                .note("`self` is the instance's id, which only one control can have; name the others"));
        }
    }
    Ok(found)
}

/// Whether `e` is the bare name `self`.
fn is_self(e: &ast::Expr) -> bool {
    matches!(&e.kind, ast::ExprKind::Name(n) if n == "self")
}

/// Rust behind the instances of one component, or behind the document
/// itself.
///
/// One is made for each instance with an `id`, when it is first drawn, and
/// lives as long as the document is hosted: an instance behind an `if` that
/// goes and comes back finds the controller it had, as it finds its slots.
/// One behind the document ([`Hosted::control_root`]) is made and started
/// when it is put there, and its scope is the document's own model: what
/// belongs to the whole app rather than to one component, as which screen is
/// shown.
///
/// It hears of its instance three ways: `start`, `apply` for an intent on a
/// control inside it, and `changed` for a slot it reads that something else
/// wrote. It sees the clock before each frame, by `frame`, where its
/// instance was laid out after, by `laid_out`, and what its host tells it,
/// by [`Hosted::tell`]. Instances talk to each other through the slots they
/// are passed: a header's NEW button writes `model.fresh`, which the board
/// was passed, and the board's controller is told.
pub trait Controller: Any {
    /// Write what the instance shows.
    ///
    /// Called before the instance's first frame is drawn, and again after a
    /// reload, which starts the model over.
    fn start(&mut self, scope: &mut Scope<'_>);

    /// An intent on a control inside the instance, after the document has
    /// applied the control's binding.
    ///
    /// A control inside a nested instance with no controller of its own comes
    /// here too, so a board hears the buttons it is built with. Which control
    /// it was is [`Scope::says`], for a button that says an event, and
    /// [`Scope::bound`], for one that writes a slot.
    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        let _ = (scope, action);
    }

    /// A model slot the instance reads holds something new, and this
    /// controller did not put it there.
    ///
    /// `slot` is the component's name for it. Only a change is heard: a
    /// button that means "do this" is heard at every press in
    /// [`apply`](Self::apply), by what it says. An `out` slot is never
    /// heard, since the controller is what writes it.
    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        let _ = (scope, slot);
    }

    /// The system asked to go back, as Android's back button and gesture
    /// do: go back somewhere, and say whether it did.
    ///
    /// Asked of the controllers of the instances drawn, innermost first,
    /// and of the document's own last, until one goes somewhere; where none
    /// does, the host does what the system would, which on Android is to put
    /// the app in the background. The default goes nowhere.
    fn back(&mut self, scope: &mut Scope<'_>) -> bool {
        let _ = scope;
        false
    }

    /// The frame just built, laid out: where the instance's controls landed,
    /// for what only the layout knows, as how many lines of a list fit.
    ///
    /// Called on the controllers of the instances drawn, after every frame
    /// that builds. Where what they write changes a slot, the frame is built
    /// once more with it, and that one is what is seen, so nothing is shown
    /// laid out for a size it no longer has. It is built once more and no
    /// more: what that frame changes waits for the next.
    ///
    /// Find a control by its id, `scope.id("list")`, among
    /// `scene.display.semantics`; its rect is in the document's units.
    fn laid_out(&mut self, scope: &mut Scope<'_>, scene: &fairlightui_core::scene::Scene) {
        let _ = (scope, scene);
    }

    /// A frame at time `t` is about to be built: write what moves with the
    /// clock, as a meter's level or a waveform.
    ///
    /// Called on the controllers of the instances drawn, and the document's
    /// own, before every frame, and what they write is in it, and heard by
    /// whoever reads it first. A host builds a frame only when something
    /// it is built from may have changed, so one whose writes here move
    /// with the clock says so, by [`ticking`](Self::ticking), to be given a
    /// frame at every refresh.
    fn frame(&mut self, scope: &mut Scope<'_>, t: f64) {
        let _ = (scope, t);
    }

    /// A message from another thread, by way of the host: say whether it
    /// was this controller's to hear.
    ///
    /// A document is not `Send`, and lives on its host's build thread, so
    /// another thread -- a plugin's host thread with a parameter the host
    /// automated, a file watcher, a network client -- writes its model by
    /// sending a message on the host's `Link`, which wakes the host and
    /// builds a frame after it. Every controller that is running is offered
    /// each message, whether its instance is drawn or not, and takes the
    /// ones of a type it knows, by
    /// `downcast_ref`. The default hears
    /// none.
    fn message(&mut self, scope: &mut Scope<'_>, message: &dyn Any) -> bool {
        let _ = (scope, message);
        false
    }

    /// Whether what [`frame`](Self::frame) writes moves with the clock, so
    /// a frame later could show something new with nothing else changed:
    /// what a document that reads `t` is to its host. Asked of the
    /// controllers of the instances drawn after each frame; the default is
    /// that it does not.
    fn ticking(&self) -> bool {
        false
    }
}

/// One instance's part of the model, by the names its component uses.
///
/// A slot is wherever this instance keeps it: the caller's, for a slot the
/// caller passed a place for, and under the instance's path otherwise. Every
/// name is one the component declares, so the file says everything its
/// controller reads and writes, and draws without it.
pub struct Scope<'m> {
    model: &'m mut Model,
    /// The instance's path, ending in `/`.
    prefix: &'m str,
    slots: &'m [Slot],
    /// Where everything written through this scope is stored, so that the
    /// writer is not told of its own change.
    wrote: &'m mut Vec<String>,
    /// What the controller has to say, for the host to take with the
    /// document's own notices.
    said: &'m mut Vec<Notice>,
    /// What the last frame's controls are bound to.
    bindings: &'m [(Id, Binding)],
}

/// An event a control said, as its file declares it: `undo()`, or
/// `level(2)`. See [`Scope::says`].
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: Arc<str>,
    /// What it carries, of the types its declaration says.
    pub args: Arc<[Value]>,
}

impl Event {
    fn of(said: Value) -> Event {
        match said {
            Value::Call(name, args) => Event { name, args },
            other => unreachable!("a control says an event, which `bind_of` holds it to, and this is {other:?}"),
        }
    }

    /// Its argument `i`, a whole number, as its declaration says it is.
    pub fn int(&self, i: usize) -> i64 {
        match self.args.get(i) {
            Some(Value::Int(n)) => *n,
            other => panic!("`{}` carries a whole number at {i}, not {other:?}", self.name),
        }
    }
}

/// What the control an intent came from is bound to, in its instance's
/// terms: see [`Scope::bound`].
#[derive(Clone, Debug, PartialEq)]
pub struct BoundTo {
    /// The slot, by the component's name for it.
    pub slot: String,
    /// The element of the slot's list the control is bound to, as
    /// `slot = model.vals[i]` binds it.
    pub index: Option<usize>,
    /// What an `Activate` writes; `None` for a continuous control, whose
    /// `SetValue` carries its own.
    pub payload: Option<Value>,
}

impl<'m> Scope<'m> {
    /// The instance's path: `board`, or `row[1]/right`.
    pub fn path(&self) -> &str {
        self.prefix.trim_end_matches('/')
    }

    /// What a slot holds.
    ///
    /// Panics on a name the component does not declare.
    pub fn get(&self, name: &str) -> &Value {
        self.declared(name).read(self.model)
    }

    /// Write a slot.
    ///
    /// A name the component does not declare, or an `in` slot, which is its
    /// caller's to write, panics when loaded strictly, and is said and
    /// dropped when loaded to be edited, where an edit may have renamed it or
    /// made it an input.
    pub fn set(&mut self, name: &str, v: Value) {
        let Some(s) = self.slots.iter().find(|s| s.name == name) else {
            let names: Vec<&str> = self.slots.iter().map(|s| s.name.as_str()).collect();
            return self.model.mistake(
                format!("`{}` has no model slot `{name}`; it has {}", self.path(), names.join(", ")),
                crate::env::DROPPED,
            );
        };
        if s.flow == ast::Flow::In {
            return self.model.mistake(
                format!("`{name}` is an input of `{}`, so its controller may not write it", self.path()),
                "dropping the write, since an input is its caller's to write",
            );
        }
        if let Some(t) = &s.ty
            && !crate::check::conforms(&v, t)
        {
            self.model.mistake(
                format!(
                    "`{}`'s `{name}` holds `{}`, and its controller wrote `{}`",
                    self.path(),
                    t.written(),
                    crate::check::Ty::of(&v).widened().written()
                ),
                crate::env::STORED,
            );
            s.store(self.model, v);
        } else {
            s.write(self.model, v);
        }
        self.wrote.push(s.key());
    }

    fn declared(&self, name: &str) -> &'m Slot {
        let slots: &'m [Slot] = self.slots;
        slots.iter().find(|s| s.name == name).unwrap_or_else(|| {
            let names: Vec<&str> = slots.iter().map(|s| s.name.as_str()).collect();
            panic!("`{}` has no model slot `{name}`; it has {}", self.path(), names.join(", "))
        })
    }

    /// The id a control inside the instance has, by the name it is written
    /// with: `scope.id("hit")`, or `scope.id("cells").indexed(i)`.
    pub fn id(&self, name: &str) -> Id {
        Id::new(&format!("{}{name}", self.prefix))
    }

    /// Say something to the host, which takes it with the document's
    /// notices: a save that failed, say.
    pub fn say(&mut self, notice: Notice) {
        self.said.push(notice);
    }

    /// The event the control `action` came from says, for a press of one
    /// with `says`: `lib_button { id = undo; says = undo() }`, where the file
    /// declares `events { undo() }`.
    ///
    /// How a controller hears a button that means "do this" rather than
    /// "hold this": the press writes nothing, so there is no slot to name it
    /// by, and it is heard at every press. The event goes to the controller
    /// of the innermost controlled instance the control is in, as every
    /// intent does, so one written inside a `lib_button` comes to whoever
    /// placed the button, whose file declares it. `None` for any other intent, and for a control that writes a
    /// slot, which [`bound`](Self::bound) is for.
    pub fn says(&self, action: &Action) -> Option<Event> {
        let Action::Activate { id } = action else { return None };
        self.bindings.iter().find(|(k, _)| k == id)?.1.says.clone().map(Event::of)
    }

    /// What the control `action` came from is bound to, by this instance's
    /// names: which slot, which element of it, and what a press writes.
    ///
    /// How a controller tells its controls apart in
    /// [`Controller::apply`], every press of each, whether or not it changes
    /// what the slot holds: a button pressed twice is heard twice, and a
    /// slider in a list says which it is. `None` for a control bound to no
    /// slot of this instance's, as one bound to a nested instance's own.
    pub fn bound(&self, action: &Action) -> Option<BoundTo> {
        let id = action_id(action);
        let b = &self.bindings.iter().find(|(k, _)| *k == id)?.1;
        let stored = b.slot.as_ref()?;
        let s = self.slots.iter().find(|s| s.stored == *stored && (s.index.is_none() || s.index == b.index))?;
        let index = if s.index.is_some() { None } else { b.index };
        Some(BoundTo { slot: s.name.clone(), index, payload: b.payload.clone() })
    }
}

type Factory = Box<dyn FnMut(&str) -> Box<dyn Controller>>;

/// A controller, and the instance it is behind as it was last drawn.
struct Controlled {
    /// Ending in `/`.
    path: String,
    /// The component file it is for, which is which factory makes another.
    key: PathBuf,
    /// Whether it panicked in a document loaded to be edited, which stops it
    /// until the next reload makes it again.
    stopped: bool,
    /// Kept while the instance is not drawn, so a board behind an `if` still
    /// hears that the size it was passed has changed.
    slots: Vec<Slot>,
    /// Whether the last frame drew its instance, which only one drawn is
    /// asked to go back. The document's own always is.
    drawn: bool,
    controller: Box<dyn Controller>,
}

/// How many times the controllers may answer each other's changes before
/// they are taken to be answering forever.
///
/// Nothing a document does needs more than a few: a button writes, the board
/// hears it and writes what it shows, and whoever reads that hears it.
const ROUNDS: usize = 32;

pub use fairlightui_core::ui::Notice;

/// A document, its controllers, and the edit-look loop around it: reloading
/// when a file it was read from is saved, and keeping the last good scene
/// when a frame fails.
///
/// What it has to say is held as [`Notice`]s for the host to take, rather than
/// printed, because printing is the host's business and a test can then read
/// it. `fairlightui_host::document::DocumentApp` is the `App` around one; a
/// host that writes into the model holds one itself.
pub struct Hosted {
    pub doc: Document,
    last: RefCell<Option<fairlightui_core::scene::Scene>>,
    error: RefCell<Option<String>>,
    /// What makes a controller, by the component file it is for.
    factories: Vec<(PathBuf, Factory)>,
    /// What makes the controller behind the document itself, if one is.
    root: Option<Factory>,
    /// The controllers made so far, in the order they were.
    controllers: Vec<Controlled>,
    /// When each file the document was read from was last saved, as of the
    /// last look.
    stamp: Vec<Option<std::time::SystemTime>>,
    /// How many times the document has been replaced by a reload.
    generation: u64,
    /// The last frame error said, so a broken frame is said once rather than
    /// sixty times a second.
    reported: Option<String>,
    /// What to say, raised where it is decided and drained by `take_notices`.
    notices: Vec<Notice>,
    /// Whether a reload has yet to start the controllers again, which the
    /// next frame does once it knows where the new document keeps their
    /// slots.
    restart: bool,
    /// Whether each frame says where its finishes were written, this
    /// document and every one a reload replaces it with.
    sources: bool,
    /// How many revisions [`Hosted::revise`] has been asked for.
    edits: u64,
    /// How many had been when the document was last read from the drafts,
    /// which is fewer when a draft since will not be read; see
    /// [`Sources::edits`].
    read: u64,
    /// What the document is read through: the files it was opened from,
    /// with the edits made since the last commit drafted over them.
    drafts: Arc<DraftFs>,
    history: History,
    /// Whether the document is read from the files beneath the drafts, to
    /// compare them; see [`Revision::Compare`].
    comparing: bool,
    /// How long after its text was last typed into the frames say where
    /// everything was written again: see [`Hosted::set_typing_pause`].
    pause: Duration,
    /// When its text was last typed into, until the frames say again.
    typed: Option<Instant>,
}

impl Hosted {
    pub fn new(doc: Document) -> Self {
        Hosted {
            stamp: doc.stamp(),
            last: RefCell::new(None),
            error: RefCell::new(None),
            factories: Vec::new(),
            root: None,
            controllers: Vec::new(),
            generation: 0,
            restart: false,
            reported: None,
            notices: Vec::new(),
            sources: false,
            pause: Duration::ZERO,
            typed: None,
            edits: 0,
            read: 0,
            drafts: Arc::new(DraftFs::new(doc.source.clone())),
            history: History::default(),
            comparing: false,
            doc,
        }
    }

    /// Say on each scene where its finishes were written, from the next
    /// frame on, or stop; see [`Document::set_sources`].
    pub fn set_sources(&mut self, on: bool) {
        self.sources = on;
        self.doc.set_sources(on);
    }

    /// Whether each scene says where its finishes were written.
    pub fn sources(&self) -> bool {
        self.sources
    }

    /// Say only the text on the scenes built while the document's text is
    /// typed into, until `pause` has passed since the last keystroke: see
    /// [`Sources::explained`]. None by default, so every scene says
    /// everything.
    ///
    /// Typing is any revision but one that rewrites a literal as another,
    /// as a slider does, or that changes no text. Saying where everything
    /// was written is most of what a frame costs, and a keystroke reads the
    /// document again, so every scene after it is built whole; and nothing
    /// that reads where things are written can keep up with typing anyway.
    pub fn set_typing_pause(&mut self, pause: Duration) {
        self.pause = pause;
    }

    /// How long until a scene says everything again, while it says only
    /// the text: none once that is due, for a host to build one then even
    /// for a document that does not move.
    pub fn explained_in(&self) -> Option<Duration> {
        let typed = self.typed.filter(|_| self.sources)?;
        Some(self.pause.saturating_sub(typed.elapsed()))
    }

    /// Make `revision`, and read the document again from what it leaves,
    /// keeping the model as it was.
    ///
    /// Edits are drafted in memory, where every file the document is read
    /// from is read through, and written to their files only when
    /// committed; see [`Revision`].
    ///
    /// An edit is refused, with nothing drafted, when its file no longer
    /// holds what it replaces. Every revision is counted in the
    /// [`Sources::edits`] of every later scene whether it was made or
    /// refused, so an editor waiting for the scene after its last is not
    /// left waiting for one that failed. But a draft the document cannot be
    /// read from leaves the last document that could be drawing, whose
    /// scenes count only the revisions it had seen: an editor keeps what it
    /// holds of the drafts, moved by its own edits, rather than reading
    /// older drafts' places from them.
    pub fn revise(&mut self, revision: Revision) -> Result<(), String> {
        let mut said = self.revise_all([revision]);
        match said.pop() {
            None => Ok(()),
            Some(e) => Err(e),
        }
    }

    /// Make each of `revisions` in order, as [`revise`](Self::revise)
    /// does, and read the document again once, after the last.
    ///
    /// For a host with several waiting, as a dragged slider leaves them: the
    /// drafts are in memory and cheap to rewrite, and reading the document
    /// is the cost. Says why each refused was, and why the document would
    /// not be read again, if it would not.
    pub fn revise_all(&mut self, revisions: impl IntoIterator<Item = Revision>) -> Vec<String> {
        let mut said = Vec::new();
        let mut reopen = false;
        let current = self.read == self.edits;
        // Whether the drafts are read again for nothing but edits made, of
        // the drafts the document was read from.
        let mut edited = !self.comparing;
        for revision in revisions {
            edited &= matches!(revision, Revision::Edit(_) | Revision::Close | Revision::Commit);
            let typing = match &revision {
                Revision::Edit(e) => !(crate::literal::is_literal(&e.was) && crate::literal::is_literal(&e.now)),
                Revision::Undo | Revision::Redo | Revision::Revert | Revision::Abandon => true,
                Revision::Close | Revision::Commit | Revision::Compare(_) => false,
            };
            if typing && !self.pause.is_zero() {
                self.typed = Some(Instant::now());
            }
            // Any revision but a comparison is of the drafts, which are
            // shown again before it is made.
            if self.comparing && !matches!(revision, Revision::Compare(_)) {
                self.comparing = false;
                reopen = true;
            }
            match self.draft(revision) {
                Ok(changed) => reopen |= changed,
                Err(e) => {
                    edited = false;
                    said.push(e);
                }
            }
        }
        match reopen {
            true => {
                let origin = self.doc.origin;
                match self.reopen() {
                    Ok(()) if edited => self.doc.origin = origin,
                    Ok(()) => {}
                    Err(e) => said.push(e),
                }
            }
            // Nothing drafted changed, so a document read from the drafts
            // still is.
            false if current => self.read = self.edits,
            false => {}
        }
        said
    }

    /// Make `revision` in the drafts and the history, and say whether the
    /// document has to be read again for it.
    fn draft(&mut self, revision: Revision) -> Result<bool, String> {
        if let Revision::Compare(on) = revision {
            let changed = self.comparing != on;
            self.comparing = on;
            return Ok(changed);
        }
        self.edits += 1;
        match revision {
            Revision::Edit(edit) => {
                self.make(std::slice::from_ref(&edit))?;
                self.history.edit(edit);
                Ok(true)
            }
            Revision::Close => {
                self.history.close();
                Ok(false)
            }
            Revision::Abandon => {
                let edits = self.history.abandon();
                Ok(self.remake(&edits))
            }
            Revision::Undo => {
                let edits = self.history.undo();
                Ok(self.remake(&edits))
            }
            Revision::Redo => {
                let edits = self.history.redo();
                Ok(self.remake(&edits))
            }
            Revision::Revert => match self.history.revert() {
                Revert::Make(edits) => Ok(self.remake(&edits)),
                Revert::Discard => {
                    self.drafts.discard();
                    self.history.clear();
                    Ok(true)
                }
            },
            Revision::Commit => {
                self.drafts.commit().map_err(|e| e.to_string())?;
                self.history.committed();
                // The files are as drafted, so what was read need not be
                // read again for having been saved.
                self.stamp = self.doc.stamp();
                Ok(false)
            }
            Revision::Compare(_) => unreachable!("made above"),
        }
    }

    /// What the document is read through: the drafts, or while comparing,
    /// the files beneath them.
    fn files(&self) -> DynFs {
        match self.comparing {
            true => self.drafts.under(),
            false => self.drafts.clone(),
        }
    }

    /// How many steps the drafts are from what was last committed.
    pub fn uncommitted(&self) -> usize {
        self.history.state().uncommitted
    }

    /// Make `edits` in the drafts, in order.
    fn make(&mut self, edits: &[SourceEdit]) -> Result<(), String> {
        for edit in edits {
            let file = Path::new(&*edit.file);
            let src = self.drafts.read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
            let Some(now) = edit.apply(&src) else {
                return Err(format!("{}: `{}` is no longer at {}..{}; not rewritten", file.display(), edit.was, edit.start, edit.end));
            };
            self.drafts.write(file, now.as_bytes()).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        Ok(())
    }

    /// Make `edits` the history asked for, which were made on these drafts
    /// and so cannot be refused, and say whether there were any.
    fn remake(&mut self, edits: &[SourceEdit]) -> bool {
        self.make(edits).unwrap_or_else(|e| panic!("the history's edits are of its own drafts: {e}"));
        !edits.is_empty()
    }

    /// Read the document again through the drafts, keeping the model.
    ///
    /// A draft is not a save, so when the new document is read from the
    /// same files as the old, the stamp of when they were saved is the old
    /// one: a save elsewhere since is still found by the next look, and
    /// nothing asks the files beneath.
    fn reopen(&mut self) -> Result<(), String> {
        let mut doc = Document::open_with(self.files(), Path::new(&self.path()), self.doc.mode)?;
        doc.model.carry(&self.doc.model);
        let stamp = match doc.files().eq(self.doc.files()) {
            true => self.stamp.clone(),
            false => doc.stamp(),
        };
        self.install(doc, stamp)
    }

    /// Put a controller behind every instance of the component in `file`.
    ///
    /// `make` is given each instance's path. The file is the component's,
    /// named however the host likes; it is matched to the documents' `use`s
    /// by its canonical path in the document's files.
    pub fn control(
        &mut self,
        file: impl AsRef<Path>,
        make: impl FnMut(&str) -> Box<dyn Controller> + 'static,
    ) {
        let file = file.as_ref();
        let key = self
            .doc
            .source
            .canonicalize(file)
            .unwrap_or_else(|e| panic!("a controlled component is a file: {}: {e}", file.display()));
        self.factories.push((key, Box::new(make)));
    }

    /// Put a controller behind the document itself, whose scope is the
    /// document's own model, made and started now, and started again after
    /// each reload, as an instance's is.
    ///
    /// Made now rather than with the first frame, since the document's own
    /// slots are known before anything is drawn, so a host can
    /// [`tell`](Self::tell) it something at once.
    ///
    /// It hears every intent on a control no instance's controller does,
    /// and is asked to go back after every instance's.
    pub fn control_root(&mut self, make: impl FnMut(&str) -> Box<dyn Controller> + 'static) {
        assert!(self.root.is_none(), "a document has one controller of its own");
        let mut make: Factory = Box::new(make);
        let controller = make("");
        self.root = Some(make);
        let key = self.doc.prog.modules[0].key.clone();
        let slots = self.doc.root_slots();
        let i = self.controllers.len();
        self.controllers.push(Controlled { path: String::new(), key, stopped: false, slots, drawn: true, controller });
        self.step(|h, wrote| h.start(&[i], wrote));
    }

    /// Tell the controller at `path`, `""` for the document's own, something
    /// from outside the document: what another part of the app saw, or a
    /// click it took. `f` runs as an intent's controller does, and what it
    /// writes is passed on to whoever reads it.
    ///
    /// `None` where the controller is stopped, as one that panicked in a
    /// document loaded to be edited is until the next reload. Panics when
    /// there is no controller there yet, or it is not a `T`: an instance's
    /// is made when the instance is first drawn.
    pub fn tell<T: Controller, R>(&mut self, path: &str, f: impl FnOnce(&mut T, &mut Scope<'_>) -> R) -> Option<R> {
        let i = self
            .controllers
            .iter()
            .position(|c| c.path.trim_end_matches('/') == path)
            .unwrap_or_else(|| panic!("no controller at `{path}` to tell"));
        let mut out = None;
        self.step(|h, wrote| {
            h.with(i, wrote, |c, scope| {
                let c = (c as &mut dyn Any).downcast_mut::<T>().unwrap_or_else(|| panic!("the controller at `{path}` is another type"));
                out = Some(f(c, scope));
            })
        });
        out
    }

    /// The system asked to go back: ask the controllers of the instances
    /// drawn, innermost first, and the document's own last, and say whether
    /// one went somewhere; see [`Controller::back`].
    pub fn back(&mut self) -> bool {
        let mut order: Vec<usize> = (0..self.controllers.len()).filter(|&i| self.controllers[i].drawn).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.controllers[i].path.matches('/').count()));
        let mut went = false;
        self.step(|h, wrote| {
            for i in order {
                h.with(i, wrote, |c, scope| went = c.back(scope));
                if went {
                    return;
                }
            }
        });
        went
    }

    /// The controller of the instance at `path`, if it has one of type `T`.
    ///
    /// For a host or a test to look at; what a controller says to another
    /// goes through the slots they share.
    pub fn controller<T: Controller>(&self, path: &str) -> Option<&T> {
        let c = self.controllers.iter().find(|c| c.path.trim_end_matches('/') == path)?;
        (c.controller.as_ref() as &dyn Any).downcast_ref()
    }

    /// Replace the document with a reloaded one, keeping the controllers,
    /// which write their instances' state into its fresh model before its
    /// first frame is drawn, and the scheme the host asked for.
    ///
    /// Refused, with the old document kept, when the new one was loaded
    /// strictly and will not draw in that scheme; leniently, it is taken,
    /// and its frames say what is wrong with it.
    ///
    /// A reload is a new [`generation`](Hosted::generation).
    pub fn reload(&mut self, doc: Document) -> Result<(), String> {
        let stamp = doc.stamp();
        self.install(doc, stamp)
    }

    /// Replace the document as [`reload`](Self::reload) does, with `stamp`
    /// as when the files it was read from were saved.
    fn install(&mut self, mut doc: Document, stamp: Vec<Option<std::time::SystemTime>>) -> Result<(), String> {
        doc.set_scheme(self.doc.scheme())?;
        doc.set_sources(self.sources);
        doc.set_window(self.doc.window());
        doc.set_inset(self.doc.inset());
        doc.set_text_scale(self.doc.text_scale());
        self.stamp = stamp;
        self.doc = doc;
        self.read = self.edits;
        *self.error.borrow_mut() = None;
        // A new document's frame errors start from nothing.
        self.reported = None;
        self.generation += 1;
        // A controller an edit stopped is made again, since the reload is
        // the fix being tried, and what it held when it panicked is not to be
        // trusted.
        for c in self.controllers.iter_mut().filter(|c| c.stopped) {
            let make = match c.path.is_empty() {
                true => self.root.as_mut().expect("the document's own was made by its factory"),
                false => &mut self.factories.iter_mut().find(|(k, _)| *k == c.key).expect("it was made by one").1,
            };
            c.controller = make(c.path.trim_end_matches('/'));
            c.stopped = false;
        }
        // Started by the next frame, not here: the controllers' slots are
        // still the old document's, and a slot an edit renamed is where the
        // new one does not keep it.
        self.restart = true;
        Ok(())
    }

    /// Whether a file the document was read from has been saved since it
    /// was read: for a host deciding whether a frame is worth building.
    pub fn changed(&self) -> bool {
        self.doc.stamp() != self.stamp
    }

    /// Reread the document if a file it was read from was saved, saying so.
    ///
    /// `prepare` is given the old document and the new one before the new
    /// one is drawn: a reload starts the model over, and a host that wants
    /// its settings to survive a save copies them here, with
    /// [`Model::carry`]. A document that will not parse, or will not draw in
    /// the scheme in force, leaves the old one drawing.
    ///
    /// Polled rather than watched: a host already runs a redraw loop, a
    /// `stat` is microseconds, and a watcher costs a dependency, a thread and
    /// the editor-writes-the-file-twice problem.
    pub fn reload_if_changed(&mut self, prepare: impl FnOnce(&Document, &mut Document)) {
        if !self.changed() {
            return;
        }
        self.stamp = self.doc.stamp();
        let path = self.path();
        // A save may have been a file moved into place, or a link changed.
        self.drafts.forget_paths();
        // A drafted file saved elsewhere has moved under every edit made in
        // it, so the drafts and the steps that made them are let go of.
        let changed = self.drafts.changed_under();
        if !changed.is_empty() {
            let names: Vec<_> = changed.iter().map(|p| p.display().to_string()).collect();
            let lost = self.uncommitted();
            self.notices.push(Notice::Fault(format!(
                "{}: saved elsewhere; {lost} uncommitted edit step(s) dropped\n",
                names.join(", ")
            )));
            self.drafts.discard();
            self.history.clear();
        }
        // A reload is an event, not a state, so it is said every time, and
        // not through the frame error's slot: that one compares against the
        // last thing said, and a file that was fine, was saved and is still
        // fine compares equal to itself. Nor is a parse failure a frame
        // failure; the old document keeps drawing perfectly well.
        let opened = Document::open_with(self.files(), Path::new(&path), self.doc.mode);
        match opened {
            Ok(mut doc) => {
                prepare(&self.doc, &mut doc);
                let scheme = self.doc.scheme();
                match self.reload(doc) {
                    Ok(()) => self.notices.push(Notice::Note(format!("{path}: reloaded\n"))),
                    Err(e) => {
                        self.notices.push(Notice::Fault(format!("{path}: changed, and will not draw {scheme}\n")));
                        self.notices.push(Notice::Fault(e));
                    }
                }
            }
            // A syntax error mid-edit is a normal state, not an exception, and
            // the save is new even when the complaint is not.
            Err(e) => {
                self.notices.push(Notice::Fault(format!("{path}: changed, and will not parse\n")));
                self.notices.push(Notice::Fault(e));
            }
        }
    }

    /// How many times the document has been replaced by a reload, for
    /// `App::generation`, so a reloaded scene does not animate in.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Lay out a scene that says `fill` in `window` from the next frame;
    /// see [`Document::set_window`].
    pub fn set_window(&mut self, window: Option<Size>) {
        self.doc.set_window(window);
    }

    /// The window's insets from the next frame; see
    /// [`Document::set_inset`].
    pub fn set_inset(&mut self, inset: Edges) {
        self.doc.set_inset(inset);
    }

    /// Have `text_scale` read `scale` from the next frame; see
    /// [`Document::set_text_scale`].
    pub fn set_text_scale(&mut self, scale: f32) {
        self.doc.set_text_scale(scale);
    }

    /// Draw in `scheme` from the next frame, or say why it cannot.
    pub fn set_scheme(&mut self, scheme: Scheme) {
        if let Err(e) = self.doc.set_scheme(scheme) {
            let path = self.path();
            self.notices.push(Notice::Fault(format!("{path}: will not draw {scheme}\n")));
            self.notices.push(Notice::Fault(e));
        }
    }

    /// Everything said since the last call: reloads, frame failures and
    /// recoveries, and what the document repaired, in that order.
    pub fn take_notices(&mut self) -> Vec<Notice> {
        let mut out = std::mem::take(&mut self.notices);
        out.extend(self.doc.take_warnings().into_iter().map(Notice::Fault));
        out
    }

    /// The document's own file as drafted, sharing the last frame's text
    /// when it is the same; `None` if it cannot be read.
    fn text(&self) -> Option<SourceText> {
        let file = self.path();
        let now = self.drafts.read_to_string(Path::new(&file)).ok()?;
        let last = self.last.borrow();
        let was = last.as_ref().and_then(|l| l.sources.as_ref()).and_then(|s| s.text.as_ref());
        let text = match was {
            Some(t) if *t.text == *now => t.text.clone(),
            _ => Arc::from(now),
        };
        Some(SourceText { file: Arc::from(file), text, edits: self.edits })
    }

    /// The document's own file.
    fn path(&self) -> String {
        self.doc.files().next().expect("a document is read from a file").to_string()
    }

    /// Say what the frame said, if it is not what was said last.
    fn report(&mut self, msg: Option<String>) {
        if self.reported == msg {
            return;
        }
        match &msg {
            Some(e) => self.notices.push(Notice::Fault(e.clone())),
            // The last thing said was a complaint, and now a frame did not
            // fail. Nothing was reloaded, but a window quietly coming back
            // with a diagnostic as the latest thing on screen is worth a line.
            None => self.notices.push(Notice::Note(format!("{}: drawing again\n", self.path()))),
        }
        self.reported = msg;
    }

    /// The diagnostic from the most recent failed frame, if any.
    pub fn error(&self) -> Option<String> {
        self.error.borrow().clone()
    }

    /// The scene at `t`, or the last good one when this frame fails, which
    /// is then [`error`](Hosted::error) and said once in the notices.
    pub fn frame(&mut self, t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
        // An instance drawn for the first time is drawn again once its
        // controller has written it, so nothing is ever seen at its defaults
        // -- and nothing is said about it either: the first pass complains
        // of slots the controller had not yet stored, which under `--strict`
        // fails the frame, so what it said is forgotten.
        let explain = self.sources && self.explained_in().is_none_or(|left| left.is_zero());
        if explain {
            self.typed = None;
        }
        if self.doc.sources != explain {
            self.doc.set_sources(explain);
        }
        self.tick(t);
        let mark = self.doc.warnings.borrow().mark();
        let mut scene = self.doc.scene(t, metrics);
        if self.attach() {
            self.doc.warnings.borrow_mut().rollback(mark);
            scene = self.doc.scene(t, metrics);
        }
        // And again where the controllers' reading of its layout changed
        // what it shows, which the frame seen is then laid out with.
        if let Ok(s) = &scene
            && self.laid_out(s)
        {
            self.doc.warnings.borrow_mut().rollback(mark);
            scene = self.doc.scene(t, metrics);
        }
        self.report(scene.as_ref().err().cloned());
        let text = self.sources.then(|| self.text());
        match scene {
            Ok(mut s) => {
                // While the text is typed into, the text alone.
                if self.sources && !explain {
                    s.sources = Some(Arc::new(Sources {
                        edits: 0,
                        reading: self.doc.reading,
                        origin: self.doc.origin,
                        explained: false,
                        drafted: Drafted::default(),
                        picked: Vec::new(),
                        outline: Arc::default(),
                        rig: self.doc.rig_sources(),
                        text: None,
                    }));
                }
                if let Some(sources) = &mut s.sources {
                    let made = Arc::get_mut(sources).expect("made by this frame");
                    made.edits = self.read;
                    made.drafted = Drafted { disk: self.comparing, ..self.history.state() };
                    made.text = text.flatten();
                    // The same as the last frame said, it is the last frame's,
                    // so a reader can tell there is nothing new to read without
                    // reading it: a frame for a window resized, or for a hover,
                    // says the same of where everything was written.
                    let last = self.last.borrow();
                    if let Some(was) = last.as_ref().and_then(|l| l.sources.as_ref())
                        && **was == **sources
                    {
                        *sources = was.clone();
                    }
                }
                *self.error.borrow_mut() = None;
                *self.last.borrow_mut() = Some(s.clone());
                s
            }
            // In an edit-look loop a broken document is a normal state, not an
            // exception: keep the last good picture and report over it.
            Err(msg) => {
                *self.error.borrow_mut() = Some(msg);
                let mut s = self.last.borrow().clone().unwrap_or_else(|| {
                    fairlightui_core::scene::Scene::new(
                        Default::default(),
                        self.doc.materials().clone(),
                        *self.doc.lighting(),
                    )
                });
                // The last good picture, but the text as it is now, which
                // is what would not draw.
                if let (Some(sources), Some(text)) = (&mut s.sources, text.flatten())
                    && sources.text.as_ref() != Some(&text)
                {
                    Arc::make_mut(sources).text = Some(text);
                }
                s
            }
        }
    }

    /// Note where the last frame's controlled instances keep their slots,
    /// make and start a controller for each drawn for the first time, and
    /// say whether there were any.
    fn attach(&mut self) -> bool {
        let seen = self.doc.instances.borrow().clone();
        let mut new = Vec::new();
        for c in &mut self.controllers {
            c.drawn = c.path.is_empty();
        }
        // The document's own, first, so an instance's start sees what it
        // wrote.
        if self.root.is_some() {
            let slots = self.doc.root_slots();
            let c = self.controllers.iter_mut().find(|c| c.path.is_empty()).expect("made when it was put there");
            c.slots = slots;
        }
        for s in seen {
            if let Some(c) = self.controllers.iter_mut().find(|c| c.path == s.path) {
                c.slots = s.slots;
                c.drawn = true;
                continue;
            }
            let key = &self.doc.prog.modules[s.module].key;
            let Some((_, make)) = self.factories.iter_mut().find(|(k, _)| k == key) else {
                continue;
            };
            let controller = make(s.path.trim_end_matches('/'));
            new.push(self.controllers.len());
            self.controllers.push(Controlled { path: s.path, key: key.clone(), stopped: false, slots: s.slots, drawn: true, controller });
        }
        if self.restart {
            self.restart = false;
            new = (0..self.controllers.len()).collect();
        }
        if new.is_empty() {
            return false;
        }
        self.step(|h, wrote| h.start(&new, wrote));
        true
    }

    /// Tell the controllers of the instances drawn, and the document's own,
    /// that a frame at `t` is about to be built; see [`Controller::frame`].
    fn tick(&mut self, t: f64) {
        let drawn: Vec<usize> = (0..self.controllers.len()).filter(|&i| self.controllers[i].drawn).collect();
        if drawn.is_empty() {
            return;
        }
        self.step(|h, wrote| {
            for i in drawn {
                h.with(i, wrote, |c, scope| c.frame(scope, t));
            }
        });
    }

    /// Offer `message` to every controller running, and say whether one
    /// heard it; see [`Controller::message`].
    ///
    /// One no controller hears is dropped: so is one sent while the
    /// controller it is for is stopped by a document edited into one it
    /// panics on, until the next reload makes it again.
    pub fn message(&mut self, message: &dyn Any) -> bool {
        let mut heard = false;
        self.step(|h, wrote| {
            for i in 0..h.controllers.len() {
                h.with(i, wrote, |c, scope| heard |= c.message(scope, message));
            }
        });
        heard
    }

    /// Whether a frame later could look different with nothing else
    /// changed: the last frame read the clock, or a controller of an
    /// instance it drew writes what moves with it; see
    /// [`Controller::ticking`]. What a host asks to know when to build
    /// again unasked.
    pub fn reads_clock(&self) -> bool {
        self.doc.reads_clock() || self.controllers.iter().any(|c| c.drawn && !c.stopped && c.controller.ticking())
    }

    /// Whether a frame in a window of another size could look different
    /// with nothing else changed; see [`Document::reads_host`].
    pub fn reads_host(&self) -> bool {
        self.doc.reads_host()
    }

    /// Show the controllers of the instances drawn where `scene` laid them
    /// out, and say whether what they wrote changed anything.
    fn laid_out(&mut self, scene: &fairlightui_core::scene::Scene) -> bool {
        let drawn: Vec<usize> = (0..self.controllers.len()).filter(|&i| self.controllers[i].drawn).collect();
        if drawn.is_empty() {
            return false;
        }
        let before = self.doc.model.version();
        self.step(|h, wrote| {
            for i in drawn {
                h.with(i, wrote, |c, scope| c.laid_out(scope, scene));
            }
        });
        self.doc.model.version() != before
    }

    fn start(&mut self, which: &[usize], wrote: &mut Vec<(usize, String)>) {
        for &i in which {
            self.with(i, wrote, |c, scope| c.start(scope));
        }
    }

    /// Apply one intent: the document's binding, then the controller of the
    /// innermost controlled instance the control is in, if there is one, and
    /// then whatever that changed to whoever reads it.
    pub fn apply(&mut self, action: Action) {
        // Nor does its controller hear of one a control turned off does not
        // take.
        if !self.doc.takes(&action) {
            return;
        }
        let instance = self.doc.binding_of(action_id(&action)).map(|b| b.instance);
        self.step(|h, wrote| {
            h.doc.apply(action.clone());
            let Some(instance) = instance else { return };
            let mut path = instance.as_str();
            loop {
                if let Some(i) = h.controllers.iter().position(|c| c.path == path) {
                    h.with(i, wrote, |c, scope| c.apply(scope, action));
                    return;
                }
                if path.is_empty() {
                    return;
                }
                // The enclosing instance: `board/undo/` to `board/`.
                let inner = &path[..path.len() - 1];
                path = match inner.rfind('/') {
                    Some(i) => &path[..=i],
                    None => "",
                };
            }
        });
    }

    /// Run controller `i` against its scope, noting what it writes as its.
    ///
    /// A controller is written against the document, and an edit to the
    /// document -- a slot renamed, or holding another type -- can make one
    /// that was right panic. Loaded strictly that panic is the host's; loaded
    /// to be edited it is said, and the controller stopped until the next
    /// reload, so a save does not crash the host.
    fn with(
        &mut self,
        i: usize,
        wrote: &mut Vec<(usize, String)>,
        f: impl FnOnce(&mut dyn Controller, &mut Scope<'_>),
    ) {
        let strict = self.doc.model.is_strict();
        let c = &mut self.controllers[i];
        if c.stopped {
            return;
        }
        let mut mine = Vec::new();
        let doc = &mut self.doc;
        let bindings = doc.bindings.borrow();
        let mut scope = Scope {
            bindings: &bindings,
            model: &mut doc.model,
            prefix: &c.path,
            slots: &c.slots,
            wrote: &mut mine,
            said: &mut self.notices,
        };
        if strict {
            f(c.controller.as_mut(), &mut scope);
        } else {
            let controller = c.controller.as_mut();
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(controller, &mut scope)));
            if let Err(payload) = ran {
                let why = payload
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "a panic that says nothing".to_string());
                c.stopped = true;
                doc.model.mistake(
                    format!("the controller of `{}` panicked: {why}", c.path.trim_end_matches('/')),
                    "it is stopped until the document is next reloaded",
                );
            }
        }
        wrote.extend(mine.into_iter().map(|k| (i, k)));
    }

    /// Run `f`, then tell every controller of each slot it reads that `f`
    /// changed, unless it changed it itself, and so on until nothing changes.
    ///
    /// Each round is told what the round before it changed. A change that is
    /// undone within a round is no change, and a controller is not told of a
    /// value it wrote last, so a controller that only answers what it hears
    /// with what it shows settles in a round. One that another overwrote is
    /// told, since what it wrote is not what is there. Controllers that answer each
    /// other forever are a bug in one of them, and say so after `ROUNDS`.
    fn step(&mut self, f: impl FnOnce(&mut Self, &mut Vec<(usize, String)>)) {
        let mut before = self.watched();
        let mut wrote = Vec::new();
        f(self, &mut wrote);
        for round in 0.. {
            let now = self.watched();
            let changed: Vec<&str> = now
                .iter()
                .filter(|(k, v)| before.iter().find(|(b, _)| b == k).is_none_or(|(_, w)| !v.equals(w)))
                .map(|(k, _)| k.as_str())
                .collect();
            let mut heard = Vec::new();
            for (i, c) in self.controllers.iter().enumerate() {
                for s in &c.slots {
                    if s.flow.reads()
                        && changed.contains(&s.key().as_str())
                        && !wrote.iter().rev().find(|(_, k)| *k == s.key()).is_some_and(|(j, _)| *j == i)
                    {
                        heard.push((i, s.name.clone()));
                    }
                }
            }
            if heard.is_empty() {
                return;
            }
            if round == ROUNDS {
                let busy: Vec<String> = changed.iter().map(|k| format!("`{k}`")).collect();
                panic!(
                    "the controllers did not settle: after {ROUNDS} rounds of answering each other they were still changing {}",
                    busy.join(", ")
                );
            }
            before = now;
            wrote.clear();
            for (i, name) in heard {
                self.with(i, &mut wrote, |c, scope| c.changed(scope, &name));
            }
        }
    }

    /// Every slot a controller reads, by where it is stored, with what it
    /// holds.
    fn watched(&self) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = Vec::new();
        for s in self.controllers.iter().flat_map(|c| &c.slots).filter(|s| s.flow.reads()) {
            let key = s.key();
            if !out.iter().any(|(k, _)| *k == key) {
                out.push((key, s.read(&self.doc.model).clone()));
            }
        }
        out
    }
}

/// The control an intent is about.
fn action_id(action: &Action) -> Id {
    match *action {
        Action::Begin { id }
        | Action::SetValue { id, .. }
        | Action::End { id }
        | Action::Cancel { id }
        | Action::Activate { id }
        | Action::AltActivate { id }
        | Action::StrokeOver { id }
        | Action::SetText { id, .. }
        | Action::Key { id, .. }
        | Action::Type { id, .. }
        | Action::Caret { id, .. }
        | Action::Sideways { id, .. } => id,
    }
}

/// A rig field's value, in the unit the rig stores it in.
///
/// Angles are kept in degrees and lengths in pixels, which is what `Lighting`
/// holds; the sentences are `props`'s and `check::satisfies`'s, so that the
/// same mistake written in a `lighting` block and in an element reads the same
/// and is counted once.
fn rig_value(want: schema::Want, v: &Value, name: Prop, span: Span) -> Result<RigValue, Diag> {
    let described = v.described();
    let no = |wanted: &str| {
        Err(Diag::new(span, format!("`{name}` is {wanted}, and this is {described}"))
            .about(described.clone()))
    };
    match (want, v) {
        (schema::Want::Ratio, Value::Num(x, Unit::None)) => Ok(RigValue::Num(*x)),
        (schema::Want::Ratio, Value::Int(n)) => Ok(RigValue::Num(*n as f32)),
        (schema::Want::Ratio, _) => no("a number with no unit"),
        (schema::Want::Int, Value::Int(n)) if *n >= 0 => Ok(RigValue::Num(*n as f32)),
        (schema::Want::Int, _) => no("a whole number, 0 or more"),
        (schema::Want::Angle, Value::Num(x, Unit::Deg)) => {
            Ok(RigValue::Num(*x))
        }
        (schema::Want::Angle, _) => no("an angle"),
        (schema::Want::Length, Value::Num(x, Unit::Px)) => Ok(RigValue::Num(*x)),
        (schema::Want::Length, _) => no("a length"),
        // The key's colour is read for its chromaticity alone, which black
        // and negative light do not have.
        (schema::Want::Colour, Value::Colour(c, _)) => match c.luminance() > 0.0 && c.r >= 0.0 && c.g >= 0.0 && c.b >= 0.0 {
            true => Ok(RigValue::Colour(*c)),
            false => Err(Diag::new(span, format!("`{name}` is the colour of a light, and this has none"))
                .about("no light")
                .note("only the hue is read; the brightness is `key_intensity`")),
        },
        (schema::Want::Colour, _) => no("a colour"),
        (other, _) => unreachable!("a rig field wants {other:?}"),
    }
}

/// One end of a `for`'s count: a whole number, as a property that wants
/// one reads it, in `check`'s words for one that is not.
fn end(e: &ast::Expr, env: &Env<'_>) -> Result<i64, Diag> {
    match eval(e, env)? {
        Value::Int(n) => Ok(n),
        v => Err(Diag::new(e.span, crate::env::not_whole(crate::check::END, &v.described())).about(v.described())),
    }
}

/// The numbers a `for` over `lo .. hi` steps through: whole steps from `lo`,
/// short of `hi`, as the language reference says, and at most [`MOST`].
fn steps(lo: i64, hi: i64) -> Result<Vec<Value>, String> {
    let n = hi.saturating_sub(lo).max(0);
    if n > MOST as i64 {
        return Err(format!("a `for` takes at most {MOST} steps, and `{lo} .. {hi}` is more"));
    }
    Ok((lo..hi).map(Value::int).collect())
}

/// [`rig_value`] for a field that is a number, as every material field is.
fn rig_number(want: schema::Want, v: &Value, name: Prop, span: Span) -> Result<f32, Diag> {
    match rig_value(want, v, name, span)? {
        RigValue::Num(x) => Ok(x),
        RigValue::Colour(_) => unreachable!("`{name}` wants a number and read a colour"),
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
            Some(Value::Num(x, Unit::Deg)) => Ok(Grain::Linear(x.to_radians())),
            None => Ok(Grain::Linear(0.0)),
            _ => Err(Diag::new(span, "a grain's direction is an angle")
                .about("not an angle")
                .help("an angle is written `55deg` or `85.9437deg`")),
        },
        _ => Err(Diag::new(span, "`grain` is `radial` or `linear(angle)`").about("not a grain")),
    }
}

/// `none`, `noise`, `streaks`, `dimples` or `pebbles`.
fn pattern_of(v: &Value, span: Span) -> Result<Pattern, Diag> {
    match v {
        Value::Name(n) if &**n == "none" => Ok(Pattern::None),
        Value::Name(n) if &**n == "noise" => Ok(Pattern::Noise),
        Value::Name(n) if &**n == "streaks" => Ok(Pattern::Streaks),
        Value::Name(n) if &**n == "dimples" => Ok(Pattern::Dimples),
        Value::Name(n) if &**n == "pebbles" => Ok(Pattern::Pebbles),
        _ => Err(Diag::new(span, "`texture` is `none`, `noise`, `streaks`, `dimples` or `pebbles`")
            .about("not a pattern")),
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

/// The file of `module` in `library`, or why there is none.
fn library_file(files: &dyn Fs, library: &str, library_span: Span, module: &str, module_span: Span) -> Result<PathBuf, Diag> {
    let names = || files::LIBRARIES.iter().map(|(n, _)| *n);
    let Some((_, dir)) = files::LIBRARIES.iter().find(|(n, _)| *n == library) else {
        return Err(Diag::new(library_span, format!("there is no library `{library}`"))
            .about("not a library")
            .did_you_mean(library, names())
            .note(format!("the libraries are {}; a file is named by a quoted path, relative to this one", names().collect::<Vec<_>>().join(" "))));
    };
    // Joined by hand: a library path is `/`-separated on every host, and
    // `Path::join` would put a `\` before the module on Windows.
    let file = PathBuf::from(format!("{dir}/{module}.fui"));
    let dir = Path::new(dir);
    if files.is_file(&file) {
        return Ok(file);
    }
    let modules = files::library_modules(files, dir)
        .map_err(|e| Diag::new(library_span, format!("cannot read the library `{library}` at {}: {e}", dir.display())))?;
    Err(Diag::new(module_span, format!("`{library}` has no module `{module}`"))
        .about("not in the library")
        .did_you_mean(module, modules.iter().map(String::as_str))
        .note(format!("available: {}", modules.join(" "))))
}

/// The standard files, as a document's error.
fn standard() -> Result<DynFs, String> {
    files::standard().map_err(|e| format!("the working directory: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::geom::Rect;
    use fairlightui_core::text::FixedMetrics;

    fn doc(src: &str) -> Document {
        Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{src}\n{e}"))
    }

    fn drawn(d: &Document) -> fairlightui_core::scene::Scene {
        let mut m = FixedMetrics::default();
        d.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Whatever a document refuses to load for.
    fn refused(src: &str) -> String {
        Document::parse("t.fui", src).err().unwrap_or_else(|| panic!("it loaded:\n{src}"))
    }

    /// The prelude is explained the first time a frame explains, and not at
    /// load, so a document nothing inspects does not pay for it.
    #[test]
    fn the_prelude_is_explained_only_when_asked() {
        let mut d = doc("scene { size = (10px,10px); stack { finish = theme.bg_panel } }");
        drawn(&d);
        assert!(d.prog.prelude_explained.iter().all(|c| c.get().is_none()), "explained without sources");
        d.set_sources(true);
        drawn(&d);
        let at = d.scheme.index();
        let explained = d.prog.prelude_explained[at].get().expect("explained for the frame that asked");
        assert!(explained.theme.iter().all(Option::is_some));
        assert!(d.prog.prelude_explained[1 - at].get().is_none(), "only the scheme drawn");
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
        let d = doc("model { a: number = 1 }\nmodel { a: number = 2, b: number = 3 }\nscene { size = (10px,10px) }");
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

    #[test]
    fn a_material_reads_its_texture() {
        use fairlightui_core::texture::{Pattern, Texture};
        let d = doc("materials { m = { texture = streaks, texture_scale = 3px, texture_relief = 0.4px,\n\
                     texture_tone = 0.1, texture_gloss = 0.2, texture_stretch = 40,\n\
                     texture_detail = 0.7, texture_seed = 9 } }\nscene { size = (10px,10px) }");
        let m = d.materials().get(d.materials().find("m").unwrap());
        assert_eq!(
            m.texture,
            Texture {
                pattern: Pattern::Streaks,
                scale: 3.0,
                relief: 0.4,
                tone: 0.1,
                gloss: 0.2,
                stretch: 40.0,
                detail: 0.7,
                seed: 9,
            }
        );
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
        doc("model { c: number = 0.1 }\npalette { p = { emission = #4fc3f7 * model.c } }\n\
             scene { size = (10px,10px) }");
        // A `let` reads the palette, because the palette binds before the lets.
        doc("palette { p = { emission = #4fc3f7 * 6 } }\nlet q = p * 0.5\n\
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
        let d = doc("model { k: number = 1 }\nlighting { exposure = model.k }\n\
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
        let d = doc("model { gain: number = 0.5 }\nscene { size = (100px,100px)\n  \
                     stack { id = g; bind = model.gain; role = knob; travel = vertical(100px) } }");
        drawn(&d);
        let b = d.binding_of(Id::new("g")).expect("the knob's binding");
        assert_eq!(b.slot.as_deref(), Some("gain"));
        assert!(b.payload.is_none(), "a knob is adjusted, not activated");

        // A button carries what activating it writes.
        let d = doc("model { tab: number = 0 }\nscene { size = (100px,100px)\n  \
                     stack { id = tab; bind = model.tab; value = 2; role = button } }");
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
        let d = doc("model { x: number = 0.5 }\nscene { size = (100px,100px)\n  \
                     stack { id = t; bind = model.x; role = knob } }");
        drawn(&d);
        let ws = d.take_warnings().concat();
        assert!(ws.contains("`id` is a name, or a name and an index, and this is a bare number"), "{ws}");
    }

    /// A control bound to an input, through a name a value holds, is said,
    /// and the frame draws it as a placeholder that writes nothing, which is
    /// what holds a load to saying it. The frame's own saying is the load's
    /// sentence at the same place, said once.
    #[test]
    fn a_control_bound_to_an_input_by_name_writes_nothing() {
        let d = doc("model { in x: number = 0.5 }\nlet rows = [{ id = 0, slot = \"x\" }]\n\
                     scene { size = (100px,100px)\n  \
                     for r in rows key r.id { stack { id = (k, r.id); bind = model[r.slot]; role = knob } } }");
        let ws = d.take_warnings().concat();
        assert!(ws.contains("`x` is an input, and a control bound to it writes it"), "{ws}");
        drawn(&d);
        assert!(d.binding_of(Id::new("k").indexed(0)).is_none());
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
        let d = doc("model { gain: number = 0.5 }\nscene { size = (100px,100px)\n  \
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

    // `window` and `fill`.

    fn failed(d: &Document) -> String {
        let mut m = FixedMetrics::default();
        d.scene(0.0, &mut m).expect_err("it drew")
    }

    fn widths(d: &Document) -> Vec<f32> {
        drawn(d).display.cmds.iter().filter_map(|c| c.rect()).map(|r| r.w).collect()
    }

    #[test]
    fn a_filling_scene_is_the_window_and_any_other_its_size() {
        let mut d = doc("scene { size = (100px, 50px); fill }");
        assert_eq!(drawn(&d).display.viewport, Size::new(100.0, 50.0), "no window");
        d.set_window(Some(Size::new(300.0, 200.0)));
        assert_eq!(drawn(&d).display.viewport, Size::new(300.0, 200.0));

        let mut d = doc("scene { size = (100px, 50px) }");
        d.set_window(Some(Size::new(300.0, 200.0)));
        assert_eq!(drawn(&d).display.viewport, Size::new(100.0, 50.0), "a scene that does not fill");
    }

    #[test]
    fn window_is_the_viewport_wherever_it_is_read() {
        let src = "let wide = window.w > window.h\n\
                   scene { size = (100px, 200px); fill\n\
                   stack { size = (if wide { 30px } else { 10px }, window.h / 4); finish = theme.bg_panel } }";
        let mut d = doc(src);
        assert_eq!(widths(&d), [10.0], "its size, with no window");
        d.set_window(Some(Size::new(400.0, 100.0)));
        assert_eq!(widths(&d), [30.0], "the window, read in a let");
        let s = drawn(&d);
        let r = s.display.cmds.iter().find_map(|c| c.rect()).unwrap();
        assert_eq!(r.h, 25.0, "the window, read in the body");
    }

    #[test]
    fn a_scene_that_does_not_fill_reads_its_size_as_window() {
        let mut d = doc("scene { size = (100px, 50px)\n stack { w = window.w / 2; h = 5px; finish = theme.bg_panel } }");
        d.set_window(Some(Size::new(300.0, 200.0)));
        assert_eq!(widths(&d), [50.0]);
    }

    #[test]
    fn a_size_made_from_window_is_refused() {
        let d = doc("scene { size = (window.w, 50px) }");
        assert!(failed(&d).contains("more than nothing"), "{}", failed(&d));

        let mut d = doc("scene { size = (window.w + 10px, 50px) }");
        d.set_window(Some(Size::new(300.0, 200.0)));
        assert!(failed(&d).contains("reads `window`"), "{}", failed(&d));
    }

    #[test]
    fn a_filling_scene_reads_the_hosts_insets_and_any_other_none() {
        let src = |fill: &str| {
            format!("scene {{ size = (100px, 50px){fill}\n stack {{ pin = window.inset; finish = theme.bg_panel }} }}")
        };
        let inset = Edges { left: 1.0, top: 2.0, right: 3.0, bottom: 4.0 };
        let rect = |d: &Document| drawn(d).display.cmds.iter().find_map(|c| c.rect()).unwrap();

        let mut d = doc(&src("; fill"));
        d.set_inset(inset);
        assert_eq!(rect(&d), Rect::new(0.0, 0.0, 100.0, 50.0), "no window, so nothing over it");
        d.set_window(Some(Size::new(300.0, 200.0)));
        assert_eq!(rect(&d), Rect::new(1.0, 2.0, 296.0, 194.0));

        let mut d = doc(&src(""));
        d.set_window(Some(Size::new(300.0, 200.0)));
        d.set_inset(inset);
        assert_eq!(rect(&d), Rect::new(0.0, 0.0, 100.0, 50.0), "scaled into the window whole");
    }

    #[test]
    fn an_edge_property_takes_a_record_of_the_four_edges() {
        let src = |r: &str| format!("scene {{ size = (100px, 50px)\n stack {{ pin = {r}; finish = theme.bg_panel }} }}");
        let r = boxes(&src("{ top = 2px, left = 1px, bottom = 4px, right = 3px }"));
        assert_eq!(r, [(1.0, 2.0, 96.0, 44.0)]);
        let d = doc(&src("{ left = 1px, top = 2px }"));
        drawn(&d);
        let said = d.take_warnings();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("a record of `left`, `top`, `right` and `bottom`"), "{said:?}");
    }

    #[test]
    fn a_travel_is_the_controls_own_length_less_a_thumb() {
        use fairlightui_core::semantics::{Extent, Travel};
        let d = doc("model { v: number = 0 }\n\
                     scene { size = (100px, 100px)\n\
                     stack { size = (20px, 100px); id = s; bind = model.v; role = slider; travel = vertical(own - 40px) } }");
        let s = drawn(&d);
        let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new("s"))).unwrap();
        assert_eq!(e.semantics.control.travel, Travel::Vertical(Extent::OwnLess(40.0)));
        assert!(d.take_warnings().is_empty());
    }

    #[test]
    fn fill_is_the_scenes_alone() {
        let d = doc("scene { size = (10px, 10px)\n stack { fill; w = 4px } }");
        let mut m = FixedMetrics::default();
        let _ = d.scene(0.0, &mut m);
        let said = d.take_warnings().join("\n");
        assert!(said.contains("fill"), "{said}");
    }

    // The layout's own words: `auto`, `direction`, `basis` and `align_self`.

    /// The boxes a document draws, in order, as (x, y, w, h).
    fn boxes(src: &str) -> Vec<(f32, f32, f32, f32)> {
        drawn(&doc(src)).display.cmds.iter().filter_map(|c| c.rect()).map(|r| (r.x, r.y, r.w, r.h)).collect()
    }

    #[test]
    fn auto_is_what_leaving_a_length_out_means() {
        let src = |h: &str| {
            format!("scene {{ size = (100px, 100px)\n column {{ size = (100pct, 100pct)\n \
                     stack {{ h = {h}; grow = 1; finish = theme.bg_panel }} }} }}")
        };
        assert_eq!(boxes(&src("auto")), [(0.0, 0.0, 100.0, 100.0)], "it grows into the column");
        assert_eq!(boxes(&src("if true { auto } else { 10px }")), [(0.0, 0.0, 100.0, 100.0)]);
        assert_eq!(boxes(&src("if false { auto } else { 10px }")), [(0.0, 0.0, 100.0, 100.0)], "grow still takes the rest");
        let fixed = "scene { size = (100px, 100px)\n column { w = 100pct\n stack { size = (auto, 10px); finish = theme.bg_panel } } }";
        assert_eq!(boxes(fixed), [(0.0, 0.0, 100.0, 10.0)], "stretched across, as a column's child is");
    }

    #[test]
    fn a_column_runs_the_way_its_direction_says() {
        let src = |d: &str| {
            format!("scene {{ size = (100px, 100px)\n column {{ {d}\n \
                     stack {{ size = (10px, 10px); finish = theme.bg_panel }}\n \
                     stack {{ size = (10px, 10px); finish = theme.bg_panel }} }} }}")
        };
        assert_eq!(boxes(&src("")), [(0.0, 0.0, 10.0, 10.0), (0.0, 10.0, 10.0, 10.0)]);
        assert_eq!(boxes(&src("direction = row")), [(0.0, 0.0, 10.0, 10.0), (10.0, 0.0, 10.0, 10.0)]);
        assert_eq!(
            boxes(&src("direction = if 1 > 2 { row } else { column }")),
            [(0.0, 0.0, 10.0, 10.0), (0.0, 10.0, 10.0, 10.0)]
        );
    }

    #[test]
    fn direction_is_a_lines_alone() {
        let d = doc("scene { size = (10px, 10px)\n stack { direction = row } }");
        let mut m = FixedMetrics::default();
        let _ = d.scene(0.0, &mut m);
        let said = d.take_warnings().join("\n");
        assert!(said.contains("direction"), "{said}");
    }

    #[test]
    fn basis_and_align_self_reach_the_layout() {
        let halves = boxes(
            "scene { size = (100px, 20px)\n row { w = 100pct; h = 100pct\n \
             stack { w = 60px; min_w = 0px; basis = 0px; grow = 1; finish = theme.bg_panel }\n \
             stack { basis = 0px; grow = 1; finish = theme.bg_inset } } }",
        );
        assert_eq!(halves, [(0.0, 0.0, 50.0, 20.0), (50.0, 0.0, 50.0, 20.0)]);
        let ends = boxes(
            "scene { size = (100px, 20px)\n column { w = 100pct\n \
             stack { size = (20px, 10px); align_self = end; finish = theme.bg_panel } } }",
        );
        assert_eq!(ends, [(80.0, 0.0, 20.0, 10.0)]);
    }
}
