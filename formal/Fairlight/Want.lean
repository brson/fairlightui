import Fairlight.Ty

/-!
# What a property accepts

A property's `Want`, and the two halves of deciding whether something
satisfies it: `satisfies`, the check pass's, of a type at load, and
`accepts`, the reader's, of a value when a frame reads it.

| Lean | Rust |
|------|------|
| `Want` | `schema::Want`, the wants below |
| `satisfies` | `check::satisfies`, whether it is `Ok` |
| `accepts` | `Props::read` of a bag holding the value, whether it is `Ok` |
| `dimOf` | `props::dim_of`, whether it is `Some` |

Modelled are the wants `Props::read` reads: the numbers and lengths,
strings, booleans, names, settings, lists, pairs, edges and corners, and a
motion, a profile, a finish and a material. Of the last four the reader
also holds magnitudes to bounds -- a spring's time above zero, a rim angle
below a right angle -- which the model, having no magnitudes, does not:
`reads` is whether the value is read for some magnitudes. A finish and a
material are the table's, which the model has as `Value.finish` and
`Value.material`. A name where a material goes is read as the default
material, and said: what the reader says is a refusal here, as what the
check pass says is, and `satisfies` refuses a name or a string there.

A form's arguments, a gradient's and a finish's or an edge's fields are
held to their places' wants by `satisfies`, of their types, as where they
are written: the same table the readers read by (`tagWants`). A pair,
edges, corners and an outline take a list of known length (`Ty.tuple`),
each element held to its place, and refuse one of any length.

A colour, an albedo and a side of an `edge` are modelled as what a form's
argument or a finish's field is held to, and read as the whole's reader
reads them (`partReads`); a form's arguments are read by the table
`check::tagged` keeps (`tagWants`, `formOk`). A travel, its distance (an
extent), an outline and a carve are read by accessors of their own,
`Props::control`, `build::outline_of` and `Props::carves`, which the model
transcribes as it does `Props::read`. Left out is a grain, which a
material's table reads.

An `Ident` is read as `scoped_id` reads one in a document, outside any
instance, where `self` names something.
-/

namespace Fairlight

inductive Want where
  | ratio | int | length | dim | angle | duration
  | str | bool | list | ident
  | oneOf (names : List String)
  | pair | edges | corners
  | motion | profile | finish | material
  /-- What a form's argument or a finish's field is: a colour, an albedo, and
  one side of an `edge` profile. No property is one; `check` holds a part to
  one, and the reader reads the part as the whole's reader does. -/
  | colour | albedo | edge
  /-- `vertical(d)` or `horizontal(d)`, a control's travel. -/
  | travel
  /-- A travel's distance: a length, `own`, or `own` less a length. No
  property is one; a travel's argument is. -/
  | extent
  /-- A width and a finish, `(1px, theme.bg_panel)`. -/
  | outline
  /-- Another node's outline to cut out: a record of `by` and an optional
  `gap`, `fillet` and `edge`, or a list of them. -/
  | carve
  deriving DecidableEq, Repr, Inhabited

namespace Want

/-- The wants a position that takes some word, not known which, may be
satisfied by: `satisfies`'s rule for `Ty::Word`. -/
def takesWord : Want → Bool
  | .oneOf _ | .ident | .dim | .pair | .motion | .profile | .edge | .travel | .extent => true
  | _ => false

/-- The want each of a list's elements is held to, where the list is one of
a pair, edges or corners. -/
def each : Want → Want
  | .pair => .dim
  | _ => .length

/-- Whether the want is held of each of a list, so that `satisfies` asks it
again of a part, or of the same number, under `each`. -/
def isListed : Want → Bool
  | .pair | .edges | .corners => true
  | _ => false

/-- How many a list of a pair, edges or corners may hold. -/
def counts : Want → List Nat
  | .pair => [2]
  | .edges => [1, 2, 4]
  | _ => [4]

end Want

/-- How many carves a box has at most: `relief::MAX_CARVES`. -/
def maxCarves : Nat := 8

def numberIn (ok : List Unit) : Ty → Bool
  | .num .unknown => true
  | .num (.known u) => ok.contains u
  | .int => ok.contains .none
  | _ => false

/-- The four edges' names, which a record holding edges has and no other. -/
def edgeNames : List String := ["left", "top", "right", "bottom"]

