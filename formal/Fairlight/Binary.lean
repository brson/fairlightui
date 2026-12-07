import Fairlight.Fits

/-!
# Operators

What the check pass makes of `x op y` (`check::binary_ty`), and what the
evaluator does with two values (`env::binary_values`, and `env::binary`'s
`and` and `or`).

Magnitudes are left out, as everywhere in the model, so two things are
abstracted: whether a boolean is true, and how big a number is. `and` and
`or` evaluate their right side when the left does not decide them, so the
model's evaluator is the run where it does not, which is the run in which
either can fail; and whole-number arithmetic succeeds, where in the Rust it
fails past an `i64`, the one way an operator fails that no type here says,
which `evalAll` adds.
-/

namespace Fairlight

/-- `Ty::quantity`: what a number of this type is measured in, a whole
number being a bare one. -/
def Ty.quantity : Ty → Option UnitOf
  | .num u => some u
  | .int => some (.known .none)
  | _ => none

def Ty.numeric (t : Ty) : Bool := t.quantity.isSome

/-- The type `gradient`, `linear(…)`. -/
def Ty.gradient : Ty := .tagged "linear" (.cons (.num (.known .deg)) (.cons .colour (.cons .colour .nil)))

/-- The type `albedo`: a colour or a gradient. -/
def Ty.albedo : Ty := .either (.cons .colour (.cons .gradient .nil))

mutual

/-- `Ty::mismatch`: whether two numbers in the same place in each type are
of different quantities. -/
def Ty.mismatch (x y : Ty) : Bool :=
  match x, y with
  | .either ts, y => Tys.anyMismatch ts y
  | x, .either ts => Tys.mismatchAny x ts
  | .list a, .list b => a.mismatch b
  | .tuple xs, .tuple ys => Tys.zipMismatch xs ys
  | .tuple xs, .list b => Tys.anyMismatch xs b
  | .list a, .tuple ys => Tys.mismatchAny a ys
  | .record a, .record b => Fields.mismatch a b
  | .tagged f xs, .tagged g ys => f == g && Tys.zipMismatch xs ys
  | x, y => match x.quantity, y.quantity with
    | some (.known p), some (.known q) => !p.sameQuantity q
    | _, _ => false
termination_by sizeOf x + sizeOf y

def Tys.anyMismatch (ts : Tys) (y : Ty) : Bool :=
  match ts with
  | .nil => false
  | .cons t ts => t.mismatch y || Tys.anyMismatch ts y
termination_by sizeOf ts + sizeOf y

def Tys.mismatchAny (x : Ty) (ts : Tys) : Bool :=
  match ts with
  | .nil => false
  | .cons t ts => x.mismatch t || Tys.mismatchAny x ts
termination_by sizeOf x + sizeOf ts

def Tys.zipMismatch (xs ys : Tys) : Bool :=
  match xs, ys with
  | .cons x xs, .cons y ys => x.mismatch y || Tys.zipMismatch xs ys
  | _, _ => false
termination_by sizeOf xs + sizeOf ys

/-- Each field of `a`, against the field of `b` of its name, the first. -/
def Fields.mismatch (a b : Fields) : Bool :=
  match a with
  | .nil => false
  | .cons k t rest => Fields.mismatchAt t k b || Fields.mismatch rest b
termination_by sizeOf a + sizeOf b

def Fields.mismatchAt (t : Ty) (k : String) (b : Fields) : Bool :=
  match b with
  | .nil => false
  | .cons j u rest => if j == k then t.mismatch u else Fields.mismatchAt t k rest
termination_by sizeOf t + sizeOf b

end

/-- What an operand of `and` or `or` may be without a complaint. -/
def Ty.boolish (t : Ty) : Bool := t matches .bool | .unknown | .either _

/-- What may scale a light or an albedo: a number, or what may be one. -/
def Ty.scalar (t : Ty) : Bool := t matches .num _ | .int | .unknown

/-- `Ty::is_gradient`: a `linear(…)` of a gradient's arguments. -/
def Ty.isGradient (t : Ty) : Bool := (t matches .tagged "linear" _) && fits t .gradient

def ordering (op : String) : Bool := ["<", "<=", ">", ">=", "==", "!="].contains op

/-- `check::binary_ty`'s arithmetic, of two operands of some quantity. -/
def numericTy (op : String) (x y : Ty) (ux uy : UnitOf) : Ty × Bool :=
  if x == .int && y == .int && ["+", "-", "*"].contains op then (.int, false) else
  let uy := match ux, uy with
    | .known p, .known q => if p != Unit.none && q != Unit.none && p.sameQuantity q then ux else uy
    | _, _ => uy
  if ordering op then
    (.bool, match ux, uy with
      | .known p, .known q => p != q
      | _, _ => false)
  else if op == "+" || op == "-" then
    match ux, uy with
    | .known p, .known q => if p != q then (.num .unknown, true) else (.num (.known p), false)
    | .known p, _ => (.num (.known p), false)
    | _, .known p => (.num (.known p), false)
    | _, _ => (.num .unknown, false)
  else if op == "*" then
    match ux, uy with
    | .known p, .known q =>
      if p != Unit.none && q != Unit.none then (.num .unknown, true)
      else if p == Unit.none then (.num (.known q), false)
      else (.num (.known p), false)
    | _, _ => (.num .unknown, false)
  else if op == "/" then
    match ux, uy with
    | .known p, .known q =>
      if p == q then (.num (.known .none), false)
      else if q == Unit.none then (.num (.known p), false)
      else (.num .unknown, true)
    | _, _ => (.num .unknown, false)
  else (.unknown, false)

