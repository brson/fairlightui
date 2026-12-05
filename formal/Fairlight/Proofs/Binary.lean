import Fairlight.Binary
import Fairlight.Proofs.Laws

/-!
# Unit arithmetic: what the check pass says of an operator, the evaluator does

Of two numbers -- of a known unit, or whole -- and every arithmetic and
comparison operator:

- **soundness** (`arith_sound`): where the check pass gives `x op y` a type
  and says nothing, every value of `x` and of `y` evaluates, and to a value
  of that type: the unit the check pass works out is the one the evaluator
  makes;
- **no false alarm** (`arith_no_false_alarm`): where it says something,
  some values of `x` and `y` are refused by the evaluator.

Whole-number arithmetic past an `i64` fails, which `evalBin`, having no
magnitudes, does not have; that is the one way an operator on numbers fails
that no type says, and `evalAll` has it as an outcome of its own. The other operands -- strings, colours, lists, finishes,
`and` and `or` -- the differential tests hold the Rust to the model on.

The proofs split into the finitely many cases the units make, and compute
each: `binTy` and `evalBin` match on string literals, which leaves them
without equations to rewrite by, and a concrete case needs none.
-/

namespace Fairlight

/-- A number of a known unit, or a whole number. -/
def Ty.arith : Ty → Bool
  | .num (.known _) | .int => true
  | _ => false

/-- The arithmetic and comparison operators. -/
def arithOps : List String := ["+", "-", "*", "/", "<", "<=", ">", ">=", "==", "!="]

/-- A value of an arithmetic type: a number of its quantity, or whole. -/
theorem arith_value {x : Ty} {a : Value} (hx : x.arith = true) (ha : conforms a x = true) :
    (∃ p u, x = .num (.known p) ∧ a = .num u ∧ u.sameQuantity p = true) ∨
    (∃ p, x = .num (.known p) ∧ a = .int ∧ p = .none) ∨ (x = .int ∧ a = .int) := by
  cases x with
  | num ux =>
    cases ux with
    | unknown => simp [Ty.arith] at hx
    | known p => cases a <;> simp_all [conforms]
  | int => cases a <;> simp_all [conforms]
  | _ => simp [Ty.arith] at hx

/-- Soundness, of one case, computed. -/
def soundAt (op : String) (x y : Ty) (a b : Value) : Bool :=
  match binTy op x y with
  | (t, false) => match evalBin op a b with
    | some r => conforms r t
    | none => false
  | (_, true) => true

theorem soundAt_spec {op : String} {x y t : Ty} {a b : Value} (h : soundAt op x y a b = true)
    (hb : binTy op x y = (t, false)) : ∃ r, evalBin op a b = some r ∧ conforms r t = true := by
  unfold soundAt at h
  rw [hb] at h
  simp only at h
  split at h
  · next r hr => exact ⟨r, hr, h⟩
  · simp at h

theorem arith_sound (op : String) (hop : op ∈ arithOps) (x y t : Ty) (a b : Value)
    (hx : x.arith = true) (hy : y.arith = true) (hb : binTy op x y = (t, false))
    (ha : conforms a x = true) (hb' : conforms b y = true) :
    ∃ r, evalBin op a b = some r ∧ conforms r t = true := by
  apply soundAt_spec _ hb
  simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
  rcases arith_value hx ha with ⟨p, u, rfl, rfl, hu⟩ | ⟨p, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
  (try (cases p <;> cases u <;> (first | exact absurd hu (by decide) | skip))) <;>
  rcases arith_value hy hb' with ⟨q, v, rfl, rfl, hv⟩ | ⟨q, rfl, rfl, rfl⟩ | ⟨rfl, rfl⟩ <;>
  (try (cases q <;> cases v <;> (first | exact absurd hv (by decide) | skip))) <;>
  rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
  decide

/-- The plainest value of an arithmetic type. -/
def Ty.arithSample : Ty → Value
  | .num (.known p) => .num p
  | _ => .int

/-- No false alarm, of one case, computed: where the check pass says
something, the plainest values are refused. -/
def alarmAt (op : String) (x y : Ty) : Bool :=
  !(binTy op x y).2 || (evalBin op x.arithSample y.arithSample).isNone

theorem arith_no_false_alarm (op : String) (hop : op ∈ arithOps) (x y : Ty)
    (hx : x.arith = true) (hy : y.arith = true) (hb : (binTy op x y).2 = true) :
    ∃ a b, conforms a x = true ∧ conforms b y = true ∧ evalBin op a b = none := by
  have h : alarmAt op x y = true := by
    simp only [arithOps, List.mem_cons, List.not_mem_nil, or_false] at hop
    cases x with
    | num ux =>
      cases ux with
      | unknown => simp [Ty.arith] at hx
      | known p =>
        cases y with
        | num uy =>
          cases uy with
          | unknown => simp [Ty.arith] at hy
          | known q => cases p <;> cases q <;> rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide
        | int => cases p <;> rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide
        | _ => simp [Ty.arith] at hy
    | int =>
      cases y with
      | num uy =>
        cases uy with
        | unknown => simp [Ty.arith] at hy
        | known q => cases q <;> rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide
      | int => rcases hop with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl <;> decide
      | _ => simp [Ty.arith] at hy
    | _ => simp [Ty.arith] at hx
  simp only [alarmAt, hb, Bool.not_true, Bool.false_or, Option.isNone_iff_eq_none] at h
  refine ⟨x.arithSample, y.arithSample, ?_, ?_, h⟩
  · cases x with
    | num ux => cases ux <;> simp_all [Ty.arith, Ty.arithSample, conforms, Unit.sameQuantity]
    | int => simp [Ty.arithSample, conforms]
    | _ => simp [Ty.arith] at hx
  · cases y with
    | num uy => cases uy <;> simp_all [Ty.arith, Ty.arithSample, conforms, Unit.sameQuantity]
    | int => simp [Ty.arithSample, conforms]
    | _ => simp [Ty.arith] at hy

end Fairlight
