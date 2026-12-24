//! Literals as a tool that rewrites one in place reads and writes them.
//!
//! An editor that changes a literal changes its text, and the document is
//! read again from that text, so what the editor writes must read back as
//! the literal it meant: the same kind, the same unit, the same value.
//! [`Literal::read`] reads a literal with the language's own parser, and
//! [`Literal::write`] writes one so that `read` gives it back exactly, which
//! the tests hold of every kind.

use rmx::rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::sync::Arc;

use fairlightui_core::source::{Derived, Field, GrainSource, How, MaterialSource, Outline, Site, UseOf};

use crate::ast::{Expr, ExprKind};
use crate::check::form_wants;
use crate::env::{colour_function, measured_args};
use crate::check::{Ty, UnitOf};
use crate::parse::{parse_expr, parse_type};
use crate::replay;
use crate::schema::{self, Want};
use crate::unit::Unit;

/// A literal, of each kind the language writes one in.
#[derive(Clone, PartialEq, Debug)]
pub enum Literal {
    /// Digits with no point, no exponent and no unit.
    Int(i64),
    /// A number with a point, an exponent or a unit.
    Num(f32, Unit),
    /// `#rrggbb`.
    Colour(u32),
    Bool(bool),
    /// A string with no holes.
    Str(String),
}

impl Literal {
    /// The literal `text` is.
    ///
    /// Panics when it is not one: a site an explanation calls a literal is.
    pub fn read(text: &str) -> Literal {
        let e = parse_expr(text).unwrap_or_else(|d| panic!("`{text}` is not a literal: {}", d.message));
        Literal::of(e).unwrap_or_else(|e| panic!("`{text}` is not a literal: {:?}", e.kind))
    }

    /// The literal `e` is, or `e` back where it is none.
    ///
    /// A number in `sp` is parsed as the product it means, which is a
    /// literal all the same: known by its two parts spanning the whole of
    /// it, which no product written out does.
    fn of(e: Expr) -> Result<Literal, Expr> {
        Ok(match e.kind {
            ExprKind::Int(n) => Literal::Int(n),
            ExprKind::Num(v, u) => Literal::Num(v, u),
            ExprKind::Hex(h) => Literal::Colour(h),
            ExprKind::Bool(b) => Literal::Bool(b),
            ExprKind::Str { parts, holes } if holes.is_empty() => Literal::Str(parts[0].to_string()),
            ExprKind::Binary("*", ref px, ref scale)
                if let (ExprKind::Num(v, Unit::Px), ExprKind::Name(n)) = (&px.kind, &scale.kind)
                    && *n == "text_scale"
                    && px.span == e.span
                    && scale.span == e.span =>
            {
                Literal::Num(*v, Unit::Sp)
            }
            _ => return Err(e),
        })
    }

    /// The literal written as `like` was, where the language lets it be
    /// written more than one way: a colour in its case.
    ///
    /// A number is written as briefly as reads back as it, and a number
    /// with no unit keeps a point, so it does not read back as a whole one.
    pub fn write(&self, like: &str) -> String {
        match self {
            Literal::Int(n) => n.to_string(),
            Literal::Num(v, u) => {
                assert!(v.is_finite(), "{v} cannot be written");
                // `-0` reads back as nothing, which is what it is.
                let v = if *v == 0.0 { 0.0 } else { *v };
                // An `f32` is shown as the fewest digits that read back as
                // it, and never with an exponent.
                let digits = v.to_string();
                let point = if *u == Unit::None && !digits.contains('.') { ".0" } else { "" };
                format!("{digits}{point}{}", u.as_str())
            }
            Literal::Colour(h) => {
                assert!(*h <= 0xff_ffff, "#{h:x} is more than six digits");
                let text = format!("#{h:06x}");
                if like.chars().any(|c| c.is_ascii_uppercase()) { text.to_uppercase() } else { text }
            }
            Literal::Bool(b) => b.to_string(),
            Literal::Str(s) => {
                let mut out = String::from('"');
                for c in s.chars() {
                    match c {
                        '"' | '\\' | '{' | '}' => {
                            out.push('\\');
                            out.push(c);
                        }
                        '\n' => out.push_str("\\n"),
                        '\t' => out.push_str("\\t"),
                        c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            }
        }
    }

    /// How many places after the point `text`, a number, was written to:
    /// its digits after the point, and as many more as an exponent moves
    /// them, so `2.5e-4` is written to five.
    pub fn decimals(text: &str) -> usize {
        let text = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let (mantissa, exponent) = match text.split_once(['e', 'E']) {
            Some((m, e)) => (m, e.parse::<i64>().expect("an exponent is a whole number")),
            None => (text, 0),
        };
        let fraction = mantissa.split_once('.').map_or(0, |(_, f)| f.len() as i64);
        (fraction - exponent).max(0) as usize
    }
}

/// What the place a literal is written in takes, as far as an editor of it
/// needs to know: what to write there, and across what.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    /// A bare number from 0 to 1: a lightness, how much of a mix.
    Fraction,
    /// A number in this unit, of any size: a factor, a length, an angle.
    Number(Unit),
    /// A whole number: a count, a seed.
    Whole,
    Colour,
    Bool,
    /// One of these words, written where a word goes.
    Word(&'static [&'static str]),
    /// Nothing says: the literal takes what it was written as.
    Open,
}

