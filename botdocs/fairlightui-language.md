# fairlightui — a declarative UI language (design sketch, revision 2)

Still not built. Revision 1 was written on 2025-08-19, before the viewer became
a library, before `dim` and anisotropy existed, and before there was a second
and third demo to read the requirements off. This revision keeps most of rev 1
and corrects the parts the intervening work falsified.

The goal is unchanged: a **faster loop for trying UI ideas**, and eventually the
thing that replaces `.slint`. Edit a file, see the result, no Rust compile.

---

## 0. What this revision concludes

Six changes of position, each argued below:

1. **The parser is not the cost.** The registry and the property bag are, and
   they are about three quarters of the work. Rev 1 sized this by the grammar,
   which was the easy part.
2. **The retained thing is the AST, not the tree.** Parse when the file's mtime
   moves; evaluate every frame. Rev 1's diagram implied a parse per frame.
3. **Rev 1's generic apply is incomplete.** `SetValue` is covered; `Activate`
   is not, and the compressor's own tab row is the counterexample. §9.
4. **There is a slice worth building before any of the interactive milestones**
   — a document that carries only `lighting`, `materials` and literal-valued
   nodes. It has no expressions, no model, no `for`, and it discharges the M1d
   exit criterion ("a palette or rig change is visible without a rebuild") on
   its own. §11.
5. **The language freezes the widget property contracts,** which are currently
   inconsistent in ways that are invisible in Rust and would not be invisible in
   a document. Fix them first. §8.
6. **Bespoke grammar, and now for a second reason.** `fairlightui-core` has
   exactly one dependency and is meant to move to its own repository. A KDL
   crate in that graph is a cost rev 1 did not count.

---

## 1. What changed underneath since rev 1

