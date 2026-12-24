import Lean.Data.Json
import Fairlight.Derive.Core
import Fairlight.Json

/-!
# Derivations, run: the calculus of whole numbers, booleans, lists, records and materials

`Core.lean` leaves the operators abstract, which is what makes its laws
hold of any semantics. To hold the Rust crate `crates/fairlightui-derive`
to the model, the oracle needs a semantics both compute the same: this one,
of whole numbers, booleans, lists and records, with the Rust's rules for
them in `ops.rs`, and of the builtins those of whole numbers: `clamp`,
`min`, `max` and `abs`. The oracle's `derive` query evaluates an expression with it and
says what it made and its leaves, and
`crates/fairlightui-formal-tests/tests/derive_oracle.rs` asks the Rust the
same.

An operator is its place in the Rust's `Binary::ALL`, or for a unary one
`0` for `-` and `1` for `not`; a builtin its place in `Builtin::ALL`.
Division is not here, nor `lerp`, `sqrt`, `sin` and `cos`: the Rust makes a
fraction of whole numbers with them, which this calculus has not.
-/

namespace Fairlight.Derive

open Lean (Json)

/-- A literal: a whole number, a boolean or a bare word. -/
inductive CLit where
  | int (n : Int)
  | bool (b : Bool)
  | word (s : String)

/-- A value. -/
inductive CVal where
  | int (n : Int)
  | bool (b : Bool)
  | word (s : String)
  | list (xs : List CVal)
  /-- A record: its fields' names, and their values. -/
  | record (ks : List String) (vs : List CVal)
  /-- The document's material `i`, and its fields as its definition made
  them. -/
  | material (i : Nat) (ks : List String) (vs : List CVal)
  deriving Inhabited

mutual

/-- The language's `==`: of the same kind and equal, a list element by
element; of different kinds, unequal. -/
def CVal.equals : CVal → CVal → Bool
  | .int a, .int b => a == b
  | .bool a, .bool b => a == b
  | .word a, .word b => a == b
  | .list a, .list b => CVal.equalsAll a b
  | .record ks a, .record ks' b => ks == ks' && CVal.equalsAll a b
  | .material i ks a, .material j ks' b => i == j && ks == ks' && CVal.equalsAll a b
  | _, _ => false

/-- Two lists `==`: as long, and each element `==` the other's. -/
def CVal.equalsAll : List CVal → List CVal → Bool
  | [], [] => true
  | x :: xs, y :: ys => x.equals y && CVal.equalsAll xs ys
  | _, _ => false

end

mutual

/-- `==` is equality: two values are `==` just where they are the same. -/
theorem CVal.equals_iff : (x y : CVal) → (x.equals y = true ↔ x = y)
  | .int a, .int b | .bool a, .bool b | .word a, .word b => by simp [CVal.equals]
  | .list a, .list b => by simp [CVal.equals, CVal.equalsAll_iff a b]
  | .record ks a, .record ks' b => by simp [CVal.equals, CVal.equalsAll_iff a b]
  | .material i ks a, .material j ks' b => by simp [CVal.equals, CVal.equalsAll_iff a b, and_assoc]
  | .int _, .bool _ | .int _, .word _ | .int _, .list _ | .int _, .record _ _
  | .int _, .material _ _ _ | .bool _, .int _ | .bool _, .word _ | .bool _, .list _
  | .bool _, .record _ _ | .bool _, .material _ _ _ | .word _, .int _ | .word _, .bool _
  | .word _, .list _ | .word _, .record _ _ | .word _, .material _ _ _ | .list _, .int _
  | .list _, .bool _ | .list _, .word _ | .list _, .record _ _ | .list _, .material _ _ _
  | .record _ _, .int _ | .record _ _, .bool _ | .record _ _, .word _ | .record _ _, .list _
  | .record _ _, .material _ _ _ | .material _ _ _, .int _ | .material _ _ _, .bool _ | .material _ _ _, .word _
  | .material _ _ _, .list _ | .material _ _ _, .record _ _ => by simp [CVal.equals]

theorem CVal.equalsAll_iff : (xs ys : List CVal) → (CVal.equalsAll xs ys = true ↔ xs = ys)
  | [], [] => by simp [CVal.equalsAll]
  | x :: xs, y :: ys => by simp [CVal.equalsAll, CVal.equals_iff x y, CVal.equalsAll_iff xs ys]
  | [], _ :: _ | _ :: _, [] => by simp [CVal.equalsAll]

end

theorem CVal.equals_refl (x : CVal) : x.equals x = true := (CVal.equals_iff x x).2 rfl

