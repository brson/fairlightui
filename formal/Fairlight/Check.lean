import Fairlight.Expr

/-!
# An expression where a want is

`check::check`: what the check pass says of an expression written where a
property's want is. Most expressions are typed and the type held to the
want (`satisfies`), as `synth` and `satisfies` model; some are held to it by
how they are written:

- each arm of an `if` is held to the want, and the condition to be true or
  false;
- a bare word no binding has, where a setting, a motion or a profile is
  wanted, is held to its words;
- a form, `bevel(2px)`, `spring(150ms)` or `vertical(own)`, is held to the
  forms the want has (`tagWants`), each argument to its place's want, and
  `linear(…)` where an albedo is to an angle and two colours;
- a record where a finish is wanted is held field by field, to the want of
  each (`finishWant`);
- a list where a pair, edges or corners are wanted is held element by
  element, and to how many it has, and one where an outline is to a width
  and a finish;
- and what `satisfies` lets through, a finish naming a material by a name or
  a string, or a name or a string where a material goes, `could_be` says.

| Lean | Rust |
|------|------|
| `checkAt` | `check::check`, whether it says anything |
| `condSays` | `check::condition` |
| `couldBe` | `check::could_be`, outside a complete check |
| `Ty.notMaterial` | `check::not_material` |
| `Ty.unknownMaterial` | `check::unknown_material` |

Left out is the rule for a count written as a number, whose bounds are a
magnitude and are the property's, which the model has not by name.
-/

namespace Fairlight

def Tys.anyOf (p : Ty → Bool) : Tys → Bool
  | .nil => false
  | .cons t ts => p t || ts.anyOf p

def Ty.membersAny (p : Ty → Bool) (t : Ty) : Bool := t.members.anyOf p

/-- `not_material`: a member that is a name, or a string, where a material
goes, which names none. -/
def Ty.notMaterial (t : Ty) : Bool := t.membersAny fun m => m matches .ident _ | .lit _ | .str

/-- Whether a field of `fs` is `material`, of a type that names none. -/
def Fields.namesNoMaterial : Fields → Bool
  | .nil => false
  | .cons k t fs => (k == "material" && t.notMaterial) || fs.namesNoMaterial

/-- `unknown_material`: a finish of this type names a material that is not
one, as a member that is a record whose `material` names none. -/
def Ty.unknownMaterial (t : Ty) : Bool := t.membersAny fun m => match m with
  | .record fs => fs.namesNoMaterial
  | _ => false

/-- `could_be` outside a complete check: what is said of a type `satisfies`
lets through where it could be right. -/
def couldBe (w : Want) (t : Ty) : Bool :=
  match w with
  | .finish => t.unknownMaterial
  | .material => t.notMaterial
  | _ => false

/-- `condition`: a condition that is said something of, or is not true or
false nor what may be. -/
def condSays (env : List (String × Ty)) (c : Expr) : Bool :=
  let (t, r) := synth env c
  r || !(t matches .bool | .unknown | .either _)

/-- `check`'s last case: the expression typed, and its type held to the
want. -/
def typeSays (env : List (String × Ty)) (w : Want) (e : Expr) : Bool :=
  let (t, r) := synth env e
  r || !satisfies w t || couldBe w t

/-- How many elements of a list where a pair, edges or corners are wanted
are refused for how many there are. -/
def countWrong : Want → Nat → Bool
  | .pair, n => n != 2
  | .edges, n => !(n == 1 || n == 2 || n == 4)
  | .corners, n => n != 4
  | _, _ => false

/-- Whether the check pass says something of an expression written where
`w` is wanted. -/
def checkAt (env : List (String × Ty)) (w : Want) : Expr → Bool
  | .cond c a b => condSays env c || checkAt env w a || checkAt env w b
  | .var n =>
    match w, env.lookup n with
    | .oneOf names, none => !names.contains n
    | .motion, none => n != "none"
    | .profile, none => !(n == "flat" || n == "dome")
    | _, _ => typeSays env w (.var n)
  | .tag g args =>
    if w == .profile || w == .motion || w == .travel then
      match tagWants w g with
      | none => true
      | some ws =>
        args.isEmpty || ws.length < args.length || (g == "edge" && (args.length == 2 || args.length == 3)) ||
          (args.zip ws).any fun p => typeSays env p.2 p.1
    else if w == .albedo && g == "linear" then
      match _hargs : args with
      | [a, f, t] => checkAt env .angle a || checkAt env .colour f || checkAt env .colour t
      | _ => true
    else typeSays env w (.tag g args)
  | .record fs =>
    if w == .finish then
      (synth env (.record fs)).1.unknownMaterial ||
        fs.attach.any fun ⟨p, _⟩ => match finishWant p.1 with
          | some fw => checkAt env fw p.2
          | none => true
    else typeSays env w (.record fs)
  | .list xs =>
    if w.isListed then (xs.attach.any fun ⟨x, _⟩ => checkAt env w.each x) || countWrong w xs.length
    else if w == .outline then
      match _hxs : xs with
      | [width, finish] => checkAt env .length width || checkAt env .finish finish
      | _ => true
    else if w == .list && xs.isEmpty then false
    else typeSays env w (.list xs)
  | e => typeSays env w e
termination_by e => sizeOf e
decreasing_by
  all_goals simp_wf
  all_goals first
    | omega
    | (have := List.sizeOf_lt_of_mem ‹_ ∈ xs›; omega)
    | (have h := List.sizeOf_lt_of_mem ‹_ ∈ fs›; generalize ‹String × Expr› = p at *; cases p; simp_all; omega)
    | (subst _hargs; simp; omega)
    | (subst _hxs; simp; omega)

end Fairlight