/-- `is_edges`: four fields, which are the four edges. -/
def isEdges (fs : Fields) : Bool :=
  fs.length == 4 && edgeNames.all fun n => fs.hasKey n

/-- `satisfies w .str`, which a string of known text otherwise is. -/
def satisfiesStr : Want → Bool
  | .ident | .str | .oneOf _ => true
  | _ => false

/-- The names and the tags of calls a motion is written as. -/
def motionForms : List String × List String := (["none"], ["spring"])

/-- The names and the tags of calls a profile is written as. -/
def profileForms : List String × List String := (["flat", "dome"], ["bevel", "groove", "dome", "cylinder", "edge"])

/-- A carve's field `k`'s want, if a carve has the field. -/
def carveWant (k : String) : Option Want :=
  if k == "by" then some .ident
  else if k == "gap" || k == "fillet" then some .length
  else if k == "edge" then some .edge
  else none

/-- `check::tagged`'s table, which the readers read by: the want of each
argument of a form `g` where `w` is wanted, every one past the first
optional. -/
def tagWants (w : Want) (g : String) : Option (List Want) :=
  match w with
  | .profile =>
    if g == "bevel" || g == "groove" then some [.length]
    else if g == "dome" then some [.angle]
    else if g == "cylinder" then some [.oneOf ["horizontal", "vertical"], .angle]
    else if g == "edge" then some [.edge, .edge, .edge, .edge]
    else none
  | .motion => if g == "spring" then some [.duration, .ratio] else none
  | .travel => if g == "vertical" || g == "horizontal" then some [.extent] else none
  | _ => none

/-- The want of a finish's field `k`, if a finish has one. -/
def finishWant (k : String) : Option Want :=
  if k == "albedo" then some .albedo
  else if k == "emission" then some .colour
  else if k == "material" then some .material
  else none

/-- Whether an edge's field `k` is one of its measures, a length or a
percentage. -/
def edgeMeasure (k : String) : Bool := k == "cove" || k == "round" || k == "meet"

/-- Whether a type is one of the forms: a name among the names, or a call
among the tags, whatever its arguments, which were checked where it was
written. -/
def isForm (forms : List String × List String) : Ty → Bool
  | .ident n => forms.1.contains n
  | .tagged g _ => forms.2.contains g
  | _ => false

mutual

/-- `check::names_one`: whether a type is of what names an id, a name, a
word or a string. -/
def Ty.namesOne : Ty → Bool
  | .ident _ | .word | .str | .lit _ | .unknown => true
  | .either ts => Tys.allNameOne ts
  | _ => false

def Tys.allNameOne : Tys → Bool
  | .nil => true
  | .cons t ts => t.namesOne && Tys.allNameOne ts

end

/-- `props::id_parts`: a name or a string, or either with a whole number. -/
def idOk : Value → Bool
  | .name _ | .str _ => true
  | .tuple [.name _, .int] | .tuple [.str _, .int] => true
  | _ => false

mutual

/-- Whether the check pass lets a type through where `w` is wanted.

The order is the Rust's: an unknown is silence, a word is any word, a union
is each of its members, and a string of known text is a string except where
its text is matched against a setting's. -/
def satisfies (w : Want) (t : Ty) : Bool :=
  match t with
  | .unknown => true
  | .word => w.takesWord
  | .either ts => satisfiesAll w ts
  | .lit text => match w with
    | .oneOf names => names.contains text
    | w => satisfiesStr w
  | t => match w with
    | .ratio => numberIn [Unit.none] t
    | .int => (t matches .int | .num .unknown)
    | .length => numberIn [.px] t
    | .dim => t == .ident "auto" || numberIn [.px, .pct] t
    | .angle => numberIn [.deg] t
    | .duration => numberIn [.ms] t
    | .str => t == .str
    | .bool => t == .bool
    | .pair => t == .ident "auto" || listed .pair t
    | .edges => match t with
      | .record fs => isEdges fs && satisfiesFields .length fs
      | t => listed .edges t
    | .corners => listed .corners t
    | .list => (t matches .list _)
    -- An id is a name or a string, or either with an index, `(cell, i)`.
    | .ident => match t with
      | .ident _ | .str => true
      | .tuple (.cons n (.cons i .nil)) => n.namesOne && satisfies .int i
      | _ => false
    | .oneOf names => match t with
      | .ident n => names.contains n
      | .str => true
      | _ => false
    | .motion => satisfiesForm .motion motionForms t
    | .profile => satisfiesForm .profile profileForms t
    -- A record is a finish written out, each field held to its term.
    | .finish => match t with
      | .finish => true
      | .record fs => satisfiesFinish fs
      | _ => false
    -- A material is a material: a name bound to none, or a string, names
    -- none.
    | .material => (t matches .material)
    | .colour => t == .colour
    | .albedo => match t with
      | .colour => true
      | .tagged g args => g == "linear" && satisfiesGradient args
      | _ => false
    | .edge => match t with
      | .record fs => satisfiesEdge fs && ["cove", "round", "meet"].all fs.hasKey
      | t => t == .ident "none"
    | .travel => satisfiesForm .travel ([], ["vertical", "horizontal"]) t
    | .extent => t == .ident "own" || isForm ([], ["own"]) t || numberIn [.px] t
    | .outline => match t with
      | .tuple (.cons w (.cons f .nil)) => satisfies .length w && satisfies .finish f
      | _ => false
    -- A record type names every field its values have, so a field a carve
    -- has not, or a carve without its `by`, is refused of every value.
    | .carve => match t with
      | .record fs => fs.hasKey "by" && satisfiesCarve fs
      | .list e => carveMembers e
      | _ => false
