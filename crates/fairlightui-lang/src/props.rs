//! Typed extraction with a span on every failure.
//!
//! Each getter names the property it could not read and points at the value
//! that defeated it. Reading a property marks it used, so anything left over
//! at the end is a name the element does not have -- which is the error a
//! document author makes most often.

use std::cell::RefCell;
use std::rc::Rc;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::finish::Finish;
use fairlightui_core::geom::Corners;
use fairlightui_core::lighting::{ALBEDO_CEILING, METAL_BASE_FLOOR, is_plausible_pairing};
use fairlightui_core::node::{Align, Dim, Edges, Id, Justify, LineCap};
use fairlightui_core::paint_kind::{Albedo, OutOfRange};
use fairlightui_core::material::{MaterialId, MaterialTable};
use fairlightui_core::motion::{Animates, Appear, Motion, Spring};
use fairlightui_core::relief::{Axis, Carve, Edge, MAX_CARVES, Measure, Profile};
use fairlightui_core::semantics::{Control, Cursor, Extent, Role, Travel};
use fairlightui_core::text::{Face, Overflow, Str, TextAlign, TextValign};

use crate::diag::{Diag, Span};
use crate::schema::{Default_, Prop, PropSpec, Table, Want};
use crate::unit::Unit;
use crate::value::{Value, format_num};

/// The warning for a colour brighter than a surface can be, and the number
/// that would not have been.
///
/// The author's next act is to edit the hex, so the message is built around
/// the one they can paste: how much light they asked for, the bound, and the
/// exact literal at their own hue that clears it. The caller adds the note
/// about `emission`, because only the caller knows what the property is
/// called at the site that failed.
///
/// There is no matching diagnostic for a dark colour. Nothing is too dark;
/// see [`ALBEDO_CEILING`] for why the bound is one-sided.
pub fn out_of_range(span: Span, hex: u32, bad: OutOfRange) -> Diag {
    Diag::warning(
        span,
        format!(
            "#{hex:06x} returns {:.4} of the light that hits it, which is more than fell \
             on it: no surface reflects above {ALBEDO_CEILING}, about fresh snow",
            bad.asked,
        ),
    )
    .note(format!(
        "the lightest hex that passes at this hue is #{:06x}; write that or darker",
        bad.nearest
    ))
    .note(format!("drawing it as #{:06x} so the rest of the scene still shows", bad.nearest))
}

/// One property's value, read the way its [`Want`] says to read it.
///
/// One variant per want, so that adding a want without teaching the readers
/// what it means does not compile.
#[derive(Clone, Debug)]
pub enum Read {
    Ratio(f32),
    Int(i64),
    Length(f32),
    Dim(Dim),
    /// In radians, however it was written.
    Angle(f32),
    Pair(Dim, Dim),
    Edges(Edges),
    Corners(Corners),
    Str(Str),
    Bool(bool),
    Finish(Finish),
    Profile(Profile),
    Motion(Motion),
    /// In seconds, however it was written.
    Duration(f32),
    Ident(Id),
    /// The matched name, which the caller turns into whatever it means.
    Setting(&'static str),
    List(Vec<Value>),
    /// `None` where the name missed the table, which is repaired and reported
    /// rather than refused.
    Material(Option<MaterialId>),
    /// Whatever was written, for the two the document reads rather than the
    /// element: `bind` and a button's `value`.
    Raw(Value),
}

impl Read {
    /// Which variant this is, for a message about a reader and the schema
    /// disagreeing.
    pub fn kind(&self) -> &'static str {
        match self {
            Read::Ratio(_) => "a ratio",
            Read::Int(_) => "a whole number",
            Read::Length(_) => "a length",
            Read::Dim(_) => "a dimension",
            Read::Angle(_) => "an angle",
            Read::Pair(..) => "a pair",
            Read::Edges(_) => "edges",
            Read::Corners(_) => "corners",
            Read::Str(_) => "a string",
            Read::Bool(_) => "a flag",
            Read::Finish(_) => "a finish",
            Read::Profile(_) => "a profile",
            Read::Motion(_) => "a motion",
            Read::Duration(_) => "a time",
            Read::Ident(_) => "an identifier",
            Read::Setting(_) => "a setting",
            Read::List(_) => "a list",
            Read::Material(_) => "a material",
            Read::Raw(_) => "a raw value",
        }
    }
}

/// One evaluated property.
///
/// Only a name the language has: one it does not is the check pass's to
/// report, and no reader could ask for it.
pub struct Entry {
    pub prop: Prop,
    pub value: Value,
    /// The value, for "that is not a number".
    pub span: Span,
}

/// Which properties a bag holds, one bit each.
const _: () = assert!(Prop::ALL.len() <= u128::BITS as usize);

pub struct Props {
    pub entries: Vec<Entry>,
    /// Bit `p` is set where `entries` holds `p`, which answers the question
    /// a builder asks most -- whether a property was written at all, when
    /// mostly it was not -- without looking.
    written: u128,
    /// The element's own name and span, for errors about the element itself.
    pub element: &'static str,
    /// What this element accepts, where it is an element: a theme or a
    /// palette entry is read through a bag too, for its finish, and has none.
    table: Option<&'static Table>,
    pub span: Span,
    materials: Rc<MaterialTable>,
    /// The theme in force, which is what an element with no finish of its
    /// own is drawn in.
    theme: Rc<Vec<(String, Value)>>,
    /// Prepended to every id, inside a component instance.
    prefix: Option<Rc<str>>,
    /// What `self` is as an id here.
    this: This,
    /// Complaints the getters repaired instead of raising. The document drains
    /// these once the element is built; a bag lives no longer than that, which
    /// is why the sink can sit here rather than being threaded in.
    warnings: RefCell<Vec<Diag>>,
}

impl Props {
    /// Prefix every id read from this bag, which is how an instance keeps
    /// its controls' ids apart from every other instance's.
    pub fn scoped(mut self, prefix: Rc<str>, this: This) -> Self {
        self.prefix = Some(prefix);
        self.this = this;
        self
    }

    /// Give the bag the theme in force, for [`Props::theme_finish`].
    pub fn themed(mut self, theme: Rc<Vec<(String, Value)>>) -> Self {
        self.theme = theme;
        self
    }

    /// The theme's entry `name`, which is what an element draws in when it
    /// was given no finish of its own.
    ///
    /// The theme is the document's, so a `text` with no `finish` follows a
    /// `theme` block's `text_label` rather than the prelude's. A theme without
    /// the entry is a prelude that has lost a role the elements rely on.
    pub fn theme_finish(&self, name: &str) -> Result<Finish, Diag> {
        match self.theme.iter().find(|(k, _)| k == name) {
            Some((_, Value::Finish(f, _))) => Ok(*f),
            _ => Err(Diag::new(
                self.span,
                format!("the theme has no `{name}`, which a `{}` with none given is drawn in", self.element),
            )
            .note("the prelude's `theme` block declares the roles; this one is missing from it")),
        }
    }

    pub fn new(element: &str, span: Span, mut entries: Vec<Entry>, materials: Rc<MaterialTable>) -> Self {
        let table = crate::schema::element_table(element)
            .unwrap_or_else(|| panic!("`{element}` is built, so it is an element"));
        // A whole number goes where a number goes, and is one there: every
        // reader but a count's, a control's payload's and an id's, alone or
        // a carve's `by`, sees a bare number.
        for e in &mut entries {
            if e.value.holds_int()
                && table.prop(e.prop).is_some_and(|p| !matches!(p.want, Want::Int | Want::Slot | Want::Payload | Want::Ident | Want::Carve))
            {
                e.value = e.value.widened();
            }
        }
        let written = entries.iter().fold(0, |w, e| w | 1 << e.prop as u32);
        Props { entries, written, table: Some(table), ..Props::bare(table.spec.name, span, materials) }
    }

    /// A bag with nothing in it and no schema, for reading a finish written
    /// outside an element: a theme or palette entry, which `what` names.
    pub fn bare(what: &'static str, span: Span, materials: Rc<MaterialTable>) -> Self {
        Props {
            entries: Vec::new(),
            written: 0,
            element: what,
            table: None,
            span,
            materials,
            theme: Rc::default(),
            prefix: None,
            this: This::Root,
            warnings: RefCell::new(Vec::new()),
        }
    }

    /// Report something the getter repaired rather than refused.
    pub fn warn(&self, d: Diag) {
        self.warnings.borrow_mut().push(d);
    }

    /// Everything `warn` collected, leaving none behind.
    pub fn take_warnings(&self) -> Vec<Diag> {
        std::mem::take(&mut self.warnings.borrow_mut())
    }

    fn prefix(&self) -> &str {
        self.prefix.as_deref().unwrap_or("")
    }