/// What every literal the properties of `o` were made of is written for,
/// of every use of it they show: a literal bound to a name is written for
/// each place the name is used, and an edit of it must suit them all.
///
/// Two uses agree on what both take: a fraction and a factor on a
/// fraction. Any other two leave the literal [`Place::Open`]. A prop given
/// to an instance is held to the type its component declares it, and
/// inside the component to each place it is used.
///
/// A value read outside a property is held to what reads it too
/// ([`Outline::uses`]): an element-level `if`'s condition to true or false,
/// a `for`'s count to a whole number, a `lighting` field to what the rig
/// wants of it, and a name read where the frame built nothing, or a `for`'s
/// key, to what it is.
///
/// So is what is made where it is bound, read or not, since a scope that
/// cannot make it refuses: a palette's or a theme's entry to a finish, a
/// prop's default to the type declared, and a `let` that nothing else
/// reads as a factor, the widest place there is, so that it is still made.
/// A `let` something does read is held there, through the name, which
/// holds everything in it that could refuse.
pub fn placed(o: &Outline) -> Vec<(Site, Place)> {
    let parts = parts_in(o);
    let mut p = Placing { walked: HashSet::with_capacity_and_hasher(parts, Default::default()), ..Placing::default() };
    let mut declared_as: HashMap<&str, At> = HashMap::default();
    for w in &o.written {
        let table = match w.component {
            Some(_) => None,
            None => Some(table_of(&w.name)),
        };
        for f in &w.props {
            let Some(d) = &f.derived else { continue };
            let at = match (table, &f.declared) {
                (Some(t), _) => prop_of(t, &f.name).map_or(At::Nothing, |p| At::Want(p.want)),
                (None, Some(t)) => *declared_as.entry(t).or_insert_with(|| declared(t)),
                // A property of the instance's own box, `pin` or `w`; or one
                // misspelt, which the check refuses and a lenient load keeps,
                // and which is made for nothing, as a built-in element's is.
                (None, None) => {
                    let common = schema::COMMON.iter().find(|p| p.name.name() == &*f.name);
                    common.map_or(At::Nothing, |p| At::Want(p.want))
                }
            };
            walk(d, at, &mut p);
        }
    }
    // What every property and every other use walks, through names, so a
    // `let` none of them reaches is known: all of it but the elements of the
    // list a `for` walks, which its binding's uses hold.
    let mut read: HashSet<*const Derived> = HashSet::with_capacity_and_hasher(parts, Default::default());
    let mut stack: Vec<(&Arc<Derived>, bool)> =
        o.written.iter().flat_map(|w| &w.props).filter_map(|f| f.derived.as_ref()).map(|d| (d, false)).collect();
    for u in &o.uses {
        if !matches!(u.of, UseOf::Bound) {
            stack.push((&u.derived, matches!(u.of, UseOf::Each)));
        }
    }
    while let Some((d, each)) = stack.pop() {
        let each = each && matches!(d.how, How::List | How::Tuple | How::Name | How::Chosen | How::Decided);
        if (each && matches!(d.how, How::List | How::Tuple)) || !read.insert(Arc::as_ptr(d)) {
            continue;
        }
        stack.extend(d.parts.iter().chain(&d.untaken).map(|p| (p, each)));
    }
    for u in &o.uses {
        let at = match &u.of {
            UseOf::Condition => At::Want(Want::Bool),
            UseOf::Count => At::Want(Want::Int),
            UseOf::Each => At::Each,
            UseOf::Key | UseOf::Unbuilt => At::Nothing,
            UseOf::Rig(name) => {
                let spec = schema::LIGHTING.iter().find(|p| p.name.name() == &**name);
                At::Want(spec.unwrap_or_else(|| panic!("`{name}` is a field of the rig")).want)
            }
            UseOf::Finish => At::Want(Want::Finish),
            UseOf::Default(t) => declared(t),
            UseOf::Bound if covered(&u.derived, &read) => continue,
            // What nothing reads may become anything, so long as it is
            // made: a factor is the widest place the walk has, so a whole
            // number nothing else holds may be made bare, and what keeps it
            // made, an index, is held as it is.
            UseOf::Bound => At::Want(Want::Ratio),
        };
        walk(&u.derived, at, &mut p);
    }
    p.out
}

/// Whether `text` is one literal, a number, a colour or a boolean, on one
/// line: what an edit that rewrites a literal as another writes, as a
/// slider does, and typing mostly does not.
pub fn is_literal(text: &str) -> bool {
    !text.contains('\n')
        && parse_expr(text)
            .ok()
            .and_then(|e| Literal::of(e).ok())
            .is_some_and(|l| matches!(l, Literal::Num(..) | Literal::Int(_) | Literal::Bool(_) | Literal::Colour(_)))
}