termination_by (sizeOf t, 1)

/-- `satisfies` where a motion, a profile or a travel is wanted, of its
names and tags: a form's arguments held to its table as where it is
written, `form_args`. -/
def satisfiesForm (w : Want) (forms : List String × List String) (t : Ty) : Bool :=
  match t with
  | .ident n => forms.1.contains n
  | .tagged g args => forms.2.contains g && match tagWants w g with
    | some ws => args.length != 0 && args.length ≤ ws.length && !(g == "edge" && (args.length == 2 || args.length == 3)) &&
        satisfiesArgs ws args
    | none => true
  | _ => false
termination_by (sizeOf t, 0)

/-- Each argument's type held to its place's want. -/
def satisfiesArgs (ws : List Want) (args : Tys) : Bool :=
  match ws, args with
  | w :: ws, .cons t ts => satisfies w t && satisfiesArgs ws ts
  | _, _ => true
termination_by (sizeOf args, 0)

/-- A gradient's arguments: an angle and two colours. -/
def satisfiesGradient (args : Tys) : Bool :=
  match args with
  | .cons a (.cons f (.cons t .nil)) => satisfies .angle a && satisfies .colour f && satisfies .colour t
  | _ => false
termination_by (sizeOf args, 0)

/-- A finish's fields, each held to its term. -/
def satisfiesFinish (fs : Fields) : Bool :=
  match fs with
  | .nil => true
  | .cons k t fs => (match finishWant k with
    | some w => satisfies w t
    | none => false) && satisfiesFinish fs
termination_by (sizeOf fs, 0)

/-- An edge's fields, each held to what `edge_side` reads. -/
def satisfiesEdge (fs : Fields) : Bool :=
  match fs with
  | .nil => true
  | .cons k t fs => (if edgeMeasure k then satisfiesMeasure t
    else if k == "angle" then satisfies .angle t
    else if k == "plateau_radius" then satisfies .length t
    else false) && satisfiesEdge fs
termination_by (sizeOf fs, 0)

/-- An edge's measure: a length or a percentage, an unknown being silence
and one of several each of them. -/
def satisfiesMeasure (t : Ty) : Bool :=
  match t with
  | .unknown => true
  | .either ts => satisfiesMeasureAll ts
  | t => numberIn [.px, .pct] t
termination_by (sizeOf t, 0)

def satisfiesMeasureAll (ts : Tys) : Bool :=
  match ts with
  | .nil => true
  | .cons t ts => satisfiesMeasure t && satisfiesMeasureAll ts
termination_by (sizeOf ts, 0)

/-- A carve's fields, each held to its want. -/
def satisfiesCarve (fs : Fields) : Bool :=
  match fs with
  | .nil => true
  | .cons k t fs => (match carveWant k with
    | some w => satisfies w t
    | none => false) && satisfiesCarve fs
termination_by (sizeOf fs, 0)

/-- A carve's list's element type: each member a carve record, or unknown. -/
def carveMembers (e : Ty) : Bool :=
  match e with
  | .either ts => carveMemberAll ts
  | .record fs => fs.hasKey "by" && satisfiesCarve fs
  | .unknown => true
  | _ => false
