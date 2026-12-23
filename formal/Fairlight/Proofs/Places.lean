import Fairlight.Places
import Fairlight.Proofs.Expr

/-!
# A whole number written as a bare one where the walk allows it

`widened_reads`: where `widens` holds of an edit, every run of the edited
expression is refused only where some run of the one as written was, and
every value it makes the property reads, if every value the one as written
made it read. A whole number becomes a bare one only where a fraction or a
factor goes, and a name holding one, alone or in a list or a record, is
used only where it may be (`At.becomes`), so nothing that takes only a whole
number, an index, a count, a whole-number property, is given a bare one.

It is proved of a relation between the runs, `Sim`: each outcome of the
edit is an outcome of the original, or the same but a whole number made
bare where what it is made for is a fraction or a factor, or a form whose
such argument is. The operators and the measured functions keep that
relation (`evalBin_wid`, `funVal_wid`), and a product with what is not bare,
or a quotient by it, makes the same value of a whole number as of a bare one
(`evalBin_int_right_eq`, `div_int_right_eq`), which is what lets a factor be
edited where the product is not a fraction.
-/

namespace Fairlight

/-! ## The relations -/

/-- `v'` is `v`, or `v` a whole number and `v'` a bare one. -/
def Value.wid (v v' : Value) : Prop := v' = v ∨ (v = .int ∧ v' = .num .none)

/-- A form's arguments, each the same but one whose want is a ratio, which
may be a whole number made bare. -/
def ArgsRel : List Want → List Value → List Value → Prop
  | w :: ws, x :: xs, x' :: xs' => (x' = x ∨ (w = .ratio ∧ x = .int ∧ x' = .num .none)) ∧ ArgsRel ws xs xs'
  | [], xs, xs' => xs' = xs
  | _ :: _, [], [] => True
  | _, _, _ => False

/-- Two lists, place by place related by `R`. -/
def ListRel (R : Value → Value → Prop) : List Value → List Value → Prop
  | x :: xs, x' :: xs' => R x x' ∧ ListRel R xs xs'
  | [], [] => True
  | _, _ => False

/-- Two records' fields, named the same in the same order, those named `k`
related by `R` and the rest the same. -/
def FieldRel (k : String) (R : Value → Value → Prop) : List (String × Value) → List (String × Value) → Prop
  | (j, x) :: fs, (j', x') :: fs' => j' = j ∧ (if j = k then R x x' else x' = x) ∧ FieldRel k R fs fs'
  | [], [] => True
  | _, _ => False

/-- What a value made for `a` may become, but as a container's parts: itself;
a bare number, where it is a whole one made for a fraction or a factor; or a
form of such arguments. -/
def VBase (a : At) (v v' : Value) : Prop :=
  v' = v ∨ (a.ratioish = true ∧ v = .int ∧ v' = .num .none) ∨
    ∃ w g xs xs', a = .want w ∧ a.formed = true ∧ v = .call g xs ∧ v' = .call g xs' ∧
      ArgsRel ((tagWants w g).getD []) xs xs'

/-- What a value made for `a` may become: as `VBase` says, or a container
whose elements, or whose field read, are related as they are made for. -/
def VRel : At → Value → Value → Prop
  | .want w, v, v' => VBase (.want w) v v'
  | .fraction, v, v' => VBase .fraction v v'
  | .nothing, v, v' => VBase .nothing v v'
  | .elems b, v, v' => VBase (.elems b) v v' ∨ ∃ xs xs', v = .list xs ∧ v' = .list xs' ∧ ListRel (VRel b) xs xs'
  | .field k b, v, v' =>
    VBase (.field k b) v v' ∨ ∃ fs fs', v = .record fs ∧ v' = .record fs' ∧ FieldRel k (VRel b) fs fs'

/-- Two outcomes alike: both refused, both past, or values related. -/
def ORel (R : α → α → Prop) : Outcome α → Outcome α → Prop
  | .ok v, .ok v' => R v v'
  | .refused, .refused => True
  | .past, .past => True
  | _, _ => False

/-- Every outcome of the second is like one of the first. -/
def Sim (R : α → α → Prop) (os os' : List (Outcome α)) : Prop :=
  ∀ o' ∈ os', ∃ o ∈ os, ORel R o o'

def OptRel (R : α → α → Prop) : Option α → Option α → Prop
  | some x, some y => R x y
  | none, none => True
  | _, _ => False

/-- An edit binds names and changes no theme's entry or model's slot:
`env'` holds what `env` does at each. -/
def SameEntries (env env' : List (String × Value)) : Prop :=
  ∀ r k, env'.lookup (entryName r k) = env.lookup (entryName r k)

/-! ## Outcomes -/

theorem ORel.refl {R : α → α → Prop} (hR : ∀ a, R a a) : (o : Outcome α) → ORel R o o
  | .ok a => hR a
  | .refused => trivial
  | .past => trivial

theorem Sim.refl {R : α → α → Prop} (hR : ∀ a, R a a) (os : List (Outcome α)) : Sim R os os :=
  fun o h => ⟨o, h, ORel.refl hR o⟩

theorem Sim.of_eq {R : α → α → Prop} (hR : ∀ a, R a a) {os os' : List (Outcome α)} (h : os' = os) :
    Sim R os os' := h ▸ Sim.refl hR os

theorem Sim.append {R : α → α → Prop} {as as' bs bs' : List (Outcome α)} (ha : Sim R as as')
    (hb : Sim R bs bs') : Sim R (as ++ bs) (as' ++ bs') := by
  intro o' h
  rcases List.mem_append.1 h with h | h
  · obtain ⟨o, ho, r⟩ := ha o' h; exact ⟨o, List.mem_append_left _ ho, r⟩
  · obtain ⟨o, ho, r⟩ := hb o' h; exact ⟨o, List.mem_append_right _ ho, r⟩

theorem Sim.map {R : α → α → Prop} {R' : β → β → Prop} {os os' : List (Outcome α)} {f f' : α → β}
    (h : Sim R os os') (hf : ∀ a a', R a a' → R' (f a) (f' a')) :
    Sim R' (os.map (·.map f)) (os'.map (·.map f')) := by
  intro o' ho'
  obtain ⟨x', hx', rfl⟩ := List.mem_map.1 ho'
  obtain ⟨x, hx, r⟩ := h x' hx'
  refine ⟨x.map f, List.mem_map_of_mem hx, ?_⟩
  cases x <;> cases x' <;> simp_all [ORel, Outcome.map]

/-- What follows each outcome, alike where the values are, is alike. -/
theorem Sim.bind {R : α → α → Prop} {R' : β → β → Prop} {os os' : List (Outcome α)}
    {f f' : α → List (Outcome β)} (h : Sim R os os')
    (hf : ∀ a a', .ok a ∈ os → R a a' → Sim R' (f a) (f' a')) :
    Sim R' (os.flatMap (·.bind f)) (os'.flatMap (·.bind f')) := by
  intro o' ho'
  obtain ⟨x', hx', ho'⟩ := List.mem_flatMap.1 ho'
  obtain ⟨x, hx, r⟩ := h x' hx'
  cases x <;> cases x' <;> simp only [ORel] at r
  · obtain ⟨o, ho, r'⟩ := hf _ _ hx r o' ho'
    exact ⟨o, List.mem_flatMap.2 ⟨_, hx, ho⟩, r'⟩
  · simp only [Outcome.bind_refused, List.mem_singleton] at ho'
    exact ⟨.refused, List.mem_flatMap.2 ⟨_, hx, by simp⟩, by subst ho'; trivial⟩
  · simp only [Outcome.bind_past, List.mem_singleton] at ho'
    exact ⟨.past, List.mem_flatMap.2 ⟨_, hx, by simp⟩, by subst ho'; trivial⟩

/-- Lists of outcomes, the one numbered `i` alike by `R i`. -/
def SimN (R : Nat → α → α → Prop) : Nat → List (List (Outcome α)) → List (List (Outcome α)) → Prop
  | i, os :: ls, os' :: ls' => Sim (R i) os os' ∧ SimN R (i + 1) ls ls'
  | _, [], [] => True
  | _, _, _ => False

/-- Lists of values, the one numbered `i` related by `R i`. -/
def RelN (R : Nat → α → α → Prop) : Nat → List α → List α → Prop
  | i, x :: xs, x' :: xs' => R i x x' ∧ RelN R (i + 1) xs xs'
  | _, [], [] => True
  | _, _, _ => False

theorem outcomesOfList_sim {R : Nat → α → α → Prop} :
    (i : Nat) → (ls ls' : List (List (Outcome α))) → SimN R i ls ls' →
    Sim (RelN R i) (outcomesOfList ls) (outcomesOfList ls')
  | _, [], [], _ => by
    intro o' ho'
    simp only [outcomesOfList, List.mem_singleton] at ho'
    exact ⟨.ok [], by simp [outcomesOfList], by subst ho'; exact (trivial : RelN R _ [] [])⟩
  | i, os :: ls, os' :: ls', ⟨h, hs⟩ => by
    simp only [outcomesOfList]
    refine Sim.bind h fun a a' _ r => ?_
    exact Sim.map (outcomesOfList_sim (i + 1) ls ls' hs) fun xs xs' rs => ⟨r, rs⟩
  | _, [], _ :: _, h => absurd h (by simp [SimN])
  | _, _ :: _, [], h => absurd h (by simp [SimN])

theorem RelN.eq {R : Nat → α → α → Prop} (hR : ∀ j x x', R j x x' → x' = x) :
    (i : Nat) → (xs xs' : List α) → RelN R i xs xs' → xs' = xs
  | _, [], [], _ => rfl
  | i, _ :: xs, _ :: xs', ⟨h, hs⟩ => by rw [hR _ _ _ h, RelN.eq hR (i + 1) xs xs' hs]
  | _, [], _ :: _, h => absurd h (by simp [RelN])
  | _, _ :: _, [], h => absurd h (by simp [RelN])

theorem RelN.imp {R S : Nat → α → α → Prop} (hR : ∀ j x x', R j x x' → S j x x') :
    (i : Nat) → (xs xs' : List α) → RelN R i xs xs' → RelN S i xs xs'
  | _, [], [], _ => trivial
  | i, _ :: xs, _ :: xs', ⟨h, hs⟩ => ⟨hR _ _ _ h, RelN.imp hR (i + 1) xs xs' hs⟩
  | _, [], _ :: _, h => absurd h (by simp [RelN])
  | _, _ :: _, [], h => absurd h (by simp [RelN])

theorem RelN.length {R : Nat → α → α → Prop} :
    (i : Nat) → (xs xs' : List α) → RelN R i xs xs' → xs'.length = xs.length
  | _, [], [], _ => rfl
  | i, _ :: xs, _ :: xs', ⟨_, hs⟩ => by simp [RelN.length (i + 1) xs xs' hs]
  | _, [], _ :: _, h => absurd h (by simp [RelN])
  | _, _ :: _, [], h => absurd h (by simp [RelN])

/-! ## What a value made for something may become -/

/-- `VRel`, of any `a`, as the cases it is. -/
theorem VRel.out {a : At} {v v' : Value} (h : VRel a v v') :
    v' = v ∨ (a.ratioish = true ∧ v = .int ∧ v' = .num .none) ∨
      (∃ w g xs xs', a = .want w ∧ a.formed = true ∧ v = .call g xs ∧ v' = .call g xs' ∧
        ArgsRel ((tagWants w g).getD []) xs xs') ∨
      (∃ b xs xs', a = .elems b ∧ v = .list xs ∧ v' = .list xs' ∧ ListRel (VRel b) xs xs') ∨
      (∃ k b fs fs', a = .field k b ∧ v = .record fs ∧ v' = .record fs' ∧ FieldRel k (VRel b) fs fs') := by
  cases a with
  | want _ | fraction | nothing =>
    simp only [VRel, VBase] at h
    rcases h with h | h | h
    · exact .inl h
    · exact .inr (.inl h)
    · exact .inr (.inr (.inl h))
  | elems b =>
    simp only [VRel, VBase] at h
    rcases h with (h | h | h) | ⟨xs, xs', h1, h2, h3⟩
    · exact .inl h
    · exact .inr (.inl h)
    · exact .inr (.inr (.inl h))
    · exact .inr (.inr (.inr (.inl ⟨b, xs, xs', rfl, h1, h2, h3⟩)))
  | field k b =>
    simp only [VRel, VBase] at h
    rcases h with (h | h | h) | ⟨fs, fs', h1, h2, h3⟩
    · exact .inl h
    · exact .inr (.inl h)
    · exact .inr (.inr (.inl h))
    · exact .inr (.inr (.inr (.inr ⟨k, b, fs, fs', rfl, h1, h2, h3⟩)))

theorem VRel.of {a : At} {v v' : Value}
    (h : v' = v ∨ (a.ratioish = true ∧ v = .int ∧ v' = .num .none) ∨
      (∃ w g xs xs', a = .want w ∧ a.formed = true ∧ v = .call g xs ∧ v' = .call g xs' ∧
        ArgsRel ((tagWants w g).getD []) xs xs') ∨
      (∃ b xs xs', a = .elems b ∧ v = .list xs ∧ v' = .list xs' ∧ ListRel (VRel b) xs xs') ∨
      (∃ k b fs fs', a = .field k b ∧ v = .record fs ∧ v' = .record fs' ∧ FieldRel k (VRel b) fs fs')) :
    VRel a v v' := by
  have base : VBase a v v' → VRel a v v' := fun hb => by
    cases a <;> simp only [VRel] <;> first | exact hb | exact .inl hb
  rcases h with h | h | h | ⟨b, xs, xs', rfl, h1, h2, h3⟩ | ⟨k, b, fs, fs', rfl, h1, h2, h3⟩
  · exact base (.inl h)
  · exact base (.inr (.inl h))
  · exact base (.inr (.inr h))
  · simp only [VRel]; exact .inr ⟨xs, xs', h1, h2, h3⟩
  · simp only [VRel]; exact .inr ⟨fs, fs', h1, h2, h3⟩

theorem VRel.rfl' {a : At} {v : Value} : VRel a v v := VRel.of (.inl rfl)

theorem Sim.vrefl (a : At) (os : List (Outcome Value)) : Sim (VRel a) os os := Sim.refl (fun _ => VRel.rfl') os

/-- Made for what holds no form, a value becomes itself or a bare number. -/
theorem VRel.plain {a : At} {v v' : Value} (ha : a.formed = false) (h : VRel a v v') :
    v' = v ∨ (a.ratioish = true ∧ v = .int ∧ v' = .num .none) := by
  rcases h.out with h | h | ⟨w, g, xs, xs', rfl, hf, -⟩ | ⟨b, -, -, rfl, -⟩ | ⟨k, b, -, -, rfl, -⟩
  · exact .inl h
  · exact .inr h
  · simp [hf] at ha
  · simp [At.formed] at ha
  · simp [At.formed] at ha

theorem VRel.nothing {v v' : Value} (h : VRel .nothing v v') : v' = v := by
  rcases VRel.plain rfl h with h | ⟨h, -⟩
  · exact h
  · simp [At.ratioish] at h

theorem VRel.of_wid {a : At} {v v' : Value} (ha : a.ratioish = true) (h : v.wid v') : VRel a v v' := by
  rcases h with h | h
  · exact VRel.of (.inl h)
  · exact VRel.of (.inr (.inl ⟨ha, h⟩))

theorem VRel.wid {a : At} {v v' : Value} (ha : a.formed = false) (h : VRel a v v') : v.wid v' := by
  rcases VRel.plain ha h with h | ⟨-, h⟩
  · exact .inl h
  · exact .inr h

/-- A value no whole number becomes itself. -/
theorem Value.wid.of_ne {v v' : Value} (h : v.wid v') (hv : v ≠ .int) : v' = v := by
  rcases h with h | ⟨h, -⟩
  · exact h
  · exact absurd h hv

theorem Value.wid.int {v v' : Value} (h : v.wid v') (hv : v' = .int) : v = .int := by
  rcases h with rfl | ⟨h, -⟩
  · exact hv
  · exact h

theorem Value.wid.quantity {v v' : Value} (h : v.wid v') : v'.quantity = v.quantity := by
  rcases h with rfl | ⟨rfl, rfl⟩ <;> rfl

theorem operand_formed (a : At) : a.operand.formed = false := by
  unfold At.operand; split
  · rfl
  · simp_all

theorem operand_ratioish (a : At) : a.operand.ratioish = a.ratioish := by
  unfold At.operand; split
  · rename_i h; cases a with
    | want w => cases w <;> simp_all [At.formed, At.ratioish]
    | _ => simp_all [At.formed, At.ratioish]
  · rfl

theorem factor_formed (a : At) : a.factor.formed = false := by
  cases a with
  | fraction => rfl
  | _ => exact operand_formed _

theorem factor_ratioish (a : At) : a.factor.ratioish = a.ratioish := by
  cases a with
  | fraction => rfl
  | _ => exact operand_ratioish _

/-! ## The operators -/

/-- The operators a whole number may be made bare under. -/
def arith4 (op : String) : Prop := op = "+" ∨ op = "-" ∨ op = "*" ∨ op = "/"

theorem evalBin_call_int (op : String) (hop : arith4 op) (n : String) (args : List Value) :
    evalBin op .int (.call n args) = evalBin op (.num .none) (.call n args) := by
  rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp <;>
    (try (split <;> split)) <;> simp_all [evalBin.numericVal, Value.quantity, Value.isFactor]

theorem evalBin_int_call (op : String) (hop : arith4 op) (n : String) (args : List Value) :
    evalBin op (.call n args) .int = evalBin op (.call n args) (.num .none) := by
  rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp <;>
    (try (split <;> split)) <;> simp_all [evalBin.numericVal, Value.quantity, Value.isFactor]

theorem OptRel.wid_refl : (o : Option Value) → OptRel Value.wid o o
  | some _ => .inl rfl
  | none => trivial

/-- A whole number on the left made bare makes the same, or a bare number
for a whole one. -/
theorem evalBin_int_left (op : String) (hop : arith4 op) (b : Value) :
    OptRel Value.wid (evalBin op .int b) (evalBin op (.num .none) b) := by
  cases b
  case call n args => rw [evalBin_call_int op hop]; exact OptRel.wid_refl _
  case num u => cases u <;> rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp [Value.isFactor, Value.quantity, evalBin.numericVal, evalBin.units, OptRel, Value.wid]
  all_goals rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp [Value.isFactor, Value.quantity, evalBin.numericVal, evalBin.units, OptRel, Value.wid] <;>
    (repeat' split) <;> simp_all

/-- What is no whole number, beside a whole number made bare, makes the same. -/
theorem evalBin_int_right_eq (op : String) (hop : arith4 op) (a : Value) (ha : a ≠ .int) :
    evalBin op a .int = evalBin op a (.num .none) := by
  cases a
  case call n args => exact evalBin_int_call op hop n args
  case int => exact absurd rfl ha
  case num u => cases u <;> rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp [Value.isFactor, Value.quantity, evalBin.numericVal]
  all_goals rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp [Value.isFactor, Value.quantity, evalBin.numericVal] <;>
    (repeat' split) <;> simp_all

theorem evalBin_int_left_eq (op : String) (hop : arith4 op) (b : Value) (hb : b ≠ .int) :
    evalBin op .int b = evalBin op (.num .none) b := by
  cases b
  case call n args => exact evalBin_call_int op hop n args
  case int => exact absurd rfl hb
  case num u => cases u <;> rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp [Value.isFactor, Value.quantity, evalBin.numericVal]
  all_goals rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
    simp [Value.isFactor, Value.quantity, evalBin.numericVal] <;>
    (repeat' split) <;> simp_all

/-- A quotient by a whole number is the quotient by it made bare. -/
theorem div_int_right_eq (a : Value) : evalBin "/" a .int = evalBin "/" a (.num .none) := by
  by_cases ha : a = .int
  · subst ha; rw [evalBin.eq_def, evalBin.eq_def]; simp [Value.isFactor, Value.quantity, evalBin.numericVal]
  · exact evalBin_int_right_eq "/" (.inr (.inr (.inr rfl))) a ha

/-- Operands each the same or a whole number made bare make the same, or a
bare number for a whole one. -/
theorem evalBin_wid (op : String) (hop : arith4 op) {a a' b b' : Value} (ha : a.wid a') (hb : b.wid b') :
    OptRel Value.wid (evalBin op a b) (evalBin op a' b') := by
  rcases ha with ha | ⟨rfl, rfl⟩ <;> rcases hb with hb | ⟨rfl, rfl⟩
  · rw [ha, hb]; exact OptRel.wid_refl _
  · rw [ha]
    by_cases ha : a = .int
    · subst ha; rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
        simp [Value.isFactor, Value.quantity, evalBin.numericVal, evalBin.units, OptRel, Value.wid]
    · rw [evalBin_int_right_eq op hop a ha]; exact OptRel.wid_refl _
  · rw [hb]; exact evalBin_int_left op hop b
  · rcases hop with rfl | rfl | rfl | rfl <;> rw [evalBin.eq_def, evalBin.eq_def] <;>
      simp [Value.isFactor, Value.quantity, evalBin.numericVal, evalBin.units, OptRel, Value.wid]

/-- An operator's outcomes, of two values. -/
def step (op : String) (a b : Value) : List (Outcome Value) :=
  .ofOption (evalBin op a b) :: if overflows op a b || scales op a b then [.past] else []

theorem overflows_wid {op : String} {a a' b b' : Value} (ha : a.wid a') (hb : b.wid b')
    (h : overflows op a' b' = true) : a' = a ∧ b' = b := by
  simp only [overflows, Bool.and_eq_true] at h
  obtain ⟨⟨h1, h2⟩, -⟩ := h
  have e1 : a' = .int := by cases a' <;> simp_all
  have e2 : b' = .int := by cases b' <;> simp_all
  exact ⟨e1 ▸ (ha.int e1).symm ▸ rfl, e2 ▸ (hb.int e2).symm ▸ rfl⟩

theorem scales_wid {op : String} {a a' b b' : Value} (ha : a.wid a') (hb : b.wid b')
    (h : scales op a' b' = true) : scales op a b = true := by
  rcases ha with rfl | ⟨rfl, rfl⟩ <;> rcases hb with rfl | ⟨rfl, rfl⟩ <;>
    simp_all [scales, Value.isFactor, Value.quantity, Value.scaled]

theorem step_sim {R : Value → Value → Prop} {op : String} {a a' b b' : Value}
    (ha : a.wid a') (hb : b.wid b') (h : OptRel R (evalBin op a b) (evalBin op a' b')) :
    Sim R (step op a b) (step op a' b') := by
  intro o' ho'
  simp only [step, List.mem_cons] at ho'
  rcases ho' with rfl | ho'
  · refine ⟨.ofOption (evalBin op a b), List.mem_cons_self, ?_⟩
    revert h; cases evalBin op a b <;> cases evalBin op a' b' <;> simp [OptRel, ORel]
  · split at ho'
    · next hv =>
      have hv' : (overflows op a b || scales op a b) = true := by
        rcases Bool.or_eq_true _ _ ▸ hv with hv | hv
        · obtain ⟨rfl, rfl⟩ := overflows_wid ha hb hv; simp [hv]
        · simp [scales_wid ha hb hv]
      simp only [List.mem_singleton] at ho'
      subst ho'
      exact ⟨.past, by simp [step, hv'], trivial⟩
    · simp at ho'

theorem step_eq {R : Value → Value → Prop} (hR : ∀ v, R v v) {op : String} {a a' b b' : Value}
    (ha : a.wid a') (hb : b.wid b') (h : evalBin op a' b' = evalBin op a b) :
    Sim R (step op a b) (step op a' b') :=
  step_sim ha hb (by rw [h]; cases evalBin op a b <;> simp [OptRel, hR])

/-! ## The measured functions -/

/-- Each of two lists the same, or a whole number made bare. -/
def Wids : List Value → List Value → Prop
  | x :: xs, x' :: xs' => x.wid x' ∧ Wids xs xs'
  | [], [] => True
  | _, _ => False

theorem Wids.length : (xs xs' : List Value) → Wids xs xs' → xs'.length = xs.length
  | [], [], _ => rfl
  | _ :: xs, _ :: xs', ⟨_, h⟩ => by simp [Wids.length xs xs' h]
  | [], _ :: _, h => absurd h (by simp [Wids])
  | _ :: _, [], h => absurd h (by simp [Wids])

theorem mixedVals_wid (f : String) (unit : Unit) : (i : Nat) → (xs xs' : List Value) → Wids xs xs' →
    mixedVals f unit i xs' = mixedVals f unit i xs
  | _, [], [], _ => rfl
  | i, x :: xs, x' :: xs', ⟨h, hs⟩ => by
    simp only [mixedVals, h.quantity, mixedVals_wid f unit (i + 1) xs xs' hs]
  | _, [], _ :: _, h => absurd h (by simp [Wids])
  | _, _ :: _, [], h => absurd h (by simp [Wids])

theorem any_quantity_wid : (xs xs' : List Value) → Wids xs xs' →
    xs'.any (·.quantity.isNone) = xs.any (·.quantity.isNone)
  | [], [], _ => rfl
  | x :: xs, x' :: xs', ⟨h, hs⟩ => by simp only [List.any_cons, h.quantity, any_quantity_wid xs xs' hs]
  | [], _ :: _, h => absurd h (by simp [Wids])
  | _ :: _, [], h => absurd h (by simp [Wids])

theorem head_quantity_wid : (xs xs' : List Value) → Wids xs xs' →
    xs'.head?.bind Value.quantity = xs.head?.bind Value.quantity
  | [], [], _ => rfl
  | _ :: _, _ :: _, ⟨h, _⟩ => by simp [h.quantity]
  | [], _ :: _, h => absurd h (by simp [Wids])
  | _ :: _, [], h => absurd h (by simp [Wids])

/-- Whole numbers made bare that are all whole numbers were made of none. -/
theorem all_int_wid : (xs xs' : List Value) → Wids xs xs' → xs'.all Value.isInt = true → xs' = xs
  | [], [], _, _ => rfl
  | x :: xs, x' :: xs', ⟨h, hs⟩, ha => by
    simp only [List.all_cons, Bool.and_eq_true] at ha
    have hx : x' = .int := by cases x' <;> simp_all [Value.isInt]
    rw [all_int_wid xs xs' hs ha.2, hx, h.int hx]
  | [], _ :: _, h, _ => absurd h (by simp [Wids])
  | _ :: _, [], h, _ => absurd h (by simp [Wids])

theorem head_int : (xs : List Value) → (∀ x ∈ xs, x.isInt = true) →
    (xs.head?.bind Value.quantity).getD .none = .none
  | [], _ => rfl
  | x :: _, h => by
    have := h x List.mem_cons_self
    cases x <;> simp_all [Value.isInt, Value.quantity]

/-- The functions some of whose arguments are what the call is, or a
fraction. -/
def measured4 (f : String) : Prop := f = "min" ∨ f = "max" ∨ f = "clamp" ∨ f = "lerp"

/-- A measured function of its arguments, some whole numbers made bare,
makes the same, or a bare number for a whole one. -/
theorem funVal_wid {f : String} (hf : measured4 f) {xs xs' : List Value} (h : Wids xs xs') :
    Sim Value.wid (funVal f xs) (funVal f xs') := by
  have hl := Wids.length xs xs' h
  have hm := mixedVals_wid f ((xs.head?.bind Value.quantity).getD .none) 0 xs xs' h
  have hq := any_quantity_wid xs xs' h
  have hh := head_quantity_wid xs xs' h
  by_cases ha : xs'.all Value.isInt = true
  · rw [all_int_wid xs xs' h ha]; exact Sim.refl (fun _ => .inl rfl) _
  · rcases hf with rfl | rfl | rfl | rfl <;> simp only [funVal, colourArgs] <;> simp only [hh, hm, hq, hl, ha] <;>
      simp [arity] <;> (repeat' split) <;> simp_all [Sim, ORel, Value.wid, head_int]

theorem funVal_lerp (xs : List Value) : ∀ o ∈ funVal "lerp" xs, o ≠ .ok .int := by
  simp only [funVal]; simp [arity, colourArgs]; (repeat' split) <;> simp

theorem Sim.imp {R R' : α → α → Prop} {os os' : List (Outcome α)} (h : Sim R os os')
    (hr : ∀ v v', .ok v ∈ os → R v v' → R' v v') : Sim R' os os' := by
  intro o' ho'
  obtain ⟨o, ho, r⟩ := h o' ho'
  refine ⟨o, ho, ?_⟩
  cases o <;> cases o' <;> simp_all [ORel]

theorem RelN.wids {R : Nat → Value → Value → Prop} (hR : ∀ j x x', R j x x' → x.wid x') :
    (i : Nat) → (xs xs' : List Value) → RelN R i xs xs' → Wids xs xs'
  | _, [], [], _ => trivial
  | i, _ :: xs, _ :: xs', ⟨h, hs⟩ => ⟨hR _ _ _ h, RelN.wids hR (i + 1) xs xs' hs⟩
  | _, [], _ :: _, h => absurd h (by simp [RelN])
  | _, _ :: _, [], h => absurd h (by simp [RelN])

/-- A record's field, but the one a read is of, is made for what holds no
form and is no fraction. -/
theorem fieldAt_plain {a : At} (ha : ∀ j b, a ≠ .field j b) (k : String) :
    (fieldAt a k).formed = false ∧ (fieldAt a k).ratioish = false := by
  unfold fieldAt; split
  · rename_i w hw
    unfold finishWant at hw
    repeat' split at hw
    all_goals simp at hw
    all_goals subst hw; exact ⟨rfl, rfl⟩
  · exact absurd rfl (ha _ _)
  · exact ⟨rfl, rfl⟩

theorem argAt_formed (a : At) (f : String) (j : Nat) : (argAt a f j).formed = false := by
  unfold argAt; split
  · rename_i ws hc
    unfold wantAt; split
    · rename_i wi hwi
      rcases colourArgs_cases hc with ⟨-, rfl⟩ | ⟨-, rfl⟩ | ⟨-, rfl⟩ | ⟨-, rfl⟩ | ⟨-, rfl⟩ <;>
        have := List.mem_of_getElem? hwi <;> simp at this <;> rcases this with rfl | rfl | rfl <;> rfl
    · rfl
  · split
    · rfl
    · split
      · exact operand_formed a
      · rfl

theorem wid_preds {x x' : Value} (h : x.wid x') :
    x'.isFactor = x.isFactor ∧ x'.isColour = x.isColour ∧ x'.isDeg = x.isDeg := by
  rcases h with rfl | ⟨rfl, rfl⟩ <;> simp [Value.isFactor, Value.isColour, Value.isDeg, Value.quantity]

/-- A colour function reads of a number only whether it has a unit, so
some whole numbers made bare make it the same. -/
theorem colourVal_wid (f : String) (xs xs' : List Value) (h : Wids xs xs') : colourVal f xs' = colourVal f xs := by
  rcases xs with _ | ⟨a, _ | ⟨b, _ | ⟨c, _ | ⟨d, rest⟩⟩⟩⟩ <;>
    rcases xs' with _ | ⟨a', _ | ⟨b', _ | ⟨c', _ | ⟨d', rest'⟩⟩⟩⟩ <;>
    simp only [Wids, and_true, and_false] at h
  all_goals first
    | rfl
    | (simp [colourVal]; done)
    | (obtain ⟨ha, hb, hc⟩ := h
       have := wid_preds ha; have := wid_preds hb; have := wid_preds hc
       simp_all [colourVal, colourGiven])
    | (obtain ⟨ha, hb⟩ := h
       have := wid_preds ha; have := wid_preds hb
       simp_all [colourVal, colourGiven])
    | (have := wid_preds h
       simp_all [colourVal, colourGiven])

/-- A function's arguments, each related as what it is made for, make what
the call is made for. -/
theorem fun_sim (a : At) (f : String) (xs xs' : List Value)
    (h : RelN (fun j => VRel (argAt a f j)) 0 xs xs') : Sim (VRel a) (funVal f xs) (funVal f xs') := by
  have hw := RelN.wids (fun j x x' r => VRel.wid (argAt_formed a f j) r) 0 xs xs' h
  cases hc : colourArgs f with
  | some ws =>
    rw [funVal_colour hc, funVal_colour hc, colourVal_wid f xs xs' hw]
    exact Sim.vrefl _ _
  | none =>
  have heq : (∀ j, (argAt a f j).ratioish = false) → xs' = xs := fun hn =>
    RelN.eq (fun j x x' r => by
      rcases VRel.plain (argAt_formed a f j) r with r | ⟨r, -⟩
      · exact r
      · simp [hn j] at r) 0 xs xs' h
  have refl : xs' = xs → Sim (VRel a) (funVal f xs) (funVal f xs') := fun e =>
    e ▸ Sim.vrefl _ _
  by_cases hm : measured4 f
  · by_cases ha : a.ratioish = true
    · exact Sim.imp (funVal_wid hm hw) fun v v' _ r => VRel.of_wid ha r
    · by_cases hl : f = "lerp"
      · subst hl
        refine Sim.imp (funVal_wid hm hw) fun v v' hv r => VRel.of (.inl (r.of_ne fun e => ?_))
        exact funVal_lerp xs _ hv (e ▸ rfl)
      · apply refl; apply heq; intro j
        simp only [Bool.not_eq_true] at ha
        rcases hm with rfl | rfl | rfl | rfl <;> (try exact absurd rfl hl) <;>
          simp only [argAt, measuredArgs, hc] <;> simp <;> split <;> (try rw [operand_ratioish]) <;>
          simp_all [At.ratioish]
  · apply refl; apply heq; intro j
    simp only [measured4, not_or] at hm
    simp [argAt, measuredArgs, hc, hm, At.ratioish]

/-! ## Forms -/

theorem tagWants_plain {w : Want} {g : String} {ws : List Want} (h : tagWants w g = some ws) :
    ∀ wi ∈ ws, (At.want wi).formed = false := by
  unfold tagWants at h
  split at h <;> (repeat' split at h) <;> simp at h <;> subst h <;> simp [At.formed]

/-- A form's arguments, each related as its place in the form takes it,
from the one numbered `i`. -/
theorem tag_args {ws : List Want} (hp : ∀ wi ∈ ws, (At.want wi).formed = false) :
    (i : Nat) → (xs xs' : List Value) →
    RelN (fun j => VRel (wantAt ws j)) i xs xs' →
    ArgsRel (ws.drop i) xs xs'
  | _, [], [], _ => by cases ws.drop _ <;> simp [ArgsRel]
  | i, x :: xs, x' :: xs', ⟨h, hs⟩ => by
    have ih := tag_args hp (i + 1) xs xs' hs
    cases hd : ws.drop i with
    | nil =>
      have hn : ∀ j, i ≤ j → ws[j]? = none := fun j hj => by
        have : ws.length ≤ i := by have := congrArg List.length hd; simp at this; omega
        exact List.getElem?_eq_none (by omega)
      simp only [wantAt, hn i (Nat.le_refl _)] at h
      have hrest : ws.drop (i + 1) = [] := by simp [List.drop_eq_nil_iff] at hd ⊢; omega
      rw [hrest] at ih
      simp only [ArgsRel] at ih ⊢
      rw [VRel.nothing h, ih]
    | cons w0 rest =>
      have hw : ws[i]? = some w0 := by
        rw [← List.head?_drop, hd]; rfl
      have hrest : ws.drop (i + 1) = rest := by
        rw [← List.drop_drop, hd]; rfl
      simp only [wantAt, hw] at h
      rw [hrest] at ih
      refine ⟨?_, ih⟩
      have hf : (At.want w0).formed = false := hp w0 (List.mem_of_mem_drop (hd ▸ List.mem_cons_self))
      rcases VRel.plain hf h with r | ⟨r, rfl, rfl⟩
      · exact .inl r
      · refine .inr ⟨?_, rfl, rfl⟩
        cases w0 <;> simp_all [At.ratioish]
  | _, [], _ :: _, h => absurd h (by simp [RelN])
  | _, _ :: _, [], h => absurd h (by simp [RelN])

/-- A form's arguments, each related as what it is made for, make the form
related as what it is made for. -/
theorem tag_rel (a : At) (g : String) (xs xs' : List Value)
    (h : RelN (fun j => VRel (tagAt a g j)) 0 xs xs') : VRel a (.call g xs) (.call g xs') := by
  cases a with
  | want w =>
    by_cases hf : (At.want w).formed = true
    · refine VRel.of (.inr (.inr (.inl ⟨w, g, xs, xs', rfl, hf, rfl, rfl, ?_⟩)))
      have hp : ∀ wi ∈ (tagWants w g).getD [], (At.want wi).formed = false := by
        cases ht : tagWants w g with
        | none => simp
        | some ws => exact tagWants_plain ht
      have := tag_args hp 0 xs xs' (RelN.imp (fun j x x' r => by
        simpa only [tagAt, hf, ite_true] using r) 0 xs xs' h)
      simpa using this
    · simp only [Bool.not_eq_true] at hf
      have := RelN.eq (fun j x x' r => VRel.nothing (by simpa [tagAt, hf] using r)) 0 xs xs' h
      exact VRel.of (.inl (by rw [this]))
  | fraction | nothing | elems _ | field _ _ =>
    exact VRel.of (.inl (by rw [RelN.eq (fun j x x' r => VRel.nothing (by simpa [tagAt] using r)) 0 xs xs' h]))

/-! ## Runs -/

theorem evalAll_list (env : List (String × Value)) (es : List Expr) :
    evalAll env (.list es) = (outcomesOfList (es.map (evalAll env))).map (·.map .list) := by
  rw [evalAll]; simp

theorem evalAll_tuple (env : List (String × Value)) (es : List Expr) :
    evalAll env (.tuple es) = (outcomesOfList (es.map (evalAll env))).map (·.map .tuple) := by
  rw [evalAll]; simp

theorem evalAll_tag (env : List (String × Value)) (g : String) (es : List Expr) :
    evalAll env (.tag g es) = (outcomesOfList (es.map (evalAll env))).map (·.map (.call g)) := by
  rw [evalAll]; simp

theorem evalAll_text (env : List (String × Value)) (es : List Expr) :
    evalAll env (.text es) = (outcomesOfList (es.map (evalAll env))).map (·.map fun _ => .str "") := by
  rw [evalAll]; simp

/-- What a field of a record makes, as a run of its value. -/
def fieldRun (env : List (String × Value)) (p : String × Expr) : List (Outcome (String × Value)) :=
  (evalAll env p.2).map (·.map (p.1, ·))

theorem evalAll_record (env : List (String × Value)) (fs : List (String × Expr)) :
    evalAll env (.record fs) = (outcomesOfList (fs.map (fieldRun env))).map (·.map .record) := by
  rw [evalAll]
  exact congrArg _ (congrArg _ (List.attach_map_val (f := fun p : String × Expr =>
    List.map (fun x => Outcome.map (fun y => (p.fst, y)) x) (evalAll env p.snd))))

/-- `x op y`, of the runs of each. -/
def binRuns (op : String) (ex ey : List (Outcome Value)) : List (Outcome Value) :=
  ex.flatMap (·.bind fun va =>
    if op == "and" || op == "or" then
      if va matches .bool then
        .ok .bool :: ey.flatMap (·.bind fun vb => if vb matches .bool then [.ok .bool] else [.refused])
      else [.refused]
    else ey.flatMap (·.bind fun vb => step op va vb))

theorem evalAll_binary (env : List (String × Value)) (op : String) (x y : Expr) :
    evalAll env (.binary op x y) = binRuns op (evalAll env x) (evalAll env y) := by
  rw [evalAll]; rfl

theorem Sim.cons {R : α → α → Prop} {o o' : Outcome α} {os os' : List (Outcome α)} (h : ORel R o o')
    (hs : Sim R os os') : Sim R (o :: os) (o' :: os') := by
  intro p hp
  simp only [List.mem_cons] at hp
  rcases hp with rfl | hp
  · exact ⟨o, List.mem_cons_self, h⟩
  · obtain ⟨q, hq, r⟩ := hs p hp; exact ⟨q, List.mem_cons_of_mem _ hq, r⟩

theorem binRuns_sim {op : String} {Rx Ry R : Value → Value → Prop} (hR : ∀ v, R v v)
    {ex ex' ey ey' : List (Outcome Value)} (hx : Sim Rx ex ex') (hy : Sim Ry ey ey')
    (hlogic : (op == "and" || op == "or") = true → (∀ v v', Rx v v' → v' = v) ∧ (∀ v v', Ry v v' → v' = v))
    (hstep : (op == "and" || op == "or") = false → ∀ va va' vb vb', .ok va ∈ ex → .ok vb ∈ ey → Rx va va' →
      Ry vb vb' →
      Sim R (step op va vb) (step op va' vb')) :
    Sim R (binRuns op ex ey) (binRuns op ex' ey') := by
  refine Sim.bind hx fun va va' hva ra => ?_
  by_cases hl : (op == "and" || op == "or") = true
  · obtain ⟨ex_eq, ey_eq⟩ := hlogic hl
    rw [ex_eq va va' ra]
    simp only [hl, ite_true]
    split
    · refine Sim.cons (ORel.refl hR _) (Sim.bind hy fun vb vb' _ rb => ?_)
      rw [ey_eq vb vb' rb]; exact Sim.refl hR _
    · exact Sim.refl hR _
  · simp only [Bool.not_eq_true] at hl
    simp only [hl]
    exact Sim.bind hy fun vb vb' hvb rb => hstep hl va va' vb vb' hva hvb ra rb

theorem nonBare_mem {env : List (String × Value)} {x : Expr} (h : nonBare env x = true) {v : Value}
    (hv : .ok v ∈ evalAll env x) : v ≠ .int := by
  intro e; subst e
  have := List.all_eq_true.1 h _ hv
  simp [Value.bare] at this

theorem OptRel.imp {R R' : α → α → Prop} (h : ∀ x y, R x y → R' x y) : {o o' : Option α} →
    OptRel R o o' → OptRel R' o o'
  | some _, some _, r => h _ _ r
  | none, none, _ => trivial
  | some _, none, r => r.elim
  | none, some _, r => r.elim

/-- Operands related as what the whole is made for, neither a form, make
what the whole is made for, of `+`, `-`, `*` and `/`. -/
theorem step_plain {op : String} (hop : arith4 op) {b a : At} (hb : b.formed = false)
    (hab : b.ratioish = a.ratioish) {va va' vb vb' : Value} (ra : VRel b va va') (rb : VRel b vb vb') :
    Sim (VRel a) (step op va vb) (step op va' vb') := by
  have wa := VRel.wid hb ra
  have wb := VRel.wid hb rb
  by_cases ha : a.ratioish = true
  · exact step_sim wa wb (OptRel.imp (fun _ _ r => VRel.of_wid ha r) (evalBin_wid op hop wa wb))
  · have ea : va' = va := by
      rcases VRel.plain hb ra with r | ⟨r, -⟩
      · exact r
      · exact absurd (hab ▸ r) ha
    have eb : vb' = vb := by
      rcases VRel.plain hb rb with r | ⟨r, -⟩
      · exact r
      · exact absurd (hab ▸ r) ha
    subst ea eb; exact Sim.vrefl _ _

theorem logic_arith {op : String} (hop : arith4 op) : (op == "and" || op == "or") = false := by
  rcases hop with rfl | rfl | rfl | rfl <;> rfl

theorem widensAll_length {env env' : List (String × Value)} {ctx : Nat → At} :
    (i : Nat) → (es es' : List Expr) → widensAll env env' ctx i es es' = true → es'.length = es.length
  | _, [], [], _ => rfl
  | i, _ :: es, _ :: es', h => by
    simp only [widensAll, Bool.and_eq_true] at h
    simp [widensAll_length (i + 1) es es' h.2]
  | _, [], _ :: _, h => by simp [widensAll] at h
  | _, _ :: _, [], h => by simp [widensAll] at h

/-! ## What a name may hold edited -/

mutual

theorem Value.same_eq (v w : Value) (h : v.same w = true) : v = w := by
  cases v <;> cases w <;>
    simp only [Value.same, Bool.false_eq_true, beq_iff_eq, Bool.and_eq_true, Value.num.injEq, Value.str.injEq,
      Value.list.injEq, Value.tuple.injEq, Value.record.injEq, Value.name.injEq, Value.call.injEq] at h ⊢
  all_goals first
    | exact h
    | exact Value.sameAll_eq _ _ h
    | exact Value.sameFields_eq _ _ h
    | exact ⟨h.1, Value.sameAll_eq _ _ h.2⟩

theorem Value.sameAll_eq (xs ys : List Value) (h : Value.sameAll xs ys = true) : xs = ys := by
  cases xs <;> cases ys <;> simp only [Value.sameAll, Bool.false_eq_true, Bool.and_eq_true, List.cons.injEq] at h ⊢
  rename_i x xs y ys
  exact ⟨Value.same_eq x y h.1, Value.sameAll_eq xs ys h.2⟩

theorem Value.sameFields_eq (fs gs : List (String × Value)) (h : Value.sameFields fs gs = true) : fs = gs := by
  cases fs <;> cases gs <;> simp only [Value.sameFields, Bool.false_eq_true, Bool.and_eq_true] at h ⊢
  rename_i f fs g gs
  obtain ⟨k, x⟩ := f
  obtain ⟨k', y⟩ := g
  simp only [beq_iff_eq] at h
  obtain ⟨⟨rfl, h1⟩, h2⟩ := h
  rw [Value.same_eq x y h1, Value.sameFields_eq fs gs h2]

end

theorem becomesAll_rel {r : Value → Value → Bool} {R : Value → Value → Prop}
    (hr : ∀ x x', r x x' = true → R x x') :
    (xs xs' : List Value) → becomesAll r xs xs' = true → ListRel R xs xs'
  | [], [], _ => trivial
  | x :: xs, x' :: xs', h => by
    simp only [becomesAll, Bool.and_eq_true] at h
    exact ⟨hr x x' h.1, becomesAll_rel hr xs xs' h.2⟩
  | [], _ :: _, h | _ :: _, [], h => by simp [becomesAll] at h

theorem becomesAt_rel {k : String} {r : Value → Value → Bool} {R : Value → Value → Prop}
    (hr : ∀ x x', r x x' = true → R x x') :
    (fs fs' : List (String × Value)) → becomesAt k r fs fs' = true → FieldRel k R fs fs'
  | [], [], _ => trivial
  | (j, x) :: fs, (j', x') :: fs', h => by
    simp only [becomesAt, Bool.and_eq_true, beq_iff_eq] at h
    obtain ⟨⟨hj, hx⟩, hs⟩ := h
    refine ⟨hj, ?_, becomesAt_rel hr fs fs' hs⟩
    split
    · exact hr x x' (by simpa [*] using hx)
    · exact Value.same_eq _ _ (by simpa [*] using hx)
  | [], _ :: _, h | _ :: _, [], h => by simp [becomesAt] at h

/-- What `At.becomes` allows a name's value, `VRel` relates. -/
theorem At.becomes_vrel : (a : At) → (v v' : Value) → a.becomes v v' = true → VRel a v v'
  | a, v, v', h => by
    unfold At.becomes at h
    simp only [Bool.or_eq_true, Bool.and_eq_true] at h
    rcases h with (h | ⟨⟨hr, h1⟩, h2⟩) | h
    · exact VRel.of (.inl (Value.same_eq _ _ h))
    · exact VRel.of (.inr (.inl ⟨hr, Value.same_eq _ _ h1, Value.same_eq _ _ h2⟩))
    · split at h
      · rename_i b xs xs'
        exact VRel.of (.inr (.inr (.inr (.inl
          ⟨b, xs, xs', rfl, rfl, rfl, becomesAll_rel (At.becomes_vrel b) xs xs' h⟩))))
      · rename_i k b fs fs'
        exact VRel.of (.inr (.inr (.inr (.inr
          ⟨k, b, fs, fs', rfl, rfl, rfl, becomesAt_rel (At.becomes_vrel b) fs fs' h⟩))))
      · exact absurd h (by simp)

/-! ## Containers -/

theorem RelN.listRel {R : Value → Value → Prop} :
    (i : Nat) → (xs xs' : List Value) → RelN (fun _ => R) i xs xs' → ListRel R xs xs'
  | _, [], [], _ => trivial
  | i, _ :: xs, _ :: xs', ⟨h, hs⟩ => ⟨h, RelN.listRel (i + 1) xs xs' hs⟩
  | _, [], _ :: _, h => absurd h (by simp [RelN])
  | _, _ :: _, [], h => absurd h (by simp [RelN])

/-- A list's elements, each related as what `xs[i]` is made for, make a
list related as what it is made for. -/
theorem list_rel (a : At) (xs xs' : List Value) (h : RelN (fun j => VRel (elemAt a j)) 0 xs xs') :
    VRel a (.list xs) (.list xs') := by
  cases a with
  | elems b => exact VRel.of (.inr (.inr (.inr (.inl ⟨b, xs, xs', rfl, rfl, rfl, RelN.listRel 0 xs xs' (by simpa [elemAt] using h)⟩))))
  | _ => exact VRel.of (.inl (by rw [RelN.eq (fun j x x' r => VRel.nothing (by simpa [elemAt] using r)) 0 xs xs' h]))

/-- The fields of a record, each related as what its field of a record made
for `a` is made for. -/
def FieldsRel (a : At) : Nat → (String × Value) → (String × Value) → Prop :=
  fun _ p q => q.1 = p.1 ∧ VRel (fieldAt a p.1) p.2 q.2

theorem RelN.fieldRel {k : String} {b : At} :
    (i : Nat) → (fs fs' : List (String × Value)) → RelN (FieldsRel (.field k b)) i fs fs' → FieldRel k (VRel b) fs fs'
  | _, [], [], _ => trivial
  | i, (j, x) :: fs, (j', x') :: fs', ⟨⟨hj, h⟩, hs⟩ => by
    simp only at hj
    refine ⟨hj, ?_, RelN.fieldRel (i + 1) fs fs' hs⟩
    simp only [fieldAt] at h
    by_cases hk : j = k
    · subst hk; simpa using h
    · simp only [hk, ite_false]
      have : (j == k) = false := by simpa using hk
      simp only [this] at h
      exact VRel.nothing h
  | _, [], _ :: _, h => absurd h (by simp [RelN])
  | _, _ :: _, [], h => absurd h (by simp [RelN])

/-- A record's fields, each related as what its field is made for, make a
record related as what it is made for. -/
theorem record_rel (a : At) (fs fs' : List (String × Value)) (h : RelN (FieldsRel a) 0 fs fs') :
    VRel a (.record fs) (.record fs') := by
  by_cases ha : ∃ k b, a = .field k b
  · obtain ⟨k, b, rfl⟩ := ha
    exact VRel.of (.inr (.inr (.inr (.inr ⟨k, b, fs, fs', rfl, rfl, rfl, RelN.fieldRel 0 fs fs' h⟩))))
  · simp only [not_exists] at ha
    refine VRel.of (.inl (congrArg _ (RelN.eq (fun j p q r => ?_) 0 fs fs' h)))
    obtain ⟨hf, hr⟩ := fieldAt_plain (fun k b e => ha k b e) p.1
    obtain ⟨h1, h2⟩ := r
    rcases VRel.plain hf h2 with e | ⟨e, -⟩
    · exact Prod.ext h1 e
    · simp [hr] at e

theorem FieldRel.lookup {k : String} {R : Value → Value → Prop} :
    (fs fs' : List (String × Value)) → FieldRel k R fs fs' → OptRel R (fs.lookup k) (fs'.lookup k)
  | [], [], _ => trivial
  | (j, x) :: fs, (j', x') :: fs', ⟨hj, h, hs⟩ => by
    rw [hj]
    by_cases hk : j = k
    · subst hk
      simp only [ite_true] at h
      simp only [List.lookup, beq_self_eq_true, OptRel]
      exact h
    · have hb : (k == j) = false := by simp only [beq_eq_false_iff_ne]; exact fun e => hk e.symm
      simp only [List.lookup, hb]
      exact FieldRel.lookup fs fs' hs
  | [], _ :: _, h => absurd h (by simp [FieldRel])
  | _ :: _, [], h => absurd h (by simp [FieldRel])

/-- A field of records related as what a read of it is made for. -/
theorem fieldVal_sim (a : At) (k : String) {v v' : Value} (h : VRel (.field k a) v v') :
    Sim (VRel a) (fieldVal v k) (fieldVal v' k) := by
  rcases h.out with rfl | ⟨h, -⟩ | ⟨w, -, -, -, h, -⟩ | ⟨b, -, -, h, -⟩ | ⟨k', b, fs, fs', he, rfl, rfl, hf⟩
  · exact Sim.vrefl _ _
  · simp [At.ratioish] at h
  · cases h
  · cases h
  · injection he with h1 h2
    subst h1 h2
    simp only [fieldVal]
    have h := hf
    have := FieldRel.lookup fs fs' h
    intro o' ho'
    simp only [List.mem_singleton] at ho'
    subst ho'
    refine ⟨.ofOption (fs.lookup k), by simp, ?_⟩
    revert this
    cases fs.lookup k <;> cases fs'.lookup k <;> simp [OptRel, ORel, Outcome.ofOption]

theorem ListRel.sim {R : Value → Value → Prop} :
    (xs xs' : List Value) → ListRel R xs xs' → Sim R (xs.map .ok ++ [.past]) (xs'.map .ok ++ [.past])
  | [], [], _ => fun o' ho' => ⟨o', ho', by simp at ho'; subst ho'; trivial⟩
  | x :: xs, x' :: xs', ⟨h, hs⟩ => Sim.cons h (ListRel.sim xs xs' hs)
  | [], _ :: _, h => absurd h (by simp [ListRel])
  | _ :: _, [], h => absurd h (by simp [ListRel])

/-- An element of lists related as what a read of one is made for. -/
theorem indexVal_sim (a : At) {v v' : Value} (h : VRel (.elems a) v v') :
    Sim (VRel a) (indexVal v) (indexVal v') := by
  rcases h.out with rfl | ⟨h, -⟩ | ⟨w, -, -, -, h, -⟩ | ⟨b, xs, xs', he, rfl, rfl, hl⟩ | ⟨k, b, -, -, h, -⟩
  · exact Sim.vrefl _ _
  · simp [At.ratioish] at h
  · cases h
  · injection he with he
    subst he
    simp only [indexVal]; exact ListRel.sim xs xs' hl
  · cases h

mutual

/-- An edit `widens` holds of is like the expression as written, as what it
is made for. -/
theorem widens_sim {env env' : List (String × Value)} (hS : SameEntries env env')
    (a : At) : (e e' : Expr) → widens env env' a e e' = true →
    Sim (VRel a) (evalAll env e) (evalAll env' e')
  | .int, e', h => by
    cases e' <;> (try simp [widens] at h)
    case int => simp only [evalAll]; exact Sim.vrefl _ _
    case num u =>
      obtain ⟨rfl, hr⟩ : u = .none ∧ a.ratioish = true := by
        cases u <;> simp [widens] at h <;> simp [h]
      intro o' ho'
      simp only [evalAll, List.mem_singleton] at ho'
      subst ho'
      exact ⟨.ok .int, by simp [evalAll], VRel.of (.inr (.inl ⟨hr, rfl, rfl⟩))⟩
  | .num u, e', h => by
    cases e' <;> simp [widens] at h
    subst h; simp only [evalAll]; exact Sim.vrefl _ _
  | .str s, e', h => by
    cases e' <;> simp [widens] at h
    subst h; simp only [evalAll]; exact Sim.vrefl _ _
  | .bool, e', h => by
    cases e' <;> (try simp [widens] at h)
    simp only [evalAll]; exact Sim.vrefl _ _
  | .hex, e', h => by
    cases e' <;> (try simp [widens] at h)
    simp only [evalAll]; exact Sim.vrefl _ _
  | .var n, e', h => by
    cases e' <;> simp only [widens, Bool.and_eq_true, beq_iff_eq, Bool.false_eq_true] at h
    obtain ⟨rfl, h⟩ := h
    intro o' ho'
    simp only [evalAll, List.mem_singleton] at ho'
    subst ho'
    exact ⟨.ok _, by simp only [evalAll]; exact List.mem_singleton_self _, At.becomes_vrel a _ _ h⟩
  | .entry r k, e', h => by
    cases e' <;> simp [widens] at h
    obtain ⟨rfl, rfl⟩ := h
    simp only [evalAll]; rw [hS]; exact Sim.vrefl _ _
  | .list es, e', h => by
    cases e' <;> simp [widens] at h
    rename_i es'
    rw [evalAll_list, evalAll_list]
    exact Sim.map (outcomesOfList_sim 0 _ _ (widensAll_sim hS _ 0 es es' h)) fun xs xs' r => list_rel a xs xs' r
  | .tuple es, e', h => by
    cases e' <;> simp [widens] at h
    rename_i es'
    rw [evalAll_tuple, evalAll_tuple]
    refine Sim.map (outcomesOfList_sim 0 _ _ (widensAll_sim hS _ 0 es es' h)) fun xs xs' r => ?_
    rw [RelN.eq (fun _ _ _ r => VRel.nothing r) 0 xs xs' r]; exact VRel.rfl'
  | .text es, e', h => by
    cases e' <;> simp [widens] at h
    rename_i es'
    rw [evalAll_text, evalAll_text]
    exact Sim.map (outcomesOfList_sim 0 _ _ (widensAll_sim hS _ 0 es es' h)) fun _ _ _ => VRel.rfl'
  | .record fs, e', h => by
    cases e' <;> simp [widens] at h
    rename_i fs'
    rw [evalAll_record, evalAll_record]
    exact Sim.map (outcomesOfList_sim 0 _ _ (widensFields_sim hS a 0 fs fs' h)) fun xs xs' r => record_rel a xs xs' r
  | .tag g args, e', h => by
    cases e' <;> simp [widens] at h
    rename_i g' args'
    obtain ⟨rfl, h⟩ := h
    rw [evalAll_tag, evalAll_tag]
    exact Sim.map (outcomesOfList_sim 0 _ _ (widensAll_sim hS _ 0 args args' h)) fun xs xs' r => tag_rel a g xs xs' r
  | .call f args, e', h => by
    cases e' <;> simp [widens] at h
    rename_i f' args'
    obtain ⟨rfl, h⟩ := h
    rw [evalAll_call, evalAll_call, widensAll_length 0 args args' h]
    split
    · exact Sim.vrefl _ _
    · exact Sim.bind (outcomesOfList_sim 0 _ _ (widensAll_sim hS _ 0 args args' h)) fun xs xs' _ r =>
        fun_sim a f xs xs' r
  | .field e k, e', h => by
    cases e' <;> simp [widens] at h
    rename_i e' k'
    obtain ⟨rfl, h⟩ := h
    simp only [evalAll]
    exact Sim.bind (widens_sim hS (.field k a) e e' h) fun v v' _ r => fieldVal_sim a k r
  | .index e i, e', h => by
    cases e' <;> simp [widens] at h
    rename_i e' i'
    simp only [evalAll]
    refine Sim.bind (widens_sim hS .nothing i i' h.2) fun v v' _ r => ?_
    rw [VRel.nothing r]
    split
    · exact Sim.cons trivial (Sim.bind (widens_sim hS (.elems a) e e' h.1) fun w w' _ r => indexVal_sim a r)
    · exact Sim.vrefl _ _
  | .slotAt i, e', h => by
    cases e' <;> simp [widens] at h
    rename_i i'
    simp only [evalAll]
    refine Sim.bind (widens_sim hS .nothing i i' h) fun v v' _ r => ?_
    rw [VRel.nothing r]
    split
    · rw [hS]; exact Sim.vrefl _ _
    · exact Sim.vrefl _ _
  | .unary op e, e', h => by
    cases e' <;> simp [widens] at h
    rename_i op' e'
    obtain ⟨rfl, h⟩ := h
    simp only [evalAll]
    have hb : (if op = "-" then a.operand else .nothing).formed = false := by
      split
      · exact operand_formed a
      · rfl
    refine Sim.bind (widens_sim hS _ e e' (by simpa using h)) fun v v' _ r => ?_
    rcases VRel.plain hb r with r | ⟨hr, rfl, rfl⟩
    · subst r; exact Sim.vrefl _ _
    · by_cases hop : op = "-"
      · subst hop
        rw [ite_eq_left_iff.mpr (fun h => absurd rfl h), operand_ratioish] at hr
        intro o' ho'
        simp [unaryVal] at ho'
        subst ho'
        exact ⟨.ok .int, by simp [unaryVal], VRel.of (.inr (.inl ⟨hr, rfl, rfl⟩))⟩
      · simp [hop, At.ratioish] at hr
  | .cond c x y, e', h => by
    cases e' <;> simp [widens] at h
    rename_i c' x' y'
    obtain ⟨⟨hc, hx⟩, hy⟩ := h
    simp only [evalAll]
    refine Sim.bind (widens_sim hS .nothing c c' hc) fun v v' _ r => ?_
    rw [VRel.nothing r]
    split
    · exact Sim.append (widens_sim hS a x x' hx) (widens_sim hS a y y' hy)
    · exact Sim.vrefl _ _
  | .binary op x y, e', h => by
    cases e' <;> simp only [widens, Bool.false_eq_true] at h
    rename_i op' x' y'
    simp only [Bool.and_eq_true, beq_iff_eq, Bool.or_eq_true] at h
    obtain ⟨rfl, h⟩ := h
    rw [evalAll_binary, evalAll_binary]
    rcases h with ((((⟨hx, hy⟩ | ⟨⟨hop, hx⟩, hy⟩) | ⟨⟨hop, hx⟩, hy⟩) | ⟨⟨⟨hop, hn⟩, hx⟩, hy⟩) |
        ⟨⟨⟨hop, hn⟩, hx⟩, hy⟩) | ⟨⟨hop, hx⟩, hy⟩
    · refine binRuns_sim (fun _ => VRel.rfl') (widens_sim hS _ x x' hx) (widens_sim hS _ y y' hy)
        (fun _ => ⟨fun _ _ r => VRel.nothing r, fun _ _ r => VRel.nothing r⟩) fun _ va va' vb vb' _ _ ra rb => ?_
      rw [VRel.nothing ra, VRel.nothing rb]; exact Sim.vrefl _ _
    · have h4 : arith4 op := by rcases hop with rfl | rfl <;> simp [arith4]
      exact binRuns_sim (fun _ => VRel.rfl') (widens_sim hS _ x x' hx) (widens_sim hS _ y y' hy)
        (fun hl => by simp [logic_arith h4] at hl) fun _ va va' vb vb' _ _ ra rb =>
          step_plain h4 (operand_formed a) (operand_ratioish a) ra rb
    · subst hop
      exact binRuns_sim (fun _ => VRel.rfl') (widens_sim hS _ x x' hx) (widens_sim hS _ y y' hy)
        (fun hl => by simp at hl) fun _ va va' vb vb' _ _ ra rb =>
          step_plain (.inr (.inr (.inl rfl))) (factor_formed a) (factor_ratioish a) ra rb
    · subst hop
      exact binRuns_sim (fun _ => VRel.rfl') (widens_sim hS _ x x' hx) (widens_sim hS _ y y' hy)
        (fun hl => by simp at hl) fun _ va va' vb vb' hva _ ra rb => by
          have hne := nonBare_mem hn hva
          have ea : va' = va := (VRel.wid (operand_formed a) ra).of_ne hne
          rw [ea]
          have wb := VRel.wid rfl rb
          refine step_eq (fun _ => VRel.rfl') (.inl rfl) wb ?_
          rcases wb with rfl | ⟨rfl, rfl⟩
          · rfl
          · exact (evalBin_int_right_eq "*" (.inr (.inr (.inl rfl))) va hne).symm
    · subst hop
      exact binRuns_sim (fun _ => VRel.rfl') (widens_sim hS _ x x' hx) (widens_sim hS _ y y' hy)
        (fun hl => by simp at hl) fun _ va va' vb vb' _ hvb ra rb => by
          have hne := nonBare_mem hn hvb
          have eb : vb' = vb := (VRel.wid (operand_formed a) rb).of_ne hne
          rw [eb]
          have wa := VRel.wid rfl ra
          refine step_eq (fun _ => VRel.rfl') wa (.inl rfl) ?_
          rcases wa with rfl | ⟨rfl, rfl⟩
          · rfl
          · exact (evalBin_int_left_eq "*" (.inr (.inr (.inl rfl))) vb hne).symm
    · subst hop
      exact binRuns_sim (fun _ => VRel.rfl') (widens_sim hS _ x x' hx) (widens_sim hS _ y y' hy)
        (fun hl => by simp at hl) fun _ va va' vb vb' _ _ ra rb => by
          by_cases ha : a.ratioish = true
          · have wa := VRel.wid (operand_formed a) ra
            have wb := VRel.wid rfl rb
            exact step_sim wa wb (OptRel.imp (fun _ _ r => VRel.of_wid ha r)
              (evalBin_wid "/" (.inr (.inr (.inr rfl))) wa wb))
          · have ea : va' = va := by
              rcases VRel.plain (operand_formed a) ra with r | ⟨r, -⟩
              · exact r
              · rw [operand_ratioish] at r; exact absurd r ha
            rw [ea]
            have wb := VRel.wid rfl rb
            refine step_eq (fun _ => VRel.rfl') (.inl rfl) wb ?_
            rcases wb with rfl | ⟨rfl, rfl⟩
            · rfl
            · exact (div_int_right_eq va).symm
termination_by e => sizeOf e

theorem widensAll_sim {env env' : List (String × Value)} (hS : SameEntries env env')
    (ctx : Nat → At) : (i : Nat) → (es es' : List Expr) → widensAll env env' ctx i es es' = true →
    SimN (fun j => VRel (ctx j)) i (es.map (evalAll env)) (es'.map (evalAll env'))
  | _, [], [], _ => trivial
  | i, e :: es, e' :: es', h => by
    simp only [widensAll, Bool.and_eq_true] at h
    exact ⟨widens_sim hS (ctx i) e e' h.1, widensAll_sim hS ctx (i + 1) es es' h.2⟩
  | _, [], _ :: _, h => by simp [widensAll] at h
  | _, _ :: _, [], h => by simp [widensAll] at h
termination_by _ es => sizeOf es

theorem widensFields_sim {env env' : List (String × Value)} (hS : SameEntries env env')
    (a : At) : (i : Nat) → (fs fs' : List (String × Expr)) → widensFields env env' (fieldAt a) fs fs' = true →
    SimN (FieldsRel a) i (fs.map (fieldRun env)) (fs'.map (fieldRun env'))
  | _, [], [], _ => trivial
  | i, (k, e) :: fs, (k', e') :: fs', h => by
    simp only [widensFields, Bool.and_eq_true, beq_iff_eq] at h
    obtain ⟨⟨rfl, he⟩, hs⟩ := h
    refine ⟨?_, widensFields_sim hS a (i + 1) fs fs' hs⟩
    exact Sim.map (widens_sim hS (fieldAt a k) e e' he) fun v v' r => ⟨rfl, r⟩
  | _, [], _ :: _, h => by simp [widensFields] at h
  | _, _ :: _, [], h => by simp [widensFields] at h
termination_by _ fs => sizeOf fs

end

/-! ## What the property reads -/

theorem ArgsRel.length : (ws : List Want) → (xs xs' : List Value) → ArgsRel ws xs xs' → xs'.length = xs.length
  | _ :: ws, _ :: xs, _ :: xs', ⟨_, h⟩ => by simp [ArgsRel.length ws xs xs' h]
  | [], _, _, h => by simp only [ArgsRel] at h; rw [h]
  | _ :: _, [], [], _ => rfl
  | _ :: _, [], _ :: _, h => absurd h (by simp [ArgsRel])
  | _ :: _, _ :: _, [], h => absurd h (by simp [ArgsRel])

theorem ArgsRel.reads : (ws : List Want) → (xs xs' : List Value) → ArgsRel ws xs xs' →
    (xs.zip ws).all (fun p => partReads p.2 p.1) = true → (xs'.zip ws).all (fun p => partReads p.2 p.1) = true
  | w :: ws, x :: xs, x' :: xs', ⟨hx, h⟩, hr => by
    simp only [List.zip_cons_cons, List.all_cons, Bool.and_eq_true] at hr ⊢
    refine ⟨?_, ArgsRel.reads ws xs xs' h hr.2⟩
    rcases hx with rfl | ⟨rfl, rfl, rfl⟩
    · exact hr.1
    · rfl
  | [], _, _, h, _ => by simp
  | _ :: _, [], [], _, _ => by simp
  | _ :: _, [], _ :: _, h, _ => absurd h (by simp [ArgsRel])
  | _ :: _, _ :: _, [], h, _ => absurd h (by simp [ArgsRel])

theorem formOk_rel {g : String} {ws : List Want} {xs xs' : List Value} (h : ArgsRel ws xs xs')
    (hr : formOk g ws xs = true) : formOk g ws xs' = true := by
  have hl := ArgsRel.length ws xs xs' h
  simp only [formOk, Bool.and_eq_true] at hr ⊢
  obtain ⟨⟨⟨h1, h2⟩, h3⟩, h4⟩ := hr
  refine ⟨⟨⟨?_, ?_⟩, ?_⟩, ArgsRel.reads ws xs xs' h h4⟩
  · cases xs <;> cases xs' <;> simp_all
  · simpa [hl] using h2
  · simpa [hl] using h3

theorem form_reads_rel {w : Want} {g : String} {xs xs' : List Value}
    (h : ArgsRel ((tagWants w g).getD []) xs xs') (hr : (tagWants w g).any (formOk g · xs) = true) :
    (tagWants w g).any (formOk g · xs') = true := by
  cases ht : tagWants w g with
  | none => simp [ht] at hr
  | some ws => simp only [ht, Option.getD_some, Option.any_some] at h hr ⊢; exact formOk_rel h hr

/-- What the property took as written it takes as edited. -/
theorem reads_vrel {w : Want} {v v' : Value} (h : VRel (.want w) v v') (hr : reads w v = true) :
    reads w v' = true := by
  rcases h.out with rfl | ⟨ha, rfl, rfl⟩ | ⟨w', g, xs, xs', he, hf, rfl, rfl, h⟩ | ⟨b, -, -, h, -⟩ | ⟨k, b, -, -, h, -⟩
  · exact hr
  · cases w <;> simp_all [At.ratioish, reads]
  · cases he
    cases w <;> simp only [At.formed, Bool.false_eq_true] at hf <;> simp only [reads] at hr ⊢ <;>
      exact form_reads_rel h hr
  · cases h
  · cases h

/-- **An edit as the walk allows it.** Where `widens` holds of `e'`, made
for the property's want `w`, of `e`, every run of `e'` is refused only where
a run of `e` was, and every value it makes the property takes, if every one
`e` made it did: a whole number made bare where the walk makes it a fraction
or a factor, or a name holding one, or a list or record of them, used only
where it may become what it holds edited, makes nothing refused that was
not. -/
theorem widened_reads {env env' : List (String × Value)} {w : Want} {e e' : Expr}
    (hS : SameEntries env env') (h : widens env env' (.want w) e e' = true)
    (hr : ∀ o ∈ evalAll env e, o ≠ .refused ∧ ∀ v, o = .ok v → accepts w v = true) :
    ∀ o' ∈ evalAll env' e', o' ≠ .refused ∧ ∀ v', o' = .ok v' → accepts w v' = true := by
  intro o' ho'
  obtain ⟨o, ho, r⟩ := widens_sim hS (.want w) e e' h o' ho'
  obtain ⟨hn, hv⟩ := hr o ho
  cases o <;> cases o' <;> simp only [ORel] at r
  · exact ⟨by simp, fun v' e => by cases e; exact reads_vrel r (hv _ rfl)⟩
  · exact absurd rfl hn
  · exact ⟨by simp, fun _ e => by cases e⟩

/-- **What an edit leaves as it was.** Where `widens` holds of `e'`, made for
nothing, every run of `e'` is a run of `e`: a key, or what a block the frame
did not build reads, has what it had, whatever reads it. -/
theorem widened_same {env env' : List (String × Value)} {e e' : Expr}
    (hS : SameEntries env env') (h : widens env env' .nothing e e' = true) :
    ∀ o' ∈ evalAll env' e', o' ∈ evalAll env e := by
  intro o' ho'
  obtain ⟨o, ho, r⟩ := widens_sim hS .nothing e e' h o' ho'
  cases o <;> cases o' <;> simp only [ORel] at r
  · rw [VRel.nothing r]; exact ho
  · exact ho
  · exact ho

/-! ## A `let` nothing reads -/

theorem outcomesOfList_all_ok {α : Type} :
    (ls : List (List (Outcome α))) → (∀ os ∈ ls, ∀ o ∈ os, ∃ v, o = .ok v) →
    ∀ o ∈ outcomesOfList ls, ∃ v, o = .ok v
  | [], _ => by intro o ho; simp [outcomesOfList] at ho; exact ⟨[], ho⟩
  | os :: ls, h => by
    intro o ho
    simp only [outcomesOfList, List.mem_flatMap] at ho
    obtain ⟨a, ha, ho⟩ := ho
    obtain ⟨x, rfl⟩ := h os (by simp) a ha
    simp only [Outcome.bind, List.mem_map] at ho
    obtain ⟨r, hr, rfl⟩ := ho
    obtain ⟨xs, rfl⟩ := outcomesOfList_all_ok ls (fun os' h' => h os' (by simp [h'])) r hr
    exact ⟨x :: xs, rfl⟩

mutual

/-- **No run of an inert expression refuses.** -/
theorem inert_ok (env : List (String × Value)) : (e : Expr) → e.inert = true →
    ∀ o ∈ evalAll env e, ∃ v, o = .ok v
  | .int, _ | .num _, _ | .str _, _ | .bool, _ | .hex, _ | .var _, _ => by
    intro o ho; simp [evalAll] at ho; exact ⟨_, ho⟩
  | .list es, h => by
    intro o ho
    rw [evalAll_list] at ho
    simp only [List.mem_map] at ho
    obtain ⟨r, hr, rfl⟩ := ho
    obtain ⟨xs, rfl⟩ := outcomesOfList_all_ok _ (inertAll_ok env es (by simpa [Expr.inert] using h)) r hr
    exact ⟨_, rfl⟩
  | .record fs, h => by
    intro o ho
    rw [evalAll_record] at ho
    simp only [List.mem_map] at ho
    obtain ⟨r, hr, rfl⟩ := ho
    obtain ⟨xs, rfl⟩ := outcomesOfList_all_ok _ (inertFields_ok env fs (by simpa [Expr.inert] using h)) r hr
    exact ⟨_, rfl⟩
  | .field .., h | .index .., h | .tag .., h | .call .., h | .unary .., h | .binary .., h
  | .cond .., h | .entry .., h | .slotAt _, h | .text _, h => by simp [Expr.inert] at h

theorem inertAll_ok (env : List (String × Value)) : (es : List Expr) → Expr.inertAll es = true →
    ∀ os ∈ es.map (evalAll env), ∀ o ∈ os, ∃ v, o = .ok v
  | [], _ => by simp
  | e :: es, h => by
    simp only [Expr.inertAll, Bool.and_eq_true] at h
    intro os hos
    simp only [List.map_cons, List.mem_cons] at hos
    rcases hos with rfl | hos
    · exact inert_ok env e h.1
    · exact inertAll_ok env es h.2 os hos

theorem inertFields_ok (env : List (String × Value)) : (fs : List (String × Expr)) →
    Expr.inertFields fs = true → ∀ os ∈ fs.map (fieldRun env), ∀ o ∈ os, ∃ v, o = .ok v
  | [], _ => by simp
  | (k, e) :: fs, h => by
    simp only [Expr.inertFields, Bool.and_eq_true] at h
    intro os hos
    simp only [List.map_cons, List.mem_cons] at hos
    rcases hos with rfl | hos
    · intro o ho
      simp only [fieldRun, List.mem_map] at ho
      obtain ⟨o₀, h₀, rfl⟩ := ho
      obtain ⟨v, rfl⟩ := inert_ok env e h.1 o₀ h₀
      exact ⟨_, rfl⟩
    · exact inertFields_ok env fs h.2 os hos

end

/-- **A `let` nothing reads, edited, refuses only where it did.** Where
`unread` holds of `e'`, a run of `e'` refuses only if a run of `e` does:
a scope that made the `let` makes it edited. -/
theorem unread_sound {env env' : List (String × Value)} {e e' : Expr}
    (hS : SameEntries env env') (h : unread env env' e e' = true) :
    .refused ∈ evalAll env' e' → .refused ∈ evalAll env e := by
  intro hr
  simp only [unread, Bool.or_eq_true] at h
  rcases h with h | h
  · obtain ⟨v, hv⟩ := inert_ok env' e' h _ hr
    cases hv
  · obtain ⟨o, ho, r⟩ := widens_sim hS _ e e' h _ hr
    cases o <;> simp only [ORel] at r
    exact ho

end Fairlight