/// Where each literal the properties and uses of `o` were made of is
/// usefully moved, of those written for a place that says ([`schema::Bounds`]):
/// a rig field's span, a material field's fraction, a colour function's
/// fraction, a prop declared `number(0..2)`.
///
/// A literal the place reads as it is, through names, the element or field
/// a read chose, and both arms of an `if`, takes the place's span. One that
/// feeds it through an operator or a function takes as much as keeps what
/// it feeds within the span and every decision as it was, solved by making
/// the derivation again with the literal moved ([`replay::span`]). A
/// literal written for two places is moved across both, from the lower of
/// their lows to the higher of their highs, since a span is where moving it
/// is useful and not a limit.
pub fn spans(o: &Outline) -> Vec<(Site, (f32, f32))> {
    spans_where(o, &|_| true)
}

/// [`spans`], of the literals `of` alone: what a page that shows a few of
/// a document's literals asks.
///
/// Each is moved across every place it is written for, as `spans` moves
/// it, and no time is spent on the rest. Solving where a literal that feeds
/// its place through an operator is usefully moved makes its derivation
/// again some fifty times, so a document of many such literals takes far
/// longer to span whole than to build.
pub fn spans_of(o: &Outline, of: &[&Site]) -> Vec<(Site, (f32, f32))> {
    spans_where(o, &|site| of.iter().any(|s| s.same_literal(site)))
}

fn spans_where(o: &Outline, wanted: &dyn Fn(&Site) -> bool) -> Vec<(Site, (f32, f32))> {
    let parts = parts_in(o);
    let mut s = Spanning {
        wanted,
        walked: HashSet::with_capacity_and_hasher(parts, Default::default()),
        reaches: HashMap::with_capacity_and_hasher(parts, Default::default()),
        units: HashMap::default(),
        out: Vec::new(),
    };
    for (i, w) in o.written.iter().enumerate() {
        for f in &w.props {
            if let Some(d) = &f.derived {
                spanned(d, into_field(o, i, f), &mut s);
            }
        }
    }
    for u in &o.uses {
        let into = match &u.of {
            UseOf::Rig(name) => schema::LIGHTING.iter().find(|p| p.name.name() == &**name).map_or(Into::Nothing, |p| into_spec(p, None)),
            UseOf::Finish => Into::Fields(schema::FINISH),
            UseOf::Default(t) => into_declared(t),
            _ => Into::Nothing,
        };
        spanned(&u.derived, into, &mut s);
    }
    s.out
}

/// What an [`Into`] is, as a key: its kind and its numbers' bits.
type IntoKey = (u8, u32, u32, usize);

/// What [`spans`] has found so far, and what it is looking for.
struct Spanning<'a> {
    wanted: &'a dyn Fn(&Site) -> bool,
    /// Each part walked, and what it was walked as made for.
    ///
    /// A part is shared by every use of the name it was bound to, and
    /// walking it again for the same adds nothing, since a literal's spans
    /// are joined; so it is walked once. A palette's colour, read by every
    /// patch drawn in it, is solved for once rather than once a patch.
    walked: HashSet<(*const Derived, IntoKey)>,
    /// Whether each part walked holds a literal wanted, in its parts or
    /// what it did not take: one that does not is not walked into, which is
    /// most of a document when a page asks after a few literals.
    reaches: HashMap<*const Derived, bool>,
    /// The unit of each value text read as a length, by its text: the
    /// same few are written for every element, and reading one parses it.
    units: HashMap<Arc<str>, Option<Unit>>,
    out: Vec<(Site, (f32, f32))>,
}

impl Spanning<'_> {
    /// Whether `d` holds a literal wanted, anywhere a walk of it reaches.
    fn reaches(&mut self, d: &Derived) -> bool {
        if let Some(&r) = self.reaches.get(&(d as *const Derived)) {
            return r;
        }
        let r = match &d.how {
            How::Literal(site) => (self.wanted)(site),
            _ => d.parts.iter().chain(&d.untaken).any(|p| self.reaches(p)),
        };
        self.reaches.insert(d, r);
        r
    }

    /// `site` is usefully moved across `lo` to `hi` too.
    fn add(&mut self, site: &Site, (lo, hi): (f32, f32)) {
        match self.out.iter_mut().find(|(s, _)| s.same_literal(site)) {
            Some((_, (a, b))) => (*a, *b) = (a.min(lo), b.max(hi)),
            None => self.out.push((site.clone(), (lo, hi))),
        }
    }
}

/// The values the property `f` of the element `o.written[i]` has a slider
/// of its own over, each named, with where it is usefully moved: the
/// property, where it is one number and its place says, from what its
/// element's schema says, or the type its component declares it,
/// `number(0..2)`, or the room it is laid out in; or each of a pair written out,
/// `size = (40px, 10px)`, across and down.
pub fn own_spans(o: &Outline, i: usize, f: &Field) -> Vec<(String, Arc<Derived>, (f32, f32))> {
    let Some(d) = &f.derived else { return Vec::new() };
    let one = |label: String, d: &Arc<Derived>, into: Into| match into {
        Into::Span(lo, hi) => Some((label, d.clone(), (lo, hi))),
        _ => None,
    };
    let name = f.name.to_string();
    match into_field(o, i, f) {
        Into::Pair(x, y) => match pair(d) {
            Some([a, b]) => [one(format!("{name} x"), a, sized(a, x)), one(format!("{name} y"), b, sized(b, y))].into_iter().flatten().collect(),
            None => one(name, d, sized(d, x.max(y))).into_iter().collect(),
        },
        Into::Dim(extent) => one(name, d, sized(d, extent)).into_iter().collect(),
        into => one(name, d, into).into_iter().collect(),
    }
}

