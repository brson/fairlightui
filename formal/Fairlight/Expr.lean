import Fairlight.Binary

/-!
# Expressions

The part of the expression language that computes a value from values:
literals, names, lists, records, a field, an index, a range, a tagged value,
`-` and `not`, the binary operators and `if`. What the check pass types one
as (`check::synth`), and what the evaluator makes of it (`env::eval`).

The model has no magnitudes, so it does not know whether a boolean is true,
whether an index is past the end, or whether a sum of whole numbers is past
an `i64`: `evalAll` is every outcome some run could have, both arms of an
`if`, `and` and `or` both deciding and not, every element of a list
indexed and none, and every whole-number sum and its overflow. An outcome is
a value, a refusal, or `past`: a refusal for a magnitude, which no type
says.

What it leaves out: a name the evaluator binds itself (`t`, `window`,
`pressed`, `hovered`) or resolves before evaluating (`theme.x`, `model.x`,
`model[x]`), a string with holes, and a call of a function.
-/

namespace Fairlight

/-- `env::FUNCTIONS`: a call of one of these is the function, and of any
other name a tagged value. -/
def functions : List String :=
  ["lerp", "clamp", "min", "max", "abs", "floor", "round", "sin", "cos", "sqrt", "format", "fill", "fixed", "signed"]

inductive Expr where
  | int
  | num (u : Unit)
  | str (s : String)
  | bool
  | hex
  | var (n : String)
  | list (es : List Expr)
  | record (fs : List (String × Expr))
  | field (e : Expr) (k : String)
  | index (e i : Expr)
  | range (a b : Expr)
  /-- A call of a name not among `functions`. -/
  | tag (n : String) (args : List Expr)
  | unary (op : String) (e : Expr)
  | binary (op : String) (a b : Expr)
  | cond (c a b : Expr)
  deriving Repr, Inhabited

/-! ## Types -/

/-- `synth`'s rule for `-` and `not`: the type, and whether it is refused. -/
def unaryTy (op : String) : Ty → Ty × Bool
  | .num u => if op == "-" then (.num u, false) else (.unknown, true)
  | .int => if op == "-" then (.int, false) else (.unknown, true)
  | .bool => if op == "not" then (.bool, false) else (.unknown, true)
  | .unknown => if op == "-" then (.unknown, false) else if op == "not" then (.bool, false) else (.unknown, true)
  | .either _ => (.unknown, false)
  | _ => (.unknown, true)

/-- The field `k` of each member of a union, if each is a record that has
one. -/
def Tys.fieldOf (k : String) : Tys → Option (List Ty)
  | .nil => some []
  | .cons (.record fs) ts => do
    let u ← fs.lookup k
    let us ← Tys.fieldOf k ts
    pure (u :: us)
  | .cons _ _ => none

/-- `synth`'s rule for `e.k`, of `e`'s type. -/
def fieldTy (t : Ty) (k : String) : Ty × Bool :=
  match t with
  | .record fs => match fs.lookup k with
    | some u => (u, false)
    | none => (.unknown, true)
  | .finish =>
    if k == "albedo" then (.albedo, false)
    else if k == "emission" then (.colour, false)
    else if k == "material" then (.material, false)
    else (.unknown, true)
  | .material => if k == "name" then (.str, false) else (.unknown, true)
  | .range => if k == "lo" || k == "hi" then (.num (.known .none), false) else (.unknown, true)
  | .unknown => (.unknown, false)
  | .either ts => match ts.fieldOf k with
    | some (u :: us) => (us.foldl Ty.join u, false)
    | _ => (.unknown, false)
  | _ => (.unknown, true)

/-- What an index or a range's end may be without a complaint: a number,
or what may be one. -/
def Ty.numberish (t : Ty) : Bool := t.numeric || t matches .unknown | .either _

/-- A number of a known unit, which `check::whole` refuses as an index. -/
def Ty.measured : Ty → Bool
  | .num (.known _) => true
  | _ => false

/-- `synth`'s rule for `e[i]`, of the types of `e` and `i`. -/
def indexTy (t i : Ty) : Ty × Bool :=
  let ri := !i.numberish || i.measured
  match t with
  | .list u => (u, ri)
  | .ident _ | .word => (.indexed, ri)
  | .unknown | .either _ => (.unknown, ri)
  | _ => (.unknown, true)

