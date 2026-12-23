import Fairlight.Binary
import Fairlight.Want
import Fairlight.Ty

/-!
# Expressions

The part of the expression language that computes a value from values:
literals, names, lists, records, a field, an index, a tagged value,
a call of a function, `-` and `not`, the binary operators and `if`. What the check pass types one
as (`check::synth`), and what the evaluator makes of it (`env::eval`).

The model has no magnitudes, so it does not know whether a boolean is true,
whether an index is past the end, or whether a sum of whole numbers is past
an `i64`: `evalAll` is every outcome some run could have, both arms of an
`if`, `and` and `or` both deciding and not, every element of a list
indexed and none, and every whole-number sum and its overflow. Nor does it
know what text `fixed` and `signed` write, which is a number's
digits: theirs is any text, given as the empty one; or how long `fill`
makes a list: it is empty, of one, or too long. An outcome is
a value, a refusal, or `past`: a refusal for a magnitude, which no type
says.

A value is never changed to fit a type: `if c { 1 } else { 2.5 }` makes a
whole number one way and a bare number the other, both of its type, since a
`number` is any number with no unit.

The names the evaluator binds itself, `t`, `window`, `pressed`,
`hovered` and `enabled`, are those names where no binding has them (`boundTy`,
`boundVal`). `theme.x` and `model.x`, where no binding is called `theme` or
`model`, are entries the names have as `theme.x` and `model.x`, which no
binding can be called (`entryName`); `model[i]` is the slot `model.s` of the
text `s` that `i` makes. A string with holes is any text, given as the empty
one, as `fixed`'s is.
-/

namespace Fairlight

/-- `env::FUNCTIONS`: a call of one of these is the function, and of any
other name a tagged value. -/
def functions : List String :=
  ["lerp", "clamp", "min", "max", "abs", "floor", "round", "sin", "cos", "sqrt", "fill", "fixed", "signed",
    "oklch", "linear_rgb", "mix", "lighten", "darken", "saturate", "desaturate", "metal"]

/-- `env::colour_function`: the wants of the arguments of a function that
makes a colour, if `f` is one. -/
def colourArgs (f : String) : Option (List Want) :=
  if f == "oklch" then some [.ratio, .ratio, .angle]
  else if f == "linear_rgb" then some [.ratio, .ratio, .ratio]
  else if f == "mix" then some [.colour, .colour, .ratio]
  else if f == "metal" then some [.colour]
  else if f == "lighten" || f == "darken" || f == "saturate" || f == "desaturate" then some [.colour, .ratio]
  else none

inductive Expr where
  | int
  | num (u : Unit)
  | str (s : String)
  | bool
  | hex
  | var (n : String)
  | list (es : List Expr)
  | tuple (es : List Expr)
  | record (fs : List (String × Expr))
  | field (e : Expr) (k : String)
  | index (e i : Expr)
  /-- A call of a name not among `functions`. -/
  | tag (n : String) (args : List Expr)
  /-- A call of one of `functions`. -/
  | call (f : String) (args : List Expr)
  | unary (op : String) (e : Expr)
  | binary (op : String) (a b : Expr)
  | cond (c a b : Expr)
  /-- `root.k` of `theme` or `model` where no binding has the name: an entry
  of the theme or a slot of the model, which the names have as `root.k`. -/
  | entry (root k : String)
  /-- `model[i]` where no binding is called `model`: the slot `i`'s text
  names. -/
  | slotAt (i : Expr)
  /-- A string with holes, whose text the model leaves out. -/
  | text (holes : List Expr)
  deriving Repr, Inhabited

/-- The name an entry of the theme or a slot of the model has among the
names. No binding has one, since no name the parser takes has a dot. -/
def entryName (root k : String) : String := root ++ "." ++ k

/-- The viewport's fields: its size, and how much of it the system draws
over at each edge, in pixels. -/
def windowFields : Fields :=
  .cons "w" (.num (.known .px)) (.cons "h" (.num (.known .px)) (.cons "inset" (.record
    (.cons "left" (.num (.known .px)) (.cons "top" (.num (.known .px)) (.cons "right" (.num (.known .px))
      (.cons "bottom" (.num (.known .px)) .nil))))) .nil))