/// The schema's table of the built-in element `name`.
fn table_of(name: &str) -> &'static schema::Table {
    schema::element_table(name).unwrap_or_else(|| panic!("`{name}` is a built-in element"))
}

/// What `table` says its element's property `name` is, if it has one.
fn prop_of(table: &schema::Table, name: &str) -> Option<schema::PropSpec> {
    table.prop(schema::Prop::from_name(name)?)
}

/// What the property `f` of the element `o.written[i]` is made for.
fn into_field(o: &Outline, i: usize, f: &Field) -> Into {
    let w = &o.written[i];
    let room = room(o, i);
    let table = match w.component {
        Some(_) => None,
        None => Some(table_of(&w.name)),
    };
    match (table, &f.declared) {
        (Some(t), _) => prop_of(t, &f.name).map_or(Into::Nothing, |p| into_spec(&p, room)),
        (None, Some(t)) => into_declared(t),
        (None, None) => schema::COMMON.iter().find(|p| p.name.name() == &*f.name).map_or(Into::Nothing, |p| into_spec(p, room)),
    }
}

/// The room the element `o.written[i]` is laid out in, across and down:
/// the scene's box, and none for the scene itself.
///
/// Not its parent's, which a row or a column that holds no more than its
/// children makes no bigger than they are, so that a span across it would
/// be as wide as the length moved, and move with it as it is dragged; the
/// scene's is what a length can usefully fill, and stays as it is while
/// any length in it is dragged.
fn room(o: &Outline, i: usize) -> Option<(f32, f32)> {
    let root = o.ancestry(i).last().expect("an element is its own ancestry");
    match root == i {
        true => None,
        false => o.written[root].rect.map(|r| (r.w, r.h)),
    }
}

