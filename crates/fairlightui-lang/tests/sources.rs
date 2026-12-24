//! Where a scene's finishes were written, and rewriting them in the file.

use std::path::PathBuf;

use fairlightui_core::color::Color;
use fairlightui_core::display::Cmd;
use fairlightui_core::material::MaterialId;
use fairlightui_core::node::Key;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Drafted, MaterialSource, Revision, SourceEdit, Sources};
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Hosted, literal};

const DOC: &str = r#"defs colors {
  let base = #1d1d1d
  let alias = base
}

materials {
  paint = { roughness = 1, metallic = 0, specular = 0.25 }
}

let rows = [[colors.alias, #335577]]

scene {
  size = (100px, 40px)
  row {
    pin = 0px
    for line in rows {
      for c in line {
        stack { size = (20px, 20px); finish = { albedo = c, material = paint } }
      }
    }
    stack { size = (20px, 20px); finish = theme.bg_panel }
    stack { size = (20px, 20px); finish = { albedo = colors.base * 1.5 } }
  }
}
"#;

/// A directory of its own for each test, since they write to it.
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fairlightui-sources-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn frame(hosted: &mut Hosted) -> Scene {
    hosted.frame(0.0, &mut FixedMetrics::default())
}

/// The solid fills drawn, in order, with their keys.
fn fills(scene: &Scene) -> Vec<(Key, Color)> {
    scene
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { finish, key, .. } => Some((*key, finish.solid())),
            _ => None,
        })
        .collect()
}

fn sources(scene: &Scene) -> &Sources {
    scene.sources.as_deref().expect("asked for")
}

#[test]
fn a_colour_is_traced_through_names_to_its_literal() {
    let path = dir("traced").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    assert!(frame(&mut hosted).sources.is_none(), "not unless asked");
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let fills = fills(&scene);
    let s = sources(&scene);

    // Through a `let`, a `defs`, a list and a loop.
    let first = s.get(fills[0].0).expect("the first patch");
    assert_eq!(&*first.element, "stack");
    let albedo = first.albedo.as_ref().expect("a literal");
    assert_eq!((&*albedo.text, albedo.line), ("#1d1d1d", 2));
    assert_eq!(first.at.line, 18);

    let second = s.get(fills[1].0).unwrap().albedo.as_ref().unwrap();
    assert_eq!((&*second.text, second.line), ("#335577", 10));

    // A theme role is written in the prelude.
    let panel = s.get(fills[2].0).unwrap().albedo.as_ref().expect("the prelude's literal");
    assert!(panel.file.ends_with("prelude.fui"), "{}", panel.file);
    assert!(panel.text.starts_with('#'));

    // Arithmetic made a colour no literal is.
    assert_eq!(s.get(fills[3].0).unwrap().albedo, None);

    // The material, and its numbers.
    let m = defined(&scene, fills[0].0);
    assert_eq!(&*m.name, "paint");
    let fields: Vec<(&str, f32, &str)> = m.fields.iter().map(|(n, v, site)| (&**n, *v, &*site.text)).collect();
    assert_eq!(fields, [("roughness", 1.0, "1"), ("metallic", 0.0, "0"), ("specular", 0.25, "0.25")]);
}

/// A material's pattern and its grain are read where its definition writes
/// them: a word, and `radial`, `linear` or `linear(angle)`, the angle with
/// its literal.
#[test]
fn a_materials_pattern_and_grain_are_read_where_written() {
    use fairlightui_core::source::GrainSource;

    let doc = r#"materials {
  a = { texture = noise, grain = radial }
  b = { grain = linear(30deg), roughness = 0.4 }
  c = { grain = linear }
  d = { roughness = 0.2 }
}

