/-!
# Types and values

The check pass's types and the evaluator's values, as
`crates/fairlightui-lang/src/check.rs` and `value.rs` have them, with what
no rule here reads left out: a number's magnitude, a colour's channels, a
boolean's truth, a finish's fields, which material, a range's ends and an
indexed name's index. Each rule modelled answers the same of any of those.

| Lean | Rust |
|------|------|
| `Unit` | `unit::Unit` |
| `UnitOf` | `check::UnitOf` |
| `Ty` | `check::Ty` |
| `Value` | `value::Value` |
| `Ty.isText` | `Ty::is_text` |
| `Ty.members` | `Ty::members` |
| `Ty.widened` | `Ty::widened` |
| `Ty.join` | `Ty::join` |
| `Ty.elem` | `Ty::elem` |
| `Ty.of` | `Ty::of` |
| `conforms` | the model's own: what a side of a join makes before it is held; `check::conforms` is `holds`, in `Held.lean` |
-/

namespace Fairlight

/-- What a number is measured in. -/
inductive Unit where
  | none | px | pct | db | deg | rad | ms | s
  deriving DecidableEq, Repr, Inhabited

/-- What a unit measures, `Unit::quantity`, as a number rather than its
sentence: two units are one quantity just when the Rust's sentences are
equal. -/
def Unit.quantity : Unit → Nat
  | .none => 0
  | .px => 1
  | .pct => 2
  | .db => 3
  | .deg | .rad => 4
  | .ms | .s => 5

def Unit.sameQuantity (a b : Unit) : Bool := a.quantity == b.quantity

def Unit.isAngle : Unit → Bool
  | .deg | .rad => true
  | _ => false

def Unit.isTime : Unit → Bool
  | .ms | .s => true
  | _ => false

/-- What a number is known to be measured in. -/
inductive UnitOf where
  | known (u : Unit)
  | unknown
  deriving DecidableEq, Repr, Inhabited

mutual

/-- What an expression is known to be. -/
inductive Ty where
  | num (u : UnitOf)
  | int
  | str
  | bool
  | colour
  | finish
  | range
  | list (t : Ty)
  /-- A list of as many as there are types, each of its type: what a list
  literal makes. -/
  | tuple (ts : Tys)
  | record (fs : Fields)
  | ident (n : String)
  | word
  | tagged (n : String) (args : Tys)
  | indexed
  | material
  | lit (text : String)
  | either (ts : Tys)
  | unknown

/-- A union's members, or a call's arguments, in order. -/
inductive Tys where
  | nil
  | cons (t : Ty) (ts : Tys)

/-- A record's fields, in order. -/
inductive Fields where
  | nil
  | cons (k : String) (t : Ty) (fs : Fields)

end

deriving instance DecidableEq for Ty
deriving instance Repr for Ty
instance : Inhabited Ty := ⟨.unknown⟩

/-- What an expression evaluates to, keeping only what a rule reads. -/
inductive Value where
  | num (u : Unit)
  | int
  | str (s : String)
  | bool
  | colour
  | finish
  | material
  | range
  | list (xs : List Value)
  /-- What `(a, b, …)` makes: as many as were written, each in its place. -/
  | tuple (xs : List Value)
  | record (fs : List (String × Value))
  | name (n : String)
  | indexed (n : String)
  | call (n : String) (args : List Value)
  | nil
  deriving Repr

instance : Inhabited Value := ⟨.nil⟩

/-! ## Lists of types -/

namespace Tys

def contains (t : Ty) : Tys → Bool
  | .nil => false
  | .cons u us => t == u || contains t us

def snoc : Tys → Ty → Tys
  | .nil, t => .cons t .nil
  | .cons u us, t => .cons u (snoc us t)

/-- `all` with each of `ts` not already in it put on the end, in order: what
`join`'s loop over the second's members does. -/
def addAll (all : Tys) : Tys → Tys
  | .nil => all
  | .cons t ts => addAll (if all.contains t then all else all.snoc t) ts

def allIdent : Tys → Bool
  | .nil => true
  | .cons (.ident _) ts => allIdent ts
  | .cons _ _ => false