/// What a part is made for, on the way down, as [`spans`] reads it.
#[derive(Clone, Copy)]
enum Into {
    /// A number usefully moved across this.
    Span(f32, f32),
    /// A length the layout resolves, laid out in room this many pixels
    /// long: pixels from none to all of them, or a percentage from 0 to
    /// 100.
    Dim(f32),
    /// One or two of [`Into::Dim`], across and down.
    Pair(f32, f32),
    /// A record whose fields are these.
    Fields(&'static [schema::PropSpec]),
    Nothing,
}

impl Into {
    /// Itself, as something to tell two apart by.
    fn key(self) -> IntoKey {
        match self {
            Into::Span(lo, hi) => (0, lo.to_bits(), hi.to_bits(), 0),
            Into::Dim(extent) => (1, extent.to_bits(), 0, 0),
            Into::Pair(x, y) => (2, x.to_bits(), y.to_bits(), 0),
            Into::Fields(fields) => (3, 0, 0, fields.as_ptr() as usize),
            Into::Nothing => (4, 0, 0, 0),
        }
    }
}

/// What a place the schema has is made for, laid out in `room`, if it is an
/// element's.
fn into_spec(p: &schema::PropSpec, room: Option<(f32, f32)>) -> Into {
    use schema::Prop;
    match (p.want, p.bounds, room) {
        (Want::Finish, ..) => Into::Fields(schema::FINISH),
        (_, Some(b), _) => {
            let (lo, hi) = b.span();
            Into::Span(lo, hi)
        }
        (Want::Dim, None, Some((x, y))) => Into::Dim(match p.name {
            Prop::W | Prop::MinW | Prop::MaxW => x,
            Prop::H | Prop::MinH | Prop::MaxH => y,
            _ => x.max(y),
        }),
        (Want::Pair, None, Some((x, y))) => Into::Pair(x, y),
        _ => Into::Nothing,
    }
}

/// Where `d`, a length laid out in `extent` pixels, is usefully moved: as
/// the unit it came to in says.
fn sized(d: &Derived, extent: f32) -> Into {
    sized_in(unit_of(&d.value), extent)
}

/// The unit of the quantity a value written `value` came to, if it is one.
fn unit_of(value: &str) -> Option<Unit> {
    replay::read(value).and_then(|v| v.quantity()).map(|(_, unit)| unit)
}

fn sized_in(unit: Option<Unit>, extent: f32) -> Into {
    match unit {
        Some(Unit::Px) => Into::Span(0.0, extent),
        Some(Unit::Pct) => Into::Span(0.0, 100.0),
        _ => Into::Nothing,
    }
}

/// The two of a pair `d` is written as, through names: what each of them
/// comes to is made apart, and no decision chose them.
fn pair(d: &Arc<Derived>) -> Option<[&Arc<Derived>; 2]> {
    match &d.how {
        How::Tuple if d.parts.len() == 2 => Some([&d.parts[0], &d.parts[1]]),
        How::Name => d.parts.first().and_then(pair),
        _ => None,
    }
}

/// What a prop of the type a component declares, as written there, is made
/// for.
fn into_declared(text: &str) -> Into {
    let t = parse_type(text).unwrap_or_else(|d| panic!("`{text}` is not a type: {}", d.message));
    match t.kind {
        crate::ast::TypeKind::Spanned(_, lo, hi) => Into::Span(lo, hi),
        _ if crate::check::declared(&t) == Ty::Finish => Into::Fields(schema::FINISH),
        _ => Into::Nothing,
    }
}

fn spanned(d: &Arc<Derived>, into: Into, s: &mut Spanning<'_>) {
    if !s.reaches(d) || !s.walked.insert((Arc::as_ptr(d), into.key())) {
        return;
    }
    match into {
        Into::Dim(extent) => {
            let unit = *s.units.entry(d.value.clone()).or_insert_with(|| unit_of(&d.value));
            return spanned(d, sized_in(unit, extent), s);
        }
        Into::Pair(x, y) => {
            return match pair(d) {
                Some([a, b]) => {
                    spanned(a, Into::Dim(x), s);
                    spanned(b, Into::Dim(y), s);
                }
                None => spanned(d, Into::Dim(x.max(y)), s),
            };
        }
        _ => {}
    }
    if let Into::Span(lo, hi) = into {
        let mut direct = Vec::new();
        read_as_is(d, &mut direct);
        for site in direct.iter().filter(|site| (s.wanted)(site)) {
            s.add(site, (lo, hi));
        }
        for site in d.literals().into_iter().filter(|site| (s.wanted)(site) && !direct.iter().any(|t| site.same_literal(t))) {
            if let Some(span) = replay::span(d, site, (lo, hi)) {
                s.add(site, span);
            }
        }
        // What is below it says where else its parts go: a colour
        // function's fraction, a material's fields.
        return spanned(d, Into::Nothing, s);
    }
    let parts = |s: &mut Spanning<'_>, each: &dyn Fn(usize) -> Into| {
        for (i, p) in d.parts.iter().enumerate() {
            spanned(p, each(i), s);
        }
    };
    match &d.how {
        How::Record(keys) => parts(s, &|i| match into {
            Into::Fields(fields) => fields.iter().find(|p| p.name.name() == &*keys[i]).map_or(Into::Nothing, |p| into_spec(p, None)),
            _ => Into::Nothing,
        }),
        How::Material { .. } => parts(s, &|_| Into::Fields(schema::MATERIAL)),
        How::Call(name, _) => match colour_function(name) {
            Some(args) => parts(s, &|i| match args.get(i) {
                Some(a) if a.fraction => Into::Span(0.0, 1.0),
                _ => Into::Nothing,
            }),
            None => parts(s, &|_| Into::Nothing),
        },
        _ => parts(s, &|_| Into::Nothing),
    }
}

/// The literals `d` is as it is: itself, through names, the element or field
/// a read chose, and either arm of an `if`. Any other `d` was made of feeds
/// it through an operator or a function.
pub fn read_as_is(d: &Derived, out: &mut Vec<Site>) {
    match &d.how {
        How::Literal(site) => out.push(site.clone()),
        How::Name => {
            for p in &d.parts {
                read_as_is(p, out);
            }
        }
        How::Chosen => {
            read_as_is(&d.parts[0], out);
            for u in &d.untaken {
                read_as_is(u, out);
            }
        }
        How::Decided => {
            for p in d.parts[1..].iter().chain(&d.untaken) {
                read_as_is(p, out);
            }
        }
        _ => {}
    }
}

/// Whether nothing in `d` that could refuse goes unwalked where `read` says:
/// `d` itself is walked, or it is a literal, or a list, a record or a name
/// whose every part is covered, since making one of those refuses only
/// where a part does. A read of one element or field of a container leaves
/// the container out of its derivation, and keeps what it read and what it
/// could have.
fn covered(d: &Arc<Derived>, read: &HashSet<*const Derived>) -> bool {
    read.contains(&Arc::as_ptr(d))
        || matches!(d.how, How::Literal(_) | How::Word { .. } | How::List | How::Tuple | How::Record(_) | How::Name) && d.parts.iter().all(|p| covered(p, read))
}

/// What a prop of the type a component declares, as written there, takes.
fn declared(text: &str) -> At {
    let t = parse_type(text).unwrap_or_else(|d| panic!("`{text}` is not a type: {}", d.message));
    match crate::check::declared(&t) {
        Ty::Int => At::Want(Want::Int),
        Ty::Num(UnitOf::Known(u)) => match u {
            Unit::None => At::Want(Want::Ratio),
            Unit::Px => At::Want(Want::Length),
            Unit::Deg => At::Want(Want::Angle),
            Unit::Ms => At::Want(Want::Duration),
            Unit::Pct | Unit::Db => At::Nothing,
            Unit::Sp => unreachable!("the parser refuses `sp` as a type"),
        },
        Ty::Colour => At::Want(Want::Colour),
        Ty::Bool => At::Want(Want::Bool),
        Ty::Finish => At::Want(Want::Finish),
        _ => At::Nothing,
    }
}

