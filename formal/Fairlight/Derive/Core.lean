/-!
# Derivations: the core calculus

The model of `crates/fairlightui-derive`: an evaluator whose values carry how
they were made, down to every literal that fed them, and the replay that
makes a value again from its derivation with literals edited. See
`botdocs/plan-derivations.md`.

The operators are parameters, `Ops`: the laws proved of this model hold of
*any* operator semantics, since evaluation and replay both make every value
with the same functions. That is what lets the model leave floating point
out entirely while the Rust works in `f32`.

This file is the scalar fragment: literals, inputs, names and `let`,
operators, `and` and `or`, and `if`. Containers, loops and components
follow.

An outcome is `Option`: `none` is a refusal or, for a replay, an `if` or a
short circuit that would go another way. The laws are insensitive to it,
as noninterference is to termination: they say what a value is when there
is one.
-/

namespace Fairlight.Derive

/-- What the operators make of values, of a type of literals `L` and of
values `V`. -/
structure Ops (L V : Type) where
  lit : L → V
  un : Nat → V → Option V
  bin : Nat → V → V → Option V
  /-- Whether a value is true or false, if it is either. -/
  bool : V → Option Bool
  ofBool : Bool → V
  /-- A bare name that names no binding. -/
  word : String → V

variable {L V : Type}

/-- An expression. A literal has the span that names it. -/
inductive Expr (L : Type) where
  | lit (s : Nat) (l : L)
  /-- A value from outside: the model, the clock. -/
  | input (k : Nat)
  | name (n : String)
  | un (op : Nat) (a : Expr L)
  | bin (op : Nat) (a b : Expr L)
  /-- `and` (`k = false`) or `or` (`k = true`): decided when the left side
  is `k`. -/
  | logic (k : Bool) (a b : Expr L)
  | cond (c a b : Expr L)
  | letIn (n : String) (v body : Expr L)

/-- How a value was made. -/
inductive Deriv (L V : Type) where
  | lit (s : Nat) (l : L)
  /-- From outside, or a bare word: no literal of the program. -/
  | input (v : V)
  | name (of : Deriv L V)
  | un (op : Nat) (a : Deriv L V)
  | bin (op : Nat) (a b : Deriv L V)
  /-- `and` or `or` decided by its left side. -/
  | decided (k : Bool) (a : Deriv L V)
  /-- `and` or `or` not decided by its left side: its right side's. -/
  | logic (k : Bool) (a b : Deriv L V)
  | cond (test : Deriv L V) (taken : Bool) (branch : Deriv L V)

/-- An edit: the literal each span is now, where it is changed. -/
abbrev Edit (L : Type) := Nat → Option L

/-- No edit. -/
def Edit.none : Edit L := fun _ => Option.none

def Expr.edit (σ : Edit L) : Expr L → Expr L
  | .lit s l => .lit s ((σ s).getD l)
  | .input k => .input k
  | .name n => .name n
  | .un op a => .un op (a.edit σ)
  | .bin op a b => .bin op (a.edit σ) (b.edit σ)
  | .logic k a b => .logic k (a.edit σ) (b.edit σ)
  | .cond c a b => .cond (c.edit σ) (a.edit σ) (b.edit σ)
  | .letIn n v body => .letIn n (v.edit σ) (body.edit σ)

variable (O : Ops L V) (inp : Nat → Option V)

/-- What `e` makes, untraced, with the names in `ρ`. -/
def eval : List (String × V) → Expr L → Option V
  | _, .lit _ l => some (O.lit l)
  | _, .input k => inp k
  | ρ, .name n => some ((ρ.lookup n).getD (O.word n))
  | ρ, .un op a => match eval ρ a with
    | some x => O.un op x
    | none => none
  | ρ, .bin op a b => match eval ρ a, eval ρ b with
    | some x, some y => O.bin op x y
    | _, _ => none
  | ρ, .logic k a b => match eval ρ a with
    | some x => match O.bool x with
      | some bx => if bx = k then some (O.ofBool bx) else match eval ρ b with
        | some y => (O.bool y).map O.ofBool
        | none => none
      | none => none
    | none => none
  | ρ, .cond c a b => match eval ρ c with
    | some x => match O.bool x with
      | some true => eval ρ a
      | some false => eval ρ b
      | none => none
    | none => none
  | ρ, .letIn n v body => match eval ρ v with
    | some x => eval ((n, x) :: ρ) body
    | none => none

/-- What `e` makes and how, with the names in `ρ` bound to values and how
each was made. -/
def evalT : List (String × (V × Deriv L V)) → Expr L → Option (V × Deriv L V)
  | _, .lit s l => some (O.lit l, .lit s l)
  | _, .input k => (inp k).map fun v => (v, .input v)
  | ρ, .name n => some (match ρ.lookup n with
    | some (v, d) => (v, .name d)
    | none => (O.word n, .input (O.word n)))
  | ρ, .un op a => match evalT ρ a with
    | some (x, dx) => (O.un op x).map fun y => (y, .un op dx)
    | none => none
  | ρ, .bin op a b => match evalT ρ a, evalT ρ b with
    | some (x, dx), some (y, dy) => (O.bin op x y).map fun z => (z, .bin op dx dy)
    | _, _ => none
  | ρ, .logic k a b => match evalT ρ a with
    | some (x, dx) => match O.bool x with
      | some bx => if bx = k then some (O.ofBool bx, .decided k dx) else match evalT ρ b with
        | some (y, dy) => (O.bool y).map fun by_ => (O.ofBool by_, .logic k dx dy)
        | none => none
      | none => none
    | none => none
  | ρ, .cond c a b => match evalT ρ c with
    | some (x, dx) => match O.bool x with
      | some true => (evalT ρ a).map fun (v, dv) => (v, .cond dx true dv)
      | some false => (evalT ρ b).map fun (v, dv) => (v, .cond dx false dv)
      | none => none
    | none => none
  | ρ, .letIn n v body => match evalT ρ v with
    | some x => evalT ((n, x) :: ρ) body
    | none => none

/-- The value a derivation makes again, its literals edited by `σ`. -/
def replay (σ : Edit L) : Deriv L V → Option V
  | .lit s l => some (O.lit ((σ s).getD l))
  | .input v => some v
  | .name d => replay σ d
  | .un op a => match replay σ a with
    | some x => O.un op x
    | none => none
  | .bin op a b => match replay σ a, replay σ b with
    | some x, some y => O.bin op x y
    | _, _ => none
  | .decided k a => match replay σ a with
    | some x => match O.bool x with
      | some bx => if bx = k then some (O.ofBool bx) else none
      | none => none
    | none => none
  | .logic k a b => match replay σ a with
    | some x => match O.bool x with
      | some bx => if bx = k then some (O.ofBool bx) else match replay σ b with
        | some y => (O.bool y).map O.ofBool
        | none => none
      | none => none
    | none => none
  | .cond test t branch => match replay σ test with
    | some x => match O.bool x with
      | some b => if b = t then replay σ branch else none
      | none => none
    | none => none

/-- The literals that can change what a derivation made. -/
def leaves : Deriv L V → List Nat
  | .lit s _ => [s]
  | .input _ => []
  | .name d => leaves d
  | .un _ a => leaves a
  | .bin _ a b => leaves a ++ leaves b
  | .decided _ a => leaves a
  | .logic _ a b => leaves a ++ leaves b
  | .cond t _ b => leaves t ++ leaves b

end Fairlight.Derive
