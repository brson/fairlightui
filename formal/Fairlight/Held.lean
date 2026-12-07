import Fairlight.Ty

/-!
# What a binding holds

`holds` says what a value of a type is: what a binding of the type holds,
and what a run of an expression of the type makes. A join of a whole and a
bare number is a bare number, so a side of an `if c { 1 } else { 1.5 }`
makes a value of the type only once held as it: `heldAs` widens each whole
number where the type says a bare number to one. A model slot, written or
starting, a component's prop, a `let` and a loop variable hold their value
so, and the evaluator holds what an `if`, an index, a field and a call of a
function make so (`evalAll`'s `heldAll`).

`conforms`, in `Ty.lean`, is the looser judgment of what a side of a join
may be before it is held: a whole number where a bare number is said.

| Lean | Rust |
|------|------|
| `holds` | `check::conforms` |
| `heldAs` | `check::held_as` |
| `Value.holdsInt` | `Value::holds_int` |
-/

namespace Fairlight

/-- Whether a whole number is anywhere in a value. -/
def Value.holdsInt : Value → Bool
  | .int => true
  | .list xs => xs.attach.any fun ⟨x, _⟩ => x.holdsInt
  | .tuple xs => xs.attach.any fun ⟨x, _⟩ => x.holdsInt
  | .record fs => fs.attach.any fun ⟨p, _⟩ => p.2.holdsInt
  | .call _ xs => xs.attach.any fun ⟨x, _⟩ => x.holdsInt
  | _ => false
decreasing_by
  all_goals simp_wf
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega
  · have := List.sizeOf_lt_of_mem ‹p ∈ fs›
    cases p; simp_all; omega
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega


mutual

/-- Whether a binding of a type holds a value: `conforms`, but that a whole
number is no bare number. -/
def holds (v : Value) : Ty → Bool
  | .unknown => true
  | .either ts => anyHolds v ts
  | .num (.known w) => match v with
    | .num u => u.sameQuantity w
    | _ => false
  | .num .unknown => (v matches .num _)
  | .int => (v matches .int)
  | .str => (v matches .str _)
  | .lit text => match v with
    | .str s => s == text
    | _ => false
  | .bool => (v matches .bool)
  | .colour => (v matches .colour)
  | .finish => (v matches .finish)
  | .material => (v matches .material)
  | .range => (v matches .range)
  | .list t => match v with
    | .list xs => xs.all fun x => holds x t
    | _ => false
  | .tuple ts => match v with
    | .tuple xs => argsHold xs ts
    | _ => false
  | .record wanted => match v with
    | .record fs => fs.length == wanted.length && allHold fs wanted
    | _ => false
  | .ident m => match v with
    | .name n => n == m
    | _ => false
  | .word => (v matches .name _)
  | .indexed => (v matches .indexed _)
  | .tagged g ts => match v with
    | .call f xs => f == g && argsHold xs ts
    | _ => false

def argsHold : List Value → Tys → Bool
  | [], .nil => true
  | x :: xs, .cons t ts => holds x t && argsHold xs ts
  | _, _ => false

def anyHolds (v : Value) : Tys → Bool
  | .nil => false
  | .cons t ts => holds v t || anyHolds v ts

def allHold (fs : List (String × Value)) : Fields → Bool
  | .nil => true
  | .cons k t rest => (match fs.lookup k with
    | some x => holds x t
    | none => false) && allHold fs rest

end

mutual

/-- A value as a binding of a type holds it: each whole number where the
type says a bare number widened to one. A value of no member of a union is
left as it is. -/
def heldAs (v : Value) (t : Ty) : Value :=
  if !v.holdsInt then v else
  match v, t with
  | .int, .num (.known .none) | .int, .num .unknown => .num .none
  | _, .either ts => if anyHolds v ts then v else (heldAsAny v ts (.either ts)).getD v
  | .list xs, .list e => .list (xs.map fun x => heldAs x e)
  | .tuple xs, .tuple ts => if xs.length == ts.length then .tuple (heldAsArgs xs ts) else v
  | .record fs, .record wanted => .record (fs.map fun p => (p.1, heldAsField p.2 p.1 wanted))
  | .call f xs, .tagged g ts => if f == g && xs.length == ts.length then .call f (heldAsArgs xs ts) else v
  | v, _ => v

/-- The first member's `heldAs` the whole union holds. -/
def heldAsAny (v : Value) (ts : Tys) (whole : Ty) : Option Value :=
  match ts with
  | .nil => none
  | .cons m ms => if holds (heldAs v m) whole then some (heldAs v m) else heldAsAny v ms whole

/-- A field's value as its type of the record's holds it, or as it is if the
record names no such field. -/
def heldAsField (x : Value) (k : String) (wanted : Fields) : Value :=
  match wanted with
  | .nil => x
  | .cons j u rest => if j == k then heldAs x u else heldAsField x k rest

def heldAsArgs (xs : List Value) (ts : Tys) : List Value :=
  match xs, ts with
  | x :: xs, .cons t ts => heldAs x t :: heldAsArgs xs ts
  | _, _ => []

end

end Fairlight