/-- The type of a name no binding has: the time, the text scale, the
viewport, whether what is around is pressed, hovered or turned on, or a bare
word. -/
def boundTy (n : String) : Ty :=
  if n == "t" || n == "text_scale" then .num (.known .none)
  else if n == "window" then .record windowFields
  else if n == "pressed" || n == "hovered" || n == "enabled" then .bool
  else .ident n

/-- What the evaluator makes of a name no binding has. -/
def boundVal (n : String) : Value :=
  if n == "t" || n == "text_scale" then .num .none
  else if n == "window" then .record [("w", .num .px), ("h", .num .px), ("inset", .record
    [("left", .num .px), ("top", .num .px), ("right", .num .px), ("bottom", .num .px)])]
  else if n == "pressed" || n == "hovered" || n == "enabled" then .bool
  else .name n

/-- A name in a string's hole that names nothing, and would show as itself:
which the check pass says, as a likely misspelling. -/
def Expr.stray (env : List (String × Ty)) : Expr → Bool
  | .var n => (env.lookup n).isNone && (boundTy n matches .ident _)
  | _ => false

/-- The texts of the members of a union, if each is a string of known text. -/
def Tys.lits : Tys → Option (List String)
  | .nil => some []
  | .cons (.lit s) ts => (Tys.lits ts).map (s :: ·)
  | .cons _ _ => none

/-- The texts a type of known text may be, if it is one: one, or several. -/
def Ty.lits : Ty → Option (List String)
  | .lit s => some [s]
  | .either ts => ts.lits
  | _ => none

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
  | .unknown => (.unknown, false)
  | .either ts => match ts.fieldOf k with
    | some (u :: us) => (us.foldl Ty.join u, false)
    | _ => (.unknown, false)
  | _ => (.unknown, true)

/-- What an index may be without a complaint: a number,
or what may be one. -/
def Ty.numberish (t : Ty) : Bool := t.numeric || t matches .unknown | .either _

/-- A number in a unit, which `check::whole` refuses as an index; one in
none could be whole, and a normal check takes it. -/
def Ty.measured : Ty → Bool
  | .num (.known u) => u != .none
  | _ => false

/-- `synth`'s rule for `e[i]`, of the types of `e` and `i`. -/
def indexTy (t i : Ty) : Ty × Bool :=
  let ri := !i.numberish || i.measured
  match t.elem with
  | some u => (u, ri)
  | none => match t with
    | .unknown | .either _ => (.unknown, ri)
    | _ => (.unknown, true)

/-- `env::measured_args`: how many leading arguments of a function are one
quantity, and which, if any, is a bare fraction. -/
def measuredArgs (f : String) : Nat × Option Nat :=
  if f == "min" || f == "max" || f == "clamp" then (1000, none)
  else if f == "lerp" then (2, some 2)
  else (0, none)

/-- `check::call`'s complaint about an argument of a function's measured
ones, numbered from `i`, of these types, the first in `first`. -/
def mixedTys (f : String) (first : Option Unit) : Nat → List Ty → Bool
  | _, [] => false
  | i, t :: ts =>
    (match t with
      | .num (.known u) =>
        (0 < i && i < (measuredArgs f).1 && first.any (u != ·)) ||
          ((measuredArgs f).2 == some i && u != .none)
      | _ => false) || mixedTys f first (i + 1) ts

/-- Whether `check::call` holds argument `i` of `f` to be a number. -/
def numericArg (f : String) (i : Nat) : Bool :=
  if f == "sin" || f == "cos" then false
  else if f == "fill" then i == 1
  else true

/-- Whether argument `i` of `f` is a count, which is whole. -/
def wholeArg (f : String) (i : Nat) : Bool :=
  (f == "fill" && i == 1) || ((f == "fixed" || f == "signed") && (i == 1 || i == 2))

/-- An argument of `f` from `i` the check pass says is no number, or no
whole number where one is a count. -/
def argsWrong (f : String) : Nat → List Ty → Bool
  | _, [] => false
  | i, t :: ts => (numericArg f i && !t.numberish) || (wholeArg f i && t.measured) || argsWrong f (i + 1) ts

