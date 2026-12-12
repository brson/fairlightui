import Lean.Data.Json
import Fairlight.Derive.Core
import Fairlight.Json

/-!
# Derivations, run: the calculus of whole numbers, booleans and lists

`Core.lean` leaves the operators abstract, which is what makes its laws
hold of any semantics. To hold the Rust crate `crates/fairlightui-derive`
to the model, the oracle needs a semantics both compute the same: this one,
of whole numbers, booleans and lists, with the Rust's rules for them in
`ops.rs`. The oracle's `derive` query evaluates an expression with it and
says what it made and its leaves, and
`crates/fairlightui-formal-tests/tests/derive_oracle.rs` asks the Rust the
same.

An operator is its place in the Rust's `Binary::ALL`, or for a unary one
`0` for `-` and `1` for `not`. Division is not here: the Rust divides whole
numbers into a fraction, which this calculus has not.
-/

namespace Fairlight.Derive

open Lean (Json)

/-- A literal: a whole number or a boolean. -/
inductive CLit where
  | int (n : Int)
  | bool (b : Bool)

/-- A value. -/
inductive CVal where
  | int (n : Int)
  | bool (b : Bool)
  | word (s : String)
  | list (xs : List CVal)
  deriving Inhabited

/-- The language's `==`: of the same kind and equal, a list element by
element; of different kinds, unequal. -/
partial def CVal.equals : CVal → CVal → Bool
  | .int a, .int b => a == b
  | .bool a, .bool b => a == b
  | .word a, .word b => a == b
  | .list a, .list b => a.length == b.length && (a.zip b).all fun (x, y) => x.equals y
  | _, _ => false

def CVal.un : Nat → CVal → Option CVal
  | 0, .int n => some (.int (-n))
  | 1, .bool b => some (.bool !b)
  | _, _ => none

/-- `Binary::ALL`'s order: `+ - * / < <= > >= == !=`, then `and` and `or`,
which are `logic` and never reach here. -/
def CVal.bin : Nat → CVal → CVal → Option CVal
  | 0, .int x, .int y => some (.int (x + y))
  | 1, .int x, .int y => some (.int (x - y))
  | 2, .int x, .int y => some (.int (x * y))
  | 4, .int x, .int y => some (.bool (decide (x < y)))
  | 5, .int x, .int y => some (.bool (decide (x ≤ y)))
  | 6, .int x, .int y => some (.bool (decide (x > y)))
  | 7, .int x, .int y => some (.bool (decide (x ≥ y)))
  | 8, x, y => some (.bool (x.equals y))
  | 9, x, y => some (.bool !(x.equals y))
  | _, _, _ => none

def concrete : Ops CLit CVal where
  lit
    | .int n => .int n
    | .bool b => .bool b
  un := CVal.un
  bin := CVal.bin
  bool
    | .bool b => some b
    | _ => none
  ofBool := .bool
  word := .word
  list := .list
  items
    | .list xs => some xs
    | _ => none
  items_list _ := rfl
  index
    | .int n => if 0 ≤ n then some n.toNat else none
    | _ => none
  ofNat n := .int n

partial def CVal.toJson : CVal → Json
  | .int n => Json.mkObj [("int", n)]
  | .bool b => Json.mkObj [("bool", b)]
  | .word s => Json.mkObj [("word", s)]
  | .list xs => Json.mkObj [("list", Json.arr (xs.map CVal.toJson).toArray)]

def CLit.fromJson (j : Json) : Except String CLit := do
  let (k, v) ← single j
  match k with
  | "int" => return .int (← v.getInt?)
  | "bool" => return .bool (← v.getBool?)
  | k => throw s!"no literal `{k}`"

/-- An expression: `"nil"`, or one of `{"lit": [span, L]}`, `{"name": n}`,
`{"un": [op, E]}`, `{"bin": [op, E, E]}`, `{"logic": [k, E, E]}` (decided
when the left side is `k`), `{"cond": [E, E, E]}`, `{"let": [n, E, E]}`,
`{"cons": [E, E]}`, `{"index": [E, E]}` and
`{"each": [item, index or null, E, E]}`. -/
partial def cexpr (j : Json) : Except String (Expr CLit) := do
  if let .ok s := j.getStr? then
    return ← match s with
      | "nil" => pure .nil
      | s => throw s!"no expression `{s}`"
  let (k, v) ← single j
  match k with
  | "lit" =>
    let (s, l) ← pair v
    return .lit (← s.getNat?) (← CLit.fromJson l)
  | "name" => return .name (← v.getStr?)
  | "un" =>
    let (op, a) ← pair v
    return .un (← op.getNat?) (← cexpr a)
  | "bin" =>
    let (op, a, b) ← triple v
    return .bin (← op.getNat?) (← cexpr a) (← cexpr b)
  | "logic" =>
    let (k, a, b) ← triple v
    return .logic (← k.getBool?) (← cexpr a) (← cexpr b)
  | "cond" =>
    let (c, a, b) ← triple v
    return .cond (← cexpr c) (← cexpr a) (← cexpr b)
  | "let" =>
    let (n, x, body) ← triple v
    return .letIn (← n.getStr?) (← cexpr x) (← cexpr body)
  | "cons" =>
    let (a, rest) ← pair v
    return .cons (← cexpr a) (← cexpr rest)
  | "index" =>
    let (l, i) ← pair v
    return .index (← cexpr l) (← cexpr i)
  | "each" =>
    match ← v.getArr? with
    | #[item, pos, l, body] =>
      let pos ← if pos.isNull then pure none else some <$> pos.getStr?
      return .each (← item.getStr?) pos (← cexpr l) (← cexpr body)
    | _ => throw s!"expected [item, index, list, body]: {v.compress}"
  | k => throw s!"no expression `{k}`"

/-- What `e` makes, with nothing bound and no inputs, and its leaves, each
once and in order: `[V, [span, ...]]`, or `null` for no value. -/
def deriveAnswer (e : Expr CLit) : Json :=
  match evalT concrete (fun _ => none) [] e with
  | some (v, d) => Json.arr #[v.toJson, Json.arr ((leaves d).eraseDups.mergeSort.map fun s => Json.num (Lean.JsonNumber.fromNat s)).toArray]
  | none => Json.null

end Fairlight.Derive