/// What a literal written for both `a` and `b` takes.
fn meet(a: Place, b: Place) -> Place {
    match (a, b) {
        _ if a == b => a,
        (Place::Fraction, Place::Number(Unit::None)) | (Place::Number(Unit::None), Place::Fraction) => Place::Fraction,
        _ => Place::Open,
    }
}

/// The material named `name` that `d` was made with, read off the tree:
/// where the name is written, each field its definition writes as a
/// number, with the number and where it is written, and its texture's
/// pattern and its grain, where it writes them as words or a form.
pub fn material(d: &Derived, name: &str) -> Option<MaterialSource> {
    let mut stack = vec![d];
    while let Some(d) = stack.pop() {
        if let How::Material { at, insert, .. } = &d.how
            && *at.text == *name
        {
            let def = &d.parts[0];
            let How::Record(keys) = &def.how else { unreachable!("a material is defined by a record") };
            let mut m = MaterialSource {
                name: at.text.clone(),
                at: at.clone(),
                fields: Vec::new(),
                texture: None,
                grain: None,
                written: keys.clone(),
                insert: insert.clone(),
            };
            for (k, p) in keys.iter().zip(&def.parts) {
                match (&**k, &p.how) {
                    ("texture", How::Word { at: site, .. }) => m.texture = Some(site.clone()),
                    ("grain", How::Word { at: site, .. }) if *site.text == *"radial" => m.grain = Some(GrainSource::Radial(site.clone())),
                    ("grain", How::Word { at: site, .. }) => m.grain = Some(GrainSource::Linear { at: site.clone(), angle: None }),
                    ("grain", How::Call(f, site)) if **f == *"linear" => {
                        let angle = p.parts.first().and_then(|a| match &a.how {
                            How::Literal(s) => match Literal::read(&s.text) {
                                Literal::Num(v, Unit::Deg) => Some((v, s.clone())),
                                _ => None,
                            },
                            _ => None,
                        });
                        m.grain = Some(GrainSource::Linear { at: site.clone(), angle });
                    }
                    (_, How::Literal(site)) => match Literal::read(&site.text) {
                        Literal::Int(n) => m.fields.push((k.clone(), n as f32, site.clone())),
                        Literal::Num(v, _) => m.fields.push((k.clone(), v, site.clone())),
                        _ => {}
                    },
                    _ => {}
                }
            }
            return Some(m);
        }
        stack.extend(d.parts.iter().map(|p| &**p));
    }
    None
}

/// What each literal `d` was made of is written for, where `d` is made for
/// a place wanting `want`, followed through every name to where the
/// literal is written: each use a walk down `d` reaches met with the
/// others, as [`placed`] meets them across a document, in the order the
/// walk first reaches each literal. A name used as a fraction and as a
/// count in one expression is neither.
///
/// The checker holds a value to its position where it is written; this
/// reads the same positions off what the value was made of, so a literal
/// bound to a name and used where a fraction goes is a fraction too.
pub fn places(d: &Derived, want: &Want) -> Vec<(Site, Place)> {
    let mut p = Placing::default();
    walk(d, At::Want(*want), &mut p);
    p.out
}

/// About how many parts the derivations of `o` are made of, for a walk of
/// them all to make room for at once rather than grow into: a property is
/// a handful of parts, many of them shared, about three a property on
/// `stress.fui`.
fn parts_in(o: &Outline) -> usize {
    3 * (o.written.iter().map(|w| w.props.len()).sum::<usize>() + o.uses.len())
}

/// What a walk has placed so far.
#[derive(Default)]
struct Placing {
    /// Each literal reached, in the order it was first, with every place
    /// it was reached for met.
    out: Vec<(Site, Place)>,
    /// Where each is in `out`, by where it is written.
    index: HashMap<(Arc<str>, u32), usize>,
    /// Each part walked, and what for: a part shared by every use of a
    /// name is walked again for the same to no effect, as a literal's
    /// places are met, and a palette's colour is shared by every patch.
    walked: HashSet<(*const Derived, At)>,
}

/// What a part is made for, on the way down.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum At {
    Want(Want),
    Fraction,
    Nothing,
    /// The list a `for` walks: its elements are made for what the loop's
    /// binding is, which is walked where it is used, and what decided which
    /// list it is is made for nothing.
    Each,
}

