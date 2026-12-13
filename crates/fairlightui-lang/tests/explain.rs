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
    assert_eq!(leaves(&stack_prop(&w, 0, "finish")), ["#1d1d1d"], "through `rows`, `c` and `colors.alias`");
    assert_eq!(leaves(&stack_prop(&w, 1, "finish")), ["#335577"]);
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
/// derivations name, one at a time, and every property it is not a leaf of
/// keeps its value.
#[test]
fn a_literal_that_is_no_leaf_cannot_change_a_property() {
    let written = outline(DOC, "complete");
    let mut literals: Vec<(u32, u32, String)> = written
        .iter()
        .flat_map(|w| w.props.iter().filter_map(|f| f.derived.clone()))
        .flat_map(|d| d.literals().into_iter().filter(|s| s.file.ends_with("doc.fui")).map(|s| (s.start, s.end, s.text.to_string())).collect::<Vec<_>>())
        .collect();
    literals.sort();
    literals.dedup();
    assert!(literals.len() >= 8, "{literals:?}");
    let mut checked = 0;
    for (start, end, text) in &literals {
        // Another value of the same kind, its unit kept: `100px` is `7px`.
        let unit = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
        let now = if text.starts_with('#') { "#abcdef".to_string() } else { format!("7{unit}") };
        let edited = format!("{}{now}{}", &DOC[..*start as usize], &DOC[*end as usize..]);
        let after = outline(&edited, "complete-edited");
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
                    assert_eq!(d.value, e.value, "`{text}` is no leaf of `{}` of a `{}`, and changed it", f.name, w.name);
                }
            }
        }
    }
    assert!(checked > 50, "only {checked} checked");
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
    assert_eq!(of(2), [own("true", Place::Bool), own("#aa5522", Place::Colour)], "the branch taken");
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
