import Fairlight.Expr

/-!
# Where a whole number may be written as a bare one

The element page edits a literal as the place it is written for takes it
(`crates/fairlightui-lang/src/literal.rs`): a colour as a colour, a length
as a length, and a number with no unit as any number with none, whole or
not, where it is a fraction or a factor (`Place::Fraction`,
`Place::Number(Unit::None)`), so that a `2` dragged there becomes `2.5`.
Every other edit gives back a literal of the kind it was written as, which
the model, having no magnitudes, does not tell from the one it was. This
one it does tell: a whole number and a bare one are different values to
the evaluator, which takes only a whole one as an index or a count, and to
the reader, which takes only a whole one where a whole one is wanted.

`widens env env' a e e'` is the walk's rules, as a judgment that `e'` is
`e` with some whole numbers written as bare ones, each where the walk makes
it a fraction or a factor, starting where the property wants `a`; and with
the names holding what they hold in `env` before the edit and in `env'`
after it, each used only where what it holds may become what it holds
edited (`At.becomes`), which is what `placed` asks of a literal bound to a name.
`Proofs/Places.lean` proves that such an edit makes no run refused and no
value the property refuses that the expression as written did not.

| Lean | Rust |
|------|------|
| `At` | `literal::At` |
| `At.ratioish` | `place` giving `Place::Fraction` or `Place::Number(Unit::None)` |
| `Value.bare` | `Value::is_bare` |
| `widens` | `literal::walk`, over the expression rather than a run of it |
| `At.becomes` | `placed` meeting every use of a literal bound to a name |

The walk reads a run, and what the run did not take, and this reads the
expression, so where the walk asks whether a factor's value is bare, this
asks it of every run (`nonBare`). A list's elements are made for what
`xs[i]` is, every one of them, and a record's field `k` for what `r.k` is
(`At.elems`, `At.field`), through an `if` too, as the walk makes the
element a run chose and every one it could choose instead; a finish's
fields are made for what the finish wants of each. A container bound to a
name is edited as one written in place: a name holding a list may hold it
with elements made bare where the name is read by index and what the read
is made for allows it, and one holding a record with the field read made
bare, as the walk follows a name to the container it is bound to.

What a scene reads outside a property is `widens` at what reads it: a
condition at `bool`, a count at `int`, a field of the rig at its want, and
a key, or a name read where the frame built nothing, at `nothing`, where
`widened_same` says the edit changes no run.
-/

namespace Fairlight

/-- What a part of an expression is made for, on the way down. -/
inductive At where
  | want (w : Want)
  | fraction
  | nothing
  /-- A list, each of whose elements is made for `a`: what `xs[i]` reads,
  if `xs[i]` is made for `a`, since `i` may name any of them. -/
  | elems (a : At)
  /-- A record whose field `k` is made for `a`, and the rest for nothing:
  what `r.k` reads, if `r.k` is made for `a`. -/
  | field (k : String) (a : At)
  deriving DecidableEq, Repr

/-- Whether a whole number made for this may be any number with no unit: a
fraction, or a factor. -/
def At.ratioish : At → Bool
  | .want .ratio | .fraction => true
  | _ => false

/-- Whether this is made of parts, each made for something of its own: a
form's arguments, each held to a want of its own, or a container's
elements. An operator's operand is made for none of that. -/
def At.formed : At → Bool
  | .want .motion | .want .profile | .want .travel => true
  | .elems _ | .field .. => true
  | _ => false

/-- What an operand of `+` or `-`, or a measured argument, is made for: what
the whole is, but no form and no container. -/
def At.operand (a : At) : At := if a.formed then .nothing else a

/-- What each of two bare factors is made for: what the product is, but a
factor of a fraction need not be one. -/
def At.factor : At → At
  | .fraction => .want .ratio
  | a => a.operand

/-- A number with no unit, whole or not. -/
def Value.bare : Value → Bool
  | .int | .num .none => true
  | _ => false

/-- Whether no run of `x` makes a bare number: what a product's factor is
beside. -/
def nonBare (env : List (String × Value)) (x : Expr) : Bool :=
  (evalAll env x).all fun
    | .ok v => !v.bare
    | _ => true

/-- What the argument numbered `i` of a form or a colour function whose
arguments want `ws` is made for. -/
def wantAt (ws : List Want) (i : Nat) : At :=
  match ws[i]? with
  | some wi => .want wi
  | none => .nothing