fn walk(d: &Derived, at: At, out: &mut Placing) {
    // Only a list written out, or one a name, an `if` or a read chose, is
    // walked by its elements; any other is made for nothing.
    let at = match (&d.how, at) {
        (How::List | How::Tuple | How::Name | How::Chosen | How::Decided, _) | (_, At::Want(_) | At::Fraction | At::Nothing) => at,
        (_, At::Each) => At::Nothing,
    };
    if !out.walked.insert((d, at)) {
        return;
    }
    let parts = |out: &mut Placing, each: &dyn Fn(usize) -> At| {
        for (i, p) in d.parts.iter().enumerate() {
            walk(p, each(i), out);
        }
    };
    match &d.how {
        How::Literal(site) | How::Word { at: site, .. } => {
            let here = place(at);
            match out.index.get(&(site.file.clone(), site.start)) {
                Some(&i) => out.out[i].1 = meet(out.out[i].1, here),
                None => {
                    out.index.insert((site.file.clone(), site.start), out.out.len());
                    out.out.push((site.clone(), here));
                }
            }
        }
        How::Name => parts(out, &|_| at),
        How::Chosen => {
            parts(out, &|i| if i == 0 { at } else { At::Nothing });
            // What the read could choose instead is made for the same, and an
            // edit of the index, or of what decided the container, can
            // change which it chooses.
            for u in &d.untaken {
                walk(u, at, out);
            }
        }
        How::Decided => {
            parts(out, &|i| if i == 0 { At::Want(Want::Bool) } else { at });
            // What the run did not take is made for the same, and a test can
            // change which is taken.
            for u in &d.untaken {
                walk(u, at, out);
            }
        }
        How::List | How::Tuple if matches!(at, At::Each) => {}
        How::List | How::Tuple => {
            let each = match at {
                At::Want(Want::Edges | Want::Corners) => At::Want(Want::Length),
                At::Want(Want::Pair) => At::Want(Want::Dim),
                _ => At::Nothing,
            };
            match at {
                At::Want(Want::Outline) => parts(out, &|i| At::Want(if i == 0 { Want::Length } else { Want::Finish })),
                _ => parts(out, &|_| each),
            }
        }
        How::Record(keys) => {
            let field = |i: usize| match at {
                At::Want(Want::Finish) => {
                    schema::FINISH.iter().find(|p| p.name.name() == &*keys[i]).map_or(At::Nothing, |p| At::Want(p.want))
                }
                At::Want(Want::Material) => match schema::MATERIAL.iter().find(|p| p.name.name() == &*keys[i]) {
                    Some(p) if p.bounds == Some(schema::Bounds::Fraction) => At::Fraction,
                    Some(p) => At::Want(p.want),
                    None => At::Nothing,
                },
                _ => At::Nothing,
            };
            parts(out, &field)
        }
        // A definitions module read whole, which nothing reads a field of.
        How::Defs(_) => parts(out, &|_| At::Nothing),
        How::Call(name, _) => {
            if let Some(args) = colour_function(name) {
                parts(out, &|i| match args.get(i) {
                    Some(a) if a.fraction => At::Fraction,
                    Some(a) => At::Want(a.want),
                    None => At::Nothing,
                });
            } else if let (At::Want(Want::Albedo), "linear") = (at, &**name) {
                parts(out, &|i| At::Want(if i == 0 { Want::Angle } else { Want::Colour }));
            } else if let Some(wants) = match at {
                At::Want(w) => form_wants(&w, name),
                _ => None,
            } {
                parts(out, &|i| wants.get(i).map_or(At::Nothing, |(w, _)| At::Want(*w)));
            } else {
                // `min`, `max` and `clamp` are of what they give, and `lerp`
                // between two of it by a fraction.
                let (measured, fraction) = measured_args(name);
                parts(out, &|i| match () {
                    _ if Some(i) == fraction => At::Fraction,
                    _ if i < measured => at,
                    _ => At::Nothing,
                });
            }
        }
        How::Op(op) => {
            let bare = |i: usize| d.parts[i].bare;
            match (&**op, d.parts.len()) {
                ("-", 1) => parts(out, &|_| at),
                ("not" | "and" | "or", _) => parts(out, &|_| At::Want(Want::Bool)),
                ("+" | "-", _) => parts(out, &|_| at),
                // A product of a quantity and a factor: the bare number
                // scales, and the other is what is made. Of two bare
                // numbers, each is what the product is, a whole one where a
                // whole one goes, except that neither need be a fraction
                // for their product to be one.
                ("*", _) => parts(out, &|i| match (bare(i), bare(1 - i), at) {
                    (true, false, _) => At::Want(Want::Ratio),
                    (true, true, At::Fraction) => At::Want(Want::Ratio),
                    (true, true, _) | (false, true, _) => at,
                    (false, false, _) => At::Nothing,
                }),
                ("/", _) => parts(out, &|i| if i == 0 { at } else { At::Want(Want::Ratio) }),
                _ => parts(out, &|_| At::Nothing),
            }
        }
        // A material is made of its definition, whose fields are what a
        // material wants of each, wherever its name is used.
        How::Material { .. } => parts(out, &|_| At::Want(Want::Material)),
        How::Made | How::Input => parts(out, &|_| At::Nothing),
    }
}

/// What a literal in a place made for `at` takes.
fn place(at: At) -> Place {
    match at {
        At::Fraction => Place::Fraction,
        At::Nothing | At::Each => Place::Open,
        At::Want(w) => match w {
            Want::Ratio => Place::Number(Unit::None),
            Want::Int => Place::Whole,
            Want::Length => Place::Number(Unit::Px),
            Want::Angle => Place::Number(Unit::Deg),
            Want::Duration => Place::Number(Unit::Ms),
            Want::Colour | Want::Albedo => Place::Colour,
            Want::Bool => Place::Bool,
            w if !schema::words(w).is_empty() => Place::Word(schema::words(w)),
            _ => Place::Open,
        },
    }
}