def length : Tys → Nat
  | .nil => 0
  | .cons _ ts => ts.length + 1

def ofList : List Ty → Tys
  | [] => .nil
  | t :: ts => .cons t (ofList ts)

def toList : Tys → List Ty
  | .nil => []
  | .cons t ts => t :: toList ts

end Tys

namespace Fields

def lookup (k : String) : Fields → Option Ty
  | .nil => none
  | .cons j t fs => if j == k then some t else lookup k fs

def length : Fields → Nat
  | .nil => 0
  | .cons _ _ fs => fs.length + 1

def hasKey (k : String) : Fields → Bool
  | .nil => false
  | .cons j _ fs => j == k || hasKey k fs

/-- Whether every key of `fs` is a key of `fb`. -/
def keysIn : (fs fb : Fields) → Bool
  | .nil, _ => true
  | .cons k _ fs, fb => fb.hasKey k && keysIn fs fb

def ofList : List (String × Ty) → Fields
  | [] => .nil
  | (k, t) :: fs => .cons k t (ofList fs)

end Fields

/-! ## The rules -/

mutual

def Ty.isText : Ty → Bool
  | .str | .lit _ => true
  | .either ts => ts.allText
  | _ => false

def Tys.allText : Tys → Bool
  | .nil => true
  | .cons t ts => t.isText && ts.allText

end

def Ty.members : Ty → Tys
  | .either ts => ts
  | t => .cons t .nil

/-- Whether a type is anything, of its kind or any: an unknown, or a number
of some unit. A join with one is one. -/
def Ty.isAnything : Ty → Bool
  | .num .unknown | .unknown => true
  | _ => false

/-- The members of `a` and then those of `b` not already among them, in
order: the union `join` makes. -/
def Ty.union (a b : Ty) : Tys := a.members.addAll b.members

/-- What `join` makes of two types none of its rules for two alike covers:
a string if both are strings and one is any string, else a union, unless
either is a number or unknown. -/
def Ty.joinRest (a b : Ty) : Ty :=
  if a.isText && b.isText && (a == .str || b == .str) then .str
  else if !a.isAnything && !b.isAnything then .either (a.union b)
  else .unknown

mutual

def Ty.join (a b : Ty) : Ty :=
  if a = b then a else
  match a, b with
  | .int, .num (.known .none) | .num (.known .none), .int => .num (.known .none)
  | .num .unknown, .num _ | .num .unknown, .int | .num _, .num .unknown | .int, .num .unknown => .num .unknown
  | .list a, .list b => .list (a.join b)
  | .tuple as, .tuple bs => if as.length == bs.length then .tuple (as.zipJoin bs) else (Ty.tuple as).joinRest (.tuple bs)
  | .record fa, .record fb =>
    if fa.length == fb.length && fa.keysIn fb then .record (fa.joinWith fb)
    else .either ((Ty.record fa).union (.record fb))
  | a, b => a.joinRest b

/-- Each field of the first joined with the field of `fb` of its name. -/
def Fields.joinWith : Fields → Fields → Fields
  | .nil, _ => .nil
  | .cons k t fs, fb => .cons k (t.join ((fb.lookup k).getD .unknown)) (fs.joinWith fb)

/-- Each of the first joined with the one in its place in the second. -/
def Tys.zipJoin : Tys → Tys → Tys
  | .cons a as, .cons b bs => .cons (a.join b) (as.zipJoin bs)
  | _, _ => .nil

end

/-- `xs.reduce(join)`, or `Unknown` for none. -/
def Ty.joinAll : List Ty → Ty
  | [] => .unknown
  | t :: ts => ts.foldl Ty.join t

mutual

def Ty.widened : Ty → Ty
  | .int => .num (.known .none)
  | .str | .lit _ => .str
  | .either ts => if ts.allText then .str else if ts.allIdent then .word else .either ts
  | .ident _ => .word
  | .list t => .list t.widened
  | .tuple ts => .tuple (Tys.ofList ts.widened)
  | .record fs => .record fs.widened
  | t => t

def Fields.widened : Fields → Fields
  | .nil => .nil
  | .cons k t fs => .cons k t.widened fs.widened