termination_by (sizeOf e, 0)

/-- `carveMembers` of each of a union's members. A union in a union, which
the check pass never makes, is each of its members too. -/
def carveMemberAll (ts : Tys) : Bool :=
  match ts with
  | .nil => true
  | .cons t ts => carveMembers t && carveMemberAll ts
termination_by (sizeOf ts, 0)

/-- `satisfies w` of each of a union's members. -/
def satisfiesAll (w : Want) (ts : Tys) : Bool :=
  match ts with
  | .nil => true
  | .cons t ts => satisfies w t && satisfiesAll w ts
termination_by (sizeOf ts, 0)

/-- `satisfies w` of each of a record's fields: an edges record's rule, of
each edge. -/
def satisfiesFields (w : Want) (fs : Fields) : Bool :=
  match fs with
  | .nil => true
  | .cons _ t fs => satisfies w t && satisfiesFields w fs
termination_by (sizeOf fs, 0)

/-- A pair's, edges' or corners' rule past the forms of their own: one, or
a list of as many as the want holds, each held to its `each`. -/
def listed (w : Want) (t : Ty) : Bool :=
  match t with
  | .tuple ts => w.counts.contains ts.length && satisfiesAll w.each ts
  | .num u => numberIn (if w == .pair then [.px, .pct] else [.px]) (.num u)
  | .int => numberIn (if w == .pair then [.px, .pct] else [.px]) .int
  | _ => false
termination_by (sizeOf t, 0)

end

/-- `dim_of`: `auto`, or a number in pixels or a percentage. -/
def dimOf : Value → Bool
  | .name n => n == "auto"
  | .num u => u == .px || u == .pct
  | _ => false

def isPx : Value → Bool
  | .num .px => true
  | _ => false

/-- `Value::widened`: every whole number in it a bare number, which is what
a binding of a bare number's type holds of one. Every reader but a count's,
an id's and a carve's reads a value as it reads this (`reads_widened`). -/
def Value.widened : Value → Value
  | .int => .num .none
  | .list xs => .list (xs.attach.map fun ⟨x, _⟩ => x.widened)
  | .tuple xs => .tuple (xs.attach.map fun ⟨x, _⟩ => x.widened)
  | .record fs => .record (fs.attach.map fun ⟨p, _⟩ => (p.1, p.2.widened))
  | .call n xs => .call n (xs.attach.map fun ⟨x, _⟩ => x.widened)
  | v => v
decreasing_by
  all_goals simp_wf
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega
  · have := List.sizeOf_lt_of_mem ‹p ∈ fs›
    cases p; simp_all; omega
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega

@[simp] theorem Value.widened_list (xs : List Value) :
    (Value.list xs).widened = .list (xs.map Value.widened) := by
  rw [Value.widened]; simp

@[simp] theorem Value.widened_tuple (xs : List Value) :
    (Value.tuple xs).widened = .tuple (xs.map Value.widened) := by
  rw [Value.widened]; simp

@[simp] theorem Value.widened_record (fs : List (String × Value)) :
    (Value.record fs).widened = .record (fs.map fun p => (p.1, p.2.widened)) := by
  rw [Value.widened]; congr 1
  exact List.attach_map_val (l := fs) (f := fun (p : String × Value) => (p.1, p.2.widened))

@[simp] theorem Value.widened_call (n : String) (xs : List Value) :
    (Value.call n xs).widened = .call n (xs.map Value.widened) := by
  rw [Value.widened]; simp

@[simp] theorem Value.widened_int : Value.int.widened = .num .none := by
  simp [Value.widened]

@[simp] theorem Value.widened_num (u : Unit) : (Value.num u).widened = .num u := by
  simp [Value.widened]

@[simp] theorem Value.widened_str (s : String) : (Value.str s).widened = .str s := by
  simp [Value.widened]

@[simp] theorem Value.widened_name (n : String) : (Value.name n).widened = .name n := by
  simp [Value.widened]

@[simp] theorem Value.widened_bool : Value.bool.widened = .bool := by simp [Value.widened]
@[simp] theorem Value.widened_colour : Value.colour.widened = .colour := by simp [Value.widened]
@[simp] theorem Value.widened_finish : Value.finish.widened = .finish := by simp [Value.widened]
@[simp] theorem Value.widened_material : Value.material.widened = .material := by simp [Value.widened]
@[simp] theorem Value.widened_nil : Value.nil.widened = .nil := by simp [Value.widened]