/-- What argument `i` of the function `f` is made for, where the call is
made for `a`: a colour function's what it wants, a measured one what the
call is, and `lerp`'s third a fraction.

The walk makes a colour function's lightness, fraction and amount
fractions, and its chroma a ratio, where this makes each a ratio: both
take any number with no unit, and a factor of either is a ratio. -/
def argAt (a : At) (f : String) (i : Nat) : At :=
  match colourArgs f with
  | some ws => wantAt ws i
  | none =>
    if (measuredArgs f).2 == some i then .fraction
    else if i < (measuredArgs f).1 then a.operand
    else .nothing

/-- What argument `i` of the form `g` is made for, where the form is made
for `a`. -/
def tagAt (a : At) (g : String) (i : Nat) : At :=
  match a with
  | .want w => if a.formed then wantAt ((tagWants w g).getD []) i else .nothing
  | _ => .nothing

/-- What field `k` of a record made for `a` is made for: a finish's field
what the finish wants of it, the field a read is of what the read is made
for, and any other nothing. -/
def fieldAt (a : At) (k : String) : At :=
  match a, finishWant k with
  | .want .finish, some w => .want w
  | .field j b, _ => if k == j then b else .nothing
  | _, _ => .nothing

/-- What each element of a list made for `a` is made for. -/
def elemAt : At → Nat → At
  | .elems b, _ => b
  | _, _ => .nothing

mutual

/-- Whether two values are the same, structurally. -/
def Value.same : Value → Value → Bool
  | .num u, .num u' => u == u'
  | .int, .int | .bool, .bool | .colour, .colour | .finish, .finish
  | .material, .material | .nil, .nil => true
  | .str s, .str s' => s == s'
  | .list xs, .list xs' => Value.sameAll xs xs'
  | .tuple xs, .tuple xs' => Value.sameAll xs xs'
  | .record fs, .record fs' => Value.sameFields fs fs'
  | .name n, .name n' => n == n'
  | .call n xs, .call n' xs' => n == n' && Value.sameAll xs xs'
  | _, _ => false

/-- `Value.same` of each of two lists, place by place. -/
def Value.sameAll : List Value → List Value → Bool
  | [], [] => true
  | x :: xs, x' :: xs' => x.same x' && Value.sameAll xs xs'
  | _, _ => false

/-- `Value.same` of two records' fields, named the same in the same order. -/
def Value.sameFields : List (String × Value) → List (String × Value) → Bool
  | [], [] => true
  | (k, x) :: fs, (k', x') :: fs' => k == k' && x.same x' && Value.sameFields fs fs'
  | _, _ => false

end

/-- Two lists of values, place by place related by `r`. -/
def becomesAll (r : Value → Value → Bool) : List Value → List Value → Bool
  | [], [] => true
  | x :: xs, x' :: xs' => r x x' && becomesAll r xs xs'
  | _, _ => false

/-- Two records' fields, named the same in the same order, those named `k`
related by `r` and the rest the same. -/
def becomesAt (k : String) (r : Value → Value → Bool) :
    List (String × Value) → List (String × Value) → Bool
  | [], [] => true
  | (j, x) :: fs, (j', x') :: fs' =>
    j' == j && (if j = k then r x x' else x'.same x) && becomesAt k r fs fs'
  | _, _ => false

/-- Whether a value a name holds, made for `a` where the name is used, may
become `v'` of `v` by an edit of the literals it was bound to: itself; a
bare number, where it is a whole one made for a fraction or a factor; a
list each of whose elements may, where each is made for something; or a
record whose field read may, and the rest the same. -/
def At.becomes : At → Value → Value → Bool
  | a, v, v' =>
    v'.same v || (a.ratioish && v.same .int && v'.same (.num .none)) ||
      match a, v, v' with
      | .elems b, .list xs, .list xs' => becomesAll (At.becomes b) xs xs'
      | .field k b, .record fs, .record fs' => becomesAt k (At.becomes b) fs fs'
      | _, _, _ => false

mutual

