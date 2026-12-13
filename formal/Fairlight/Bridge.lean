import Fairlight.Expr
import Fairlight.Json
import Fairlight.Derive.Concrete

/-!
# The two models, on what they share

The model of the check pass and the evaluator (`Expr.lean`) and the
derivation calculus run concretely (`Derive/Concrete.lean`) are two models
of one language, with expressions of their own, and each is held to its own
Rust by its own oracle. Nothing held them to each other. This translates an
expression of the calculus into the checker's, where both have it, and a
concrete value into the kind of value the checker's evaluator makes, so the
oracle can ask of generated expressions that the two agree:

- what the calculus makes, of its kind, is among the outcomes `evalAll`
  says a run could have;
- where the calculus makes nothing, `evalAll` has a refusal or a value past
  a bound among them.

`evalAll` has every outcome of every magnitude, so it may have more; that
it has no fewer is what is asked. The shared part is whole numbers and
booleans written, names bound to values, `-` and `not`, the operators but
`/`, `and` and `or`, `if`, lists and records written out, a field, an index,
and `clamp`, `min`, `max` and `abs`. The calculus's `let`s and loops, which
the checker's expressions have not, translate to nothing, as do its other
builtins and its materials.
-/

namespace Fairlight.Bridge

open Lean (Json)

/-- `Binary::ALL`'s order, as the checker's evaluator names each: all but
`/`, which the concrete calculus has not. -/
def binName : Nat → Option String
  | 0 => some "+" | 1 => some "-" | 2 => some "*"
  | 4 => some "<" | 5 => some "<=" | 6 => some ">" | 7 => some ">="
  | 8 => some "==" | 9 => some "!="
  | _ => none

/-- `Builtin::ALL`'s order, as the checker's evaluator names each: those of
whole numbers. -/
def callName : Nat → Option String
  | 1 => some "clamp" | 2 => some "min" | 3 => some "max" | 4 => some "abs"
  | _ => none

mutual

/-- The checker's expression for one of the calculus's, where it has one. -/
def expr : Derive.Expr Derive.CLit → Option Fairlight.Expr
  | .lit _ (.int _) => some .int
  | .lit _ (.bool _) => some .bool
  | .name n => some (.var n)
  | .un 0 a => (expr a).map (.unary "-")
  | .un 1 a => (expr a).map (.unary "not")
  | .bin op a b => do some (.binary (← binName op) (← expr a) (← expr b))
  | .logic k a b => do some (.binary (if k then "or" else "and") (← expr a) (← expr b))
  | .cond c a b => do some (.cond (← expr c) (← expr a) (← expr b))
  | .nil => some (.list [])
  | .cons a rest => do some (.list ((← expr a) :: (← chain rest)))
  | .index l i => do some (.index (← expr l) (← expr i))
  | .record ks fs => do some (.record (ks.zip (← chain fs)))
  | .field r k => (expr r).map (.field · k)
  | .call f args => do some (.call (← callName f) (← chain args))
  | _ => none

/-- The elements of a list literal, a chain of `cons`es ending in `nil`. -/
def chain : Derive.Expr Derive.CLit → Option (List Fairlight.Expr)
  | .nil => some []
  | .cons a rest => do some ((← expr a) :: (← chain rest))
  | _ => none

end

mutual

/-- The kind of value the checker's evaluator makes of a concrete one. -/
def value : Derive.CVal → Option Value
  | .int _ => some .int
  | .bool _ => some .bool
  | .word s => some (.name s)
  | .list xs => (values xs).map .list
  | .record ks vs => (values vs).map fun ws => .record (ks.zip ws)
  | .material .. => none

def values : List Derive.CVal → Option (List Value)
  | [] => some []
  | x :: xs => do some ((← value x) :: (← values xs))

end

/-- A concrete value as the oracle writes one. -/
partial def cvalFromJson (j : Json) : Except String Derive.CVal := do
  let (k, v) ← single j
  match k with
  | "int" => return .int (← v.getInt?)
  | "bool" => return .bool (← v.getBool?)
  | "list" => return .list (← (← v.getArr?).toList.mapM cvalFromJson)
  | "record" =>
    let fs ← (← v.getArr?).toList.mapM pair
    return .record (← fs.mapM fun (k, _) => k.getStr?) (← fs.mapM fun (_, x) => cvalFromJson x)
  | k => throw s!"no shared value `{k}`"

/-- Whether the two models agree of `e` with the names in `env`, and what
each made: `[agree, V | null, [V | null, ...]]`, or `null` where `e` or a
name's value is not in the shared part. -/
def answer (env : List (String × Derive.CVal)) (e : Derive.Expr Derive.CLit) : Json :=
  match expr e, env.mapM fun (n, v) => (value v).map (n, ·) with
  | some e', some env' =>
    let made := Derive.eval Derive.concrete (fun _ => none) env e
    let outcomes := (evalAll env' e').map fun o => match o with
      | .ok r => r.toJson
      | .refused | .past => Json.null
    let agree := match made with
      | some v => match value v with
        | some w => outcomes.contains w.toJson
        | none => false
      | none => outcomes.contains Json.null
    Json.arr #[Json.bool agree, (made.map Derive.CVal.toJson).getD Json.null, Json.arr outcomes.toArray]
  | _, _ => Json.null

end Fairlight.Bridge