| | then | now | consequence for the language |
| --- | --- | --- | --- |
| hosting | a viewer binary with the demo compiled in | `fairlightui_view::App` + `run`, documented in `fairlightui-demos.md` | a `.fui` file is one more `impl App`, not a new host. ~40 lines. |
| hot reload | proposed | `SceneFile` re-reads a `.flui` every frame and keeps the last good scene on a failed read | the reload *shape* is built and proven; only the source format changes |
| appearance | albedo, emission, material, elevation, profile | plus `Surface::dim`, `Material::anisotropy`, `Material::grain` | three more property names, and `dim` matters because it is how a document greys a subtree out |
| materials | a fixed table | still fixed in `theme`, but demos extend it (`showcase.rs`'s `demo_material`) | a document needs a `materials { }` block or it cannot say anything the theme did not anticipate |
| demos | one | compressor, mixer, showcase, scale, stages | enough to read requirements off rather than guess |
| cost of a rebuild | asserted | measured, `examples/stages.rs` | §5 |

Two things did *not* change and are load-bearing: intents are still addressed by
id with no callbacks anywhere, and `App::scene` still takes `&self` so a frame is
still a pure function of the model. The whole argument in §5 rests on those.

---

## 2. The alternatives, restated honestly

Rev 1 named one: `libloading` reload of the Rust `view()`. There are now three,
and the middle one is already working.

**A dylib reload.** Full expressiveness, no language. Still genuinely cheaper,
still a ~10s rebuild that drags the crate graph behind it, still a `.so` that
cannot be diffed or generated.

**A `.flui` generator.** This works *today* with no new code: write a `Scene`
with `fairlightui_io::write`, leave `fairlightui-view scene.flui` open, and it
picks the change up on the next frame. Anything that can emit postcard can drive
the renderer. What it cannot do is respond to a gesture — there is no model for
an intent to land in — so it is a picture, not a program. For palette and rig
work that is often enough, which is worth knowing before writing a parser.

**A `.fui` document.** The subject of this file. It is worth it for the reason
rev 1 gave: eventually something has to describe a UI without being a Rust
crate, and neither of the other two ever will.

---

## 3. Where it sits now

```
compressor.fui --parse--> AST --eval(model, t)--> Tree
                                                   |
                              layout::solve <-------+
                                                   v
                                          display::flatten
                                                   v
                                              Scene ----> renderer
                                                    \---> .flui  (--dump)
                                                    \---> .png   (--png)
```

`.fui` is source, `.flui` is the rendered artifact, and the arrow from `Scene`
outward is the part rev 1 undersold: everything downstream of `Scene` already
exists and already has a test harness. §10.

**Crate placement.** `fairlightui-lang`, depending on `fairlightui-core` and
`fairlightui-widgets`; `fairlightui-view` depends on it. No cycles. It must
carry no parser dependency of its own — see §0 item 6 — which a hand-written
recursive descent satisfies.

---

## 4. Hotloading, concretely

This is the part rev 1 left as "L5: file watch, reload, errors rendered
in-window". Here is what it actually is.

### The retained thing is the AST

```rust
pub struct Document {
    path: PathBuf,
    /// Reparsed when the file's mtime moves, not per frame.
    ast: RefCell<Ast>,
    mtime: Cell<SystemTime>,
    /// The last display list that evaluated cleanly, so an error can be drawn
    /// over the scene the user was looking at.
    last: RefCell<Scene>,
    error: RefCell<Option<Diagnostic>>,
    model: Model,
}
```

`App::scene` stats the file, reparses only if it moved, then evaluates. Parsing
a few kilobytes per frame would not actually hurt, but evaluating per frame and
parsing per change is the honest split and it keeps the diagnostic stable across
frames instead of being recomputed.

`RefCell` inside `scene(&self, ..)` is the pattern `SceneFile` already uses, so
this is not a new shape.

**Poll the mtime; do not add `notify`.** The host already runs an unthrottled
redraw loop, a `stat` is microseconds, and a watcher is a dependency plus a
thread plus the editor-writes-twice problem. If polling ever shows up in
`stages.rs`, revisit.

### Two failure modes, and they are different

- **Parse or evaluation failed.** Keep the previous AST and the previous scene,
  draw the diagnostic over it, and keep hit-testing the previous display list so
  the UI stays live while the file is broken. In an edit-see loop a syntax error
  is a normal state, not an exception.
- **The file was caught half-written.** Same handling, and `SceneFile` already
  demonstrates it: a torn read shows the last good scene for one frame rather
  than flickering.

### The error overlay is cheap, because the primitives exist

`DisplayList` is `{ cmds: Vec<Cmd>, semantics, viewport }` with public fields,
and `cmds` is in painter's order. So the overlay is: flatten a small tree of one
`Node::fill` panel plus a `Node::text` per line, append its `cmds` to the last
good list, and leave `semantics` alone so the controls underneath still route.
About thirty lines and no renderer work at all.

Colour note: the panel's albedo still has to be a possible surface, so a dark
red like `#3a2020` and not `#200000`. The language's own error reporting is
subject to the language's own rules, which is a good sign.

### One wrinkle that will bite

`run_with` computes the window's natural size **once**, from `app.scene(0.0)`,
and `Host` holds it for the process lifetime:

```rust
let natural = app.scene(0.0, &mut metrics).display.viewport;   // lib.rs:239
...
let fit = Fit::contain(self.natural, target);                  // lib.rs:532
```

Edit `scene 840 x 408` to `scene 900 x 500` and the window will not resize — the
new viewport is letterboxed into the old one and everything silently shrinks.
The fix is for `Host` to read `scene.display.viewport` each frame and update
`natural` when it changes (and, on a window, request the new inner size). It is
small, it belongs in `fairlightui-view` rather than in the language, and it is
the kind of thing that is obvious once and confusing forever afterwards.

### What the document gets in scope

`App::scene` is handed `t`, and the demos use it: the compressor's meters are
`(t * 0.6).sin() * 0.5 + 0.5`. A document with no clock cannot show a moving
meter, which is most of what makes a UI screenshot look alive. So `t` is a
binding and `sin`/`cos` join the function set — and that is where it stops.
Everything past a sine wave is the model's job, computed in Rust before the
document sees it.

---

## 5. Why it is still far smaller than Slint's language

The three reasons from rev 1 stand, and the third is now measured rather than
asserted.

**No callbacks.** A control declares an `id`; the application decides what it
means. No closure ever enters the document, which is the same property that
keeps the display list serializable.

**No two-way binding.** The model is the single writer. Bindings are reads.

**No reactivity**, because the document is re-evaluated every frame — and the
frame has room. `cargo run --release -p fairlightui-view --example stages`,
measured on this machine today:

```
 sliders   build us  layout us flatten us       cmds
      32         14        166          7        129
     128         59        592         25        513
     512        258       2883         97       2049
```

At 129 commands — already busier than the compressor — building the tree is
**14 of 187 microseconds**, 7% of the frame's CPU. An interpreter ten times
slower than the Rust build stage takes the frame from 187us to 327us, which is
2% of a 16.7ms budget. Slint spends a property dependency graph, change tracking
and invalidation to avoid a cost that is not there.

That is most of what makes a UI language a compiler, and we are not paying for
any of it.

---

## 6. Syntax

The grammar is rev 1's, plus three top-level blocks:

```
document := item*
item     := element | control | model-block | lighting-block | materials-block
element  := IDENT arg* prop* block?
prop     := IDENT ':' expr
block    := '{' item* '}'
control  := 'if' expr block ('else' block)?
          | 'for' pattern 'in' expr block
expr     := literal | path | call | unary | binary | '(' expr ')'
path     := IDENT ('.' IDENT | '[' expr ']')*
literal  := number | dimension | string | bool | color
dimension:= number ('px' | '%' | 'db')
color    := '#' hex
```

Recursive descent, spans on every node, errors that point at a character in the
file the user just typed. Two or three days, and that is the *cheap* part —
see §7.

### What it reads like, written against today's theme and widget set

```
// compressor.fui

lighting {
    key_azimuth:   7deg
    key_elevation: 55deg
    key_intensity: 1.05
    ambient:       0.14
    exposure:      1.0
    normalized:    true
}

materials {
    // The standard table is in scope by name; this adds to it.
    lens_hard { roughness: 0.10  specular: 0.7 }
}

model {
    input:   0.5
    attack:  0.12
    release: 0.12
    knee:    0.2
    ratio:   0.08
    tab:     0
}

scene 840 x 408 {
    row w:840 h:340 gap:1 clip albedo:#343434 {

        panel w:200 {
            column pin:0 justify:center {
                knob {
                    id:     input
                    label:  "INPUT"
                    accent: theme.accent_input
                    value:  model.input
                    size:   100px
                    range:  -36db .. 36db
                }
            }
        }

        // A recess, which is a negative elevation and a groove, not a colour.
        box grow:1 albedo:theme.bg_inset elevation:-1px profile:groove(2px) {
            row pin:0 gap:8 padding:6 justify:center {
                for m in meters {
                    stereo_meter label:m.name accent:m.accent
                                 left:m.left right:m.right marks:db_scale
                }
            }
        }

        panel w:200 {
            column pin:0 padding:8 gap:4 justify:center {
                heading "RESPONSE" size:9px

                for p in params {
                    slider {
                        id:    p.id
                        label: p.label
                        unit:  p.unit
                        value: model[p.id]
                        range: p.min .. p.max
                    }
                }
            }
        }
    }

    row at:(6px, 300px) gap:4 {
        for (i, name) in ["MAIN", "CONFIG", "FX"] {
            button text:name id:btn[i] group:tab index:i
        }
    }
}
```

Note what is absent: no `callback`, no `<=>`, no property declarations, no
component signature. Note also `group:tab index:i` on the button, which is new
and is §9.

**The document must not invent a second way to describe colour.** `albedo:` and
`accent:` mean `Albedo` and `Emission`, with the same range rules, and a value
outside them is a diagnostic and not a clamp. A language that quietly accepted
what Rust rejects would fork the model.

---

## 7. Where the work actually is

Rev 1 sized this project by its grammar. That was wrong. Rough shape of a first
cut, in lines:

| | | |
| --- | ---: | --- |
| lexer, parser, spans | ~600 | the part rev 1 costed |
| `Value`, evaluation, diagnostics | ~400 | |
| property bag: typed extraction with per-property errors | ~300 | `props.f32("value")`, `props.emission("accent")`, `props.id("id")` |
| adapters for ten widgets | ~400 | the tedious part |
| style vocabulary onto `Style`'s builders | ~200 | nearly mechanical; `Style` already has the names |
| model block, id-to-slot map, generic apply | ~150 | |
| viewer integration, mtime, error overlay | ~200 | |

Call it 2000 lines and one to two weeks. The parser is a fifth of it.

### The registry should be extensible from the start

Rev 1's open question 3 asked whether the widget set is fixed in Rust, and
answered "fixed first". The better answer costs almost nothing:

```rust
pub type Ctor = fn(&mut Builder, &Props) -> Result<NodeId, Diagnostic>;

pub struct Registry { by_name: HashMap<&'static str, Ctor> }

impl Registry {
    pub fn standard() -> Registry;                       // the ten below
    pub fn insert(&mut self, name: &'static str, c: Ctor);
}
```

An application then authors in `.fui` and still uses its own widgets, which is
the difference between a toy and a thing the wavetable editor could eventually
use. It is a `HashMap` and a function pointer; the constraint that makes it work
is that a widget constructor is already `fn(Build, Spec) -> NodeId` with no
state.

The standard registry, which is the whole of `fairlightui-widgets` today:
`panel`, `knob`, `meter_bar`, `scale_mark`, `stereo_meter`, `response_slider`,
`config_slider`, `toolbar_button`, `heading`. Nine, plus the structural
`box`/`row`/`column`/`stack` that map onto `Style` directly.

---

## 8. What the language freezes, and what to fix before it does

A document turns internal call-site conventions into user-facing contracts. Four
of them should not be frozen as they stand.

**Labels are `&'static str`.** `Knob.label`, `ConfigSlider.label`/`unit`,
`StereoMeter.label` and its `marks: &[(&'static str, f32)]` all require a
literal that outlives the program. A document's strings are read at runtime, so
none of them can be passed. `Str` already exists for exactly this and already
handles both cases without allocating for literals; the change is
`&'static str` to `impl Into<Str>` across the widget structs, plus owning
`StereoMeter::marks`. Small, mechanical, and a hard prerequisite.

**`value` means two different things.** `Knob.value` is normalized 0..1 and
`min_db`/`max_db` only label it. `ConfigSlider.value` is in *display* units and
`min`/`max` are the range — which is why `demo.rs` has `to_range(n, lo, hi)` at
the slider call sites and passes `m.input` raw to the knob. In Rust that is a
two-line inconsistency. In a document it is a rule an author has to memorise per
widget. Make every control take a normalized `value` plus a display range, and
let the widget do the mapping it is already doing internally anyway.

**A knob can only be in dB.** `knob` formats its readout with `readout_of(db)`
and has no `unit`. Anything else — Hz, ms, a ratio — cannot be a knob. Fine
while the only UI is a compressor; not fine as a published vocabulary.

**`Albedo::hex` panics rather than reporting.** It is `const fn`, so its range
check is a compile error in Rust and a *panic* at runtime, which is exactly what
an interpreter must not do. `ALBEDO_FLOOR` and `ALBEDO_CEILING` are public so
the check is reproducible, but the two message strings live inside `hex` and
would be duplicated. Either add a `pub fn albedo_from_hex(u32) -> Result<Albedo,
_>` that the interpreter calls, or duplicate the wording and pin the agreement
with a test that catches the panic and compares. Either is fine; drifting
wording between the compiler's error and the interpreter's is not.

**Ids hash one way.** `Id::new` is FNV-1a into a `u64`, so an `Action` cannot be
turned back into the name the document wrote. Evaluation must build an
`Id -> slot` map alongside the tree. Trivial, and rev 1's `model[id] = v`
notation hid it.

---

## 9. Rev 1's generic apply does not cover buttons

Rev 1 wrote:

```rust
Action::SetValue { id, normalized } => model[id] = normalized,
Action::Activate { id }            => model[id] = 1.0,
```

The first line is right and it is most of a plugin UI: every knob and slider,
covered, with no application code. The second line is wrong for the compressor's
own tab row, where activating button *i* must write `tab = i`, not `1.0`.

The generic apply cannot invent that. Something in the document has to declare
what an activation writes, and it has to be *data*, or the no-closures property
is gone. The minimal form:

```
button text:name id:btn[i] group:tab index:i     // radio: activate writes i to model.tab
button text:"BYP"  id:byp   toggles:bypass       // toggle: activate flips model.bypass
```

Two declarations covering radio groups and toggles, which between them are
essentially every button in an audio UI. A momentary trigger keeps rev 1's
`= 1.0`.

This is worth getting right because L4 — a `.fui` that is interactive with no
Rust at all — is the milestone that makes the whole thing worth having, and a
tab row that does not switch tabs is a demo that does not demo.

---

## 10. What the language gets for free

Everything downstream of `Scene` already works and already has a harness, so a
document inherits all of it the moment it can produce one:

| | |
| --- | --- |
| `fairlightui-view doc.fui --png out.png` | golden images in CI, no display server |
| `--dump out.flui` | a document compiles to the transport format |
| `--zoom`, `--size`, `--frames` | the same flags every host answers |
| `display.snapshot()` | layout regression tests over a *document*, in microseconds |
| `fairlightui_test::Audit` | touch targets and legend sizes checked on a document nobody compiled |
| `Ui::event` over a `Vec<Event>` | gestures against a document, headless |

That last row is the interesting one. The UX-audit harness becomes usable by
someone who does not build the toolkit, which is a larger payoff than the edit
loop and rev 1 did not mention it.

---

## 11. Revised milestones

Rev 1 had five. This adds an L0 in front, and L0 is the one to build if only one
gets built.

| # | content | exit criterion |
| --- | --- | --- |
| **L0** | Parser, `lighting` and `materials` blocks, structural elements, literal values only, no expressions and no model. | **Discharges M1d.** A palette or rig change is visible without a rebuild. This is the slice with the best ratio of usefulness to work, and it needs none of §8's fixes except the `Str` one. |
| L1 | The widget registry and the property bag. | The compressor renders from a `.fui` with every value a literal. |
| L2 | Expressions, `model` reads, `model` block, `t`. | Values track the model, and the meters move. |
| L3 | `if` and `for`. | The four config sliders are a loop; the tab row is a loop. |
| L4 | Generic apply: `SetValue` by slot, `Activate` by group/toggle (§9). | A `.fui` alone is interactive. Drags and clicks work with no Rust. |
| L5 | mtime reload, error overlay, viewport tracking (§4). | Save the file and see the change; a typo shows a message rather than a crash or a blank window. |

L0 is separable and shippable. L4 is the one that makes it worth having; L5 is
the one that makes it pleasant.

---

## 12. Cost, and where this sits against the rest of the plan

One to two weeks for L1 through L5, of which L0 is two or three days.

It should not be next. The one open unknown in the whole project is M4a —
baseview pinned to `raw-window-handle` 0.5 against wgpu 24's 0.6 — and nothing
ships until that is answered. After it, M4 (port the compressor, delete Slint
from `synth4-effects`) is what the toolkit exists for.

The honest sequencing is: spike M4a, ship M4, then build L0 during the pixel and
palette work where it pays for itself immediately, and L1-L5 after the plugin is
out. The §8 fixes are worth doing earlier than that regardless — the `Str` and
`value`-convention ones improve the Rust API on their own merits, and doing them
under the language's pressure is how they get done at all.

---

## 13. Open questions, revised

Rev 1 asked four. Two are now answered.

- ~~**Bespoke grammar or KDL?**~~ **Bespoke.** Rev 1's reason stands —
  expressions are the core of this language and every general-purpose format
  makes them second-class, with error offsets you must map back through the host
  format. The new reason is the dependency: `fairlightui-core` has exactly one,
  and the crate is meant to be extracted to its own repository.
- ~~**Does the document declare the widget set, or is it fixed in Rust?**~~
  **A registry, extensible from the start.** §7. It costs a `HashMap` and buys
  the case where an application authors in `.fui` and keeps its own widgets.
- **Is the model dynamic or typed?** Still open, still leaning dynamic. A
  `Value` tree keeps the loop fast and needs no codegen; a typed binding to a
  Rust struct could come later as a derive, checked at load rather than compile.
- **User-defined components?** Still deferred, and the trigger now has a name.
  `mixer.rs`'s four channel strips are a `for` over an index, exactly as rev 1
  predicted — its `master` is a *different* strip and would be written out. The
  case a `for` cannot express is the same subtree appearing in two unrelated
  places, which no product UI here has yet. `showcase.rs` does have it, twenty
  times, in `cell`/`label`/`toggle` — but the showcase is a toolkit exhibit, not
  a UI anyone would author in a document.
- **One file or many?** Still no `import` until there is a second screen.
- **New: does a document own its window's size?** §4 says the viewport must be
  re-read per frame for reload to behave. Whether an edit should *resize a live
  window* or only re-fit is a judgement call nobody has had to make yet.