scene {
  size = (100px, 20px)
  row {
    stack { w = 20px; finish = { albedo = #808080, material = a } }
    stack { w = 20px; finish = { albedo = #808080, material = b } }
    stack { w = 20px; finish = { albedo = #808080, material = c } }
    stack { w = 20px; finish = { albedo = #808080, material = d } }
  }
}
"#;
    let path = dir("grain").join("doc.fui");
    std::fs::write(&path, doc).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let keys: Vec<Key> = fills(&scene).iter().map(|(k, _)| *k).collect();
    let [a, b, c, d] = keys[..] else { panic!("four patches, not {}", keys.len()) };

    let a = defined(&scene, a);
    assert_eq!(a.texture.as_ref().map(|s| &*s.text), Some("noise"));
    assert!(matches!(&a.grain, Some(GrainSource::Radial(s)) if &*s.text == "radial"), "{:?}", a.grain);

    let b = defined(&scene, b);
    assert_eq!(b.texture, None);
    let Some(GrainSource::Linear { at, angle: Some((v, site)) }) = &b.grain else { panic!("{:?}", b.grain) };
    assert_eq!((&*at.text, *v, &*site.text), ("linear(30deg)", 30.0, "30deg"));
    assert_eq!(b.fields.len(), 1, "the angle is the grain's, not a field");

    let c = defined(&scene, c);
    assert!(matches!(&c.grain, Some(GrainSource::Linear { angle: None, .. })), "{:?}", c.grain);
    assert_eq!(defined(&scene, d).grain, None);
}

/// A field a material's definition does not write goes below its last
/// field where that ends its line, at its indent; after it on its line
/// where something follows; and in place of a record with none. Each is a
/// document that loads with the field.
#[test]
fn a_field_a_material_does_not_write_goes_where_its_record_takes_it() {
    let doc = r#"materials {
  a = { roughness = 0.4 }
  b = {
    roughness = 0.4, metallic = 0 // dull
  }
  c = {}
}

scene {
  size = (100px, 20px)
  row {
    stack { w = 20px; finish = { albedo = #808080, material = a } }
    stack { w = 20px; finish = { albedo = #808080, material = b } }
    stack { w = 20px; finish = { albedo = #808080, material = c } }
  }
}
"#;
    let path = dir("insert").join("doc.fui");
    std::fs::write(&path, doc).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let keys: Vec<Key> = fills(&scene).iter().map(|(k, _)| *k).collect();
    let [a, b, c] = keys[..] else { panic!("three patches, not {}", keys.len()) };
    let written = [
        (a, "  a = { roughness = 0.4, sheen = 0.3 }\n"),
        (b, "  b = {\n    roughness = 0.4, metallic = 0 // dull\n    sheen = 0.3\n  }\n"),
        (c, "  c = { sheen = 0.3 }\n"),
    ];
    for (key, now) in written {
        let m = defined(&scene, key);
        assert_eq!(m.written.is_empty(), m.name.as_ref() == "c", "{:?}", m.written);
        let text = m.insert.edit("sheen", "0.3").apply(doc).expect("where it says");
        assert!(text.contains(now), "{text}");
        let path = dir(&format!("insert_{}", m.name)).join("doc.fui");
        std::fs::write(&path, &text).unwrap();
        let doc = Document::open(&path).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let scene = doc.scene(0.0, &mut FixedMetrics::default()).unwrap();
        let sheen = scene.materials.iter().find(|x| *x.name == *m.name).expect("the material").sheen;
        assert_eq!(sheen, 0.3, "{text}");
    }
}

#[test]
fn an_edit_is_drawn_at_once_and_written_when_committed() {
    let path = dir("rewrite").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let key = fills(&scene)[0].0;
    let site = sources(&scene).get(key).unwrap().albedo.clone().unwrap();

    hosted.revise(Revision::Edit(site.edit("#808080"))).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), DOC, "drafted, not written");
    let scene = frame(&mut hosted);
    assert_eq!(sources(&scene).edits, 1);
    assert_eq!(sources(&scene).drafted, Drafted { undo: true, redo: false, uncommitted: 1, disk: false });
    let (k, c) = fills(&scene)[0];
    assert_eq!(k, key, "the same node");
    assert_eq!(c, Color::hex(0x808080));

    // The same edit again finds the literal moved, and drafts nothing, but
    // is counted all the same.
    assert!(hosted.revise(Revision::Edit(site.edit("#000000"))).is_err());
    assert_eq!(sources(&frame(&mut hosted)).edits, 2);

    // A number of another length moves what follows it.
    hosted.revise(Revision::Close).unwrap();
    let m = defined(&scene, key);
    hosted.revise(Revision::Edit(m.fields[0].2.edit("0.375"))).unwrap();
    hosted.revise(Revision::Close).unwrap();
    let scene = frame(&mut hosted);
    let id = material(&scene, key);
    let m = defined(&scene, key);
    assert_eq!(m.fields[0].1, 0.375);
    assert_eq!(&*m.fields[2].2.text, "0.25");
    assert_eq!(scene.materials.get(id).roughness, 0.375);
    assert_eq!(sources(&scene).drafted.uncommitted, 2);

    // Undone, the roughness is back and the albedo stays.
    hosted.revise(Revision::Undo).unwrap();
    let scene = frame(&mut hosted);
    let id = material(&scene, key);
    assert_eq!(scene.materials.get(id).roughness, 1.0);
    assert_eq!(fills(&scene)[0].1, Color::hex(0x808080));

    hosted.revise(Revision::Commit).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("let base = #808080"), "{text}");
    assert_eq!(sources(&frame(&mut hosted)).drafted, Drafted { undo: true, redo: true, uncommitted: 0, disk: false });

    // Redone and reverted: back to what was committed, and no file written.
    hosted.revise(Revision::Redo).unwrap();
    hosted.revise(Revision::Revert).unwrap();
    let scene = frame(&mut hosted);
    assert_eq!(scene.materials.get(material(&scene, key)).roughness, 1.0);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
}

/// Compared, the files as saved are drawn and the drafts are kept; any
/// other revision draws the drafts again first, and is not counted itself.
#[test]
fn comparing_draws_the_files_beneath_the_drafts() {
    let path = dir("compare").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let (key, saved) = fills(&scene)[0];
    let site = sources(&scene).get(key).unwrap().albedo.clone().unwrap();
    hosted.revise(Revision::Edit(site.edit("#808080"))).unwrap();
    hosted.revise(Revision::Close).unwrap();

    hosted.revise(Revision::Compare(true)).unwrap();
    let scene = frame(&mut hosted);
    assert_eq!(fills(&scene)[0].1, saved);
    assert_eq!(sources(&scene).edits, 2, "a comparison is not counted");
    assert_eq!(sources(&scene).drafted, Drafted { undo: true, redo: false, uncommitted: 1, disk: true });

    hosted.revise(Revision::Compare(false)).unwrap();
    let scene = frame(&mut hosted);
    assert_eq!(fills(&scene)[0].1, Color::hex(0x808080));
    assert!(!sources(&scene).drafted.disk);

    // An edit while compared is of the drafts, where its site is, and draws
    // them again.
    hosted.revise(Revision::Compare(true)).unwrap();
    let next = site.after(&site.edit("#808080")).edit("#404040");
    hosted.revise(Revision::Edit(next)).unwrap();
    let scene = frame(&mut hosted);
    assert_eq!(fills(&scene)[0].1, Color::hex(0x404040));
    assert!(!sources(&scene).drafted.disk);

    // So is a commit, which writes the drafts.
    hosted.revise(Revision::Compare(true)).unwrap();
    hosted.revise(Revision::Commit).unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("#404040"));
    let scene = frame(&mut hosted);
    assert_eq!(fills(&scene)[0].1, Color::hex(0x404040));
    assert!(!sources(&scene).drafted.disk);
}

/// Edits made together read the document once, after the last, which is
/// what is drawn; each is counted, and they are one step.
#[test]
fn edits_made_together_read_the_document_once() {
    let path = dir("together").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let key = fills(&scene)[0].0;
    let site = sources(&scene).get(key).unwrap().albedo.clone().unwrap();
    let first = site.edit("#808080");
    let second = site.after(&first).edit("#404040");
    let generation = hosted.generation();

    let said = hosted.revise_all([Revision::Edit(first), Revision::Edit(second), Revision::Close]);
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(hosted.generation(), generation + 1, "read once");
    let scene = frame(&mut hosted);
    assert_eq!(fills(&scene)[0].1, Color::hex(0x404040));
    assert_eq!(sources(&scene).edits, 3);
    assert_eq!(sources(&scene).drafted, Drafted { undo: true, redo: false, uncommitted: 1, disk: false });

    hosted.revise(Revision::Undo).unwrap();
    assert_eq!(fills(&frame(&mut hosted))[0].1, Color::hex(0x1d1d1d));
}

/// A save elsewhere before an edit is read in is found after it: reading
/// the drafts again is not a look at the files.
#[test]
fn a_save_elsewhere_is_found_after_an_edit() {
    let path = dir("saved_before_edit").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let key = fills(&scene)[0].0;
    let site = sources(&scene).get(key).unwrap().albedo.clone().unwrap();

    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    hosted.revise(Revision::Edit(site.edit("#808080"))).unwrap();
    assert!(hosted.changed());
}

#[test]
fn a_drafted_file_saved_elsewhere_drops_the_drafts() {
    let path = dir("saved_elsewhere").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let key = fills(&scene)[0].0;
    let site = sources(&scene).get(key).unwrap().albedo.clone().unwrap();
    hosted.revise(Revision::Edit(site.edit("#808080"))).unwrap();

    // Saved with a later stamp, as an editor would.
    let saved = format!("{DOC}// Saved in another editor.\n");
    std::fs::write(&path, &saved).unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    hosted.reload_if_changed(|_, _| {});
    let said: Vec<_> = hosted.take_notices().into_iter().map(|n| n.text().to_string()).collect();
    assert!(said.iter().any(|s| s.contains("saved elsewhere; 1 uncommitted")), "{said:?}");
    let scene = frame(&mut hosted);
    assert_ne!(fills(&scene)[0].1, Color::hex(0x808080));
    assert_eq!(sources(&scene).drafted, Drafted::default());
    assert!(hosted.revise(Revision::Commit).is_ok(), "nothing to write");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
}

/// The material of the fill drawn by `key`.
/// The material the finish of the node `key` names, as its tree says.
fn defined(scene: &Scene, key: Key) -> MaterialSource {
    let s = sources(scene);
    let o = &s.outline;
    let w = o.find(key, &s.get(key).expect("a finish of that key").element).expect("an element of that key");
    let finish = o.written[w].props.iter().find(|f| &*f.name == "finish").and_then(|f| f.derived.as_deref());
    let name = &scene.materials.get(material(scene, key)).name;
    literal::material(finish.expect("an explained finish"), name).expect("named in the file")
}

fn material(scene: &Scene, key: Key) -> MaterialId {
    scene
        .display
        .cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Rect { finish, key: k, .. } if *k == key => Some(finish.material),
            _ => None,
        })
        .expect("a fill of that key")
}

const OUTLINED: &str = r#"model { on: bool = true }

let gap = 2px

component pad {
  props { tint: colour = #808080 }
  model { lit: bool = false }
  let half = 5px
  scene {
    size = (10px, 10px)
    stack { size = (10px, 10px); finish = { albedo = tint } }
  }
}

scene {
  size = (100px, 40px)
  row {
    pin = 0px; gap = gap
    pad { id = a; lit = model.on }
    if model.on {
      text { content = "hi" }
    }
  }
}
"#;

#[test]
fn the_outline_is_every_element_as_written_and_inside_what_it_is_written_in() {
    let path = dir("outline").join("doc.fui");
    std::fs::write(&path, OUTLINED).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let o = &sources(&scene).outline;
    let names: Vec<(&str, Option<u32>, u32)> = o.written.iter().map(|w| (&*w.name, w.parent, w.line)).collect();
    assert_eq!(
        names,
        [("scene", None, 15), ("row", Some(0), 17), ("pad", Some(1), 19), ("stack", Some(2), 11), ("text", Some(1), 21)]
    );

    let scene_ = &o.written[0];
    assert_eq!((&*scene_.slots[0].name, &*scene_.slots[0].value), ("on", "true"));
    assert_eq!((&*scene_.lets[0].name, &*scene_.lets[0].written, &*scene_.lets[0].value), ("gap", "2px", ""));

    let row = &o.written[1];
    let gap = row.props.iter().find(|f| &*f.name == "gap").unwrap();
    assert_eq!((&*gap.written, &*gap.value), ("gap", "2px"));

    let pad = &o.written[2];
    assert_eq!(pad.id.as_deref(), Some("a"));
    assert!(pad.component.as_deref().is_some_and(|c| c.ends_with("doc.fui")));
    let lit = pad.slots.iter().find(|f| &*f.name == "lit").unwrap();
    assert_eq!((&*lit.written, &*lit.value), ("on", "true"));
    assert_eq!((&*pad.lets[0].name, &*pad.lets[0].written), ("half", "5px"));
    let tint = pad.props.iter().find(|f| &*f.name == "tint").unwrap();
    assert_eq!(&*tint.written, "#808080");

    // A click on what the stack drew finds the stack, and its box is laid out.
    let (key, _) = fills(&scene)[0];
    let at = o.of(key).expect("found");
    assert_eq!(&*o.written[at].name, "stack");
    assert_eq!(o.ancestry(at).collect::<Vec<_>>(), [3, 2, 1, 0]);
    let r = o.written[at].rect.expect("laid out");
    assert_eq!((r.w, r.h), (10.0, 10.0));
    assert_eq!(o.find(o.key(&o.written[at]).unwrap(), "stack"), Some(at));
    assert_eq!(o.find(o.key(&o.written[at]).unwrap(), "pad"), Some(2));
}

/// The text of a document with the rig's field `name` given `value` where a
/// frame of it says a field the document does not write goes.
fn inserted(name: &str, text: &str, field: &str, value: &str) -> String {
    let path = dir(name).join("doc.fui");
    std::fs::write(&path, text).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let edit = sources(&frame(&mut hosted)).rig.insert.edit(field, value);
    edit.apply(text).expect("the file is as the frame read it")
}

#[test]
fn a_rig_field_not_written_goes_below_the_last_one_written() {
    let text = "lighting {\n  ambient = 0.3 // dim\n}\nscene { size = (10px, 10px) }\n";
    let now = inserted("below", text, "exposure", "2.0");
    assert_eq!(now, "lighting {\n  ambient = 0.3 // dim\n  exposure = 2.0\n}\nscene { size = (10px, 10px) }\n");
    let text = "lighting { ambient = 0.3 }\nscene { size = (10px, 10px) }\n";
    let now = inserted("beside", text, "exposure", "2.0");
    assert_eq!(now, "lighting { ambient = 0.3; exposure = 2.0 }\nscene { size = (10px, 10px) }\n");
    let text = "lighting {\n  ambient = 0.3 }\nscene { size = (10px, 10px) }\n";
    let now = inserted("closed", text, "exposure", "2.0");
    assert_eq!(now, "lighting {\n  ambient = 0.3; exposure = 2.0 }\nscene { size = (10px, 10px) }\n");
}

#[test]
fn a_rig_field_where_there_is_no_block_goes_in_one_above_the_scene() {
    let text = "let a = 1\n\nscene { size = (10px, 10px) }\n";
    let now = inserted("no-block", text, "exposure", "2.0");
    assert_eq!(now, "let a = 1\n\nlighting {\n  exposure = 2.0\n}\n\nscene { size = (10px, 10px) }\n");
    // Not in a block for one scheme, which would light only that one.
    let text = "lighting dark { ambient = 0.3 }\nscene { size = (10px, 10px) }\n";
    let now = inserted("schemed", text, "exposure", "2.0");
    assert_eq!(now, "lighting dark { ambient = 0.3 }\nlighting {\n  exposure = 2.0\n}\n\nscene { size = (10px, 10px) }\n");
}

/// Every field of the rig is made where it is written: one the document
/// writes there, and one it does not of the literal the prelude writes, so
/// either is edited as a theme role is.
#[test]
fn every_rig_field_is_made_where_it_is_written() {
    use fairlightui_core::source::{How, UseOf};
    use fairlightui_lang::schema::{self, Prop};

    let path = dir("prelude-rig").join("doc.fui");
    std::fs::write(&path, "lighting { ambient = 0.3 }\nscene { size = (10px, 10px) }\n").unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let scene = frame(&mut hosted);
    let s = sources(&scene);
    assert_eq!(s.rig.written.iter().map(|n| &**n).collect::<Vec<_>>(), ["ambient"]);
    let mut fields: Vec<&str> = Vec::new();
    for u in &s.outline.uses {
        let UseOf::Rig(name) = &u.of else { continue };
        let How::Literal(site) = &u.derived.how else { panic!("`{name}` is made of {}", u.derived.written) };
        let file = if &**name == "ambient" { "doc.fui" } else { "prelude.fui" };
        assert!(site.file.ends_with(file), "`{name}` is written in {}", site.file);
        fields.push(name);
    }
    fields.sort();
    let mut all: Vec<&str> = schema::LIGHTING.iter().filter(|p| p.name != Prop::Normalize).map(|p| p.name.name()).collect();
    all.sort();
    assert_eq!(fields, all, "each once");
}

/// A draft the document cannot be read from, as a model initial value that
/// will not evaluate, leaves the last document read drawing, whose scenes
/// count only the edits it had seen: what they say is of older drafts. One
/// that reads again counts them all.
#[test]
fn a_scene_counts_the_edits_its_document_was_read_after() {
    let path = dir("unread").join("doc.fui");
    let src = "model { k: int = [1, 2][1] }\nscene { size = (10px, 10px) }\n";
    std::fs::write(&path, src).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let at = src.find("][1]").unwrap() as u32 + 2;
    let edit = |was: &str, now: &str| SourceEdit {
        file: path.display().to_string().into(),
        start: at,
        end: at + was.len() as u32,
        was: was.into(),
        now: now.into(),
    };

    let said = hosted.revise_all([Revision::Edit(edit("1", "5"))]);
    assert!(said.iter().any(|e| e.contains("5")), "the draft read: {said:?}");
    assert_eq!(sources(&frame(&mut hosted)).edits, 0, "a scene of the document before the edit");
    hosted.revise(Revision::Close).unwrap();
    assert_eq!(sources(&frame(&mut hosted)).edits, 0, "nor after a close, the drafts still unread");

    hosted.revise(Revision::Edit(edit("5", "0"))).unwrap();
    assert_eq!(sources(&frame(&mut hosted)).edits, 3);
}

#[test]
fn a_scene_carries_its_file_as_drafted_even_where_it_will_not_draw() {
    let path = dir("drafted-text").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let text = |scene: &Scene| sources(scene).text.as_ref().expect("the file's text").clone();
    let first = text(&frame(&mut hosted));
    assert_eq!((&*first.text, &*first.file), (DOC, path.to_str().unwrap()));

    // A frame that changes nothing shares the text it had.
    let again = text(&frame(&mut hosted));
    assert!(std::sync::Arc::ptr_eq(&first.text, &again.text));

    // Half a word typed, which does not parse: the last good picture, with
    // the text that would not draw.
    let at = DOC.find("stack {").unwrap() as u32;
    let typed = SourceEdit { file: first.file.clone(), start: at, end: at, was: "".into(), now: "sta".into() };
    hosted.revise(Revision::Edit(typed)).unwrap_or_else(|e| panic!("{e}"));
    let scene = frame(&mut hosted);
    let mut broken = DOC.to_string();
    broken.insert_str(at as usize, "sta");
    assert_eq!(&*text(&scene).text, broken);
    assert_eq!(fills(&scene).len(), 4, "still drawing the last good picture");

    hosted.revise(Revision::Close).unwrap();
    hosted.revise(Revision::Undo).unwrap();
    assert_eq!(&*text(&frame(&mut hosted)).text, DOC);
}

/// Every scene of one reading of the document says the same one, however
/// many frames are built from it, and a scene after anything that reads it
/// again says another: what a page finds of where its literals are and
/// what they are written for is kept that long.
#[test]
fn a_reading_lasts_until_the_document_is_read_again() {
    let path = dir("reading").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let reading = |hosted: &mut Hosted, t: f64| sources(&hosted.frame(t, &mut FixedMetrics::default())).reading;
    let first = reading(&mut hosted, 0.0);
    assert_eq!(reading(&mut hosted, 0.5), first, "a frame later");

    let scene = frame(&mut hosted);
    let site = sources(&scene).get(fills(&scene)[0].0).unwrap().albedo.clone().unwrap();
    hosted.revise(Revision::Edit(site.edit("#808080"))).unwrap();
    let edited = reading(&mut hosted, 0.0);
    assert_ne!(edited, first, "an edit");

    // An edit that will not read leaves the last reading drawing.
    let file = sources(&frame(&mut hosted)).text.as_ref().unwrap().file.clone();
    let half = SourceEdit { file, start: 0, end: 0, was: "".into(), now: "sta".into() };
    assert!(hosted.revise(Revision::Edit(half)).is_err());
    assert_eq!(reading(&mut hosted, 0.0), edited, "a draft that would not read");
    hosted.revise(Revision::Undo).unwrap();
    let undone = reading(&mut hosted, 0.0);
    assert_ne!(undone, edited, "an undo");

    hosted.revise(Revision::Compare(true)).unwrap();
    let compared = reading(&mut hosted, 0.0);
    assert_ne!(compared, undone, "the files beneath the drafts");
    hosted.revise(Revision::Compare(false)).unwrap();
    let drafts = reading(&mut hosted, 0.0);
    assert_ne!(drafts, compared, "the drafts again");

    hosted.set_scheme(fairlightui_core::ui::Scheme::Light);
    let light = reading(&mut hosted, 0.0);
    assert_ne!(light, drafts, "another scheme");

    std::fs::write(&path, format!("{DOC}// Saved in another editor.\n")).unwrap();
    let f = std::fs::File::options().write(true).open(&path).unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
    hosted.reload_if_changed(|_, _| {});
    assert_ne!(reading(&mut hosted, 0.0), light, "a save from elsewhere");
}

#[test]
fn a_reading_made_by_edits_alone_keeps_the_origin_of_the_one_before() {
    let path = dir("origin").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let read = |hosted: &mut Hosted| {
        let s = sources(&hosted.frame(0.0, &mut FixedMetrics::default())).clone();
        (s.reading, s.origin)
    };
    let (first, origin) = read(&mut hosted);
    assert_eq!(origin, first, "opened");

    // Edits, a close and a commit, each read again or not, all of one origin.
    let scene = frame(&mut hosted);
    let site = sources(&scene).get(fills(&scene)[0].0).unwrap().albedo.clone().unwrap();
    hosted.revise(Revision::Edit(site.edit("#808080"))).unwrap();
    let (edited, from) = read(&mut hosted);
    assert_ne!(edited, first);
    assert_eq!(from, first, "an edit");
    let site = site.after(&site.edit("#808080"));
    hosted.revise_all([Revision::Close, Revision::Edit(site.edit("#909090")), Revision::Commit]);
    assert_eq!(read(&mut hosted).1, first, "a close, an edit and a commit");

    // Anything else starts another.
    hosted.revise(Revision::Undo).unwrap();
    let (undone, from) = read(&mut hosted);
    assert_eq!(from, undone, "an undo");
    hosted.revise(Revision::Compare(true)).unwrap();
    let (compared, from) = read(&mut hosted);
    assert_eq!(from, compared, "the files beneath the drafts");
    hosted.revise(Revision::Compare(false)).unwrap();
    let (drafts, from) = read(&mut hosted);
    assert_eq!(from, drafts, "the drafts again");
    hosted.set_scheme(fairlightui_core::ui::Scheme::Light);
    let (light, from) = read(&mut hosted);
    assert_eq!(from, light, "another scheme");
    let wrong = SourceEdit { was: "#nothing".into(), ..site.edit("#a0a0a0") };
    assert!(hosted.revise(Revision::Edit(wrong)).is_err());
    let now = sources(&frame(&mut hosted)).text.as_ref().unwrap().text.clone();
    let at = now.find("#").unwrap() as u32;
    let file = sources(&frame(&mut hosted)).text.as_ref().unwrap().file.clone();
    let swap = |was: &str, now: &str| SourceEdit { file: file.clone(), start: at, end: at + was.len() as u32, was: was.into(), now: now.into() };
    let was = &now[at as usize..at as usize + 7];
    let refused = SourceEdit { was: "#zzzzzz".into(), ..swap(was, "#123456") };
    hosted.revise_all([Revision::Edit(swap(was, "#123456")), Revision::Edit(refused)]);
    let (after, from) = read(&mut hosted);
    assert_eq!(from, after, "a batch with an edit refused");
}

#[test]
fn while_the_text_is_typed_into_a_scene_says_only_the_text() {
    let path = dir("typing").join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap());
    hosted.set_sources(true);
    let pause = std::time::Duration::from_millis(100);
    hosted.set_typing_pause(pause);
    let scene = frame(&mut hosted);
    assert!(sources(&scene).explained);
    assert_eq!(hosted.explained_in(), None);

    // Typed: the text, counted, and nothing else, until the pause is over.
    let file = sources(&scene).text.as_ref().unwrap().file.clone();
    hosted.revise(Revision::Edit(SourceEdit { file, start: 0, end: 0, was: "".into(), now: "// typed\n".into() })).unwrap();
    assert!(hosted.explained_in().is_some_and(|left| left > std::time::Duration::ZERO && left <= pause));
    let typed = frame(&mut hosted);
    let s = sources(&typed);
    assert!(!s.explained, "typed into");
    assert!(s.outline.written.is_empty() && s.picked.is_empty());
    assert!(s.text.as_ref().unwrap().text.starts_with("// typed\n"));
    assert_eq!(s.edits, 1);
    assert_eq!(s.drafted.uncommitted, 1);

    // A literal rewritten as another, as a slider does, is not typing,
    // but the pause still has to pass.
    let site = sources(&scene).get(fills(&scene)[0].0).unwrap().albedo.clone().unwrap();
    let moved = site.after(&SourceEdit { file: site.file.clone(), start: 0, end: 0, was: "".into(), now: "// typed\n".into() });
    hosted.revise(Revision::Edit(moved.edit("#808080"))).unwrap();
    assert!(!sources(&frame(&mut hosted)).explained);

    std::thread::sleep(pause);
    assert_eq!(hosted.explained_in(), Some(std::time::Duration::ZERO), "due");
    let paused = frame(&mut hosted);
    assert!(sources(&paused).explained, "paused");
    assert!(!sources(&paused).outline.written.is_empty());
    assert_eq!(hosted.explained_in(), None);

    // And a slider's edit alone is said in full at once.
    let site = sources(&paused).get(fills(&paused)[0].0).unwrap().albedo.clone().unwrap();
    hosted.revise(Revision::Edit(site.edit("#909090"))).unwrap();
    assert_eq!(hosted.explained_in(), None);
    assert!(sources(&frame(&mut hosted)).explained);
}
