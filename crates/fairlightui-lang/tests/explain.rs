//! How a written property's value was made, as the browser is told it:
//! each property's derivation down to the literals that fed it, through
//! names, `defs`, lists, loops and a component's props.
//!
//! The derivations follow the calculus of `crates/fairlightui-derive`,
//! whose completeness law is held here against the language itself: a
//! literal that is not a leaf of a property's derivation, rewritten in the
//! file, leaves the property as it was.

use std::path::PathBuf;
use std::sync::Arc;

use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Derived, Written};
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Hosted};

const DOC: &str = r#"defs colors {
  let base = #1d1d1d
  let alias = base
}

materials {
  paint = { roughness = 1, metallic = 0, specular = 0.25 }
}

let rows = [[colors.alias, #335577]]
let bright = 1.5
let pick = if bright > 2 { [#ff0000] } else { [#00ff00, #0000ff] }

scene {
  size = (100px, 40px)
  row {
    pin = 0px
    for line in rows {
      for c in line {
        stack { size = (20px, 20px); finish = { albedo = c, material = paint } }
      }
    }
    stack { size = (20px, 20px); finish = { albedo = colors.base * bright } }
    stack { size = (20px, 20px); finish = { albedo = pick[0] } }
    stack { size = (10px + 2px * 3, 20px); finish = theme.bg_panel }
  }
}
"#;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fairlightui-explain-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn frame(hosted: &mut Hosted) -> Scene {
    hosted.frame(0.0, &mut FixedMetrics::default())
}

/// The elements as written, from a frame that says where things were.
fn outline(text: &str, name: &str) -> Vec<Written> {
    let path = dir(name).join("doc.fui");
    std::fs::write(&path, text).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    frame(&mut hosted).sources.expect("asked for").outline.written.clone()
}

/// The derivation of the property `prop` of the `n`th `stack`.
fn stack_prop(written: &[Written], n: usize, prop: &str) -> Arc<Derived> {
    let stack = written.iter().filter(|w| &*w.name == "stack").nth(n).expect("that many stacks");
    let field = stack.props.iter().find(|f| &*f.name == prop).expect("the property");
    field.derived.clone().expect("explained")
}

/// The text of each literal that can change a derivation's value.
fn leaves(d: &Derived) -> Vec<String> {
    let mut out: Vec<String> = d.literals().iter().map(|s| s.text.to_string()).collect();
    out.sort();
    out
}

#[test]
fn a_product_has_both_its_literals() {
    let w = outline(DOC, "product");
    assert_eq!(leaves(&stack_prop(&w, 2, "finish")), ["#1d1d1d", "1.5"]);
}

#[test]
fn a_loop_element_leads_through_the_list_to_a_defs_alias() {
    let w = outline(DOC, "loop");
    // Its material's numbers too, as `paint`'s definition writes them.
    assert_eq!(
        leaves(&stack_prop(&w, 0, "finish")),
        ["#1d1d1d", "0", "0.25", "1"],
        "through `rows`, `c` and `colors.alias`"
    );
    assert_eq!(leaves(&stack_prop(&w, 1, "finish")), ["#335577", "0", "0.25", "1"]);
}

#[test]
fn an_element_depends_on_what_chose_its_list_and_not_its_neighbours() {
    let w = outline(DOC, "chosen");
    assert_eq!(leaves(&stack_prop(&w, 3, "finish")), ["#00ff00", "0", "1.5", "2"], "the element, its index, and the `if` that chose the list");
}

#[test]
fn a_theme_role_leads_into_the_prelude() {
    let w = outline(DOC, "theme");
    let d = stack_prop(&w, 4, "finish");
    let literals = d.literals();
    assert!(!literals.is_empty(), "the prelude's literals");
    assert!(literals.iter().all(|s| s.file.ends_with("prelude.fui")), "{literals:?}");
}

/// Whether a component's insides are turned on is made of the `enabled`
/// its instance was given and of what that instance is in, and so is
/// whether the body it is given is.
#[test]
fn enabled_inside_an_instance_leads_to_what_turned_it_off() {
    let dir = dir("enabled-instance");
    std::fs::write(
        dir.join("lamp.fui"),
        "scene {\n  size = (10px, 10px)\n  stack { size = (10px, 10px); dim = if enabled { 1 } else { 0.25 }; children }\n}\n",
    )
    .unwrap();
    let doc = "use \"lamp.fui\" as lamp\nlet on = true\nscene {\n  size = (40px, 10px)\n  row {\n    enabled = on\n    lamp { enabled = false; stack { size = (4px, 4px); dim = if enabled { 0.9 } else { 0.5 } } }\n  }\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let w = frame(&mut hosted).sources.expect("asked for").outline.written.clone();
    // The row is on and the instance off: its `false` and the row's `true`
    // both, and the arm taken.
    assert_eq!(leaves(&stack_prop(&w, 0, "dim")), ["0.25", "false", "true"], "the component's own");
    assert_eq!(leaves(&stack_prop(&w, 1, "dim")), ["0.5", "false", "true"], "the body it was given");
}

#[test]
fn a_component_prop_leads_to_the_callers_argument() {
    let dir = dir("component");
    std::fs::write(
        dir.join("swatch.fui"),
        "props {\n  tint: colour = #808080\n  gain: number = 2\n}\nscene {\n  size = (10px, 10px)\n  stack { finish = { albedo = tint * gain } }\n}\n",
    )
    .unwrap();
    let doc = "use \"swatch.fui\" as swatch\nscene {\n  size = (40px, 10px)\n  row { swatch { tint = #102030 } }\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let w = frame(&mut hosted).sources.expect("asked for").outline.written.clone();
    let d = stack_prop(&w, 0, "finish");
    assert_eq!(leaves(&d), ["#102030", "2"], "the caller's tint and the default gain");
}

/// Completeness, held against the language: rewrite each literal the
/// document holds to any use, a leaf or not, one at a time, and every
/// property it is not a leaf of keeps its value.
#[test]
fn a_literal_that_is_no_leaf_cannot_change_a_property() {
    assert!(no_leaf_changes(DOC, "complete") > 50);
    // A counted loop's element is its start and its place, and a model
    // slot's element is the model's, chosen by an index written here.
    let counted = "model {\n  xs: [number] = [1, 2, 3, 4, 5, 6, 7, 8]\n}\nlet a = 3\nscene {\n  size = (100px, 40px)\n  row {\n    for i in a .. a + 2 { stack { size = (10px * i, 10px); finish = { albedo = #102030 } } }\n    stack { size = (10px * model.xs[1], 10px) }\n  }\n}\n";
    assert!(no_leaf_changes(counted, "complete-counted") > 4);
    // What `enabled` comes to is made of the `enabled`s around it, its own
    // `and` what it is in, which settles it where that is off.
    let enabled = "let on = false\nscene {\n  size = (100px, 40px)\n  column {\n    enabled = on\n    stack { size = (10px, 10px); dim = if enabled { 1 } else { 0.4 } }\n    stack { enabled = true; size = (10px, 10px); dim = if enabled { 0.9 } else { 0.3 } }\n  }\n  stack { enabled = true; size = (10px, 10px); dim = if enabled { 0.8 } else { 0.2 } }\n}\n";
    assert!(no_leaf_changes(enabled, "complete-enabled") > 4);
}

/// Every `true` and `false` written in `doc`, where it starts and ends.
fn booleans(doc: &str) -> Vec<(u32, u32, String)> {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let b = doc.as_bytes();
    let mut out = Vec::new();
    for w in ["true", "false"] {
        for (at, _) in doc.match_indices(w) {
            let end = at + w.len();
            if (at == 0 || !word(b[at - 1])) && b.get(end).is_none_or(|c| !word(*c)) {
                out.push((at as u32, end as u32, w.to_string()));
            }
        }
    }
    out
}

/// Every number written in `doc`, with its unit, where it starts and ends;
/// none in a comment or a string, which these documents have none of.
fn numbers(doc: &str) -> Vec<(u32, u32, String)> {
    let b = doc.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let after_word = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'#');
        if !b[i].is_ascii_digit() || after_word {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))) {
            i += 1;
        }
        while i < b.len() && b[i].is_ascii_alphabetic() {
            i += 1;
        }
        out.push((start as u32, i as u32, doc[start..i].to_string()));
    }
    out
}