/-- Each widened, as a list for `joinAll`. -/
def Tys.widened : Tys → List Ty
  | .nil => []
  | .cons t ts => t.widened :: Tys.widened ts

end

mutual

/-- `Ty::elem`: what an element of a list of the type is, a list's element
type, and the join of each's of a union of lists; `none` where the type is
no list, or may be none. A tuple is no list, and is not indexed. -/
def Ty.elem : Ty → Option Ty
  | .list t => some t
  | .either ts => match Tys.elems ts with
    | some (e :: es) => some (Ty.joinAll (e :: es))
    | _ => none
  | _ => none

def Tys.elems : Tys → Option (List Ty)
  | .nil => some []
  | .cons t ts => match t.elem, Tys.elems ts with
    | some e, some es => some (e :: es)
    | _, _ => none

end

def Ty.of : Value → Ty
  | .num u => .num (.known u)
  | .int => .int
  | .str s => .lit s
  | .bool => .bool
  | .colour => .colour
  | .finish => .finish
  | .material => .material
  | .range => .range
  | .list xs => .list (Ty.joinAll (xs.attach.map fun ⟨x, _⟩ => Ty.of x)).widened
  | .tuple xs => .tuple (Tys.ofList (xs.attach.map fun ⟨x, _⟩ => (Ty.of x).widened))
  | .record fs => .record (Fields.ofList (fs.attach.map fun ⟨p, _⟩ => (p.1, (Ty.of p.2).widened)))
  | .name n => .ident n
  | .indexed _ => .indexed
  | .call n args => .tagged n (Tys.ofList (args.attach.map fun ⟨x, _⟩ => (Ty.of x).widened))
  | .nil => .unknown
decreasing_by
  all_goals simp_wf
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega
  · have := List.sizeOf_lt_of_mem ‹x ∈ xs›; omega
  · have := List.sizeOf_lt_of_mem ‹p ∈ fs›
    cases p; simp_all; omega
  · have := List.sizeOf_lt_of_mem ‹x ∈ args›; omega

mutual

/-- Whether a value is of a type before it is held as it: a whole number
where a bare number is said among them, since a join of a whole and a bare
number is a bare number, and a side of the join makes the whole one. What a
binding holds, and a run makes, is `holds`, which takes no whole number
there; `heldAs` makes the one of the other. -/
def conforms (v : Value) : Ty → Bool
  | .unknown => true
  | .either ts => anyConforms v ts
  | .num (.known w) => match v with
    | .num u => u.sameQuantity w
    | .int => w == .none
    | _ => false
  | .num .unknown => (v matches .num _ | .int)
  | .int => (v matches .int)
  | .str => (v matches .str _)
  | .lit text => match v with
    | .str s => s == text
    | _ => false
  | .bool => (v matches .bool)
  | .colour => (v matches .colour)
  | .finish => (v matches .finish)
  | .material => (v matches .material)
  | .range => (v matches .range)
  | .list t => match v with
    | .list xs => xs.all fun x => conforms x t
    | _ => false
  | .tuple ts => match v with
    | .tuple xs => argsConform xs ts
    | _ => false
  | .record wanted => match v with
    | .record fs => fs.length == wanted.length && allConform fs wanted
    | _ => false
  | .ident m => match v with
    | .name n => n == m
    | _ => false
  | .word => (v matches .name _)
  | .indexed => (v matches .indexed _)
  | .tagged g ts => match v with
    | .call f xs => f == g && argsConform xs ts
    | _ => false

/-- A call's arguments, or a tuple's elements, as many as the types, each
of its type. -/
def argsConform : List Value → Tys → Bool
  | [], .nil => true
  | x :: xs, .cons t ts => conforms x t && argsConform xs ts
  | _, _ => false

def anyConforms (v : Value) : Tys → Bool
  | .nil => false
  | .cons t ts => conforms v t || anyConforms v ts

/-- Whether each field `wanted` names is in `fs`, of its type. -/
def allConform (fs : List (String × Value)) : Fields → Bool
  | .nil => true
  | .cons k t rest => (match fs.lookup k with
    | some x => conforms x t
    | none => false) && allConform fs rest

end

end Fairlight