/-- Whether `check::call` says `f` was given the wrong number of arguments. -/
def arityWrong (f : String) (n : Nat) : Bool :=
  if f == "fixed" || f == "signed" then !(2 ≤ n && n ≤ 3)
  else if f == "lerp" || f == "clamp" then n != 3
  else if f == "min" || f == "max" || f == "fill" then n != 2
  else n != 1

/-- What a number's type is as a number: a whole number is a bare one. -/
def Ty.asNum (t : Ty) : Ty := match t.quantity with
  | some u => .num u
  | none => t

def Ty.isNum : Ty → Bool
  | .num _ => true
  | _ => false

/-- `check::call` of a colour function whose arguments want `ws`, of its
arguments' types: whether it says anything is wrong. -/
def colourSaid (ws : List Want) (tys : List Ty) : Bool :=
  tys.length != ws.length || (tys.zip ws).any fun p => !satisfies p.2 p.1

/-- `check::call` of a function, of its arguments' types: the type, and
whether it says anything is wrong. -/
def funTy (f : String) (tys : List Ty) : Ty × Bool :=
  let said := argsWrong f 0 tys || arityWrong f tys.length
  if let some ws := colourArgs f then (.colour, colourSaid ws tys)
  else if f == "fixed" || f == "signed" then (.str, said)
  else if f == "fill" then ((tys.head?.map Ty.list).getD .unknown, said)
  else if f == "sin" || f == "cos" then
    (.num (.known .none), said || (tys.head?.map (!satisfies .angle ·)).getD false)
  else if f == "sqrt" then (.num (.known .none), said)
  else if (f == "floor" || f == "round") && tys.head?.bind Ty.quantity == some (.known .none) then (.int, said)
  else if (f == "min" || f == "max" || f == "abs" || f == "clamp") && !tys.isEmpty && tys.all (· == .int) then
    (.int, said)
  else
    let tys := tys.map Ty.asNum
    let first := match tys.head? with
      | some (.num (.known u)) => some u
      | _ => none
    let mixed := mixedTys f first 0 tys
    if mixed || tys.any (!·.isNum) then (.num .unknown, said || mixed)
    else match tys.head? with
      | some (.num u) => (.num u, said)
      | _ => (.num .unknown, said)

/-- `check::synth` in a normal check, of the names in `env` typed: the type,
and whether the pass says anything is wrong in it. -/
def synth (env : List (String × Ty)) : Expr → Ty × Bool
  | .int => (.int, false)
  | .num u => (.num (.known u), false)
  | .str s => (.lit s, false)
  | .bool => (.bool, false)
  | .hex => (.colour, false)
  | .var n => ((env.lookup n).getD (boundTy n), false)
  | .list es =>
    let rs := es.attach.map fun ⟨e, _⟩ => synth env e
    (.list (Ty.joinAll (rs.map (·.1))), rs.any (·.2))
  | .tuple es =>
    let rs := es.attach.map fun ⟨e, _⟩ => synth env e
    (.tuple (Tys.ofList (rs.map (·.1))), rs.any (·.2))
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
  | .tag n args =>
    let rs := args.attach.map fun ⟨e, _⟩ => synth env e
    (.tagged n (Tys.ofList (rs.map (·.1))), rs.any (·.2))
  | .call f args =>
    let rs := args.attach.map fun ⟨e, _⟩ => synth env e
    let (t, r) := funTy f (rs.map (·.1))
    (t, rs.any (·.2) || r)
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
  | .entry root k => match env.lookup (entryName root k) with
    | some t => (t, false)
    | none => (.unknown, true)
  | .slotAt i =>
    let (ti, ri) := synth env i
    if !(ti.isText || ti matches .unknown | .either _) then (.unknown, true)
    else match ti.lits with
      | some (n :: ns) => match (n :: ns).mapM fun m => env.lookup (entryName "model" m) with
        | some (t :: ts) => (ts.foldl Ty.join t, ri)
        | _ => (.unknown, true)
      | _ => (.unknown, ri || ti != .unknown)
  | .text hs =>
    let rs := hs.attach.map fun ⟨e, _⟩ => synth env e
    (.str, rs.any (·.2) || hs.any (·.stray env))
decreasing_by
  all_goals simp_wf
  all_goals first
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ hs›; omega)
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