/-- An angle, which is in degrees. -/
def Value.isAngle : Value → Bool
  | .num .deg => true
  | _ => false

/-- A time, which is in milliseconds. -/
def Value.isTime : Value → Bool
  | .num .ms => true
  | _ => false

/-- A length or a percentage, which an edge's measure is. -/
def Value.isMeasure : Value → Bool
  | .num .px | .num .pct => true
  | _ => false

/-- `edge_side`'s field `k`. -/
def edgeField (k : String) (v : Value) : Bool :=
  if edgeMeasure k then v.isMeasure
  else if k == "angle" then v.isAngle
  else if k == "plateau_radius" then isPx v
  else false

/-- `edge_side`: `none`, or a record of `cove`, `round` and `meet` and an
optional `angle` and `plateau_radius`. -/
def edgeSide : Value → Bool
  | .name n => n == "none"
  | .record fs => fs.all (fun p => edgeField p.1 p.2) && ["cove", "round", "meet"].all fun k => fs.any (·.1 == k)
  | _ => false

/-- `albedo_brush`: a colour, or `linear(angle, from, to)`. -/
def albedoOk : Value → Bool
  | .colour => true
  | .call g args => g == "linear" && gradientArgs args
  | _ => false
where
  /-- A gradient's angle, and the two colours it runs between. -/
  gradientArgs : List Value → Bool
    | [a, f, t] => a.isAngle && (f matches .colour) && (t matches .colour)
    | _ => false

/-- `extent_of`: a length, `own`, or `own` less a length as it evaluates. -/
def extentOk : Value → Bool
  | .name n => n == "own"
  | .num .px => true
  | .call f args => f == "own" && match args with
    | [.num .px] => true
    | _ => false
  | _ => false

/-- What the reader makes of a part of a form or a finish where `w` is
wanted: `reads` of the wants a part is held to, which `partReads_eq` says. -/
def partReads (w : Want) (v : Value) : Bool :=
  match w with
  | .length => isPx v
  | .angle => v.isAngle
  | .duration => v.isTime
  | .ratio => (v matches .num Unit.none | .int)
  | .oneOf names => match v with
    | .name n => names.contains n
    | .str s => names.contains s
    | _ => false
  | .edge => edgeSide v
  | .colour => (v matches .colour)
  | .albedo => albedoOk v
  | .material => (v matches .material)
  | .extent => extentOk v
  | .ident => idOk v
  | _ => false

/-- A form's arguments as its reader reads them: one at least, no more than
it takes, an `edge` of one side or four, and each what its place wants. -/
def formOk (g : String) (ws : List Want) (args : List Value) : Bool :=
  !args.isEmpty && args.length ≤ ws.length && !(g == "edge" && (args.length == 2 || args.length == 3)) &&
    (args.zip ws).all fun p => partReads p.2 p.1

/-- `finish_record`'s field `k`. -/
def finishField (k : String) (v : Value) : Bool :=
  match finishWant k with
  | some w => partReads w v
  | none => false

/-- `finish_value`: a finish, or a record of a finish's fields. -/
def finishReads : Value → Bool
  | .finish => true
  | .record fs => fs.all fun p => finishField p.1 p.2
  | _ => false

/-- A carve's field `k`, as `carves` reads it. -/
def carveField (k : String) (v : Value) : Bool :=
  match carveWant k with
  | some w => partReads w v
  | none => false

/-- One carve: a record of the fields a carve has, with a `by`. -/
def carveOne : Value → Bool
  | .record fs => fs.all (fun p => carveField p.1 p.2) && fs.any (·.1 == "by")
  | _ => false