/// Rewrite each literal of `doc` that a use of it is held to, and check
/// that every property it is not a leaf of keeps its value: how many were.
fn no_leaf_changes(doc: &str, name: &str) -> usize {
    use fairlightui_lang::literal::placed;

    let path = dir(name).join("doc.fui");
    std::fs::write(&path, doc).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let o = &sources.outline;
    let written = o.written.clone();
    let mut literals: Vec<(u32, u32, String)> = placed(o)
        .into_iter()
        .filter(|(s, _)| s.file.ends_with("doc.fui"))
        .map(|(s, _)| (s.start, s.end, s.text.to_string()))
        .collect();
    // And every number written, which no use may reach: a literal no
    // derivation names is the one a derivation missing a part misses.
    literals.extend(numbers(doc));
    literals.extend(booleans(doc));
    // But not a model slot's default: a read of the model is the model's,
    // which only starts as it.
    let model = doc.find("model {").map(|a| (a, a + doc[a..].find("\n}\n").expect("a model block ends")));
    literals.retain(|(start, ..)| !model.is_some_and(|(a, b)| (a..b).contains(&(*start as usize))));
    literals.sort();
    literals.dedup();
    assert!(literals.len() >= 4, "{literals:?}");
    let mut checked = 0;
    for (start, end, text) in &literals {
        // Another value of the same kind, its unit kept: `100px` is `7px`,
        // and a boolean the other.
        let unit = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
        let now = match text.as_str() {
            "true" => "false".to_string(),
            "false" => "true".to_string(),
            t if t.starts_with('#') => "#abcdef".to_string(),
            _ => format!("7{unit}"),
        };
        let edited = format!("{}{now}{}", &doc[..*start as usize], &doc[*end as usize..]);
        let after = outline(&edited, &format!("{name}-edited"));
        if after.len() != written.len() {
            // The edit turned an `if` and changed what was built.
            continue;
        }
        for (w, a) in written.iter().zip(&after) {
            for (f, g) in w.props.iter().zip(&a.props) {
                let (Some(d), Some(e)) = (&f.derived, &g.derived) else { continue };
                let leaf = d.literals().iter().any(|s| s.file.ends_with("doc.fui") && s.start == *start);
                if !leaf {
                    checked += 1;
                    // The value as the explanation describes it, which a
                    // finish's paint is part of, as the outline's is not.
                    assert_eq!(d.value, e.value, "`{text}` is no leaf of `{}` of a `{}`, and changed it:\n{edited}", f.name, w.name);
                }
            }
        }
    }
    checked
}