/-- What scales by a factor: a colour, a finish, whose light it scales, and
a gradient. -/
def Value.scaled : Value → Bool
  | .colour => true
  | .finish => true
  | .call "linear" _ => true
  | _ => false

/-- Whether `a op b` may scale a colour, a finish's light or a gradient by a
factor, which `env::binary_values` refuses below 0 or endless. Of a gradient
of no angle, which is no gradient and is refused all the same, it says so
too. -/
def scales (op : String) (a b : Value) : Bool :=
  op == "*" && ((a.scaled && b.isFactor) || (a.isFactor && b.scaled))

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
  | _ => [.refused]

/-- `e[i]` of `e`'s value, `i` being a whole number from 0. -/
def indexVal : Value → List (Outcome Value)
  | .list xs => xs.map .ok ++ [.past]
  | _ => [.refused]

/-- Counts and places, each a whole number from 0 to some bound: each in
order, the first that is not one refusing the rest. -/
def wholes : List Value → List (Outcome Bool)
  | [] => [.ok true]
  | .int :: rest => .past :: wholes rest
  | _ :: _ => [.refused]

/-- Of a measured argument in `u` numbered `i`, the first in `unit`: whether
`env::call` refuses it. -/
def mixedVals (f : String) (unit : Unit) : Nat → List Value → Bool
  | _, [] => false
  | i, v :: vs =>
    (match v.quantity with
      | some u => (0 < i && i < (measuredArgs f).1 && u != unit) || ((measuredArgs f).2 == some i && u != .none)
      | none => false) || mixedVals f unit (i + 1) vs

def Value.isInt : Value → Bool
  | .int => true
  | _ => false

/-- The number of arguments `env::call` wants of a function past its
special cases. -/
def arity (f : String) : Nat :=
  if f == "lerp" || f == "clamp" then 3 else if f == "min" || f == "max" then 2 else 1

/-- A colour, or a light. -/
def Value.isColour : Value → Bool
  | .colour => true
  | _ => false

/-- An angle, which is in degrees. -/
def Value.isDeg : Value → Bool
  | .num .deg => true
  | _ => false

/-- `colour_call`'s colour argument `v`, and what follows it: refused if it
is no colour, and past if it is a light brighter than white, which the
model does not tell from a colour. -/
def colourGiven (v : Value) (k : List (Outcome Value)) : List (Outcome Value) :=
  if v.isColour then .past :: k else [.refused]

/-- `env::colour_call`, of the arguments' values, in the order it reads
them: a lightness or a fraction past 0 to 1, a chroma or a channel of
light below 0 or endless, and an endless amount to saturate by are past a bound. The last is among
what `colourGiven` says of the colour before it, so the four that move a
colour are one case. -/
def colourVal (f : String) (vs : List Value) : List (Outcome Value) :=
  if f == "oklch" then match vs with
    | [l, c, h] =>
      if !l.isFactor then [.refused]
      else .past :: if !c.isFactor then [.refused]
      else .past :: if h.isDeg then [.ok .colour] else [.refused]
    | _ => [.refused]
  else if f == "linear_rgb" then match vs with
    | [r, g, b] =>
      if !r.isFactor then [.refused]
      else .past :: if !g.isFactor then [.refused]
      else .past :: if !b.isFactor then [.refused]
      else .past :: [.ok .colour]
    | _ => [.refused]
  else if f == "mix" then match vs with
    | [a, b, t] => if !t.isFactor then [.refused] else .past :: colourGiven a (colourGiven b [.ok .colour])
    | _ => [.refused]
  else if f == "metal" then match vs with
    | [c] => colourGiven c [.ok .colour]
    | _ => [.refused]
  else match vs with
    | [c, by_] => colourGiven c (if by_.isFactor then [.ok .colour] else [.refused])
    | _ => [.refused]