/-- Whether a reader takes a value, once it reaches the reader. -/
def reads (w : Want) (v : Value) : Bool :=
  match w with
  | .ratio => (v matches .num Unit.none | .int)
  | .int => (v matches .int)
  | .length => isPx v
  | .dim => dimOf v
  | .angle => (v matches .num .deg)
  | .duration => (v matches .num .ms)
  | .str => (v matches .str _)
  | .bool => (v matches .bool)
  | .list => (v matches .list _)
  | .ident => idOk v
  | .oneOf names => match v with
    | .name n => names.contains n
    | .str s => names.contains s
    | _ => false
  | .pair => match v with
    | .tuple [a, b] => dimOf a && dimOf b
    | .num _ => dimOf v
    | .name "auto" => true
    | _ => false
  | .edges => match v with
    | .num _ => isPx v
    | .tuple xs => xs.all isPx && [1, 2, 4].contains xs.length
    | .record fs =>
      fs.length == 4 && edgeNames.all (fun n => fs.any (·.1 == n))
        && edgeNames.all fun n => (fs.lookup n).any isPx
    | _ => false
  | .corners => match v with
    | .num _ => isPx v
    | .tuple xs => xs.length == 4 && xs.all isPx
    | _ => false
  | .motion => match v with
    | .name n => n == "none"
    | .call n args => (tagWants .motion n).any (formOk n · args)
    | _ => false
  | .profile => match v with
    | .name n => n == "flat" || n == "dome"
    | .call n args => (tagWants .profile n).any (formOk n · args)
    | _ => false
  | .finish => finishReads v
  | .material => (v matches .material)
  | .colour => (v matches .colour)
  | .albedo => albedoOk v
  | .edge => edgeSide v
  | .extent => extentOk v
  | .travel => match v with
    | .call n args => (tagWants .travel n).any (formOk n · args)
    | _ => false
  | .outline => match v with
    | .tuple [w, f] => isPx w && finishReads f
    | _ => false
  | .carve => match v with
    | .list xs => xs.length ≤ maxCarves && xs.all carveOne
    | v => carveOne v

/-- Whether the reader takes a value where `w` is wanted: `Props::read`, of
the value as it was written, a whole number being a bare one to every reader
of numbers but a count's. -/
def accepts (w : Want) (v : Value) : Bool := reads w v

/-! ## What widening does not change -/

theorem isPx_widened (v : Value) : isPx v.widened = isPx v := by
  cases v <;> simp [isPx]

theorem edgeField_widened (k : String) (v : Value) : edgeField k v.widened = edgeField k v := by
  cases v <;> simp [edgeField, Value.isMeasure, Value.isAngle, isPx]

theorem edgeSide_widened (v : Value) : edgeSide v.widened = edgeSide v := by
  cases v <;> simp [edgeSide, edgeField_widened, Function.comp_def]

