import Fairlight.Binary

/-!
# Expressions

The part of the expression language that computes a value from values:
literals, names in scope, lists, `-` and `not`, the binary operators and
`if`. What the check pass types one as (`check::synth`), and what the
evaluator makes of it (`env::eval`).

The model has no magnitudes, so it does not know whether a boolean is true:
`evalAll` is every outcome some run could have, both arms of an `if` and
`and` and `or` both deciding and not. An outcome is a value, or `none` for a
refusal.
-/

namespace Fairlight

inductive Expr where
  | int
  | num (u : Unit)
  | str (s : String)
  | bool
  | var (n : String)
  | list (es : List Expr)
  | unary (op : String) (e : Expr)
  | binary (op : String) (a b : Expr)
  | cond (c a b : Expr)
  deriving Repr, Inhabited

/-- `synth`'s rule for `-` and `not`: the type, and whether it is refused. -/
def unaryTy (op : String) : Ty → Ty × Bool
  | .num u => if op == "-" then (.num u, false) else (.unknown, true)
  | .int => if op == "-" then (.int, false) else (.unknown, true)
  | .bool => if op == "not" then (.bool, false) else (.unknown, true)
  | .unknown => if op == "-" then (.unknown, false) else if op == "not" then (.bool, false) else (.unknown, true)
  | .either _ => (.unknown, false)
  | _ => (.unknown, true)

/-- `check::synth` in a normal check, of the names in `env` typed: the type,
and whether the pass says anything is wrong in it. -/
def synth (env : List (String × Ty)) : Expr → Ty × Bool
  | .int => (.int, false)
  | .num u => (.num (.known u), false)
  | .str s => (.lit s, false)
  | .bool => (.bool, false)
  | .var n => ((env.lookup n).getD (.ident n), false)
  | .list es =>
    let rs := es.attach.map fun ⟨e, _⟩ => synth env e
    (.list (Ty.joinAll (rs.map (·.1))), rs.any (·.2))
  | .unary op e =>
    let (t, r) := synth env e
    let (u, r') := unaryTy op t
    (u, r || r')
  | .binary op a b =>
    let (ta, ra) := synth env a
    let (tb, rb) := synth env b
    let (t, r) := binTy op ta tb
    (t, ra || rb || r)
  | .cond c a b =>
    let (tc, rc) := synth env c
    let (ta, ra) := synth env a
    let (tb, rb) := synth env b
    (ta.join tb, rc || ra || rb || !tc.boolish)
decreasing_by
  all_goals simp_wf
  all_goals first
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | omega

/-- The evaluator's `-` and `not`. -/
def unaryVal (op : String) : Value → Option Value
  | .num u => if op == "-" then some (.num u) else none
  | .int => if op == "-" then some .int else none
  | .bool => if op == "not" then some .bool else none
  | _ => none

/-- Each list of outcomes, one from each, made into one: a list of the
values, or `none` where any was refused. -/
def outcomesOfList : List (List (Option Value)) → List (Option (List Value))
  | [] => [some []]
  | os :: rest =>
    (outcomesOfList rest).flatMap fun acc => os.map fun o =>
      match o, acc with
      | some v, some vs => some (v :: vs)
      | _, _ => none

/-- Every outcome `env::eval` could have, of the names in `env` holding
these values. -/
def evalAll (env : List (String × Value)) : Expr → List (Option Value)
  | .int => [some .int]
  | .num u => [some (.num u)]
  | .str s => [some (.str s)]
  | .bool => [some .bool]
  | .var n => [env.lookup n]
  | .list es =>
    (outcomesOfList (es.attach.map fun ⟨e, _⟩ => evalAll env e)).map (·.map .list)
  | .unary op e => (evalAll env e).map (·.bind (unaryVal op))
  | .binary op a b =>
    (evalAll env a).flatMap fun oa => match oa with
      | none => [none]
      | some va =>
        if op == "and" || op == "or" then
          if va matches .bool then
            some .bool :: (evalAll env b).map fun ob => match ob with
              | some .bool => some .bool
              | _ => none
          else [none]
        else (evalAll env b).map fun ob => match ob with
          | some vb => evalBin op va vb
          | none => none
  | .cond c a b =>
    (evalAll env c).flatMap fun oc => match oc with
      | some .bool => evalAll env a ++ evalAll env b
      | _ => [none]
decreasing_by
  all_goals simp_wf
  all_goals first
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | omega

end Fairlight