    /// What this element's schema is.
    pub fn spec(&self) -> &'static crate::schema::ElementSpec {
        self.table.expect("a bag read by a builder is an element's").spec
    }

    pub(crate) fn find(&self, name: Prop) -> Option<&Entry> {
        if !self.has(name) {
            return None;
        }
        self.entries.iter().find(|e| e.prop == name)
    }

    /// Whether this element's schema declares a property at all.
    ///
    /// Against `has`, which asks whether the *document* wrote one. A caller
    /// that reads a property no element is guaranteed to have -- `id`, which
    /// four of them do not -- asks this first, since reading one the schema
    /// does not declare is a bug rather than a diagnostic.
    pub fn declares(&self, name: Prop) -> bool {
        self.table.is_some_and(|t| t.prop(name).is_some())
    }

    pub fn has(&self, name: Prop) -> bool {
        self.written & 1 << name as u32 != 0
    }

    pub fn raw(&self, name: Prop) -> Option<&Value> {
        self.find(name).map(|e| &e.value)
    }

    pub fn span_of(&self, name: Prop) -> Option<Span> {
        self.find(name).map(|e| e.span)
    }

    // -- optional, by declared want ------------------------------------------
    //
    // A property with no default: absent means absent. Each of these names the
    // variant it expects, and the schema picks the reader, so a call site
    // cannot ask for a length from something the schema calls a ratio.

    pub fn opt_f32(&self, name: Prop) -> Option<f32> {
        self.expect(name, |r| match r {
            Read::Ratio(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_int(&self, name: Prop) -> Option<i64> {
        self.expect(name, |r| match r {
            Read::Int(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_ratio(&self, name: Prop) -> Option<f32> {
        self.expect(name, |r| match r {
            Read::Ratio(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_len(&self, name: Prop) -> Option<f32> {
        self.expect(name, |r| match r {
            Read::Length(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_dim(&self, name: Prop) -> Option<Dim> {
        self.expect(name, |r| match r {
            Read::Dim(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_pair(&self, name: Prop) -> Option<(Dim, Dim)> {
        self.expect(name, |r| match r {
            Read::Pair(a, b) => Some((a, b)),
            _ => None,
        })
    }

    pub fn opt_edges(&self, name: Prop) -> Option<Edges> {
        self.expect(name, |r| match r {
            Read::Edges(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_corners(&self, name: Prop) -> Option<Corners> {
        self.expect(name, |r| match r {
            Read::Corners(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_str(&self, name: Prop) -> Option<Str> {
        self.expect(name, |r| match r {
            Read::Str(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_finish(&self, name: Prop) -> Option<Finish> {
        self.expect(name, |r| match r {
            Read::Finish(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_motion(&self, name: Prop) -> Option<Motion> {
        if !self.has(name)
            && let Some(a) = self.find(Prop::Animates)
        {
            self.warn(
                Diag::warning(a.span, format!("`animates` says what the `{}` beside it moves, and there is none", name.name()))
                    .help("`transition = spring(120ms); animates = [elevation, finish]`"),
            );
        }
        self.expect(name, |r| match r {
            Read::Motion(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_profile(&self, name: Prop) -> Option<Profile> {
        self.expect(name, |r| match r {
            Read::Profile(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_id(&self, name: Prop) -> Option<Id> {
        self.expect(name, |r| match r {
            Read::Ident(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_list(&self, name: Prop) -> Option<Vec<Value>> {
        self.expect(name, |r| match r {
            Read::List(v) => Some(v),
            _ => None,
        })
    }

    pub fn opt_material(&self, name: Prop) -> Option<MaterialId> {
        self.expect(name, |r| match r {
            Read::Material(v) => v,
            _ => None,
        })
    }

    /// Read by the declared want, recovering to "absent" where it will not
    /// read.
    ///
    /// Property-scope damage: the element is drawn without it, at whatever it
    /// would have been had nobody written it. Refusing the frame over one
    /// property costs the author the picture they were editing, and a missing
    /// `gap` is something they can see where a blank window is not. `--strict`
    /// turns it back into a refusal; see `Document::parse_strict`.
    #[inline]
    fn recovered(&self, name: Prop) -> Option<Read> {
        // Most of what an element is asked it does not say, and a property
        // not written reads as absent whatever its want: asked some forty
        // times an element, that is worth answering before the reader --
        // and before the call to it, whose frame is most of a kilobyte.
        if !self.has(name) {
            let _ = self.declared(name);
            return None;
        }
        self.recovered_written(name)
    }

    #[inline(never)]
    fn recovered_written(&self, name: Prop) -> Option<Read> {
        match self.read_declared(name) {
            Ok(r) => r,
            Err(d) => {
                self.warn(d.lowered().note(format!(
                    "drawing this `{}` without it, which is the default",
                    self.element
                )));
                None
            }
        }
    }

    /// Read by the declared want, and take the variant the caller expects.
    ///
    /// A read that comes back as something else is the schema and this file
    /// disagreeing about what the property is, which is a bug here rather than
    /// in a document.
    fn expect<T>(&self, name: Prop, take: impl FnOnce(Read) -> Option<T>) -> Option<T> {
        let read = self.recovered(name)?;
        // The variant, not the value: this runs for every property of every
        // element, and formatting a value nobody reads unless the toolkit is
        // broken cost a third of the time to build a document with a few
        // thousand elements in it.
        let described = read.kind();
        match take(read) {
            Some(v) => Some(v),
            None => panic!("`{name}` was read as {described}, which is not what it is used as"),
        }
    }

    // -- the schema's answers ----------------------------------------------

    /// One property's value, read the way the schema says it is read.
    ///
    /// The point of the enum is that [`Want`] means something. A `Want` that
    /// were only a label on a table would be checked nowhere: the rule that a
    /// length is pixels and not a percentage would still live in whichever
    /// getter a call site happened to reach for, and a schema entry saying
    /// `Want::Length` beside a call to `opt_dim` would be two answers to one
    /// question. Here the `Want` picks the reader, so there is one.
    ///
    /// The check pass in `check.rs` is the other half of the same idea, keyed
    /// by the same enum: this decides whether a *value* satisfies a want, and
    /// that decides whether a *type* does.
    pub(crate) fn read(&self, want: Want, name: Prop) -> Result<Option<Read>, Diag> {
        Ok(Some(match want {
            Want::Ratio => match self.bare_number(name)? {
                Some(v) => Read::Ratio(v),
                None => return Ok(None),
            },
            Want::Int => match self.find(name) {
                None => return Ok(None),
                Some(e) => match &e.value {
                    Value::Int(n) => Read::Int(*n),
                    v @ Value::Num(..) => {
                        return Err(Diag::new(e.span, crate::env::not_whole(&format!("`{name}`"), &v.described())).about(v.described()));
                    }
                    _ => return Err(self.wrong(e, "a whole number")),
                },
            },
            Want::Length => match self.pixels(name)? {
                Some(v) => Read::Length(v),
                None => return Ok(None),
            },
            Want::Dim => match self.dimension(name)? {
                Some(v) => Read::Dim(v),
                None => return Ok(None),
            },
            Want::Angle => match self.radians(name)? {
                Some(v) => Read::Angle(v),
                None => return Ok(None),
            },
            Want::Duration => match self.find(name) {
                Some(e) => Read::Duration(seconds(&format!("`{name}`"), &e.value, e.span)?),
                None => return Ok(None),
            },
            Want::Motion => match self.motion_of(name)? {
                Some(v) => Read::Motion(v),
                None => return Ok(None),
            },
            Want::Pair => match self.two_dims(name)? {
                Some((a, b)) => Read::Pair(a, b),
                None => return Ok(None),
            },
            Want::Edges => match self.edge_lengths(name)? {
                Some(e) => Read::Edges(e),
                None => return Ok(None),
            },
            Want::Corners => match self.corner_lengths(name)? {
                Some(c) => Read::Corners(c),
                None => return Ok(None),
            },
            Want::Str => match self.string(name)? {
                Some(v) => Read::Str(v),
                None => return Ok(None),
            },
            Want::Bool => match self.find(name) {
                Some(e) => Read::Bool(
                    e.value.as_bool().ok_or_else(|| self.wrong(e, "true or false"))?,
                ),
                None => return Ok(None),
            },
            Want::Finish => match self.finish_of(name)? {
                Some(f) => Read::Finish(f),
                None => return Ok(None),
            },
            Want::Profile => match self.profile_of(name)? {
                Some(v) => Read::Profile(v),
                None => return Ok(None),
            },
            Want::Edge => unreachable!("no property is one side of an edge; only `edge`'s arguments are"),
            Want::Ident => match self.identifier(name)? {
                Some(v) => Read::Ident(v),
                None => return Ok(None),
            },
            Want::OneOf(names) => match self.setting_of(name, names)? {
                Some(v) => Read::Setting(v),
                None => return Ok(None),
            },
            Want::List => match self.values(name)? {
                Some(v) => Read::List(v),
                None => return Ok(None),
            },
            Want::Material => match self.find(name) {
                Some(e) => Read::Material(self.material_value(&e.value, e.span)?),
                None => return Ok(None),
            },
            // Read by something that needs more than one property, or more
            // than the value, and reached through its own accessor.
            Want::Colour | Want::Albedo | Want::Grain | Want::Outline | Want::Travel | Want::Carve | Want::Extent => {
                panic!("`{name}` is {want:?}, which is read by its own accessor")
            }
            // The document's, not the element's.
            // An icon's line is read by `build::icon`, which says which of
            // its two forms it is.
            Want::Slot | Want::Payload | Want::LineWeight => return Ok(self.raw(name).map(|v| Read::Raw(v.clone()))),
            Want::Refused(why) => match self.find(name) {
                Some(e) => return Err(Diag::new(e.span, why).about("not painted this way")),
                None => return Ok(None),
            },
        }))
    }

    /// The same, for the property's own declared want.
    fn read_declared(&self, name: Prop) -> Result<Option<Read>, Diag> {
        self.read(self.declared(name).want, name)
    }

    /// What the schema says this property is.
    ///
    /// Reading a property the element does not declare is a bug in this
    /// toolkit rather than in a document -- the schema is where an element's
    /// vocabulary is written down, and `build.rs` asking for something outside
    /// it means the two have drifted. So it says so and stops, rather than
    /// inventing a default and drawing something nobody asked for.
    #[inline]
    fn declared(&self, name: Prop) -> PropSpec {
        match self.table.and_then(|t| t.prop(name)) {
            Some(p) => p,
            None => self.undeclared(name),
        }
    }

    #[cold]
    fn undeclared(&self, name: Prop) -> ! {
        panic!("`{}` reads `{name}`, which its schema does not declare", self.element)
    }

    /// A bare number, falling back to the schema's default.
    pub fn ratio(&self, name: Prop) -> f32 {
        match (self.recovered(name), self.declared(name).default) {
            (Some(Read::Ratio(v)), _) => v,
            (None, Default_::Ratio(v)) => v,
            (got, default) => panic!("`{name}` read as {got:?}, defaulting to {default:?}"),
        }
    }

    /// A length in pixels, falling back to the schema's default.
    pub fn length(&self, name: Prop) -> f32 {
        match (self.recovered(name), self.declared(name).default) {
            (Some(Read::Length(v)), _) => v,
            (None, Default_::Length(v)) => v,
            (got, default) => panic!("`{name}` read as {got:?}, defaulting to {default:?}"),
        }
    }

    /// A flag, falling back to the schema's default.
    pub fn flag(&self, name: Prop) -> bool {
        match (self.recovered(name), self.declared(name).default) {
            (Some(Read::Bool(v)), _) => v,
            (None, Default_::Bool(v)) => v,
            (got, default) => panic!("`{name}` read as {got:?}, defaulting to {default:?}"),
        }
    }

    /// A string, falling back to the schema's default.
    pub fn text(&self, name: Prop) -> Str {
        match (self.recovered(name), self.declared(name).default) {
            (Some(Read::Str(v)), _) => v,
            (None, Default_::Str(v)) => Str::from(v),
            (got, default) => panic!("`{name}` read as {got:?}, defaulting to {default:?}"),
        }
    }

    /// A property that is absent unless written, read by its declared want.
    ///
    /// The `opt_` family below are what the wants dispatch to; this is what a
    /// caller uses when the schema already says which of them applies.
    pub fn optional(&self, name: Prop) -> Option<Read> {
        self.recovered(name)
    }

    /// The matched name of a setting, against the closed set the schema
    /// declares for it.
    fn setting_of(
        &self,
        name: Prop,
        names: &'static [&'static str],
    ) -> Result<Option<&'static str>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        let text = match &e.value {
            Value::Name(n) => &**n,
            Value::Str(s) => s.as_str(),
            _ => return Err(self.wrong(e, "a name")),
        };
        names.iter().find(|n| **n == text).copied().map(Some).ok_or_else(|| {
            Diag::new(e.span, format!("`{name}` has no setting `{text}`"))
                .about("not one of this property's settings")
                .did_you_mean(text, names.iter().copied())
                .note(format!("available: {}", names.join(" ")))
        })
    }

    /// A setting, if one is written and reads: for a property whose default
    /// only the layout or the element knows, `direction`, `align_self` and
    /// `overflow`, and which a value that will not read leaves to it.
    pub fn opt_setting(&self, name: Prop) -> Option<&'static str> {
        self.expect(name, |r| match r {
            Read::Setting(v) => Some(v),
            _ => None,
        })
    }

    /// A setting, falling back to the schema's default.
    pub fn setting(&self, name: Prop) -> &'static str {
        match (self.recovered(name), self.declared(name).default) {
            (Some(Read::Setting(v)), _) => v,
            (None, Default_::Name(v)) => v,
            (got, default) => panic!("`{name}` read as {got:?}, defaulting to {default:?}"),
        }
    }

    /// The sentence `check::satisfies` uses, word for word.
    ///
    /// Both report a value that will not read, and the warning bag counts a
    /// complaint by where it points and what it says -- so agreeing is what
    /// makes the two one rather than two.
    fn wrong(&self, e: &Entry, want: &str) -> Diag {
        Diag::new(e.span, format!("`{}` is {want}, and this is {}", e.prop, e.value.described()))
            .about(e.value.described())
    }

    fn missing(&self, name: Prop, want: &str) -> Diag {
        Diag::new(self.span, format!("`{}` needs {want} `{name}`", self.element))
    }

    // -- scalars ----------------------------------------------------------

    /// A number with no unit: a share, a ratio, a weight, a position in a
    /// range. A unit here is as wrong as a missing one on a length.
    fn bare_number(&self, name: Prop) -> Result<Option<f32>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        match &e.value {
            Value::Num(v, Unit::None) => Ok(Some(*v)),
            Value::Num(_, u) => Err(Diag::new(
                e.span,
                format!("`{name}` is a number with no unit, and this is {}", written_as(*u)),
            )
            .about(written_as(*u))
            .help(format!("write it as a bare number: `{name} = 1`"))),
            _ => Err(self.wrong(e, "a number")),
        }
    }

    pub fn f32_or(&self, name: Prop, default: f32) -> Result<f32, Diag> {
        Ok(self.bare_number(name)?.unwrap_or(default))
    }

    pub fn req_f32(&self, name: Prop) -> Result<f32, Diag> {
        self.bare_number(name)?.ok_or_else(|| self.missing(name, "a number"))
    }

    /// A length in logical pixels.
    ///
    /// The unit is written, always. A bare number used to mean pixels here,
    /// which is a rule a reader has to carry rather than something the line
    /// tells them, and it made `grow = 1` and `gap = 1` look alike.
    fn pixels(&self, name: Prop) -> Result<Option<f32>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        match &e.value {
            Value::Num(v, Unit::Px) => Ok(Some(*v)),
            Value::Num(v, u) => Err(self.wrong_unit(name, e.span, *v, *u)),
            _ => Err(self.wrong(e, "a length")),
        }
    }

    pub fn len_or(&self, name: Prop, default: f32) -> Result<f32, Diag> {
        Ok(self.pixels(name)?.unwrap_or(default))
    }

    /// An angle, in radians, however it was written.
    fn radians(&self, name: Prop) -> Result<Option<f32>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        match &e.value {
            Value::Num(v, u) if u.is_angle() => Ok(Some(u.to_radians(*v))),
            Value::Num(_, u) => Err(Diag::new(
                e.span,
                format!("`{name}` is an angle, and this is {}", written_as(*u)),
            )
            .help("an angle is written `55deg` or `1.5rad`")),
            _ => Err(self.wrong(e, "an angle")),
        }
    }

    pub fn angle_or(&self, name: Prop, default: f32) -> Result<f32, Diag> {
        Ok(self.radians(name)?.unwrap_or(default))
    }

    /// The note names the author's own number, because retyping it with the
    /// unit on the end is the whole of the fix.
    fn wrong_unit(&self, name: Prop, span: Span, v: f32, had: Unit) -> Diag {
        Diag::new(span, format!("`{name}` is a length, and this is {}", written_as(had)))
            .about(match had {
                Unit::None => "no unit".to_string(),
                other => format!("in {}", other.as_str()),
            })
            .help(format!("write the unit: `{name} = {}px`", format_num(v)))
    }

    pub fn bool_or(&self, name: Prop, default: bool) -> Result<bool, Diag> {
        match self.find(name) {
            None => Ok(default),
            Some(e) => e.value.as_bool().ok_or_else(|| self.wrong(e, "true or false")),
        }
    }

    fn string(&self, name: Prop) -> Result<Option<Str>, Diag> {
        match self.find(name) {
            None => Ok(None),
            Some(e) => match &e.value {
                Value::Str(s) => Ok(Some(s.clone())),
                _ => Err(self.wrong(e, "a string")),
            },
        }
    }

    pub fn str_or_default(&self, name: Prop) -> Result<Str, Diag> {
        Ok(self.string(name)?.unwrap_or_default())
    }


    // -- lengths ----------------------------------------------------------

    /// A length, where a bare number means logical pixels and `%` is a
    /// fraction of the parent's inner box.
    fn dimension(&self, name: Prop) -> Result<Option<Dim>, Diag> {
        match self.find(name) {
            None => Ok(None),
            Some(e) => dim_of(&e.value).map(Some).ok_or_else(|| self.wrong(e, "a length")),
        }
    }

    /// One, two or four edge lengths: `padding = 6px`, `padding = (8px, 4px)`,
    /// `pin = (6px, 6px, 6px, 0px)`.
    /// One radius for every corner, or four in CSS order.
    fn corner_lengths(&self, name: Prop) -> Result<Option<Corners>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        let px = |v: &Value| match v {
            Value::Num(x, Unit::Px) => Ok(*x),
            Value::Num(v, u) => Err(self.wrong_unit(name, e.span, *v, *u)),
            _ => Err(self.wrong(e, "corner radii")),
        };
        Ok(Some(match &e.value {
            Value::Num(..) => Corners::uniform(px(&e.value)?),
            Value::Tuple(xs) if xs.len() == 4 => Corners { tl: px(&xs[0])?, tr: px(&xs[1])?, br: px(&xs[2])?, bl: px(&xs[3])? },
            Value::Tuple(xs) => {
                return Err(Diag::new(e.span, format!("`{name}` takes one length or four, given {}", xs.len()))
                    .note("four go round from the top left: `(12px, 2px, 12px, 2px)`"));
            }
            _ => return Err(self.wrong(e, "one radius, or four")),
        }))
    }

    fn edge_lengths(&self, name: Prop) -> Result<Option<Edges>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        let px = |v: &Value| match v {
            Value::Num(x, Unit::Px) => Ok(*x),
            Value::Num(v, u) => Err(self.wrong_unit(name, e.span, *v, *u)),
            _ => Err(self.wrong(e, "edge lengths")),
        };
        let n: Vec<f32> = match &e.value {
            Value::Num(..) => vec![px(&e.value)?],
            Value::Tuple(xs) => {
                let mut out = Vec::with_capacity(xs.len());
                for x in xs.iter() {
                    out.push(px(x)?);
                }
                out
            }
            // `window.inset`, or anything shaped like it.
            Value::Record(fields) => {
                let names = ["left", "top", "right", "bottom"];
                // Each of the four, rather than four that are each one of
                // them: a record that names one twice is not edges.
                if fields.len() != 4 || !names.iter().all(|n| fields.iter().any(|(k, _)| k == n)) {
                    return Err(self.wrong(e, crate::check::EDGES_RECORD));
                }
                let get = |k: &str| fields.iter().find(|(f, _)| f == k).map(|(_, v)| px(v)).expect("checked above");
                vec![get("left")?, get("top")?, get("right")?, get("bottom")?]
            }
            _ => return Err(self.wrong(e, "one, two or four edge lengths")),
        };
        Ok(Some(match n.len() {
            1 => Edges::all(n[0]),
            2 => Edges::xy(n[0], n[1]),
            4 => Edges { left: n[0], top: n[1], right: n[2], bottom: n[3] },
            k => {
                return Err(Diag::new(
                    e.span,
                    format!("`{name}` takes one, two or four lengths, given {k}"),
                ));
            }
        }))
    }

    /// A pair, for `size = (40px, 40px)`.
    fn two_dims(&self, name: Prop) -> Result<Option<(Dim, Dim)>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        match &e.value {
            Value::Tuple(xs) if xs.len() == 2 => {
                let a = dim_of(&xs[0]).ok_or_else(|| self.wrong(e, "two lengths"))?;
                let b = dim_of(&xs[1]).ok_or_else(|| self.wrong(e, "two lengths"))?;
                Ok(Some((a, b)))
            }
            // `size = 40px` is a square, which is what every knob call site
            // means -- but a number is not automatically a length. `size = 40`
            // is the mistake this language exists to catch, and it used to
            // reach an `expect` here and take the process with it.
            Value::Num(v, u) => match dim_of(&e.value) {
                Some(d) => Ok(Some((d, d))),
                None => Err(self.wrong_unit(name, e.span, *v, *u)),
            },
            // Both left to the layout, which is what leaving it out means, so
            // that an `if` can leave it out in one arm.
            Value::Name(n) if &**n == "auto" => Ok(Some((Dim::Auto, Dim::Auto))),
            _ => Err(self.wrong(e, "two lengths")),
        }
    }

    // -- painting -----------------------------------------------------------

    /// The finish a property names: one drawn surface, whole.
    ///
    /// This is the only way to paint. A colour on its own says nothing about
    /// what it is for -- a hex is as good a lamp as it is a paint -- so it is
    /// not accepted here; it goes in a finish's `albedo` or `emission` field,
    /// which is where the language says which term it is.
    fn finish_of(&self, name: Prop) -> Result<Option<Finish>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        self.finish_value(&e.value, e.span, name.name()).map(Some)
    }

    /// The same, for a finish written somewhere other than a property of its
    /// own: inside a `border` or `stroke` tuple.
    pub fn finish_value(&self, v: &Value, span: Span, name: &str) -> Result<Finish, Diag> {
        match v {
            Value::Finish(f, _) => Ok(*f),
            Value::Record(fields) => self.finish_record(fields, span),
            Value::Colour(..) => Err(Diag::new(
                span,
                format!("`{name}` takes a finish, and this is a bare colour"),
            )
            .note(
                "a colour says nothing about what it is for; a finish says: \
                 `{ albedo = #3f3f3f }`, or `{ emission = #4fc3f7 * 6 }` for a light",
            )),
            _ => Err(Diag::new(span, format!("`{name}` takes a finish, found {}", v.kind()))),
        }
    }

    /// `{albedo:.. emission:.. material:..}`, any subset.
    ///
    /// Each field names one term of the light the surface returns, which is
    /// what decides how a colour written in it is read: `albedo` is reflectance and is held to the
    /// physical range, `emission` is the light itself and has no ceiling.
    fn finish_record(&self, fields: &[(String, Value)], span: Span) -> Result<Finish, Diag> {
        let mut f = Finish::NONE;
        for (key, value) in fields {
            match key.as_str() {
                "albedo" => f.albedo = self.albedo_brush(value, span)?,
                "emission" => f.emission = self.colour_value(value, span, "emission")?,
                "material" => {
                    if let Some(m) = self.material_value(value, span)? {
                        f.material = m;
                    }
                }
                other => {
                    return Err(Diag::new(span, format!("a finish has no `{other}`"))
                        .did_you_mean(other, ["albedo", "emission", "material"])
                        .note("a finish is `albedo`, `emission` and `material`, in any order"));
                }
            }
        }
        self.check_pairing(&f, span);
        Ok(f)
    }

    /// Warn of a metal whose colour is darker than any metal's.
    ///
    /// A metal's colour is what it reflects specularly, and every real one
    /// reflects at least [`METAL_BASE_FLOOR`] of some channel, so a dark
    /// colour over a metallic material describes nothing that exists. It is
    /// only reported: the surface draws as written, since a dark metallic look
    /// has an honest spelling the author may not know yet.
    fn check_pairing(&self, f: &Finish, span: Span) {
        let m = self.materials.get(f.material);
        let colours = match f.albedo {
            Brush::Solid(c) => [c, c],
            Brush::Linear { from, to, .. } => [from, to],
        };
        if let Some(c) = colours.into_iter().find(|c| !is_plausible_pairing(*c, m)) {
            let [r, g, b, _] = c.to_srgb8();
            self.warn(
                Diag::warning(
                    span,
                    format!(
                        "#{:06x} is darker than any metal: a metal's colour is what it reflects, \
                         and none reflects less than {METAL_BASE_FLOOR}",
                        ((r as u32) << 16) | ((g as u32) << 8) | b as u32,
                    ),
                )
                .note(format!("`{}` is metallic", m.name))
                .note(
                    "a dark metallic look is a coating over the metal, which is a dielectric: \
                     `anodised_aluminium`, or a material of your own with `metallic = 0`",
                ),
            );
        }
    }

    /// What `albedo` paints: a colour, or `linear(angle, from, to)`, a
    /// gradient between two, each held to the physical range as one alone
    /// is. The angle is the direction the colour runs from `from` to `to`.
    pub(crate) fn albedo_brush(&self, v: &Value, span: Span) -> Result<Brush, Diag> {
        let Value::Call(tag, args) = v else { return Ok(Brush::Solid(self.albedo_value(v, span)?)) };
        let [angle, from, to] = &args[..] else {
            return Err(Diag::new(span, format!("`albedo` is a colour or `linear(angle, from, to)`, found `{tag}(…)` with {} arguments", args.len())));
        };
        if &**tag != "linear" {
            return Err(Diag::new(span, format!("`albedo` is a colour or `linear(angle, from, to)`, found `{tag}(…)`")));
        }
        let angle_deg = match angle {
            Value::Num(a, u) if u.is_angle() => u.to_degrees(*a),
            other => return Err(Diag::new(span, format!("a gradient's angle is an angle, `180deg`, found {}", other.described()))),
        };
        Ok(Brush::Linear { angle_deg, from: self.albedo_value(from, span)?, to: self.albedo_value(to, span)? })
    }

    /// A colour in the `albedo` field, held to the physical range.
    ///
    /// The range is not negotiable — a document that silently took `#ff8a65`
    /// as paint would fork the model — but enforcing it by refusing the frame
    /// costs the author the picture they were editing. So the value is pulled
    /// to the nearest reflectance that exists and the difference is reported,
    /// which keeps the model honest and the window live at the same time.
    fn albedo_value(&self, v: &Value, span: Span) -> Result<Color, Diag> {
        let c = self.colour_value(v, span, "albedo")?;
        let (a, bad) = Albedo::coerced(c);
        if let Some(bad) = bad {
            // The hex is only how the complaint names the colour.
            let [r, g, b, _] = c.to_srgb8();
            let hex = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
            self.warn(out_of_range(span, hex, bad).note(
                "`albedo` is reflectance; a light this bright goes in `emission`, \
                 where there is no ceiling",
            ));
        }
        Ok(a.color())
    }

    pub(crate) fn colour_value(&self, v: &Value, span: Span, field: &str) -> Result<Color, Diag> {
        match v {
            Value::Colour(c, _) => Ok(*c),
            Value::Finish(..) => Err(Diag::new(
                span,
                format!("`{field}` takes a colour, and this is a whole finish"),
            )
            .note("read the term you want off it: `theme.knob_surface.albedo`")),
            _ => Err(Diag::new(span, format!("`{field}` takes a colour, found {}", v.kind()))),
        }
    }

    // -- surface ----------------------------------------------------------

    /// The same, for a material named somewhere other than a property of its
    /// own -- inside a finish literal, so far.
    ///
    /// Shared so that a name that misses the table is repaired and reported by
    /// the same words wherever it was written.
    pub fn material_value(&self, v: &Value, span: Span) -> Result<Option<MaterialId>, Diag> {
        match v {
            Value::Material(m) => Ok(Some(*m)),
            // A name that is bound to no material describes the wrong
            // surface, not a wrong document: the element still has a shape, a
            // colour and a place to be. Reporting it as absent rather than
            // substituting an id here is what keeps the fallback in one
            // place: the finish gets the material it would have had had
            // nobody typed anything.
            Value::Name(n) => {
                self.warn(no_material(span, n));
                Ok(None)
            }
            Value::Str(s) => Err(material_string(span, s.as_str())),
            _ => Err(Diag::new(span, format!("expected a material, found {}", v.kind()))),
        }
    }

    /// `none`, `spring(150ms)` or `spring(300ms, 0.3)`.
    ///
    /// A bounce of 0 arrives as fast as it can without passing its target,
    /// and one nearer 1 rings longer; 1 itself would ring for ever.
    fn motion_of(&self, name: Prop) -> Result<Option<Motion>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        let bad = || {
            Diag::new(e.span, crate::check::motion_forms(name.name()))
                .help("`spring(150ms)`, or `spring(300ms, 0.3)` to overshoot")
        };
        match &e.value {
            Value::Name(n) if &**n == "none" => Ok(Some(Motion::Still)),
            Value::Call(n, args) if &**n == "spring" && !args.is_empty() && args.len() <= 2 => {
                let duration = seconds("a spring's time", &args[0], e.span)?;
                if duration <= 0.0 {
                    return Err(Diag::new(e.span, "a spring takes longer than no time at all")
                        .help("`spring(150ms)`, or `none` to change at once"));
                }
                let bounce = match args.get(1) {
                    None => 0.0,
                    Some(Value::Num(b, Unit::None)) => *b,
                    Some(other) => return Err(argument(e.span, "a spring's bounce", "a number with no unit", other)),
                };
                if !(0.0..=Spring::MAX_BOUNCE).contains(&bounce) {
                    return Err(Diag::new(e.span, format!("a spring's bounce is from 0 to {}", Spring::MAX_BOUNCE))
                        .note("0 arrives without passing its target, and 1 would never settle"));
                }
                let spring = Spring::new(duration, bounce);
                Ok(Some(Motion::Spring(match self.animates()? {
                    Some(a) => spring.animating(a),
                    None => spring,
                })))
            }
            _ => Err(bad()),
        }
    }

    /// `animates = [elevation, finish]`: which of the groups the spring
    /// beside it moves, `layout`, `shape`, `elevation`, `dim` and `finish`.
    /// The rest change at once.
    fn animates(&self) -> Result<Option<Animates>, Diag> {
        let Some(e) = self.find(Prop::Animates) else { return Ok(None) };
        let names = || Animates::NAMED.iter().map(|(n, _)| *n);
        let words = names().collect::<Vec<_>>().join(", ");
        let Value::List(items) = &e.value else {
            return Err(Diag::new(e.span, format!("`animates` is a list of what the spring moves: {words}"))
                .help("`animates = [elevation, finish]`"));
        };
        let mut out = Animates::NONE;
        for item in items.iter() {
            let found = match item {
                Value::Name(n) => Animates::NAMED.iter().find(|(name, _)| **name == **n),
                _ => None,
            };
            let Some((_, a)) = found else {
                let said = match item {
                    Value::Name(n) => format!("`{n}`"),
                    other => other.kind().to_string(),
                };
                return Err(Diag::new(e.span, format!("a spring moves {words}, and not {said}")).did_you_mean(
                    match item {
                        Value::Name(n) => n,
                        _ => "",
                    },
                    names(),
                ));
            };
            out = out.union(*a);
        }
        Ok(Some(out))
    }

    /// `flat`, `dome`, `dome(25deg)`, `bevel(2px)`, `groove(1px)`,
    /// `cylinder(horizontal)`, `cylinder(vertical, 25deg)`, or `edge` of one
    /// side or four.
    ///
    /// Sign lives on `elevation`, not here: a bevel with a negative elevation
    /// is a recess.
    fn profile_of(&self, name: Prop) -> Result<Option<Profile>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        let bad = || {
            Diag::new(
                e.span,
                crate::check::profile_forms(&name.to_string()),
            )
            .note("the sign lives on `elevation`: a bevel with a negative elevation is a recess")
        };
        match &e.value {
            Value::Name(n) => match &**n {
                "flat" => Ok(Some(Profile::Flat)),
                "dome" => Ok(Some(Profile::Dome(None))),
                _ => Err(bad()),
            },
            Value::Call(_, args) if args.is_empty() => Err(bad()),
            // More arguments than a form takes are refused as the check pass
            // refuses them, in its words, rather than left unread.
            Value::Call(n, args) if args.len() > profile_arity(n) => Err(crate::check::too_many(n, args.len(), profile_arity(n), e.span, name.name())),
            // A dome's argument is an angle and everything else's is a length,
            // which is the one place two profiles want different units. The
            // name is read first so each is told about its own.
            Value::Call(n, args) => match &**n {
                "dome" => Ok(Some(Profile::Dome(Some(rim_angle(e.span, "dome", "dome(25deg)", &args[0])?)))),
                "cylinder" => {
                    // A setting, which a string of its text is as well as its
                    // name, as every setting's reader takes it.
                    let axis = match &args[0] {
                        Value::Name(a) if &**a == "horizontal" => Axis::Horizontal,
                        Value::Name(a) if &**a == "vertical" => Axis::Vertical,
                        Value::Str(a) if a.as_str() == "horizontal" => Axis::Horizontal,
                        Value::Str(a) if a.as_str() == "vertical" => Axis::Vertical,
                        other => {
                            return Err(argument(e.span, "a cylinder's axis", "one of horizontal, vertical", other)
                                .help("`cylinder(horizontal)` or `cylinder(vertical, 25deg)`"));
                        }
                    };
                    let rim = match args.get(1) {
                        Some(v) => Some(rim_angle(e.span, "cylinder", "cylinder(horizontal, 25deg)", v)?),
                        None => None,
                    };
                    Ok(Some(Profile::Cylinder(axis, rim)))
                }
                "edge" => {
                    let side = |v: &Value| edge_side(e.span, v);
                    let sides = match &args[..] {
                        [all] => [side(all)?; 4],
                        [t, r, b, l] => [side(t)?, side(r)?, side(b)?, side(l)?],
                        _ => {
                            return Err(Diag::new(
                                e.span,
                                format!("`edge` takes one side or four, given {}", args.len()),
                            )
                            .note("four are top, right, bottom and left; one is all four"));
                        }
                    };
                    Ok(Some(Profile::Edge(sides)))
                }
                // The ramp is a length, so it writes `px` like every other.
                "bevel" | "groove" => {
                    let w = match &args[0] {
                        Value::Num(v, Unit::Px) => *v,
                        other => {
                            return Err(argument(e.span, "a profile's width", "a length", other)
                                .help(format!("a width is written `{n}(2px)`")));
                        }
                    };
                    Ok(Some(if &**n == "bevel" { Profile::Bevel(w) } else { Profile::Groove(w) }))
                }
                _ => Err(bad()),
            },
            _ => Err(bad()),
        }
    }

    // -- semantics --------------------------------------------------------

    fn identifier(&self, name: Prop) -> Result<Option<Id>, Diag> {
        let Some(e) = self.find(name) else { return Ok(None) };
        match scoped_id(&e.value, self.prefix(), self.this) {
            Some(id) => Ok(Some(id)),
            None => Err(match id_parts(&e.value) {
                Err(Some(m)) => Diag::new(e.span, m),
                _ => self.wrong(e, AN_ID),
            }),
        }
    }


    /// `carve = { by = knob, gap = 2px }`, or a list of them: other nodes'
    /// outlines to cut out of this one's. `gap` and `fillet` are lengths,
    /// zero if not written, and `edge` one side of an `edge` profile, laid
    /// along the cut.
    ///
    /// Whether a node has the id named is not known until the whole scene is
    /// built, and is the document's to say.
    pub fn carves(&self, name: Prop) -> Result<Vec<Carve>, Diag> {
        let Some(e) = self.find(name) else { return Ok(Vec::new()) };
        let span = e.span;
        let one = |v: &Value| -> Result<Carve, Diag> {
            const FIELDS: [&str; 4] = ["by", "gap", "edge", "fillet"];
            let Value::Record(fields) = v else {
                return Err(argument(span, "a carve", "a record", v).help("`carve = { by = knob, gap = 2px }`"));
            };
            let (mut by, mut gap, mut edge, mut fillet) = (None, 0.0, None, 0.0);
            let length = |key: &str, value: &Value| match value {
                Value::Num(x, Unit::Px) if *x >= 0.0 => Ok(*x),
                Value::Num(_, Unit::Px) => Err(Diag::new(span, format!("a carve's `{key}` is not negative"))),
                other => Err(argument(span, &format!("a carve's `{key}`"), "a length", other)),
            };
            for (key, value) in fields.iter() {
                match key.as_str() {
                    "by" => {
                        by = Some(scoped_id(value, self.prefix(), self.this).ok_or_else(|| {
                            argument(span, "a carve's `by`", "the id of the node to cut out", value)
                        })?);
                    }
                    "gap" => gap = length(key, value)?,
                    "fillet" => fillet = length(key, value)?,
                    "edge" => edge = edge_side(span, value)?,
                    other => {
                        return Err(Diag::new(span, format!("a carve has no `{other}`"))
                            .did_you_mean(other, FIELDS)
                            .note("a carve is `by`, and an optional `gap`, `edge` and `fillet`"));
                    }
                }
            }
            let by = by.ok_or_else(|| {
                Diag::new(span, "a carve needs a `by`").note("`by` is the id of the node whose outline is cut out")
            })?;
            Ok(Carve { by, gap, edge, fillet })
        };
        match &e.value {
            Value::List(xs) if xs.len() > MAX_CARVES => Err(Diag::new(span, format!("a box has {} carves, and the most is {MAX_CARVES}", xs.len()))),
            Value::List(xs) => xs.iter().map(one).collect(),
            v => Ok(vec![one(v)?]),
        }
    }

    /// `travel = vertical(200px)` / `travel = horizontal(own)` /
    /// `travel = vertical(own - 48px)`, plus `wheel`.
    ///
    /// Declared rather than inferred from the role, which is what lets a
    /// hand-assembled control announce itself correctly and still have a feel
    /// of its own.
    pub fn control(&self) -> Result<Control, Diag> {
        let travel = match self.find(Prop::Travel) {
            None => Travel::None,
            Some(e) => {
                let bad = || {
                    Diag::new(
                        e.span,
                        "`travel` is vertical(distance) or horizontal(distance)".to_string(),
                    )
                    .note("the distance is a length, or `own` for the control's own size, or `own` less a length")
                };
                let Value::Call(axis, args) = &e.value else { return Err(bad()) };
                // More than the one argument a travel takes is refused as the
                // check pass refuses it, rather than left unread.
                if args.len() > 1 {
                    return Err(crate::check::too_many(axis, args.len(), 1, e.span, "travel"));
                }
                let extent = match args.first() {
                    Some(v) => extent_of(v, e.span)?,
                    None => return Err(bad()),
                };
                match &**axis {
                    "vertical" => Travel::Vertical(extent),
                    "horizontal" => Travel::Horizontal(extent),
                    _ => return Err(bad()),
                }
            }
        };
        Ok(Control { travel, wheel: self.ratio(Prop::Wheel), stroke: self.flag(Prop::Strokable) })
    }

    // -- enumerations -----------------------------------------------------

    // -- settings ----------------------------------------------------------
    //
    // The closed sets live in the schema, so these turn the matched name into
    // what it means and nothing else. Which names are legal, and the "has no
    // setting" error that lists them, are `Want::OneOf`'s.

    pub fn align(&self, name: Prop) -> Align {
        align_of(self.setting(name))
    }

    /// An alignment, if one is written and reads.
    pub fn opt_align(&self, name: Prop) -> Option<Align> {
        self.opt_setting(name).map(align_of)
    }

    pub fn justify(&self, name: Prop) -> Justify {
        match self.setting(name) {
            "start" => Justify::Start,
            "center" => Justify::Center,
            "end" => Justify::End,
            "space_between" => Justify::SpaceBetween,
            other => unreachable!("`{other}` passed `Want::OneOf(JUSTIFIES)`"),
        }
    }

    pub fn text_align(&self, name: Prop) -> TextAlign {
        match self.setting(name) {
            "left" => TextAlign::Left,
            "center" => TextAlign::Center,
            "right" => TextAlign::Right,
            other => unreachable!("`{other}` passed `Want::OneOf(TEXT_ALIGNS)`"),
        }
    }

    /// `None` where the document did not say, so the caller decides.
    pub fn opt_overflow(&self, name: Prop) -> Option<Overflow> {
        self.opt_setting(name).map(|v| match v {
            "clip" => Overflow::Clip,
            "elide" => Overflow::Elide,
            other => unreachable!("`{other}` passed `Want::OneOf(OVERFLOWS)`"),
        })
    }

    pub fn face(&self, name: Prop) -> Face {
        match self.setting(name) {
            "sans" => Face::Sans,
            "mono" => Face::Mono,
            "emoji" => Face::Emoji,
            other => unreachable!("`{other}` passed `Want::OneOf(FACES)`"),
        }
    }

    pub fn valign(&self, name: Prop) -> TextValign {
        match self.setting(name) {
            "top" => TextValign::Top,
            "center" => TextValign::Center,
            "bottom" => TextValign::Bottom,
            other => unreachable!("`{other}` passed `Want::OneOf(VALIGNS)`"),
        }
    }

    /// How an element comes and goes, if it says; `None` is as its parent
    /// does.
    pub fn opt_appear(&self, name: Prop) -> Option<Appear> {
        self.expect(name, |r| match r {
            Read::Setting("none") => Some(Appear::None),
            Read::Setting("fade") => Some(Appear::Fade),
            Read::Setting("rise") => Some(Appear::Rise),
            Read::Setting("grow") => Some(Appear::Grow),
            Read::Setting(other) => unreachable!("`{other}` passed `Want::OneOf(APPEARS)`"),
            _ => None,
        })
    }

    pub fn cap(&self, name: Prop) -> LineCap {
        match self.setting(name) {
            "butt" => LineCap::Butt,
            "round" => LineCap::Round,
            "square" => LineCap::Square,
            other => unreachable!("`{other}` passed `Want::OneOf(CAPS)`"),
        }
    }

    pub fn cursor(&self, name: Prop) -> Cursor {
        match self.setting(name) {
            "arrow" => Cursor::Arrow,
            "pointer" => Cursor::Pointer,
            "text" => Cursor::Text,
            "resize_x" => Cursor::ResizeX,
            "resize_y" => Cursor::ResizeY,
            other => unreachable!("`{other}` passed `Want::OneOf(CURSORS)`"),
        }
    }

    pub fn role(&self, name: Prop) -> Role {
        match self.setting(name) {
            "none" => Role::None,
            "group" => Role::Group,
            "label" => Role::Label,
            "button" => Role::Button,
            "knob" => Role::Knob,
            "slider" => Role::Slider,
            "meter" => Role::Meter,
            "checkbox" => Role::Checkbox,
            "text_field" => Role::TextField,
            "scroll_area" => Role::ScrollArea,
            "list" => Role::List,
            "list_item" => Role::ListItem,
            other => unreachable!("`{other}` passed `Want::OneOf(ROLES)`"),
        }
    }

    fn values(&self, name: Prop) -> Result<Option<Vec<Value>>, Diag> {
        match self.find(name) {
            None => Ok(None),
            Some(e) => match &e.value {
                Value::List(xs) => Ok(Some(xs.to_vec())),
                _ => Err(self.wrong(e, "a list")),
            },
        }
    }
}

/// A length, which writes its unit: `200px`, or `50pct` of the parent; or
/// `auto`, which is what leaving it out means, for the arm of an `if` that
/// wants the layout to decide.
fn dim_of(v: &Value) -> Option<Dim> {
    match v {
        Value::Name(n) if &**n == "auto" => Some(Dim::Auto),
        Value::Num(x, Unit::Pct) => Some(Dim::Pct(x / 100.0)),
        Value::Num(x, Unit::Px) => Some(Dim::Px(*x)),
        _ => None,
    }
}

/// How to describe the unit a number was written with, in a complaint.
/// A number's unit, in the words `check::Ty::describe` uses for it.
/// The angle a dome's or a cylinder's rim meets its plane at.
///
/// Zero is flat and a right angle is the wall the profile with no angle
/// already is, so the open interval is the whole of what this can mean.
/// A time in seconds, in the sentence `check::satisfies` uses.
fn seconds(subject: &str, v: &Value, span: Span) -> Result<f32, Diag> {
    match v {
        Value::Num(x, u) if u.is_time() => Ok(u.to_seconds(*x)),
        other => Err(Diag::new(span, format!("{subject} is a time, and this is {}", other.described()))
            .about(other.described())
            .help("a time is written `150ms` or `0.15s`")),
    }
}

/// An argument of a tagged value that is not what it should be.
///
/// The reader has the call's value and not its arguments' spans, so the
/// complaint is at the call, in the sentence `check::tagged` uses there: the
/// two count as one.
fn argument(span: Span, subject: &str, wanted: &str, v: &Value) -> Diag {
    Diag::new(span, format!("{subject} is {wanted}, and this is {}", v.described())).about(v.described())
}

/// How many arguments a profile's form takes at most; any for a name that
/// is no form, which is refused for that.
fn profile_arity(form: &str) -> usize {
    match form {
        "bevel" | "groove" | "dome" => 1,
        "cylinder" => 2,
        "edge" => 4,
        _ => usize::MAX,
    }
}

/// A travel's distance: a length, `own`, or what `own - 48px` evaluates
/// to.
pub(crate) fn extent_of(v: &Value, span: Span) -> Result<Extent, Diag> {
    match v {
        Value::Name(n) if &**n == "own" => Ok(Extent::Own),
        Value::Call(f, less) if &**f == "own" && let [Value::Num(v, Unit::Px)] = &**less => Ok(Extent::OwnLess(*v)),
        Value::Num(v, Unit::Px) => Ok(Extent::Px(*v)),
        other => Err(argument(span, "a travel's distance", "a length", other)
            .help("`travel = vertical(120px)`, or `vertical(own)` for the control's own size")),
    }
}

fn rim_angle(span: Span, what: &str, example: &str, v: &Value) -> Result<f32, Diag> {
    let a = match v {
        Value::Num(v, u) if u.is_angle() => u.to_radians(*v),
        other => return Err(argument(span, &format!("a {what}'s rim"), "an angle", other).help(format!("`{example}`"))),
    };
    if a <= 0.0 || a >= std::f32::consts::FRAC_PI_2 {
        return Err(Diag::new(span, format!("a {what}'s rim angle is between 0 and 90 degrees"))
            .note(format!("0 would be flat, and 90 is the wall that plain `{what}` already is")));
    }
    Ok(a)
}

/// One side of an `edge` profile: `none`, or a record of `cove`, `round`,
/// `meet`, and optionally `angle`, if the halves do not meet vertically, and
/// `plateau_radius`.
pub(crate) fn edge_side(span: Span, v: &Value) -> Result<Option<Edge>, Diag> {
    const FIELDS: [&str; 5] = ["cove", "round", "meet", "angle", "plateau_radius"];
    let fields = match v {
        Value::Name(n) if &**n == "none" => return Ok(None),
        Value::Record(fields) => fields,
        other => {
            return Err(argument(span, "a side of an edge", "a record or `none`", other)
                .help("`edge({ cove = 2px, round = 4px, meet = 30pct })`"));
        }
    };
    let measure = |key: &str, v: &Value| match v {
        Value::Num(x, Unit::Px) if *x >= 0.0 => Ok(Measure::Px(*x)),
        Value::Num(x, Unit::Pct) if *x >= 0.0 => Ok(Measure::Pct(x / 100.0)),
        Value::Num(_, Unit::Px | Unit::Pct) => Err(Diag::new(span, format!("an edge's `{key}` is not negative"))
            .note("the sign lives on `elevation`: a negative one sinks the whole shape")),
        other => Err(argument(span, &format!("an edge's `{key}`"), "a length or a percentage", other)),
    };
    let (mut cove, mut round, mut meet, mut angle) = (None, None, None, None);
    let mut plateau_radius = 0.0;
    for (key, value) in fields.iter() {
        match key.as_str() {
            "cove" => cove = Some(measure(key, value)?),
            "round" => round = Some(measure(key, value)?),
            "meet" => meet = Some(measure(key, value)?),
            "angle" => angle = Some(match value {
                Value::Num(v, u) if u.is_angle() => {
                    let a = u.to_radians(*v);
                    if a <= 0.0 || a >= std::f32::consts::FRAC_PI_2 {
                        return Err(Diag::new(span, "an edge's angle is between 0 and 90 degrees")
                            .note("0 would be flat, and 90 is the vertical meeting that leaving `angle` out already is"));
                    }
                    a
                }
                other => return Err(argument(span, "an edge's `angle`", "an angle", other)),
            }),
            // Pixels only: a corner's radius is written `px` wherever one is.
            "plateau_radius" => {
                plateau_radius = match value {
                    Value::Num(x, Unit::Px) if *x >= 0.0 => *x,
                    Value::Num(_, Unit::Px) => {
                        return Err(Diag::new(span, "an edge's `plateau_radius` is not negative"));
                    }
                    other => {
                        return Err(argument(span, "an edge's `plateau_radius`", "a length", other)
                            .help("a radius is written `6px`"));
                    }
                }
            }
            other => {
                return Err(Diag::new(span, format!("an edge has no `{other}`"))
                    .did_you_mean(other, FIELDS)
                    .note("an edge is `cove`, `round`, `meet`, and an optional `angle` and `plateau_radius`"));
            }
        }
    }
    let missing = |key: &str| {
        Diag::new(span, format!("an edge needs a `{key}`"))
            .note("an edge is `cove`, `round`, `meet`, and an optional `angle` and `plateau_radius`")
            .help("`{ cove = 2px, round = 4px, meet = 30pct }`")
    };
    let cove = cove.ok_or_else(|| missing("cove"))?;
    let round = round.ok_or_else(|| missing("round"))?;
    let meet = meet.ok_or_else(|| missing("meet"))?;
    let zero = |m: Measure| matches!(m, Measure::Px(0.0) | Measure::Pct(0.0));
    if zero(cove) && !zero(meet) {
        return Err(Diag::new(span, "an edge with no `cove` meets at the plane")
            .note("with `cove = 0px` there is no cove to rise to `meet`, so `meet` is 0")
            .help("`{ cove = 0px, round = 100pct, meet = 0pct }` is a dome"));
    }
    Ok(Some(Edge { cove, round, meet, angle, plateau_radius }))
}

fn written_as(u: Unit) -> String {
    match u {
        Unit::None => "a bare number".to_string(),
        other => format!("a number in {}", other.as_str()),
    }
}

/// What `self` names as an id where it is written.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum This {
    /// In the document itself, which is no instance: the name `self`, as
    /// any other name would be.
    #[default]
    Root,
    /// In an instance written without an `id`, where it names nothing.
    Unnamed,
    /// In an instance: the instance's own id, as its caller names it.
    Id(Id),
}

/// The id `v` names inside the instance at `prefix`, if it names one.
///
/// `self` is the instance's own id, so that a component's one control is
/// pressed as the instance, and moving a control into a component changes
/// nothing a host or a test addresses it by.
pub fn scoped_id(v: &Value, prefix: &str, this: This) -> Option<Id> {
    match v {
        Value::Name(n) if &**n == "self" => match this {
            This::Root => Some(Id::new(&format!("{prefix}self"))),
            This::Unnamed => None,
            This::Id(id) => Some(id),
        },
        _ => {
            let (n, i) = id_parts(v).ok()?;
            let id = Id::new(&format!("{prefix}{n}"));
            Some(match i {
                Some(i) => id.indexed(i),
                None => id,
            })
        }
    }
}

/// What a `Want::Ident` position is said to take.
pub const AN_ID: &str = "a name, or a name and an index";

/// An id's name and its index if it has one: `cell`, `"cell"` or `(cell, i)`.
///
/// What is wrong with an index, when one is the only thing wrong, or nothing
/// for what is no id at all.
pub fn id_parts(v: &Value) -> Result<(&str, Option<usize>), Option<String>> {
    fn name(n: &Value) -> Option<&str> {
        match n {
            Value::Name(n) => Some(n),
            Value::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    match v {
        Value::Tuple(xs) => match &xs[..] {
            [n, i] => {
                let n = name(n).ok_or(None)?;
                Ok((n, Some(crate::env::element_number(i).map_err(Some)?)))
            }
            _ => Err(None),
        },
        n => Ok((name(n).ok_or(None)?, None)),
    }
}

/// An id as it is written in a path, `board` or `cells[3]`, or what is
/// wrong with it as an id, said of `subject`.
pub fn id_text(v: &Value, subject: &str) -> Result<String, String> {
    match id_parts(v) {
        Ok((n, Some(i))) => Ok(format!("{n}[{i}]")),
        Ok((n, None)) => Ok(n.to_string()),
        Err(Some(m)) => Err(m),
        Err(None) => Err(format!("{subject} is {AN_ID}, found {}", v.kind())),
    }
}

fn align_of(setting: &str) -> Align {
    match setting {
        "stretch" => Align::Stretch,
        "start" => Align::Start,
        "center" => Align::Center,
        "end" => Align::End,
        other => unreachable!("`{other}` passed `Want::OneOf(ALIGNS)`"),
    }
}

/// That a finish names a material none in scope is called: said by the
/// check pass and by the reader in the same words, at the same span, so that
/// they are one complaint. The check pass, which knows what is in scope, adds
/// what is.
pub(crate) fn no_material(span: Span, text: &str) -> Diag {
    Diag::warning(span, format!("no material named `{text}`"))
        .note("shading it as though no `material` were given, so the rest of the scene still shows")
}

/// That a material was written as a string, which names nothing: a
/// material's name is a binding, resolved where it is written.
pub(crate) fn material_string(span: Span, text: &str) -> Diag {
    Diag::new(span, "a material is named, not written as a string")
        .about("a string")
        .help(format!("write it bare: `material = {text}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The prelude's table, which is what a document's properties read.
    fn standard_materials() -> MaterialTable {
        crate::Document::parse("t.fui", "scene { size = (1px, 1px) }")
            .unwrap_or_else(|e| panic!("{e}"))
            .materials()
            .clone()
    }

    fn props(entries: Vec<(&str, Value)>) -> Props {
        let entries = entries
            .into_iter()
            .filter_map(|(n, v)| Some(Entry { prop: Prop::from_name(n)?, value: v, span: Span::default() }))
            .collect();
        Props::new("stack", Span::default(), entries, Rc::new(standard_materials()))
    }

    #[test]
    fn a_percentage_is_a_fraction_of_the_parent() {
        let p = props(vec![("w", Value::Num(50.0, Unit::Pct)), ("h", Value::Num(40.0, Unit::Px))]);
        assert_eq!(p.opt_dim(Prop::W), Some(Dim::Pct(0.5)));
        assert_eq!(p.opt_dim(Prop::H), Some(Dim::Px(40.0)));
    }

    #[test]
    fn a_bare_number_in_a_length_position_is_refused() {
        let p = props(vec![("w", Value::num(200.0))]);
        assert_eq!(p.opt_dim(Prop::W), None, "a bare number is not a length");
        let ws = p.take_warnings();
        assert!(ws[0].message.contains("is a length"), "{:?}", ws[0].message);
    }

    #[test]
    fn edges_take_one_two_or_four() {
        let px = |v: f32| Value::Num(v, Unit::Px);
        let one = props(vec![("padding", px(6.0))]);
        assert_eq!(one.opt_edges(Prop::Padding), Some(Edges::all(6.0)));
        let two = props(vec![(
            "padding",
            Value::Tuple(std::sync::Arc::from(vec![px(8.0), px(4.0)])),
        )]);
        assert_eq!(two.opt_edges(Prop::Padding), Some(Edges::xy(8.0, 4.0)));
        let three = props(vec![(
            "pin",
            Value::Tuple(std::sync::Arc::from(vec![px(1.0), px(2.0), px(3.0)])),
        )]);
        assert_eq!(three.opt_edges(Prop::Pin), None, "three is not one, two or four");
        assert!(!three.take_warnings().is_empty());
        let bare = props(vec![("padding", Value::num(6.0))]);
        assert_eq!(bare.opt_edges(Prop::Padding), None, "a bare number is not a length");
        assert!(!bare.take_warnings().is_empty());
    }

    /// A finish literal, as the parser would hand one over.
    fn finish(fields: Vec<(&str, Value)>) -> Value {
        Value::Record(std::sync::Arc::from(
            fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<Vec<_>>(),
        ))
    }

    fn colour(hex: u32) -> Value {
        Value::colour(Color::hex(hex))
    }

    #[test]
    fn an_albedo_field_corrects_a_colour_that_is_not_paint_and_says_so() {
        // What comes back is a real reflectance, not the literal that was
        // written. The difference from refusing it is that the author is told
        // and still has a picture.
        let p = props(vec![("finish", finish(vec![("albedo", colour(0xff8a65))]))]);
        let c = p.opt_finish(Prop::Finish).expect("a repaired finish").solid();
        let max = c.r.max(c.g).max(c.b);
        assert!(max <= ALBEDO_CEILING, "{max} reached the caller");
        let ws = p.take_warnings();
        assert_eq!(ws.len(), 1, "{ws:?}");
        assert!(ws[0].message.contains("more than fell on it"), "{}", ws[0].message);
        assert!(ws[0].notes.iter().any(|n| n.contains("emission")), "{:?}", ws[0].notes);

        let ok = props(vec![("finish", finish(vec![("albedo", colour(0x3f3f3f))]))]);
        assert!(ok.opt_finish(Prop::Finish).is_some());
        assert!(ok.take_warnings().is_empty());
    }

    #[test]
    fn an_emission_field_has_no_ceiling_because_a_light_is_not_paint() {
        // The same colour, in the other field, is a lamp and passes untouched.
        let p = props(vec![("finish", finish(vec![("emission", colour(0xff8a65))]))]);
        let f = p.opt_finish(Prop::Finish).unwrap();
        assert!(f.emits());
        assert!(p.take_warnings().is_empty(), "a light was held to the paint ceiling");
    }

    #[test]
    fn a_black_albedo_is_a_surface_and_not_a_complaint() {
        // Piano black. The renderer already shades it -- a dielectric's
        // specular does not scale with the base colour -- so the only thing
        // that ever stood in the way was this check.
        let p = props(vec![("finish", finish(vec![("albedo", colour(0x000000))]))]);
        assert_eq!(p.opt_finish(Prop::Finish).unwrap().solid().r, 0.0);
        assert!(p.take_warnings().is_empty());
    }

    #[test]
    fn a_bare_colour_is_not_a_finish_and_the_error_says_what_one_is() {
        // The rule the whole colour model rests on: a colour says nothing
        // about what it is for, so it cannot paint on its own.
        let p = props(vec![("finish", colour(0x3f3f3f))]);
        assert_eq!(p.opt_finish(Prop::Finish), None);
        let ws = p.take_warnings();
        let d = &ws[0];
        assert!(d.message.contains("bare colour"), "{}", d.message);
        assert!(d.notes.iter().any(|n| n.contains("albedo = ")), "{:?}", d.notes);
    }

    #[test]
    fn a_finish_field_that_is_not_one_of_the_three_says_which_are() {
        let p = props(vec![("finish", finish(vec![("glow", colour(0x4fc3f7))]))]);
        assert_eq!(p.opt_finish(Prop::Finish), None);
        let ws = p.take_warnings();
        let d = &ws[0];
        assert!(d.message.contains("a finish has no `glow`"), "{}", d.message);
    }

    #[test]
    fn profiles_and_their_widths() {
        // One bag per case: a property is read by the name the schema knows
        // it by, so `profile` is the only name a profile can be written under.
        let of = |v: Value| props(vec![("profile", v)]).opt_profile(Prop::Profile);
        let call = |n: &str, arg: Value| Value::Call(n.into(), std::sync::Arc::from(vec![arg]));

        assert_eq!(of(Value::Name("dome".into())), Some(Profile::Dome(None)));
        assert_eq!(of(call("bevel", Value::Num(2.0, Unit::Px))), Some(Profile::Bevel(2.0)));

        // A dome's argument is an angle, in whichever unit it was written.
        let Some(Profile::Dome(Some(a))) = of(call("dome", Value::Num(30.0, Unit::Deg))) else {
            panic!("`dome(30deg)` is a capped dome");
        };
        assert!((a - std::f32::consts::FRAC_PI_6).abs() < 1e-5, "{a}");
        assert_eq!(
            of(call("dome", Value::Num(0.5, Unit::Rad))),
            Some(Profile::Dome(Some(0.5)))
        );
        // A length is the other profiles' unit, and a right angle is the wall
        // that plain `dome` already is.
        assert_eq!(of(call("dome", Value::Num(30.0, Unit::Px))), None);
        assert_eq!(of(call("dome", Value::Num(90.0, Unit::Deg))), None);
        assert_eq!(of(call("dome", Value::Num(0.0, Unit::Deg))), None);
        assert_eq!(
            of(call("groove", Value::Num(1.0, Unit::Px))),
            Some(Profile::Groove(1.0))
        );
        // A cylinder's argument is the way its axis runs, and then perhaps
        // its rim angle.
        assert_eq!(
            of(call("cylinder", Value::Name("horizontal".into()))),
            Some(Profile::Cylinder(Axis::Horizontal, None))
        );
        assert_eq!(
            of(call("cylinder", Value::Name("vertical".into()))),
            Some(Profile::Cylinder(Axis::Vertical, None))
        );
        let two = |a: Value, b: Value| Value::Call("cylinder".into(), std::sync::Arc::from(vec![a, b]));
        assert_eq!(
            of(two(Value::Name("vertical".into()), Value::Num(30.0, Unit::Deg))),
            Some(Profile::Cylinder(Axis::Vertical, Some(std::f32::consts::FRAC_PI_6)))
        );
        assert_eq!(of(two(Value::Name("vertical".into()), Value::Num(30.0, Unit::Px))), None);
        assert_eq!(of(two(Value::Name("vertical".into()), Value::Num(90.0, Unit::Deg))), None);
        assert_eq!(of(call("cylinder", Value::Name("sideways".into()))), None);
        assert_eq!(of(call("cylinder", Value::Num(2.0, Unit::Px))), None);
        // Not a profile, and a width with no unit.
        assert!(of(Value::Name("domed".into())).is_none());
        assert!(of(call("bevel", Value::num(2.0))).is_none());
    }

    #[test]
    fn travel_is_declared_with_an_axis_and_a_distance() {
        let p = props(vec![
            ("travel", Value::Call("vertical".into(), std::sync::Arc::from(vec![Value::Num(120.0, Unit::Px)]))),
            ("wheel", Value::num(0.02)),
        ]);
        let c = p.control().unwrap();
        assert_eq!(c.travel, Travel::Vertical(Extent::Px(120.0)));
        assert_eq!(c.wheel, 0.02);

        let own = props(vec![(
            "travel",
            Value::Call("horizontal".into(), std::sync::Arc::from(vec![Value::Name("own".into())])),
        )]);
        assert_eq!(own.control().unwrap().travel, Travel::Horizontal(Extent::Own));
    }

    #[test]
    fn a_control_with_no_travel_is_not_driveable() {
        assert_eq!(props(vec![]).control().unwrap(), Control::NONE);
    }

    #[test]
    fn an_unknown_material_falls_back() {
        // A material is a finish's field rather than an element's property,
        // so it is read the way a finish reads it. A name bound to none
        // reaches the reader as itself, and what is in scope is the check
        // pass's to say.
        let p = props(vec![]);
        let got = p.material_value(&Value::Name("mat-plastic".into()), Span::default());
        assert_eq!(got.unwrap(), None, "a typo should not pick a surface");
        let ws = p.take_warnings();
        assert_eq!(ws.len(), 1, "{ws:?}");
        assert_eq!(ws[0].message, "no material named `mat-plastic`");
    }

    #[test]
    fn a_material_written_as_a_string_names_nothing() {
        let p = props(vec![]);
        let e = p.material_value(&Value::Str("lens".into()), Span::default()).unwrap_err();
        assert!(e.helps.iter().any(|h| h.contains("`material = lens`")), "{e:?}");
    }

    #[test]
    fn a_material_that_is_not_a_name_at_all_is_still_an_error() {
        // A typo has an obvious repair and a number in a material position does
        // not; guessing at one would be inventing a document.
        let p = props(vec![]);
        assert!(p.material_value(&Value::num(4.0), Span::default()).is_err());
    }

    #[test]
    fn a_leftover_property_is_the_error_a_document_makes_most_often() {
        let p = props(vec![("w", Value::num(4.0)), ("unit", Value::Str("ms".into()))]);
        let _ = p.opt_dim(Prop::W);
        // A name the element does not have is the check pass's complaint now,
        // made at load rather than when the element is built.
        let ws = p.take_warnings();
        assert!(ws.iter().any(|d| d.message.contains("is a length")), "{ws:?}");
    }

    #[test]
    fn a_property_the_element_has_is_not_a_leftover() {
        // Whether anything read it is no longer the question: `radius` on an
        // unpainted `stack` is a property a `stack` has.
        let p = props(vec![("w", Value::num(4.0)), ("radius", Value::num(4.0))]);
        assert!(p.take_warnings().is_empty());
    }
}