/-- `env::call` of a function, of its arguments' values. -/
def funVal (f : String) (vs : List Value) : List (Outcome Value) :=
  if (colourArgs f).isSome then colourVal f vs
  else if f == "fixed" || f == "signed" then match vs with
    | v :: rest => if v.quantity.isSome then (wholes rest).map (·.map fun _ => .str "") else [.refused]
    | [] => [.refused]
  else if f == "fill" then match vs with
    | [v, .int] => [.past, .ok (.list []), .ok (.list [v])]
    | _ => [.refused]
  else if f == "sin" || f == "cos" then match vs with
    | [.num u] => if u == .deg then [.ok (.num .none)] else [.refused]
    | _ => [.refused]
  else
    let unit := (vs.head?.bind Value.quantity).getD .none
    if mixedVals f unit 0 vs || vs.any (·.quantity.isNone) then [.refused]
    else if (f == "min" || f == "max" || f == "abs" || f == "clamp") && vs.all Value.isInt then
      if vs.length != arity f then [.refused]
      else if f == "abs" then [.ok .int, .past]
      else [.ok .int]
    else if (f == "floor" || f == "round") && unit == .none then
      if vs.length != 1 then [.refused] else [.ok .int, .past]
    else if vs.length != arity f then [.refused]
    else [.ok (.num (if f == "sqrt" then .none else unit))]

/-- Whether `env::call` refuses `f`'s arguments by their number before it
evaluates them. -/
def refusedUnseen (f : String) (n : Nat) : Bool :=
  (f == "fill" && n != 2) || ((f == "fixed" || f == "signed") && !(n == 2 || n == 3))

/-- Every outcome `env::eval` could have, of the names typed in `tys`
holding the values in `env`. -/
def evalAll (env : List (String × Value)) : Expr → List (Outcome Value)
  | .int => [.ok .int]
  | .num u => [.ok (.num u)]
  | .str s => [.ok (.str s)]
  | .bool => [.ok .bool]
  | .hex => [.ok .colour]
  | .var n => [.ok ((env.lookup n).getD (boundVal n))]
  | .list es => ((outcomesOfList (es.attach.map fun ⟨e, _⟩ => evalAll env e)).map (·.map .list))
  | .tuple es =>
    (outcomesOfList (es.attach.map fun ⟨e, _⟩ => evalAll env e)).map (·.map .tuple)
  | .record fs =>
    (outcomesOfList (fs.attach.map fun ⟨p, _⟩ => (evalAll env p.2).map (·.map (p.1, ·)))).map (·.map .record)
  | .field e k => ((evalAll env e).flatMap (·.bind (fieldVal · k)))
  | .index e i => ((evalAll env i).flatMap (·.bind fun vi => match vi with
      | .int => .past :: (evalAll env e).flatMap (·.bind indexVal)
      | _ => [.refused]))
  | .tag n args =>
    (outcomesOfList (args.attach.map fun ⟨e, _⟩ => evalAll env e)).map (·.map (.call n))
  | .call f args => (if refusedUnseen f args.length then [.refused]
    else (outcomesOfList (args.attach.map fun ⟨e, _⟩ => evalAll env e)).flatMap (·.bind (funVal f)))
  | .unary op e => (evalAll env e).flatMap (·.bind fun v =>
      .ofOption (unaryVal op v) :: if op == "-" && v matches .int then [.past] else [])
  | .binary op a b =>
    (evalAll env a).flatMap (·.bind fun va =>
      if op == "and" || op == "or" then
        if va matches .bool then
          .ok .bool :: (evalAll env b).flatMap (·.bind fun vb => if vb matches .bool then [.ok .bool] else [.refused])
        else [.refused]
      else (evalAll env b).flatMap (·.bind fun vb =>
        .ofOption (evalBin op va vb) :: if overflows op va vb || scales op va vb then [.past] else []))
  | .cond c a b => ((evalAll env c).flatMap (·.bind fun vc => if vc matches .bool then evalAll env a ++ evalAll env b else [.refused]))
  | .entry root k => [.ofOption (env.lookup (entryName root k))]
  | .slotAt i => ((evalAll env i).flatMap (·.bind fun v => match v with
    | .str s => [.ofOption (env.lookup (entryName "model" s))]
    | _ => [.refused]))
  | .text hs => (outcomesOfList (hs.attach.map fun ⟨e, _⟩ => evalAll env e)).map (·.map fun _ => .str "")
decreasing_by
  all_goals simp_wf
  all_goals first
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ es›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ args›; omega)
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ hs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | omega

end Fairlight