/-- `check::binary_ty` in a normal check: the type of `x op y`, and whether
the pass says something is wrong with it. -/
def binTy (op : String) (x y : Ty) : Ty × Bool :=
  if op == "and" || op == "or" then (.bool, !x.boolish || !y.boolish)
  else if (op == "==" || op == "!=") && !(x.numeric && y.numeric) then (.bool, x.mismatch y)
  else if op == "*" && ((x matches .finish | .colour) && y.scalar || x.scalar && (y matches .finish | .colour)) then
    (if x == .finish || y == .finish then .finish else .colour, false)
  else if op == "*" && (x.isGradient && y.scalar || x.scalar && y.isGradient) then (.gradient, false)
  else if op == "*" && (x == .albedo && y.scalar || y == .albedo && x.scalar) then (.albedo, false)
  else if op == "+" && x.isText && y.isText then (.str, false)
  else if op == "-" && x == .ident "own" && (y matches .num (.known .px) | .unknown) then (.tagged "own" (.cons y .nil), false)
  else match x.quantity, y.quantity with
    | some ux, some uy => numericTy op x y ux uy
    | _, _ =>
      let ty := if ordering op then .bool else .unknown
      if x matches .unknown | .either _ then (ty, false)
      else if y matches .unknown | .either _ then (ty, false)
      else (ty, true)

/-- `Value::quantity`. -/
def Value.quantity : Value → Option Unit
  | .num u => some u
  | .int => some .none
  | _ => none

mutual

/-- `Value::mismatch`: whether two numbers in the same place in each value
are of different quantities. Recursion is on the first. -/
def Value.mismatched : Value → Value → Bool
  | .list xs, .list ys => Value.listMismatched xs ys
  | .call f xs, .call g ys => f == g && Value.listMismatched xs ys
  | .record fs, .record gs => Value.fieldsMismatched fs gs
  | x, y => match x.quantity, y.quantity with
    | some p, some q => !p.sameQuantity q
    | _, _ => false

def Value.listMismatched : List Value → List Value → Bool
  | x :: xs, y :: ys => x.mismatched y || Value.listMismatched xs ys
  | _, _ => false

def Value.fieldsMismatched : List (String × Value) → List (String × Value) → Bool
  | [], _ => false
  | (k, x) :: fs, gs => (match gs.lookup k with
    | some y => x.mismatched y
    | none => false) || Value.fieldsMismatched fs gs

end

/-- `env::binary_values`, and `env::binary`'s `and` and `or` in the run
where the left side does not decide them: `x op y`, or `none` where the
evaluator refuses it. -/
def evalBin (op : String) (a b : Value) : Option Value :=
  if op == "and" || op == "or" then
    if (a matches .bool) && (b matches .bool) then some .bool else none
  else if op == "==" || op == "!=" then
    if a.mismatched b then none else some .bool
  else if op == "*" && (a matches .finish) && b.quantity.isSome then some .finish
  else if op == "*" && a.quantity.isSome && (b matches .finish) then some .finish
  else if op == "*" && (a matches .colour) && b.quantity.isSome then some .colour
  else if op == "*" && a.quantity.isSome && (b matches .colour) then some .colour
  else match op, a, b with
  | "*", .call "linear" [.num u, .colour, .colour], k =>
      if u.isAngle && k.quantity.isSome then some (.call "linear" [.num u, .colour, .colour]) else numericVal op a b
  | "*", k, .call "linear" [.num u, .colour, .colour] => if (k matches .call ..) then numericVal op a b
      else if u.isAngle && k.quantity.isSome then some (.call "linear" [.num u, .colour, .colour]) else numericVal op a b
  | "+", .str s, .str t => some (.str (s ++ t))
  | "-", .name "own", .num .px => some (.call "own" [b])
  | _, _, _ => numericVal op a b
where
  /-- The arithmetic, of two numbers. -/
  numericVal (op : String) (a b : Value) : Option Value :=
    match a, b with
    | .int, .int =>
      if ["+", "-", "*"].contains op then some .int
      else if ["<", "<=", ">", ">="].contains op then some .bool
      else units op .none .none
    | _, _ => match a.quantity, b.quantity with
      | some p, some q => units op p q
      | _, _ => none
  units (op : String) (p q : Unit) : Option Value :=
    let q := if q != p && p != Unit.none && q != Unit.none && p.sameQuantity q then p else q
    if op == "/" then
      if p == q then some (.num .none) else if q == Unit.none then some (.num p) else none
    else if (["+", "-", "<", "<=", ">", ">="].contains op) && p != q then none
    else if op == "*" && p != Unit.none && q != Unit.none then none
    else
      let unit := if p == Unit.none then q else p
      if ["+", "-", "*"].contains op then some (.num unit)
      else if ["<", "<=", ">", ">="].contains op then some .bool
      else none

end Fairlight
