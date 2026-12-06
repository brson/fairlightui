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

Modelled are the wants whose reader looks at the value alone: the numbers
and lengths, strings, booleans, names, settings, lists, pairs, edges and
corners. Left out are those whose reader needs more than the value or more
than this models of it: a finish, a material, a profile, a motion, a carve
and the rest, which `Props::read` reaches through accessors of their own.

An `Ident` is read as `scoped_id` reads one in a document, outside any
instance, where `self` names something.
-/

namespace Fairlight

inductive Want where
  | ratio | int | length | dim | angle | duration
  | str | bool | list | ident
  | oneOf (names : List String)
  | pair | edges | corners
  deriving DecidableEq, Repr, Inhabited

namespace Want

/-- The wants a position that takes some word, not known which, may be
satisfied by: `satisfies`'s rule for `Ty::Word`. -/
def takesWord : Want → Bool
  | .oneOf _ | .ident | .dim | .pair => true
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

end Want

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
    | .angle => numberIn [.deg, .rad] t
    | .duration => numberIn [.ms, .s] t
    | .str => t == .str
    | .bool => t == .bool
    | .pair => t == .ident "auto" || listed .dim t
    | .edges => match t with
      | .record fs => isEdges fs && satisfiesFields .length fs
      | t => listed .length t
    | .corners => listed .length t
    | .list => (t matches .list _)
    | .ident => (t matches .ident _ | .str | .indexed)
    | .oneOf names => match t with
      | .ident n => names.contains n
      | .str => true
      | _ => false
termination_by (sizeOf t, 1)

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
a list, each held to `each`. -/
def listed (each : Want) (t : Ty) : Bool :=
  match t with
  | .list e => satisfies each e
  | .num u => numberIn (if each == .dim then [.px, .pct] else [.px]) (.num u)
  | .int => numberIn (if each == .dim then [.px, .pct] else [.px]) .int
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
`Props::new` makes of a value bound for any property but a count's. -/
def Value.widened : Value → Value
  | .int => .num .none
  | .list xs => .list (xs.attach.map fun ⟨x, _⟩ => x.widened)
  | .record fs => .record (fs.attach.map fun ⟨p, _⟩ => (p.1, p.2.widened))
  | .call n xs => .call n (xs.attach.map fun ⟨x, _⟩ => x.widened)
  | v => v
decreasing_by
  all_goals simp_wf
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega
  · have := List.sizeOf_lt_of_mem ‹p ∈ fs›
    cases p; simp_all; omega
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega

@[simp] theorem Value.widened_list (xs : List Value) :
    (Value.list xs).widened = .list (xs.map Value.widened) := by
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

@[simp] theorem Value.widened_indexed (n : String) : (Value.indexed n).widened = .indexed n := by
  simp [Value.widened]

@[simp] theorem Value.widened_bool : Value.bool.widened = .bool := by simp [Value.widened]
@[simp] theorem Value.widened_colour : Value.colour.widened = .colour := by simp [Value.widened]
@[simp] theorem Value.widened_finish : Value.finish.widened = .finish := by simp [Value.widened]
@[simp] theorem Value.widened_material : Value.material.widened = .material := by simp [Value.widened]
@[simp] theorem Value.widened_range : Value.range.widened = .range := by simp [Value.widened]
@[simp] theorem Value.widened_nil : Value.nil.widened = .nil := by simp [Value.widened]

/-- Whether a reader takes a value, once it reaches the reader. -/
def reads (w : Want) (v : Value) : Bool :=
  match w with
  | .ratio => (v matches .num Unit.none)
  | .int => (v matches .int)
  | .length => isPx v
  | .dim => dimOf v
  | .angle => match v with
    | .num u => u.isAngle
    | _ => false
  | .duration => match v with
    | .num u => u.isTime
    | _ => false
  | .str => (v matches .str _)
  | .bool => (v matches .bool)
  | .list => (v matches .list _)
  | .ident => (v matches .name _ | .str _ | .indexed _)
  | .oneOf names => match v with
    | .name n => names.contains n
    | .str s => names.contains s
    | _ => false
  | .pair => match v with
    | .list [a, b] => dimOf a && dimOf b
    | .num _ => dimOf v
    | .name "auto" => true
    | _ => false
  | .edges => match v with
    | .num _ => isPx v
    | .list xs => xs.all isPx && [1, 2, 4].contains xs.length
    | .record fs =>
      fs.length == 4 && edgeNames.all (fun n => fs.any (·.1 == n))
        && edgeNames.all fun n => (fs.lookup n).any isPx
    | _ => false
  | .corners => match v with
    | .num _ => isPx v
    | .list xs => xs.length == 4 && xs.all isPx
    | _ => false

/-- Whether the reader takes a value where `w` is wanted: `Props::read`, of
the value `Props::new` keeps, whole numbers widened for all but a count. -/
def accepts (w : Want) (v : Value) : Bool :=
  match w with
  | .int => reads .int v
  | w => reads w v.widened

end Fairlight