theorem CVal.equals_comm (x y : CVal) : x.equals y = y.equals x := by
  cases h : y.equals x
  · cases h' : x.equals y
    · rfl
    · exact absurd ((CVal.equals_iff y x).2 ((CVal.equals_iff x y).1 h').symm) (by simp [h])
  · exact (CVal.equals_iff x y).2 ((CVal.equals_iff y x).1 h).symm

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

/-- `Builtin::ALL`'s order: `lerp clamp min max abs sqrt sin cos`, of whole
numbers; `clamp` is to the lesser and the greater of its bounds. Past
them, `8 + i` makes the document's material `i` of its definition's record:
a material is a record through an opaque call. -/
def CVal.call : Nat → List CVal → Option CVal
  | 1, [.int x, .int lo, .int hi] => some (.int (max (min lo hi) (min x (max hi lo))))
  | 2, [.int x, .int y] => some (.int (min x y))
  | 3, [.int x, .int y] => some (.int (max x y))
  | 4, [.int x] => some (.int (if x < 0 then -x else x))
  | f, [.record ks vs] => if 8 ≤ f then some (.material (f - 8) ks vs) else none
  | _, _ => none

def concrete : Ops CLit CVal where
  lit
    | .int n => .int n
    | .bool b => .bool b
    | .word s => .word s
  un := CVal.un
  bin := CVal.bin
  bool
    | .bool b => some b
    | _ => none
  ofBool := .bool
  list := .list
  items
    | .list xs => some xs
    | _ => none
  items_list _ := rfl
  index
    | .int n => if 0 ≤ n then some n.toNat else none
    | _ => none
  ofNat n := .int n
  record := .record
  entries
    | .record ks vs => some (ks, vs)
    | _ => none
  entries_record _ _ := rfl
  entries_list _ := rfl
  parts
    | .list xs => some xs
    | .record _ vs => some vs
    | _ => none
  parts_items v _ h := by cases v <;> simp_all
  parts_entries v _ _ h := by cases v <;> simp_all
  call := CVal.call

def CVal.toJson : CVal → Json
  | .int n => Json.mkObj [("int", n)]
  | .bool b => Json.mkObj [("bool", b)]
  | .word s => Json.mkObj [("word", s)]
  | .list xs => Json.mkObj [("list", Json.arr (xs.map CVal.toJson).toArray)]
  | .record ks vs => Json.mkObj [("record", Json.arr ((ks.zip (vs.map CVal.toJson)).map fun (k, v) =>
      Json.arr #[Json.str k, v]).toArray)]
  | .material i ks vs => Json.mkObj [("material", Json.arr #[Json.num (Lean.JsonNumber.fromNat i),
      Json.arr ((ks.zip (vs.map CVal.toJson)).map fun (k, v) => Json.arr #[Json.str k, v]).toArray])]

def CLit.fromJson (j : Json) : Except String CLit := do
  let (k, v) ← single j
  match k with
  | "int" => return .int (← v.getInt?)
  | "bool" => return .bool (← v.getBool?)
  | "word" => return .word (← v.getStr?)
  | k => throw s!"no literal `{k}`"

/-- An expression: `"nil"`, or one of `{"lit": [span, L]}`, `{"name": n}`,
`{"un": [op, E]}`, `{"bin": [op, E, E]}`, `{"logic": [k, E, E]}` (decided
when the left side is `k`), `{"cond": [E, E, E]}`, `{"let": [n, E, E]}`,
`{"cons": [E, E]}`, `{"index": [E, E]}`,
`{"each": [item, index or null, E, E]}`, `{"record": [[k, ...], E]}` (its
fields' values a list literal), `{"field": [E, k]}` and `{"call": [f, E]}`
(its arguments a list literal). -/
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
  | "record" =>
    let (ks, fs) ← pair v
    return .record (← (← ks.getArr?).toList.mapM (·.getStr?)) (← cexpr fs)
  | "field" =>
    let (r, k) ← pair v
    return .field (← cexpr r) (← k.getStr?)
  | "call" =>
    let (f, args) ← pair v
    return .call (← f.getNat?) (← cexpr args)
  | k => throw s!"no expression `{k}`"

/-- What `e` makes, with nothing bound and no inputs, and its leaves, each
once and in order: `[V, [span, ...]]`, or `null` for no value. -/
def deriveAnswer (e : Expr CLit) : Json :=
  match evalT concrete (fun _ => none) [] e with
  | some (v, d) => Json.arr #[v.toJson, Json.arr ((leaves d).eraseDups.mergeSort.map fun s => Json.num (Lean.JsonNumber.fromNat s)).toArray]
  | none => Json.null

end Fairlight.Derive