#[cfg(test)]
mod tests {
    use rmx::prelude::*;
    use rmx::rand_pcg::Pcg64;

    use super::*;

    /// Writing then reading gives back the literal.
    #[track_caller]
    fn trip(l: Literal, like: &str) {
        let text = l.write(like);
        assert_eq!(Literal::read(&text), l, "written `{text}`");
    }

    #[test]
    fn every_literal_reads_back_as_written() {
        let mut rng = Pcg64::seed_from_u64(7);
        let units = [Unit::None, Unit::Px, Unit::Pct, Unit::Db, Unit::Deg, Unit::Ms, Unit::Sp];
        for _ in 0..5_000 {
            let n: i64 = match rng.random_range(0..3) {
                0 => rng.random_range(-10..10),
                1 => rng.random_range(-1_000_000..1_000_000),
                _ => rng.random(),
            };
            trip(Literal::Int(n), "0");
            // A value of every size an `f32` has, and the round ones a
            // slider stops at.
            let v: f32 = match rng.random_range(0..4) {
                0 => f32::from_bits(rng.random::<u32>() & 0x7f7f_ffff).copysign(if rng.random() { 1.0 } else { -1.0 }),
                1 => rng.random_range(-2.0..2.0),
                2 => (rng.random_range(-2000.0f32..2000.0) * 1000.0).round() / 1000.0,
                _ => rng.random_range(-4i32..4) as f32,
            };
            if v.is_finite() {
                trip(Literal::Num(v, units[rng.random_range(0..units.len())]), "0.0");
            }
            let h = rng.random_range(0..=0xff_ffff);
            trip(Literal::Colour(h), "#abcdef");
            trip(Literal::Colour(h), "#ABCDEF");
        }
        trip(Literal::Int(i64::MIN), "0");
        trip(Literal::Int(i64::MAX), "0");
        trip(Literal::Num(f32::MAX, Unit::None), "0.0");
        trip(Literal::Num(f32::MIN_POSITIVE, Unit::Px), "0px");
        trip(Literal::Num(-f32::MAX, Unit::Deg), "0deg");
        trip(Literal::Bool(true), "false");
        trip(Literal::Bool(false), "true");
    }

    #[test]
    fn every_string_reads_back_as_written() {
        let mut rng = Pcg64::seed_from_u64(11);
        let alphabet: Vec<char> = "ab \"\\{}\n\t\u{0}\u{7}\u{301}é漢$-#".chars().collect();
        for _ in 0..5_000 {
            let n = rng.random_range(0..12);
            let s: String = (0..n).map(|_| alphabet[rng.random_range(0..alphabet.len())]).collect();
            trip(Literal::Str(s), "\"\"");
        }
    }

    #[test]
    fn a_number_with_no_unit_keeps_its_point() {
        assert_eq!(Literal::Num(0.0, Unit::None).write("0.5"), "0.0");
        assert_eq!(Literal::Num(1.0, Unit::None).write("0.5"), "1.0");
        assert_eq!(Literal::Num(-0.0, Unit::None).write("0.5"), "0.0");
        assert_eq!(Literal::Num(2.0, Unit::Px).write("1px"), "2px");
        assert_eq!(Literal::Num(0.613, Unit::None).write("0.5"), "0.613");
        assert_eq!(Literal::Int(1).write("1"), "1");
    }

    #[test]
    fn a_colour_keeps_its_case() {
        assert_eq!(Literal::Colour(0xabcdef).write("#123456"), "#abcdef");
        assert_eq!(Literal::Colour(0xabcdef).write("#12345A"), "#ABCDEF");
    }

    #[test]
    fn each_literal_is_read_as_the_language_reads_it() {
        assert_eq!(Literal::read("1"), Literal::Int(1));
        assert_eq!(Literal::read("1.0"), Literal::Num(1.0, Unit::None));
        assert_eq!(Literal::read("-2"), Literal::Int(-2));
        assert_eq!(Literal::read("1e3"), Literal::Num(1000.0, Unit::None));
        assert_eq!(Literal::read("20px"), Literal::Num(20.0, Unit::Px));
        assert_eq!(Literal::read("#A0b0C0"), Literal::Colour(0xa0b0c0));
        assert_eq!(Literal::read(r#""a\{""#), Literal::Str("a{".into()));
    }

    #[test]
    fn decimals_are_counted_as_written() {
        assert_eq!(Literal::decimals("0.8869"), 4);
        assert_eq!(Literal::decimals("0.50"), 2);
        assert_eq!(Literal::decimals("20px"), 0);
        assert_eq!(Literal::decimals("1.25deg"), 2);
        assert_eq!(Literal::decimals("2"), 0);
        assert_eq!(Literal::decimals("2.5e-4"), 5);
        assert_eq!(Literal::decimals("1.25e1px"), 1);
        assert_eq!(Literal::decimals("1.5E2"), 0);
    }
}