/-- Whether `e'` is `e` with whole numbers written as bare ones only where
the walk makes them fractions or factors, `e` being made for `a`, and each
name used only where what it holds in `env` may become what it holds in
`env'`. -/
def widens (env env' : List (String × Value)) (a : At) : Expr → Expr → Bool
  | .int, .int => true
  | .int, .num .none => a.ratioish
  | .num u, .num u' => u == u'
  | .str s, .str s' => s == s'
  | .bool, .bool => true
  | .hex, .hex => true
  | .var n, .var m =>
    n == m && a.becomes ((env.lookup n).getD (boundVal n)) ((env'.lookup n).getD (boundVal n))
  | .entry r k, .entry r' k' => r == r' && k == k'
  | .list es, .list es' => widensAll env env' (elemAt a) 0 es es'
  | .tuple es, .tuple es' => widensAll env env' (fun _ => .nothing) 0 es es'
  | .record fs, .record fs' => widensFields env env' (fieldAt a) fs fs'
  | .field e k, .field e' k' => k == k' && widens env env' (.field k a) e e'
  | .index e i, .index e' i' => widens env env' (.elems a) e e' && widens env env' .nothing i i'
  | .tag g args, .tag g' args' => g == g' && widensAll env env' (tagAt a g) 0 args args'
  | .call f args, .call f' args' => f == f' && widensAll env env' (argAt a f) 0 args args'
  | .unary op e, .unary op' e' =>
    op == op' && widens env env' (if op == "-" then a.operand else .nothing) e e'
  | .binary op x y, .binary op' x' y' => op == op' && (
      (widens env env' .nothing x x' && widens env env' .nothing y y') ||
      ((op == "+" || op == "-") && widens env env' a.operand x x' && widens env env' a.operand y y') ||
      (op == "*" && widens env env' a.factor x x' && widens env env' a.factor y y') ||
      (op == "*" && nonBare env x && widens env env' a.operand x x' && widens env env' (.want .ratio) y y') ||
      (op == "*" && nonBare env y && widens env env' (.want .ratio) x x' && widens env env' a.operand y y') ||
      (op == "/" && widens env env' a.operand x x' && widens env env' (.want .ratio) y y'))
  | .cond c x y, .cond c' x' y' =>
    widens env env' .nothing c c' && widens env env' a x x' && widens env env' a y y'
  | .slotAt i, .slotAt i' => widens env env' .nothing i i'
  | .text hs, .text hs' => widensAll env env' (fun _ => .nothing) 0 hs hs'
  | _, _ => false
termination_by e => sizeOf e

/-- `widens` of each of `es`, the one numbered `i` made for `at i`. -/
def widensAll (env env' : List (String × Value)) (at_ : Nat → At) (i : Nat) :
    List Expr → List Expr → Bool
  | [], [] => true
  | e :: es, e' :: es' => widens env env' (at_ i) e e' && widensAll env env' at_ (i + 1) es es'
  | _, _ => false
termination_by es => sizeOf es

/-- `widens` of each field, the one named `k` made for `at_ k`, its name
kept. -/
def widensFields (env env' : List (String × Value)) (at_ : String → At) :
    List (String × Expr) → List (String × Expr) → Bool
  | [], [] => true
  | (k, e) :: fs, (k', e') :: fs' => k == k' && widens env env' (at_ k) e e' && widensFields env env' at_ fs fs'
  | _, _ => false
termination_by fs => sizeOf fs

end

mutual

/-- Whether `e` is made only of literals, lists, records and names: what a
`let` nothing reads may be bound to and be edited freely, since no run of it
refuses (`inert_ok`). The walk takes the same of a name bound to one, or
one read elsewhere. -/
def Expr.inert : Expr → Bool
  | .int | .num _ | .str _ | .bool | .hex | .var _ => true
  | .list es => Expr.inertAll es
  | .record fs => Expr.inertFields fs
  | _ => false

/-- `Expr.inert` of each. -/
def Expr.inertAll : List Expr → Bool
  | [] => true
  | e :: es => e.inert && Expr.inertAll es

/-- `Expr.inert` of each field. -/
def Expr.inertFields : List (String × Expr) → Bool
  | [] => true
  | (_, e) :: fs => e.inert && Expr.inertFields fs

end

/-- Whether an edit `e'` of what a `let` nothing reads is bound to is one a
scope can still make: one no run of which refuses, or one made for a
factor, which refuses only where `e` did (`unread_sound`).

What nothing reads may become anything, so long as it is made: a factor is
the widest place the walk has, any whole number in it that nothing would
refuse bare may be made bare, and an index into it, or a name it reads, is
held to what keeps it made. -/
def unread (env env' : List (String × Value)) (e e' : Expr) : Bool :=
  e'.inert || widens env env' (.want .ratio) e e'

end Fairlight
