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

The calculus has literals, inputs, names and `let`, operators, `and` and
`or`, `if`, lists, indexing and loops. A list literal is a chain of
`cons`es, which keeps every inductive here unnested. Records are lists with
names, and components a `let` of their props around a body; neither is
modelled yet.

A container's elements are found by `elements`, which reads only what
decides the container's shape, and a replay reads only the element it
needs: so a replay reads nothing but its derivation's leaves.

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
  list : List V → V
  /-- The elements of a list. -/
  items : V → Option (List V)
  items_list : ∀ xs, items (list xs) = some xs
  /-- The element an index names, if it names one. -/
  index : V → Option Nat
  /-- A loop's index. -/
  ofNat : Nat → V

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
  /-- `[]`, and `a` before the elements of `rest`: a list literal. -/
  | nil
  | cons (a rest : Expr L)
  | index (l i : Expr L)
  /-- `for (pos, item) in l { body }`: what the body makes of each element. -/
  | each (item : String) (pos : Option String) (l body : Expr L)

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
  | nil
  | cons (head tail : Deriv L V)
  /-- Element `n`, made as `from` says, of the list `l` made, read where
  the index `i` made `n`. -/
  | index (l i : Deriv L V) (n : Nat) (from_ : Deriv L V)
  /-- A loop over the list `l` made, its bodies' derivations a chain of
  `cons`es. -/
  | each (l bodies : Deriv L V)
  /-- A loop's index. -/
  | position (n : Nat)
  /-- Element `n` of the list `d` made, where nothing traced its elements
  one by one: a list from outside, or one an operator made. -/
  | elem (d : Deriv L V) (n : Nat)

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
  | .nil => .nil
  | .cons a rest => .cons (a.edit σ) (rest.edit σ)
  | .index l i => .index (l.edit σ) (i.edit σ)
  | .each item pos l body => .each item pos (l.edit σ) (body.edit σ)

variable (O : Ops L V) (inp : Nat → Option V)

/-- The names a loop's body sees for an element `x` at the place `pos_`. -/
def bindLoop {α : Type} (item : String) (pos : Option String) (x pos_ : α)
    (ρ : List (String × α)) : List (String × α) :=
  match pos with
  | some p => (p, pos_) :: (item, x) :: ρ
  | none => (item, x) :: ρ

/-- `body`, as `ev` evaluates it, of each element from the `i`th. -/
def loop {α β : Type} (ev : List (String × α) → Option β) (item : String) (pos : Option String)
    (posVal : Nat → α) (ρ : List (String × α)) : Nat → List α → Option (List β)
  | _, [] => some []
  | i, x :: xs => match ev (bindLoop item pos x (posVal i) ρ), loop ev item pos posVal ρ (i + 1) xs with
    | some v, some vs => some (v :: vs)
    | _, _ => none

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
  | _, .nil => some (O.list [])
  | ρ, .cons a rest => match eval ρ a, eval ρ rest with
    | some x, some t => (O.items t).map fun xs => O.list (x :: xs)
    | _, _ => none
  | ρ, .index l i => match eval ρ l, eval ρ i with
    | some lv, some iv => match O.items lv, O.index iv with
      | some xs, some n => xs[n]?
      | _, _ => none
    | _, _ => none
  | ρ, .each item pos l body => match eval ρ l with
    | some lv => match O.items lv with
      | some xs => (loop (fun ρ' => eval ρ' body) item pos O.ofNat ρ 0 xs).map O.list
      | none => none
    | none => none

mutual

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
  | .nil => some (O.list [])
  | .cons h t => match replay σ h, replay σ t with
    | some x, some tv => (O.items tv).map fun xs => O.list (x :: xs)
    | _, _ => none
  | .index l i n from_ => match replay σ i, elements σ l with
    | some iv, some ds => if O.index iv = some n ∧ n < ds.length then replay σ from_ else none
    | _, _ => none
  | .each l bodies => match elements σ l, elements σ bodies with
    | some ds, some bs => if ds.length = bs.length then replay σ bodies else none
    | _, _ => none
  | .position n => some (O.ofNat n)
  | .elem d n => match replay σ d with
    | some v => (O.items v).bind (·[n]?)
    | none => none
termination_by d => (sizeOf d, 0)

/-- The derivations of the elements of the list a derivation made, reading
only what decides its shape. -/
def elements (σ : Edit L) : Deriv L V → Option (List (Deriv L V))
  | .nil => some []
  | .cons h t => (elements σ t).map (h :: ·)
  | .name d => elements σ d
  | .cond test t branch => match replay σ test with
    | some x => match O.bool x with
      | some b => if b = t then elements σ branch else none
      | none => none
    | none => none
  | .index l i n from_ => match replay σ i, elements σ l with
    | some iv, some ds => if O.index iv = some n ∧ n < ds.length then elements σ from_ else none
    | _, _ => none
  | .each l bodies => match elements σ l, elements σ bodies with
    | some ds, some bs => if ds.length = bs.length then some bs else none
    | _, _ => none
  | d => match replay σ d with
    | some v => (O.items v).map fun xs => (List.range xs.length).map (.elem d)
    | none => none
termination_by d => (sizeOf d, 1)

end

/-- The derivation of element `n` of the list `d` made, as evaluation
traces it. -/
def element (d : Deriv L V) (n : Nat) : Deriv L V :=
  ((elements O Edit.none d).bind (·[n]?)).getD (.elem d n)

/-- A loop's bodies' derivations, as the derivation of the list they make. -/
def chain : List (Deriv L V) → Deriv L V
  | [] => .nil
  | d :: ds => .cons d (chain ds)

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
  | _, .nil => some (O.list [], .nil)
  | ρ, .cons a rest => match evalT ρ a, evalT ρ rest with
    | some (x, dx), some (t, dt) => (O.items t).map fun xs => (O.list (x :: xs), .cons dx dt)
    | _, _ => none
  | ρ, .index l i => match evalT ρ l, evalT ρ i with
    | some (lv, dl), some (iv, di) => match O.items lv, O.index iv with
      | some xs, some n => xs[n]?.map fun x => (x, .index dl di n (element O dl n))
      | _, _ => none
    | _, _ => none
  | ρ, .each item pos l body => match evalT ρ l with
    | some (lv, dl) => match O.items lv with
      | some xs =>
        let traced := xs.zipIdx.map fun (x, i) => (x, element O dl i)
        (loop (fun ρ' => evalT ρ' body) item pos (fun i => (O.ofNat i, .position i)) ρ 0 traced).map
          fun made => (O.list (made.map Prod.fst), .each dl (chain (made.map Prod.snd)))
      | none => none
    | none => none

mutual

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
  | .nil => []
  | .cons h t => leaves h ++ leaves t
  | .index l i _ from_ => leaves from_ ++ leaves i ++ shape l
  | .each l bodies => shape l ++ leaves bodies
  | .position _ => []
  | .elem d _ => leaves d

/-- The literals that can change the shape of the list a derivation made:
which list it is, and how long, and not what it holds. -/
def shape : Deriv L V → List Nat
  | .nil => []
  | .cons _ t => shape t
  | .name d => shape d
  | .cond t _ b => leaves t ++ shape b
  | .index l i _ from_ => shape from_ ++ leaves i ++ shape l
  | .each l bodies => shape l ++ shape bodies
  | d => leaves d

end

end Fairlight.Derive
