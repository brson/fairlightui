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
- a tuple where a pair, edges or corners are wanted is held element by
  element, and to how many it has, and one where an outline is to a width
  and a finish;

| Lean | Rust |
|------|------|
| `checkAt` | `check::check`, whether it says anything; at `.int`, also `check::count_end` |
| `condSays` | `check::condition` |
| `Ty.notMaterial` | `check::not_material` |
| `Ty.unknownMaterial` | `check::unknown_material` |
| `keySays`, `Ty.keyless` | `check::repetition_key`, whether it says anything of a `for`'s key |
| `Ty.unsure` | a member `Ty::Unknown`, which a complete check says is undecided |
| `Value.isKey` | `Value::identity`, whether it is some: what names a repetition |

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

/-- `condition`: a condition that is said something of, or is not true or
false nor what may be. -/
def condSays (env : List (String × Ty)) (c : Expr) : Bool :=
  let (t, r) := synth env c
  r || !(t matches .bool | .unknown | .either _)

/-- `check`'s last case: the expression typed, and its type held to the
want. -/
def typeSays (env : List (String × Ty)) (w : Want) (e : Expr) : Bool :=
  let (t, r) := synth env e
  r || !satisfies w t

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
  | .tuple xs =>
    if w.isListed then (xs.attach.any fun ⟨x, _⟩ => checkAt env w.each x) || !w.counts.contains xs.length
    else if w == .outline then
      match _hxs : xs with
      | [width, finish] => checkAt env .length width || checkAt env .finish finish
      | _ => true
    else typeSays env w (.tuple xs)
  | .list xs =>
    if w == .list && xs.isEmpty then false
    else if w == .carve && maxCarves < xs.length then true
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

/-! ## A `for`'s key -/

mutual

/-- A type none of whose values names a repetition, which a `for`'s key may
not be of or have a member of. A union in a union, which the check pass
never makes, is each of its members too. -/
def Ty.keyless : Ty → Bool
  | .colour | .finish | .material | .list _ | .tuple _ | .record _ | .tagged _ _ => true
  | .either ts => Tys.keyless ts
  | _ => false

def Tys.keyless : Tys → Bool
  | .nil => false
  | .cons t ts => t.keyless || Tys.keyless ts

end

mutual

/-- A type the check pass is unsure of, or one with a member it is unsure
of: a complete check says such a key is undecided. -/
def Ty.unsure : Ty → Bool
  | .unknown => true
  | .either ts => Tys.unsure ts
  | _ => false

def Tys.unsure : Tys → Bool
  | .nil => false
  | .cons t ts => t.unsure || Tys.unsure ts

end

/-- `repetition_key`: whether the check pass says anything of a `for`'s key,
something wrong in it or a member of its type that is no key. -/
def keySays (env : List (String × Ty)) (e : Expr) : Bool :=
  let (t, r) := synth env e
  r || t.keyless

/-- `Value::identity`, whether it is some: a number, a string, true or false
or a name names a repetition, and nothing else does. -/
def Value.isKey : Value → Bool
  | .num _ | .int | .str _ | .bool | .name _ => true
  | _ => false

end Fairlight
