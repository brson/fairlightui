import Fairlight.Ty

/-!
# Whether one type fits another

`check::fits`: whether a value of the type an argument synthesizes to may
go where a parameter's type is declared. It is what the check pass holds
every component argument, every slot passed along and every binding's
declared type to, so it is the boundary half of T1: what it lets through,
the component must be able to take.

It is lenient where it cannot be sure, as every rule of the check pass is:
an unknown fits anything and anything fits an unknown, and a number of
unknown unit fits any number. `Proofs/Fits.lean` proves it sound where it is
sure.
-/

namespace Fairlight

mutual

/-- `check::fits`, case for case, in the Rust's order. -/
def fits (got decl : Ty) : Bool :=
  match got, decl with
  | .unknown, _ => true
  | _, .unknown => true
  | .either ts, d => fitsAll ts d
  | g, .either ds => fitsAny g ds
  | .num (.known a), .num (.known b) => a.sameQuantity b
  | .num _, .num _ => true
  | .int, .int => true
  | .int, .num (.known .none) => true
  | .int, .num .unknown => true
  | .num .unknown, .int => true
  | .str, .str => true
  | .lit _, .str => true
  | .lit a, .lit b => a == b
  | .ident a, .ident b => a == b
  | .ident _, .word => true
  | .word, .word => true
  | .tagged a xs, .tagged b ys => a == b && fitsArgs xs ys
  | .finish, .finish => true
  | .material, .material => true
  | .record a, .record b => a.length == b.length && fieldsFit a b
  | .list a, .list b => fits a b
  | .tuple xs, .list b => fitsAll xs b
  | .tuple xs, .tuple ys => fitsArgs xs ys
  | a, b => a == b
termination_by sizeOf got + sizeOf decl

/-- As many arguments, each fitting. -/
def fitsArgs (xs ys : Tys) : Bool :=
  match xs, ys with
  | .nil, .nil => true
  | .cons x xs, .cons y ys => fits x y && fitsArgs xs ys
  | _, _ => false
termination_by sizeOf xs + sizeOf ys

/-- Each of a union's members fits. -/
def fitsAll (ts : Tys) (d : Ty) : Bool :=
  match ts with
  | .nil => true
  | .cons t ts => fits t d && fitsAll ts d
termination_by sizeOf ts + sizeOf d

/-- It fits one of a union's members. -/
def fitsAny (g : Ty) (ds : Tys) : Bool :=
  match ds with
  | .nil => false
  | .cons d ds => fits g d || fitsAny g ds
termination_by sizeOf g + sizeOf ds

/-- Each field the declared record names is in the got one, and fits. -/
def fieldsFit (a b : Fields) : Bool :=
  match b with
  | .nil => true
  | .cons k u rest => lookupFits a k u && fieldsFit a rest
termination_by sizeOf a + sizeOf b

/-- The first field of `a` named `k` fits `u`: the Rust's `find`. -/
def lookupFits (a : Fields) (k : String) (u : Ty) : Bool :=
  match a with
  | .nil => false
  | .cons j t r => if j == k then fits t u else lookupFits r k u
termination_by sizeOf a + sizeOf u

end

end Fairlight