/-- A carve's field other than its `by` reads a value as it reads it widened:
a length, or an edge's measures and angle, none of which is a bare number. -/
theorem carveField_widened {k : String} (hk : k ≠ "by") (v : Value) :
    carveField k v.widened = carveField k v := by
  have hk' : (k == "by") = false := by simpa using hk
  simp only [carveField, carveWant, hk', Bool.false_eq_true, ite_false]
  by_cases hg : (k == "gap" || k == "fillet") = true
  · simp [hg, partReads, isPx_widened]
  · by_cases he : (k == "edge") = true
    · simp [hg, he, partReads, edgeSide_widened]
    · simp [hg, he]

/-! ## What the readers read alike widened

Every reader of a number takes a whole number as a bare one, but a count's,
an id's index and a carve's `by`, so a value and the value with its whole
numbers made bare are read alike by every other. -/

theorem Value.isAngle_widened (v : Value) : v.widened.isAngle = v.isAngle := by
  cases v <;> simp [Value.isAngle]

theorem Value.isTime_widened (v : Value) : v.widened.isTime = v.isTime := by
  cases v <;> simp [Value.isTime]

theorem dimOf_widened (v : Value) : dimOf v.widened = dimOf v := by
  cases v <;> simp [dimOf]

theorem extentOk_widened (v : Value) : extentOk v.widened = extentOk v := by
  cases v with
  | call f args =>
    rcases args with _ | ⟨a, _ | ⟨b, rest⟩⟩ <;> simp [extentOk]
    cases a <;> simp
  | _ => simp [extentOk]

theorem albedoOk_widened (v : Value) : albedoOk v.widened = albedoOk v := by
  cases v with
  | call g args =>
    rcases args with _ | ⟨a, _ | ⟨f, _ | ⟨t, _ | ⟨_, _⟩⟩⟩⟩ <;> simp [albedoOk, albedoOk.gradientArgs]
    cases a <;> cases f <;> cases t <;> simp [Value.isAngle]
  | _ => simp [albedoOk]

theorem partReads_widened {w : Want} (hw : w ≠ .ident) (v : Value) : partReads w v.widened = partReads w v := by
  cases w <;> simp at hw <;> simp only [partReads]
  case length => exact isPx_widened v
  case angle => exact Value.isAngle_widened v
  case duration => exact Value.isTime_widened v
  case edge => exact edgeSide_widened v
  case albedo => exact albedoOk_widened v
  case extent => exact extentOk_widened v
  all_goals cases v <;> simp

theorem formOk_widened {g : String} {ws : List Want} (hws : ∀ w ∈ ws, w ≠ .ident) (vs : List Value) :
    formOk g ws (vs.map Value.widened) = formOk g ws vs := by
  simp only [formOk, List.isEmpty_map, List.length_map, List.zip_map_left, List.all_map]
  congr 1
  rw [Bool.eq_iff_iff, List.all_eq_true, List.all_eq_true]
  refine forall_congr' fun p => imp_congr_right fun hp => ?_
  simp only [Function.comp_def, Prod.map, id]
  rw [partReads_widened (hws p.2 (List.of_mem_zip hp).2) p.1]

theorem tagWants_ident {w : Want} {g : String} {ws : List Want} (h : tagWants w g = some ws) :
    ∀ x ∈ ws, x ≠ .ident := by
  unfold tagWants at h
  repeat' split at h
  all_goals first | (cases h; simp) | simp at h

theorem finishReads_widened (v : Value) : finishReads v.widened = finishReads v := by
  cases v with
  | record fs =>
    simp only [Value.widened_record, finishReads, List.all_map]
    refine List.all_congr rfl fun p => ?_
    simp only [finishField, Function.comp_def]
    cases hk : finishWant p.1 with
    | none => rfl
    | some w =>
      refine partReads_widened ?_ p.2
      unfold finishWant at hk
      repeat' split at hk
      all_goals first | (cases hk; simp) | simp at hk
  | _ => simp [finishReads]

theorem lookup_widened (k : String) : (xs : List (String × Value)) →
    (xs.map fun p => (p.1, p.2.widened)).lookup k = (xs.lookup k).map Value.widened
  | [] => rfl
  | (j, x) :: xs => by
    by_cases h : k = j
    · subst h; simp
    · have h' : (k == j) = false := beq_false_of_ne h
      simp [List.lookup_cons, h', lookup_widened k xs]

theorem any_isPx_widened (o : Option Value) : (o.map Value.widened).any isPx = o.any isPx := by
  cases o <;> simp [isPx_widened]

/-- **Every reader but a count's, an id's and a carve's reads a value as it
reads it with its whole numbers made bare.** -/
theorem reads_widened {w : Want} (hw : w ≠ .int ∧ w ≠ .ident ∧ w ≠ .carve) (v : Value) :
    reads w v.widened = reads w v := by
  obtain ⟨hi, hd, hc⟩ := hw
  cases w <;> simp at hi hd hc
  case length => exact isPx_widened v
  case dim => exact dimOf_widened v
  case finish => exact finishReads_widened v
  case albedo => exact albedoOk_widened v
  case edge => exact edgeSide_widened v
  case extent => exact extentOk_widened v
  case pair =>
    cases v with
    | tuple xs =>
      rcases xs with _ | ⟨a, _ | ⟨b, _ | ⟨_, _⟩⟩⟩ <;> simp [reads, dimOf_widened]
    | num u => simp [reads]
    | int => simp [reads, dimOf]
    | _ => simp [reads]
  case edges =>
    cases v with
    | tuple xs => simp [reads, List.all_map, Function.comp_def, isPx_widened]
    | record fs => simp [reads, List.any_map, Function.comp_def, lookup_widened, any_isPx_widened]
    | int => simp [reads, isPx]
    | _ => simp [reads]
  case corners =>
    cases v with
    | tuple xs => simp [reads, List.all_map, Function.comp_def, isPx_widened]
    | int => simp [reads, isPx]
    | _ => simp [reads]
  case outline =>
    cases v with
    | tuple xs =>
      rcases xs with _ | ⟨a, _ | ⟨b, _ | ⟨_, _⟩⟩⟩ <;> simp [reads, isPx_widened, finishReads_widened]
    | _ => simp [reads]
  case motion | profile | travel =>
    cases v with
    | call n args =>
      simp only [Value.widened_call, reads]
      cases h : tagWants _ n with
      | none => rfl
      | some ws => simp [formOk_widened (tagWants_ident h)]
    | _ => simp [reads]
  all_goals cases v <;> simp [reads]

end Fairlight