/-- `check::synth` in a normal check, of the names in `env` typed: the type,
and whether the pass says anything is wrong in it. -/
def synth (env : List (String × Ty)) : Expr → Ty × Bool
  | .int => (.int, false)
  | .num u => (.num (.known u), false)
  | .str s => (.lit s, false)
  | .bool => (.bool, false)
  | .hex => (.colour, false)
  | .var n => ((env.lookup n).getD (.ident n), false)
  | .list es =>
    let rs := es.attach.map fun ⟨e, _⟩ => synth env e
    (.list (Ty.joinAll (rs.map (·.1))), rs.any (·.2))
  | .record fs =>
    let rs := fs.attach.map fun ⟨p, _⟩ => (p.1, synth env p.2)
    (.record (Fields.ofList (rs.map fun r => (r.1, r.2.1))), rs.any (·.2.2))
  | .field e k =>
    let (t, r) := synth env e
    let (u, r') := fieldTy t k
    (u, r || r')
  | .index e i =>
    let (ti, ri) := synth env i
    let (te, re) := synth env e
    let (u, r) := indexTy te ti
    (u, ri || re || r)
  | .range a b =>
    let (ta, ra) := synth env a
    let (tb, rb) := synth env b
    (.range, ra || rb || !ta.numberish || !tb.numberish)
  | .tag n args =>
    let rs := args.attach.map fun ⟨e, _⟩ => synth env e
    (.tagged n (Tys.ofList (rs.map (·.1))), rs.any (·.2))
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
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | omega

/-! ## Outcomes -/

/-- How a run ends. -/
inductive Outcome (α : Type) where
  | ok (a : α)
  /-- Refused for what the value is. -/
  | refused
  /-- Refused for how big it is, which no type says: an index past the end
  or below zero, a whole number past an `i64`. -/
  | past
  deriving Repr

namespace Outcome

def ofOption : Option α → Outcome α
  | some a => .ok a
  | none => .refused

def map (f : α → β) : Outcome α → Outcome β
  | .ok a => .ok (f a)
  | .refused => .refused
  | .past => .past

/-- What follows a step: the outcomes of `f` of its value, or its failure. -/
def bind (o : Outcome α) (f : α → List (Outcome β)) : List (Outcome β) :=
  match o with
  | .ok a => f a
  | .refused => [.refused]
  | .past => [.past]

end Outcome

/-- The evaluator's `-` and `not`. -/
def unaryVal (op : String) : Value → Option Value
  | .num u => if op == "-" then some (.num u) else none
  | .int => if op == "-" then some .int else none
  | .bool => if op == "not" then some .bool else none
  | _ => none

/-- Whether `a op b` is whole-number arithmetic, which is past an `i64` for
some magnitudes. -/
def overflows (op : String) (a b : Value) : Bool :=
  (a matches .int) && (b matches .int) && ["+", "-", "*"].contains op

/-- Each part's outcomes, one from each, in order, made into one: the
values, or the first part's failure. -/
def outcomesOfList : List (List (Outcome α)) → List (Outcome (List α))
  | [] => [.ok []]
  | os :: rest => os.flatMap fun o => o.bind fun a => (outcomesOfList rest).map (·.map (a :: ·))

/-- `Value::field`, and `env::eval`'s `name` of a material. -/
def fieldVal (v : Value) (k : String) : List (Outcome Value) :=
  match v with
  | .record fs => [.ofOption (fs.lookup k)]
  | .finish =>
    if k == "albedo" then [.ok .colour, .ok (.call "linear" [.num .deg, .colour, .colour])]
    else if k == "emission" then [.ok .colour]
    else if k == "material" then [.ok .material]
    else [.refused]
  -- Its name is the table's, which the model has not; any text is of its type.
  | .material => if k == "name" then [.ok (.str "")] else [.refused]
  | .range => if k == "lo" || k == "hi" then [.ok (.num .none)] else [.refused]
  | _ => [.refused]

/-- `e[i]` of `e`'s value, `i` being a whole number from 0. -/
def indexVal : Value → List (Outcome Value)
  | .list xs => xs.map .ok ++ [.past]
  | .name n => [.ok (.indexed n)]
  | _ => [.refused]

/-- Every outcome `env::eval` could have, of the names in `env` holding
these values. -/
def evalAll (env : List (String × Value)) : Expr → List (Outcome Value)
  | .int => [.ok .int]
  | .num u => [.ok (.num u)]
  | .str s => [.ok (.str s)]
  | .bool => [.ok .bool]
  | .hex => [.ok .colour]
  | .var n => [.ok ((env.lookup n).getD (.name n))]
  | .list es =>
    (outcomesOfList (es.attach.map fun ⟨e, _⟩ => evalAll env e)).map (·.map .list)
  | .record fs =>
    (outcomesOfList (fs.attach.map fun ⟨p, _⟩ => (evalAll env p.2).map (·.map (p.1, ·)))).map (·.map .record)
  | .field e k => (evalAll env e).flatMap (·.bind (fieldVal · k))
  | .index e i =>
    (evalAll env i).flatMap (·.bind fun vi => match vi with
      | .int => .past :: (evalAll env e).flatMap (·.bind indexVal)
      | _ => [.refused])
  | .range a b =>
    (evalAll env a).flatMap (·.bind fun va =>
      if va.quantity.isSome then
        (evalAll env b).flatMap (·.bind fun vb => if vb.quantity.isSome then [.ok .range] else [.refused])
      else [.refused])
  | .tag n args =>
    (outcomesOfList (args.attach.map fun ⟨e, _⟩ => evalAll env e)).map (·.map (.call n))
  | .unary op e => (evalAll env e).flatMap (·.bind fun v =>
      .ofOption (unaryVal op v) :: if op == "-" && v matches .int then [.past] else [])
  | .binary op a b =>
    (evalAll env a).flatMap (·.bind fun va =>
      if op == "and" || op == "or" then
        if va matches .bool then
          .ok .bool :: (evalAll env b).flatMap (·.bind fun vb => if vb matches .bool then [.ok .bool] else [.refused])
        else [.refused]
      else (evalAll env b).flatMap (·.bind fun vb =>
        .ofOption (evalBin op va vb) :: if overflows op va vb then [.past] else []))
  | .cond c a b =>
    (evalAll env c).flatMap (·.bind fun vc => if vc matches .bool then evalAll env a ++ evalAll env b else [.refused])
decreasing_by
  all_goals simp_wf
  all_goals first
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | omega

end Fairlight