/// Each literal a finish was made of has the place it was written for,
/// followed through names: a fraction where a colour function reads one,
/// a factor where it scales, a colour where it is the albedo.
#[test]
fn each_literal_has_the_place_it_was_written_for() {
    use fairlightui_lang::literal::{Place, places};
    use fairlightui_lang::schema::Want;
    use fairlightui_lang::unit::Unit;

    let text = r#"let amount = 1
let gain = 1.5
let warm = true
let hue = 30deg

scene {
  size = (100px, 40px)
  row {
    pin = 0px
    stack { size = (20px, 20px); finish = { albedo = darken(#335577, amount) * gain } }
    stack { size = (20px, 20px); finish = { albedo = oklch(0.5, 0.1, hue) } }
    stack { size = (20px, 20px); finish = { albedo = if warm { #aa5522 } else { mix(#000000, #ffffff, 0.25) } } }
    stack { size = (20px, 20px); finish = { albedo = linear(90deg, #000000, #ffffff * 0.5) } }
  }
}
"#;
    let written = outline(text, "places");
    let of = |n: usize| -> Vec<(String, Place)> {
        places(&stack_prop(&written, n, "finish"), &Want::Finish).into_iter().map(|(s, p)| (s.text.to_string(), p)).collect()
    };
    let own = |s: &str, p: Place| (s.to_string(), p);
    assert_eq!(
        of(0),
        [own("#335577", Place::Colour), own("1", Place::Fraction), own("1.5", Place::Number(Unit::None))],
        "the amount is a fraction though written whole, through its name"
    );
    assert_eq!(
        of(1),
        [own("0.5", Place::Fraction), own("0.1", Place::Number(Unit::None)), own("30deg", Place::Number(Unit::Deg))]
    );
    assert_eq!(
        of(2),
        [
            own("true", Place::Bool),
            own("#aa5522", Place::Colour),
            own("#000000", Place::Colour),
            own("#ffffff", Place::Colour),
            own("0.25", Place::Fraction),
        ],
        "the branch taken, then the one not, which the test could change to"
    );
    assert_eq!(
        of(3),
        [
            own("90deg", Place::Number(Unit::Deg)),
            own("#000000", Place::Colour),
            own("#ffffff", Place::Colour),
            own("0.5", Place::Number(Unit::None)),
        ]
    );
}

/// Every edit of a literal as its place takes it leaves the document
/// saying nothing it did not, held to the checker at a complete load and
/// to a frame in each scheme: a whole number made a fraction where one
/// goes, through a name or not, a factor made any number, a whole number
/// where one goes another, and each of the rest another of its kind. Of
/// every literal of every property, each held to all its uses: `gain` is
/// both a factor and a seed's, which is whole. And each material named, as
/// each name of a material in scope there. Every colour is dark, so
/// nothing is said of how much light one returns, which is a magnitude's
/// and no type's.
#[test]
fn an_edit_as_a_place_takes_it_says_nothing_new() {
    use fairlightui_lang::literal::{Literal, Place, placed};
    use fairlightui_lang::unit::Unit;
    use fairlightui_lang::Mode;

    let text = r#"use "swatch.fui" as swatch

let amount = 1
let gain = 2
let warm = true

materials {
  paint = { roughness = 1, metallic = 0, specular = 0 }
}

scene {
  size = (100px, 40px)
  row {
    pin = 0px
    stack { size = (10px, 10px); finish = { albedo = darken(#335577, amount) * gain, material = paint } }
    stack { size = (10px, 10px); finish = { albedo = lighten(#101010, 0) * (2 * 3) } }
    stack { size = (10px, 10px); finish = { albedo = saturate(desaturate(#101810, 0), 0) } }
    stack { size = (10px, 10px); finish = { albedo = metal(#101010) } }
    stack { size = (10px, 10px); finish = { albedo = 2 * oklch(0, 0, 30deg) } }
    stack { size = (10px, 10px); finish = { albedo = if warm { mix(#000000, #404040, 1) } else { #aa5522 } } }
    stack { size = (10px, 10px); finish = { albedo = linear(90deg, #000000, #404040 * 1), emission = #010101 * (3 - 2) } }
    stack { size = (10px * 2, 10px); seed = 2 * gain; grow = 1; aspect = 2 / 1 }
    swatch { tint = #101010; by = 1; count = 3 }
  }
}
"#;
    for d in ["quiet", "quiet-outline"] {
        std::fs::write(dir(d).join("swatch.fui"), SWATCH).unwrap();
    }
    let said = |text: &str| -> Vec<String> {
        let path = dir("quiet").join("doc.fui");
        std::fs::write(&path, text).unwrap();
        let doc = match Document::open_with(fairlightui_lang::files::standard().unwrap(), &path, Mode::Complete) {
            Ok(doc) => doc,
            Err(e) => return vec![e],
        };
        let mut said = doc.take_warnings();
        let mut hosted = Hosted::new(doc);
        for scheme in fairlightui_core::ui::Scheme::ALL {
            hosted.doc.set_scheme(scheme).unwrap();
            frame(&mut hosted);
            said.extend(hosted.doc.take_warnings());
            said.extend(hosted.error());
        }
        said
    };
    assert_eq!(said(text), Vec::<String>::new(), "the document as written");
    let path = dir("quiet-outline").join("doc.fui");
    std::fs::write(&path, text).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let mut edits: Vec<(u32, u32, String, String)> = Vec::new();
    {
        for (site, place) in placed(&sources.outline) {
            if !site.file.ends_with("doc.fui") {
                continue;
            }
            let lit = Literal::read(&site.text);
            let now = match (&lit, place) {
                (Literal::Int(_), Place::Fraction) => Literal::Num(0.05, Unit::None),
                (Literal::Int(_), Place::Number(Unit::None)) => Literal::Num(2.5, Unit::None),
                (Literal::Int(n), _) => Literal::Int(n + 1),
                (Literal::Num(..), Place::Fraction) => Literal::Num(0.04, Unit::None),
                (Literal::Num(v, u), _) => Literal::Num(v + 0.5, *u),
                (Literal::Colour(_), _) => Literal::Colour(0x0a0b0c),
                (Literal::Bool(b), _) => Literal::Bool(!b),
                (Literal::Str(_), _) => continue,
            };
            edits.push((site.start, site.end, site.text.to_string(), now.write(&site.text)));
        }
    }
    // Each material named, as each other name in scope where it is named.
    let mut stack: Vec<Arc<Derived>> = sources.outline.written.iter().flat_map(|w| w.props.iter().filter_map(|f| f.derived.clone())).collect();
    let mut named = 0;
    while let Some(d) = stack.pop() {
        if let fairlightui_core::source::How::Material { at, names, .. } = &d.how
            && at.file.ends_with("doc.fui")
        {
            named += 1;
            for n in names {
                edits.push((at.start, at.end, at.text.to_string(), n.to_string()));
            }
        }
        stack.extend(d.parts.iter().cloned());
    }
    assert!(named > 0, "a material named in the document");
    edits.sort();
    edits.dedup();
    let widened = edits.iter().filter(|(_, _, was, now)| !was.contains('.') && now.contains('.')).count();
    assert!(widened >= 6, "{edits:?}");
    for (start, end, was, now) in &edits {
        let edited = format!("{}{now}{}", &text[..*start as usize], &text[*end as usize..]);
        assert_eq!(said(&edited), Vec::<String>::new(), "`{was}` rewritten as `{now}`");
    }
}

/// A component whose props are declared a colour, a number and a whole
/// one, used inside it as an albedo, a fraction and a factor.
const SWATCH: &str = r#"props {
  tint: colour = #808080
  by: number = 0.5
  count: int = 2
}
scene {
  size = (10px, 10px)
  stack { finish = { albedo = darken(tint, by) * count } }
}
"#;

/// A prop given to an instance is placed by the type its component
/// declares and by its uses inside: a number the component reads as a
/// fraction is one, and a whole one stays whole though it scales.
#[test]
fn an_instances_props_are_placed_by_their_declared_types() {
    use fairlightui_lang::literal::{Place, placed};
    use fairlightui_lang::unit::Unit;

    let dir = dir("declared");
    std::fs::write(dir.join("swatch.fui"), SWATCH).unwrap();
    let doc = "use \"swatch.fui\" as swatch\nscene {\n  size = (40px, 10px)\n  row { swatch { tint = #102030; by = 1; count = 3; grow = 2 } }\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let mut places: Vec<(String, Place)> = placed(&sources.outline)
        .into_iter()
        .filter(|(s, _)| s.file.ends_with("doc.fui") && !s.text.ends_with("px"))
        .map(|(s, p)| (s.text.to_string(), p))
        .collect();
    places.sort_by(|a, b| a.0.cmp(&b.0));
    let own = |s: &str, p: Place| (s.to_string(), p);
    assert_eq!(
        places,
        [own("#102030", Place::Colour), own("1", Place::Fraction), own("2", Place::Number(Unit::None)), own("3", Place::Open)],
        "the fraction a number, the whole one held whole, and the box's own `grow` as the schema says"
    );
}

/// A prop an instance is given that its component does not declare, a
/// typo the check refuses and a lenient load keeps, is made for nothing:
/// its literal is placed and spanned as one no place says anything of.
#[test]
fn an_instances_misspelt_prop_is_made_for_nothing() {
    use fairlightui_lang::literal::{Place, placed, spans};

    let dir = dir("misspelt");
    std::fs::write(dir.join("swatch.fui"), SWATCH).unwrap();
    let doc = "use \"swatch.fui\" as swatch\nscene {\n  size = (40px, 10px)\n  row { swatch { tint = #102030; tnit = 3.5 } }\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let place = placed(&sources.outline).into_iter().find(|(s, _)| &*s.text == "3.5").map(|(_, p)| p);
    assert_eq!(place, Some(Place::Open));
    assert!(!spans(&sources.outline).iter().any(|(s, _)| &*s.text == "3.5"));
}

/// The place of each literal `text` binds to a name, by the name.
fn placed_lets(text: &str, name: &str) -> Vec<(String, fairlightui_lang::literal::Place)> {
    use fairlightui_lang::literal::placed;

    let path = dir(name).join("doc.fui");
    std::fs::write(&path, text).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let lets: Vec<(String, u32)> = text
        .lines()
        .scan(0u32, |at, line| {
            let start = *at;
            *at += line.len() as u32 + 1;
            Some((line.to_string(), start))
        })
        .filter_map(|(line, start)| {
            let rest = line.strip_prefix("let ")?;
            let (n, v) = rest.split_once(" = ")?;
            Some((n.to_string(), start + (line.len() - v.len()) as u32))
        })
        .collect();
    let mut out: Vec<(String, fairlightui_lang::literal::Place)> = placed(&sources.outline)
        .into_iter()
        .filter_map(|(s, p)| lets.iter().find(|(_, at)| *at == s.start).map(|(n, _)| (n.clone(), p)))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// A name used twice in one property is held to both uses, not the first
/// the walk reaches: `c` is `lerp`'s fraction and a seed's whole number, so
/// it is neither, and made a fraction would make the seed one.
#[test]
fn a_literal_is_held_to_every_use_in_one_property() {
    use fairlightui_lang::literal::Place;

    let text = "let c = 2\nscene {\n  size = (40px, 10px)\n  stack { seed = floor(lerp(0, 4, c)) + c }\n}\n";
    assert_eq!(placed_lets(text, "twice"), [("c".to_string(), Place::Open)]);
}

/// A name used in the branch the run did not take is held to that use:
/// pressed, the seed is `c`, so `c` is no factor though the run that was
/// explained read it only as one.
#[test]
fn a_literal_is_held_to_the_branch_not_taken() {
    use fairlightui_lang::literal::Place;

    let text = "let c = 2\nscene {\n  size = (40px, 10px)\n  stack { seed = if pressed { c } else { 2 }; grow = c }\n}\n";
    assert_eq!(placed_lets(text, "untaken"), [("c".to_string(), Place::Open)]);
}

/// An element a read did not choose is held to the place the read is made
/// for too: which one it chooses can change, as an `if`'s branch can. Here
/// the `seed` reads `b` while nothing is pressed, and `a` the moment
/// something is, so `a`, a fraction for `grow`, must stay whole.
#[test]
fn a_literal_is_held_to_the_element_not_chosen() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nlet b = 2\nscene {\n  size = (40px, 10px)\n  stack { seed = [a, b][if pressed { 0 } else { 1 }]; grow = a }\n}\n";
    assert_eq!(placed_lets(text, "unchosen"), [("a".to_string(), Place::Open), ("b".to_string(), Place::Whole)]);
}

/// A field a read does not read is made all the same, and a record whose
/// field will not evaluate will not either: `a`, a fraction where `q` is
/// read, is an index where `p` is made, so must stay whole.
#[test]
fn a_literal_is_held_to_the_field_not_read_but_made() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = ({ p = [1, 2][a], q = a }).q }\n}\n";
    assert_eq!(placed_lets(text, "unread-made"), [("a".to_string(), Place::Open)]);
}

/// The same of a field read out of whichever record an `if` makes.
#[test]
fn a_literal_is_held_to_the_field_not_read() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nlet b = 2\nscene {\n  size = (40px, 10px)\n  stack { seed = (if pressed { { k = a } } else { { k = b } }).k; grow = a }\n}\n";
    assert_eq!(placed_lets(text, "unread"), [("a".to_string(), Place::Open), ("b".to_string(), Place::Whole)]);
}

/// A list bound to a name is held to each read of it, as one written in
/// place is: `b`, the element not chosen, is a seed's too.
#[test]
fn a_literal_is_held_to_the_element_of_a_named_list() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nlet b = 2\nlet xs = [a, b]\nscene {\n  size = (40px, 10px)\n  stack { seed = xs[if pressed { 0 } else { 1 }]; grow = a }\n}\n";
    assert_eq!(placed_lets(text, "named-list"), [("a".to_string(), Place::Open), ("b".to_string(), Place::Whole)]);
}

/// The same of a record bound to a name, and of one chosen by an `if`
/// between two names.
#[test]
fn a_literal_is_held_to_the_field_of_a_named_record() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nlet b = 2\nlet p = { k = a }\nlet q = { k = b }\nscene {\n  size = (40px, 10px)\n  stack { seed = (if pressed { p } else { q }).k; grow = a }\n}\n";
    assert_eq!(placed_lets(text, "named-record"), [("a".to_string(), Place::Open), ("b".to_string(), Place::Whole)]);
}

/// A `for`'s count is a whole number, so `n`, a factor where `grow` reads
/// it, is held whole too.
#[test]
fn a_literal_is_held_to_a_count() {
    use fairlightui_lang::literal::Place;

    let text = "let n = 2\nscene {\n  size = (40px, 10px)\n  for i in 0 .. n { stack { size = (10px, 10px); grow = n } }\n}\n";
    assert_eq!(placed_lets(text, "count"), [("n".to_string(), Place::Open)]);
}

/// What an element-level `if` reads is held as it is, and so is what the
/// arm it did not take reads: `b` is a seed there, should `pressed` change.
#[test]
fn a_literal_is_held_to_a_condition_and_the_arm_not_built() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nlet b = 2\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a * b }\n  if a > 0 { stack { size = (10px, 10px) } }\n  if pressed { stack { size = (10px, 10px); seed = b } }\n}\n";
    assert_eq!(placed_lets(text, "condition"), [("a".to_string(), Place::Open), ("b".to_string(), Place::Open)]);
}

/// The body of a `for` that repeats nothing is not built, and what it reads
/// is held as it is.
#[test]
fn a_literal_is_held_to_a_loop_that_repeats_nothing() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a }\n  for i in 0 .. 0 { stack { size = (10px, 10px); seed = a } }\n}\n";
    assert_eq!(placed_lets(text, "repeats-nothing"), [("a".to_string(), Place::Open)]);
}

/// A field of the `lighting` block is held to what the rig wants of it.
#[test]
fn a_literal_is_held_to_the_rig() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nlighting { ao_radius = a * 1px }\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); seed = a }\n}\n";
    assert_eq!(placed_lets(text, "rig"), [("a".to_string(), Place::Open)]);
    let text = "let a = 1\nlighting { ao_radius = a * 1px }\nscene {\n  size = (40px, 10px)\n}\n";
    assert_eq!(placed_lets(text, "rig-alone"), [("a".to_string(), Place::Number(fairlightui_lang::unit::Unit::None))]);
}

/// The elements of a list a `for` walks are held where its binding is
/// used, and not otherwise: `a` and `b` are factors; but a key is held as
/// it is.
#[test]
fn a_literal_is_held_where_a_loop_uses_it() {
    use fairlightui_lang::literal::Place;
    use fairlightui_lang::unit::Unit;

    let text = "let a = 1\nlet b = 2\nlet xs = [a, b]\nscene {\n  size = (40px, 10px)\n  for x in xs { stack { size = (10px, 10px); grow = x } }\n}\n";
    let factor = Place::Number(Unit::None);
    assert_eq!(placed_lets(text, "each"), [("a".to_string(), factor), ("b".to_string(), factor)]);
    let text = "let a = 1\nlet b = 2\nlet xs = [a, b]\nscene {\n  size = (40px, 10px)\n  for x in xs key x { stack { size = (10px, 10px); grow = x } }\n}\n";
    assert_eq!(placed_lets(text, "each-keyed"), [("a".to_string(), Place::Open), ("b".to_string(), Place::Open)]);
}

/// A loop's binding could be bound to each element of a list an `if` did
/// not make, should the condition change: `a`, a factor where `grow` reads
/// it, is a seed's through the loop.
#[test]
fn a_literal_is_held_where_a_loop_could_bind_it() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a }\n  for x in (if pressed { [a] } else { [2] }) { stack { size = (10px, 10px); seed = x } }\n}\n";
    assert_eq!(placed_lets(text, "could-bind"), [("a".to_string(), Place::Open)]);
}

/// An element drawn as a placeholder, because a property would not read,
/// holds what it reads as it is: another frame may read it.
#[test]
fn a_literal_is_held_to_an_element_drawn_as_a_placeholder() {
    use fairlightui_lang::literal::Place;

    let text = "let a = 1\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a }\n  stack { size = (10px, 10px); seed = [a][a] }\n}\n";
    assert_eq!(placed_lets(text, "placeholder"), [("a".to_string(), Place::Open)]);
}

/// A component's scene is read where an instance of it was not built,
/// with what it reads of its own module: `sizes.k` is a fraction in the
/// finish the frame built, and a seed in `part`, should `pressed` change.
#[test]
fn a_literal_is_held_to_a_component_instance_not_built() {
    use fairlightui_lang::literal::{Place, placed};

    let dir = dir("instance-not-built");
    let sizes = "let k = 1\n";
    std::fs::write(dir.join("sizes.fui"), sizes).unwrap();
    let part = "use \"sizes.fui\" as sizes\nscene {\n  size = (10px, 10px)\n  stack { size = (10px, 10px); seed = sizes.k }\n}\n";
    std::fs::write(dir.join("part.fui"), part).unwrap();
    let doc = "use \"sizes.fui\" as sizes\nuse \"part.fui\" as part\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); finish = { albedo = darken(#808080, sizes.k) } }\n  if pressed { part {} }\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let places: Vec<Place> =
        placed(&sources.outline).into_iter().filter(|(s, _)| s.file.ends_with("sizes.fui")).map(|(_, p)| p).collect();
    assert_eq!(places, [Place::Open]);
}

/// Reading the scene of an instance not built warns of nothing, and leaves
/// the first instance built that reads the same definitions to warn of what
/// they do.
#[test]
fn an_instance_not_built_warns_of_nothing() {
    let dir = dir("instance-not-built-quiet");
    let sizes = "let bad = [1, 2][round(t) + 5]\nlet k = 1\n";
    std::fs::write(dir.join("sizes.fui"), sizes).unwrap();
    let part = "use \"sizes.fui\" as sizes\nscene {\n  size = (10px, 10px)\n  stack { size = (10px, 10px); seed = sizes.k }\n}\n";
    std::fs::write(dir.join("part.fui"), part).unwrap();
    let said = |doc: &str| {
        std::fs::write(dir.join("doc.fui"), doc).unwrap();
        let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
        hosted.doc.take_warnings();
        hosted.set_sources(true);
        frame(&mut hosted);
        hosted.doc.take_warnings()
    };
    let built = said("use \"part.fui\" as part\nscene {\n  size = (40px, 10px)\n  part {}\n}\n");
    assert!(built.concat().contains("sizes.fui"), "{built:?}");
    let unbuilt = said("use \"part.fui\" as part\nscene {\n  size = (40px, 10px)\n  if pressed { part {} }\n}\n");
    assert_eq!(unbuilt, Vec::<String>::new());
    let both = said("use \"part.fui\" as part\nscene {\n  size = (40px, 10px)\n  if pressed { part {} }\n  part {}\n}\n");
    assert_eq!(both, built);
}

/// A definitions module's names are made apart, so a read of one holds
/// none of the others: `k` is a factor for `grow` and `j` a seed's, each
/// held to its own use only.
#[test]
fn a_definitions_name_is_held_to_its_own_reads_only() {
    use fairlightui_lang::literal::{Place, placed};
    use fairlightui_lang::unit::Unit;

    let dir = dir("defs-apart");
    std::fs::write(dir.join("sizes.fui"), "let k = 1\nlet j = 2\n").unwrap();
    let doc = "use \"sizes.fui\" as sizes\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = sizes.k }\n  stack { size = (10px, 10px); seed = sizes.j }\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let mut places: Vec<(String, Place)> = placed(&sources.outline)
        .into_iter()
        .filter(|(s, _)| s.file.ends_with("sizes.fui"))
        .map(|(s, p)| (s.text.to_string(), p))
        .collect();
    places.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(places, [("1".to_string(), Place::Number(Unit::None)), ("2".to_string(), Place::Whole)]);
}

/// A definitions name that will not evaluate is left out alone, and the
/// names after it are read as written.
#[test]
fn a_definitions_name_that_fails_leaves_out_only_itself() {
    let dir = dir("defs-fail-alone");
    std::fs::write(dir.join("sizes.fui"), "let bad = [1, 2][round(t) + 5]\nlet k = 3\n").unwrap();
    let doc = "use \"sizes.fui\" as sizes\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); seed = sizes.k }\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    frame(&mut hosted);
    let said = hosted.doc.take_warnings().concat();
    assert!(said.contains("sizes.fui") && said.contains("leaving it out"), "{said}");
    assert!(!said.contains("doc.fui"), "`sizes.k` reads as written: {said}");
}

/// A `let` nothing reads is made all the same, and one that refuses
/// refuses the document, so what it reads is held as it is: `a`, a factor
/// for `grow`, is `x`'s index. One something reads is held there, and an
/// unread alias of a name holds what the name is bound to.
#[test]
fn a_literal_is_held_to_a_let_nothing_reads() {
    use fairlightui_lang::literal::Place;
    use fairlightui_lang::unit::Unit;

    let text = "let a = 1\nlet x = [1, 2][a]\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a }\n}\n";
    assert_eq!(placed_lets(text, "unread-let"), [("a".to_string(), Place::Open)]);
    let text = "let a = 1\nlet x = [1, 2][a]\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a }\n  stack { size = (10px, 10px); seed = x }\n}\n";
    assert_eq!(placed_lets(text, "read-let"), [("a".to_string(), Place::Open)]);
    let text = "let a = 1\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a }\n}\n";
    assert_eq!(placed_lets(text, "no-other-let"), [("a".to_string(), Place::Number(Unit::None))]);
}

/// A prop's default the instance was not given is made the type declared,
/// read or not: `1`, which nothing in `part` reads, stays whole.
#[test]
fn a_literal_is_held_to_the_type_of_a_default_made() {
    use fairlightui_lang::literal::{Place, placed};

    let dir = dir("default-made");
    let part = "props {\n  n: int = 1\n}\nscene {\n  size = (10px, 10px)\n}\n";
    std::fs::write(dir.join("part.fui"), part).unwrap();
    let doc = "use \"part.fui\" as part\nscene {\n  size = (40px, 10px)\n  part {}\n}\n";
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let places: Vec<(String, Place)> = placed(&sources.outline)
        .into_iter()
        .filter(|(s, _)| s.file.ends_with("part.fui") && s.text.as_ref() == "1")
        .map(|(s, p)| (s.text.to_string(), p))
        .collect();
    assert_eq!(places, [("1".to_string(), Place::Whole)]);
}

/// The places of the literals written `text` in `doc.fui`, from a frame that
/// says where things were.
fn places_of(name: &str, doc: &str, text: &str) -> Vec<fairlightui_lang::literal::Place> {
    let path = dir(name).join("doc.fui");
    std::fs::write(&path, doc).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    fairlightui_lang::literal::placed(&sources.outline)
        .into_iter()
        .filter(|(s, _)| s.text.as_ref() == text)
        .map(|(_, p)| p)
        .collect()
}

#[test]
fn a_literal_is_held_to_a_finish_in_a_palette_entry_nothing_reads() {
    use fairlightui_lang::literal::Place;

    let doc = "palette {\n  accent = { albedo = mix(#000000, #ffffff, 0.625) }\n}\nscene {\n  size = (40px, 10px)\n}\n";
    assert_eq!(places_of("palette-unread", doc, "0.625"), [Place::Fraction]);
}

#[test]
fn a_literal_is_held_to_a_finish_in_a_theme_entry_nothing_reads() {
    use fairlightui_lang::literal::Place;

    let doc = "theme {\n  bg_panel = { albedo = mix(#000000, #ffffff, 0.625) }\n}\nscene {\n  size = (40px, 10px)\n}\n";
    assert_eq!(places_of("theme-unread", doc, "0.625"), [Place::Fraction]);
}

/// What a `let` nothing reads is made of may become anything that is still
/// made: the elements of the list it indexes may be made bare, and the
/// index may not, nor an element something else reads as a count.
#[test]
fn a_let_nothing_reads_holds_only_what_keeps_it_made() {
    use fairlightui_lang::literal::Place;
    use fairlightui_lang::unit::Unit;

    let doc = "let xs = [3, 4]\nlet a = 1\nlet u = xs[a] * 5\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a }\n}\n";
    assert_eq!(places_of("unread-elements", doc, "3"), [Place::Number(Unit::None)]);
    assert_eq!(places_of("unread-elements", doc, "5"), [Place::Number(Unit::None)]);
    assert_eq!(places_of("unread-elements", doc, "1"), [Place::Open]);
    let doc = "let xs = [3, 4]\nlet a = 1\nlet u = xs[a] * 5\nscene {\n  size = (40px, 10px)\n  stack { size = (10px, 10px); grow = a; seed = xs[0] }\n}\n";
    assert_eq!(places_of("read-element", doc, "3"), [Place::Open]);
}

/// The spans of the literals written `text` in the document `doc`, with the
/// component `part` beside it when given.
fn spans_of(name: &str, doc: &str, part: Option<&str>, text: &str) -> Vec<(f32, f32)> {
    let dir = dir(name);
    if let Some(part) = part {
        std::fs::write(dir.join("part.fui"), part).unwrap();
    }
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    fairlightui_lang::literal::spans(&sources.outline)
        .into_iter()
        .filter(|(s, _)| s.text.as_ref() == text && s.file.ends_with(".fui") && !s.file.ends_with("prelude.fui"))
        .map(|(_, span)| span)
        .collect()
}

/// A frame that says what the last said of where everything was written
/// shares the last one's sources, so a reader can tell there is nothing new
/// without reading them: a window resized around a scene of a fixed size.
/// An edit is something new.
#[test]
fn a_frame_that_says_what_the_last_did_shares_its_sources() {
    use fairlightui_core::geom::Size;
    use fairlightui_core::source::Revision;

    let doc = "scene { size = (40px, 10px); finish = { albedo = #808080 } }\n";
    let dir = dir("shared-sources");
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let first = frame(&mut hosted).sources.expect("asked for");
    hosted.set_window(Some(Size::new(300.0, 200.0)));
    let resized = frame(&mut hosted).sources.expect("asked for");
    assert!(Arc::ptr_eq(&first, &resized), "a resize said something new");

    let finish = first.outline.written[0].props.iter().find(|f| &*f.name == "finish").and_then(|f| f.derived.clone());
    let site = finish.expect("a finish").literals().into_iter().find(|s| &*s.text == "#808080").expect("its albedo").clone();
    hosted.revise(Revision::Edit(site.edit("#909090"))).unwrap();
    let edited = frame(&mut hosted).sources.expect("asked for");
    assert!(hosted.error().is_none(), "{:?}", hosted.error());
    assert!(!Arc::ptr_eq(&first, &edited), "an edit said nothing new");
}

/// The spans of a few literals are what the whole document's spans say of
/// them, across every place each is written for, and the rest are left out.
#[test]
fn the_spans_of_some_literals_are_the_documents_spans_of_them() {
    let doc = "let base = 0.5\nlighting { exposure = base * 2; ambient = base + 0.1 }\n\
               scene { size = (10px, 10px); finish = { albedo = mix(#000000, #ffffff, 0.25) } }\n";
    let dir = dir("spans-of");
    std::fs::write(dir.join("doc.fui"), doc).unwrap();
    let mut hosted = Hosted::new(Document::open(dir.join("doc.fui")).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let o = &sources.outline;
    let all = fairlightui_lang::literal::spans(o);
    let ours = |text: &str| all.iter().find(|(s, _)| &*s.text == text && s.file.ends_with("doc.fui")).expect("spanned").clone();
    let (base, fraction) = (ours("0.5"), ours("0.25"));
    let some = fairlightui_lang::literal::spans_of(o, &[&base.0]);
    assert_eq!(some.len(), 1, "{some:?}");
    assert_eq!(some[0].1, base.1, "held to both fields it feeds");
    assert!(!some.iter().any(|(s, _)| s.start == fraction.0.start));
}

#[test]
fn a_literal_is_moved_across_the_span_its_place_says() {
    // A rig field's, through a name.
    let doc = "let e = 1.5\nlighting { exposure = e }\nscene { size = (10px, 10px) }\n";
    assert_eq!(spans_of("span-rig", doc, None, "1.5"), [(0.0, 4.0)]);
    // A material field's fraction, and a colour function's.
    let doc = "materials { m = { roughness = 0.35 } }\n\
               scene { size = (10px, 10px); finish = { albedo = mix(#000000, #ffffff, 0.25), material = m } }\n";
    assert_eq!(spans_of("span-fraction", doc, None, "0.35"), [(0.0, 1.0)]);
    assert_eq!(spans_of("span-fraction", doc, None, "0.25"), [(0.0, 1.0)]);
    // A prop declared with one, given by the caller and as the default.
    let part = "props {\n  gain: number(0..8) = 2\n}\nscene { size = (10px, 10px) }\n";
    let doc = "use \"part.fui\" as part\nscene {\n  size = (40px, 10px)\n  part { gain = 3 }\n  part {}\n}\n";
    assert_eq!(spans_of("span-declared", doc, Some(part), "3"), [(0.0, 8.0)]);
    assert_eq!(spans_of("span-declared", doc, Some(part), "2"), [(0.0, 8.0)]);
    // An element's own: a text's type size.
    let doc = "scene { size = (100px, 40px); text { content = \"a\"; size = 14px } }\n";
    assert_eq!(spans_of("span-text", doc, None, "14px"), [(6.0, 72.0)]);
    // A length laid out in the scene: across it, down it, a share of its
    // parent, and a pair each its own way, though the row they are in is
    // no wider than they are; and the scene's own, laid out in nothing,
    // with no span.
    let doc = "scene {\n  size = (100px, 40px)\n  row { stack { w = 30px; h = 25pct }; stack { size = (12px, 13px) } }\n}\n";
    assert_eq!(spans_of("span-dim", doc, None, "30px"), [(0.0, 100.0)]);
    assert_eq!(spans_of("span-dim", doc, None, "25pct"), [(0.0, 100.0)]);
    assert_eq!(spans_of("span-dim", doc, None, "12px"), [(0.0, 100.0)]);
    assert_eq!(spans_of("span-dim", doc, None, "13px"), [(0.0, 40.0)]);
    assert!(spans_of("span-dim", doc, None, "40px").is_empty());
}

#[test]
fn a_span_is_solved_through_arithmetic_and_two_are_joined() {
    // `base * 2` is usefully from 0 to 4, so `base` from 0 to 2, and the 2,
    // a whole number, from 0 to 5 while `base` is 0.7.
    let doc = "let base = 0.7\nlighting { exposure = base * 2 }\nscene { size = (10px, 10px) }\n";
    let [(lo, hi)] = spans_of("span-op", doc, None, "0.7")[..] else { panic!() };
    assert!(lo.abs() < 1e-3 && (hi - 2.0).abs() < 1e-3, "{lo}..{hi}");
    assert_eq!(spans_of("span-op", doc, None, "2"), [(0.0, 5.0)]);
    // Read where 0 to 1 is useful and where 0 to 4 is: either.
    let doc = "let k = 0.6\nlighting { ambient = k; exposure = k }\nscene { size = (10px, 10px) }\n";
    assert_eq!(spans_of("span-both", doc, None, "0.6"), [(0.0, 4.0)]);
}

/// A literal moved anywhere across the span solved for it keeps what it
/// feeds within the place's, as the evaluator makes it: the replay is held
/// to a frame, case by case, at points across each literal's span.
#[test]
fn a_solved_span_keeps_what_it_feeds_within_its_place() {
    let cases = [
        ("let base = 0.7\nlighting { exposure = base * 2 }", "0.7", "exposure"),
        ("lighting { exposure = 0.5 + 0.25 * 3 }", "0.25", "exposure"),
        ("lighting { exposure = lerp(1, 3, 0.4) }", "0.4", "exposure"),
        ("lighting { exposure = lerp(1, 3, 0.4) }", "3", "exposure"),
        ("lighting { exposure = clamp(2.5 - 1, 0, 3) }", "2.5", "exposure"),
        ("lighting { exposure = 6 / 2.5 }", "2.5", "exposure"),
        ("lighting { ao_radius = 3px * 1.5 }", "3px", "ao_radius"),
        ("lighting { key_azimuth = -30deg + 20deg }", "20deg", "key_azimuth"),
        ("let t = 0.3\nlighting { exposure = if t > 0.2 { t * 4 } else { 9 } }", "0.3", "exposure"),
        ("lighting { exposure = max(1.2 * 2, 0.5) }", "1.2", "exposure"),
        // An `or` and an `and` their left sides settle.
        ("let a = 1\nlighting { exposure = if a > 0 or a < -5 { a * 2 } else { 1.0 } }", "1", "exposure"),
        ("let a = 7\nlighting { exposure = if a > 5 and a < 10 { 2.5 } else { 1.0 } }", "7", "exposure"),
        // A field the read does not take, which refuses past 1.
        ("let base = 0.7\nlighting { exposure = ({ a = base * 2, b = [1][floor(base)] }).a }", "0.7", "exposure"),
        ("let base = 0.7\nlighting { exposure = [base * 2, 1 / (1 - floor(base))][0] }", "0.7", "exposure"),
        // A model slot, read as it is and not as it is shown.
        ("model {\n  k: number = 0.0123456\n}\nlighting { exposure = 100 * model.k }", "100", "exposure"),
        ("model {\n  k: number = 0.0004\n}\nlighting { exposure = 1000 * model.k }", "1000", "exposure"),
    ];
    for (i, (top, text, field)) in cases.iter().enumerate() {
        let doc = format!("{top}\nscene {{ size = (10px, 10px) }}\n");
        let name = format!("span-solved-{i}");
        let [(lo, hi)] = spans_of(&name, &doc, None, text)[..] else { panic!("`{text}` in `{top}` has no one span") };
        let unit = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
        let whole = unit.is_empty() && !text.contains('.');
        for k in 0..=8 {
            let x = lo + (hi - lo) * k as f32 / 8.0;
            let written = match whole {
                true => format!("{}", x.round() as i64),
                false => format!("{x}{unit}"),
            };
            let moved = doc.replacen(text, &written, 1);
            let got = field_made(&name, &moved, field);
            let (a, b) = match *field {
                "exposure" => (0.0, 4.0),
                "ao_radius" => (0.0, 12.0),
                "key_azimuth" => (-180.0, 180.0),
                other => panic!("{other}"),
            };
            assert!((a - 1e-3..=b + 1e-3).contains(&got), "`{text}` at {x} of {lo}..{hi} makes {field} {got}:\n{moved}");
        }
    }
}

#[test]
fn a_span_is_written_as_two_numbers_in_the_numbers_type() {
    use fairlightui_lang::ast::TypeKind;
    use fairlightui_lang::parse::parse_type;

    for (text, lo, hi) in [("number(0..2)", 0.0, 2.0), ("px(0..48)", 0.0, 48.0), ("deg(-180..180)", -180.0, 180.0), ("int(1..10)", 1.0, 10.0)] {
        let t = parse_type(text).unwrap_or_else(|d| panic!("{text}: {}", d.message));
        let TypeKind::Spanned(_, a, b) = t.kind else { panic!("{text} is {:?}", t.kind) };
        assert_eq!((a, b), (lo, hi), "{text}");
    }
    for text in ["number(2..0)", "number(a..b)", "number(0)", "px(0..1..2)"] {
        assert!(parse_type(text).is_err(), "{text} parsed");
    }
    // A tagged value is still one.
    assert!(matches!(parse_type("bevel(px)").unwrap().kind, TypeKind::Call(..)));
}

/// What the rig field `field` comes to in a frame of `doc`, which must make
/// it: a field that refuses falls back to the rig's default, which may be
/// any number a test asks of it.
fn field_made(name: &str, doc: &str, field: &str) -> f32 {
    use fairlightui_core::source::UseOf;

    let path = dir(name).join("moved.fui");
    std::fs::write(&path, doc).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}\n{doc}")));
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let sources = scene.sources.expect("asked for");
    let o = &sources.outline;
    let d = o
        .uses
        .iter()
        .rev()
        .find_map(|u| matches!(&u.of, UseOf::Rig(n) if &**n == field).then_some(&u.derived))
        .unwrap_or_else(|| panic!("no `{field}` in {doc}"));
    assert!(!d.value.starts_with("will not read"), "`{field}` {}:\n{doc}", d.value);
    let rig = scene.lighting;
    match field {
        "exposure" => rig.exposure,
        "ao_radius" => rig.ao_radius,
        "key_azimuth" => rig.key_azimuth_deg,
        other => panic!("{other}"),
    }
}

/// The rig field `field`'s derivation in `doc`, and the site of the literal
/// written `text` in it.
fn rig_use(name: &str, doc: &str, field: &str, text: &str) -> (std::sync::Arc<fairlightui_core::source::Derived>, fairlightui_core::source::Site) {
    use fairlightui_core::source::UseOf;

    let path = dir(name).join("doc.fui");
    std::fs::write(&path, doc).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let sources = frame(&mut hosted).sources.expect("asked for");
    let d = sources
        .outline
        .uses
        .iter()
        .find_map(|u| matches!(&u.of, UseOf::Rig(n) if &**n == field).then(|| u.derived.clone()))
        .unwrap_or_else(|| panic!("no `{field}` in {doc}"));
    let site = d.literals().into_iter().find(|s| &*s.text == text).unwrap_or_else(|| panic!("no `{text}` in {}", d.written)).clone();
    (d, site)
}

/// The lens laws of solving, held to the evaluator: solving for what a
/// field comes to gives back what is written (GetPut), and a frame made with
/// what solving for a target gives comes to the target (PutGet).
#[test]
fn solving_for_a_field_moves_the_literal_to_what_makes_it() {
    use fairlightui_lang::replay;

    let cases = [
        ("let base = 0.7\nlighting { exposure = base * 2 }", "0.7", "exposure"),
        ("lighting { exposure = 0.5 + 0.25 * 3 }", "0.25", "exposure"),
        ("lighting { exposure = lerp(1, 3, 0.4) }", "0.4", "exposure"),
        ("lighting { exposure = 6 / 2.5 }", "2.5", "exposure"),
        ("lighting { ao_radius = 3px * 1.5 }", "3px", "ao_radius"),
        ("lighting { key_azimuth = -30deg + 20deg }", "20deg", "key_azimuth"),
        ("let t = 0.3\nlighting { exposure = if t > 0.2 { t * 4 } else { 9 } }", "0.3", "exposure"),
        ("lighting { exposure = max(1.2 * 2, 0.5) }", "1.2", "exposure"),
        // A field the read does not take, which refuses past 1.
        ("let base = 0.7\nlighting { exposure = ({ a = base * 2, b = [1][floor(base)] }).a }", "0.7", "exposure"),
        // A model slot, read as it is and not as it is shown.
        ("model {\n  k: number = 0.0123456\n}\nlighting { exposure = 100 * model.k }", "100", "exposure"),
        ("model {\n  k: number = 0.0004\n}\nlighting { exposure = 1000 * model.k }", "1000", "exposure"),
        // A model colour no hex literal writes, a colour dimmed, read back
        // as it is to decide the `if` again.
        (
            "model {\n  tint: colour = #336699 * 0.7\n}\nlighting { exposure = if model.tint == #336699 * 0.7 { 1.5 * 2 } else { 9 } }",
            "1.5",
            "exposure",
        ),
    ];
    for (i, (top, text, field)) in cases.iter().enumerate() {
        let doc = format!("{top}\nscene {{ size = (10px, 10px) }}\n");
        let name = format!("solve-{i}");
        let (d, site) = rig_use(&name, &doc, field, text);
        let (now, _) = replay::quantity(&d).expect("a number");
        let written: f32 = text.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse().unwrap();
        assert_eq!(replay::solve(&d, &site, now), Some(written), "GetPut of `{text}` in `{top}`");
        let unit = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
        for target in [now * 0.8, now * 0.95, now * 1.05, now * 1.25, now * 1.6] {
            let x = replay::solve(&d, &site, target).unwrap_or_else(|| panic!("`{text}` in `{top}` solves for nothing"));
            let moved = doc.replacen(text, &format!("{x}{unit}"), 1);
            let got = field_made(&name, &moved, field);
            // `max` keeps 0.5 below 0.5, the `if` takes the other arm at or
            // below 0.8, and the record refuses at 2 or more: as near as any
            // number comes.
            let reachable = !(top.contains("max(") && target < 0.5)
                && !(top.contains("if t") && target <= 0.8)
                && !(top.contains("floor") && target >= 2.0);
            if reachable {
                assert!((got - target).abs() <= 1e-3 * target.abs().max(1.0), "`{text}` solved for {target} is {x}, making {field} {got}:\n{moved}");
            }
        }
    }
}


/// What a derivation says was written is the whole expression, the
/// brackets of a group at either end included.
#[test]
fn a_derivation_is_written_as_its_whole_expression_with_its_brackets() {
    for (i, expr) in ["({ a = 0.7, b = 2 }).a", "(0.5 + 0.25) * 2", "2 * (0.5 + 0.25)", "-(0.5 - 1.5)", "([0.5, 1])[1]", "not (1 > 2) and true"]
        .into_iter()
        .enumerate()
    {
        let prop = if expr.starts_with("not") { "visible" } else { "grow" };
        let doc = format!("scene {{\n  size = (10px, 10px)\n  row {{ stack {{ {prop} = {expr} }} }}\n}}\n");
        let d = stack_prop(&outline(&doc, &format!("written-{i}")), 0, prop);
        assert_eq!(&*d.written, expr);
    }
}

